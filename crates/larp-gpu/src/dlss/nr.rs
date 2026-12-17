//! NVIDIA DLSS 5 neural rendering ("DLSS-NR") on the title's finished
//! picture. Experimental and off by default. Enable via F10 or the launcher.
//!
//! Adapted from bangforyourbuck-sudo (VODKA #479, 27e8bae), with the
//! capability and debounce design from somacoder (#272, f83fb8d). Based on
//! work by Git-Uzair and morphberry, HDR by Giuseppe Barchetta and
//! resolution scaling by Jx275. GPL-3.0.
//!
//! Feature 18 is reserved in the public NGX headers. The parameter names
//! come from the community integrations and may change with the driver.
//!
//! Native Windows, GeForce RTX only. Every copy of nvngx_dlssnr.dll on
//! NGX's search path must be Authenticode-signed by NVIDIA Corporation.
//! Prefer the signed model when NGX reports support. The separate openNR
//! backend accepts only the pinned build in dlss-nr-compat, outside NGX's
//! folders (larpcity/larp#3157, @Git-Uzair, @morphberry, @clshortfuse).
//!
//! It runs at the title's present ([`present`], from `Host::present`), on
//! the picture the title hands to the display, before frame generation
//! reads it, so generated frames are made from the picture it gives. Its
//! guides are the frame's depth and motion vectors, the copies frame
//! generation gathers at the title's upscaler dispatch
//! ([`crate::dlssfg::peek_for_nr`]); a present without them (a menu, a
//! film) is shown as it is. All on a list of ours on the graphics queue,
//! behind the title's lists and before the present's own: behind every
//! compute flight of the title's in the air too, and marked so that its
//! later compute work goes behind it, since the picture and the guides
//! may be made there (`Host::run_own_over_picture`). It holds the picture
//! until it has run (`nr/shader.hlsl` does the colour work):
//!
//! - a pass of ours makes the "proxy" the model is shown: the picture as
//!   8-bit, display-encoded colour at the model's working size ([`scale`]:
//!   100%, 75%, 50% or 25% of each side). An HDR10 picture is
//!   brought to linear light relative to the paper white and pressed into
//!   the proxy's range by one hue-keeping scalar;
//! - the model is evaluated on the proxy;
//! - a second pass lays the model's answer on the picture at its own size
//!   and in its own encoding, into a private presentation texture. The
//!   title's image is never a copy destination. Where the source matches
//!   the proxy (full-size SDR), we use the model's answer. Where the source
//!   is finer or brighter than that (the model worked smaller, or an HDR
//!   highlight was pressed into the proxy), the model's change is laid on
//!   as a ratio of each channel's light, so the picture keeps its own
//!   detail and highlights.
//!
//! Not done: the model's interface and mask inputs (planes the title lays
//! over its picture stay out of it; an interface drawn into the picture
//! goes through the model). A floating-point HDR picture (scRGB) is shown
//! as it is; the title presents HDR10.

mod runtime;
mod timing;

use crate::resource::HostTexture;
use std::any::Any;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::core::Interface;

use crate::dlss::{Map, succeeded};
use crate::host::{Host, transition};

/// `NVSDK_NGX_Feature_Reserved18` (`nvsdk_ngx_defs.h`): neural rendering.
const NGX_FEATURE_NEURAL_RENDERING: i32 = 18;

/// The state the proxy is in between lists: read by the model.
const PROXY_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
/// The model output rests in UAV state. The presentation surface rests in COMMON.
const OUTPUT_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;

/// The proxy's and the model's format: the one the model was seen to take.
const PROXY_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;

/// HDR10: the most a pixel's light is raised by the model's change (a
/// highlight in a part the model brightened as a whole, at a working size
/// below the picture's).
const MAX_RATIO: f32 = 2.0;

/// Evaluations NGX refuses in a row before neural rendering is given up.
const GIVE_UP_AFTER: u32 = 8;

// Only settings.ini drives these choices. No shader preparation inputs,
// polling or global search path changes. The direct safety override is read once.
// Zero is off, one is waiting for the runtime check. Values above one
// identify a specific activation, so a late probe cannot undo an F10 edit.
const PENDING: u64 = 1;
static ASKED_SCALE: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());
static EPOCH: AtomicU64 = AtomicU64::new(0);
static NEEDS_CLEANUP: AtomicBool = AtomicBool::new(false);
static GIVEN_UP: OnceLock<String> = OnceLock::new();
static ACTIVE_SCALE: AtomicU32 = AtomicU32::new(0);
static BUSY: AtomicU64 = AtomicU64::new(0);
static EVALUATED: AtomicU64 = AtomicU64::new(0);
static NO_INPUTS: AtomicU64 = AtomicU64::new(0);
static NOT_THIS_PICTURE: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static FEATURES: AtomicU64 = AtomicU64::new(0);

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// #3123 (@0xNic11). The owner is held even while NR is off, including
// after consuming an interrupted session. A second process cannot mistake
// a live marker for a crash or disarm another process's marker.
static RUN: OnceLock<Mutex<Run>> = OnceLock::new();
static DIRECT_LEGACY: AtomicBool = AtomicBool::new(false);
static CLOSED: AtomicBool = AtomicBool::new(false);

struct Run {
    _owner: File,
    marker: PathBuf,
    build: &'static str,
    admitted: bool,
    armed: bool,
}

fn ordinary(metadata: &fs::Metadata) -> io::Result<()> {
    const REPARSE_POINT: u32 = 0x400;
    if metadata.file_attributes() & REPARSE_POINT != 0 {
        return Err(io::Error::other("redirected NR session path"));
    }
    Ok(())
}

impl Run {
    fn acquire(marker: PathBuf, build: &'static str) -> io::Result<Self> {
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        let owner = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(marker.with_extension("owner"))?;
        ordinary(&owner.metadata()?)?;
        Ok(Self {
            _owner: owner,
            marker,
            build,
            admitted: false,
            armed: false,
        })
    }

    // Never parse a stale marker. Even a zero-byte write is evidence.
    fn start(&mut self) -> io::Result<bool> {
        match fs::symlink_metadata(&self.marker) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.admitted = true;
                Ok(true)
            }
            Err(e) => Err(e),
            Ok(meta) => {
                ordinary(&meta)?;
                fs::remove_file(&self.marker)?;
                Ok(false)
            }
        }
    }

    fn arm(&mut self, evidence: &str) -> io::Result<()> {
        let build = self.build;
        self.persist(|file| writeln!(file, "build={build:.128}\n{evidence:.512}"))
    }

    fn persist(&mut self, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
        if !self.admitted || self.armed {
            return Err(io::Error::other("NR admission closed"));
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&self.marker)?;
        // Keep a torn marker on failure. Never enter the backend before sync.
        write(&mut file)?;
        file.sync_all()?;
        self.armed = true;
        Ok(())
    }

    fn disarm(&mut self) -> io::Result<()> {
        if self.armed {
            ordinary(&fs::symlink_metadata(&self.marker)?)?;
            fs::remove_file(&self.marker)?;
            self.armed = false;
        }
        Ok(())
    }

    fn exit(&mut self, code: u32) -> io::Result<()> {
        if code == 0 {
            self.admitted = false;
            self.disarm()?;
        }
        Ok(())
    }
}

fn direct_override(value: Option<&str>) -> bool {
    value == Some("1")
}

/// Before settings are applied, including when the saved preference is off.
pub fn begin_run(marker: PathBuf, build: &'static str) {
    DIRECT_LEGACY.store(
        direct_override(std::env::var("LARP_NR_DIRECT_LEGACY").ok().as_deref()),
        Relaxed,
    );
    match Run::acquire(marker, build) {
        Ok(mut run) => {
            match run.start() {
                Ok(true) => {}
                Ok(false) => give_up("Previous NR session was interrupted".into()),
                Err(e) => session_error("Cannot check the NR session marker", e),
            }
            let _ = RUN.set(Mutex::new(run));
        }
        Err(e) => session_error("Cannot own the NR session lock", e),
    }
}

fn session_error(reason: &str, e: io::Error) {
    let detail = e
        .raw_os_error()
        .map_or_else(|| e.to_string(), |code| format!("error {code}"));
    give_up(format!("{reason} ({detail})"));
}

/// No presenter, fence or driver waits on the exit path. Serialize with
/// marker creation so no toggle can rearm it after a clean close.
pub fn clean_exit(code: u32) {
    if code == 0 {
        CLOSED.store(true, Relaxed);
        if let Some(run) = RUN.get()
            && let Err(e) = held(run).exit(code)
        {
            session_error("Cannot clear the NR session marker", e);
        }
    }
}

pub fn ask(on: Option<bool>) {
    if on.unwrap_or(false) {
        let _ = EPOCH.compare_exchange(0, PENDING, Relaxed, Relaxed);
    } else {
        EPOCH.store(0, Relaxed);
        ACTIVE_SCALE.store(0, Relaxed);
    }
}

pub fn asked() -> bool {
    EPOCH.load(Relaxed) != 0
}

/// Whether Neural Rendering is requested and has not permanently failed in this
/// session, so `cardmem` should reserve copy-placement headroom for its NGX
/// runtime.
pub(crate) fn reserve_active() -> bool {
    asked() && GIVEN_UP.get().is_none()
}

/// The dispatch path only needs an atomic read. Never verify a DLL or ask
/// the driver from a dispatch, a settings query or offline preparation.
pub(crate) fn epoch() -> u64 {
    match EPOCH.load(Relaxed) {
        0 | PENDING => 0,
        active => active,
    }
}

/// The model's working scale, each side as a part of the picture's: one
/// of the scales it is offered ([`SCALES`]), the nearest to what is asked.
pub fn ask_scale(scale: Option<f64>) {
    let bits = scale
        .filter(|v| v.is_finite())
        .map_or(1.0, |v| nearest_scale(v as f32))
        .to_bits();
    ASKED_SCALE.store(bits, Relaxed);
}

/// Fractions of each output dimension, largest first to break ties.
pub const SCALES: [f32; 4] = [1.0, 0.75, 0.5, 0.25];

fn nearest_scale(v: f32) -> f32 {
    let mut best = SCALES[0];
    for s in SCALES {
        if (s - v).abs() < (best - v).abs() {
            best = s;
        }
    }
    best
}

pub fn scale() -> f32 {
    f32::from_bits(ASKED_SCALE.load(Relaxed))
}

/// Keep using the current feature while a sequence of scale edits settles.
struct Resolution {
    applied: f32,
    pending: Option<(f32, Instant)>,
}

impl Resolution {
    fn new(applied: f32) -> Self {
        Self {
            applied,
            pending: None,
        }
    }

    fn update(&mut self, requested: f32, now: Instant) -> f32 {
        const DEBOUNCE: Duration = Duration::from_millis(250);
        match self.pending {
            _ if requested == self.applied => self.pending = None,
            Some((value, since)) if value == requested => {
                if now.duration_since(since) >= DEBOUNCE {
                    self.applied = value;
                    self.pending = None;
                }
            }
            _ => self.pending = Some((requested, now)),
        }
        self.applied
    }
}

/// The model's working size for a picture of `size` at `scale`: even, and
/// at least 64 pixels a side (the picture's own size at a scale of 1).
fn work_size(size: [u32; 2], scale: f32) -> [u32; 2] {
    if scale >= 1.0 {
        return size;
    }
    let side = |v: u32| (((v as f32 * scale).round() as u32) & !1).clamp(64.min(v), v);
    [side(size[0]), side(size[1])]
}

/// Model defaults shared by creation and evaluation.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tuning {
    preset: u32,
    style: u32,
    intensity: f32,
    local_structure: f32,
    local_tone: f32,
    skin_structure: f32,
    auto_mask: bool,
}

impl Tuning {
    const DEFAULT: Tuning = Tuning {
        preset: 0,
        style: 0,
        intensity: 1.0,
        local_structure: 1.0,
        local_tone: 0.0,
        skin_structure: -1.0,
        auto_mask: true,
    };

    /// Read by the model when the feature is made, and given again at
    /// every evaluation.
    fn set(&self, map: &Map) {
        map.set_f32(c"DLSSNR.Intensity", self.intensity);
        map.set_u32(c"DLSSNR.Style", self.style);
        map.set_f32(c"DLSSNR.LocalStructureStrength", self.local_structure);
        map.set_f32(c"DLSSNR.LocalToneStrength", self.local_tone);
        map.set_f32(c"DLSSNR.SkinStructureStrength", self.skin_structure);
        map.set_u32(c"DLSSNR.UseAutoMask", u32::from(self.auto_mask));
    }
}

fn feature_creation_error(result: u32) -> String {
    format!("NR {result:#x}. Check driver and Get Runtimes")
}

fn failure_status(why: &str) -> String {
    // One 74-column F10 row. Long driver errors remain in the local log.
    let message = format!("{why}. Restart to retry.");
    if message.chars().count() <= 74 {
        message
    } else {
        "Unavailable. See local log for details. Restart to retry.".into()
    }
}

/// The latest frame determines status. A cumulative count cannot establish
/// that a new resolution or a resumed scene actually evaluated.
pub fn status() -> String {
    if let Some(why) = GIVEN_UP.get() {
        return failure_status(why);
    }
    if !asked() {
        return String::new();
    }
    match PAUSE.load(Relaxed) {
        MEMORY => return "Paused for GPU memory. Waiting for 300 stable frames.".into(),
        DIRECT => return "Paused: openNR conflicts with DLSS FG and MFG Unlocker.".into(),
        _ => {}
    }
    if !crate::dlss::on() {
        return "Enable DLSS, FSR or XeSS upscaling to use Neural Rendering.".into();
    }
    let applied = f32::from_bits(ACTIVE_SCALE.load(Relaxed));
    if applied == 0.0 {
        return "Waiting for depth and motion vectors from DLSS, FSR or XeSS.".into();
    }
    let mut text = format!("Active at {}.", scale_name(applied));
    let requested = scale();
    if requested != applied {
        text.push_str(&format!(" Pending {}.", scale_name(requested)));
    }
    text
}

fn scale_name(scale: f32) -> String {
    format!("{:.0}% resolution", scale.min(1.0) * 100.0)
}

/// Keep the saved preference, but require fresh guides when upscaling resumes.
fn suspend() {
    let _ = EPOCH.fetch_update(Relaxed, Relaxed, |current| {
        (current > PENDING).then_some(PENDING)
    });
    ACTIVE_SCALE.store(0, Relaxed);
}

/// Ends neural rendering for the run, saying why once.
fn give_up(why: String) {
    suspend();
    if GIVEN_UP.set(why.clone()).is_ok() {
        tracing::warn!("DLSS neural rendering: off for the rest of the run: {why}");
    }
}

/// How our passes read and write the title's picture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Picture {
    /// HDR10: PQ over BT.2020.
    hdr: bool,
    /// The format our passes view the picture in.
    view: DXGI_FORMAT,
    /// That view decodes sRGB itself.
    srgb_view: bool,
    /// The resolved picture's format: the view's without sRGB (an
    /// unordered access view cannot be sRGB), and one a copy takes to the
    /// picture.
    store: DXGI_FORMAT,
}

/// The picture's resource format as our passes take it, where they can:
/// 8 or 10 bits a channel, and HDR10 (`hdr`, the swap chain's colour
/// space) only in 10 bits.
fn picture(resource: DXGI_FORMAT, hdr: bool) -> Option<Picture> {
    let (view, srgb_view) = match resource.0 {
        27 | 28 => (28, false),
        29 => (29, true),
        87 | 90 => (87, false),
        91 => (91, true),
        23 | 24 => (24, false),
        _ => return None,
    };
    if hdr && view != 24 {
        return None;
    }
    let store = match view {
        29 => 28,
        91 => 87,
        v => v,
    };
    Some(Picture {
        hdr,
        view: DXGI_FORMAT(view),
        srgb_view,
        store: DXGI_FORMAT(store),
    })
}

fn valid_surface(
    desc: &D3D12_RESOURCE_DESC,
    size: [u32; 2],
    format: DXGI_FORMAT,
    kind: Picture,
) -> bool {
    desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.Width == u64::from(size[0])
        && desc.Height == size[1]
        && size.into_iter().all(|side| side >= 64)
        && desc.MipLevels == 1
        && desc.DepthOrArraySize == 1
        && desc.SampleDesc.Count == 1
        && desc.SampleDesc.Quality == 0
        && desc.Flags.0 & D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE.0 == 0
        && format == kind.store
}

fn usable(device: &ID3D12Device, format: DXGI_FORMAT, store: bool, sample: bool) -> bool {
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT {
        Format: format,
        ..Default::default()
    };
    // SAFETY: a plain query into a struct of its size.
    let asked = unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_FORMAT_SUPPORT,
            (&raw mut support).cast(),
            size_of_val(&support) as u32,
        )
    };
    asked.is_ok()
        && support.Support1.0 & D3D12_FORMAT_SUPPORT1_SHADER_LOAD.0 != 0
        && (!sample || support.Support1.0 & D3D12_FORMAT_SUPPORT1_SHADER_SAMPLE.0 != 0)
        && (!store
            || (support.Support1.0 & D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0 != 0
                && support.Support2.0 & D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE.0 != 0))
}

fn fits_budget(memory: Option<crate::cardmem::Figures>, size: [u32; 2], work: [u32; 2]) -> bool {
    // Lower bound for the two proxy-sized textures and full-size resolve.
    // NGX can still refuse creation if its own allocations do not fit.
    let Some(crate::cardmem::Figures { budget, used, .. }) = memory else {
        return false;
    };
    let pixels = |[w, h]: [u32; 2]| u64::from(w) * u64::from(h);
    budget > used
        && budget - used
            >= pixels(size)
                .saturating_mul(4)
                .saturating_add(pixels(work).saturating_mul(8))
}

fn fresh_dispatch(serial: u64, last: u64) -> bool {
    serial != 0 && serial != last
}

fn slot_available(next: u64, finished: u64) -> bool {
    next.saturating_sub(u64::from(VIEW_RING)) <= finished
}

/// A motion vector scale as the upscalers take it: 0 says none, which is 1.
fn scale_or_one(v: f32) -> f32 {
    if v == 0.0 { 1.0 } else { v }
}

/// The part of a guide texture the frame uses, within the texture: the
/// whole texture where the frame did not say (a size of 0).
fn guide_region(used: [u32; 2], texture: [u32; 2]) -> [u32; 2] {
    [
        if used[0] == 0 {
            texture[0]
        } else {
            used[0].min(texture[0])
        },
        if used[1] == 0 {
            texture[1]
        } else {
            used[1].min(texture[1])
        },
    ]
}

/// The NGX feature and the map it is made and evaluated with.
struct Feature {
    inner: Arc<runtime::Feature>,
    /// Our fence's value behind the list that made it: evaluated only on
    /// lists that run after that one has finished.
    made_at: u64,
    /// Nothing was evaluated with it yet: the model's history starts anew.
    fresh: bool,
}

/// Our three textures: the proxy the model is shown and what it gives,
/// at its working size, and the resolved picture at the picture's.
struct Textures {
    proxy: ID3D12Resource,
    model: ID3D12Resource,
    resolved: Arc<HostTexture>,
}

/// What the textures and the feature are made for: made again when any of
/// it changes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Made {
    size: [u32; 2],
    work: [u32; 2],
    picture: Picture,
}

/// Our compute passes (`nr/shader.hlsl`): the root signature, the
/// pipeline and a ring of descriptors.
#[derive(Clone)]
struct Pass {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
}

const SHADER: &str = include_str!("nr/shader.hlsl");

/// The shader's constants, as its `Params`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Constants {
    mode: u32,
    hdr: u32,
    src_srgb: u32,
    same_size: u32,
    src: [u32; 2],
    work: [u32; 2],
    white: f32,
    max_ratio: f32,
    pad: [f32; 2],
}

const CONSTANT_WORDS: u32 = (size_of::<Constants>() / 4) as u32;
const _: () = assert!(CONSTANT_WORDS == 12);

/// Descriptors a frame takes: three views read and one written, for each
/// of the two passes.
const VIEWS_PER_FRAME: u32 = 8;
/// Frames whose descriptors are kept before they are written again: more
/// than lists of ours are ever in flight.
const VIEW_RING: u32 = 16;

impl Pass {
    fn new(device: &ID3D12Device) -> Result<Pass, String> {
        let ranges = [
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                NumDescriptors: 3,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 0,
            },
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
                NumDescriptors: 1,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 3,
            },
        ];
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                        Num32BitValues: CONSTANT_WORDS,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MaxLOD: f32::MAX,
            ShaderRegister: 0,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let code = crate::host::compile(
            SHADER,
            windows::core::s!("main"),
            windows::core::s!("cs_5_1"),
        )
        .map_err(|e| format!("its shader did not compile ({e})"))?;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        // SAFETY: the descriptions point at live parameters, ranges, sampler
        // and code; the blob's bytes are used before it is dropped.
        unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)
                .map_err(|e| format!("its root signature was refused ({e})"))?;
            let blob = blob.ok_or("no root signature blob")?;
            let bytes = std::slice::from_raw_parts(
                blob.GetBufferPointer().cast::<u8>(),
                blob.GetBufferSize(),
            );
            let root: ID3D12RootSignature = device
                .CreateRootSignature(0, bytes)
                .map_err(|e| format!("its root signature was not made ({e})"))?;
            let pipeline: ID3D12PipelineState = device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE {
                        pShaderBytecode: code.as_ptr().cast(),
                        BytecodeLength: code.len(),
                    },
                    ..Default::default()
                })
                .map_err(|e| format!("its pipeline was not made ({e})"))?;
            let views: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: kind,
                    NumDescriptors: VIEWS_PER_FRAME * VIEW_RING,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| format!("its descriptor heap was not made ({e})"))?;
            Ok(Pass {
                device: device.clone(),
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                root,
                pipeline,
                views,
            })
        }
    }

    /// Records one dispatch over `groups_of` pixels into `list`: `read` as
    /// t0 to t2 (none: a null view), `target` as u0, with `constants`.
    /// Descriptors from `slot` on are written: no list still to run may
    /// use them.
    ///
    /// # Safety
    /// An open list of ours; the resources live and in the states the
    /// views ask for until the list has run.
    unsafe fn dispatch(
        &self,
        list: &ID3D12GraphicsCommandList,
        slot: u32,
        read: [Option<(&ID3D12Resource, DXGI_FORMAT)>; 3],
        target: (&ID3D12Resource, DXGI_FORMAT),
        constants: &Constants,
        groups_of: [u32; 2],
    ) {
        let cpu = |at: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: self.cpu + ((slot + at) * self.step) as usize,
        };
        let srv = |format: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        };
        // SAFETY: the caller's.
        unsafe {
            for (at, view) in read.iter().enumerate() {
                let at = cpu(at as u32);
                match view {
                    Some((resource, format)) => {
                        self.device
                            .CreateShaderResourceView(*resource, Some(&srv(*format)), at)
                    }
                    None => self.device.CreateShaderResourceView(
                        None::<&ID3D12Resource>,
                        Some(&srv(PROXY_FORMAT)),
                        at,
                    ),
                }
                crate::shows::wrote(
                    at,
                    view.map(|(r, _)| r),
                    "as a view of neural rendering's passes",
                );
            }
            let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: target.1,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV {
                        MipSlice: 0,
                        PlaneSlice: 0,
                    },
                },
            };
            self.device.CreateUnorderedAccessView(
                target.0,
                None::<&ID3D12Resource>,
                Some(&uav),
                cpu(3),
            );
            crate::shows::wrote(
                cpu(3),
                Some(target.0),
                "as the target of neural rendering's passes",
            );
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetComputeRootSignature(&self.root);
            list.SetPipelineState(&self.pipeline);
            list.SetComputeRoot32BitConstants(0, CONSTANT_WORDS, (&raw const *constants).cast(), 0);
            list.SetComputeRootDescriptorTable(
                1,
                D3D12_GPU_DESCRIPTOR_HANDLE {
                    ptr: self.gpu + u64::from(slot * self.step),
                },
            );
            list.Dispatch(groups_of[0].div_ceil(8), groups_of[1].div_ceil(8), 1);
        }
    }
}

/// A title texture a list of ours reads, held until that list
/// has run (the title may let go of it before then), and let go of then
/// the way the host lets go of what its lists name ([`crate::host::retire`]).
struct Held(Option<ID3D12Resource>);

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(texture) = self.0.take() {
            crate::host::retire(texture);
        }
    }
}

/// A list of ours and its allocator, and our fence's value behind its last run.
struct OwnList {
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    sent: u64,
}

/// Everything neural rendering has on the host, under one lock.
struct State {
    fence: ID3D12Fence,
    /// The value last signalled behind a list of ours.
    sent: u64,
    lists: Vec<OwnList>,
    /// What the textures and the feature are made for.
    made_for: Option<Made>,
    /// Our passes, made at the first frame.
    pass: Option<Pass>,
    textures: Option<Textures>,
    session: Option<Arc<runtime::Backend>>,
    feature: Option<Feature>,
    /// Things lists of ours name, each until our fence passes its value.
    retiring: Vec<(u64, Box<dyn Any + Send>)>,
    /// The dispatch whose inputs were last evaluated with.
    last_serial: u64,
    epoch: u64,
    resolution: Resolution,
    timer: Option<timing::Timer>,
    /// The last present was not evaluated: the model's history is not of
    /// the frame before this one.
    gap: bool,
    failures: u32,
}

// SAFETY: host objects that are free-threaded, used by whoever holds the lock.
unsafe impl Send for State {}

const MEMORY: u32 = 1;
const DIRECT: u32 = 2;
static PAUSE: AtomicU32 = AtomicU32::new(0);

fn pause(reason: u32) {
    // The presenter is the sole writer. F10 only reads the snapshot.
    if PAUSE.load(Relaxed) != reason {
        PAUSE.store(reason, Relaxed);
        match reason {
            MEMORY => tracing::warn!("DLSS neural rendering: paused for GPU memory pressure"),
            DIRECT => tracing::warn!(
                "DLSS neural rendering: paused for openNR with DLSS FG and MFG Unlocker"
            ),
            _ => tracing::info!("DLSS neural rendering: resuming with fresh guides"),
        }
    }
}

// Lives across teardown and F10 changes. Only the presenter advances it.
#[derive(Default)]
struct Recovery {
    good: u16,
    last: Option<u64>,
}

impl Recovery {
    fn observe(&mut self, frame: u64, good: bool) -> bool {
        if !good {
            self.good = 0;
        } else if self.last != Some(frame) {
            self.good += 1;
        }
        self.last = Some(frame);
        self.good >= 300
    }
}

fn pressured(level: u32, memory: Option<crate::cardmem::Figures>) -> bool {
    level >= 3 || memory.is_some_and(|f| f.over_budget())
}

struct Presenter {
    state: Option<State>,
    recovery: Option<Recovery>,
}

static STATE: Mutex<Presenter> = Mutex::new(Presenter {
    state: None,
    recovery: None,
});

impl Presenter {
    fn memory_blocked(
        &mut self,
        frame: u64,
        level: u32,
        memory: Option<crate::cardmem::Figures>,
        size: [u32; 2],
        work: [u32; 2],
    ) -> bool {
        let bad = pressured(level, memory);
        if bad {
            self.recovery.get_or_insert_default();
        }
        let Some(recovery) = &mut self.recovery else {
            return false;
        };
        let good = !bad && self.state.is_none() && fits_budget(memory, size, work);
        if recovery.observe(frame, good) {
            self.recovery = None;
            return false;
        }
        true
    }

    fn stop(&mut self) {
        suspend();
        if NEEDS_CLEANUP.load(Relaxed) {
            release(&mut self.state);
            if self.state.is_none() {
                crate::dlssfg::release_nr_inputs();
                NEEDS_CLEANUP.store(false, Relaxed);
            }
        }
    }
}

fn reap_completed<T>(finished: u64, retiring: &mut Vec<(u64, T)>) -> Option<u64> {
    // D3D12 reports device removal as UINT64_MAX. No work can be inferred
    // complete, including timestamp readbacks and command allocator reuse.
    if finished == u64::MAX {
        return None;
    }
    retiring.retain(|(value, _)| *value > finished);
    Some(finished)
}

impl State {
    fn new(host: &Host) -> Option<State> {
        // SAFETY: plain object creation.
        let fence = unsafe {
            host.device
                .CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE)
        }
        .ok()?;
        Some(State {
            fence,
            sent: 0,
            lists: Vec::new(),
            made_for: None,
            pass: None,
            textures: None,
            session: None,
            feature: None,
            retiring: Vec::new(),
            last_serial: 0,
            epoch: epoch(),
            resolution: Resolution::new(scale()),
            timer: timing::Timer::new(host),
            gap: true,
            failures: 0,
        })
    }

    /// Lets go of what lists that have finished named; our fence's value.
    fn reap(&mut self) -> u64 {
        // SAFETY: our fence.
        let finished = unsafe { self.fence.GetCompletedValue() };
        let Some(finished) = reap_completed(finished, &mut self.retiring) else {
            crate::host::fail(format_args!(
                "DLSS neural rendering: device removed while checking the submission fence"
            ));
        };
        if let Some(timer) = &mut self.timer {
            timer.reap(finished);
        }
        finished
    }

    /// Keeps `thing` until the list of ours run last has finished.
    fn retire(&mut self, thing: Box<dyn Any + Send>) {
        self.retiring.push((self.sent, thing));
    }

    /// The feature and the textures, kept until no list names them.
    fn retire_made(&mut self) {
        if let Some(feature) = self.feature.take() {
            self.retire(Box::new(feature));
        }
        if let Some(textures) = self.textures.take() {
            self.retire(Box::new(textures));
        }
        self.made_for = None;
        self.gap = true;
    }

    /// Records with `record` into a list of ours whose last run has
    /// finished (a new one if none has), runs it on the graphics queue
    /// behind everything sent to it so far and every compute flight in the
    /// air, as a send the compute queue's later work goes behind
    /// (`Host::run_own_over_picture`), and signals our fence behind it.
    /// False if there was no list or it did not run.
    fn run(&mut self, host: &Host, record: impl FnOnce(&ID3D12GraphicsCommandList)) -> bool {
        let finished = self.reap();
        let index = match self.lists.iter().position(|l| l.sent <= finished) {
            Some(i) => i,
            None => {
                // SAFETY: plain object creation.
                let made = unsafe {
                    (|| -> windows::core::Result<OwnList> {
                        let allocator: ID3D12CommandAllocator = host
                            .device
                            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
                        let list: ID3D12GraphicsCommandList = host.device.CreateCommandList(
                            0,
                            D3D12_COMMAND_LIST_TYPE_DIRECT,
                            &allocator,
                            None,
                        )?;
                        crate::host::name(&list, || "dlss nr".to_owned());
                        list.Close()?;
                        Ok(OwnList {
                            allocator,
                            list,
                            sent: 0,
                        })
                    })()
                };
                match made {
                    Ok(list) => {
                        self.lists.push(list);
                        self.lists.len() - 1
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "DLSS neural rendering: no host list");
                        return false;
                    }
                }
            }
        };
        let own = &mut self.lists[index];
        // SAFETY: the list's last run has finished and `record` records into an open list.
        let recorded = unsafe {
            (|| -> windows::core::Result<()> {
                own.allocator.Reset()?;
                own.list.Reset(&own.allocator, None)?;
                record(&own.list);
                own.list.Close()
            })()
        };
        if let Err(error) = recorded {
            tracing::warn!(%error, "DLSS neural rendering: a list of ours did not record");
            return false;
        }
        // The queue may have accepted the list before signalling failed:
        // what it names cannot be let go without the fence.
        if let Err(error) = host.run_own_over_picture(&own.list, &self.fence, self.sent + 1) {
            crate::host::fail(format_args!(
                "DLSS neural rendering: a submitted list could not be tracked ({error})"
            ));
        }
        self.sent += 1;
        own.sent = self.sent;
        true
    }
}

/// A texture of ours for a picture of `width` by `height` in `format`.
fn texture(
    host: &Host,
    [width, height]: [u32; 2],
    format: DXGI_FORMAT,
    flags: D3D12_RESOURCE_FLAGS,
    state: D3D12_RESOURCE_STATES,
) -> Result<ID3D12Resource, String> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(width),
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Flags: flags,
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a texture.
    unsafe {
        host.device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            state,
            None,
            &mut made,
        )
    }
    .map_err(|e| {
        format!(
            "a {width}x{height} texture of format {} could not be made ({e})",
            format.0
        )
    })?;
    made.inspect(|t| crate::hostmem::committed(crate::hostmem::Pool::FrameGen, &heap, t))
        .ok_or_else(|| "a texture was not made".to_owned())
}

/// A map of the core's for the feature, with what the model reads when the
/// feature is made: its size, its tuning, and no interface or mask inputs.
fn configure_creation(map: &Map, [width, height]: [u32; 2], tuning: &Tuning) {
    map.set_u32(c"DLSSNR.Enabled", 1);
    map.set_u32(c"DLSSNR.Width", width);
    map.set_u32(c"DLSSNR.Height", height);
    map.set_u32(c"CreationNodeMask", 1);
    map.set_u32(c"VisibilityNodeMask", 1);
    map.set_u32(c"DLSSNR.Hint.Render.Preset", tuning.preset);
    tuning.set(map);
    map.set_u32(c"DLSSNR.UICorrection", 1);
    for name in [
        c"DLSSNR.ControlMask",
        c"DLSSNR.UI",
        c"DLSSNR.UIAlpha",
        c"DLSSNR.Backbuffer",
    ] {
        map.set_resource(name, std::ptr::null_mut());
    }
    for name in [
        c"DLSSNR.UISubrectBaseX",
        c"DLSSNR.UISubrectBaseY",
        c"DLSSNR.UISubrectWidth",
        c"DLSSNR.UISubrectHeight",
        c"DLSSNR.UIAlphaSubrectBaseX",
        c"DLSSNR.UIAlphaSubrectBaseY",
        c"DLSSNR.UIAlphaSubrectWidth",
        c"DLSSNR.UIAlphaSubrectHeight",
        c"DLSSNR.BackbufferSubrectBaseX",
        c"DLSSNR.BackbufferSubrectBaseY",
        c"DLSSNR.BackbufferSubrectWidth",
        c"DLSSNR.BackbufferSubrectHeight",
    ] {
        map.set_u32(name, 0);
    }
}

/// What one evaluation is given.
struct Frame<'a> {
    textures: &'a Textures,
    inputs: &'a crate::dlssfg::NrInputs,
    size: [u32; 2],
    reset: bool,
}

/// What the model reads at an evaluation: the frame's resources, the part
/// of each it uses, and how its guides are encoded.
fn set_evaluation(map: &Map, frame: &Frame, tuning: &Tuning) {
    let Frame {
        textures,
        inputs,
        size,
        reset,
    } = frame;
    map.set_resource(c"DLSSNR.Color", textures.proxy.as_raw());
    map.set_resource(c"DLSSNR.Depth", inputs.depth.as_raw());
    map.set_resource(c"DLSSNR.MVec", inputs.vectors.as_raw());
    map.set_resource(c"DLSSNR.Output", textures.model.as_raw());
    map.set_u32(c"DLSSNR.Enabled", 1);
    map.set_u32(c"DLSSNR.Width", size[0]);
    map.set_u32(c"DLSSNR.Height", size[1]);
    map.set_u32(c"DLSSNR.DepthInverted", u32::from(inputs.depth_inverted));
    map.set_u32(c"DLSSNR.Reset", u32::from(*reset));
    let extent = |texture: &ID3D12Resource| {
        // SAFETY: a live resource.
        let desc = unsafe { texture.GetDesc() };
        [desc.Width as u32, desc.Height]
    };
    let depth = guide_region(inputs.render, extent(&inputs.depth));
    let vectors = guide_region(inputs.vectors_size, extent(&inputs.vectors));
    for (base_x, base_y, width, height, region) in [
        (
            c"DLSSNR.ColorSubrectBaseX",
            c"DLSSNR.ColorSubrectBaseY",
            c"DLSSNR.ColorSubrectWidth",
            c"DLSSNR.ColorSubrectHeight",
            *size,
        ),
        (
            c"DLSSNR.OutputSubrectBaseX",
            c"DLSSNR.OutputSubrectBaseY",
            c"DLSSNR.OutputSubrectWidth",
            c"DLSSNR.OutputSubrectHeight",
            *size,
        ),
        (
            c"DLSSNR.DepthSubrectBaseX",
            c"DLSSNR.DepthSubrectBaseY",
            c"DLSSNR.DepthSubrectWidth",
            c"DLSSNR.DepthSubrectHeight",
            depth,
        ),
        (
            c"DLSSNR.MVecSubrectBaseX",
            c"DLSSNR.MVecSubrectBaseY",
            c"DLSSNR.MVecSubrectWidth",
            c"DLSSNR.MVecSubrectHeight",
            vectors,
        ),
    ] {
        map.set_u32(base_x, 0);
        map.set_u32(base_y, 0);
        map.set_u32(width, region[0]);
        map.set_u32(height, region[1]);
    }
    // The title's own encoding, as its upscaler is told it.
    map.set_f32(c"DLSSNR.MVecScaleX", scale_or_one(inputs.vectors_scale[0]));
    map.set_f32(c"DLSSNR.MVecScaleY", scale_or_one(inputs.vectors_scale[1]));
    tuning.set(map);
}

/// Lets go of everything once no list of ours is still to run; until then
/// it is kept, and asked again at the next present.
fn release(state: &mut Option<State>) {
    let Some(s) = state.as_mut() else { return };
    s.retire_made();
    if s.reap() >= s.sent {
        *state = None;
        if let Some(run) = RUN.get()
            && let Err(e) = held(run).disarm()
        {
            session_error("Cannot clear the NR session marker", e);
        }
        tracing::info!("DLSS neural rendering: off; its feature and textures are released");
    }
}

/// Called under the presenter lock. All consumers submit their reads to
/// the graphics queue before the next resolve can overwrite this surface.
/// Each consumer retains the resource to its own fence, including when
/// the next present changes dimensions or disables NR.
pub(crate) fn present(
    host: &Host,
    shown: &HostTexture,
    size: [u32; 2],
    format: DXGI_FORMAT,
) -> Option<Arc<HostTexture>> {
    if !asked() || CLOSED.load(Relaxed) || GIVEN_UP.get().is_some() || !crate::dlss::on() {
        if NEEDS_CLEANUP.load(Relaxed) || PAUSE.load(Relaxed) != 0 {
            let mut presenter = held(&STATE);
            if let Some(recovery) = &mut presenter.recovery {
                recovery.observe(crate::frame::current(), false);
            }
            presenter.stop();
        }
        return None;
    }
    let mut presenter = held(&STATE);
    let frame = crate::frame::current();
    if presenter.memory_blocked(
        frame,
        crate::cardmem::pressure_level(),
        crate::cardmem::figures(),
        size,
        work_size(size, scale()),
    ) {
        pause(MEMORY);
        presenter.stop();
        return None;
    }
    let evidence = match runtime::check(host) {
        Ok(evidence) => evidence,
        Err(reason) => {
            give_up(reason.to_owned());
            presenter.stop();
            return None;
        }
    };
    if evidence.blocked() || (PAUSE.load(Relaxed) == DIRECT && presenter.state.is_some()) {
        pause(DIRECT);
        presenter.stop();
        return None;
    }
    pause(0);
    if epoch() == 0 {
        static NEXT: AtomicU64 = AtomicU64::new(PENDING + 1);
        EPOCH
            .compare_exchange(PENDING, NEXT.fetch_add(1, Relaxed), Relaxed, Relaxed)
            .ok()?;
    }
    let _zone = larp_tracy::zone!("neural rendering: present");
    let mut enhanced = None;
    let start = Instant::now();
    NEEDS_CLEANUP.store(true, Relaxed);
    evaluate(
        host,
        shown,
        size,
        format,
        &mut presenter.state,
        evidence,
        &mut enhanced,
    );
    let blocked = PAUSE.load(Relaxed);
    if blocked != 0 {
        if blocked == MEMORY {
            presenter
                .recovery
                .get_or_insert_default()
                .observe(frame, false);
        }
        presenter.stop();
        return None;
    }
    let guard = &presenter.state;
    let applied = if enhanced.is_some() {
        guard.as_ref().map_or(0, |s| s.resolution.applied.to_bits())
    } else {
        0
    };
    ACTIVE_SCALE.store(applied, Relaxed);
    if !asked() {
        enhanced = None;
        ACTIVE_SCALE.store(0, Relaxed);
    }
    if let Some(s) = guard.as_ref() {
        let count = EVALUATED.load(Relaxed);
        if enhanced.is_some() && (count == 1 || count.is_multiple_of(300)) {
            tracing::debug!(
                serial = s.last_serial,
                evaluated = count,
                no_guides = NO_INPUTS.load(Relaxed),
                unsupported = NOT_THIS_PICTURE.load(Relaxed),
                busy = BUSY.load(Relaxed),
                failures = FAILED.load(Relaxed),
                cpu_submit_us = start.elapsed().as_micros() as u64,
                "DLSS neural rendering: local submission statistics"
            );
        }
    }
    enhanced
}

fn evaluate(
    host: &Host,
    shown: &HostTexture,
    size: [u32; 2],
    format: DXGI_FORMAT,
    guard: &mut Option<State>,
    evidence: &runtime::Evidence,
    enhanced: &mut Option<Arc<HostTexture>>,
) {
    let current = epoch();
    if current == 0 {
        return;
    }
    let inputs = crate::dlssfg::peek_for_nr(current);
    if guard.is_none() && inputs.is_none() {
        NO_INPUTS.fetch_add(1, Relaxed);
        return;
    }
    if guard.is_none() {
        *guard = State::new(host);
    }
    let Some(s) = guard.as_mut() else {
        give_up("no fence could be made".to_owned());
        return;
    };
    s.reap();
    if s.epoch != current {
        s.epoch = current;
        s.gap = true;
    }
    let applied = s.resolution.update(scale(), Instant::now());
    let aside = |s: &mut State, counter: &AtomicU64| {
        counter.fetch_add(1, Relaxed);
        s.gap = true;
    };
    let Some(inputs) = inputs.filter(|i| fresh_dispatch(i.serial, s.last_serial)) else {
        return aside(s, &NO_INPUTS);
    };
    s.last_serial = inputs.serial;
    // SAFETY: a live resource.
    let desc = unsafe { shown.texture.GetDesc() };
    let hdr = crate::hdr::hdr_active();
    let kind = picture(desc.Format, hdr).filter(|p| valid_surface(&desc, size, format, *p));
    let Some(kind) = kind.filter(|p| {
        s.made_for.is_some_and(|m| m.picture == *p)
            || (usable(&host.device, p.view, false, false)
                && usable(&host.device, p.store, true, false)
                && usable(&host.device, PROXY_FORMAT, true, true))
    }) else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::info!(
                format = desc.Format.0,
                hdr,
                mips = desc.MipLevels,
                samples = desc.SampleDesc.Count,
                "DLSS neural rendering: not applied to a picture of this kind (not one plain 8- or 10-bit \
                 image, or HDR other than HDR10); such frames are shown as they are (said once; counted)"
            );
        }
        return aside(s, &NOT_THIS_PICTURE);
    };
    if s.pass.is_none() {
        match Pass::new(&host.device) {
            Ok(pass) => s.pass = Some(pass),
            Err(why) => return give_up(why),
        }
    }
    let tuning = Tuning::DEFAULT;
    let work = work_size(size, applied);
    let made = Made {
        size,
        work,
        picture: kind,
    };
    if s.made_for != Some(made) {
        // Another picture or working size: the feature and the textures
        // are made again.
        s.retire_made();
        s.reap();
        if !fits_budget(crate::cardmem::fresh_figures(), size, work) {
            return pause(MEMORY);
        }
        let uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        let textures = (|| {
            Ok::<_, String>(Textures {
                proxy: texture(host, work, PROXY_FORMAT, uav, PROXY_REST)?,
                model: texture(host, work, PROXY_FORMAT, uav, OUTPUT_REST)?,
                resolved: Arc::new(HostTexture::own(
                    texture(host, size, kind.store, uav, D3D12_RESOURCE_STATE_COMMON)?,
                    D3D12_RESOURCE_STATE_COMMON.0 as u32,
                )),
            })
        })();
        match textures {
            Ok(textures) => {
                s.textures = Some(textures);
                s.made_for = Some(made);
            }
            Err(why) => return give_up(why),
        }
    }
    if s.feature.is_none() {
        // Made on a list of its own: it is evaluated only once that list
        // has run, so this frame is shown as it is.
        if s.session.is_none() {
            let Some(run) = RUN.get() else {
                return give_up("Cannot own the NR session lock".into());
            };
            if let Err(e) = held(run).arm(&evidence.describe()) {
                return session_error("Cannot persist the NR session marker", e);
            }
            match runtime::Backend::open(host) {
                Ok(Some(session)) => s.session = Some(Arc::new(session)),
                Ok(None) => return pause(DIRECT),
                Err(why) => return give_up(why),
            }
        }
        let mut inner = match runtime::Feature::prepare(s.session.as_ref().unwrap(), |map| {
            configure_creation(map, work, &tuning)
        }) {
            Ok(feature) => feature,
            Err(why) => return give_up(why.into()),
        };
        host.log_video_memory("right before the DLSS neural rendering feature is made");
        let mut result = 0;
        let ran = s.run(host, |list| result = inner.create(list));
        host.log_video_memory("right after the DLSS neural rendering feature is made");
        // (Dropped behind the list that may name it: the map and, if one
        // was made, the feature.)
        let feature = Feature {
            inner: Arc::new(inner),
            made_at: s.sent,
            fresh: true,
        };
        if !ran || !succeeded(result) || !feature.inner.created() {
            s.retire(Box::new(feature));
            return give_up(if result == runtime::OUT_OF_DATE {
                runtime::UPDATE.into()
            } else if ran {
                feature_creation_error(result)
            } else {
                "the list that makes the feature did not run".to_owned()
            });
        }
        FEATURES.fetch_add(1, Relaxed);
        tracing::info!(
            picture = format_args!("{}x{} format {}", size[0], size[1], format.0),
            model = format_args!("{}x{}", work[0], work[1]),
            hdr10 = kind.hdr,
            ?tuning,
            "DLSS neural rendering: feature made (experimental; evaluated from the next frame with depth and motion \
             vectors on)"
        );
        s.feature = Some(feature);
        s.gap = true;
        return;
    }
    let finished = s.reap();
    let next = s.sent + 1;
    if !slot_available(next, finished) {
        // This frame's views take the slot of the list sent `VIEW_RING`
        // lists before it, which has not run yet.
        return aside(s, &BUSY);
    }
    let (Some(feature), Some(textures)) = (s.feature.as_ref(), s.textures.as_ref()) else {
        return;
    };
    if feature.made_at > finished {
        // The list that makes the feature has not run yet.
        s.gap = true;
        return;
    }
    // (Shares of our own: the list names them, and `s` runs it.)
    let textures = Textures {
        proxy: textures.proxy.clone(),
        model: textures.model.clone(),
        resolved: textures.resolved.clone(),
    };
    let Some(pass) = s.pass.clone() else {
        return;
    };
    let inner = feature.inner.clone();
    let frame = Frame {
        textures: &textures,
        inputs: &inputs,
        size: work,
        reset: inputs.reset || feature.fresh || s.gap,
    };
    let constants = Constants {
        mode: 0,
        hdr: u32::from(kind.hdr),
        src_srgb: u32::from(kind.srgb_view),
        same_size: u32::from(work == size),
        src: size,
        work,
        white: crate::hdr::scene_paper_white(),
        max_ratio: MAX_RATIO,
        pad: [0.0; 2],
    };
    // Each frame's descriptors in a slot of the ring of its own.
    let slot = (next % u64::from(VIEW_RING)) as u32 * VIEWS_PER_FRAME;
    let (proxy, model, resolved) = (&textures.proxy, &textures.model, &textures.resolved.texture);
    let picture_view = Some((&shown.texture, kind.view));
    let mut result = None;
    let mut timer = s.timer.take();
    let sample = timer.as_ref().filter(|t| t.sample(EVALUATED.load(Relaxed)));
    let ran = s.run(host, |list| {
        if let Some(t) = sample {
            t.mark(list, 0);
        }
        let (read, unread) =
            crate::barriers::bracket(shown, crate::barriers::ACCESS_SHADER_RESOURCE);
        // SAFETY: an open list of ours; the title's picture, bracketed to
        // where a shader reads it; our textures, at rest before and after.
        unsafe {
            crate::barriers::record_textures(list, &read);
            list.ResourceBarrier(&[transition(
                proxy,
                PROXY_REST,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )]);
            pass.dispatch(
                list,
                slot,
                [picture_view, None, None],
                (proxy, PROXY_FORMAT),
                &constants,
                work,
            );
            list.ResourceBarrier(&[transition(
                proxy,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                PROXY_REST,
            )]);
        }
        if let Some(t) = sample {
            t.mark(list, 1);
        }
        let evaluated = inner.evaluate(list, |map| set_evaluation(map, &frame, &tuning));
        if let Some(t) = sample {
            t.mark(list, 2);
        }
        result = Some(evaluated);
        let ok = succeeded(evaluated);
        // SAFETY: as above. NGX's evaluation set state of its own on the
        // list: the dispatch sets everything it uses again.
        unsafe {
            if ok {
                let read_back = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
                list.ResourceBarrier(&[
                    transition(model, OUTPUT_REST, read_back),
                    transition(resolved, D3D12_RESOURCE_STATE_COMMON, OUTPUT_REST),
                ]);
                pass.dispatch(
                    list,
                    slot + 4,
                    [
                        picture_view,
                        Some((proxy, PROXY_FORMAT)),
                        Some((model, PROXY_FORMAT)),
                    ],
                    (resolved, kind.store),
                    &Constants {
                        mode: 1,
                        ..constants
                    },
                    size,
                );
                list.ResourceBarrier(&[
                    transition(model, read_back, OUTPUT_REST),
                    transition(resolved, OUTPUT_REST, D3D12_RESOURCE_STATE_COMMON),
                ]);
            }
            crate::barriers::record_textures(list, &unread);
        }
        if let Some(t) = sample {
            t.mark(list, 3);
        }
    });
    if ran
        && sample.is_some()
        && let Some(t) = &mut timer
    {
        t.submitted(s.sent, inputs.serial);
    }
    s.timer = timer;
    match result {
        Some(code) if ran && succeeded(code) => {
            *enhanced = Some(textures.resolved.clone());
            EVALUATED.fetch_add(1, Relaxed);
            s.failures = 0;
            s.gap = false;
            if let Some(feature) = s.feature.as_mut() {
                feature.fresh = false;
            }
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::info!(
                    picture = format_args!("{}x{} format {}", size[0], size[1], format.0),
                    depth = ?frame_region(&frame, false),
                    motion_vectors = ?frame_region(&frame, true),
                    "DLSS neural rendering: the first frame was evaluated"
                );
            }
        }
        refused => {
            FAILED.fetch_add(1, Relaxed);
            s.failures += 1;
            s.gap = true;
            if let Some(code) = refused.filter(|_| s.failures == 1) {
                tracing::warn!(
                    result = format_args!("{code:#x}"),
                    "DLSS neural rendering: NGX refused an evaluation; the frame is shown as it is"
                );
            }
            if refused == Some(runtime::OUT_OF_DATE) {
                give_up(runtime::UPDATE.into());
            } else if s.failures >= GIVE_UP_AFTER {
                give_up(match refused {
                    Some(code) => {
                        format!("NGX refused {GIVE_UP_AFTER} evaluations in a row (last {code:#x})")
                    }
                    None => format!("{GIVE_UP_AFTER} lists in a row did not run"),
                });
            }
        }
    }
    // Until that list has run: the frame's guides, our textures, and the
    // unmodified title picture it reads.
    s.retire(Box::new((
        inputs.hold,
        inputs.depth,
        inputs.vectors,
        textures,
        Held(Some(shown.texture.clone())),
    )));
}

/// The part of a frame's depth (or motion vector) texture it uses, for the log.
fn frame_region(frame: &Frame, vectors: bool) -> [u32; 2] {
    let (used, texture) = if vectors {
        (frame.inputs.vectors_size, &frame.inputs.vectors)
    } else {
        (frame.inputs.render, &frame.inputs.depth)
    };
    // SAFETY: a live resource.
    let desc = unsafe { texture.GetDesc() };
    guide_region(used, [desc.Width as u32, desc.Height])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_direct_override_is_accepted() {
        assert!(direct_override(Some("1")));
        for value in [None, Some(" 1 "), Some("true"), Some("on"), Some("0")] {
            assert!(!direct_override(value));
        }
    }

    fn with_marker(test: impl FnOnce(PathBuf)) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "nr-run-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let marker = dir.join("nr-session.lock");
        test(marker.clone());
        fs::remove_file(marker.with_extension("owner")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn interrupted_session_is_consumed_once_and_only_by_the_owner() {
        with_marker(|path| {
            let acquire = || Run::acquire(path.clone(), "build");
            let mut live = acquire().unwrap();
            assert!(live.start().unwrap());
            assert!(!path.exists());
            live.arm("route=signed").unwrap();
            assert!(acquire().is_err());
            live.exit(1).unwrap();
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                "build=build\nroute=signed\n"
            );
            drop(live);
            let mut interrupted = acquire().unwrap();
            assert!(!interrupted.start().unwrap());
            assert!(interrupted.arm("toggle").is_err());
            assert!(!path.exists());
            assert!(acquire().is_err());
            drop(interrupted);
            let mut next = acquire().unwrap();
            assert!(next.start().unwrap());
            next.arm("first").unwrap();
            next.disarm().unwrap();
            next.arm("second").unwrap();
            next.exit(0).unwrap();
            next.exit(0).unwrap();
            assert!(!path.exists());
            assert!(next.arm("late").is_err());
        });
    }

    #[test]
    fn torn_busy_and_unwritable_markers_fail_closed() {
        with_marker(|path| {
            let acquire = || Run::acquire(path.clone(), "build").unwrap();
            let mut run = acquire();
            assert!(run.start().unwrap());
            fs::write(&path, []).unwrap();
            assert!(run.arm("cannot overwrite").is_err());
            assert!(!run.armed);
            drop(run);
            let busy = OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&path)
                .unwrap();
            let mut run = acquire();
            assert!(run.start().is_err());
            assert!(run.arm("busy").is_err());
            drop((busy, run));
            assert!(!acquire().start().unwrap());
            assert!(!path.exists());
            let mut run = acquire();
            assert!(run.start().unwrap());
            run.arm("ok").unwrap();
            let busy = OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&path)
                .unwrap();
            assert!(run.exit(0).is_err());
            assert!(run.armed && !run.admitted);
            drop(busy);
            run.exit(0).unwrap();
            assert!(!path.exists());
        });
    }

    #[test]
    fn failed_write_leaves_evidence_but_never_arms_a_backend() {
        with_marker(|path| {
            let mut run = Run::acquire(path.clone(), "build").unwrap();
            assert!(run.start().unwrap());
            let result = run.persist(|file| {
                file.write_all(b"partial")?;
                Err(io::Error::other("simulated write failure"))
            });
            assert!(result.is_err() && !run.armed);
            run.exit(0).unwrap();
            assert_eq!(fs::read(&path).unwrap(), b"partial");
            drop(run);
            let mut next = Run::acquire(path, "build").unwrap();
            assert!(!next.start().unwrap());
            assert!(!next.admitted);
        });
    }

    #[test]
    fn clean_close_serializes_with_rearm() {
        with_marker(|path| {
            let run = Mutex::new(Run::acquire(path.clone(), "build").unwrap());
            assert!(held(&run).start().unwrap());
            std::thread::scope(|scope| {
                scope.spawn(|| held(&run).exit(0).unwrap());
                scope.spawn(|| {
                    let _ = held(&run).arm("race");
                });
            });
            assert!(!path.exists());
            assert!(held(&run).arm("late").is_err());
        });
    }

    fn figures(budget: u64, used: u64) -> Option<crate::cardmem::Figures> {
        Some(crate::cardmem::Figures {
            system: budget + 1,
            budget,
            used,
        })
    }

    #[test]
    fn recovery_requires_distinct_good_frames_and_room_for_the_current_size() {
        let mut p = Presenter {
            state: None,
            recovery: None,
        };
        let size = [128, 128];
        let need = 128 * 128 * 12;
        let fit = figures(need + 1, 1);
        assert!(!p.memory_blocked(0, 2, None, size, size));
        assert!(!p.memory_blocked(0, 2, figures(1, 1), size, size));
        assert!(p.memory_blocked(0, 2, figures(1, 2), size, size));
        for level in [3, 4] {
            assert!(p.memory_blocked(0, level, fit, size, size));
        }
        for frame in 1..=299 {
            assert!(p.memory_blocked(frame, 2, fit, size, size));
            assert!(p.memory_blocked(frame, 2, fit, size, size));
        }
        assert_eq!(p.recovery.as_ref().unwrap().good, 299);
        assert!(p.memory_blocked(299, 3, fit, size, size));
        assert!(p.memory_blocked(299, 2, fit, size, size));
        assert_eq!(p.recovery.as_ref().unwrap().good, 0);
        for bad in [None, figures(0, 0), figures(1, 1), figures(need, 1)] {
            assert!(p.memory_blocked(300, 2, bad, size, size));
        }
        assert!(p.memory_blocked(301, 2, fit, size, size));
        assert!(p.memory_blocked(302, 2, fit, [256, 128], size));
        assert_eq!(p.recovery.as_ref().unwrap().good, 0);
        for frame in 303..602 {
            assert!(p.memory_blocked(frame, 2, fit, size, size));
        }
        assert!(!p.memory_blocked(602, 2, fit, size, size));
        assert!(p.recovery.is_none());
    }

    #[test]
    fn repeated_presents_cannot_evaluate_the_same_guides() {
        assert!(!fresh_dispatch(0, 1));
        assert!(!fresh_dispatch(7, 7));
        assert!(fresh_dispatch(8, 7));
    }

    #[test]
    fn removed_device_never_retires_work_or_returns_a_reusable_fence() {
        let mut retiring = vec![(1, "feature"), (2, "textures")];
        assert_eq!(reap_completed(u64::MAX, &mut retiring), None);
        assert_eq!(retiring, [(1, "feature"), (2, "textures")]);
        assert_eq!(reap_completed(1, &mut retiring), Some(1));
        assert_eq!(retiring, [(2, "textures")]);
        assert_eq!(
            reap_completed(u64::MAX - 1, &mut retiring),
            Some(u64::MAX - 1)
        );
        assert!(retiring.is_empty());
    }

    #[test]
    fn descriptor_reuse_waits_for_the_actual_fence() {
        let n = u64::from(VIEW_RING);
        assert!(slot_available(n, 0));
        assert!(!slot_available(n + 1, 0));
        assert!(slot_available(n + 1, 1));
        assert!(!slot_available(2 * n + 1, n));
    }

    #[test]
    fn bad_surfaces_and_insufficient_budget_bypass_the_model() {
        let size = [1920, 1080];
        let kind = picture(PROXY_FORMAT, false).unwrap();
        let mut desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 1920,
            Height: 1080,
            MipLevels: 1,
            DepthOrArraySize: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Format: PROXY_FORMAT,
            ..Default::default()
        };
        assert!(valid_surface(&desc, size, PROXY_FORMAT, kind));
        assert!(!valid_surface(&desc, [1280, 720], PROXY_FORMAT, kind));
        assert!(!valid_surface(&desc, size, DXGI_FORMAT(24), kind));
        for height in [0, 1, 63] {
            let tiny = D3D12_RESOURCE_DESC {
                Height: height,
                ..desc
            };
            assert!(!valid_surface(&tiny, [1920, height], PROXY_FORMAT, kind));
        }
        desc.Flags = D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE;
        assert!(!valid_surface(&desc, size, PROXY_FORMAT, kind));
        assert!(!fits_budget(None, size, size));
        assert!(!fits_budget(figures(4, 8), size, size));
        assert!(fits_budget(figures(1 << 30, 0), size, size));
    }

    #[test]
    fn pictures_are_taken_in_8_or_10_bits_and_hdr10_in_10() {
        use windows::Win32::Graphics::Dxgi::Common::{
            DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
            DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
            DXGI_FORMAT_R10G10B10A2_TYPELESS, DXGI_FORMAT_R10G10B10A2_UNORM,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
        };
        for format in [
            DXGI_FORMAT_R8G8B8A8_UNORM,
            DXGI_FORMAT_B8G8R8A8_UNORM,
            DXGI_FORMAT_R10G10B10A2_UNORM,
        ] {
            let kind = picture(format, false).expect("an SDR picture");
            assert_eq!(
                (kind.view, kind.store, kind.srgb_view, kind.hdr),
                (format, format, false, false)
            );
        }
        // An sRGB view decodes itself. Resolve to a plain UNORM texture.
        let kind = picture(DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, false).unwrap();
        assert_eq!(
            (kind.view, kind.store, kind.srgb_view),
            (
                DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
                DXGI_FORMAT_R8G8B8A8_UNORM,
                true
            )
        );
        let kind = picture(DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, false).unwrap();
        assert_eq!(kind.store, DXGI_FORMAT_B8G8R8A8_UNORM);
        assert_eq!(
            picture(DXGI_FORMAT_R8G8B8A8_TYPELESS, false).unwrap().view,
            DXGI_FORMAT_R8G8B8A8_UNORM
        );
        // HDR10 is PQ in 10 bits; an 8-bit picture in an HDR10 swap chain
        // is not one the passes know how to read.
        let kind = picture(DXGI_FORMAT_R10G10B10A2_TYPELESS, true).expect("an HDR10 picture");
        assert_eq!((kind.view, kind.hdr), (DXGI_FORMAT_R10G10B10A2_UNORM, true));
        assert_eq!(picture(DXGI_FORMAT_R8G8B8A8_UNORM, true), None);
        assert_eq!(picture(DXGI_FORMAT_R16G16B16A16_FLOAT, false), None);
        assert_eq!(
            picture(DXGI_FORMAT_R16G16B16A16_FLOAT, true),
            None,
            "scRGB is shown as it is"
        );
    }

    #[test]
    fn the_working_size_is_even_and_never_tiny() {
        assert_eq!(work_size([3840, 2160], 1.0), [3840, 2160]);
        assert_eq!(work_size([3840, 2160], 0.75), [2880, 1620]);
        assert_eq!(work_size([3840, 2160], 0.5), [1920, 1080]);
        assert_eq!(work_size([2560, 1440], 0.75), [1920, 1080]);
        assert_eq!(work_size([1366, 768], 0.75), [1024, 576]);
        assert_eq!(
            work_size([1365, 767], 1.0),
            [1365, 767],
            "the whole size as it is"
        );
        assert_eq!(work_size([1365, 767], 0.5), [682, 384]);
        assert_eq!(
            work_size([100, 40], 0.5),
            [64, 40],
            "64 a side, or the picture's own if smaller"
        );
    }

    #[test]
    fn quarter_scale_keeps_even_dimensions_and_the_model_minimum() {
        assert_eq!(nearest_scale(0.25), 0.25);
        assert_eq!(nearest_scale(0.375), 0.5);
        assert_eq!(work_size([1920, 1080], 0.25), [480, 270]);
        assert_eq!(work_size([1366, 768], 0.25), [342, 192]);
        assert_eq!(work_size([320, 180], 0.25), [80, 64]);
        assert_eq!(work_size([64, 64], 0.25), [64, 64]);
    }

    #[test]
    fn scale_edits_coalesce_and_cancel() {
        let t = Instant::now();
        let mut r = Resolution::new(1.0);
        let mut set = |ms, v| r.update(v, t + Duration::from_millis(ms));
        assert_eq!(set(0, 0.75), 1.0);
        assert_eq!(set(100, 0.5), 1.0);
        assert_eq!(set(349, 0.5), 1.0);
        assert_eq!(set(350, 0.5), 0.5);
        assert_eq!(set(400, 1.0), 0.5);
        assert_eq!(set(500, 0.5), 0.5);
        assert_eq!(set(800, 1.0), 0.5);
    }

    #[test]
    fn feature_rejection_keeps_the_code_and_guidance_in_one_f10_row() {
        let message = failure_status(&feature_creation_error(0xbad00001));
        assert_eq!(
            message,
            "NR 0xbad00001. Check driver and Get Runtimes. Restart to retry."
        );
        assert!(message.chars().count() <= 74);
        assert!(failure_status(&"x".repeat(56)).contains("local log"));
    }

    #[test]
    fn the_status_names_the_model_resolution() {
        assert_eq!(scale_name(1.0), "100% resolution");
        assert_eq!(scale_name(0.75), "75% resolution");
        assert_eq!(scale_name(0.5), "50% resolution");
        assert_eq!(scale_name(0.25), "25% resolution");
    }

    #[test]
    fn the_passes_compile() {
        let code = crate::host::compile(
            SHADER,
            windows::core::s!("main"),
            windows::core::s!("cs_5_1"),
        )
        .unwrap_or_else(|e| panic!("neural rendering's shader failed to compile: {e}"));
        assert!(code.len() > 64, "bytecode unexpectedly tiny");
    }

    #[test]
    fn guide_regions_stay_inside_their_textures() {
        assert_eq!(guide_region([1280, 720], [2560, 1440]), [1280, 720]);
        assert_eq!(
            guide_region([0, 0], [2560, 1440]),
            [2560, 1440],
            "a frame that did not say uses the whole"
        );
        assert_eq!(guide_region([4000, 720], [2560, 1440]), [2560, 720]);
    }

    #[test]
    fn a_motion_vector_scale_of_none_is_one() {
        assert_eq!(scale_or_one(0.0), 1.0);
        assert_eq!(scale_or_one(-0.5), -0.5);
        assert_eq!(scale_or_one(1920.0), 1920.0);
    }

    #[test]
    fn disabled_by_default_and_reset_does_not_request_guides() {
        let card16 = crate::cardmem::Figures {
            budget: 16 << 30,
            system: 16 << 30,
            used: 0,
        };
        let base_cap = card16.budget / 10 * 8;
        assert!(!asked());
        assert!(!reserve_active());
        assert_eq!(crate::cardmem::placement_cap_now(card16.budget), base_cap);
        assert_eq!(crate::cardmem::compaction_threshold(card16), base_cap);
        assert_eq!(scale(), 1.0);
        assert_eq!(epoch(), 0);
        ask(Some(true));
        assert!(asked());
        assert!(reserve_active());
        assert_eq!(
            crate::cardmem::placement_cap_now(card16.budget),
            base_cap - (768 << 20),
            "active NR request must lower live copy placement cap on 16 GiB budgets"
        );
        assert_eq!(
            crate::cardmem::compaction_threshold(card16),
            base_cap,
            "compaction_threshold stays on stock predicate so sparse scan threshold is unchanged"
        );
        assert_eq!(epoch(), 0, "no probe has passed");
        EPOCH.store(PENDING + 1, Relaxed);
        ACTIVE_SCALE.store(0.75_f32.to_bits(), Relaxed);
        suspend();
        assert!(asked(), "disabling the upscaler preserves the preference");
        assert_eq!(epoch(), 0, "stale guides cannot be reused");
        assert_eq!(ACTIVE_SCALE.load(Relaxed), 0);
        ask(None);
        assert!(!asked());
        assert!(!reserve_active());
        assert_eq!(crate::cardmem::placement_cap_now(card16.budget), base_cap);
        assert_eq!(crate::cardmem::compaction_threshold(card16), base_cap);
        assert_eq!(epoch(), 0);
    }
}
