//! The console's audio hardware (`AcpHal.dll`):
//!
//! * the APU heap: host memory with 32-bit device addresses;
//! * SHAPE context arrays allocated from it;
//! * the audio coprocessor's command and message queues, where every
//!   command completes at once and is acknowledged as the hardware would;
//! * the XMA decoder: enabled XMA contexts are decoded on a thread of ours
//!   into their output rings, like the hardware does.
//!
//! SHAPE's other units (rate conversion, EQ, filters, mixing through
//! flowgraphs) are not emulated, so voices that need them stay silent.
//! Mixed audio leaves through the host's WASAPI, which titles and
//! middleware reach through COM like on PC. fmod's console build sets up
//! the coprocessor inside `System_Create` and waits there for its first
//! command to be acknowledged; the title uses only XMA contexts.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::alloc::Layout;
use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::ops::Range;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant};

use super::xasync::E_INVALIDARG;
use super::xgameruntime::{HRESULT, S_OK};
use crate::{HleModule, hle_export};

/// With this module's trace log (diagnostics builds): logs once a second
/// what a `Sleep(1)` takes in this process (the title's millisecond waits
/// get the same).
#[cfg(feature = "diagnostics")]
pub fn timing_probe() {
    if !tracing::enabled!(tracing::Level::TRACE) {
        return;
    }
    let _ = std::thread::Builder::new().name("larp timing probe".into()).spawn(|| {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let at = Instant::now();
            // SAFETY: plain wait.
            unsafe { windows_sys::Win32::System::Threading::Sleep(1) };
            let ms = at.elapsed().as_secs_f32() * 1000.0;
            tracing::trace!(ms, "Sleep(1): took");
        }
    });
}

const E_FAIL: HRESULT = 0x8000_4005_u32 as i32;
const E_OUTOFMEMORY: HRESULT = 0x8007_000E_u32 as i32;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// The APU heap.

struct Block {
    host: usize,
    size: usize,
    apu: u32,
    layout: Layout,
    /// Pinned packet ranges. Also serializes short writes to this allocation
    /// with pin registration and with each other, even for aliased rings.
    inputs: Mutex<Vec<Range<usize>>>,
}

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: heap_alloc owns this allocation. Unmapping drops the heap's
        // Arc, but the storage survives until the last frame copy ends.
        unsafe { std::alloc::dealloc(self.host as *mut u8, self.layout) };
    }
}

struct Input {
    block: Arc<Block>,
    range: Range<usize>,
}

impl Input {
    /// The title must leave the packets unchanged while the input is valid.
    unsafe fn pin(apu: u32, len: usize) -> Option<Self> {
        if len == 0 {
            return None;
        }
        let heap = HEAP.read().unwrap_or_else(|e| e.into_inner());
        let (block, offset) = heap.lookup(apu, len)?;
        let start = block.host + offset;
        let block = Arc::clone(block);
        let range = start..start + len;
        lock(&block.inputs).push(range.clone());
        Some(Self { block, range })
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: the Arc pins the checked range, with_writable excludes layer
        // writes, and the caller of pin observes the valid-input bit.
        unsafe { std::slice::from_raw_parts(self.range.start as *const u8, self.range.len()) }
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        let mut inputs = lock(&self.block.inputs);
        // Two decoders can hold identical ranges. Remove just one pin.
        let index = inputs.iter().position(|r| *r == self.range).unwrap();
        inputs.swap_remove(index);
    }
}

struct Heap {
    /// By host address.
    blocks: BTreeMap<usize, Arc<Block>>,
    /// Host address by device address.
    by_apu: BTreeMap<u32, usize>,
    /// Free device address ranges, start to end, merged with neighbours.
    free: BTreeMap<u32, u32>,
    /// Set by `ApuCreateHeap` or the first allocation: the heap exists.
    created: bool,
}

// Hold the mapping only to register a packet range or perform a short write.
// ApuFree may unmap during extraction, and the mixer can notify even within
// the same allocation. See AntoanBG3, larpcity/larp#2034.
static HEAP: RwLock<Heap> = RwLock::new(Heap {
    blocks: BTreeMap::new(),
    by_apu: BTreeMap::new(),
    free: BTreeMap::new(),
    created: false,
});

/// Device addresses start above 0, which means "none" to titles.
const APU_BASE: u32 = 0x0001_0000;

impl Heap {
    fn lookup(&self, apu: u32, len: usize) -> Option<(&Arc<Block>, usize)> {
        let (&start, &host) = self.by_apu.range(..=apu).next_back()?;
        let offset = (apu - start) as usize;
        let block = &self.blocks[&host];
        heap_range_fits(block.size, offset, len).then_some((block, offset))
    }

    /// Keep the mapping stable and exclude new pins from the overlap check
    /// through the last byte written. Never hold this lock during extraction.
    fn with_writable<T>(
        &self,
        apu: u32,
        len: usize,
        writer: Writer,
        write: impl FnOnce(*mut u8) -> T,
    ) -> Option<T> {
        let (block, offset) = self.lookup(apu, len)?;
        let start = block.host + offset;
        let inputs = match writer {
            Writer::Mixer => block.inputs.try_lock().ok()?,
            Writer::Decoder | Writer::Notification => lock(&block.inputs),
        };
        if inputs.iter().any(|r| r.start < start + len && start < r.end) {
            return None;
        }
        Some(write(start as *mut u8))
    }

    fn notify(&self, apu: u32) -> bool {
        self.with_writable(apu, size_of::<u32>(), Writer::Notification, |word| {
            if !word.cast::<u32>().is_aligned() {
                return false;
            }
            // SAFETY: a whole aligned word, mapped and protected against pins and writes.
            unsafe { word.cast::<u32>().write_volatile(1) };
            true
        })
        .unwrap_or(false)
    }

    /// First fit in the free ranges.
    fn take(&mut self, size: u32, align: u32) -> Option<u32> {
        if self.free.is_empty() && !self.created {
            self.free.insert(APU_BASE, u32::MAX);
        }
        self.created = true;
        let (start, end, apu) = self.free.iter().find_map(|(&start, &end)| {
            let apu = start.checked_next_multiple_of(align)?;
            (apu.checked_add(size)? <= end).then_some((start, end, apu))
        })?;
        self.free.remove(&start);
        if start < apu {
            self.free.insert(start, apu);
        }
        if apu + size < end {
            self.free.insert(apu + size, end);
        }
        Some(apu)
    }

    fn give_back(&mut self, mut start: u32, mut end: u32) {
        if let Some((&before, &before_end)) = self.free.range(..start).next_back()
            && before_end == start
        {
            self.free.remove(&before);
            start = before;
        }
        if let Some(after_end) = self.free.remove(&end) {
            end = after_end;
        }
        self.free.insert(start, end);
    }
}

/// Zeroed host memory and its device address.
fn heap_alloc(size: usize, align: usize) -> Option<(*mut u8, u32)> {
    let layout = Layout::from_size_align(size.max(1), align.max(16)).ok()?;
    let bytes = u32::try_from(layout.size()).ok()?;
    let apu = HEAP.write().unwrap_or_else(|e| e.into_inner()).take(bytes, align as u32)?;
    // Large allocations must not block the mixer's mapping lookups.
    // SAFETY: non-zero size.
    let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
    let mut heap = HEAP.write().unwrap_or_else(|e| e.into_inner());
    if ptr.is_null() {
        heap.give_back(apu, apu + bytes);
        return None;
    }
    let block = Arc::new(Block {
        host: ptr as usize,
        size,
        apu,
        layout,
        inputs: Mutex::new(Vec::new()),
    });
    heap.blocks.insert(block.host, block);
    heap.by_apu.insert(apu, ptr as usize);
    drop(heap);
    // The big ones are named in the log: they are the title's audio memory
    // given out of our allocator, which the memory line counts as ours.
    if size >= 32 << 20 {
        tracing::debug!(mb = size >> 20, at = ?ptr, "audio memory: given to the title from our allocator");
    }
    Some((ptr, apu))
}

fn heap_free(ptr: *mut u8) {
    let mut heap = HEAP.write().unwrap_or_else(|e| e.into_inner());
    let Some(block) = heap.blocks.remove(&(ptr as usize)) else {
        return;
    };
    heap.by_apu.remove(&block.apu);
    heap.give_back(block.apu, block.apu + block.layout.size() as u32);
    drop(heap);
    drop(block);
}

/// Sizes the heap once, before anything is allocated from it. The console
/// reserves both parts up front; we allocate per block, so the sizes only
/// decide whether the call is valid.
// shortcut: the cached and non-cached sizes are not enforced as limits;
// enforce them if a title relies on running out.
pub extern "system" fn ApuCreateHeap(cached: u32, _non_cached: u32) -> HRESULT {
    const ALREADY_ALLOCATED: HRESULT = 0x8ACA_0001_u32 as i32;
    if cached == 0 {
        return E_INVALIDARG;
    }
    let mut heap = HEAP.write().unwrap_or_else(|e| e.into_inner());
    if heap.created {
        return ALREADY_ALLOCATED;
    }
    heap.created = true;
    heap.free.insert(APU_BASE, u32::MAX);
    S_OK
}

/// The host address of a device address, null outside the heap.
pub extern "system" fn ApuMapApuAddress(apu: u32) -> *mut c_void {
    HEAP.read().unwrap_or_else(|e| e.into_inner())
        .lookup(apu, 1).map_or(std::ptr::null_mut(), |(block, offset)| {
            (block.host + offset) as *mut c_void
        })
}

/// The device address of any byte of a heap block, 0 elsewhere.
fn heap_map(ptr: usize) -> u32 {
    let heap = HEAP.read().unwrap_or_else(|e| e.into_inner());
    match heap.blocks.range(..=ptr).next_back() {
        Some((&start, block)) if ptr < start + block.size.max(1) => {
            block.apu + (ptr - start) as u32
        }
        _ => 0,
    }
}

fn heap_range_fits(size: usize, offset: usize, len: usize) -> bool {
    offset.checked_add(len).is_some_and(|end| end <= size)
}

pub extern "system" fn ApuAlloc(
    out: *mut *mut c_void,
    apu: *mut u32,
    size: u32,
    align: u32,
    _flags: u32,
) -> HRESULT {
    if out.is_null() || size == 0 || align < 4 || !align.is_power_of_two() {
        return E_INVALIDARG;
    }
    let Some((ptr, address)) = heap_alloc(size as usize, align as usize) else {
        return E_OUTOFMEMORY;
    };
    // SAFETY: checked non-null; optional out parameter checked below.
    unsafe {
        out.write(ptr.cast());
        if !apu.is_null() {
            apu.write(address);
        }
    }
    S_OK
}

pub extern "system" fn ApuFree(ptr: *mut c_void) {
    heap_free(ptr.cast());
}

pub extern "system" fn ApuMapVirtualAddress(ptr: *const c_void) -> u32 {
    heap_map(ptr as usize)
}

pub extern "system" fn ApuIsVirtualAddressValid(ptr: *const c_void, align: u32) -> bool {
    let apu = heap_map(ptr as usize);
    apu != 0 && (align == 0 || apu.is_multiple_of(align))
}

// SHAPE context arrays.

/// Six counts (rate conversion, EQ/compression, filter/volume, DMA, XMA,
/// PCM), then the six arrays and their device addresses.
#[repr(C, packed)]
pub struct ShapeContexts {
    counts: [u32; 6],
    arrays: [*mut c_void; 6],
    apu: [u32; 6],
}

/// Bytes per context: rate conversion, DMA and XMA as fmod clears them;
/// the others (not seen yet) get a generous upper bound.
const CONTEXT_BYTES: [usize; 6] = [32, 256, 256, 16, 64, 256];

static CONTEXTS: Mutex<Option<[usize; 6]>> = Mutex::new(None);

pub extern "system" fn AcpHalAllocateShapeContexts(contexts: *mut ShapeContexts) -> HRESULT {
    if contexts.is_null() {
        return E_INVALIDARG;
    }
    let mut allocated = lock(&CONTEXTS);
    if allocated.is_some() {
        return E_FAIL;
    }
    // SAFETY: the title passes its request; packed fields are copied out.
    let counts = unsafe { std::ptr::addr_of!((*contexts).counts).read_unaligned() };
    let mut arrays: [*mut c_void; 6] = [std::ptr::null_mut(); 6];
    let mut addresses = [0u32; 6];
    for i in 0..6 {
        if counts[i] == 0 {
            continue;
        }
        let Some((ptr, apu)) = heap_alloc(counts[i] as usize * CONTEXT_BYTES[i], 256) else {
            arrays.iter().for_each(|&p| heap_free(p.cast()));
            return E_OUTOFMEMORY;
        };
        (arrays[i], addresses[i]) = (ptr.cast(), apu);
    }
    // SAFETY: as above.
    unsafe {
        std::ptr::addr_of_mut!((*contexts).arrays).write_unaligned(arrays);
        std::ptr::addr_of_mut!((*contexts).apu).write_unaligned(addresses);
    }
    *allocated = Some(arrays.map(|p| p as usize));
    let mut xma = XMA.write().unwrap_or_else(|e| e.into_inner());
    *xma = Xma::new(arrays[4] as usize, counts[4]);
    *lock(&BUFFERS) = (0..counts[4]).map(|_| new_buffers(tuning().lead_ms)).collect();
    S_OK
}

pub extern "system" fn AcpHalReleaseShapeContexts() -> HRESULT {
    match lock(&CONTEXTS).take() {
        Some(arrays) => {
            let mut xma = XMA.write().unwrap_or_else(|e| e.into_inner());
            *xma = Xma::EMPTY;
            *lock(&BUFFERS) = Vec::new();
            arrays.iter().for_each(|&p| heap_free(p as *mut u8));
            S_OK
        }
        None => E_FAIL,
    }
}

// The XMA decoder.
//
// An XMA context (16 words in the shared context array) names up to two
// input buffers of 2 KiB packets, a ring of 256-byte output blocks the
// hardware fills with 16-bit PCM, and the read offset the title advances
// by command. Words and bit fields, as titles write them:
// 0: input 0 size in packets (0-11), loop count (12-19, 255 forever),
//    valid inputs (20-21), output size in blocks (22-26), write block
//    (27-31, hardware);
// 1: input 1 size (0-11), loop end subframe (12-13), loop start subframes
//    to skip (17-19), subframes to skip at the start (24-26), sample rate
//    (27-28: 24, 32, 44.1, 48 kHz), stereo (29), output writable (31);
// 2: read position in bits (0-25), error status (26-30), error (31);
// 3: loop start in bits (0-25); 4: loop end in bits (0-25), current input
//    (31); 5, 6: input addresses; 7: output address; 8: overlap buffer;
//    9: read block (0-4).
// Titles read back only the write block, "writable" and the read block,
// and take whatever lies between read and write.
// shortcut: each enabled context decodes from a cold state and the overlap
// buffer is ignored (titles copy it between consecutive contexts of one
// voice); keep decoder state there if a title's seams turn out audible.
//
// Locks. The title sends its commands from its time-critical mixer thread,
// and on the console none of them waits for the decoder, which is
// hardware. A lock held by a preempted decoder stalls the mixer (a waiter's
// priority is not passed on to the holder). So a context has two locks,
// each held over no more than it guards:
// - `ring`, over the ring's words that both sides write: the read block
//   and "writable" (set) by the read command, the write block and
//   "writable" (cleared) by the decoder. The decoder takes it once a
//   block, when the block's samples are in place, for those words alone.
//   A read command can refill freed blocks from decoded PCM if it can take
//   the voice with try_lock, so it never waits for decoding.
// - `voice`, over the decoding state. The decoder holds it for one output
//   block and then goes on to the next context (`Xma::pump`), so enabling
//   or disabling a context waits for one block's decoding at most, and
//   when many rings are empty at once (after a load) every voice has its
//   first block before any has its second.
// When waiting for both locks, take `voice` first. A read command holding
// `ring` may only try to take `voice`.

use larp_formats::xma;

const ENABLE_XMA: u32 = 5;
const ENABLE_XMAS: u32 = 6;
const DISABLE_XMA: u32 = 7;
const DISABLE_XMAS: u32 = 8;
const ADVANCE_XMA_READ: u32 = 18;

const BLOCK_BYTES: usize = 256;
const SAMPLES_PER_BLOCK: usize = BLOCK_BYTES / 2;
/// Error status: the input ran out.
const INPUT_INVALID: u32 = 4;
const SAMPLE_RATES: [u32; 4] = [24_000, 32_000, 44_100, 48_000];

struct Tuning {
    priority: bool,
    lead_ms: u32,
    hold: Duration,
    refill: bool,
}

fn tuning() -> &'static Tuning {
    static TUNING: OnceLock<Tuning> = OnceLock::new();
    TUNING.get_or_init(|| {
        let enabled =
            |name| !std::env::var(name).is_ok_and(|value| matches!(value.trim(), "0" | "off"));
        let millis = |name, default, max| {
            let Ok(value) = std::env::var(name) else {
                return default;
            };
            match value.trim() {
                "off" => 0,
                "1" | "on" => default,
                value => match value.parse::<u32>() {
                    Ok(ms) => ms.min(max),
                    Err(_) => {
                        tracing::warn!(name, value, default, "XMA: invalid duration, using the default");
                        default
                    }
                },
            }
        };
        Tuning {
            priority: enabled("LARP_AUDIO_PRIORITY"),
            lead_ms: millis("LARP_AUDIO_BUFFER_MS", 60, 500),
            hold: Duration::from_millis(u64::from(millis("LARP_XMA_HOLD_MS", 50, 1000))),
            refill: enabled("LARP_XMA_REFILL"),
        }
    })
}

/// Requests time-critical priority and MMCSS Pro Audio for the calling thread.
fn raise_for_audio() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
    };

    // SAFETY: the pseudo-handle refers to the calling thread.
    let critical = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) != 0 };
    let mmcss = crate::host::function("avrt.dll", "AvSetMmThreadCharacteristicsW").is_some_and(|address| {
        type SetCharacteristics = unsafe extern "system" fn(*const u16, *mut u32) -> *mut c_void;
        // SAFETY: the resolved System32 export has this signature. The class
        // name is NUL-terminated and the registration lasts for this thread.
        unsafe {
            let set: SetCharacteristics = std::mem::transmute(address);
            let mut index = 0;
            !set(windows_sys::w!("Pro Audio"), &mut index).is_null()
        }
    });
    tracing::info!(critical, mmcss, "XMA decoder thread priority");
}

type VoiceBuffers = (VecDeque<i16>, Vec<i16>, Vec<u8>);

/// Scratch for each context, made before the mixer starts using the voices.
static BUFFERS: Mutex<Vec<VoiceBuffers>> = Mutex::new(Vec::new());

fn new_buffers(lead_ms: u32) -> VoiceBuffers {
    let lead = SAMPLE_RATES[3] as usize * lead_ms as usize / 1000;
    let samples = 2 * (lead + 2 * (xma::FRAME_SAMPLES + SAMPLES_PER_BLOCK));
    (
        VecDeque::with_capacity(samples),
        Vec::with_capacity(2 * xma::FRAME_SAMPLES),
        // The encoded frame length is a 15-bit bit count.
        Vec::with_capacity(1 << (15 - 3)),
    )
}

fn take_buffers(pool: &Mutex<Vec<VoiceBuffers>>, lead_ms: u32) -> VoiceBuffers {
    let buffers = lock(pool).pop();
    buffers.unwrap_or_else(|| new_buffers(lead_ms))
}

fn give_buffers(pool: &Mutex<Vec<VoiceBuffers>>, buffers: VoiceBuffers) {
    let mut spare = lock(pool);
    if spare.len() < spare.capacity() {
        spare.push(buffers);
    }
}

struct Voice {
    decoder: Option<xma::Decoder>,
    pcm: VecDeque<i16>,
    /// Decoded samples and encoded bytes of one frame.
    frame: Vec<i16>,
    encoded: Vec<u8>,
    /// Within-packet frame index for O(1) sequential XMA reads (LarpCity `#3828`).
    frame_cursor: xma::PacketCursor,
    /// Samples per channel still to drop (start or loop subframe skips).
    skip: usize,
    ended: bool,
    /// First observation of both inputs empty, while keeping the decoder warm.
    dry_since: Option<Instant>,
    trace: Trace,
}

impl Voice {
    fn new((mut pcm, mut frame, mut encoded): VoiceBuffers, skip: usize) -> Self {
        pcm.clear();
        frame.clear();
        encoded.clear();
        Self {
            decoder: None,
            pcm,
            frame,
            encoded,
            frame_cursor: xma::PacketCursor::default(),
            skip,
            ended: false,
            dry_since: None,
            trace: Trace {
                since: Instant::now(),
                produced: 0,
                frames: 0,
                bad_frames: 0,
                peak: 0,
                ended_ms: None,
                stall_said: false,
            },
        }
    }

    fn into_buffers(self) -> VoiceBuffers {
        (self.pcm, self.frame, self.encoded)
    }
}

/// What a voice did, for the debug log when it is disabled.
struct Trace {
    since: Instant,
    /// Samples per channel written to the ring.
    produced: usize,
    frames: u32,
    bad_frames: u32,
    /// The loudest sample written.
    peak: i16,
    /// Milliseconds after enabling when the input ran out.
    ended_ms: Option<u128>,
    /// TEMPORARY (phone audio): the stall line was written for this voice.
    stall_said: bool,
}

/// What the title took from a context's ring since it was enabled, for
/// the debug log: blocks (command 18), how often, and how often less than
/// the whole ring.
#[derive(Clone, Copy, Default)]
struct Taken {
    blocks: usize,
    takes: u32,
    partial_takes: u32,
}

/// A context's state on our side, under its two locks (the text above).
struct Slot {
    /// `Some` while the context is enabled.
    voice: Mutex<Option<Voice>>,
    /// Held over every write of the ring's shared words.
    ring: Mutex<Taken>,
}

struct Xma {
    /// Host address of the context array.
    array: usize,
    /// One entry per context.
    slots: Vec<Slot>,
    /// Updated under the corresponding voice lock. A stale set bit is
    /// harmless because the decoder rechecks the voice under that lock.
    active_mask: Vec<AtomicU64>,
}

impl Xma {
    const EMPTY: Xma = Xma {
        array: 0,
        slots: Vec::new(),
        active_mask: Vec::new(),
    };

    fn new(array: usize, count: u32) -> Self {
        Self {
            array,
            slots: (0..count)
                .map(|_| Slot { voice: Mutex::new(None), ring: Mutex::new(Taken::default()) })
                .collect(),
            active_mask: (0..count.div_ceil(64)).map(|_| AtomicU64::new(0)).collect(),
        }
    }
}

/// `m`'s guard for a command of the title's; a diagnostics build keeps the
/// longest wait for one (the report's line).
fn lock_for_command<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    #[cfg(feature = "diagnostics")]
    let at = Instant::now();
    let guard = lock(m);
    #[cfg(feature = "diagnostics")]
    count::WAIT_US.fetch_max(at.elapsed().as_micros() as u64, Ordering::Relaxed);
    guard
}

/// Counts for the diagnostics report's line.
#[cfg(feature = "diagnostics")]
mod count {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    use super::Context;

    pub(super) static ENABLES: AtomicU64 = AtomicU64::new(0);
    pub(super) static DISABLES: AtomicU64 = AtomicU64::new(0);
    static ZERO_ADVANCE: AtomicU64 = AtomicU64::new(0);
    static OTHER_ADVANCES: AtomicU64 = AtomicU64::new(0);
    /// Positive advances leaving an empty ring, indexed by invalid flag and valid slot mask.
    static DRAINED: [[AtomicU64; 4]; 2] = [const { [const { AtomicU64::new(0) }; 4] }; 2];
    /// The longest wait of a command for a context's lock.
    pub(super) static WAIT_US: AtomicU64 = AtomicU64::new(0);
    /// The decoder's longest pass, and its longest rest between two passes
    /// after one that found contexts enabled.
    pub(super) static PASS_US: AtomicU64 = AtomicU64::new(0);
    pub(super) static REST_US: AtomicU64 = AtomicU64::new(0);
    /// Contexts enabled at the decoder's last pass.
    pub(super) static ACTIVE: [AtomicU64; super::XMA_WORKERS] =
        [const { AtomicU64::new(0) }; super::XMA_WORKERS];

    #[derive(Debug, PartialEq, Eq)]
    enum ReadOutcome {
        ZeroAdvance,
        OtherAdvance,
        Drained { valid: u32, invalid: bool },
    }

    // Sample size, write cursor and slot mask from the same word after any refill.
    // The decoder can change the slots and invalid flag separately under the voice
    // lock. Neither field establishes whether more PCM is waiting to be published.
    fn read_outcome(context: Context, blocks: u32, read: u32) -> ReadOutcome {
        if blocks == 0 {
            return ReadOutcome::ZeroAdvance;
        }
        let word = context.get(0);
        let size = (word >> 22) & 31;
        if size == 0 || context.field(1, 31, 1) == 0 || (word >> 27) % size != read {
            return ReadOutcome::OtherAdvance;
        }
        ReadOutcome::Drained {
            valid: (word >> 20) & 3,
            invalid: context.field(2, 31, 1) != 0,
        }
    }

    pub(super) fn record_read(context: Context, blocks: u32, read: u32) {
        let counter = match read_outcome(context, blocks, read) {
            ReadOutcome::ZeroAdvance => &ZERO_ADVANCE,
            ReadOutcome::OtherAdvance => &OTHER_ADVANCES,
            ReadOutcome::Drained { valid, invalid } => &DRAINED[invalid as usize][valid as usize],
        };
        counter.fetch_add(1, Relaxed);
    }

    /// The report's line (`larp_gpu::on_report`); none while no context is
    /// enabled and no command came.
    pub(super) fn report() {
        let [enables, disables, zero, other, wait, pass, rest] =
            [&ENABLES, &DISABLES, &ZERO_ADVANCE, &OTHER_ADVANCES, &WAIT_US, &PASS_US, &REST_US]
                .map(|n| n.swap(0, Relaxed));
        let [clear, set] = DRAINED
            .each_ref()
            .map(|row| row.each_ref().map(|n| n.swap(0, Relaxed)));
        let drained = clear.iter().chain(&set).sum::<u64>();
        let advanced = other + drained;
        let reads = zero + advanced;
        let active: u64 = ACTIVE.iter().map(|slots| slots.load(Relaxed)).sum();
        if active + enables + disables + reads == 0 {
            return;
        }
        tracing::debug!(
            "XMA since the last line: {active} contexts enabled at the decoder's last pass; the title's commands: \
             {enables} enables, {disables} disables, {reads} reads ({advanced} positive, {zero} zero advance), \
             the longest wait of one for a context's lock {wait} us; {drained} positive advances left an empty \
             ring after any refill (valid slot masks 0/1/2/3, invalid flag clear {clear:?}, set {set:?}); \
             the decoder's longest pass {pass} us, its longest rest between passes with contexts enabled \
             {rest} us (2000 asked)"
        );
    }

    #[cfg(test)]
    mod tests {
        use super::{Context, ReadOutcome::*, read_outcome};
        use crate::modules::audio::{INPUT_INVALID, advance_block, publish};

        #[test]
        fn drained_ring_preserves_slot_mask_and_invalid_flag_independently() {
            let mut words = [0; 16];
            let context = Context(words.as_mut_ptr());
            context.set_field(0, 22, 5, 2);
            context.set_field(0, 27, 5, 1);
            context.set_field(1, 31, 1, 1);
            // Keep the adjacent error code fixed while toggling bit 31.
            context.set_field(2, 26, 5, INPUT_INVALID);
            let read = advance_block(0, 1, 2);
            for valid in 0..=3 {
                for invalid in [false, true] {
                    context.set_field(0, 20, 2, valid);
                    context.set_field(2, 31, 1, u32::from(invalid));
                    assert_eq!(read_outcome(context, 1, read), Drained { valid, invalid });
                }
            }
        }

        #[test]
        fn drained_ring_requires_consumption_and_post_refill_emptiness() {
            let mut words = [0; 16];
            let context = Context(words.as_mut_ptr());
            context.set_field(0, 22, 5, 2);
            context.set_field(0, 20, 2, 1);
            context.set_field(1, 31, 1, 1);
            assert_eq!(read_outcome(context, 0, 0), ZeroAdvance);
            // Consuming a full ring can return to the same read cursor.
            assert_eq!(
                read_outcome(context, 2, advance_block(0, 2, 2)),
                Drained { valid: 1, invalid: false }
            );
            let read = advance_block(0, 1, 2);
            context.set_field(9, 0, 5, read);
            publish(context, 0);
            assert_eq!(read_outcome(context, 1, read), OtherAdvance);
            publish(context, read);
            assert_eq!(read_outcome(context, 1, read), OtherAdvance);
            context.set_field(0, 22, 5, 0);
            context.set_field(1, 31, 1, 1);
            assert_eq!(read_outcome(context, 1, 0), OtherAdvance);
        }
    }
}

/// Written only when the context arrays are allocated or released.
static XMA: RwLock<Xma> = RwLock::new(Xma::EMPTY);

fn xma() -> RwLockReadGuard<'static, Xma> {
    XMA.read().unwrap_or_else(|e| e.into_inner())
}

/// A context's words in title memory.
#[derive(Clone, Copy)]
struct Context(*mut u32);

impl Context {
    fn get(self, word: usize) -> u32 {
        // SAFETY: the 64-byte contexts contain aligned words. The XMA read
        // guard keeps the array alive throughout each command and decode pass.
        unsafe { AtomicU32::from_ptr(self.0.add(word)) }.load(Ordering::Acquire)
    }

    fn field(self, word: usize, shift: u32, bits: u32) -> u32 {
        (self.get(word) >> shift) & ((1 << bits) - 1)
    }

    fn set_field(self, word: usize, shift: u32, bits: u32, value: u32) {
        let mask = ((1u32 << bits) - 1) << shift;
        // The title can refill an input while the decoder publishes a write
        // cursor in the same word. Preserve fields changed since our load.
        // SAFETY: same aligned context word as in get.
        let cell = unsafe { AtomicU32::from_ptr(self.0.add(word)) };
        let _ = cell.fetch_update(Ordering::AcqRel, Ordering::Acquire, |old| {
            Some((old & !mask) | ((value << shift) & mask))
        });
    }

    fn channels(self) -> usize {
        1 + self.field(1, 29, 1) as usize
    }

    fn sample_rate(self) -> u32 {
        SAMPLE_RATES[self.field(1, 27, 2) as usize]
    }
}

impl Xma {
    fn context(&self, index: u32) -> Option<Context> {
        ((index as usize) < self.slots.len() && self.array != 0)
            .then(|| Context((self.array + index as usize * 64) as *mut u32))
    }

    fn enable(&self, index: u32, wake: impl FnOnce(u32)) {
        let Some(context) = self.context(index) else {
            return;
        };
        let slot = &self.slots[index as usize];
        let mut voice = lock_for_command(&slot.voice);
        context.set_field(2, 26, 6, 0);
        tracing::trace!(
            index,
            words = ?(0..10).map(|w| format!("{:08x}", context.get(w))).collect::<Vec<_>>(),
            "XMA voice: enabled"
        );
        let buffers = voice.take().map_or_else(
            || take_buffers(&BUFFERS, tuning().lead_ms),
            Voice::into_buffers,
        );
        let skip = context.field(1, 24, 3) as usize * xma::SUBFRAME_SAMPLES;
        *voice = Some(Voice::new(buffers, skip));
        *lock(&slot.ring) = Taken::default();
        self.active_mask[index as usize / 64].fetch_or(1 << (index % 64), Ordering::Release);
        drop(voice);
        #[cfg(feature = "diagnostics")]
        count::ENABLES.fetch_add(1, Ordering::Relaxed);
        wake(index);
    }

    fn disable(&self, index: u32) {
        let Some(context) = self.context(index) else {
            return;
        };
        let slot = &self.slots[index as usize];
        let (voice, taken) = {
            let mut voice = lock_for_command(&slot.voice);
            self.active_mask[index as usize / 64].fetch_and(!(1 << (index % 64)), Ordering::Release);
            (voice.take(), *lock(&slot.ring))
        };
        #[cfg(feature = "diagnostics")]
        count::DISABLES.fetch_add(1, Ordering::Relaxed);
        let Some(voice) = voice else {
            return;
        };
        let t = &voice.trace;
        // TEMPORARY (phone audio): a voice that decoded bad frames or wrote nothing but zeros.
        {
            static SAID: AtomicU32 = AtomicU32::new(0);
            if (t.bad_frames > 0 || t.peak == 0) && SAID.fetch_add(1, Ordering::Relaxed) < 200 {
                tracing::debug!(
                    index,
                    ms = t.since.elapsed().as_millis(),
                    produced = t.produced,
                    frames = t.frames,
                    bad_frames = t.bad_frames,
                    peak = t.peak,
                    input_ended_ms = ?t.ended_ms,
                    "XMA voice: disabled with bad frames or no sound"
                );
            }
        }
        tracing::trace!(
            index,
            ms = t.since.elapsed().as_millis(),
            produced = t.produced,
            taken = taken.blocks * SAMPLES_PER_BLOCK / context.channels(),
            takes = taken.takes,
            partial_takes = taken.partial_takes,
            frames = t.frames,
            bad_frames = t.bad_frames,
            peak = t.peak,
            input_ended_ms = ?t.ended_ms,
            read_bit = context.field(2, 0, 26),
            input_bits = context.field(0, 0, 12) * xma::PACKET_BYTES as u32 * 8,
            "XMA voice: disabled"
        );
        give_buffers(&BUFFERS, voice.into_buffers());
    }

    /// Moves the title's read block on, which frees output space.
    fn advance_read(&self, index: u32, blocks: u32) {
        let Some(context) = self.context(index) else {
            return;
        };
        // The decoder writes "writable" too, and its write block against
        // this read block.
        let slot = &self.slots[index as usize];
        let mut taken = lock_for_command(&slot.ring);
        let size = context.field(0, 22, 5).max(1);
        let read = advance_block(context.field(9, 0, 5), blocks, size);
        context.set_field(9, 0, 5, read);
        if blocks > 0 {
            context.set_field(1, 31, 1, 1);
            if tuning().lead_ms != 0
                && let Ok(mut voice) = slot.voice.try_lock()
                && let Some(voice) = &mut *voice
            {
                while let Some(write) = fill_block(context, voice, Writer::Mixer) {
                    publish(context, write);
                }
            }
        }
        taken.blocks += blocks as usize;
        taken.takes += 1;
        taken.partial_takes += u32::from(blocks < size);
        #[cfg(feature = "diagnostics")]
        count::record_read(context, blocks, read);
        drop(taken);
        wake_decoder_slot(index);
    }

    /// Fills this worker's contexts one block at a time. Each context
    /// belongs to exactly one decoder worker.
    /// `busy` is the caller's list, kept between calls for its memory.
    /// Returns how many contexts are enabled.
    fn pump_partition(&self, busy: &mut Vec<u32>, worker: usize, workers: usize) -> u32 {
        let start = Instant::now();
        busy.clear();
        // Two workers own even and odd slots. A lone successful spawn owns both.
        let partition = match workers {
            1 => u64::MAX,
            2 => 0x5555_5555_5555_5555_u64 << worker,
            _ => unreachable!("unsupported XMA worker count"),
        };
        for (i, mask) in self.active_mask.iter().enumerate() {
            let mut word = mask.load(Ordering::Acquire) & partition;
            while word != 0 {
                busy.push(i as u32 * 64 + word.trailing_zeros());
                word &= word - 1;
            }
        }
        let mut active = 0;
        let mut first = true;
        let tuning = tuning();
        // Keep a voice in the next round if it wrote a block or decoded ahead.
        // Bound the pass when decoding ahead so one voice cannot monopolize it.
        let mut rounds = 0;
        while !busy.is_empty() && (tuning.lead_ms == 0 || rounds < 64) {
            rounds += 1;
            busy.retain(|&index| {
                let Some(context) = self.context(index) else {
                    return false;
                };
                let slot = &self.slots[index as usize];
                let mut voice = lock(&slot.voice);
                let Some(voice) = &mut *voice else {
                    return false;
                };
                active += u32::from(first);
                step_tuned(index, context, voice, &slot.ring, tuning)
            });
            first = false;
        }
        let took = start.elapsed();
        if took.as_millis() >= 4 {
            tracing::debug!(active, ms = took.as_millis(), "XMA decoding: a slow pass");
        }
        #[cfg(feature = "diagnostics")]
        {
            count::PASS_US.fetch_max(took.as_micros() as u64, Ordering::Relaxed);
            count::ACTIVE[worker].store(u64::from(active), Ordering::Relaxed);
        }
        active
    }
}

/// Decodes ahead and writes one block when the ring has room.
fn step_tuned(index: u32, context: Context, voice: &mut Voice, ring: &Mutex<Taken>, tuning: &Tuning) -> bool {
    if context.field(0, 22, 5) == 0 {
        return false;
    }
    // TEMPORARY (phone audio): the title disables a context once it has taken the samples it
    // expects (`aud_xma_voice_update`); one whose input is used up and that stays enabled was
    // given fewer than that, and its voice never finishes.
    let t = &mut voice.trace;
    if voice.ended
        && voice.pcm.is_empty()
        && !t.stall_said
        && t.ended_ms.is_some_and(|ended| t.since.elapsed().as_millis() > ended + 1000)
    {
        t.stall_said = true;
        tracing::debug!(
            index,
            produced = t.produced,
            taken = lock(ring).blocks * SAMPLES_PER_BLOCK / context.channels(),
            frames = t.frames,
            bad_frames = t.bad_frames,
            input_ended_ms = ?t.ended_ms,
            read_bit = context.field(2, 0, 26),
            input_bits = context.field(0, 0, 12) * xma::PACKET_BYTES as u32 * 8,
            "XMA voice: input used up and still enabled 1 s later (expected 0)"
        );
    }
    let mut busy = false;
    // The mixer can only try_lock this voice. Give it the next block before
    // spending time on future frames under that same lock. Once the ring is
    // full, subsequent passes build the configured lead as before.
    if tuning.lead_ms != 0 && context.field(1, 31, 1) == 0 {
        let want = context.sample_rate() as usize * tuning.lead_ms as usize / 1000 * context.channels();
        for _ in 0..2 {
            if voice.pcm.len() >= want || !decode(context, voice, tuning) {
                break;
            }
            busy = true;
        }
    }
    // Writers only clear "writable" while holding the voice lock.
    if context.field(1, 31, 1) == 0 {
        return busy;
    }
    // One decode step can leave less than a block (a switch of input buffer, a start skip
    // of whole subframes), so it is repeated until a block is there or the stream ends; a
    // tail shorter than a block still goes out. Sixteen steps without a sample give up.
    let mut empty_steps = 0u32;
    while voice.pcm.len() < SAMPLES_PER_BLOCK {
        let before = voice.pcm.len();
        if !decode(context, voice, tuning) {
            break;
        }
        if voice.pcm.len() == before {
            empty_steps += 1;
            if empty_steps > 16 {
                return busy;
            }
        } else {
            empty_steps = 0;
        }
    }
    let Some(write) = fill_block(context, voice, Writer::Decoder) else {
        return busy;
    };
    let _ring = lock(ring);
    publish(context, write);
    true
}

/// Wraps the block index without overflowing on a large read count.
fn advance_block(block: u32, count: u32, size: u32) -> u32 {
    (block + count % size) % size
}

enum Writer {
    Decoder,
    Mixer,
    Notification,
}

/// Copies a block from decoded PCM, or pads the tail only after input ends.
/// The caller holds the voice lock.
fn fill_block(context: Context, voice: &mut Voice, writer: Writer) -> Option<u32> {
    let size = context.field(0, 22, 5);
    if size == 0
        || context.field(1, 31, 1) == 0
        || voice.pcm.is_empty()
        || (voice.pcm.len() < SAMPLES_PER_BLOCK && !voice.ended)
    {
        return None;
    }
    let write = context.field(0, 27, 5) % size;
    let mut samples = [0i16; SAMPLES_PER_BLOCK];
    let mut peak = voice.trace.peak;
    let (first, second) = voice.pcm.as_slices();
    let (head, tail) = samples.split_at_mut(first.len().min(SAMPLES_PER_BLOCK));
    for (dst, src) in [(head, first), (tail, second)] {
        for (out, &sample) in dst.iter_mut().zip(src) {
            *out = sample.to_le();
            peak = peak.max(sample.saturating_abs());
        }
    }
    // Do not wait behind a decoder on the real-time thread. advance_read
    // always wakes the owning decoder after an opportunistic refill.
    let heap = match writer {
        Writer::Mixer => HEAP.try_read().ok()?,
        Writer::Decoder | Writer::Notification => HEAP.read().unwrap_or_else(|e| e.into_inner()),
    };
    // Check the entire ring against its original allocation. A later block
    // must never land in a different allocation even if it is adjacent.
    heap.with_writable(context.get(7), size as usize * BLOCK_BYTES, writer, |ring| {
        // SAFETY: write < size, the whole ring is mapped and protected from
        // pins and writes, and the title reads only after publication.
        unsafe {
            std::ptr::copy_nonoverlapping(
                samples.as_ptr().cast::<u8>(),
                ring.add(write as usize * BLOCK_BYTES),
                BLOCK_BYTES,
            );
        }
    })?;
    drop(heap);
    voice.pcm.drain(..voice.pcm.len().min(SAMPLES_PER_BLOCK));
    voice.trace.peak = peak;
    voice.trace.produced += SAMPLES_PER_BLOCK / context.channels();
    Some(advance_block(write, 1, size))
}

/// Publishes the next write block while holding both locks.
fn publish(context: Context, write: u32) {
    context.set_field(0, 27, 5, write);
    if write == context.field(9, 0, 5) % context.field(0, 22, 5).max(1) {
        context.set_field(1, 31, 1, 0);
    }
}

fn mark_input_invalid(context: Context) {
    context.set_field(2, 26, 6, INPUT_INVALID | (1 << 5));
}

/// Signals starvation immediately, preserving the overlap and the partial
/// block during the hold. After it expires, valid input can restart the voice.
fn input_ready(context: Context, voice: &mut Voice, tuning: &Tuning, valid: u32) -> bool {
    if valid != 0 {
        if voice.ended && !tuning.refill {
            return false;
        }
        if voice.dry_since.take().is_some() || voice.ended {
            voice.ended = false;
            voice.trace.ended_ms = None;
            voice.trace.stall_said = false;
            if context.field(2, 26, 5) == INPUT_INVALID {
                context.set_field(2, 26, 6, 0);
            }
        }
        return true;
    }
    if voice.ended {
        return false;
    }
    if !tuning.hold.is_zero() {
        let since = *voice.dry_since.get_or_insert_with(|| {
            mark_input_invalid(context);
            Instant::now()
        });
        if since.elapsed() < tuning.hold {
            return false;
        }
        voice.dry_since = None;
    }
    if let Some(decoder) = &mut voice.decoder {
        voice.frame.clear();
        decoder.flush(&mut voice.frame);
        voice.pcm.extend(&voice.frame);
    }
    voice.ended = true;
    voice.frame_cursor = xma::PacketCursor::default();
    voice.trace.ended_ms = Some(voice.trace.since.elapsed().as_millis());
    mark_input_invalid(context);
    false
}

/// Decodes the next frame into the voice's PCM queue.
fn decode(context: Context, voice: &mut Voice, tuning: &Tuning) -> bool {
    let valid = context.field(0, 20, 2);
    if !input_ready(context, voice, tuning, valid) {
        return false;
    }
    let channels = context.channels();
    let mut current = context.field(4, 31, 1);
    if valid & (1 << current) == 0 {
        current = 1 - current;
        voice.frame_cursor = xma::PacketCursor::default();
        context.set_field(4, 31, 1, current);
        context.set_field(2, 0, 26, 0);
    }
    let (address, packets) = match current {
        0 => (context.get(5), context.field(0, 0, 12)),
        _ => (context.get(6), context.field(1, 0, 12)),
    };
    let mut at = context.field(2, 0, 26) as usize;
    let frame = {
        // SAFETY: current was selected from the valid inputs above. The
        // decoder releases it only after copying the frame to private scratch.
        let input = unsafe { Input::pin(address & !0x7ff, packets as usize * xma::PACKET_BYTES) };
        input.and_then(|input| {
            let data = input.bytes();
            if at < 32 {
                at = 32 + xma::packet(data, 0).map_or(0, |p| p.first_frame_bit as usize);
                voice.frame_cursor = xma::PacketCursor::default();
            }
            xma::read_frame_into_with_cursor(data, at, &mut voice.encoded, &mut voice.frame_cursor)
        })
    };
    let Some(frame) = frame else {
        // This input is used up. A refill of the same slot starts from its first packet.
        voice.frame_cursor = xma::PacketCursor::default();
        context.set_field(0, 20 + current, 1, 0);
        context.set_field(2, 0, 26, 0);
        return true;
    };
    let decoder = voice.decoder.get_or_insert_with(|| xma::Decoder::new(channels, context.sample_rate()));
    let pcm = &mut voice.frame;
    pcm.clear();
    voice.trace.frames += 1;
    if let Err(e) = decoder.decode(&voice.encoded, frame.bits, pcm) {
        voice.trace.bad_frames += 1;
        if voice.trace.bad_frames <= 2 {
            tracing::debug!(
                at,
                bits = frame.bits,
                head = ?&voice.encoded[..voice.encoded.len().min(8)],
                %e,
                "XMA frame: did not decode"
            );
        }
    }
    let mut next = frame.next.unwrap_or(0);
    let loops = context.field(0, 12, 8);
    let loop_end = context.field(4, 0, 26) as usize;
    let ends_loop = loop_end != 0
        && (frame.start == loop_end
            || (frame.start < loop_end && frame.next.is_none_or(|n| loop_end < n)));
    // The loop start's skip belongs to the next frame: this frame's own skip is used first.
    let mut next_skip = None;
    if loops > 0 && ends_loop {
        let keep = (context.field(1, 12, 2) as usize + 1) * xma::SUBFRAME_SAMPLES * channels;
        pcm.truncate(keep);
        next = context.field(3, 0, 26) as usize;
        next_skip = Some(context.field(1, 17, 3) as usize * xma::SUBFRAME_SAMPLES);
        if loops != 255 {
            context.set_field(0, 12, 8, loops - 1);
        }
    }
    let skip = (voice.skip * channels).min(pcm.len());
    voice.skip -= skip / channels;
    voice.pcm.extend(&pcm[skip..]);
    if let Some(skip) = next_skip {
        voice.skip = skip;
        voice.frame_cursor = xma::PacketCursor::default();
    }
    if next == 0 {
        context.set_field(0, 20 + current, 1, 0);
    }
    context.set_field(2, 0, 26, next as u32);
    true
}

const XMA_WORKERS: usize = 2;
static DECODERS: OnceLock<Vec<std::thread::Thread>> = OnceLock::new();

/// Starts the workers on the first enabled voice and wakes the owner of this
/// context. An unpark token also covers notifications that arrive before park.
fn wake_decoder_slot(index: u32) {
    let threads = DECODERS.get_or_init(|| {
        let mut threads = Vec::with_capacity(XMA_WORKERS);
        for attempt in 0..XMA_WORKERS {
            // Number successful starts consecutively so a single worker owns
            // every context even if the first spawn fails.
            let worker = threads.len();
            let spawned = std::thread::Builder::new()
                .name(format!("larp XMA decoder {worker}"))
                .spawn(move || {
                    let workers = DECODERS.wait().len();
                    super::placement::console_float_mode();
                    if tuning().priority {
                        raise_for_audio();
                    }
                    #[cfg(feature = "diagnostics")]
                    if worker == 0 {
                        larp_gpu::on_report(count::report);
                    }
                    let mut busy = Vec::new();
                    loop {
                        let active = xma().pump_partition(&mut busy, worker, workers);
                        #[cfg(feature = "diagnostics")]
                        let rested = Instant::now();
                        // A 256-byte output block lasts 2.7 ms at 48 kHz mono.
                        // Even an enable between the scan and park leaves a
                        // token: the bit is published before the owner's unpark.
                        let rest_ms = if active == 0 { 20 } else { 2 };
                        std::thread::park_timeout(Duration::from_millis(rest_ms));
                        #[cfg(feature = "diagnostics")]
                        if active > 0 {
                            count::REST_US.fetch_max(rested.elapsed().as_micros() as u64, Ordering::Relaxed);
                        }
                    }
                });
            match spawned {
                Ok(handle) => threads.push(handle.thread().clone()),
                Err(error) => tracing::warn!(attempt, %error, "XMA decoder: worker failed to spawn"),
            }
        }
        threads
    });
    unpark_decoder_slot(threads, index);
}

fn unpark_decoder_slot(threads: &[std::thread::Thread], index: u32) {
    if !threads.is_empty() {
        threads[index as usize % threads.len()].unpark();
    }
}

/// Runs an XMA command; false for one this does not know.
fn xma_command(command: u32, word: impl Fn(usize) -> Option<u32>) -> bool {
    let xma = xma();
    match command {
        ENABLE_XMA => xma.enable(word(0).unwrap_or(u32::MAX), wake_decoder_slot),
        DISABLE_XMA => xma.disable(word(0).unwrap_or(u32::MAX)),
        ENABLE_XMAS | DISABLE_XMAS => {
            for i in 0..xma.slots.len() as u32 {
                if word(i as usize / 32).unwrap_or(0) & (1 << (i % 32)) != 0 {
                    match command {
                        ENABLE_XMAS => xma.enable(i, wake_decoder_slot),
                        _ => xma.disable(i),
                    }
                }
            }
        }
        ADVANCE_XMA_READ => xma.advance_read(word(0).unwrap_or(u32::MAX), word(1).unwrap_or(0)),
        _ => return false,
    }
    true
}

// The audio coprocessor.

const LOAD_FLOWGRAPH: u32 = 1;
const REGISTER_MESSAGES: u32 = 2;
const UNREGISTER_MESSAGES: u32 = 3;

const FLOWGRAPH_COMPLETED: u32 = 0x02;
const COMMAND_COMPLETED: u32 = 0x10;
const DISCONNECTED: u32 = 0x80;

/// Audio frames of 128 samples at 48 kHz.
const FRAMES_PER_SECOND: u64 = 375;

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Message {
    kind: u32,
    dropped: u32,
    usec: u32,
    data: [u8; 16],
}

struct State {
    connected: bool,
    /// Message kinds the title registered for.
    mask: u32,
    messages: VecDeque<Message>,
    /// Queue size given to `connect`.
    capacity: usize,
    /// Messages lost to a full queue since the last one queued.
    dropped: u32,
    since: Instant,
}

impl State {
    fn usec(&self) -> u64 {
        self.since.elapsed().as_micros() as u64
    }

    fn frame(&self) -> u32 {
        (self.usec() * FRAMES_PER_SECOND / 1_000_000) as u32
    }

    /// Queues a registered message; a full queue drops it and counts it in
    /// the next one that fits.
    fn post(&mut self, kind: u32, data: &[u8]) {
        if self.mask & kind == 0 {
            return;
        }
        if self.messages.len() >= self.capacity {
            self.dropped = self.dropped.saturating_add(1);
            tracing::trace!(kind, dropped = self.dropped, "audio coprocessor: message dropped");
            return;
        }
        let mut message = Message {
            kind,
            dropped: std::mem::take(&mut self.dropped),
            usec: self.usec() as u32,
            data: [0; 16],
        };
        message.data[..data.len()].copy_from_slice(data);
        self.messages.push_back(message);
    }
}

/// The interface object: its method table, then our state.
#[repr(C)]
pub struct Acp {
    vtable: &'static AcpMethods,
    state: Mutex<State>,
}

#[repr(C)]
struct AcpMethods {
    connect: extern "system" fn(*mut Acp, u32, u32) -> HRESULT,
    disconnect: extern "system" fn(*mut Acp) -> HRESULT,
    submit: extern "system" fn(*mut Acp, u32, u64, u32, *const c_void, u32) -> HRESULT,
    pop_message: extern "system" fn(*mut Acp, *mut Message) -> bool,
    message_count: extern "system" fn(*mut Acp) -> u32,
    release: extern "system" fn(*mut Acp),
}

static ACP_METHODS: AcpMethods = AcpMethods {
    connect,
    disconnect,
    submit,
    pop_message,
    message_count,
    release,
};

fn state(this: *mut Acp) -> MutexGuard<'static, State> {
    // SAFETY: title code calls methods on the object `AcpHalCreate` made,
    // which lives until `release`.
    lock(unsafe { &(*this).state })
}

extern "system" fn connect(this: *mut Acp, commands: u32, messages: u32) -> HRESULT {
    if commands == 0 {
        return E_INVALIDARG;
    }
    let mut state = state(this);
    state.connected = true;
    state.capacity = messages as usize;
    S_OK
}

extern "system" fn disconnect(this: *mut Acp) -> HRESULT {
    let mut state = state(this);
    if !state.connected {
        return E_FAIL;
    }
    state.post(DISCONNECTED, &[]);
    state.connected = false;
    S_OK
}

/// Done at once: message registrations take effect, a flowgraph completes
/// unprocessed, a command with an id is acknowledged, and its notification
/// word is set.
extern "system" fn submit(
    this: *mut Acp,
    command: u32,
    id: u64,
    _frame: u32,
    data: *const c_void,
    notification: u32,
) -> HRESULT {
    static SEEN: Mutex<u64> = Mutex::new(0);
    if command < 64 && *lock(&SEEN) & 1 << command == 0 {
        *lock(&SEEN) |= 1 << command;
        tracing::debug!(command, "audio coprocessor: first command of this kind");
    }
    let word = |at: usize| -> Option<u32> {
        // SAFETY: the command's data starts with these u32 fields.
        (!data.is_null()).then(|| unsafe { data.cast::<u32>().add(at).read_unaligned() })
    };
    // The state's lock guards the registrations and the message queue,
    // which an XMA command does not touch, so it is not held across one:
    // the title's other calls on the object (its message reads) do not
    // wait behind a context's lock.
    match command {
        REGISTER_MESSAGES => {
            state(this).mask |= word(0).unwrap_or(0);
        }
        UNREGISTER_MESSAGES => {
            state(this).mask &= !word(0).unwrap_or(0);
        }
        LOAD_FLOWGRAPH => {
            let flowgraph = word(1).unwrap_or(0);
            state(this).post(FLOWGRAPH_COMPLETED, &flowgraph.to_le_bytes());
        }
        _ if xma_command(command, word) => {}
        // shortcut: context updates and the other SHAPE units' commands are
        // acknowledged but not carried out; add them when a title sends
        // them (each kind is logged once above).
        _ => {}
    }
    if id != 0 {
        let mut state = state(this);
        let mut done = [0u8; 16];
        done[..4].copy_from_slice(&command.to_le_bytes());
        done[4..12].copy_from_slice(&id.to_le_bytes());
        done[12..].copy_from_slice(&state.frame().to_le_bytes());
        state.post(COMMAND_COMPLETED, &done);
    }
    if notification != 0
        && !HEAP.read().unwrap_or_else(|e| e.into_inner()).notify(notification)
    {
        tracing::warn!(
            apu = format_args!("{notification:#x}"),
            "audio: rejected invalid or overlapping notification write"
        );
        return E_INVALIDARG;
    }
    S_OK
}

extern "system" fn pop_message(this: *mut Acp, out: *mut Message) -> bool {
    let Some(message) = state(this).messages.pop_front() else {
        return false;
    };
    if !out.is_null() {
        // SAFETY: the title passes room for one message.
        unsafe { out.write_unaligned(message) };
    }
    true
}

extern "system" fn message_count(this: *mut Acp) -> u32 {
    state(this).messages.len() as u32
}

extern "system" fn release(this: *mut Acp) {
    // SAFETY: made by `AcpHalCreate` with `Box::into_raw`; released once.
    drop(unsafe { Box::from_raw(this) });
}

pub extern "system" fn AcpHalCreate(out: *mut *mut Acp) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    let acp = Box::new(Acp {
        vtable: &ACP_METHODS,
        state: Mutex::new(State {
            connected: false,
            mask: 0,
            messages: VecDeque::new(),
            capacity: 0,
            dropped: 0,
            since: Instant::now(),
        }),
    });
    // SAFETY: checked non-null.
    unsafe { out.write(Box::into_raw(acp)) };
    S_OK
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "audio",
        dlls: &["acphal.dll"],
        exports: vec![
            hle_export!(AcpHalAllocateShapeContexts),
            hle_export!(AcpHalReleaseShapeContexts),
            hle_export!(AcpHalCreate),
            hle_export!(ApuAlloc),
            hle_export!(ApuCreateHeap),
            hle_export!(ApuFree),
            hle_export!(ApuIsVirtualAddressValid),
            hle_export!(ApuMapApuAddress),
            hle_export!(ApuMapVirtualAddress),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_slots_follow_enable_disable_and_single_worker_fallback() {
        let mut words = [[0u32; 16]; 130];
        let xma = Xma::new(words.as_mut_ptr() as usize, words.len() as u32);
        let mut busy = Vec::new();
        let mut wakes = Vec::new();
        for index in [0, 63, 64, 129, 64] {
            xma.enable(index, |i| wakes.push(i));
        }
        assert_eq!(wakes, [0, 63, 64, 129, 64]);
        assert_eq!(xma.pump_partition(&mut busy, 0, 2), 2);
        assert_eq!(xma.pump_partition(&mut busy, 1, 2), 2);
        assert_eq!(xma.pump_partition(&mut busy, 0, 1), 4);
        for index in [0, 64, 64] {
            xma.disable(index);
        }
        assert_eq!(xma.pump_partition(&mut busy, 0, 2), 0);
        assert_eq!(xma.pump_partition(&mut busy, 1, 2), 2);
        for index in [63, 129] {
            xma.disable(index);
        }
        assert!(xma.active_mask.iter().all(|word| word.load(Ordering::Acquire) == 0));
        assert_eq!(xma.pump_partition(&mut busy, 0, 1), 0);
    }

    #[test]
    fn enable_between_idle_scan_and_park_wakes_the_owner() {
        let mut words = [[0u32; 16]; 2];
        let xma = Xma::new(words.as_mut_ptr() as usize, 2);
        let (tx, rx) = std::sync::mpsc::channel();
        let (ready, scanned) = std::sync::mpsc::channel();
        let notified = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let mut busy = Vec::new();
                assert_eq!(xma.pump_partition(&mut busy, 1, 2), 0);
                ready.send(()).unwrap();
                // Force the wake before park, without an intervening blocking wait
                // on this thread that could consume the unpark token.
                let deadline = Instant::now() + Duration::from_secs(2);
                while !notified.load(Ordering::Relaxed) {
                    assert!(Instant::now() < deadline);
                    std::thread::yield_now();
                }
                std::thread::park_timeout(Duration::from_secs(5));
                tx.send(xma.pump_partition(&mut busy, 1, 2)).unwrap();
            });
            scanned.recv_timeout(Duration::from_secs(2)).unwrap();
            let threads = [std::thread::current(), worker.thread().clone()];
            xma.enable(1, |i| {
                assert_eq!(xma.active_mask[0].load(Ordering::Acquire), 2);
                unpark_decoder_slot(&threads, i);
            });
            notified.store(true, Ordering::Relaxed);
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), 1);
            worker.join().unwrap();
        });
        xma.disable(1);
    }

    #[test]
    fn ready_pcm_reaches_the_ring_before_decoding_ahead() {
        let (ptr, apu) = heap_alloc(BLOCK_BYTES, 256).unwrap();
        let mut words = [0; 16];
        words[7] = apu;
        let context = Context(words.as_mut_ptr());
        context.set_field(0, 22, 5, 1);
        context.set_field(1, 31, 1, 1);
        let ring = Mutex::new(Taken::default());
        let tuning = Tuning {
            priority: false,
            lead_ms: 60,
            hold: Duration::from_secs(1),
            refill: true,
        };
        let mut voice = Voice::new(new_buffers(60), 0);
        voice.pcm.extend([42; SAMPLES_PER_BLOCK]);
        // No input left. Looking ahead would already mark it invalid.
        assert!(step_tuned(0, context, &mut voice, &ring, &tuning));
        assert_eq!(context.field(1, 31, 1), 0);
        assert_eq!(voice.trace.produced, SAMPLES_PER_BLOCK);
        assert!(voice.dry_since.is_none());
        assert_eq!(context.get(2), 0);
        assert!(!step_tuned(0, context, &mut voice, &ring, &tuning));
        assert!(voice.dry_since.is_some());
        assert_eq!(context.field(2, 26, 5), INPUT_INVALID);
        heap_free(ptr);
    }

    #[test]
    fn wrapped_pcm_fills_one_block_and_leaves_the_next_sample_queued() {
        let (ptr, apu) = heap_alloc(BLOCK_BYTES, 256).unwrap();
        let mut words = [0; 16];
        words[7] = apu;
        let context = Context(words.as_mut_ptr());
        context.set_field(0, 22, 5, 1);
        context.set_field(1, 31, 1, 1);
        let mut voice = Voice::new(new_buffers(60), 0);
        let mut expected: [i16; SAMPLES_PER_BLOCK] = std::array::from_fn(|i| i as i16);
        expected[63] = i16::MIN;
        let pad = voice.pcm.capacity() - 63;
        voice.pcm.resize(pad, 0);
        voice.pcm.extend(&expected[..63]);
        voice.pcm.drain(..pad);
        voice.pcm.extend(&expected[63..]);
        voice.pcm.push_back(42);
        assert_eq!(voice.pcm.as_slices().0.len(), 63);

        assert_eq!(fill_block(context, &mut voice, Writer::Decoder), Some(0));
        // SAFETY: this test owns the block and the synchronous copy finished.
        let out = unsafe { std::slice::from_raw_parts(ptr, BLOCK_BYTES) };
        let bytes: Vec<_> = expected.into_iter().flat_map(i16::to_le_bytes).collect();
        assert_eq!(out, bytes);
        assert_eq!(voice.pcm, [42]);
        assert_eq!(voice.trace.peak, i16::MAX);
        heap_free(ptr);
    }

    #[test]
    fn mixer_defers_a_busy_mapping_without_consuming_pcm_and_decoder_retries() {
        let (ptr, apu) = heap_alloc(BLOCK_BYTES, 256).unwrap();
        let mut words = [0; 16];
        words[7] = apu;
        let context = Context(words.as_mut_ptr());
        context.set_field(0, 22, 5, 1);
        context.set_field(1, 31, 1, 1);
        let mut voice = Voice::new(new_buffers(60), 0);
        voice.pcm.extend([-1234, 42]);
        voice.ended = true;

        {
            let _heap = HEAP.write().unwrap();
            assert_eq!(fill_block(context, &mut voice, Writer::Mixer), None);
            // SAFETY: this test owns the block and the mapping is write-locked.
            assert_eq!(unsafe { std::slice::from_raw_parts(ptr, BLOCK_BYTES) }, &[0; BLOCK_BYTES]);
            assert_eq!(voice.pcm.len(), 2);
            assert_eq!((voice.trace.produced, voice.trace.peak), (0, 0));
        }
        // A ring that extends past the block must fail even on its first write.
        context.set_field(0, 22, 5, 2);
        assert_eq!(fill_block(context, &mut voice, Writer::Decoder), None);
        assert_eq!(voice.pcm.len(), 2);
        context.set_field(0, 22, 5, 1);
        let write = fill_block(context, &mut voice, Writer::Decoder).unwrap();
        publish(context, write);
        assert_eq!(context.field(1, 31, 1), 0);
        assert_eq!(voice.trace.peak, 1234);
        assert!(voice.pcm.is_empty());
        // SAFETY: this test owns the block and the synchronous copy finished.
        let out = unsafe { std::slice::from_raw_parts(ptr, BLOCK_BYTES) };
        assert_eq!(&out[..4], &[0x2e, 0xfb, 42, 0]);
        assert!(out[4..].iter().all(|&b| b == 0));
        heap_free(ptr);
    }

    #[test]
    fn a_ring_write_excludes_new_pins_and_mixer_writes_only_on_its_allocation() {
        let (ptr, apu) = heap_alloc(BLOCK_BYTES, 256).unwrap();
        let (other_ptr, other) = heap_alloc(BLOCK_BYTES, 256).unwrap();
        {
            let heap = HEAP.read().unwrap();
            let (block, _) = heap.lookup(apu, BLOCK_BYTES).unwrap();
            heap.with_writable(apu, BLOCK_BYTES, Writer::Decoder, |_| {
                // The pin registry must stay locked through the write itself.
                assert!(matches!(block.inputs.try_lock(), Err(std::sync::TryLockError::WouldBlock)));
                assert!(heap.with_writable(apu, BLOCK_BYTES, Writer::Mixer, |_| ()).is_none());
                assert!(heap.with_writable(other, BLOCK_BYTES, Writer::Mixer, |_| ()).is_some());
            })
            .unwrap();
        }
        heap_free(ptr);
        heap_free(other_ptr);
    }

    #[test]
    fn a_pin_in_a_later_ring_block_prevents_the_first_write_until_drop() {
        let (ptr, apu) = heap_alloc(BLOCK_BYTES * 2, 256).unwrap();
        let mut words = [0; 16];
        words[7] = apu;
        let context = Context(words.as_mut_ptr());
        context.set_field(0, 22, 5, 2);
        context.set_field(1, 31, 1, 1);
        let mut voice = Voice::new(new_buffers(60), 0);
        voice.pcm.extend([42; SAMPLES_PER_BLOCK]);
        // SAFETY: the second block is left read-only until the pin drops.
        let pin = unsafe { Input::pin(apu + BLOCK_BYTES as u32, BLOCK_BYTES) }.unwrap();
        assert_eq!(fill_block(context, &mut voice, Writer::Decoder), None);
        assert_eq!(voice.pcm.len(), SAMPLES_PER_BLOCK);
        assert_eq!(pin.bytes(), &[0; BLOCK_BYTES]);
        drop(pin);
        assert_eq!(fill_block(context, &mut voice, Writer::Decoder), Some(1));
        heap_free(ptr);
    }

    #[test]
    fn submit_notifies_synchronously_during_frame_extraction() {
        let (ptr, apu) = heap_alloc(xma::PACKET_BYTES + 4, xma::PACKET_BYTES).unwrap();
        let notification = apu + xma::PACKET_BYTES as u32;
        // SAFETY: the packet stays read-only until both decoder pins drop.
        let pin = || unsafe { Input::pin(apu, xma::PACKET_BYTES) }.unwrap();
        let first = pin();
        let second = pin();
        drop(first);
        let data = second.bytes();
        // Simulate a preempted decoder. The mixer must complete before the
        // decoder resumes, including when the word shares its allocation.
        let (tx, rx) = std::sync::mpsc::channel();
        let mixer = std::thread::spawn(move || {
            let mut acp = std::ptr::null_mut();
            assert_eq!(AcpHalCreate(&mut acp), S_OK);
            let result = submit(acp, ADVANCE_XMA_READ, 1, 0, std::ptr::null(), notification);
            release(acp);
            tx.send(result).unwrap();
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), S_OK);
        mixer.join().unwrap();
        // SAFETY: the mixer has returned and this word is outside the packet.
        assert_eq!(unsafe { ptr.add(xma::PACKET_BYTES).cast::<u32>().read() }, 1);
        {
            let heap = HEAP.read().unwrap();
            assert!(!heap.notify(apu));
            assert!(heap.with_writable(apu, BLOCK_BYTES, Writer::Decoder, |_| ()).is_none());
        }
        let mut acp = std::ptr::null_mut();
        assert_eq!(AcpHalCreate(&mut acp), S_OK);
        assert_eq!(submit(acp, ADVANCE_XMA_READ, 1, 0, std::ptr::null(), apu), E_INVALIDARG);
        release(acp);
        heap_free(ptr);
        // Unmapping cannot invalidate a slice still in use by a decoder.
        assert_eq!(data, &[0; xma::PACKET_BYTES]);
    }

    #[test]
    fn notifications_require_a_complete_aligned_word() {
        let (ptr, apu) = heap_alloc(7, 16).unwrap();
        {
            let heap = HEAP.read().unwrap();
            heap.notify(apu + 1);
            heap.notify(apu + 4);
            // SAFETY: this test owns all seven bytes and the mapping is stable.
            assert_eq!(unsafe { ptr.cast::<[u8; 7]>().read() }, [0; 7]);
            heap.notify(apu);
            // SAFETY: as above.
            assert_eq!(unsafe { ptr.cast::<[u8; 7]>().read() }, [1, 0, 0, 0, 0, 0, 0]);
        }
        heap_free(ptr);
    }

    #[test]
    fn voice_buffers_reused_after_disable() {
        let pool = Mutex::new(vec![new_buffers(60)]);
        let mut voice = Voice::new(take_buffers(&pool, 60), 0);
        voice.pcm.push_back(7);
        voice.frame.push(8);
        voice.encoded.push(9);
        let pcm = voice.pcm.as_slices().0.as_ptr();
        let frame = voice.frame.as_ptr();
        let encoded = voice.encoded.as_ptr();

        give_buffers(&pool, voice.into_buffers());
        let mut voice = Voice::new(take_buffers(&pool, 60), 0);
        assert!(voice.pcm.is_empty() && voice.frame.is_empty() && voice.encoded.is_empty());
        voice.pcm.push_back(0);
        assert_eq!(voice.pcm.as_slices().0.as_ptr(), pcm);
        assert_eq!(voice.frame.as_ptr(), frame);
        assert_eq!(voice.encoded.as_ptr(), encoded);
    }

    #[test]
    fn ring_blocks_wrap_at_the_ring_size() {
        assert_eq!(advance_block(4, 1, 5), 0);
        assert_eq!(advance_block(31, u32::MAX, 7), 6);

        let mut words = [0; 16];
        let context = Context(words.as_mut_ptr());
        context.set_field(0, 22, 5, 5);
        context.set_field(1, 31, 1, 1);
        context.set_field(9, 0, 5, 31);
        publish(context, 1);
        assert_eq!(context.field(0, 27, 5), 1);
        assert_eq!(context.field(1, 31, 1), 0);
    }

    #[test]
    fn dry_hold_keeps_the_tail_until_refill_or_timeout() {
        let mut words = [0; 16];
        let context = Context(words.as_mut_ptr());
        let mut tuning = Tuning {
            priority: false,
            lead_ms: 60,
            hold: Duration::from_secs(60),
            refill: true,
        };
        let mut voice = Voice::new(new_buffers(60), 0);
        voice.pcm.push_back(23);
        voice.decoder = Some(xma::Decoder::new(1, 48_000));

        assert!(!input_ready(context, &mut voice, &tuning, 0));
        assert!(voice.dry_since.is_some() && !voice.ended);
        assert_eq!(context.field(2, 26, 6), INPUT_INVALID | (1 << 5));
        assert!(input_ready(context, &mut voice, &tuning, 1));
        assert!(voice.dry_since.is_none() && !voice.ended);
        assert_eq!(context.field(2, 26, 6), 0);
        assert_eq!(voice.pcm.len(), 1);
        assert_eq!(voice.pcm.front(), Some(&23));

        tuning.hold = Duration::from_millis(1);
        voice.dry_since = Some(Instant::now() - tuning.hold);
        assert!(!input_ready(context, &mut voice, &tuning, 0));
        assert!(voice.dry_since.is_none() && voice.ended);
        assert_eq!(voice.pcm.len(), 1 + xma::FRAME_SAMPLES / 2);
        tuning.refill = false;
        assert!(!input_ready(context, &mut voice, &tuning, 2));
        tuning.refill = true;
        assert!(input_ready(context, &mut voice, &tuning, 2));
        assert!(!voice.ended);
        assert_eq!(context.field(2, 26, 6), 0);
    }

    #[test]
    fn heap_range_check_rejects_overflow_and_out_of_bounds() {
        assert!(heap_range_fits(16, 8, 8));
        assert!(heap_range_fits(16, 16, 0));
        assert!(!heap_range_fits(16, 8, 9));
        assert!(!heap_range_fits(16, usize::MAX - 7, 16));
    }
}
