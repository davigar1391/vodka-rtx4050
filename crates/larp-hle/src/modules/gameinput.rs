//! `gameinput.dll`: input devices from the host. The title gets two: one
//! gamepad and the keyboard, both connected from the start to the end.
//!
//! The host's pads (host slots 0-3) come from SDL3 when its DLL is there
//! and starts (`sdl`: XInput's pads and the DualShock 4 and DualSense
//! too), else from XInput (`host`). Every poll they are joined into the one
//! gamepad ([`merged`]), with the keyboard's and mouse's stand-in presses
//! on top (`FALLBACK_BUTTONS`, or `mnk` with a bindings file). The title
//! is one player's: which host slot a pad sits in, what else the host lists
//! as a pad ahead of it (a keyboard's analog-joystick interface, a virtual
//! pad), and a pad that sleeps, goes and comes back in another slot are
//! then nothing the title has to follow: its device never changes.
//!
//! A poll thread turns host state into readings (a new one per change).
//! `LARP_INPUT_SCRIPT` plays a script of presses on host slot 0 (`script`).
#![allow(non_snake_case)]
// Title code calls these through the objects, passing pointers the real API
// would trust.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ops::Deref;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use super::xasync::{E_INVALIDARG, E_NOTIMPL};
use super::xgameruntime::{HRESULT, S_OK};
use crate::{HleExport, HleModule};

mod feedback;
mod haptics;
pub(crate) mod menumouse;
pub mod mnk;
pub mod playstation;
mod ps5_trigger;
mod taps;
mod touchpad;
use feedback::{Feedback, Motors};
pub(crate) use mnk::aim_settings;

/// The F10 settings menu has the input.
pub(crate) fn f10_open() -> bool {
    mnk::MENU_OPEN.load(Ordering::Relaxed)
}
mod script;
mod sdl;
mod stats;

/// The documented errors.
pub const DEVICE_DISCONNECTED: HRESULT = 0x838A_0001_u32 as i32;
pub const DEVICE_NOT_FOUND: HRESULT = 0x838A_0002_u32 as i32;
pub const READING_NOT_FOUND: HRESULT = 0x838A_0003_u32 as i32;
pub const REFERENCE_TOO_OLD: HRESULT = 0x838A_0004_u32 as i32;
const E_NOINTERFACE: HRESULT = 0x8000_4002_u32 as i32;

/// Input kinds (bits) our devices have.
const KEYBOARD_KIND: u32 = 0x10;
const GAMEPAD_KIND: u32 = 0x4_0000;
/// Device status of a connected device: connected, input enabled.
const STATUS_CONNECTED: u32 = 0x3;
const ASYNC_ENUMERATION: u32 = 1;

/// Gamepad buttons; the title maps each bit to one of its pad buttons.
const MENU: u32 = 0x1;
const VIEW: u32 = 0x2;
const A: u32 = 0x4;
const B: u32 = 0x8;
const X: u32 = 0x10;
const Y: u32 = 0x20;
const UP: u32 = 0x40;
const DOWN: u32 = 0x80;
const LEFT: u32 = 0x100;
const RIGHT: u32 = 0x200;
const LEFT_SHOULDER: u32 = 0x400;
const RIGHT_SHOULDER: u32 = 0x800;
const LEFT_STICK: u32 = 0x1000;
const RIGHT_STICK: u32 = 0x2000;

/// Host pad slots: what the host's source lists, joined into [`PAD`].
const PADS: usize = 4;
/// The title's devices: the gamepad, the keyboard.
const PAD: usize = 0;
const KEYBOARD: usize = 1;
const DEVICES: usize = 2;

/// Readings kept per device for next/previous lookups.
const HISTORY: usize = 32;
const POLL: Duration = Duration::from_millis(8);

/// The keyboard's stand-in gamepad (virtual key, button); README lists it.
/// Sticks: W/A/S/D left, I/J/K/L right; triggers Z and C.
const FALLBACK_BUTTONS: [(u8, u32); 14] = [
    (0x1B, MENU), // Esc
    (0x09, VIEW), // Tab
    (0x0D, A),    // Enter
    (0x08, B),    // Backspace
    (b'X', X),
    (b'Y', Y),
    (0x26, UP), // arrows
    (0x28, DOWN),
    (0x25, LEFT),
    (0x27, RIGHT),
    (b'Q', LEFT_SHOULDER),
    (b'E', RIGHT_SHOULDER),
    (b'F', LEFT_STICK),
    (b'H', RIGHT_STICK),
];

/// A gamepad reading: triggers 0 to 1, sticks -1 to 1 (up positive).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct PadState {
    buttons: u32,
    left_trigger: f32,
    right_trigger: f32,
    left_x: f32,
    left_y: f32,
    right_x: f32,
    right_y: f32,
}

impl PadState {
    /// Whether anything on the pad is pressed or held off its rest.
    fn pressed(&self) -> bool {
        self.buttons != 0
            || [self.left_trigger, self.right_trigger, self.left_x, self.left_y, self.right_x, self.right_y]
                .iter()
                .any(|v| v.abs() > 0.25)
    }
}

/// The kind of device the player used last, for live auto-switching prompts
/// (`LARP_PROMPTS=auto`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LastInput {
    /// A key, a mouse button/wheel, or deliberate mouse movement.
    KeyboardMouse,
    /// An Xbox / generic host pad read through XInput or SDL.
    Pad,
    /// A DualSense / DualSense Edge / DualShock 4 read over native HID or SDL.
    PlayStationPad,
}

/// [`LastInput`] encoded as a u8; 0 until any input is seen.
static LAST_INPUT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

impl LastInput {
    const fn code(self) -> u8 {
        match self {
            Self::KeyboardMouse => 1,
            Self::Pad => 2,
            Self::PlayStationPad => 3,
        }
    }

    const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::KeyboardMouse),
            2 => Some(Self::Pad),
            3 => Some(Self::PlayStationPad),
            _ => None,
        }
    }
}

/// Returns `true` if any XInput controller (Xbox / XInput-compatible pad) is
/// currently connected on slots 0..4. Used at startup so auto-switching prompts
/// pick Xbox icons as the base icon movie instead of keyboard key caps.
pub fn xinput_connected() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
        for slot in 0..4u32 {
            // SAFETY: plain-data struct zeroed and filled by XInputGetState.
            let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
            if unsafe { XInputGetState(slot, &mut state) } == 0 {
                return true;
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Installs the DualSense adaptive-trigger, R2 vehicle notch, PS5 rumble curve,
/// dynamic light bar and USB PadHaptics hooks (ported from larpcity/larp
/// #1525/#1380/#1672). Call once the title is mapped, before it runs.
pub fn install_dualsense_triggers() {
    #[cfg(windows)]
    {
        playstation::install_hook();
        haptics::install();
    }
}

/// Stops rumble and releases DualSense adaptive triggers on all open
/// PlayStation pads (larpcity/larp#875); `true` when a pad was told to.
pub fn stop_playstation_rumble() -> bool {
    #[cfg(windows)]
    {
        playstation::stop_rumble()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Releases DualSense adaptive triggers, stops rumble on PlayStation pads and
/// stops USB PadHaptics. Safe from any exit path, more than once.
pub fn shutdown() {
    #[cfg(windows)]
    {
        haptics::stop();
        playstation::stop_rumble();
    }
}

// Feedback starts enabled. Keep the title's last valid strength separate
// from the temporary keyboard mute, and serialize both kinds of change.
static FEEDBACK_STRENGTH: Mutex<u32> = Mutex::new(10);

fn effective_feedback(strength: u32, input: Option<LastInput>) -> u32 {
    if input == Some(LastInput::KeyboardMouse) { 0 } else { strength }
}

/// A slider change: saves a valid `strength` and gives the level to apply
/// for the current input; `None` for an out-of-range value, which is ignored.
fn slider_feedback(saved: &mut u32, strength: u32, input: Option<LastInput>) -> Option<u32> {
    if strength > 10 {
        return None;
    }
    *saved = strength;
    Some(effective_feedback(strength, input))
}

/// An input switch: the level to apply, or `None` when the source is unchanged.
fn switch_feedback(saved: u32, last: Option<LastInput>, input: LastInput) -> Option<u32> {
    (last != Some(input)).then(|| effective_feedback(saved, Some(input)))
}

pub(crate) fn set_feedback_strength(strength: u32) {
    let mut saved = lock(&FEEDBACK_STRENGTH);
    if let Some(level) = slider_feedback(&mut saved, strength, last_input()) {
        feedback::set_feedback_strength(level);
    }
}

pub(crate) fn note_input(input: LastInput) {
    if last_input() == Some(input) {
        return;
    }
    let saved = lock(&FEEDBACK_STRENGTH);
    let level = switch_feedback(*saved, last_input(), input);
    LAST_INPUT.store(input.code(), Ordering::Relaxed);
    if let Some(level) = level {
        feedback::set_feedback_strength(level);
    }
}

#[test]
fn keyboard_mutes_feedback_without_overriding_the_title_slider() {
    for strength in 0..=10 {
        assert_eq!(effective_feedback(strength, Some(LastInput::KeyboardMouse)), 0);
        for source in [None, Some(LastInput::Pad), Some(LastInput::PlayStationPad)] {
            assert_eq!(effective_feedback(strength, source), strength);
        }
    }
}

#[test]
fn feedback_follows_input_switches_and_slider_changes() {
    use LastInput::{KeyboardMouse as Kbm, Pad, PlayStationPad as Ps};
    // The same transitions as note_input and set_feedback_strength, with
    // the applied level recorded instead of sent to the hardware.
    struct Sim {
        saved: u32,
        last: Option<LastInput>,
    }
    impl Sim {
        fn input(&mut self, input: LastInput) -> Option<u32> {
            let level = switch_feedback(self.saved, self.last, input);
            self.last = Some(input);
            level
        }
        fn slider(&mut self, strength: u32) -> Option<u32> {
            slider_feedback(&mut self.saved, strength, self.last)
        }
    }
    let mut sim = Sim { saved: 10, last: None };
    // Before any input the slider applies as before.
    assert_eq!(sim.slider(7), Some(7));
    assert_eq!(sim.input(Ps), Some(7));
    assert_eq!(sim.input(Ps), None);
    assert_eq!(sim.input(Kbm), Some(0));
    assert_eq!(sim.input(Kbm), None);
    // A slider change while muted is kept but not applied.
    assert_eq!(sim.slider(3), Some(0));
    assert_eq!(sim.slider(11), None);
    assert_eq!(sim.input(Pad), Some(3));
    // Zero is a valid level and survives a keyboard round trip.
    assert_eq!(sim.slider(0), Some(0));
    assert_eq!(sim.input(Kbm), Some(0));
    assert_eq!(sim.input(Ps), Some(0));
    assert_eq!(sim.slider(10), Some(10));
    assert_eq!(sim.input(Kbm), Some(0));
    assert_eq!(sim.input(Pad), Some(10));
}

#[test]
fn note_input_and_slider_changes_reach_the_feedback_gate() {
    use LastInput::{KeyboardMouse as Kbm, Pad, PlayStationPad as Ps};

    // The real entry points share process-wide state (last input, saved
    // strength, feedback generation), so run in a child process like
    // haptics::tests::title_slider_mutes_all_feedback_and_discards_pending_data.
    // This fixture opens no hardware devices.
    const CHILD: &str = "LARP_TEST_FEEDBACK_WIRING";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed;"),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let enabled = || Feedback::current().enabled();
    set_feedback_strength(7);
    assert!(enabled(), "slider 7 before any input");
    // Fails if note_input stops applying the muted level.
    note_input(Kbm);
    assert!(!enabled(), "keyboard mutes");
    // A slider change while muted is kept but not applied.
    set_feedback_strength(9);
    assert!(!enabled(), "slider change while muted");
    note_input(Ps);
    assert!(enabled(), "pad restores the saved strength");
    // Fails if set_feedback_strength stops applying the title's slider.
    set_feedback_strength(0);
    assert!(!enabled(), "slider 0 mutes on a pad");
    note_input(Kbm);
    note_input(Pad);
    assert!(!enabled(), "zero survives a keyboard round trip");
    set_feedback_strength(11);
    assert!(!enabled(), "out-of-range slider is ignored");
    set_feedback_strength(5);
    assert!(enabled(), "slider 5 on a pad");
}

/// The kind of device the player used last; `None` until any input is seen.
pub fn last_input() -> Option<LastInput> {
    LastInput::from_code(LAST_INPUT.load(Ordering::Relaxed))
}

/// A pad of the host's (not the script, not the keyboard) has pressed
/// something since the start.
static HOST_PAD_USED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Per host slot: the times the host's state for it changed (its packet
/// number), since the last report.
static HOST_PACKETS: [AtomicU64; PADS] = [const { AtomicU64::new(0) }; PADS];
/// Per host slot: by how much its packet number rose, since the last
/// report (above [`HOST_PACKETS`]: the host's state changed more than once
/// between two polls).
static HOST_PACKET_STEPS: [AtomicU64; PADS] = [const { AtomicU64::new(0) }; PADS];

/// Raw host diagnostics for either source. A packet can belong to a pad
/// excluded by input selection, so it must never change the active device.
#[derive(Default)]
struct Packets {
    /// The packet number last seen per slot.
    packet: [Option<u32>; PADS],
    /// Per slot, what was down when last read: XInput's button bits, and
    /// above them the two triggers past half way.
    down: [u32; PADS],
}

impl Packets {
    /// A read of `slot`: its packet number (a count of the host state's
    /// changes) and what is down (in [`Packets::down`]'s layout).
    fn read(&mut self, slot: usize, packet: u32, down: u32) {
        let steps = self.packet[slot].map_or(0, |before| packet.wrapping_sub(before));
        if self.packet[slot] != Some(packet) {
            self.packet[slot] = Some(packet);
            HOST_PACKETS[slot].fetch_add(1, Ordering::Relaxed);
            HOST_PACKET_STEPS[slot].fetch_add(u64::from(steps), Ordering::Relaxed);
        }
        // A line per press and release, with the log's own time: beside
        // the kernel's time for the same event (`evtest` on the pad) it
        // gives the delay below this read.
        if down != self.down[slot] {
            tracing::debug!(
                "input edge: host slot {slot} buttons {:#06x} -> {:#06x}, triggers down (left, right) {:?} -> {:?}, \
                 packet number up {steps}",
                self.down[slot] & 0xffff,
                down & 0xffff,
                (self.down[slot] >> 16 & 1, self.down[slot] >> 17 & 1),
                (down >> 16 & 1, down >> 17 & 1),
            );
            self.down[slot] = down;
        }
    }

    /// `slot` was found empty: the next pad there starts a count of its own.
    fn gone(&mut self, slot: usize) {
        self.packet[slot] = None;
    }
}

/// One key held down: scan code (0xE0xx when extended), character, key.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct KeyState {
    scan_code: u32,
    code_point: u32,
    virtual_key: u8,
    dead_key: bool,
}

const _: () = assert!(size_of::<KeyState>() == 12 && size_of::<PadState>() == 28);

/// The host's input.
trait Source: Send {
    /// State and connection ID from the same sample. XInput only identifies the slot.
    fn pad(&mut self, slot: usize) -> Option<(PadState, u32)>;
    /// Whether the pad in host slot `slot` is a PlayStation controller.
    fn pad_is_playstation(&self, _slot: usize) -> bool {
        false
    }
    /// Overlay the script after sampling host activity. Report its own B even during overlap.
    fn apply_script(&mut self, _slot_zero: &mut Option<PadState>) -> bool {
        false
    }
    /// Keys held down; none while the title's window lacks focus.
    fn keys(&mut self) -> Vec<KeyState>;
    /// What sets a pad's motor speeds on the host (slot; low frequency,
    /// left; high frequency, right). Apart from the source: the host's call
    /// can block, and must not hold up the readings.
    fn rumbler(&self) -> Rumbler;
}

type Rumbler = Box<dyn FnMut(usize, Motors) + Send>;

fn fallback(keys: &[KeyState]) -> PadState {
    let on = |vk: u8| {
        if keys.iter().any(|k| k.virtual_key == vk) {
            1.0
        } else {
            0.0
        }
    };
    PadState {
        buttons: FALLBACK_BUTTONS
            .iter()
            .filter(|(vk, _)| on(*vk) != 0.0)
            .fold(0, |all, (_, bit)| all | bit),
        left_trigger: on(b'Z'),
        right_trigger: on(b'C'),
        left_x: on(b'D') - on(b'A'),
        left_y: on(b'W') - on(b'S'),
        right_x: on(b'L') - on(b'J'),
        right_y: on(b'I') - on(b'K'),
    }
}

/// The host's pads as one: every button held on any of them, each trigger
/// its furthest press, each stick the one pushed furthest. It is how the
/// title itself joins the devices of one player, so a second pad in the
/// player's hands, or lying on the desk, acts as it would there.
fn merged(pads: &[Option<PadState>]) -> PadState {
    let reach = |x: f32, y: f32| x * x + y * y;
    let mut all = PadState::default();
    for pad in pads.iter().flatten() {
        all.buttons |= pad.buttons;
        all.left_trigger = all.left_trigger.max(pad.left_trigger);
        all.right_trigger = all.right_trigger.max(pad.right_trigger);
        if reach(pad.left_x, pad.left_y) > reach(all.left_x, all.left_y) {
            (all.left_x, all.left_y) = (pad.left_x, pad.left_y);
        }
        if reach(pad.right_x, pad.right_y) > reach(all.right_x, all.right_y) {
            (all.right_x, all.right_y) = (pad.right_x, pad.right_y);
        }
    }
    all
}

/// A pad with the keyboard's stand-in state on top: its buttons added, and
/// a trigger or stick the keys drive taking the keys' value while held.
fn with_keys(pad: PadState, keys: &PadState) -> PadState {
    let or = |pad: f32, key: f32| if key != 0.0 { key } else { pad };
    PadState {
        buttons: pad.buttons | keys.buttons,
        left_trigger: or(pad.left_trigger, keys.left_trigger),
        right_trigger: or(pad.right_trigger, keys.right_trigger),
        left_x: or(pad.left_x, keys.left_x),
        left_y: or(pad.left_y, keys.left_y),
        right_x: or(pad.right_x, keys.right_x),
        right_y: or(pad.right_y, keys.right_y),
    }
}

/// The performance panel's key, F9 (`larp_gpu::overlay::perf`): each
/// press shows or hides the panel. The title is not given the key.
fn perf_key(mut keys: Vec<KeyState>) -> Vec<KeyState> {
    const F9: u8 = 0x78;
    static HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let held = keys.iter().any(|k| k.virtual_key == F9);
    if HELD.swap(held, Ordering::Relaxed) != held && held {
        larp_gpu::overlay::perf::toggle();
    }
    keys.retain(|k| k.virtual_key != F9);
    keys
}

/// Diagnostics: F6 captures the next frame with its targets
/// (`larp_gpu::capture::key`); F8, while the pass recorder is on
/// (`larp_gpu::passrec`), starts or stops its continuous recording. The
/// title is not given a key taken here.
#[cfg(feature = "diagnostics")]
fn record_keys(mut keys: Vec<KeyState>) -> Vec<KeyState> {
    const KEYS: [u8; 2] = [0x75, 0x77];
    static HELD: [std::sync::atomic::AtomicBool; 2] = [const { std::sync::atomic::AtomicBool::new(false) }; 2];
    let taken = [true, larp_gpu::passrec::on()];
    for (i, key) in KEYS.into_iter().enumerate() {
        if !taken[i] {
            continue;
        }
        let held = keys.iter().any(|k| k.virtual_key == key);
        if HELD[i].swap(held, Ordering::Relaxed) != held && held {
            if i == 0 {
                larp_gpu::capture::key();
            } else {
                larp_gpu::passrec::key();
            }
        }
    }
    keys.retain(|k| !KEYS.iter().zip(taken).any(|(&key, taken)| taken && k.virtual_key == key));
    keys
}

// Adapted from readmet3xt-lab/Beer-by-Foxhound 58ac30e (GPL-3.0-or-later).
// Require both buttons on one routed pad. Report the held action just like
// F10 so the menu owns the rising edge and the hold after closing.
fn menu_chord(pads: &[Option<PadState>; PADS], hid: Option<PadState>) -> bool {
    pads.iter().chain([&hid]).flatten().any(|pad| pad.buttons & (VIEW | MENU) == (VIEW | MENU))
}

/// Menu inputs held on the host's pads (joined) and keyboard.
fn menu_held(pad: &PadState, keys: &[KeyState], back: u32, chord: bool) -> u32 {
    use crate::settings as menu;
    // Virtual keys: F10, F7, the arrows, Enter, Escape, Tab, Page Up, Page Down.
    const KEYS: [(u8, u32); 11] = [
        (0x79, menu::TOGGLE),
        (0x76, menu::FIRST_PERSON),
        (0x26, menu::UP),
        (0x28, menu::DOWN),
        (0x25, menu::LEFT),
        (0x27, menu::RIGHT),
        (0x0D, menu::CONFIRM),
        (0x1B, menu::BACK),
        (0x09, menu::NEXT_PAGE),
        (0x21, menu::PREV_PAGE),
        (0x22, menu::NEXT_PAGE),
    ];
    const BUTTONS: [(u32, u32); 7] = [
        (UP, menu::UP),
        (DOWN, menu::DOWN),
        (LEFT, menu::LEFT),
        (RIGHT, menu::RIGHT),
        (A, menu::CONFIRM),
        (LEFT_SHOULDER, menu::PREV_PAGE),
        (RIGHT_SHOULDER, menu::NEXT_PAGE),
    ];
    let mut held = KEYS
        .iter()
        .filter(|(vk, _)| keys.iter().any(|k| k.virtual_key == *vk))
        .fold(0, |all, (_, action)| all | action);
    held |= BUTTONS.iter().filter(|(bit, _)| pad.buttons & bit != 0).fold(0, |all, (_, action)| all | action);
    // The left stick as a d-pad.
    for (on, action) in [(pad.left_y > 0.5, menu::UP), (pad.left_y < -0.5, menu::DOWN), (pad.left_x < -0.5, menu::LEFT), (pad.left_x > 0.5, menu::RIGHT)] {
        if on {
            held |= action;
        }
    }
    if chord {
        held |= menu::TOGGLE;
    }
    held | back
}

#[test]
fn view_and_menu_have_the_same_toggle_edges_as_f10() {
    use crate::settings::TOGGLE;
    let pad = |buttons| Some(PadState { buttons, ..Default::default() });
    let mut pads = [None; PADS];
    pads[0] = pad(VIEW);
    assert!(!menu_chord(&pads, pad(MENU)));
    assert!(menu_chord(&pads, pad(VIEW | MENU)));
    let both = VIEW | MENU;
    let mut previous = 0;
    let edges = [VIEW, MENU, both, both, both, VIEW, both, 0, both].map(|buttons| {
        pads[0] = pad(buttons);
        let held = menu_held(&pads[0].unwrap(), &[], 0, menu_chord(&pads, None));
        let keys = [KeyState { virtual_key: 0x79, ..Default::default() }];
        let f10 = if buttons == both { &keys[..] } else { &[] };
        assert_eq!(held, menu_held(&PadState::default(), f10, 0, false));
        let pressed = held & !previous;
        previous = held;
        pressed
    });
    assert_eq!(edges, [0, 0, TOGGLE, 0, 0, 0, TOGGLE, 0, TOGGLE]);
}

fn menu_back_buttons(pads: &[Option<PadState>; PADS], hid: Option<PadState>) -> u32 {
    const { assert!(PADS + 1 == crate::settings::BACK_PADS) }
    pads.iter().chain([&hid]).enumerate().fold(0, |bits, (slot, pad)| {
        if pad.is_some_and(|p| p.buttons & B != 0) {
            bits | (crate::settings::PAD_BACK << slot)
        } else {
            bits
        }
    })
}

/// Use only sources visible after routing. The script shares slot zero for gameplay.
fn menu_back(
    pads: &[Option<PadState>; PADS],
    host_ids: [u32; PADS],
    hid: Option<(u64, PadState)>,
    physical_zero: Option<PadState>,
    script_b: bool,
) -> crate::settings::BackPads {
    use crate::settings as menu;
    let mut back = menu::BackPads {
        held: menu_back_buttons(pads, hid.map(|(_, pad)| pad)),
        ..Default::default()
    };
    if script_b && pads[0].is_some() {
        back.held |= menu::SCRIPT_BACK;
        if physical_zero.is_none_or(|pad| pad.buttons & B == 0) {
            back.held &= !menu::PAD_BACK;
        }
    }
    back.ids[..PADS].copy_from_slice(&host_ids.map(u64::from));
    back.ids[PADS] = hid.map_or(0, |(id, _)| id);
    back
}

#[cfg(test)]
pub(crate) fn back_sample(
    native: bool,
    host: Option<(u32, bool)>,
    script_b: bool,
    reports: &[(u64, bool)],
) -> crate::settings::BackPads {
    use playstation::Mode;
    let mode = if native { Mode::Native } else { Mode::Both };
    let pad = |down| PadState { buttons: if down { B } else { 0 }, ..Default::default() };
    let mut pads = [None; PADS];
    let mut ids = [0; PADS];
    ids[0] = host.map_or(0, |(id, _)| id);
    let physical_zero = host.map(|(_, down)| pad(down));
    pads[0] = physical_zero;
    let ps_slots = [false; PADS];
    let sampled = AutoHid::default().sample(mode, &pads, &ps_slots, |out| {
        out.extend(reports.iter().map(|&(id, down)| (id, pad(down))));
    });
    let hid = sampled.first().copied();
    let state = hid.map(|(_, pad)| pad);
    let activity = host_activity(&pads, &ps_slots);
    if script_b {
        pads[0] = Some(pad(true));
    }
    let _ = select_host_pads(mode, &mut pads, activity, state);
    let joined = joined_input(mode, &pads, state);
    let back = menu_back(&pads, ids, hid, physical_zero, script_b);
    assert_eq!(back.held != 0, joined.buttons & B != 0);
    back
}

#[test]
fn menu_back_sources_remain_distinct() {
    use crate::settings as menu;
    let esc = [KeyState { virtual_key: 0x1B, ..KeyState::default() }];
    let pad = PadState { buttons: B, ..PadState::default() };
    let mut pads = [None; PADS];
    assert_eq!(menu_held(&PadState::default(), &esc, menu_back_buttons(&pads, None), false), menu::BACK);
    pads[0] = Some(pad);
    assert_eq!(menu_held(&pad, &[], menu_back_buttons(&pads, None), false), menu::PAD_BACK);
    assert_eq!(menu_held(&pad, &esc, menu_back_buttons(&pads, None), false), menu::BACK | menu::PAD_BACK);
    pads[2] = Some(pad);
    assert_eq!(menu_back_buttons(&pads, Some(pad)), menu::PAD_BACK * 0b10101);
    pads[0] = None;
    assert_eq!(menu_back_buttons(&pads, None), menu::PAD_BACK << 2);
}

// B is joined across devices. Leave it down if any visible source is a
// fresh press, including a script sharing slot zero with a physical pad.
fn filter_menu_input(pad: &mut PadState, keys: &mut Vec<KeyState>, back: u32, closing: u32) {
    keys.retain(|key| key.virtual_key != 0x76 && !mnk::closing_key(key.virtual_key, closing));
    if back != 0 && back & !closing == 0 {
        pad.buttons &= !B;
    }
}

/// While the settings menu takes the input the title gets a pad at rest and no keys.
fn menu_input(
    mut pad: PadState,
    mut keys: Vec<KeyState>,
    back: crate::settings::BackPads,
    chord: bool,
) -> (PadState, Vec<KeyState>) {
    let held = menu_held(&pad, &keys, back.held, chord);
    let anything = !keys.is_empty() || pad.pressed();
    let raw_vks: Vec<u8> = keys.iter().map(|k| k.virtual_key).collect();
    let (taken, closing) = crate::settings::input_with_pad_ids(held, anything, &raw_vks, back.ids);
    filter_menu_input(&mut pad, &mut keys, back.held, closing);
    if chord && closing & crate::settings::TOGGLE != 0 {
        pad.buttons &= !(VIEW | MENU);
    }
    mnk::CLOSING_INPUTS.store(closing, Ordering::Release);
    mnk::MENU_OPEN.store(taken, Ordering::Release);
    mnk::update_pad_cursor(pad.pressed(), !raw_vks.is_empty());
    let holding = larp_gpu::pipeline::holding_input();
    larp_gpu::framewarp::set_menu_locked(taken || holding);
    if taken {
        (PadState::default(), Vec::new())
    } else {
        if !holding {
            if larp_gpu::framewarp::active() {
                larp_gpu::framewarp::set_vehicle(!matches!(crate::vehicle::seat(), crate::vehicle::Seat::None));
            }
            larp_gpu::framewarp::record_stick(pad.right_x, pad.right_y);
        }
        (pad, keys)
    }
}

#[test]
fn closing_menu_filters_only_continuous_closing_inputs() {
    use crate::settings::{BACK, PAD_BACK, SCRIPT_BACK, TOGGLE};
    let filter = |back, closing| {
        let mut keys = [0x79, 0x1b, b'W', 0x76].map(|virtual_key| KeyState {
            virtual_key, ..Default::default()
        }).to_vec();
        let mut pad = PadState { buttons: A | B, left_y: 0.8, ..Default::default() };
        filter_menu_input(&mut pad, &mut keys, back, closing);
        assert_eq!(pad.left_y, 0.8);
        (pad.buttons, keys.into_iter().map(|key| key.virtual_key).collect::<Vec<_>>())
    };
    assert_eq!(filter(PAD_BACK, TOGGLE), (A | B, vec![0x1b, b'W']));
    assert_eq!(filter(PAD_BACK, BACK), (A | B, vec![0x79, b'W']));
    assert_eq!(filter(PAD_BACK, BACK | PAD_BACK), (A, vec![0x79, b'W']));
    for other in [PAD_BACK << 1, PAD_BACK << 4, SCRIPT_BACK] {
        assert_eq!(filter(PAD_BACK | other, PAD_BACK).0, A | B);
        assert_eq!(filter(PAD_BACK | other, PAD_BACK | other).0, A);
    }
    assert_eq!(filter(PAD_BACK, 0), (A | B, vec![0x79, 0x1b, b'W']));
}

/// A virtual Xbox pad may translate A to B or to a trigger (#309). Keep
/// recent host edges even before the first HID report. A steady pedal or
/// stick is not evidence of a remap.
#[derive(Default)]
struct HostOverlap {
    previous: Option<PadState>,
    rest: [f32; 2],
    recent: u8,
}

impl HostOverlap {
    fn sample(&mut self, pad: PadState) -> bool {
        let previous = self.previous.replace(pad);
        // The first reading establishes the resting level (some pedals
        // report 1.0 at rest). Ignore jitter below the activity threshold.
        if previous.is_none() {
            self.rest = [pad.left_trigger, pad.right_trigger];
        }
        let trigger = |old: f32, new: f32| (new - old).abs() > 0.25 || (old <= 0.25 && new > 0.25);
        let pressed = pad.buttons & !previous.unwrap_or_default().buttons != 0
            || previous.is_some_and(|old| {
                trigger(old.left_trigger, pad.left_trigger) || trigger(old.right_trigger, pad.right_trigger)
            });
        self.recent = if pressed { 2 } else { self.recent.saturating_sub(1) };
        pressed
    }

    fn held(&self, pad: PadState) -> bool {
        pad.buttons != 0
            || pad.left_trigger - self.rest[0] > 0.25
            || pad.right_trigger - self.rest[1] > 0.25
    }
}

/// Wait two polls (normally 16 ms) for a host translation of a new
/// button or trigger press. A rejected edge cannot reappear until release.
/// Accepted holds track the live value. Sticks never enter this filter.
#[derive(Default)]
struct HidPresses {
    down: u32,
    held: u32,
    pending: [u32; 2],
    tap: u32,
    peaks: [f32; 2],
    output: [f32; 2],
}

impl HidPresses {
    // The two bits above the GameInput buttons track trigger edges.
    const L2: u32 = 1 << 14;
    const R2: u32 = 1 << 15;

    fn host_owns_trigger(&self) -> bool {
        let accepted_or_pending = self.held | self.pending[0] | self.pending[1];
        self.down & (Self::L2 | Self::R2) & !accepted_or_pending != 0
    }

    fn sample(&mut self, pad: &mut PadState, host: bool, overlap: bool) {
        let down = pad.buttons
            | if pad.left_trigger > 0.0 { Self::L2 } else { 0 }
            | if pad.right_trigger > 0.0 { Self::R2 } else { 0 };
        let previous = std::mem::replace(&mut self.down, down);
        let rising = down & !previous;
        // Slow squeezes can spend several polls below the activity threshold
        // before a remapper fires. Start the same two-poll check at the first
        // active sample. Never revive a press already claimed by the host.
        let mut activated = 0;
        if host {
            for (i, (bit, level)) in [(Self::L2, pad.left_trigger), (Self::R2, pad.right_trigger)].into_iter().enumerate() {
                if level > 0.25 && self.peaks[i] <= 0.25 {
                    activated |= bit;
                }
            }
            activated &= previous & (self.held | self.pending[0] | self.pending[1]);
            self.held &= !activated;
            self.pending[0] &= !activated;
            self.pending[1] &= !activated;
        }
        if overlap {
            self.pending = [0; 2];
        }
        let [mut ready, waiting] = self.pending;
        self.pending = [waiting, if overlap { 0 } else { rising | activated }];
        self.held = (self.held | (ready & previous)) & down;
        if !host {
            // Flush on disconnect, except where a second press needs
            // an intervening up poll after a released tap.
            let flush = !(self.tap | (ready & rising));
            self.held |= down & flush;
            ready |= waiting & flush;
            self.pending[0] &= !flush;
            self.pending[1] &= !flush;
        }
        self.tap = ready & !self.held;
        pad.buttons = (self.held | self.tap) & !(Self::L2 | Self::R2);
        let triggers = [(Self::L2, &mut pad.left_trigger), (Self::R2, &mut pad.right_trigger)];
        for (i, (bit, level)) in triggers.into_iter().enumerate() {
            let last = self.peaks[i];
            self.peaks[i] = if rising & bit != 0 { *level } else { last.max(*level) };
            // Publish the pending peak once even if a fast release is
            // still partway down. Subsequent held samples stay live.
            if ready & self.held & bit != 0 {
                *level = self.peaks[i];
            } else if self.held & bit == 0 {
                *level = if self.tap & bit != 0 {
                    last
                } else if previous & down & (self.pending[0] | self.pending[1]) & bit != 0 {
                    // Do not insert a false release while checking a slow squeeze.
                    self.output[i]
                } else {
                    0.0
                };
            }
            self.output[i] = if self.tap & bit == 0 { *level } else { 0.0 };
        }
    }
}

#[derive(Default)]
struct AutoHid {
    id: Option<u64>,
    presses: HidPresses,
    slots: [HostOverlap; PADS],
    /// Last active host for rumble, or None for the reporting HID pad.
    host: Option<usize>,
}

impl AutoHid {
    #[cfg(test)]
    fn sample(
        &mut self,
        mode: playstation::Mode,
        pads: &[Option<PadState>; PADS],
        ps_slots: &[bool; PADS],
        read: impl FnOnce(&mut Vec<(u64, PadState)>),
    ) -> Vec<(u64, PadState)> {
        let mut reports = Vec::new();
        self.sample_into(mode, pads, ps_slots, &mut reports, read);
        reports
    }

    /// Keep sampling beside idle hosts (#862). Never sample a second
    /// copy of a PlayStation pad opened by SDL.
    fn sample_into(
        &mut self,
        mode: playstation::Mode,
        pads: &[Option<PadState>; PADS],
        ps_slots: &[bool; PADS],
        reports: &mut Vec<(u64, PadState)>,
        read: impl FnOnce(&mut Vec<(u64, PadState)>),
    ) {
        reports.clear();
        if mode != playstation::Mode::Off && !ps_slots.contains(&true) {
            read(reports);
        }
        if mode == playstation::Mode::Auto {
            self.route(pads, reports.first_mut());
        } else {
            *self = Self::default();
        }
    }

    fn route(&mut self, pads: &[Option<PadState>; PADS], report: Option<&mut (u64, PadState)>) {
        let id = report.as_ref().map(|r| r.0);
        let changed = self.id != id;
        if changed {
            self.id = id;
            self.presses = HidPresses::default();
        }
        let mut overlap = false;
        let mut pressed = None;
        let mut moved = None;
        for (index, (slot, pad)) in self.slots.iter_mut().zip(pads).enumerate() {
            let Some(pad) = *pad else {
                *slot = HostOverlap::default();
                if self.host == Some(index) {
                    self.host = None;
                }
                continue;
            };
            if pad.pressed() && !slot.previous.is_some_and(|old| old.pressed()) {
                moved = Some(index);
            }
            overlap |= slot.recent != 0;
            // Discovery and recovery can miss the host edge entirely.
            // Only disqualify controls already down on that first report.
            if slot.sample(pad) || (changed && id.is_some() && slot.held(pad)) {
                overlap = true;
                pressed = Some(index);
            }
        }
        self.host = pressed.or(moved).or(self.host);
        if let Some((_, hid)) = report {
            self.presses.sample(hid, pads.iter().any(Option::is_some), overlap);
            if pressed.is_none()
                && !self.presses.host_owns_trigger()
                && (hid.buttons != 0 || (!overlap && hid.pressed()))
            {
                self.host = None;
            }
        }
    }
}

fn joined_input(mode: playstation::Mode, pads: &[Option<PadState>; PADS], hid: Option<PadState>) -> PadState {
    let physical = merged(pads);
    match (mode, hid) {
        (_, None) => physical,
        (playstation::Mode::Auto, Some(ps)) => merged(&[Some(physical), Some(ps)]),
        (_, Some(ps)) => with_keys(physical, &ps),
    }
}

fn host_activity(pads: &[Option<PadState>; PADS], ps_slots: &[bool; PADS]) -> Option<LastInput> {
    let mut activity = None;
    for (pad, &is_ps) in pads.iter().zip(ps_slots) {
        if pad.is_some_and(|p| p.pressed()) {
            if is_ps {
                return Some(LastInput::PlayStationPad);
            }
            activity = Some(LastInput::Pad);
        }
    }
    activity
}

// Select both state and activity. An idle HID pad still owns input in
// Native mode, so a virtual counterpart cannot take over the menu cursor.
fn select_host_pads(
    mode: playstation::Mode,
    pads: &mut [Option<PadState>; PADS],
    mut activity: Option<LastInput>,
    hid: Option<PadState>,
) -> Option<LastInput> {
    if mode == playstation::Mode::Native && hid.is_some() {
        pads.fill(None);
        activity = None;
    }
    if hid.is_some_and(|pad| pad.pressed()) {
        return Some(LastInput::PlayStationPad);
    }
    activity
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MotorTarget {
    Host(usize),
    Hid(u64),
}

impl AutoHid {
    fn motor_targets(
        &self,
        mode: playstation::Mode,
        pads: &[Option<PadState>; PADS],
        reports: &[(u64, PadState)],
        targets: &mut Vec<MotorTarget>,
    ) {
        use playstation::Mode;
        targets.clear();
        if mode == Mode::Auto {
            // The first HID report supplies input. Do not also vibrate
            // a second HID pad, an idle host or the virtual counterpart.
            if let Some(slot) = self.host {
                targets.push(MotorTarget::Host(slot));
            } else if let Some(&(id, _)) = reports.first() {
                targets.push(MotorTarget::Hid(id));
            } else if let Some(slot) = pads.iter().position(Option::is_some) {
                targets.push(MotorTarget::Host(slot));
            }
            return;
        }
        if mode != Mode::Native || reports.is_empty() {
            targets.extend((0..PADS).map(MotorTarget::Host));
        }
        targets.extend(reports.iter().map(|&(id, _)| MotorTarget::Hid(id)));
    }
}

/// The output thread stops every departed target before starting any
/// replacement, even when the title has not submitted a new request.
fn motor_updates(
    previous: &[MotorTarget],
    current: &[MotorTarget],
    request: Option<Motors>,
    mut send: impl FnMut(MotorTarget, Motors),
) {
    for &target in previous {
        if !current.contains(&target) {
            send(target, Motors::default());
        }
    }
    if let Some(wanted) = request {
        for &target in current {
            send(target, wanted);
        }
    }
}

#[test]
fn native_hid_respects_remappers_and_sdl_playstation_devices() {
    use playstation::Mode;
    let mut auto = AutoHid::default();
    let mut pads = [None; PADS];
    pads[PADS - 1] = Some(PadState::default());
    let mut sampled = |mode, ps_slots| {
        let mut read = false;
        auto.sample(mode, &pads, &ps_slots, |_| read = true);
        read
    };
    let mut ps_slots = [false; PADS];
    assert!(!sampled(Mode::Off, ps_slots));
    for mode in [Mode::Auto, Mode::Both, Mode::Native] {
        assert!(sampled(mode, ps_slots));
    }
    ps_slots[PADS - 1] = true;
    for mode in [Mode::Off, Mode::Auto, Mode::Both, Mode::Native] {
        assert!(!sampled(mode, ps_slots));
    }
}

#[cfg(test)]
mod auto_hid_tests {
    use super::playstation::Mode;
    use super::*;

    fn pad(buttons: u32) -> PadState {
        PadState { buttons, ..Default::default() }
    }

    fn poll(auto: &mut AutoHid, host: Option<PadState>, hid: Option<(u64, PadState)>) -> Option<PadState> {
        let mut pads = [None; PADS];
        pads[PADS - 1] = host;
        let reports = auto.sample(Mode::Auto, &pads, &[false; PADS], |out| out.extend(hid));
        reports.first().map(|&(_, state)| state)
    }

    #[test]
    fn late_host_translation_cancels_a_released_tap() {
        let mut auto = AutoHid::default();
        let mut seen = Vec::new();
        for (host, hid) in [(0, A), (0, 0), (B, 0), (0, 0)] {
            let routed = poll(&mut auto, Some(pad(host)), Some((1, pad(hid))));
            seen.push(host | routed.unwrap_or_default().buttons);
        }
        assert_eq!(seen, [0, 0, B, 0]);
    }

    #[test]
    fn host_press_before_the_first_report_still_counts() {
        for gap in 0..=1 {
            let mut auto = AutoHid::default();
            poll(&mut auto, Some(pad(B)), None);
            for _ in 0..gap {
                poll(&mut auto, Some(pad(0)), None);
            }
            for hid in [A, 0, 0, 0] {
                let routed = poll(&mut auto, Some(pad(0)), Some((1, pad(hid))));
                assert_eq!(routed.unwrap_or_default().buttons, 0);
            }
        }
    }

    #[test]
    fn host_trigger_press_can_be_a_remap() {
        let mut auto = AutoHid::default();
        for (rt, hid) in [(0.0, 0), (0.0, A), (1.0, A), (1.0, A), (0.0, A), (0.0, 0)] {
            let host = PadState { right_trigger: rt, ..pad(0) };
            let routed = poll(&mut auto, Some(host), Some((1, pad(hid))));
            assert_eq!(routed.unwrap_or_default().buttons, 0);
        }
    }

    #[test]
    fn remapped_trigger_stays_with_host_until_physical_release() {
        for skew in -2..=2 {
            let mut auto = AutoHid::default();
            let mut pads = [None; PADS];
            let mut targets = Vec::new();
            let mut reports = Vec::new();
            for tick in 0..12 {
                let host = if (3 + skew..9).contains(&tick) { B } else { 0 };
                pads[2] = Some(pad(host));
                let rt = if (3..10).contains(&tick) { 0.8 } else { 0.0 };
                let hid = PadState { right_trigger: rt, ..pad(0) };
                auto.sample_into(Mode::Auto, &pads, &[false; PADS], &mut reports, |out| {
                    out.push((1, hid));
                });
                assert_eq!(reports.len(), 1);
                let input = joined_input(Mode::Auto, &pads, Some(reports[0].1));
                assert_eq!(input, pad(host), "skew {skew}, tick {tick}");
                auto.motor_targets(Mode::Auto, &pads, &reports, &mut targets);
                if host == B {
                    assert_eq!(targets, [MotorTarget::Host(2)], "skew {skew}, tick {tick}");
                }
            }
        }
    }

    #[test]
    fn held_remap_keeps_rumble_past_the_overlap_window() {
        let mut auto = AutoHid::default();
        let stick = PadState { right_x: 0.7, ..pad(0) };
        let hid = PadState { right_trigger: 1.0, ..stick };
        for tick in 0..6 {
            assert_eq!(poll(&mut auto, Some(pad(B)), Some((1, hid))), Some(stick));
            assert_eq!(auto.host, Some(PADS - 1), "tick {tick}");
        }
        assert_eq!(poll(&mut auto, Some(pad(0)), Some((1, stick))), Some(stick));
        assert_eq!(auto.host, None);
    }

    #[test]
    fn gradual_squeeze_yields_to_a_remap_near_the_activity_threshold() {
        for delay in 0..=2 {
            let mut auto = AutoHid::default();
            for (tick, rt) in [0.05, 0.15, 0.30, 0.60, 0.90, 1.0, 0.50, 0.0].into_iter().enumerate() {
                let host = if (2 + delay..6).contains(&tick) { B } else { 0 };
                let hid = PadState { right_trigger: rt, ..pad(0) };
                let routed = poll(&mut auto, Some(pad(host)), Some((1, hid))).unwrap();
                assert_eq!(routed.right_trigger, 0.0, "delay {delay}, tick {tick}");
                if tick >= 2 + delay {
                    assert_eq!(auto.host, Some(PADS - 1));
                }
            }
        }
    }

    #[test]
    fn accepted_trigger_keeps_a_peak_even_before_full_release() {
        for lead in 0..=5 {
            for fall in [0.0, 0.05, 0.3, 0.75] {
                let mut auto = AutoHid::default();
                let host = Some(pad(0));
                let mut sample = |rt| {
                    let hid = PadState { right_trigger: rt, ..pad(0) };
                    poll(&mut auto, host, Some((1, hid))).unwrap().right_trigger
                };
                for _ in 0..lead {
                    sample(0.05);
                }
                let seen = [1.0, fall, fall, fall, 0.0].map(sample);
                assert_eq!(seen[2..], [1.0, fall, 0.0], "lead {lead}, fall {fall}");
            }
        }
    }

    #[test]
    fn rapid_trigger_taps_keep_the_release_between_distinct_peaks() {
        let mut auto = AutoHid::default();
        let seen = [0.9, 0.0, 0.4, 0.35, 0.0].map(|rt| {
            let hid = PadState { right_trigger: rt, ..pad(0) };
            poll(&mut auto, Some(pad(0)), Some((1, hid))).unwrap().right_trigger
        });
        assert_eq!(seen, [0.0, 0.0, 0.9, 0.0, 0.4]);
    }

    #[test]
    fn independent_squeeze_rearms_once_and_tracks_the_live_hold() {
        let mut auto = AutoHid::default();
        let seen = [0.1, 0.2, 0.2, 0.4, 0.6, 0.8, 0.1, 0.9, 0.0].map(|rt| {
            let hid = PadState { right_trigger: rt, ..pad(0) };
            poll(&mut auto, Some(pad(0)), Some((1, hid))).unwrap().right_trigger
        });
        assert_eq!(seen, [0.0, 0.0, 0.2, 0.2, 0.2, 0.8, 0.1, 0.9, 0.0]);
    }

    #[test]
    fn quick_trigger_release_replays_peak_without_carrying_it_into_the_next_tap() {
        let mut auto = AutoHid::default();
        let seen = [1.0, 0.05, 0.0, 0.3, 0.0, 0.0].map(|lt| {
            let hid = PadState { left_trigger: lt, ..pad(0) };
            poll(&mut auto, Some(pad(0)), Some((1, hid))).unwrap().left_trigger
        });
        assert_eq!(seen, [0.0, 0.0, 1.0, 0.0, 0.0, 0.3]);
    }

    #[test]
    fn independent_triggers_keep_live_levels_and_short_taps() {
        let mut auto = AutoHid::default();
        let wheel = Some(PadState { left_trigger: 1.0, ..pad(0) });
        for (lt, rt, expected_lt, expected_rt) in [
            (0.1, 0.6, 0.0, 0.0),
            (0.4, 0.0, 0.0, 0.0),
            (0.7, 0.2, 0.0, 0.6), // LT crossed the activity threshold last poll.
            (0.3, 0.0, 0.7, 0.0), // First accepted LT sample retains its peak.
            (0.0, 0.0, 0.0, 0.2),
        ] {
            let hid = PadState { left_trigger: lt, right_trigger: rt, ..pad(0) };
            let routed = poll(&mut auto, wheel, Some((1, hid))).unwrap();
            assert_eq!((routed.left_trigger, routed.right_trigger), (expected_lt, expected_rt));
        }
        let lone = PadState { left_trigger: 0.1, right_trigger: 0.9, ..pad(A) };
        assert_eq!(poll(&mut auto, None, Some((2, lone))), Some(lone));
    }

    #[test]
    fn already_held_host_owns_first_report_after_discovery_or_silence() {
        for recovering in [true, false] {
            let mut auto = AutoHid::default();
            if recovering {
                poll(&mut auto, Some(pad(0)), Some((1, pad(0))));
            }
            for _ in 0..3 {
                poll(&mut auto, Some(pad(B)), None);
            }
            let seen = [B, B, B, 0, 0, 0].map(|host| {
                poll(&mut auto, Some(pad(host)), Some((1, pad(A)))).unwrap().buttons
            });
            assert_eq!(seen, [0; 6], "recovering {recovering}");
            poll(&mut auto, Some(pad(0)), Some((1, pad(0))));
            for buttons in [0, 0, A] {
                assert_eq!(poll(&mut auto, Some(pad(0)), Some((1, pad(A)))), Some(pad(buttons)));
            }
        }
    }

    #[test]
    fn known_host_trigger_hold_only_blocks_controls_down_at_discovery() {
        let mut auto = AutoHid::default();
        let host = Some(PadState { right_trigger: 0.8, ..pad(0) });
        poll(&mut auto, Some(pad(0)), None);
        for _ in 0..3 {
            poll(&mut auto, host, None);
        }
        let seen = [A, A | X, A | X, A | X].map(|buttons| {
            poll(&mut auto, host, Some((1, pad(buttons)))).unwrap().buttons
        });
        assert_eq!(seen, [0, 0, 0, X]);
    }

    #[test]
    fn unplugging_host_between_two_taps_keeps_the_release() {
        let mut auto = AutoHid::default();
        let seen = [(true, A), (true, 0), (false, A), (false, 0), (false, 0), (false, 0)]
            .map(|(connected, hid)| {
                poll(&mut auto, connected.then(|| pad(0)), Some((1, pad(hid)))).unwrap().buttons
            });
        assert_eq!(seen, [0, 0, A, 0, A, 0]);
    }

    #[test]
    fn auto_keeps_the_stronger_stick_pair() {
        let center = 1.0 / 255.0;
        let mut auto = AutoHid::default();
        for (lx, buttons) in [(0.6, A), (0.2, 0)] {
            let host = PadState { left_x: lx, ..pad(0) };
            let hid = PadState { left_x: center, left_y: -center, ..pad(buttons) };
            for _ in 0..3 {
                let routed = poll(&mut auto, Some(host), Some((1, hid)));
                let input = joined_input(Mode::Auto, &[Some(host); PADS], routed);
                assert_eq!((input.left_x, input.left_y), (lx, 0.0));
            }
        }
    }

    #[test]
    fn unplugging_host_flushes_a_short_tap_once() {
        let mut auto = AutoHid::default();
        let seen = [(Some(pad(0)), A), (None, 0), (None, 0), (None, 0)].map(|(host, hid)| {
            poll(&mut auto, host, Some((1, pad(hid)))).unwrap_or_default().buttons
        });
        assert_eq!(seen, [0, A, 0, 0]);
    }

    fn updates(old: &[MotorTarget], new: &[MotorTarget], request: Option<Motors>) -> Vec<(MotorTarget, Motors)> {
        let mut out = Vec::new();
        motor_updates(old, new, request, |target, command| out.push((target, command)));
        out
    }

    #[test]
    fn auto_hid_takeover_stops_host_instead_of_duplicating_rumble() {
        use MotorTarget::{Hid, Host};
        let running = Feedback::default().motors(12, 34);
        let stop = Motors::default();
        assert_eq!(updates(&[Host(2)], &[Hid(5)], Some(running)), [(Host(2), stop), (Hid(5), running)]);
        assert_eq!(updates(&[Hid(5)], &[Host(2)], Some(running)), [(Hid(5), stop), (Host(2), running)]);
        assert_eq!(updates(&[Hid(5)], &[Hid(7)], None), [(Hid(5), stop)]);
        assert!(updates(&[Hid(7)], &[Hid(7)], None).is_empty());
    }

    #[test]
    fn idle_host_allows_hid_taps_and_axes() {
        let mut auto = AutoHid::default();
        let idle = Some(pad(0));
        let moved = PadState { left_x: 0.8, ..pad(A) };
        let first = poll(&mut auto, idle, Some((1, moved))).unwrap();
        assert_eq!((first.left_x, first.buttons), (0.8, 0));
        assert_eq!(poll(&mut auto, idle, Some((1, pad(0)))), idle);
        assert_eq!(poll(&mut auto, idle, Some((1, pad(0)))), Some(pad(A)));
        assert_eq!(poll(&mut auto, idle, Some((1, pad(0)))), idle);
        let wheel = Some(PadState { left_trigger: 1.0, left_x: 0.4, ..pad(0) });
        let mut auto = AutoHid::default();
        for _ in 0..2 {
            assert_eq!(poll(&mut auto, wheel, Some((1, pad(A)))), idle);
        }
        assert_eq!(poll(&mut auto, wheel, Some((1, pad(A)))), Some(pad(A)));
        assert_eq!(poll(&mut auto, wheel, Some((1, pad(0)))), idle);
        assert_eq!(auto.host, None); // A steady pedal cannot take rumble back.
    }

    #[test]
    fn two_quick_presses_stay_separate_beside_a_held_host_button() {
        let mut auto = AutoHid::default();
        let host = Some(pad(B));
        for _ in 0..3 {
            poll(&mut auto, host, Some((1, pad(0))));
        }
        let seen = [A, 0, A, 0, 0, 0].map(|buttons| {
            poll(&mut auto, host, Some((1, pad(buttons)))).unwrap().buttons
        });
        assert_eq!(seen, [0, 0, A, 0, A, 0]);
    }

    #[test]
    fn remapped_press_wins_even_one_poll_apart_and_never_leaks_on_release() {
        for (host, hid) in [
            ([B, B, 0, 0, 0], [A, A, A, 0, 0]),
            ([0, B, B, 0, 0], [A, A, 0, 0, 0]),
            ([B, 0, 0, 0, 0], [0, A, 0, 0, 0]),
            ([0, B, 0, 0, 0], [A, 0, 0, 0, 0]),
        ] {
            let mut auto = AutoHid::default();
            for (host, hid) in host.into_iter().zip(hid) {
                let routed = poll(&mut auto, Some(pad(host)), Some((1, pad(hid))));
                assert_eq!(routed.unwrap_or_default().buttons, 0);
                if host != 0 {
                    assert_eq!(auto.host, Some(PADS - 1));
                }
            }
        }
    }

    #[test]
    fn unrelated_overlap_rearms_without_disconnect_or_releasing_other_buttons() {
        let mut auto = AutoHid::default();
        let idle = Some(pad(0));
        assert_eq!(poll(&mut auto, Some(pad(B)), Some((1, pad(A)))), idle);
        for _ in 0..2 {
            assert_eq!(poll(&mut auto, idle, Some((1, pad(A)))), idle);
        }
        for _ in 0..2 {
            assert_eq!(poll(&mut auto, idle, Some((1, pad(A | X)))), idle);
        }
        assert_eq!(poll(&mut auto, idle, Some((1, pad(A | X)))), Some(pad(X)));
        poll(&mut auto, idle, Some((1, pad(0))));
        for _ in 0..2 {
            assert_eq!(poll(&mut auto, idle, Some((1, pad(A)))), idle);
        }
        assert_eq!(poll(&mut auto, idle, Some((1, pad(A)))), Some(pad(A)));
    }

    #[test]
    fn a_later_host_press_does_not_interrupt_an_accepted_hold() {
        let mut auto = AutoHid::default();
        for host in [0, 0, 0, B, B, 0] {
            let hid = poll(&mut auto, Some(pad(host)), Some((1, pad(A))));
            if host == B {
                assert_eq!(hid, Some(pad(A)));
            }
        }
        assert_eq!(poll(&mut auto, Some(pad(0)), Some((1, pad(0)))), Some(pad(0)));
    }

    #[test]
    fn reconnect_silence_and_slot_reuse_discard_stale_buttons() {
        let mut auto = AutoHid::default();
        let idle = Some(pad(0));
        poll(&mut auto, idle, Some((1, pad(A))));
        for _ in 0..3 {
            assert_eq!(poll(&mut auto, idle, Some((2, pad(0)))), idle);
        }
        poll(&mut auto, idle, Some((2, pad(A))));
        assert_eq!(poll(&mut auto, idle, None), None);
        for _ in 0..3 {
            assert_eq!(poll(&mut auto, idle, Some((2, pad(0)))), idle);
        }
        assert_eq!(poll(&mut auto, Some(pad(B)), Some((2, pad(A)))), idle);
        assert_eq!(poll(&mut auto, None, Some((2, pad(A)))), Some(pad(A)));
        assert_eq!(poll(&mut auto, idle, Some((2, pad(A)))), Some(pad(A)));
        assert_eq!(poll(&mut auto, idle, Some((2, pad(A)))), Some(pad(A)));
    }

    #[test]
    fn host_keeps_rumble_at_rest_until_independent_hid_activity() {
        let mut auto = AutoHid::default();
        let mut pads = [None; PADS];
        pads[0] = Some(pad(0));
        pads[2] = Some(pad(B));
        use MotorTarget::{Hid, Host};
        let mut sample = |pads: &[_; PADS], state| {
            let reports = auto.sample(Mode::Auto, pads, &[false; PADS], |out| out.extend([(1, state), (2, pad(0))]));
            let mut targets = Vec::new();
            auto.motor_targets(Mode::Auto, pads, &reports, &mut targets);
            targets
        };
        assert_eq!(sample(&pads, pad(A)), [Host(2)]);
        pads[2] = Some(pad(0));
        assert_eq!(sample(&pads, pad(0)), [Host(2)]);
        assert_eq!(sample(&pads, pad(0)), [Host(2)]);
        assert_eq!(sample(&pads, PadState { right_x: 0.8, ..pad(0) }), [Hid(1)]);
        assert_eq!(sample(&pads, pad(0)), [Hid(1)]);
        pads[2] = Some(pad(B));
        assert_eq!(sample(&pads, pad(A)), [Host(2)]);
        pads[2] = None; // A different idle slot remains.
        assert_eq!(sample(&pads, pad(0)), [Hid(1)]);
    }

    #[test]
    fn explicit_modes_and_sdl_do_not_replay_auto_buttons() {
        let mut auto = AutoHid::default();
        let pads = [Some(pad(0)); PADS];
        for mode in [Mode::Native, Mode::Both, Mode::Off, Mode::Auto] {
            poll(&mut auto, Some(pad(0)), Some((1, pad(A))));
            let reports = auto.sample(mode, &pads, &[mode == Mode::Auto; PADS], |out| {
                out.extend([(1, pad(X)), (2, pad(Y))]);
            });
            if matches!(mode, Mode::Native | Mode::Both) {
                assert_eq!(reports, [(1, pad(X)), (2, pad(Y))]);
            } else {
                assert!(reports.is_empty());
            }
            for _ in 0..3 {
                assert_eq!(poll(&mut auto, Some(pad(0)), Some((1, pad(0)))), Some(pad(0)));
            }
        }
    }

    #[test]
    fn native_takeover_stops_host_motors_once_and_respects_mute_on_fallback() {
        use MotorTarget::{Hid, Host};
        let auto = AutoHid::default();
        let mut targets = Vec::new();
        let hosts = [Host(0), Host(1), Host(2), Host(3)];
        let pads = [Some(pad(0)); PADS];
        auto.motor_targets(Mode::Off, &pads, &[], &mut targets);
        assert_eq!(targets, hosts);
        auto.motor_targets(Mode::Native, &pads, &[(1, pad(0))], &mut targets);
        assert_eq!(targets, [Hid(1)]);
        let stop = Motors::default();
        assert_eq!(updates(&hosts, &targets, None), hosts.map(|host| (host, stop)));
        assert!(updates(&targets, &targets, None).is_empty());
        auto.motor_targets(Mode::Native, &pads, &[], &mut targets);
        assert_eq!(targets, hosts);
        let mut expected = vec![(Hid(1), stop)];
        expected.extend(hosts.map(|host| (host, stop)));
        assert_eq!(updates(&[Hid(1)], &targets, Some(stop)), expected);
        auto.motor_targets(Mode::Both, &pads, &[(1, pad(0)), (2, pad(0))], &mut targets);
        assert_eq!(targets, [Host(0), Host(1), Host(2), Host(3), Hid(1), Hid(2)]);
    }
}

#[test]
fn native_preference_waits_for_reports_then_excludes_the_virtual_pad_even_at_rest() {
    use playstation::Mode;
    let mut host = [None; PADS];
    host[2] = Some(PadState { buttons: B, ..Default::default() });
    let read = |mode, hid| {
        let mut pads = host;
        let activity = host_activity(&pads, &[false; PADS]);
        let selected = select_host_pads(mode, &mut pads, activity, hid);
        let input = joined_input(mode, &pads, hid);
        (input.buttons, selected)
    };
    let idle = Some(PadState::default());
    let pressed = Some(PadState { buttons: A, ..Default::default() });
    assert_eq!(read(Mode::Native, None), (B, Some(LastInput::Pad)));
    assert_eq!(read(Mode::Native, pressed), (A, Some(LastInput::PlayStationPad)));
    assert_eq!(read(Mode::Native, idle), (0, None));
    assert_eq!(read(Mode::Native, None), (B, Some(LastInput::Pad)));
    assert_eq!(read(Mode::Native, pressed), (A, Some(LastInput::PlayStationPad)));
    assert_eq!(read(Mode::Both, idle), (B, Some(LastInput::Pad)));
    assert_eq!(read(Mode::Both, pressed), (A | B, Some(LastInput::PlayStationPad)));
    assert_eq!(host_activity(&host, &[false, false, true, false]), Some(LastInput::PlayStationPad));
}

#[repr(C)]
struct Table<const N: usize>([*const (); N]);
// SAFETY: function addresses only.
unsafe impl<const N: usize> Sync for Table<N> {}

/// The input object; one per hub.
#[repr(C)]
pub struct Object {
    vtable: &'static Table<22>,
    hub: *const Hub,
}

#[repr(C)]
pub struct Device {
    vtable: &'static Table<21>,
    hub: *const Hub,
    index: usize,
    info: DeviceInfo,
}

/// What a device says about itself. The title reads `id` (+0x20); the rest
/// follows the public layout and is zero where we have nothing to say.
#[repr(C)]
#[derive(Default)]
#[allow(dead_code)] // read by title code
struct DeviceInfo {
    size: u32,
    vendor: u16,
    product: u16,
    revision: u16,
    interface: u8,
    collection: u8,
    usage: [u16; 2],
    versions: [u16; 8],
    id: [u8; 32],
    root_id: [u8; 32],
    family: i32,
    capabilities: u32,
    supported_input: u32,
    rumble_motors: u32,
    /// Counts and optional detail pointers.
    rest: [u64; 26],
}

const _: () = assert!(std::mem::offset_of!(DeviceInfo, id) == 0x20);

fn kind(index: usize) -> u32 {
    if index == KEYBOARD {
        KEYBOARD_KIND
    } else {
        GAMEPAD_KIND
    }
}

impl Device {
    fn new(index: usize) -> Device {
        let mut id = [0; 32];
        id[..4].copy_from_slice(b"larp");
        id[31] = index as u8 + 1;
        let info = DeviceInfo {
            size: size_of::<DeviceInfo>() as u32,
            id,
            root_id: id,
            supported_input: kind(index),
            // Low and high frequency, plus the trigger motors when the
            // DualSense hooks are on (their levels drive the trigger rumble
            // fallback; larpcity/larp#1525).
            rumble_motors: if index == PAD {
                if playstation::hooks_enabled() { 0xF } else { 0x3 }
            } else {
                0
            },
            ..Default::default()
        };
        Device {
            vtable: &DEVICE,
            hub: std::ptr::null(),
            index,
            info,
        }
    }

    fn hub(&self) -> &'static Hub {
        // SAFETY: set by `Hub::new`; hubs are never freed.
        unsafe { &*self.hub }
    }
}

#[derive(PartialEq)]
enum Value {
    Pad(PadState),
    Keys(Vec<KeyState>),
}

#[repr(C)]
pub struct Reading {
    vtable: &'static Table<25>,
    refs: AtomicU32,
    device: *const Device,
    sequence: u64,
    timestamp: u64,
    value: Value,
}

impl Reading {
    fn kind(&self) -> u32 {
        match self.value {
            Value::Pad(_) => GAMEPAD_KIND,
            Value::Keys(_) => KEYBOARD_KIND,
        }
    }
}

/// A counted reference to a reading.
struct Ref(NonNull<Reading>);

impl Ref {
    fn new(reading: Reading) -> Ref {
        Ref(NonNull::from(Box::leak(Box::new(reading))))
    }

    /// Another reference, for the title.
    fn share(&self) -> *const Reading {
        reading_add_ref(self.0.as_ptr());
        self.0.as_ptr()
    }
}

impl Deref for Ref {
    type Target = Reading;
    fn deref(&self) -> &Reading {
        // SAFETY: we hold a reference, so it is alive.
        unsafe { self.0.as_ref() }
    }
}

impl Drop for Ref {
    fn drop(&mut self) {
        reading_release(self.0.as_ptr());
    }
}

type DeviceCallback = extern "system" fn(u64, *mut c_void, *const Device, u64, u32, u32);

#[derive(Clone, Copy)]
struct Registration {
    token: u64,
    /// One device's address, or 0 for any.
    device: usize,
    kind: u32,
    status: u32,
    context: usize,
    callback: DeviceCallback,
}

impl Registration {
    fn matches(&self, devices: &[Device; DEVICES], index: usize) -> bool {
        kind(index) & self.kind != 0
            && (self.device == 0 || self.device == &devices[index] as *const Device as usize)
    }

    fn event(&self, device: usize, timestamp: u64, current: u32, previous: u32) -> Event {
        Event {
            registration: *self,
            device,
            timestamp,
            current,
            previous,
        }
    }
}

struct Event {
    registration: Registration,
    device: usize,
    timestamp: u64,
    current: u32,
    previous: u32,
}

#[derive(Default)]
struct Slot {
    connected: bool,
    sequence: u64,
    history: VecDeque<Ref>,
}

struct State {
    slots: [Slot; DEVICES],
    taps: taps::Taps,
    callbacks: Vec<Registration>,
    /// Asynchronous enumerations, delivered by the next poll.
    pending: Vec<Event>,
    /// Device callbacks running now: token and thread.
    running: Vec<(u64, ThreadId)>,
}

pub struct Hub {
    object: Object,
    devices: [Device; DEVICES],
    /// Apart from the state: XInput can be slow, and the title reads
    /// readings every frame.
    source: Mutex<Box<dyn Source>>,
    /// Sets motor speeds on the host; taken by the rumble thread alone.
    rumbler: Mutex<Rumbler>,
    motor_targets: Mutex<Vec<MotorTarget>>,
    /// Newest pending motor request, packed by [`Feedback::motors`].
    rumble: AtomicU64,
    state: Mutex<State>,
    /// A device callback returned.
    returned: Condvar,
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// SAFETY: the back pointers are set before the hub is shared and never
// change; what changes sits behind the mutex or is atomic.
unsafe impl Send for Hub {}
// SAFETY: as above.
unsafe impl Sync for Hub {}

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Microseconds, the clock of every timestamp we hand out.
fn now() -> u64 {
    START.elapsed().as_micros() as u64
}

impl Hub {
    fn new(source: Box<dyn Source>) -> &'static Hub {
        let hub = Box::into_raw(Box::new(Hub {
            object: Object {
                vtable: &INPUT,
                hub: std::ptr::null(),
            },
            devices: std::array::from_fn(Device::new),
            rumbler: Mutex::new(source.rumbler()),
            motor_targets: Mutex::new(Vec::new()),
            rumble: AtomicU64::new(0),
            source: Mutex::new(source),
            state: Mutex::new(State {
                slots: Default::default(),
                taps: Default::default(),
                callbacks: Vec::new(),
                pending: Vec::new(),
                running: Vec::new(),
            }),
            returned: Condvar::new(),
        }));
        // SAFETY: just allocated and never freed; nothing else sees it yet.
        unsafe {
            (*hub).object.hub = hub;
            for device in &mut (*hub).devices {
                device.hub = hub;
            }
            &*hub
        }
    }

    /// A hub over the host's input, polled from now on.
    fn start(source: Box<dyn Source>) -> &'static Hub {
        let hub = Hub::new(source);
        larp_gpu::on_every_report(stats::report);
        larp_gpu::queue::on_present(stats::presented);
        let mut auto = AutoHid::default();
        let mut reports = Vec::new();
        hub.poll(&mut auto, &mut reports);
        std::thread::spawn(move || {
            larp_tracy::thread_name("gameinput: poll");
            super::placement::title_thread();
            #[cfg(windows)]
            {
                use windows_sys::Win32::System::Threading::{
                    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
                };
                // SAFETY: raising this lightweight I/O thread matches mouselook's
                // raw-input thread and prevents poll starvation under heavy CPU load.
                unsafe {
                    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
                }
            }
            loop {
                std::thread::sleep(POLL);
                hub.poll(&mut auto, &mut reports);
            }
        });
        std::thread::spawn(move || {
            larp_tracy::thread_name("gameinput: rumble");
            let mut last = Feedback::default();
            let mut previous = Vec::new();
            loop {
                std::thread::sleep(POLL);
                hub.rumble(&mut last, &mut previous);
            }
        });
        hub
    }

    /// Route the newest motor levels to the active input source.
    fn rumble(&self, last: &mut Feedback, previous: &mut Vec<MotorTarget>) {
        let wanted = Motors(self.rumble.swap(0, Ordering::Relaxed));
        let send = wanted.needs_send(last, Feedback::current());
        // Snapshot changes only. Never hold up a poll on slow host I/O.
        let changed = {
            let targets = lock(&self.motor_targets);
            (*targets != *previous).then(|| targets.clone())
        };
        if !send && changed.is_none() {
            return;
        }
        let current = changed.as_ref().unwrap_or(previous);
        let mut rumbler = lock(&self.rumbler);
        motor_updates(previous, current, send.then_some(wanted), |target, output| match target {
            MotorTarget::Host(slot) => rumbler(slot, output),
            MotorTarget::Hid(id) => playstation::rumble(id, output),
        });
        if let Some(targets) = changed {
            *previous = targets;
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// Reads the host once; device callbacks run on the calling thread.
    fn poll(&self, auto: &mut AutoHid, reports: &mut Vec<(u64, PadState)>) {
        stats::poll_begins();
        let mode = playstation::mode();
        let (mut pads, host_ids, ps_slots, keys, scripted, script_b) = {
            let asked = Instant::now();
            let mut source = lock(&self.source);
            let wait = asked.elapsed();
            let samples: [_; PADS] = std::array::from_fn(|slot| source.pad(slot));
            let pads = samples.map(|sample| sample.map(|(pad, _)| pad));
            let host_ids = samples.map(|sample| sample.map_or(0, |(_, id)| id));
            let ps_slots: [bool; PADS] = std::array::from_fn(|slot| source.pad_is_playstation(slot));
            let mut scripted = pads[0];
            let script_b = source.apply_script(&mut scripted);
            let typed = Instant::now();
            let keys = source.keys();
            stats::poll_host(wait, typed.elapsed());
            (pads, host_ids, ps_slots, keys, scripted, script_b)
        };
        auto.sample_into(mode, &pads, &ps_slots, reports, playstation::pads_into);
        {
            let mut targets = lock(&self.motor_targets);
            if mode == playstation::Mode::Native {
                let was_native = matches!(targets.first(), Some(MotorTarget::Hid(_)));
                let active = !reports.is_empty();
                if was_native != active {
                    tracing::info!(active, "native PlayStation input");
                }
            }
            auto.motor_targets(mode, &pads, reports, &mut targets);
        }
        let activity = host_activity(&pads, &ps_slots);
        let physical_zero = pads[0];
        pads[0] = scripted;
        let hid = reports.first().copied();
        let hid_ps_pad = hid.map(|(_, pad)| pad);
        let activity = select_host_pads(mode, &mut pads, activity, hid_ps_pad);
        if let Some(input) = activity {
            note_input(input);
            menumouse::on_pad_activity();
            if !HOST_PAD_USED.load(Ordering::Relaxed) {
                HOST_PAD_USED.store(true, Ordering::Relaxed);
                tracing::debug!(?input, "input: a pad is in use, keyboard fallback disabled");
            }
        }
        stats::host_pads(&pads, now());
        #[cfg(feature = "diagnostics")]
        let keys = record_keys(keys);
        let host_pad = joined_input(mode, &pads, hid_ps_pad);
        let back = if host_pad.buttons & B != 0 {
            menu_back(&pads, host_ids, hid, physical_zero, script_b)
        } else {
            Default::default()
        };
        let chord = host_pad.buttons & (VIEW | MENU) == (VIEW | MENU) && menu_chord(&pads, hid_ps_pad);
        let (pad, keys) = menu_input(host_pad, perf_key(keys), back, chord);
        let events = self.state().poll(&self.devices, pad, keys);
        stats::polled();
        self.deliver(events);
    }

    /// Runs callbacks, never under our lock: they call back into us. One
    /// unregistered since the event was taken does not run, and
    /// `UnregisterCallback` waits for one that runs.
    fn deliver(&self, events: Vec<Event>) {
        let me = std::thread::current().id();
        for e in events {
            let r = e.registration;
            {
                let mut state = self.state();
                if !state.callbacks.iter().any(|c| c.token == r.token) {
                    continue;
                }
                state.running.push((r.token, me));
            }
            (r.callback)(
                r.token,
                r.context as *mut c_void,
                &self.devices[e.device],
                e.timestamp,
                e.current,
                e.previous,
            );
            let mut state = self.state();
            if let Some(i) = state.running.iter().position(|&x| x == (r.token, me)) {
                state.running.swap_remove(i);
            }
            self.returned.notify_all();
        }
    }

    fn index(&self, device: *const Device) -> Option<usize> {
        self.devices.iter().position(|d| std::ptr::eq(d, device))
    }
}

impl State {
    /// A poll's state for the two devices: `pad` the host's pads joined,
    /// `keys` the keyboard's.
    fn poll(&mut self, devices: &[Device; DEVICES], pad: PadState, keys: Vec<KeyState>) -> Vec<Event> {
        let now = now();
        let mut events = std::mem::take(&mut self.pending);
        // One hold decision covers the whole poll. Keep sampling the mouse to
        // track releases, but a menu click must not start the world while
        // the layer compiles pipelines, even on the last poll of the hold.
        let holding = larp_gpu::pipeline::holding_input();
        let (pad, keys) = if holding { (PadState::default(), Vec::new()) } else { (pad, keys) };
        // The keyboard's and mouse's presses on the pad: from bindings.ini
        // when it is on (`mnk`), with a host pad or without; else the fixed
        // table's keys until a host pad has pressed something (with a pad
        // in the user's hands the keyboard is a keyboard).
        let (typed, retain_taps) = match mnk::sample(&keys, &mut self.taps) {
            _ if holding => (PadState::default(), false),
            Some(sample) => (sample.pad, sample.retain_taps),
            None if HOST_PAD_USED.load(Ordering::Relaxed) => (PadState::default(), false),
            None => (fallback(&keys), false),
        };
        if !pad.pressed() && (!keys.is_empty() || typed.pressed()) {
            note_input(LastInput::KeyboardMouse);
        }
        let typed = self.taps.poll(typed, retain_taps, now);
        self.update(devices, PAD, Some(Value::Pad(with_keys(pad, &typed))), now, &mut events);
        self.update(devices, KEYBOARD, Some(Value::Keys(keys)), now, &mut events);
        events
    }

    /// Records a device's state: a reading when it changed, callbacks when
    /// the device came or went.
    fn update(
        &mut self,
        devices: &[Device; DEVICES],
        index: usize,
        value: Option<Value>,
        now: u64,
        events: &mut Vec<Event>,
    ) {
        let slot = &mut self.slots[index];
        let was = slot.connected;
        slot.connected = value.is_some();
        if let Some(value) = value
            && (!was || slot.history.back().is_none_or(|r| r.value != value))
        {
            slot.sequence += 1;
            if matches!(value, Value::Pad(_)) {
                stats::changed(index, slot.sequence, now);
            }
            if slot.history.len() == HISTORY {
                slot.history.pop_front();
            }
            slot.history.push_back(Ref::new(Reading {
                vtable: &READING,
                refs: AtomicU32::new(1),
                device: &devices[index],
                sequence: slot.sequence,
                timestamp: now,
                value,
            }));
        }
        if was != slot.connected {
            tracing::debug!(device = index, connected = !was, "input device: connection changed");
            let (current, previous) = if was {
                (0, STATUS_CONNECTED)
            } else {
                (STATUS_CONNECTED, 0)
            };
            events.extend(
                self.callbacks
                    .iter()
                    .filter(|r| r.matches(devices, index) && r.status & STATUS_CONNECTED != 0)
                    .map(|r| r.event(index, now, current, previous)),
            );
        }
    }
}

/// The host's input: pads from SDL when it starts, else from XInput; the
/// keyboard either way.
fn host() -> Box<dyn Source> {
    match sdl::start() {
        Ok(sdl) => sdl,
        Err(why) => {
            tracing::warn!("host pads: from XInput, which sees no DualShock 4 or DualSense: {why}");
            Box::new(host::Host::default())
        }
    }
}

static HUB: LazyLock<&'static Hub> = LazyLock::new(|| Hub::start(script::wrap(host())));

type This = *const Object;
type Out = *mut *const c_void;

/// The DLL's only export (ordinal 1): the input object, static and shared.
pub extern "system" fn GameInputCreate(out: *mut This) -> HRESULT {
    tracing::debug!("GameInputCreate: called");
    larp_gpu::on_window_input(mnk::window_message);
    if out.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: checked non-null; the title passes room for a pointer.
    unsafe { out.write(&HUB.object) };
    S_OK
}

fn hub(this: This) -> &'static Hub {
    // SAFETY: `this` is a hub's object; hubs are never freed.
    unsafe { &*(*this).hub }
}

/// Clears a COM out pointer and returns `hr`.
fn fail(out: Out, hr: HRESULT) -> HRESULT {
    if !out.is_null() {
        // SAFETY: checked non-null; the title passes room for a pointer.
        unsafe { out.write(std::ptr::null()) };
    }
    hr
}

/// Gives the title a reference to `reading`, or fails as with none.
fn hand(out: Out, reading: Option<&Ref>) -> HRESULT {
    match reading {
        _ if out.is_null() => E_INVALIDARG,
        Some(reading) => {
            // SAFETY: checked non-null; the title passes room for a pointer.
            unsafe { out.write(reading.share().cast()) };
            S_OK
        }
        None => fail(out, READING_NOT_FOUND),
    }
}

extern "system" fn no_interface(_: *const c_void, _iid: *const c_void, out: Out) -> HRESULT {
    tracing::warn!("input: QueryInterface not implemented");
    fail(out, E_NOINTERFACE)
}
/// The input object and devices live as long as the process.
extern "system" fn add_ref(_: *const c_void) -> u32 {
    1
}

extern "system" fn timestamp(_: This) -> u64 {
    stats::timestamp();
    now()
}

extern "system" fn current_reading(
    this: This,
    kind: u32,
    device: *const Device,
    out: Out,
) -> HRESULT {
    let hub = hub(this);
    stats::call(stats::Call::Current, hub.index(device));
    let mut state = hub.state();
    let newest = |i: usize| {
        state.slots[i]
            .history
            .back()
            .filter(|r| r.kind() & kind != 0)
    };
    let found = if device.is_null() {
        (0..DEVICES)
            .filter(|&i| state.slots[i].connected)
            .filter_map(newest)
            .max_by_key(|r| r.timestamp)
    } else {
        match hub.index(device) {
            None => return fail(out, E_INVALIDARG),
            Some(i) if !state.slots[i].connected => return fail(out, DEVICE_DISCONNECTED),
            Some(i) => newest(i),
        }
    };
    tracing::trace!(
        kind = format_args!("{kind:#x}"),
        device = ?hub.index(device),
        sequence = found.map(|r| r.sequence),
        "input: current reading"
    );
    counted(&state, hub.index(device), found, true);
    let seen = found.and_then(|reading| match reading.value {
        Value::Pad(pad) => Some(pad),
        Value::Keys(_) => None,
    });
    let result = hand(out, found);
    if result == S_OK && let Some(pad) = seen {
        state.taps.read(pad);
    }
    result
}

#[test]
fn only_a_successful_current_pad_read_consumes_a_tap() {
    // Hub::new creates no polling thread. Supply both readings directly.
    let hub = Hub::new(Box::new(host::Host::default()));
    let rest = PadState::default();
    let pressed = PadState { buttons: A, ..rest };
    {
        let mut state = hub.state();
        state.taps.poll(pressed, true, 0);
        let held = state.taps.poll(rest, true, 8_000);
        state.update(&hub.devices, PAD, Some(Value::Pad(held)), 8_000, &mut Vec::new());
        state.update(&hub.devices, KEYBOARD, Some(Value::Keys(Vec::new())), 8_000, &mut Vec::new());
    }
    let pad = &hub.devices[PAD];
    let mut out = std::ptr::null();
    assert_eq!(current_reading(&hub.object, GAMEPAD_KIND, pad, std::ptr::null_mut()), E_INVALIDARG);
    assert_eq!(current_reading(&hub.object, KEYBOARD_KIND, &hub.devices[KEYBOARD], &mut out), S_OK);
    reading_release(out.cast());
    assert_eq!(hub.state().taps.poll(rest, true, 16_000), pressed);
    assert_eq!(current_reading(&hub.object, GAMEPAD_KIND, std::ptr::null(), &mut out), S_OK);
    assert!(matches!(reading(out.cast()).value, Value::Pad(p) if p == pressed));
    reading_release(out.cast());
    assert_eq!(hub.state().taps.poll(rest, true, 24_000), rest);
}

/// Counts what a reading call on `device` answers (`stats`).
fn counted(state: &State, device: Option<usize>, found: Option<&Ref>, current: bool) {
    match found {
        Some(r) if matches!(r.value, Value::Pad(_)) => {
            // SAFETY: our readings name one of the hub's devices.
            let index = unsafe { (*r.device).index };
            let newest = state.slots[index].sequence;
            stats::pad_reading(index, r.sequence, r.timestamp, newest, current);
        }
        Some(_) => {}
        None => stats::failed(device, false),
    }
}

/// The reading after (`forward`) or before `reference` on its device.
fn relative(
    this: This,
    reference: *const Reading,
    kind: u32,
    device: *const Device,
    out: Out,
    forward: bool,
) -> HRESULT {
    if reference.is_null() {
        return fail(out, E_INVALIDARG);
    }
    let hub = hub(this);
    // SAFETY: a reading we handed out and the title still holds.
    let reference = unsafe { &*reference };
    let call = if forward {
        stats::Call::Next
    } else {
        stats::Call::Previous
    };
    stats::call(call, hub.index(reference.device));
    // shortcut: with no device given only the reference's device is walked,
    // not every device's readings in time order; the title walks
    // only keyboard readings (one device) and the current pad's previous one.
    let Some(index) = hub.index(reference.device) else {
        return fail(out, E_INVALIDARG);
    };
    if !device.is_null() && !std::ptr::eq(device, reference.device) {
        return fail(out, E_INVALIDARG);
    }
    let state = hub.state();
    let history = &state.slots[index].history;
    if history
        .front()
        .is_none_or(|oldest| reference.sequence < oldest.sequence)
    {
        stats::failed(Some(index), true);
        return fail(out, REFERENCE_TOO_OLD);
    }
    let wanted = |r: &&Ref| r.kind() & kind != 0;
    let found = if forward {
        history
            .iter()
            .filter(|r| r.sequence > reference.sequence)
            .find(wanted)
    } else {
        history
            .iter()
            .rev()
            .filter(|r| r.sequence < reference.sequence)
            .find(wanted)
    };
    counted(&state, Some(index), found, false);
    hand(out, found)
}
extern "system" fn next_reading(
    this: This,
    reference: *const Reading,
    kind: u32,
    device: *const Device,
    out: Out,
) -> HRESULT {
    relative(this, reference, kind, device, out, true)
}
extern "system" fn previous_reading(
    this: This,
    reference: *const Reading,
    kind: u32,
    device: *const Device,
    out: Out,
) -> HRESULT {
    relative(this, reference, kind, device, out, false)
}
/// The device's reading at `time`, among those still kept.
extern "system" fn temporal_reading(
    this: This,
    time: u64,
    device: *const Device,
    out: Out,
) -> HRESULT {
    let hub = hub(this);
    stats::call(stats::Call::Temporal, hub.index(device));
    let Some(index) = hub.index(device) else {
        return fail(out, E_INVALIDARG);
    };
    let state = hub.state();
    let history = &state.slots[index].history;
    let found = history.iter().rev().find(|r| r.timestamp <= time);
    counted(&state, Some(index), found, false);
    hand(out, found)
}

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

fn token(out: *mut u64) -> HRESULT {
    if !out.is_null() {
        // SAFETY: checked non-null.
        unsafe { out.write(NEXT_TOKEN.fetch_add(1, Ordering::Relaxed)) };
    }
    S_OK
}

// shortcut: reading callbacks never run; the title registers none
// (it polls).
extern "system" fn register_reading(
    _: This,
    _device: *const c_void,
    _kind: u32,
    _threshold: f32,
    _context: *mut c_void,
    _callback: *const c_void,
    out: *mut u64,
) -> HRESULT {
    tracing::warn!("input: reading callbacks are never called");
    token(out)
}

/// Device callbacks run on our poll thread when a device comes or goes.
/// Enumeration reports the devices already there: blocking on the caller's
/// thread before we return (the title registers holding a lock its callback
/// takes again), asynchronous on the next poll.
extern "system" fn register_device(
    this: This,
    device: *const Device,
    kind: u32,
    status: u32,
    enumeration: u32,
    context: *mut c_void,
    callback: Option<DeviceCallback>,
    out: *mut u64,
) -> HRESULT {
    let Some(callback) = callback else {
        return E_INVALIDARG;
    };
    let hub = hub(this);
    let registration = Registration {
        token: NEXT_TOKEN.fetch_add(1, Ordering::Relaxed),
        device: device as usize,
        kind,
        status,
        context: context as usize,
        callback,
    };
    let mut found = Vec::new();
    {
        let mut state = hub.state();
        if enumeration != 0 && status & STATUS_CONNECTED != 0 {
            let now = now();
            found = (0..DEVICES)
                .filter(|&i| state.slots[i].connected && registration.matches(&hub.devices, i))
                .map(|i| registration.event(i, now, STATUS_CONNECTED, 0))
                .collect();
        }
        tracing::debug!(
            kind = format_args!("{kind:#x}"),
            enumeration,
            devices = found.len(),
            "input: device callback registered"
        );
        state.callbacks.push(registration);
        if enumeration == ASYNC_ENUMERATION {
            state.pending.append(&mut found);
        }
    }
    if !out.is_null() {
        // SAFETY: checked non-null.
        unsafe { out.write(registration.token) };
    }
    hub.deliver(found);
    S_OK
}
/// Guide button and keyboard layout callbacks: neither ever changes here.
extern "system" fn register_other(
    _: This,
    _device: *const c_void,
    _context: *mut c_void,
    _callback: *const c_void,
    out: *mut u64,
) -> HRESULT {
    token(out)
}

fn forget(this: This, token: u64) {
    let mut state = hub(this).state();
    state.callbacks.retain(|r| r.token != token);
    state.pending.retain(|e| e.registration.token != token);
}
extern "system" fn stop_callback(this: This, token: u64) {
    forget(this, token);
}
/// Stops the callback, then waits up to `timeout` µs for a call of it that
/// is running; false on time-out, or from inside that callback (it cannot
/// wait for itself), as documented. Either way it is never called again.
extern "system" fn unregister_callback(this: This, token: u64, timeout: u64) -> bool {
    forget(this, token);
    let hub = hub(this);
    let me = std::thread::current().id();
    let deadline = Instant::now().checked_add(Duration::from_micros(timeout));
    let mut state = hub.state();
    loop {
        let running = state.running.iter().filter(|r| r.0 == token);
        if running.clone().any(|r| r.1 == me) {
            return false;
        }
        if running.count() == 0 {
            return true;
        }
        state = match deadline {
            None => hub.returned.wait(state).unwrap_or_else(PoisonError::into_inner),
            Some(deadline) => {
                let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                    return false;
                };
                let waited = hub.returned.wait_timeout(state, left);
                waited.unwrap_or_else(PoisonError::into_inner).0
            }
        };
    }
}

/// Dispatcher and aggregate device: no title of ours asks for them.
extern "system" fn create_dispatcher(_: This, out: Out) -> HRESULT {
    tracing::warn!("input: dispatcher not implemented");
    fail(out, E_NOTIMPL)
}
extern "system" fn create_aggregate(_: This, _kind: u32, out: Out) -> HRESULT {
    tracing::warn!("input: aggregate device not implemented");
    fail(out, E_NOTIMPL)
}
extern "system" fn find_by_id(this: This, id: *const [u8; 32], out: Out) -> HRESULT {
    if id.is_null() || out.is_null() {
        return fail(out, E_INVALIDARG);
    }
    // SAFETY: checked non-null; the title passes a device id.
    let id = unsafe { &*id };
    match hub(this).devices.iter().find(|d| d.info.id == *id) {
        Some(device) => {
            // SAFETY: checked non-null.
            unsafe { out.write((device as *const Device).cast()) };
            S_OK
        }
        None => fail(out, DEVICE_NOT_FOUND),
    }
}
/// Lookup by object, platform handle or platform string: our devices have
/// none of these.
extern "system" fn find_device(_: This, _value: *const c_void, out: Out) -> HRESULT {
    fail(out, DEVICE_NOT_FOUND)
}
extern "system" fn enable_oem_device(
    _: This,
    _vendor: u16,
    _product: u16,
    _interface: u8,
    _collection: u8,
) -> HRESULT {
    S_OK
}
extern "system" fn set_focus_policy(_: This, _policy: u32) {}

static INPUT: Table<22> = Table([
    no_interface as *const (),        // 0x00
    add_ref as *const (),             // 0x08 AddRef
    add_ref as *const (),             // 0x10 Release
    timestamp as *const (),           // 0x18
    current_reading as *const (),     // 0x20
    next_reading as *const (),        // 0x28
    previous_reading as *const (),    // 0x30
    temporal_reading as *const (),    // 0x38
    register_reading as *const (),    // 0x40
    register_device as *const (),     // 0x48
    register_other as *const (),      // 0x50 guide button
    register_other as *const (),      // 0x58 keyboard layout
    stop_callback as *const (),       // 0x60
    unregister_callback as *const (), // 0x68
    create_dispatcher as *const (),   // 0x70
    create_aggregate as *const (),    // 0x78
    find_by_id as *const (),          // 0x80
    find_device as *const (),         // 0x88 by object
    find_device as *const (),         // 0x90 by platform handle
    find_device as *const (),         // 0x98 by platform string
    enable_oem_device as *const (),   // 0xa0
    set_focus_policy as *const (),    // 0xa8
]);

extern "system" fn device_info(this: *const Device) -> *const DeviceInfo {
    // SAFETY: one of our devices.
    unsafe { &(*this).info }
}
extern "system" fn device_status(this: *const Device) -> u32 {
    // SAFETY: one of our devices.
    let device = unsafe { &*this };
    if device.hub().state().slots[device.index].connected {
        STATUS_CONNECTED
    } else {
        0
    }
}
// shortcut: trigger motors are dropped. XInput has none; SDL drives them
// (`SDL_RumbleGamepadTriggers`) on pads that have them, and is not asked to.
// The title sends trigger levels in slot 0x50.
extern "system" fn set_rumble(this: *const Device, params: *const [f32; 4]) {
    // SAFETY: one of our devices.
    let device = unsafe { &*this };
    if device.index != PAD {
        return;
    }
    let feedback = Feedback::current();
    if !feedback.enabled() {
        return;
    }
    let [low, high, left_trigger, right_trigger] = if params.is_null() {
        [0.0; 4]
    } else {
        // SAFETY: checked non-null; four motor levels.
        unsafe { *params }
    };
    if playstation::enabled() {
        playstation::set_levels(feedback, left_trigger, right_trigger);
    }
    let speed = |level: f32| (level.clamp(0.0, 1.0) * f32::from(u16::MAX)) as u16;
    // The call returns at once, as the API's does: the levels are left for
    // the rumble thread, which sets the newest on the host. The title calls
    // this from its input update; the host's call can block, and under the
    // source's lock it held up the readings as well.
    let asked = Instant::now();
    let wanted = feedback.motors(speed(low), speed(high));
    device.hub().rumble.store(wanted.0, Ordering::Relaxed);
    stats::rumble(asked.elapsed());
}

extern "system" fn unsupported<const SLOT: usize>(_: *const c_void) -> HRESULT {
    tracing::warn!(
        slot = format_args!("{SLOT:#x}"),
        "input device: method not implemented"
    );
    E_NOTIMPL
}

static DEVICE: Table<21> = Table([
    no_interface as *const (),        // 0x00
    add_ref as *const (),             // 0x08 AddRef
    add_ref as *const (),             // 0x10 Release
    device_info as *const (),         // 0x18
    device_status as *const (),       // 0x20
    unsupported::<0x28> as *const (), // battery
    unsupported::<0x30> as *const (), // force feedback
    unsupported::<0x38> as *const (), //
    unsupported::<0x40> as *const (), //
    unsupported::<0x48> as *const (), // haptics
    set_rumble as *const (),          // 0x50
    unsupported::<0x58> as *const (), // input synchronization
    unsupported::<0x60> as *const (), //
    unsupported::<0x68> as *const (), // power off
    unsupported::<0x70> as *const (), // raw device access
    unsupported::<0x78> as *const (), //
    unsupported::<0x80> as *const (), //
    unsupported::<0x88> as *const (), //
    unsupported::<0x90> as *const (), //
    unsupported::<0x98> as *const (), //
    unsupported::<0xa0> as *const (), //
]);

fn reading<'a>(this: *const Reading) -> &'a Reading {
    // SAFETY: a reading we handed out and the title still holds.
    unsafe { &*this }
}
extern "system" fn reading_add_ref(this: *const Reading) -> u32 {
    reading(this).refs.fetch_add(1, Ordering::Relaxed) + 1
}
extern "system" fn reading_release(this: *const Reading) -> u32 {
    let left = reading(this).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        // SAFETY: the last reference is gone; `Ref::new` boxed it.
        drop(unsafe { Box::from_raw(this.cast_mut()) });
    }
    left
}
extern "system" fn input_kind(this: *const Reading) -> u32 {
    reading(this).kind()
}
extern "system" fn sequence_number(this: *const Reading, kind: u32) -> u64 {
    let reading = reading(this);
    if reading.kind() & kind != 0 {
        reading.sequence
    } else {
        0
    }
}
extern "system" fn reading_timestamp(this: *const Reading) -> u64 {
    reading(this).timestamp
}
extern "system" fn reading_device(this: *const Reading, out: *mut *const Device) {
    if !out.is_null() {
        // SAFETY: checked non-null; devices need no reference.
        unsafe { out.write(reading(this).device) };
    }
}
extern "system" fn key_count(this: *const Reading) -> u32 {
    match &reading(this).value {
        Value::Keys(keys) => keys.len() as u32,
        Value::Pad(_) => 0,
    }
}
extern "system" fn key_state(this: *const Reading, count: u32, out: *mut KeyState) -> u32 {
    let Value::Keys(keys) = &reading(this).value else {
        return 0;
    };
    if out.is_null() {
        return 0;
    }
    let n = keys.len().min(count as usize);
    // SAFETY: the title passes room for `count` keys.
    unsafe { std::ptr::copy_nonoverlapping(keys.as_ptr(), out, n) };
    n as u32
}
extern "system" fn gamepad_state(this: *const Reading, out: *mut PadState) -> bool {
    match &reading(this).value {
        Value::Pad(state) if !out.is_null() => {
            // SAFETY: checked non-null.
            unsafe { out.write(*state) };
            true
        }
        _ => false,
    }
}
/// Kinds our devices do not have: no count, no state.
extern "system" fn nothing(_: *const c_void) -> usize {
    0
}

static READING: Table<25> = Table([
    no_interface as *const (),      // 0x00
    reading_add_ref as *const (),   // 0x08
    reading_release as *const (),   // 0x10
    input_kind as *const (),        // 0x18
    sequence_number as *const (),   // 0x20
    reading_timestamp as *const (), // 0x28
    reading_device as *const (),    // 0x30
    nothing as *const (),           // 0x38 raw report
    nothing as *const (),           // 0x40 controller axes, buttons, switches
    nothing as *const (),           // 0x48
    nothing as *const (),           // 0x50
    nothing as *const (),           // 0x58
    nothing as *const (),           // 0x60
    nothing as *const (),           // 0x68
    key_count as *const (),         // 0x70
    key_state as *const (),         // 0x78
    nothing as *const (),           // 0x80 mouse
    nothing as *const (),           // 0x88 touch
    nothing as *const (),           // 0x90
    nothing as *const (),           // 0x98 motion
    nothing as *const (),           // 0xa0 arcade stick
    nothing as *const (),           // 0xa8 flight stick
    gamepad_state as *const (),     // 0xb0
    nothing as *const (),           // 0xb8 racing wheel
    nothing as *const (),           // 0xc0 UI navigation
]);

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "gameinput",
        dlls: &["gameinput.dll"],
        // Titles import it by ordinal only.
        exports: vec![HleExport {
            name: "#1",
            address: GameInputCreate as *const () as usize,
        }],
    }
}

/// Host input: XInput pads, the keyboard while our process has focus.
mod host {
    use std::time::{Duration, Instant};

    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW,
    };
    use windows_sys::Win32::UI::Input::XboxController::{
        XINPUT_GAMEPAD, XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK,
        XINPUT_GAMEPAD_DPAD_DOWN, XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT,
        XINPUT_GAMEPAD_DPAD_UP, XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_LEFT_THUMB,
        XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START,
        XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y, XINPUT_STATE, XINPUT_VIBRATION, XInputGetState,
        XInputSetState,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, WM_ACTIVATE, WM_APPCOMMAND, WM_KEYDOWN,
        WM_KEYUP, WM_SETFOCUS, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    use super::*;

    /// Asking XInput about an empty slot is slow (up to 67 ms),
    /// so a thread of its own does it, this often
    /// ([`empty_slots`]); the poll thread asks only about slots with a pad.
    const EMPTY_SLOT_RECHECK: Duration = Duration::from_secs(1);
    /// Per host slot: a pad was there when it was last asked about.
    static CONNECTED: [std::sync::atomic::AtomicBool; PADS] = [const { std::sync::atomic::AtomicBool::new(false) }; PADS];
    /// A trigger pressed past this counts as down in the edge lines.
    const TRIGGER_DOWN: u8 = 128;

    /// Asks XInput about every slot that had no pad when last asked.
    fn empty_slots() {
        for (slot, connected) in CONNECTED.iter().enumerate() {
            if connected.load(Ordering::Relaxed) {
                continue;
            }
            let mut state = XINPUT_STATE::default();
            let asked = Instant::now();
            // SAFETY: room for the state.
            let found = unsafe { XInputGetState(slot as u32, &mut state) } == 0;
            stats::get_state(asked.elapsed(), false);
            connected.store(found, Ordering::Relaxed);
        }
    }

    const BUTTONS: [(u16, u32); 14] = [
        (XINPUT_GAMEPAD_START, MENU),
        (XINPUT_GAMEPAD_BACK, VIEW),
        (XINPUT_GAMEPAD_A, A),
        (XINPUT_GAMEPAD_B, B),
        (XINPUT_GAMEPAD_X, X),
        (XINPUT_GAMEPAD_Y, Y),
        (XINPUT_GAMEPAD_DPAD_UP, UP),
        (XINPUT_GAMEPAD_DPAD_DOWN, DOWN),
        (XINPUT_GAMEPAD_DPAD_LEFT, LEFT),
        (XINPUT_GAMEPAD_DPAD_RIGHT, RIGHT),
        (XINPUT_GAMEPAD_LEFT_SHOULDER, LEFT_SHOULDER),
        (XINPUT_GAMEPAD_RIGHT_SHOULDER, RIGHT_SHOULDER),
        (XINPUT_GAMEPAD_LEFT_THUMB, LEFT_STICK),
        (XINPUT_GAMEPAD_RIGHT_THUMB, RIGHT_STICK),
    ];

    /// Raw values, no dead zone: titles apply their own.
    pub(super) fn convert(pad: &XINPUT_GAMEPAD) -> PadState {
        let stick = |v: i16| (f32::from(v) / 32767.0).max(-1.0);
        PadState {
            buttons: BUTTONS
                .iter()
                .filter(|(host, _)| pad.wButtons & host != 0)
                .fold(0, |all, (_, bit)| all | bit),
            left_trigger: f32::from(pad.bLeftTrigger) / 255.0,
            right_trigger: f32::from(pad.bRightTrigger) / 255.0,
            left_x: stick(pad.sThumbLX),
            left_y: stick(pad.sThumbLY),
            right_x: stick(pad.sThumbRX),
            right_y: stick(pad.sThumbRY),
        }
    }

    /// Our button bits as XInput's.
    pub(super) fn xinput_buttons(buttons: u32) -> u16 {
        BUTTONS.iter().filter(|(_, bit)| buttons & bit != 0).fold(0, |all, (host, _)| all | host)
    }

    #[derive(Default)]
    pub(super) struct Host {
        packets: Packets,
    }

    impl Source for Host {
        fn pad(&mut self, slot: usize) -> Option<(PadState, u32)> {
            // The slots are asked about once here, so that the first poll
            // sees the pads there are, then by a thread of their own.
            static EMPTY: std::sync::Once = std::sync::Once::new();
            EMPTY.call_once(|| {
                empty_slots();
                std::thread::spawn(|| {
                    larp_tracy::thread_name("gameinput: empty slots");
                    loop {
                        std::thread::sleep(EMPTY_SLOT_RECHECK);
                        empty_slots();
                    }
                });
            });
            if !CONNECTED[slot].load(Ordering::Relaxed) {
                return None;
            }
            let mut state = XINPUT_STATE::default();
            let asked = Instant::now();
            // SAFETY: room for the state.
            let failed = unsafe { XInputGetState(slot as u32, &mut state) } != 0;
            stats::get_state(asked.elapsed(), !failed);
            if failed {
                CONNECTED[slot].store(false, Ordering::Relaxed);
                self.packets.gone(slot);
                return None;
            }
            let down = u32::from(state.Gamepad.wButtons)
                | (u32::from(state.Gamepad.bLeftTrigger >= TRIGGER_DOWN) << 16)
                | (u32::from(state.Gamepad.bRightTrigger >= TRIGGER_DOWN) << 17);
            let pad = convert(&state.Gamepad);
            self.packets.read(slot, state.dwPacketNumber, down);
            Some((pad, 0))
        }

        fn keys(&mut self) -> Vec<KeyState> {
            keys()
        }

        fn rumbler(&self) -> Rumbler {
            Box::new(|slot, request| {
                // Every slot is asked to rumble; XInput is slow on an empty one.
                if !CONNECTED[slot].load(Ordering::Relaxed) {
                    return;
                }
                let (low, high) = request.speeds();
                let speeds = XINPUT_VIBRATION {
                    wLeftMotorSpeed: low,
                    wRightMotorSpeed: high,
                };
                let asked = Instant::now();
                // SAFETY: a valid vibration; an empty slot just fails.
                unsafe { XInputSetState(slot as u32, &speeds) };
                stats::set_state(asked.elapsed());
            })
        }
    }

    /// Defined and OEM Win32 virtual-key codes in `0x08..=0xFE`, excluding
    /// generic modifier keys `0x10..=0x12` (left/right modifiers `0xA0..=0xA5`
    /// are queried instead) and reserved/unassigned slots.
    const VALID_VKS: &[u8] = &[
        0x08, 0x09, 0x0C, 0x0D, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D,
        0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C,
        0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x41, 0x42,
        0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50, 0x51,
        0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5F, 0x60, 0x61,
        0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x6B, 0x6C, 0x6D, 0x6E, 0x6F, 0x70,
        0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x7B, 0x7C, 0x7D, 0x7E, 0x7F,
        0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96,
        0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE,
        0xAF, 0xB0, 0xB1, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xBA, 0xBB, 0xBC, 0xBD, 0xBE, 0xBF,
        0xC0, 0xC1, 0xC2, 0xDB, 0xDC, 0xDD, 0xDE, 0xDF, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7,
        0xE9, 0xEA, 0xEB, 0xEC, 0xED, 0xEE, 0xEF, 0xF0, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7,
        0xF8, 0xF9, 0xFA, 0xFB, 0xFC, 0xFD, 0xFE,
    ];

    /// Minimum elapsed `GetTickCount()` time past `LASTINPUTINFO::dwTime` before
    /// idle-skip activates (`32 ms` > two `15.6 ms` system timer ticks), closing
    /// the same-tick granularity window where a key press shares `dwTime` with a
    /// preceding mouse/keyboard event.
    const INPUT_TICK_SETTLE_MS: u32 = 32;

    /// Safety rescan cadence while completely idle (`125` × `8 ms` = `1 s`), in
    /// case a virtual input driver bypasses both `GetLastInputInfo` and `WndProc`.
    const SAFETY_RESCAN_POLLS: u32 = 125;

    static KEY_EVENT_EPOCH: AtomicU64 = AtomicU64::new(0);

    /// Secondary wakeup hook from `mnk::window_message` (for synthetic
    /// `PostMessage` key events that bypass the kernel Raw Input Thread);
    /// primary zero-latency wakeup uses `GetLastInputInfo` so `16 ms` taps are
    /// never delayed by the title's frame-rate message pump.
    pub(super) fn note_window_message(message: u32) {
        if matches!(
            message,
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_APPCOMMAND | WM_SETFOCUS
                | WM_ACTIVATE
        ) {
            KEY_EVENT_EPOCH.fetch_add(1, Ordering::Release);
        }
    }

    #[derive(Default)]
    struct KeyPollTracker {
        was_focused: bool,
        last_fg_hwnd: usize,
        had_held: bool,
        last_input_tick: u32,
        tick_settled: bool,
        last_epoch: u64,
        idle_polls: u32,
    }

    impl KeyPollTracker {
        fn on_unfocused(&mut self) {
            self.was_focused = false;
            self.last_fg_hwnd = 0;
            self.had_held = false;
            self.tick_settled = false;
            self.idle_polls = 0;
        }

        fn should_scan(
            &mut self,
            fg_hwnd: usize,
            input_tick: Option<u32>,
            now_tick: u32,
            epoch: u64,
        ) -> bool {
            let input_idle = input_tick.is_some_and(|tick| {
                self.tick_settled
                    && tick == self.last_input_tick
                    && now_tick.wrapping_sub(tick) >= INPUT_TICK_SETTLE_MS
            });
            let need = !self.was_focused
                || fg_hwnd != self.last_fg_hwnd
                || self.had_held
                || epoch != self.last_epoch
                || !input_idle
                || self.idle_polls >= SAFETY_RESCAN_POLLS;
            if !need {
                self.idle_polls = self.idle_polls.saturating_add(1);
            }
            need
        }

        fn record_scan(
            &mut self,
            fg_hwnd: usize,
            input_tick: Option<u32>,
            now_tick: u32,
            epoch: u64,
            any_held: bool,
            raced: bool,
        ) {
            self.was_focused = true;
            self.last_fg_hwnd = fg_hwnd;
            self.had_held = any_held;
            self.last_epoch = epoch;
            self.idle_polls = 0;
            if raced {
                self.tick_settled = false;
            } else if let Some(tick) = input_tick {
                self.last_input_tick = tick;
                self.tick_settled = now_tick.wrapping_sub(tick) >= INPUT_TICK_SETTLE_MS;
            } else {
                self.tick_settled = false;
            }
        }
    }

    thread_local! {
        static KEY_POLL: std::cell::RefCell<KeyPollTracker> =
            std::cell::RefCell::new(KeyPollTracker::default());
    }

    /// Tick timestamp of the last hardware or injected keyboard/mouse event from
    /// the kernel Raw Input Thread (unaffected by gamepad HID or title message
    /// pump stalls).
    fn last_input_tick() -> Option<u32> {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `cbSize` matches `LASTINPUTINFO`.
        (unsafe { GetLastInputInfo(&mut info) } != 0).then_some(info.dwTime)
    }

    /// Keys held down while our process has focus, none without it.
    pub(super) fn keys() -> Vec<KeyState> {
        let Some(fg_hwnd) = focused_hwnd() else {
            KEY_POLL.with(|cell| cell.borrow_mut().on_unfocused());
            return Vec::new();
        };
        let input_tick = last_input_tick();
        // SAFETY: plain tick-count query.
        let now_tick = unsafe { GetTickCount() };
        let epoch = KEY_EVENT_EPOCH.load(Ordering::Acquire);
        let need_scan = KEY_POLL.with(|cell| {
            cell.borrow_mut().should_scan(fg_hwnd, input_tick, now_tick, epoch)
        });
        if !need_scan {
            return Vec::new();
        }
        // Left/right modifier keys only, as devices report them; no mouse buttons (below 0x08).
        let held = VALID_VKS
            .iter()
            .copied()
            // SAFETY: plain queries.
            .filter(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0);
        let states = key_states(held);
        let tick_after = last_input_tick();
        let epoch_after = KEY_EVENT_EPOCH.load(Ordering::Acquire);
        let raced = tick_after != input_tick || epoch_after != epoch;
        KEY_POLL.with(|cell| {
            cell.borrow_mut().record_scan(
                fg_hwnd,
                input_tick,
                now_tick,
                epoch,
                !states.is_empty(),
                raced,
            );
        });
        states
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn key_states_preserve_order_and_virtual_keys() {
            let keys = key_states([b'A', b'B', b'Z'].into_iter());

            assert_eq!(
                keys.iter().map(|key| key.virtual_key).collect::<Vec<_>>(),
                [b'A', b'B', b'Z']
            );
            assert!(keys.iter().all(|key| key.code_point == 0 && !key.dead_key));
        }

        #[test]
        fn valid_vks_table_is_sorted_unique_and_covers_standard_and_intl_keys() {
            assert!(VALID_VKS.windows(2).all(|w| w[0] < w[1]));
            assert!(VALID_VKS.iter().all(|&vk| (0x08..=0xFE).contains(&vk) && !(0x10..=0x12).contains(&vk)));
            for vk in (b'0'..=b'9').chain(b'A'..=b'Z').chain(0x70..=0x87).chain(0xA0..=0xA5) {
                assert!(VALID_VKS.binary_search(&vk).is_ok(), "missing vk {vk:#x}");
            }
            for &vk in &[
                0x08u8, 0x09, 0x0D, 0x1A, 0x1B, 0x20, 0x25, 0x26, 0x27, 0x28, 0x2C, 0x2D, 0x2E,
                0x92, 0xC1, 0xC2, 0xE2, 0xE7,
            ] {
                assert!(VALID_VKS.binary_search(&vk).is_ok(), "missing vk {vk:#x}");
            }
        }

        #[test]
        fn last_input_tick_succeeds_on_windows() {
            assert!(last_input_tick().is_some());
        }

        #[test]
        fn key_poll_tracker_uses_last_input_tick_with_settle_and_wraparound() {
            let mut t = KeyPollTracker::default();
            let hwnd = 0x1234usize;

            // First focused poll always scans; if input tick is not yet settled (< 32 ms),
            // subsequent polls keep scanning until the settle window passes.
            assert!(t.should_scan(hwnd, Some(1000), 1000, 1));
            t.record_scan(hwnd, Some(1000), 1000, 1, false, false);
            assert!(t.should_scan(hwnd, Some(1000), 1016, 1));
            t.record_scan(hwnd, Some(1000), 1016, 1, false, false);

            // Once >= 32 ms have elapsed with no new input, the settle scan arms idle-skip.
            assert!(t.should_scan(hwnd, Some(1000), 1032, 1));
            t.record_scan(hwnd, Some(1000), 1032, 1, false, false);

            // Idle polls skip until the safety cadence elapses.
            for i in 0..SAFETY_RESCAN_POLLS {
                assert!(!t.should_scan(hwnd, Some(1000), 1040 + i * 8, 1));
            }
            assert!(t.should_scan(hwnd, Some(1000), 2040, 1));
            t.record_scan(hwnd, Some(1000), 2040, 1, false, false);

            // Immediate wakeup on any kernel input tick change — even with ZERO WndProc epoch bump
            // (covers 16 ms taps during 30 fps frame stalls, PrintScreen, and media keys).
            assert!(t.should_scan(hwnd, Some(2048), 2048, 1));
            t.record_scan(hwnd, Some(2048), 2048, 1, true, false);

            // While a key is held, every poll scans so releases are never delayed.
            assert!(t.should_scan(hwnd, Some(2048), 2100, 1));
            t.record_scan(hwnd, Some(2048), 2100, 1, false, false);
            assert!(!t.should_scan(hwnd, Some(2048), 2108, 1));

            // WndProc epoch bump still wakes even if GetLastInputInfo did not change (PostMessage).
            assert!(t.should_scan(hwnd, Some(2048), 2116, 2));
            t.record_scan(hwnd, Some(2048), 2116, 2, false, false);

            // Mid-scan race forces the next poll to rescan.
            assert!(!t.should_scan(hwnd, Some(2048), 2124, 2));
            t.record_scan(hwnd, Some(2048), 2124, 2, false, true);
            assert!(t.should_scan(hwnd, Some(2048), 2132, 2));
            t.record_scan(hwnd, Some(2048), 2132, 2, false, false);

            // Focus loss + regain or foreground window switch forces a scan.
            t.on_unfocused();
            assert!(t.should_scan(hwnd, Some(2048), 2140, 2));
            t.record_scan(hwnd, Some(2048), 2140, 2, false, false);
            assert!(t.should_scan(0x9999, Some(2048), 2148, 2));
            t.record_scan(0x9999, Some(2048), 2148, 2, false, false);

            // GetLastInputInfo failure always falls back to scanning.
            assert!(t.should_scan(0x9999, None, 2156, 2));

            // 32-bit GetTickCount wraparound across u32::MAX -> 0 stays settled.
            let near_max = u32::MAX - 10;
            assert!(t.should_scan(hwnd, Some(near_max), near_max.wrapping_add(40), 2));
            t.record_scan(hwnd, Some(near_max), near_max.wrapping_add(40), 2, false, false);
            assert!(!t.should_scan(hwnd, Some(near_max), near_max.wrapping_add(48), 2));
            assert!(t.should_scan(hwnd, Some(near_max.wrapping_add(50)), near_max.wrapping_add(50), 2));
        }
    }

    fn key_states(held: impl Iterator<Item = u8>) -> Vec<KeyState> {
        held.map(|vk| KeyState {
            // SAFETY: plain query.
            scan_code: super::extended_scan_code(
                vk,
                unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX) },
            ),
            virtual_key: vk,
            // shortcut: no characters (code point 0);
            // the title reads scan codes and virtual keys only.
            ..Default::default()
        })
        .collect()
    }

    /// The foreground window if it belongs to our process (the title's or our fallback).
    fn focused_hwnd() -> Option<usize> {
        let mut process = 0;
        // SAFETY: plain queries; a null window gives process 0.
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return None;
            }
            GetWindowThreadProcessId(fg, &mut process);
            (process == GetCurrentProcessId()).then_some(fg as usize)
        }
    }

}

/// Applies the `0xE000` extended-key scan-code prefix for navigation, arrow,
/// numpad-divide, Windows/Apps, and right-side modifier keys.
pub(super) fn extended_scan_code(vk: u8, raw_scan: u32) -> u32 {
    let extended = matches!(
        vk,
        0x21..=0x28 | 0x2D | 0x2E | 0x5B..=0x5D | 0x6F | 0xA3 | 0xA5
    );
    if extended {
        raw_scan | 0xE000
    } else {
        raw_scan
    }
}

#[cfg(test)]
mod extended_scan_tests {
    use super::extended_scan_code;

    #[test]
    fn extended_scan_code_flags_arrows_and_nav_keys() {
        for &(vk, raw) in &[
            (0x21u8, 0x49u32),
            (0x22, 0x51),
            (0x23, 0x4F),
            (0x24, 0x47),
            (0x25, 0x4B),
            (0x26, 0x48),
            (0x27, 0x4D),
            (0x28, 0x50),
            (0x2D, 0x52),
            (0x2E, 0x53),
            (0x5B, 0x5B),
            (0x5C, 0x5C),
            (0x5D, 0x5D),
            (0x6F, 0x35),
            (0xA3, 0x1D),
            (0xA5, 0x38),
        ] {
            assert_eq!(extended_scan_code(vk, raw), raw | 0xE000, "vk {vk:#x}");
        }
        for &(vk, raw) in &[
            (b'W', 0x11u32),
            (0x20, 0x39),
            (0x60, 0x52),
            (0x64, 0x4B),
            (0x68, 0x48),
            (0xA0, 0x2A),
            (0xA2, 0x1D),
            (0xA4, 0x38),
        ] {
            assert_eq!(extended_scan_code(vk, raw), raw, "vk {vk:#x}");
        }
    }
}
