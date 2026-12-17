//! Reflex (NVIDIA's low latency mode): the driver holds the title's update
//! thread at the start of a game tick until the card can take the frame that
//! tick makes, so the frame's input is read as late as it can be and no
//! frame waits in the queue behind another.
//!
//! The driver needs two things from an application: a call in which it may
//! sleep, just before a frame's simulation reads its input, and markers that
//! say where a frame's simulation, its submission and its present begin and
//! end, each with the frame's number. The title has neither (a console has
//! no such driver), so the layer gives both from what it knows of the
//! title's frame:
//!
//! - The sleep and the simulation's markers stand around the title's
//!   in-game tick (`larp_game::hooks::Hooks::ingame_tick`), on its update
//!   thread: the tick runs the job graph that reads the pads, updates the
//!   game, then waits for the render thread and builds the frame's draws.
//! - The submission begins where the title's submit thread begins a frame
//!   (the origin event, [`crate::frame`]) and ends at its present; the
//!   present's markers stand around the layer's present of it. With frame
//!   generation that is where the frame is handed over: the driver puts the
//!   number on the swap chain's next present, whichever picture that shows.
//!
//! A frame's number is given at its tick and has to stand on its present,
//! which another thread makes a tick or two later. It goes there with the
//! frame, by the three places where the title hands a frame on:
//!
//! - The update thread flips the frame heaps once in the tick, when the
//!   render thread has finished the frame before and before it is let into
//!   this one ([`frame_built`]): the tick's number waits there for the
//!   render thread. A number still waiting from an earlier flip is of a
//!   frame the render thread never began.
//! - The render thread begins a frame by posting its token item to the
//!   submit thread ([`frame_posted`], `Hooks::post_frame_token`): the
//!   number joins a queue in the items' order, or with no number waiting
//!   (a frame no tick built: the loading screen) a new one does.
//! - The submit thread runs that item as the origin event and takes the
//!   queue's oldest number; the present that follows carries it.
//!
//! A tick that builds no frame (a change of the game's state) marks a
//! simulation whose number no present takes.
//!
//! The calls are NVAPI's (`nvapi64.dll`): the driver's own on Windows, and
//! under Proton dxvk-nvapi's, which hands them to vkd3d-proton's low latency
//! device (`VK_NV_low_latency2`). dxvk-nvapi numbers the frames anew in the
//! order it first sees each; vkd3d-proton takes the number 0 as none,
//! expects the presents' numbers to rise, and gives each submission the
//! lowest number of a simulation start above the last present's end. Numbers
//! from one counter, first marked at their ticks and presented in the ticks'
//! order, meet all of it. Where frames of ticks and frames of none mix (into
//! and out of the loading screen, or when a record with `token != 0` is shown
//! again), [`Submitting`] enforces monotonic submission/present watermarks and
//! reserves a short runway ahead of the tick counter so unticked frames stay in
//! order without permanently overtaking subsequent ticks.
//!
//! The mode is asked for ([`set`]: off, on, or on with boost, which also
//! holds the card at its highest clock whatever the load) by the layer's
//! settings, at the start and from its menu while the title runs. What is
//! asked for is given to the driver by the title's thread that next comes
//! to a tick, an origin event or a present, so these calls are first made
//! where the host device is sure to be there. Under Proton NVAPI is not
//! loaded at all while the mode stays off; on Windows the driver profile
//! has loaded it before the device (`crate::nvprofile`).

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use windows::core::Interface;

/// NVAPI's functions, by their numbers for `nvapi_QueryInterface`.
const INITIALIZE: u32 = 0x0150_E828;
const SET_SLEEP_MODE: u32 = 0xAC1C_A9E0;
const SLEEP: u32 = 0x852C_D1D2;
const SET_LATENCY_MARKER: u32 = 0xD998_4C05;

/// `NV_SET_SLEEP_MODE_PARAMS_V1`.
#[repr(C)]
struct SleepMode {
    version: u32,
    low_latency: u8,
    boost: u8,
    /// The shortest frame the driver's sleep allows, 0 for no limit.
    minimum_interval_us: u32,
    use_markers: u8,
    use_min_queue_time: u8,
    reserved: [u8; 30],
}

/// `NV_LATENCY_MARKER_PARAMS_V1`.
#[repr(C)]
struct Marker {
    version: u32,
    frame: u64,
    kind: u32,
    reserved0: u64,
    reserved: [u8; 56],
}

const _: () = assert!(size_of::<SleepMode>() == 44 && size_of::<Marker>() == 88);

/// A structure's version word: its size, and version 1 above it.
pub(crate) const fn version<T>() -> u32 {
    size_of::<T>() as u32 | 1 << 16
}

/// `NV_LATENCY_MARKER_TYPE`.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Kind {
    SimulationStart = 0,
    SimulationEnd = 1,
    SubmitStart = 2,
    SubmitEnd = 3,
    PresentStart = 4,
    PresentEnd = 5,
}

struct Api {
    /// The host device (it lives as long as the process), as NVAPI takes it.
    device: usize,
    set_sleep_mode: unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32,
    sleep: unsafe extern "C" fn(*mut c_void) -> i32,
    marker: unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32,
}

/// What the driver's low latency mode is asked to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    Off = 0,
    On = 1,
    /// On, and the card held at its highest clock.
    Boost = 2,
}

/// NVAPI's calls, or why there are none; looked for when the mode is first
/// asked to be on.
static API: OnceLock<Result<Api, String>> = OnceLock::new();
/// The mode asked for, the one last given to the driver (`NONE` before the
/// first), and whether the driver has the mode on.
static WANTED: AtomicU8 = AtomicU8::new(Mode::On as u8);
static GIVEN: AtomicU8 = AtomicU8::new(NONE);
static ACTIVE: AtomicBool = AtomicBool::new(false);
const NONE: u8 = u8::MAX;

/// Asks for `mode`, from any thread at any time.
pub fn set(mode: Mode) {
    WANTED.store(mode as u8, Relaxed);
}

/// For the settings menu: how the mode stands now.
pub fn status() -> String {
    let (wanted, paused) = effective_now();
    if paused {
        return if WANTED.load(Relaxed) != Mode::Off as u8 {
            "Paused while XeSS frame generation uses Intel XeLL.".to_owned()
        } else {
            String::new()
        };
    }
    if GIVEN.load(Relaxed) != wanted {
        return "Given to the driver at the title's next frame.".to_owned();
    }
    match API.get() {
        Some(Err(why)) if wanted != Mode::Off as u8 => format!("Not there: {why}."),
        _ if wanted != Mode::Off as u8 && !ACTIVE.load(Relaxed) => "The driver refused the mode.".to_owned(),
        _ => String::new(),
    }
}

/// `LARP_REFLEX_WITH_XEFG=1` overrides the automatic pause of NVAPI Reflex while
/// Intel XeSS Frame Generation (which runs its own XeLL pacer and doubles DXGI
/// presents) is active.
fn reflex_with_xefg() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_REFLEX_WITH_XEFG").is_some_and(|v| v == "1"))
}

/// Where the calls go: Streamline's where it is set up
/// (`crate::streamline`: DLSS frame generation needs Reflex to go through
/// it), else NVAPI's.
#[derive(Clone, Copy)]
enum Backend {
    Nvapi(&'static Api),
    Streamline,
}

/// Effective Reflex mode:
/// - While Intel XeSS FG is active (running its own XeLL pacer on a proxy swap
///   chain), pause raw NVAPI Reflex so the two sleepers do not fight over
///   mismatched DXGI present counts (#224).
/// - While NVIDIA DLSS Frame Generation through Streamline is enabled, promote
///   `Off` to `On` because DLSS-G requires Reflex.
fn effective(wanted: u8, reserved: bool, force: bool, dlss: bool) -> (u8, bool) {
    if reserved && !force {
        (Mode::Off as u8, true)
    } else if wanted == Mode::Off as u8 && dlss {
        (Mode::On as u8, false)
    } else {
        (wanted, false)
    }
}

fn effective_now() -> (u8, bool) {
    let wanted = WANTED.load(Relaxed);
    effective(wanted, crate::xefg::reserves_latency(), reflex_with_xefg(),
        wanted == Mode::Off as u8 && crate::streamline::active() && crate::dlssfg::dlss_wanted())
}

fn wanted_now() -> u8 {
    effective_now().0
}

/// The calls while the mode is on. A change of what is asked for is given
/// to the driver first.
fn api() -> Option<Backend> {
    let wanted = wanted_now();
    if GIVEN.load(Relaxed) != wanted {
        give(wanted);
    }
    if !ACTIVE.load(Relaxed) {
        return None;
    }
    if crate::streamline::active() {
        return Some(Backend::Streamline);
    }
    API.get()?.as_ref().ok().map(Backend::Nvapi)
}

/// The frame the present being made carries (0: none), for its constants
/// (`crate::dlssfg`, with Streamline).
static PRESENTING: AtomicU64 = AtomicU64::new(0);

pub(crate) fn presenting_frame() -> u64 {
    PRESENTING.load(Relaxed)
}

/// Gives the mode asked for to the driver: one thread at a time.
#[cold]
fn give(wanted: u8) {
    static GIVING: Mutex<()> = Mutex::new(());
    let _one = GIVING.lock().unwrap_or_else(PoisonError::into_inner);
    if GIVEN.load(Relaxed) == wanted {
        return;
    }
    let on = wanted != Mode::Off as u8;
    if crate::streamline::active() {
        // Through Streamline, whose markers DLSS-G needs whatever the mode:
        // they are given with the mode off too.
        let given = crate::streamline::reflex_mode(u32::from(wanted));
        if given {
            tracing::info!(
                mode = ?[Mode::Off, Mode::On, Mode::Boost][usize::from(wanted.min(2))],
                "Reflex: through Streamline; the update thread sleeps before each game tick as it says"
            );
        } else {
            tracing::warn!("Reflex: Streamline refused the mode; no sleep and no markers");
        }
        ACTIVE.store(given, Relaxed);
        GIVEN.store(wanted, Relaxed);
        return;
    }
    // Off with NVAPI never loaded: nothing to tell the driver.
    let api = if on { Some(API.get_or_init(load)) } else { API.get() };
    let active = match api {
        None => false,
        Some(Err(why)) => {
            if on {
                tracing::info!("Reflex: not available: {why}");
            }
            false
        }
        Some(Ok(api)) => {
            let boost = wanted == Mode::Boost as u8;
            let mut mode = SleepMode {
                version: version::<SleepMode>(),
                low_latency: u8::from(on),
                boost: u8::from(boost),
                minimum_interval_us: 0,
                use_markers: 1,
                use_min_queue_time: 0,
                reserved: [0; 30],
            };
            // SAFETY: the host device and a structure of the version it
            // names. The mode is the device's: a swap chain made later
            // takes it.
            let status = unsafe { (api.set_sleep_mode)(api.device as *mut c_void, &mut mode) };
            if status != 0 {
                tracing::warn!(status, "Reflex: NvAPI_D3D_SetSleepMode refused the low latency mode (status -3: the driver has none)");
                false
            } else if on {
                tracing::info!(
                    boost,
                    "Reflex: low latency mode on; the update thread sleeps before each game tick for as long as the driver says"
                );
                true
            } else {
                tracing::info!("Reflex: low latency mode off");
                false
            }
        }
    };
    ACTIVE.store(active, Relaxed);
    GIVEN.store(wanted, Relaxed);
}

/// NVAPI's one export, which takes a function's number and returns the
/// function or null.
pub(crate) type Query = unsafe extern "C" fn(u32) -> *mut c_void;

/// NVAPI (`nvapi64.dll`), loaded and initialised: its export, for this
/// module's calls and the driver profile's (`crate::nvprofile`). `Err`
/// where the library or its driver is not there.
pub(crate) fn interface() -> Result<Query, String> {
    static QUERY: OnceLock<Result<Query, String>> = OnceLock::new();
    QUERY
        .get_or_init(|| {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
            // SAFETY: a terminated name.
            let module = unsafe { LoadLibraryW(name.as_ptr()) };
            if module.is_null() {
                return Err("no nvapi64.dll: the card's driver is not NVIDIA's".into());
            }
            // SAFETY: a loaded module and a terminated name.
            let query = unsafe { GetProcAddress(module, c"nvapi_QueryInterface".as_ptr().cast()) }
                .ok_or("nvapi64.dll has no nvapi_QueryInterface")?;
            // SAFETY: the export is of that signature.
            let query: Query = unsafe { std::mem::transmute(query) };
            // SAFETY: as above.
            let initialize = unsafe { query(INITIALIZE) };
            if initialize.is_null() {
                return Err("NVAPI has no NvAPI_Initialize".into());
            }
            // SAFETY: NVAPI's initialisation, which takes nothing.
            let status = unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(initialize)() };
            if status != 0 {
                return Err(format!("NvAPI_Initialize: status {status}"));
            }
            Ok(query)
        })
        .clone()
}

fn load() -> Result<Api, String> {
    let host = crate::host::host().ok_or("no host device")?;
    if crate::vendor::policy().vendor != crate::vendor::Vendor::Nvidia {
        return Err("Reflex requires an NVIDIA adapter".to_owned());
    }
    let query = interface()?;
    let find = |id: u32, name: &str| {
        // SAFETY: NVAPI's export ([`Query`]).
        let f = unsafe { query(id) };
        if f.is_null() { Err(format!("NVAPI has no {name}")) } else { Ok(f) }
    };
    // SAFETY: each is NVAPI's function of that number, with its signature
    // from NVAPI's header.
    let (set_sleep_mode, sleep, marker) = unsafe {
        (
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32>(find(
                SET_SLEEP_MODE,
                "NvAPI_D3D_SetSleepMode",
            )?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(find(SLEEP, "NvAPI_D3D_Sleep")?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32>(find(
                SET_LATENCY_MARKER,
                "NvAPI_D3D_SetLatencyMarker",
            )?),
        )
    };
    Ok(Api { device: host.device.as_raw() as usize, set_sleep_mode, sleep, marker })
}

/// The counter the frames' numbers come from (the first is 1).
static LAST: AtomicU64 = AtomicU64::new(0);

fn number() -> u64 {
    LAST.fetch_add(1, Relaxed) + 1
}

/// The frame of the tick being run (only the update thread ticks), and the
/// last one whose heaps flipped.
static TICK: AtomicU64 = AtomicU64::new(0);
static FLIPPED: AtomicU64 = AtomicU64::new(0);

/// Plan for a present emitted by [`Submitting::begin_present`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PresentPlan {
    frame: u64,
    ticked: bool,
    had_submit: bool,
}

/// Frames across the render/submit boundary, kept strictly monotonic against
/// both submissions and presents.
///
/// `posted` carries `Some(frame)` for ticked frames and `None` for unticked
/// frames (so unticked posts get their ID at `submit_begin` instead of
/// overtaking an in-flight tick). Whenever an unticked/re-present frame needs a
/// fresh ID while ticks are in flight, `alloc_fresh` reserves a short runway
/// past all pending ticks on `counter` so future ticks resume with their own
/// `SimulationStart` IDs rather than cascading into permanent desync.
#[derive(Default)]
struct Submitting {
    built: u64,
    posted: VecDeque<Option<u64>>,
    current: Option<(u64, bool)>,
    last_submitted: u64,
    last_presented: u64,
    runway_next: u64,
    runway_end: u64,
}

/// The render thread ends a frame only when the submit thread has made the
/// present before last (one present is in flight), so more posted frames
/// than this are of items that did not come to the origin event.
const POSTED: usize = 4;

impl Submitting {
    /// Stores the latest built tick frame; returns `true` if an unposted built
    /// frame was still waiting and was overwritten.
    fn set_built(&mut self, frame: u64) -> bool {
        std::mem::replace(&mut self.built, frame) != 0
    }

    /// Takes the waiting built tick frame, leaving `0` (none).
    fn take_built(&mut self) -> u64 {
        std::mem::replace(&mut self.built, 0)
    }

    /// Enqueues a newly posted frame (`Some(id)` for a ticked frame, `None`
    /// for an unticked one) and returns how many stale entries were dropped.
    fn push_posted(&mut self, frame: Option<u64>) -> u64 {
        self.posted.push_back(frame);
        let mut dropped = 0u64;
        while self.posted.len() > POSTED {
            self.posted.pop_front();
            dropped += 1;
        }
        dropped
    }

    fn floor(&self) -> u64 {
        self.last_submitted.max(self.last_presented)
    }

    fn alloc_fresh(&mut self, counter: &AtomicU64) -> u64 {
        let floor = self.floor();
        if self.runway_next <= floor {
            self.runway_next = floor + 1;
        }
        if self.runway_next <= self.runway_end {
            let id = self.runway_next;
            self.runway_next += 1;
            return id;
        }
        // Cover this frame plus any already-queued posted frames, waiting
        // `built`, and at most one tick currently active on the update thread.
        let pending = self.posted.len() as u64 + u64::from(self.built != 0) + 1;
        let reserve = 1 + pending;
        let start = counter.fetch_add(reserve, Relaxed) + 1;
        debug_assert!(start > floor);
        self.runway_next = start + 1;
        self.runway_end = start + reserve - 1;
        start
    }

    /// Assigns a strictly monotonic frame ID for `submit_begin`. If an earlier
    /// submission never reached `present_begin`, returns its ID so the caller
    /// closes `SubmitEnd` before opening the next `SubmitStart`.
    fn begin_submit(&mut self, counter: &AtomicU64) -> (Option<u64>, u64) {
        let closed_prev = self.current.take().map(|(id, _)| id);
        let floor = self.floor();
        let (frame, ticked) = match self.posted.pop_front() {
            Some(Some(id)) if id > floor => {
                if self.runway_next <= id {
                    self.runway_next = id + 1;
                }
                (id, true)
            }
            _ => (self.alloc_fresh(counter), false),
        };
        debug_assert!(frame > floor);
        self.last_submitted = frame;
        self.current = Some((frame, ticked));
        (closed_prev, frame)
    }

    /// Resolves the strictly monotonic frame ID for `present_begin` and records
    /// whether a matching `SubmitStart` was open (`had_submit`).
    fn begin_present(&mut self, counter: &AtomicU64) -> PresentPlan {
        if let Some((frame, ticked)) = self.current.take() {
            debug_assert!(frame > self.last_presented);
            self.last_presented = frame;
            return PresentPlan { frame, ticked, had_submit: true };
        }
        let frame = self.alloc_fresh(counter);
        debug_assert!(frame > self.last_presented);
        self.last_presented = frame;
        PresentPlan { frame, ticked: false, had_submit: false }
    }
}

fn submitting() -> std::sync::MutexGuard<'static, Submitting> {
    static SUBMITTING: OnceLock<Mutex<Submitting>> = OnceLock::new();
    SUBMITTING.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Since the last line: sleeps, their microseconds and the longest; presents
/// that carried a tick's number and those that carried their own; built
/// frames the render thread did not begin and posted ones the submit thread
/// did not; calls NVAPI refused.
static SLEEPS: AtomicU64 = AtomicU64::new(0);
static SLEPT_US: AtomicU64 = AtomicU64::new(0);
static LONGEST_US: AtomicU64 = AtomicU64::new(0);
static OF_A_TICK: AtomicU64 = AtomicU64::new(0);
static OF_THEIR_OWN: AtomicU64 = AtomicU64::new(0);
static NOT_BEGUN: AtomicU64 = AtomicU64::new(0);
static NOT_RUN: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);

fn mark(api: Backend, frame: u64, kind: Kind) {
    let given = match api {
        Backend::Streamline => crate::streamline::marker(kind as u32, frame),
        Backend::Nvapi(api) => {
            let mut marker = Marker { version: version::<Marker>(), frame, kind: kind as u32, reserved0: 0, reserved: [0; 56] };
            // SAFETY: the host device and a structure of the version it names.
            unsafe { (api.marker)(api.device as *mut c_void, &mut marker) == 0 }
        }
    };
    if !given {
        REFUSED.fetch_add(1, Relaxed);
    }
}

/// The title's update thread is about to run a game tick: the driver's
/// sleep, then the simulation of a new frame begins.
pub fn tick_begin() {
    let Some(api) = api() else { return };
    // Numbered first: Streamline's sleep is for the frame about to begin.
    let frame = number();
    {
        let _zone = larp_tracy::zone!("Reflex: the driver's sleep before the game tick");
        let before = Instant::now();
        let slept_ok = match api {
            Backend::Streamline => crate::streamline::reflex_sleep(frame),
            // SAFETY: the host device.
            Backend::Nvapi(api) => unsafe { (api.sleep)(api.device as *mut c_void) == 0 },
        };
        if !slept_ok {
            REFUSED.fetch_add(1, Relaxed);
        }
        let slept = before.elapsed().as_micros() as u64;
        crate::host::note_hitch_us(crate::host::HITCH_REFLEX, slept);
        SLEEPS.fetch_add(1, Relaxed);
        SLEPT_US.fetch_add(slept, Relaxed);
        LONGEST_US.fetch_max(slept, Relaxed);
    }
    TICK.store(frame, Relaxed);
    mark(api, frame, Kind::SimulationStart);
}

/// The game tick [`tick_begin`] opened has returned.
pub fn tick_end() {
    let frame = TICK.swap(0, Relaxed);
    if frame != 0
        && let Some(api) = api()
    {
        mark(api, frame, Kind::SimulationEnd);
    }
}

/// The update thread flips the frame heaps: the tick it is in has a frame
/// for the render thread. Outside a tick (the title's start and end) and at
/// a tick's second flip, nothing.
pub fn frame_built() {
    let frame = TICK.load(Relaxed);
    if frame != 0 && FLIPPED.swap(frame, Relaxed) != frame {
        let displaced = submitting().set_built(frame);
        if displaced {
            NOT_BEGUN.fetch_add(1, Relaxed);
        }
    }
}

/// The render thread posts a frame's token item, with the token the frame's
/// record has: 0 for a new frame, whose item the submit thread runs as the
/// origin event. A record that has its token is shown again with no origin
/// event; its present takes a number of its own.
pub fn frame_posted(token: u64) {
    let mut submitting = submitting();
    let built = submitting.take_built();
    if token != 0 {
        drop(submitting);
        if built != 0 {
            NOT_BEGUN.fetch_add(1, Relaxed);
        }
        return;
    }
    if !ACTIVE.load(Relaxed) {
        return;
    }
    let dropped = submitting.push_posted((built != 0).then_some(built));
    drop(submitting);
    if dropped > 0 {
        NOT_RUN.fetch_add(dropped, Relaxed);
    }
}

/// The title's submit thread begins a frame at the origin event: the oldest
/// posted one, or with none posted one of its own.
pub(crate) fn submit_begin() {
    let Some(api) = api() else { return };
    let (closed_prev, frame) = submitting().begin_submit(&LAST);
    if let Some(prev) = closed_prev {
        mark(api, prev, Kind::SubmitEnd);
    }
    mark(api, frame, Kind::SubmitStart);
}

/// The title presents: the frame its submission ends and its present
/// begins with, for [`present_end`]; 0 without the mode.
pub(crate) fn present_begin() -> u64 {
    let Some(api) = api() else { return 0 };
    let plan = submitting().begin_present(&LAST);
    if plan.ticked { &OF_A_TICK } else { &OF_THEIR_OWN }.fetch_add(1, Relaxed);
    if plan.had_submit {
        mark(api, plan.frame, Kind::SubmitEnd);
    }
    mark(api, plan.frame, Kind::PresentStart);
    PRESENTING.store(plan.frame, Relaxed);
    plan.frame
}

/// The present [`present_begin`] opened has been made.
pub(crate) fn present_end(frame: u64) {
    PRESENTING.store(0, Relaxed);
    if frame != 0
        && let Some(api) = api()
    {
        mark(api, frame, Kind::PresentEnd);
    }
}

/// The log's line of what was counted since the last, while the mode is on.
pub(crate) fn line() {
    if !ACTIVE.load(Relaxed) {
        return;
    }
    let sleeps = SLEEPS.swap(0, Relaxed);
    let slept = SLEPT_US.swap(0, Relaxed);
    tracing::debug!(
        "Reflex since the last line: {} sleeps before a game tick, {:.1} ms on average, the longest {:.1} ms; presents with a tick's frame number {} and with one of their own {}; built frames the render thread did not begin {} and posted ones the submit thread did not {}; calls refused {}",
        sleeps,
        slept as f64 / 1e3 / sleeps.max(1) as f64,
        LONGEST_US.swap(0, Relaxed) as f64 / 1e3,
        OF_A_TICK.swap(0, Relaxed),
        OF_THEIR_OWN.swap(0, Relaxed),
        NOT_BEGUN.swap(0, Relaxed),
        NOT_RUN.swap(0, Relaxed),
        REFUSED.swap(0, Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_applies_latest_request_and_keeps_streamline_promotion() {
        for mode in [Mode::Off, Mode::On, Mode::Boost] {
            let wanted = mode as u8;
            assert_eq!(effective(wanted, true, false, false), (Mode::Off as u8, true));
            assert_eq!(effective(wanted, true, true, false), (wanted, false));
            for force in [false, true] {
                assert_eq!(effective(wanted, false, force, false), (wanted, false));
                assert_eq!(effective(wanted, false, force, true), (wanted.max(Mode::On as u8), false));
            }
        }
    }

    #[test]
    fn steady_state_ticks_stay_consecutive_and_paired() {
        let counter = AtomicU64::new(0);
        let mut sub = Submitting::default();
        let mut presented = Vec::new();
        for _ in 0..8 {
            let tick = counter.fetch_add(1, Relaxed) + 1;
            assert!(!sub.set_built(tick));
            let built = sub.take_built();
            assert_eq!(built, tick);
            assert_eq!(sub.push_posted(Some(built)), 0);
            let (closed_prev, submit_id) = sub.begin_submit(&counter);
            assert_eq!(closed_prev, None);
            assert_eq!(submit_id, tick);
            let plan = sub.begin_present(&counter);
            assert_eq!(plan, PresentPlan { frame: tick, ticked: true, had_submit: true });
            presented.push(plan.frame);
        }
        assert_eq!(presented, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    }

    fn post_built(sub: &mut Submitting) {
        let built = sub.take_built();
        assert_ne!(built, 0);
        assert_eq!(sub.push_posted(Some(built)), 0);
    }

    #[test]
    fn non_origin_present_stays_monotonic_and_recovers_without_domino_desync() {
        let counter = AtomicU64::new(0);
        let mut sub = Submitting::default();

        // Update thread ticks 1..=3 ahead of submit/present: 1 posted, 2 built,
        // 3 currently ticking on update thread.
        let t1 = counter.fetch_add(1, Relaxed) + 1;
        assert!(!sub.set_built(t1));
        post_built(&mut sub);
        let t2 = counter.fetch_add(1, Relaxed) + 1;
        assert!(!sub.set_built(t2));
        let t3 = counter.fetch_add(1, Relaxed) + 1;

        // Re-present with `token != 0` arrives with no origin event (`current == None`).
        let re_present = sub.begin_present(&counter);
        assert!(!re_present.ticked);
        assert!(!re_present.had_submit);

        // In-flight ticks flush through submit + present without going backwards.
        let mut history = vec![re_present.frame];
        let (c1, s1) = sub.begin_submit(&counter);
        assert_eq!(c1, None);
        assert!(s1 > re_present.frame);
        let p1 = sub.begin_present(&counter);
        assert!(p1.frame > *history.last().unwrap());
        assert_eq!(p1.frame, s1);
        assert!(p1.had_submit);
        history.push(p1.frame);

        post_built(&mut sub); // posts t2
        let (_, s2) = sub.begin_submit(&counter);
        let p2 = sub.begin_present(&counter);
        assert!(s2 > p1.frame);
        assert_eq!(p2.frame, s2);
        history.push(p2.frame);

        assert!(!sub.set_built(t3));
        post_built(&mut sub); // posts t3
        let (_, s3) = sub.begin_submit(&counter);
        let p3 = sub.begin_present(&counter);
        assert!(s3 > p2.frame);
        assert_eq!(p3.frame, s3);
        history.push(p3.frame);

        // A new tick started after the disturbance recovers `ticked == true`
        // rather than cascading into permanent domino desync.
        let t4 = counter.fetch_add(1, Relaxed) + 1;
        assert!(!sub.set_built(t4));
        post_built(&mut sub);
        let (_, s4) = sub.begin_submit(&counter);
        let p4 = sub.begin_present(&counter);
        assert_eq!(s4, t4);
        assert_eq!(p4, PresentPlan { frame: t4, ticked: true, had_submit: true });
        history.push(p4.frame);

        assert!(history.windows(2).all(|w| w[0] < w[1]), "non-monotonic presents: {history:?}");
    }

    #[test]
    fn unticked_frame_posted_during_active_tick_stays_monotonic() {
        let counter = AtomicU64::new(10);
        let mut sub = Submitting::default();

        // Update thread began tick 11 (not yet built). Meanwhile render thread
        // posts an unticked frame (`built == 0`), then update builds & posts 11.
        let t11 = counter.fetch_add(1, Relaxed) + 1;
        assert_eq!(sub.push_posted(None), 0);
        assert!(!sub.set_built(t11));
        post_built(&mut sub);

        let (_, s1) = sub.begin_submit(&counter);
        let p1 = sub.begin_present(&counter);
        let (_, s2) = sub.begin_submit(&counter);
        let p2 = sub.begin_present(&counter);
        assert!(s1 < s2);
        assert_eq!(p1.frame, s1);
        assert_eq!(p2.frame, s2);
        assert!(!p1.ticked);

        let t_next = counter.fetch_add(1, Relaxed) + 1;
        assert!(!sub.set_built(t_next));
        post_built(&mut sub);
        let (_, s3) = sub.begin_submit(&counter);
        let p3 = sub.begin_present(&counter);
        assert!(p2.frame < s3);
        assert_eq!(p3, PresentPlan { frame: t_next, ticked: true, had_submit: true });
    }

    #[test]
    fn submit_before_frame_posted_stays_monotonic() {
        let counter = AtomicU64::new(20);
        let mut sub = Submitting::default();

        // Ticked frame 21 is waiting in `built` when `submit_begin` runs with
        // an empty `posted` queue, then `frame_posted` runs afterward.
        let t21 = counter.fetch_add(1, Relaxed) + 1;
        assert!(!sub.set_built(t21));
        let (_, s_unposted) = sub.begin_submit(&counter);
        let p_unposted = sub.begin_present(&counter);
        assert_eq!(p_unposted, PresentPlan { frame: s_unposted, ticked: false, had_submit: true });

        post_built(&mut sub);
        let (_, s_stale) = sub.begin_submit(&counter);
        let p_stale = sub.begin_present(&counter);
        assert!(s_stale > p_unposted.frame);
        assert_eq!(p_stale.frame, s_stale);

        let t22 = counter.fetch_add(1, Relaxed) + 1;
        assert!(!sub.set_built(t22));
        post_built(&mut sub);
        let (_, s22) = sub.begin_submit(&counter);
        let p22 = sub.begin_present(&counter);
        assert_eq!(s22, t22);
        assert!(p22.frame > p_stale.frame);
        assert!(p22.ticked);
    }

    #[test]
    fn loading_screen_burst_then_gameplay_resumes_ticked_ids() {
        let counter = AtomicU64::new(0);
        let mut sub = Submitting::default();
        let mut last = 0;

        for i in 0..25 {
            if i % 3 == 0 {
                // Non-origin re-present without submit_begin.
                let plan = sub.begin_present(&counter);
                assert!(!plan.had_submit);
                assert!(!plan.ticked);
                assert!(plan.frame > last);
                last = plan.frame;
            } else {
                assert_eq!(sub.push_posted(None), 0);
                let (_, submit_id) = sub.begin_submit(&counter);
                assert!(submit_id > last);
                let plan = sub.begin_present(&counter);
                assert!(plan.had_submit);
                assert_eq!(plan.frame, submit_id);
                last = plan.frame;
            }
        }

        // Entering gameplay: consecutive ticks immediately carry `ticked == true`
        // and `+1` cadence.
        let mut gameplay = Vec::new();
        for _ in 0..5 {
            let t = counter.fetch_add(1, Relaxed) + 1;
            assert!(!sub.set_built(t));
            post_built(&mut sub);
            let (_, s) = sub.begin_submit(&counter);
            let p = sub.begin_present(&counter);
            assert!(p.ticked);
            assert!(p.had_submit);
            assert_eq!(s, t);
            assert!(p.frame > last);
            last = p.frame;
            gameplay.push(p.frame);
        }
        assert!(gameplay.windows(2).all(|w| w[1] == w[0] + 1), "non-consecutive gameplay IDs: {gameplay:?}");
    }

    #[test]
    fn double_submit_closes_previous_submission_before_opening_next() {
        let counter = AtomicU64::new(0);
        let mut sub = Submitting::default();

        let t1 = counter.fetch_add(1, Relaxed) + 1;
        assert!(!sub.set_built(t1));
        post_built(&mut sub);
        let (closed1, s1) = sub.begin_submit(&counter);
        assert_eq!(closed1, None);
        assert_eq!(s1, t1);

        // Next origin event arrives before `t1` presented: caller receives `Some(t1)`
        // to emit `SubmitEnd(t1)` before `SubmitStart(t2)`.
        let t2 = counter.fetch_add(1, Relaxed) + 1;
        assert!(!sub.set_built(t2));
        post_built(&mut sub);
        let (closed2, s2) = sub.begin_submit(&counter);
        assert_eq!(closed2, Some(t1));
        assert_eq!(s2, t2);
        let p2 = sub.begin_present(&counter);
        assert_eq!(p2, PresentPlan { frame: t2, ticked: true, had_submit: true });
    }
}
