//! List calls that only write down their arguments (`LARP_DEFER_LISTS=1`);
//! what they mean is worked out by threads of ours, beside the title's.
//!
//! Why: the title's render workers spend most of their time inside our
//! translation of its list calls. An xperf at a heavy spot (12/07,
//! larp-r4-720p): six recording threads about 55% busy each, 72% of their
//! time inside larp and the driver below it, 28% in the title's own code;
//! the title's submitting thread hands them a phase of work and waits for
//! all of them (66% of its time), so the frame is that loop, while the rest
//! of a 36-thread processor sits idle. On the console such a call writes a
//! few words into the list's memory and the card reads them when the list
//! runs. So it is here now: a call appends its arguments (and copies of what
//! they point at) to a stream of words; threads of ours run the stream, call
//! by call and in order, through the list methods there were before, on a
//! list of ours ([`Recording::back`]) the title never sees. They begin while
//! the title still records (every [`CHUNK`] words are handed over), many
//! lists at a time. A submission waits until its lists are translated
//! (`crate::queue` takes the lists of ours in their place).
//!
//! The design is ReVictory's thin lists (`victory_gpu::list::thin`), made
//! for larp's lists without its line of submissions: the title's submitting
//! thread waits at its submission, and translates the list itself if no
//! thread of ours has begun it.
//!
//! What may be looked at later than before, and why that is all right: all
//! that the console's card looks at when the list runs (descriptor heaps,
//! tables, constants, upload memory, indirect arguments) must stay as it is
//! until the list has run. What D3D12 reads at the call is copied at the
//! call: the arrays and structures passed, and the render target, depth and
//! clear views, whose slots may be written again right after. What the
//! title's thread told us just before the call (a table it filled,
//! `crate::tablefill::noted`; a root view's size, `crate::rootsize`) is
//! taken at the call. A rewrite of a global block's table, once a frame,
//! excludes draws taking snapshots of that table until the rewrite ends
//! ([`drain`]). The rewrite puts a null entry there for a moment.
//!
//! A method not written down here still works: its function reaches the
//! list through `with_state` / `recording_host`, which wait until the stream so
//! far is translated and give it the list of ours ([`for_external`]).
//!
//! `LARP_DEFER_LISTS=auto`: lists are written down, and whether threads of
//! ours or the title's own translate them is tried and chosen while the
//! title runs ([`adapt`]).
//!
//! Size translators against the frame CPU pool and yield to streaming bursts.

use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use crate::draw::{IndexView, VertexView};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::D3D12_VIEWPORT;

/// Words after which a stream is handed to the translating threads (384:
/// the best of 128, 384, 1024 and 4096 at a heavy spot).
const CHUNK: usize = 384;

fn chunk() -> usize {
    CHUNK
}

/// Translating threads with a lock of their own of each table ([`LOCKS`]);
/// more share the last.
const MOST_THREADS: usize = 32;

/// Whether list calls are only written down (`LARP_DEFER_LISTS=1`, with a
/// host device).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("LARP_DEFER_LISTS").ok().map(|v| v.trim().to_ascii_lowercase());
        let auto = asked.as_deref() == Some("auto");
        // Default ON in VODKA (benchmarked +6.8% city FPS, 100% GPU util); opt out via `LARP_DEFER_LISTS=0`/`off`.
        let enabled = match asked.as_deref() {
            Some("0" | "off" | "false" | "no") => false,
            _ => true,
        };
        if !enabled {
            return false;
        }
        // Asked for but no host device yet: said, so a tester does not take a run without it
        // for one with it (jfm1894 on #3863; every caller today comes after the device).
        if crate::host::host().is_none() {
            tracing::warn!(asked = asked.as_deref(), "LARP_DEFER_LISTS asked for before the host device was made: off for this run");
            return false;
        }
        let _ = AUTO.set(auto);
        start();
        true
    })
}

mod adapt;
mod trace;
use trace::RecordingTrace;

/// `LARP_DEFER_LISTS=auto` ([`adapt`]).
static AUTO: OnceLock<bool> = OnceLock::new();
/// Whether threads of ours translate what is handed over now (always with
/// `LARP_DEFER_LISTS=1`; as [`adapt`] decides with `auto`).
static DEFERRING: AtomicBool = AtomicBool::new(true);
static ADAPT: Mutex<Option<adapt::Adapt>> = Mutex::new(None);

fn deferring() -> bool {
    DEFERRING.load(Relaxed)
}

/// A frame the title presented (`crate::host`'s meter): with
/// `LARP_DEFER_LISTS=auto`, tells [`adapt`], which may switch who translates.
pub(crate) fn frame(now: std::time::Instant) {
    if !AUTO.get().copied().unwrap_or(false) {
        return;
    }
    let mut adapt = held(&ADAPT);
    let adapt = adapt.get_or_insert_with(|| {
        tracing::info!("deferred lists (auto): trying threads of ours and the title's own in turn");
        adapt::Adapt::new(now)
    });
    let verdict = adapt.frame(now, crate::draw::drawn());
    DEFERRING.store(adapt.defer(), Relaxed);
    if let Some(v) = verdict {
        tracing::info!(
            ours = v.defer,
            pairs = v.pairs,
            ours_better_in = v.wins,
            score_ours_over_titles = format_args!("{:.3}", v.ratio),
            "deferred lists (auto): {} translate for the next {} s",
            if v.defer { "threads of ours" } else { "the title's threads" },
            adapt::HOLD.as_secs(),
        );
    }
}

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Calls COM `IUnknown::AddRef` (vtable slot 1) on a non-null object pointer.
///
/// # Safety
/// `ptr` must be null or point to a live COM `Object` whose vtable slot 1 is `AddRef`.
#[inline]
unsafe fn com_add_ref(ptr: This) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: every console/host COM object starts with a vtable pointer whose
    // slot 1 is `extern "system" fn(This) -> u32` (`AddRef`).
    let vtable = unsafe { (*ptr).table() };
    let add_ref: extern "system" fn(This) -> u32 = unsafe { std::mem::transmute(*vtable.add(1)) };
    add_ref(ptr);
}

/// Calls COM `IUnknown::Release` (vtable slot 2) on a non-null object pointer.
///
/// # Safety
/// `ptr` must match a prior [`com_add_ref`] call on a live COM `Object`.
#[inline]
unsafe fn com_release(ptr: This) {
    if ptr.is_null() {
        return;
    }
    let vtable = unsafe { (*ptr).table() };
    let release: extern "system" fn(This) -> u32 = unsafe { std::mem::transmute(*vtable.add(2)) };
    release(ptr);
}

fn release_refs(refs: Vec<usize>) {
    for ptr in refs {
        // SAFETY: every entry came from `Front::retain`, which called `com_add_ref`.
        unsafe { com_release(ptr as This) };
    }
}

/// What a title list keeps: the recording being written and its words not
/// handed over yet.
#[derive(Default)]
pub(super) struct Front {
    recording: Option<Arc<Recording>>,
    words: Vec<u64>,
    /// COM objects (`Pipeline`, `Resource`, `Heap`, `Signature`, ...) referenced
    /// by `words` that have been `AddRef`d on the title thread and will move
    /// into [`Recording`]'s `inner.refs` at [`Self::hand_over`].
    refs: Vec<usize>,
    /// Last object retained for this recording (avoids redundant atomics on
    /// repeated binds of the same PSO/heap).
    last_ref: usize,
    closed: bool,
    submitted: bool,
    /// Blocks [`allocate_upload`] handed out while nothing was recorded (the
    /// list closed): kept until the next reset, as without the deferral.
    unrecorded: Vec<Vec<u8>>,
}

impl Drop for Front {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Front {
    /// Pins a COM object pointer (`Pipeline`, `Resource`, `Heap`, `Signature`, ...)
    /// until this recording finishes translating or drops, preventing UAF on
    /// `larp-list-*` translator threads if the title frees the object early.
    #[inline]
    fn retain(&mut self, ptr: This) {
        if self.closed || self.recording.is_none() || ptr.is_null() {
            return;
        }
        let addr = ptr as usize;
        if addr == self.last_ref {
            return;
        }
        // SAFETY: title is actively passing this COM pointer into a list call.
        unsafe { com_add_ref(ptr) };
        self.refs.push(addr);
        self.last_ref = addr;
    }

    /// Lets go of the recording there is: one never submitted is not run
    /// any further (its calls are passed over).
    fn leave(&mut self) {
        if let Some(recording) = self.recording.take()
            && !self.submitted
        {
            recording.abandoned.store(true, Release);
        }
        // Only this unfinished chunk is still ours. Handed-off chunks move
        // out of self.words and their uploads belong to the translator.
        for (op, args) in commands(&self.words) {
            if op == UPLOAD {
                // SAFETY: allocate_upload records each owned box exactly once.
                unsafe { drop(Box::from_raw(args[0] as *mut Upload)) };
            }
        }
        self.words.clear();
        self.last_ref = 0;
        let refs = std::mem::take(&mut self.refs);
        if !refs.is_empty() {
            release_refs(refs);
        }
    }

    /// Begins a recording, with `pipeline` bound.
    pub(super) fn begin(&mut self, kind: u32, pipeline: This) {
        self.leave();
        if self.words.capacity() == 0 {
            self.words = take_word_buf();
        }
        let recording = Arc::new(Recording::new(kind));
        self.recording = Some(recording);
        self.unrecorded.clear();
        self.closed = false;
        self.submitted = false;
        self.retain(pipeline);
        self.put(RESET, &[pipeline as u64]);
    }

    #[inline]
    fn put(&mut self, op: u64, args: &[u64]) {
        if self.closed || self.recording.is_none() {
            return;
        }
        self.words.push(op | (args.len() as u64) << 16);
        self.words.extend_from_slice(args);
        if self.words.len() >= chunk() {
            self.hand_over();
        }
    }

    /// [`Self::put`] of some words and then the bytes of some things.
    fn put_with(&mut self, op: u64, args: &[u64], blobs: &[&[u8]]) {
        if self.closed || self.recording.is_none() {
            return;
        }
        let at = self.words.len();
        self.words.push(0);
        self.words.extend_from_slice(args);
        for blob in blobs {
            let from = self.words.len();
            self.words.resize(from + blob.len().div_ceil(8), 0);
            // SAFETY: the words just made hold the bytes; plain data.
            unsafe {
                std::ptr::copy_nonoverlapping(blob.as_ptr(), self.words.as_mut_ptr().add(from).cast(), blob.len())
            };
        }
        let len = (self.words.len() - at - 1) as u64;
        self.words[at] = op | len << 16;
        if self.words.len() >= chunk() {
            self.hand_over();
        }
    }

    fn hand_over(&mut self) {
        let Some(recording) = &self.recording else { return };
        if self.words.is_empty() {
            return;
        }
        // Closed fronts will not record again until `begin()`; leave them empty
        // instead of holding a warm 5 KiB chunk buffer idle on every closed list.
        let words = if self.closed {
            std::mem::take(&mut self.words)
        } else {
            std::mem::replace(&mut self.words, take_word_buf())
        };
        let word_count = words.len() as u64;
        let refs = std::mem::take(&mut self.refs);
        let schedule = {
            let mut inner = held(&recording.inner);
            inner.chunks.push(words);
            inner.advance_by(&recording.handed_words, word_count);
            inner.advance(&recording.handed);
            if !refs.is_empty() {
                inner.refs.extend(refs);
            }
            let newly_scheduled = !std::mem::replace(&mut inner.scheduled, true);
            if newly_scheduled && let Some(t) = inner.trace_mut() {
                t.queued = Some(std::time::Instant::now());
            }
            newly_scheduled
        };
        if !schedule {
            // A thread (of ours, or the title's) is on it and takes this
            // chunk too, in order.
            return;
        }
        // Not deferring: translated here, at once, as without the deferral
        // ([`adapt`]). Not while this thread rewrites a global table: the
        // translation would wait for the rewrite it is inside.
        if translate_inline(deferring(), REWRITING.get(), stream_pressure) {
            recording.clone().run_guarded();
            return;
        }
        let wake = {
            let mut ready = held(&READY);
            if recording.required.load(Acquire) {
                ready.queue.push_front(recording.clone());
            } else {
                ready.queue.push_back(recording.clone());
            }
            ready.idle != 0
        };
        if wake {
            WORK.notify_one();
        }
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.put(CLOSE, &[]);
        self.closed = true;
        self.hand_over();
    }
}

/// Streams' memory to use again.
static WORDS: Mutex<Pool> = Mutex::new(Pool::new());

/// The most bytes of streams [`WORDS`] keeps: a stream is usually made with
/// `chunk() + 256` words (5 KiB), so 1,024 of them are 5 MiB. Without a
/// ceiling in bytes, 1,024 streams grown to `16 * CHUNK` words would be kept
/// for good (48 MiB).
const POOL_BYTES: usize = 8 << 20;

/// Streams kept to use again, at most 1,024 and [`POOL_BYTES`].
struct Pool {
    streams: Vec<Vec<u64>>,
    bytes: usize,
}

impl Pool {
    const fn new() -> Self {
        Pool { streams: Vec::new(), bytes: 0 }
    }

    fn take(&mut self) -> Option<Vec<u64>> {
        let s = self.streams.pop()?;
        self.bytes -= s.capacity() * 8;
        Some(s)
    }

    /// Move a stream into the pool only if it fits.
    fn keep(&mut self, s: &mut Vec<u64>) {
        let bytes = s.capacity() * 8;
        if self.streams.len() < 1024 && s.capacity() <= 16 * CHUNK && self.bytes + bytes <= POOL_BYTES {
            s.clear();
            self.bytes += bytes;
            self.streams.push(std::mem::take(s));
        }
    }
}

/// Thread-local word-buffer cache so recording & translator threads recycle
/// 384-word chunks without hitting the global `WORDS` mutex on every hand-over.
const TLS_WORDS_MAX: usize = 8;
const TLS_WORDS_BATCH: usize = 4;

thread_local! {
    static TLS_WORDS: std::cell::RefCell<Vec<Vec<u64>>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn take_word_buf() -> Vec<u64> {
    if let Ok(Some(buf)) = TLS_WORDS.try_with(|c| c.borrow_mut().pop()) {
        return buf;
    }
    let mut pulled = [const { None }; TLS_WORDS_BATCH];
    let mut n = 0;
    {
        let mut pool = held(&WORDS);
        while n < TLS_WORDS_BATCH {
            if let Some(s) = pool.take() {
                pulled[n] = Some(s);
                n += 1;
            } else {
                break;
            }
        }
    }
    if n == 0 {
        return Vec::with_capacity(chunk() + 256);
    }
    let first = pulled[0].take().unwrap();
    if n > 1 {
        let _ = TLS_WORDS.try_with(|c| {
            let mut local = c.borrow_mut();
            for slot in &mut pulled[1..n] {
                if let Some(s) = slot.take() {
                    local.push(s);
                }
            }
        });
    }
    first
}

fn give_back(streams: Vec<Vec<u64>>) {
    give_back_to(streams, &WORDS);
}

fn give_back_to(streams: Vec<Vec<u64>>, pool: &Mutex<Pool>) {
    if streams.is_empty() {
        return;
    }
    let mut streams = streams.into_iter();
    let kept_local = TLS_WORDS.try_with(|c| {
        let mut local = c.borrow_mut();
        while local.len() < TLS_WORDS_MAX {
            let Some(mut s) = streams.next() else { break };
            if s.capacity() <= 16 * CHUNK {
                s.clear();
                local.push(s);
            }
        }
    });
    if kept_local.is_ok() && streams.len() != 0 {
        let mut words = held(pool);
        // Leave rejected buffers in the iterator to be freed after unlocking.
        for s in streams.as_mut_slice() {
            words.keep(s);
        }
    }
}

/// Ready queue plus sleeping-worker count under one mutex so `hand_over()` and
/// `promote_pending()` skip `WakeConditionVariable` when every worker is busy
/// without any lost-wakeup window.
struct ReadyQueue {
    queue: VecDeque<Arc<Recording>>,
    idle: usize,
}

impl ReadyQueue {
    const fn new() -> Self {
        Self { queue: VecDeque::new(), idle: 0 }
    }
}

/// Recordings with words to translate, waiting for a thread.
static READY: Mutex<ReadyQueue> = Mutex::new(ReadyQueue::new());
static WORK: Condvar = Condvar::new();

// Ordinary hand-offs stay FIFO. When a blocking submission is waiting, a worker
// draining a non-required background list yields at the very next chunk boundary
// (1 chunk) so required work never waits behind multi-chunk future-frame lists.
const WORKER_QUANTUM: usize = 1;
static SUBMITTING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn default_on_flag(asked: Option<&str>) -> bool {
    !asked.map(str::trim).is_some_and(|v| {
        v == "0"
            || v.eq_ignore_ascii_case("off")
            || v.eq_ignore_ascii_case("false")
            || v.eq_ignore_ascii_case("no")
    })
}

fn opt_in_flag(asked: Option<&str>) -> bool {
    asked.map(str::trim).is_some_and(|v| {
        v == "1"
            || v.eq_ignore_ascii_case("on")
            || v.eq_ignore_ascii_case("true")
            || v.eq_ignore_ascii_case("yes")
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Pressure {
    Calm = 0,
    Active = 1,
    Critical = 2,
}

fn can_shed(logical: usize, physical: usize, background: usize) -> bool {
    background == 0 && (logical <= 12 || (1..=6).contains(&physical))
}

fn translate_inline(defer: bool, rewriting: bool, pressure: impl FnOnce() -> Pressure) -> bool {
    !rewriting && (!defer || pressure() == Pressure::Critical)
}

#[derive(Default)]
#[repr(align(64))]
struct StreamPressure {
    // Oldest queue timestamp in ms, urgent flag and depth (saturated at 16).
    reads: AtomicU64,
    detiles: AtomicUsize,
    // Low two bits are Pressure. Upper bits hold the step-down deadline.
    state: AtomicU64,
}

#[cfg(not(test))]
fn stream() -> &'static StreamPressure {
    static STREAM: StreamPressure = StreamPressure {
        reads: AtomicU64::new(0),
        detiles: AtomicUsize::new(0),
        state: AtomicU64::new(0),
    };
    &STREAM
}

// Queue tests run concurrently. Keep each producer's pressure local to its
// test and carry the same counter to any consumer that drops its marker.
#[cfg(test)]
fn stream() -> Arc<StreamPressure> {
    thread_local! {
        static STREAM: Arc<StreamPressure> = Arc::default();
    }
    STREAM.with(Arc::clone)
}

// Opt-in (default off): VIrage A/B on 6C/12T + 8 GB VRAM measured inline
// shedding + worker capping retaining ~400 MB extra RT/Bind VRAM and costing
// 3-4% city FPS, while default off delivers +7.15% fast-drive FPS and -41%
// severe hitches from the rest of the #1896 fixes.
fn stream_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| opt_in_flag(std::env::var("LARP_THIN_STREAM_YIELD").ok().as_deref()))
}

fn stream_ms(at: std::time::Instant) -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    at.saturating_duration_since(*START.get_or_init(|| at)).as_millis() as u64
}

impl StreamPressure {
    fn publish(&self, waiting: usize, oldest: u64, urgent: bool) {
        let reads = if waiting == 0 { 0 } else {
            (oldest << 6) | (u64::from(urgent) << 5) | waiting.min(16) as u64
        };
        self.reads.store(reads, Release);
    }

    // Re-evaluate on reads as well as writes: a staging stall ages even when
    // no worker is running, and an empty queue has no later event to clear it.
    fn sample(&self, now: u64, enabled: bool, shed: bool) -> Pressure {
        if !enabled || !shed {
            return Pressure::Calm;
        }
        let mut old = self.state.load(Acquire);
        loop {
            let reads = self.reads.load(Acquire);
            let waiting = reads & 31;
            let urgent = reads & 32 != 0;
            let age = if waiting != 0 { now.saturating_sub(reads >> 6) } else { 0 };
            let detiles = self.detiles.load(Acquire);
            let critical = age >= 40 || waiting >= 16 || urgent && age >= 15 || detiles >= 24;
            let active = waiting >= 4 || age >= 12 || detiles >= 8;
            let quiet = waiting < 2 && age < 8 && detiles < 4;
            let deadline = old >> 2;
            let (level, until) = if critical {
                (Pressure::Critical, 0)
            } else if old & 3 == 2 && (age >= 15 || waiting >= 4 || detiles >= 4) {
                (Pressure::Critical, 0)
            } else if old & 3 == 2 && (deadline == 0 || now < deadline) {
                (Pressure::Critical, if deadline == 0 { now + 200 } else { deadline })
            } else if active || old != 0 && !quiet {
                (Pressure::Active, 0)
            } else if old != 0 {
                let end = match (old & 3, deadline) {
                    (2, t) => t + 150,
                    (_, 0) => now + 150,
                    (_, t) => t,
                };
                if now < end { (Pressure::Active, end) } else { (Pressure::Calm, 0) }
            } else {
                (Pressure::Calm, 0)
            };
            let new = (until << 2) | level as u64;
            if new == old {
                return level;
            }
            match self.state.compare_exchange_weak(old, new, AcqRel, Acquire) {
                Ok(_) => return level,
                Err(actual) => old = actual,
            }
        }
    }

    #[inline]
    fn pressure(&self) -> Pressure {
        if self.state.load(Acquire) == 0 && self.reads.load(Acquire) == 0 && self.detiles.load(Acquire) < 8 {
            return Pressure::Calm;
        }
        // Gate all three consumers together: admission, chunk yields and
        // boost limits. Check the placement hint even if it arrived late.
        let (physical, background) = TOPOLOGY.get().copied().unwrap_or_default();
        let shed = can_shed(frame_threads(), physical, background);
        self.sample(stream_ms(std::time::Instant::now()), stream_enabled(), shed)
    }
}

#[inline]
fn stream_pressure() -> Pressure {
    stream().pressure()
}

/// Called with the DirectStorage scheduler locked. Never acquire READY or
/// initialize the device here. Keep the timestamp so queue age keeps advancing.
/// Returns the same feature switch for the reader's urgent boost.
pub fn update_dstorage_pressure(waiting: usize, oldest: Option<std::time::Instant>, urgent: bool) -> bool {
    let enabled = stream_enabled();
    if enabled {
        let bus = stream();
        bus.publish(waiting, oldest.map_or(0, stream_ms), urgent);
        bus.pressure();
    }
    enabled
}

/// A zero-sized queue entry marker. Dequeue and queue destruction both
/// release the count. Failed or inline submissions never acquire it.
pub(crate) struct DetileQueued {
    #[cfg(test)]
    bus: Arc<StreamPressure>,
}

impl DetileQueued {
    pub(crate) fn new() -> Self {
        let bus = stream();
        if stream_enabled() && matches!(bus.detiles.fetch_add(1, AcqRel), 0 | 3 | 7 | 23) {
            bus.pressure();
        }
        Self {
            #[cfg(test)]
            bus,
        }
    }
}

impl Drop for DetileQueued {
    fn drop(&mut self) {
        #[cfg(test)]
        let bus = &self.bus;
        #[cfg(not(test))]
        let bus = stream();
        if stream_enabled() && matches!(bus.detiles.fetch_sub(1, AcqRel), 1 | 4 | 8 | 24) {
            bus.pressure();
        }
    }
}

fn early_priority() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        default_on_flag(std::env::var("LARP_THIN_EARLY_PRIORITY").ok().as_deref())
    })
}

struct Submission;

impl Submission {
    fn begin() -> Self {
        SUBMITTING.fetch_add(1, AcqRel);
        Self
    }
}

impl Drop for Submission {
    fn drop(&mut self) {
        SUBMITTING.fetch_sub(1, Release);
    }
}

// Copy and compute signals can unblock another queue. Preserve FIFO ties
// (and FIFO within each class when the size heuristic is disabled).
fn work_key(r: &Recording, by_size: bool) -> (bool, u64) {
    (r.kind != 0, if by_size { r.remaining_work() } else { 0 })
}

fn take_required(ready: &mut VecDeque<Arc<Recording>>, by_size: bool) -> Option<Arc<Recording>> {
    let (index, _) = ready.iter().enumerate()
        .filter(|(_, r)| r.required.load(Acquire))
        .min_by_key(|(_, r)| std::cmp::Reverse(work_key(r, by_size)))?;
    ready.remove(index)
}

fn take_ready(ready: &mut VecDeque<Arc<Recording>>, submitting: bool, by_size: bool) -> Option<Arc<Recording>> {
    if submitting && let Some(required) = take_required(ready, by_size) {
        return Some(required);
    }
    ready.pop_front()
}

// Called with the current recording's inner lock, before taking its next
// chunk. The old owner stops translating it here. The new owner will see
// scheduled=true, the published back list and the remaining chunks in order.
fn handoff(
    ready: &mut VecDeque<Arc<Recording>>,
    current: &Arc<Recording>,
    by_size: bool,
) -> Option<Arc<Recording>> {
    if current.required.load(Acquire) || current.waiters.load(Acquire) != 0 {
        return None;
    }
    let next = take_required(ready, by_size)?;
    ready.push_back(current.clone());
    Some(next)
}

/// Translator priority policy (`LARP_THIN_PRIORITY`):
/// - `Demand` (default / `demand` / `auto`): steady-state `NORMAL` (0) so idle or
///   background list translation never preempts title job/recording threads on busy
///   6C/8C CPUs (#2091), with instant priority inheritance to `ABOVE_NORMAL` (+1)
///   only while translating a `required` recording for a blocked submission (or a
///   recording a waiter is actively blocked on).
/// - `Normal` (`0` / `normal` / `off`): strictly `NORMAL` (0) at all times.
/// - `NormalUnthrottled` (`normal-unthrottled`): normal priority with the default power request.
/// - `AboveNormal` (`1` / `on` / `above` / `always`): `ABOVE_NORMAL` (+1) for all chunks within the streaming cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PriorityMode {
    Normal,
    NormalUnthrottled,
    Demand,
    AboveNormal,
}

impl PriorityMode {
    fn parse(asked: Option<&str>) -> Self {
        match asked.map(str::trim) {
            Some("0" | "normal" | "off" | "NORMAL" | "OFF") => Self::Normal,
            Some(
                "1" | "on" | "true" | "above" | "above_normal" | "always" | "ON" | "TRUE" | "ABOVE" | "ABOVE_NORMAL"
                | "ALWAYS",
            ) => Self::AboveNormal,
            Some(s) if s.eq_ignore_ascii_case("normal-unthrottled") => Self::NormalUnthrottled,
            _ => Self::Demand,
        }
    }

    fn disable_throttling(self) -> bool {
        self != Self::Normal
    }

    fn peak_priority(self) -> i32 {
        match self {
            Self::Normal | Self::NormalUnthrottled => 0,
            Self::Demand | Self::AboveNormal => 1,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::NormalUnthrottled => "normal-unthrottled",
            Self::Demand => "demand_above_normal",
            Self::AboveNormal => "above_normal",
        }
    }
}

fn priority_mode() -> PriorityMode {
    static MODE: OnceLock<PriorityMode> = OnceLock::new();
    *MODE.get_or_init(|| PriorityMode::parse(std::env::var("LARP_THIN_PRIORITY").ok().as_deref()))
}

#[inline]
pub(crate) fn pack_owner(slot: usize, epoch: u64) -> u64 {
    if slot >= 255 { return 0; }
    ((slot as u64) + 1) | (epoch << 8)
}

#[inline]
pub(crate) fn unpack_owner(packed: u64) -> Option<(usize, u64)> {
    let tag = (packed & 0xff) as usize;
    if tag == 0 {
        return None;
    }
    Some((tag - 1, packed >> 8))
}

#[cfg(windows)]
fn duplicate_current_thread_handle() -> usize {
    use windows_sys::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, THREAD_SET_INFORMATION};
    let mut handle: HANDLE = std::ptr::null_mut();
    // SAFETY: pseudo-handles refer to the current process/thread. The slot
    // owns the duplicate until the worker registration drops.
    let ok = unsafe {
        let proc = GetCurrentProcess();
        DuplicateHandle(
            proc,
            GetCurrentThread(),
            proc,
            &raw mut handle,
            THREAD_SET_INFORMATION,
            0,
            0,
        )
    };
    if ok != 0 {
        return handle as usize;
    }
    let ok = unsafe {
        let proc = GetCurrentProcess();
        DuplicateHandle(proc, GetCurrentThread(), proc, &raw mut handle, 0, 0, DUPLICATE_SAME_ACCESS)
    };
    if ok != 0 { handle as usize } else { 0 }
}

#[cfg(not(windows))]
fn duplicate_current_thread_handle() -> usize {
    0
}

#[cfg(windows)]
fn set_thread_priority_os(handle: usize, is_self: bool, above_normal: bool) -> bool {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_NORMAL,
    };
    let target: HANDLE = if handle != 0 {
        handle as HANDLE
    } else if is_self {
        // SAFETY: pseudo-handle used synchronously on the calling thread.
        unsafe { GetCurrentThread() }
    } else {
        return false;
    };
    let level = if above_normal { THREAD_PRIORITY_ABOVE_NORMAL } else { THREAD_PRIORITY_NORMAL };
    // SAFETY: `target` is either this thread's pseudo-handle or a live worker handle.
    unsafe { SetThreadPriority(target, level) != 0 }
}

#[cfg(not(windows))]
fn set_thread_priority_os(_handle: usize, _is_self: bool, _above_normal: bool) -> bool {
    false
}

pub(crate) struct WorkerRegistration<'a>(&'a WorkerSlot);

impl Drop for WorkerRegistration<'_> {
    fn drop(&mut self) {
        // Serialize removal with external SetThreadPriority calls. No stale
        // waiter can reach a closed (possibly recycled) handle.
        let handle = std::mem::take(&mut held(&self.0.ctrl).handle);
        #[cfg(windows)]
        if handle != 0 {
            // SAFETY: this is the unique duplicate removed from the slot.
            unsafe { windows_sys::Win32::Foundation::CloseHandle(handle as _) };
        }
    }
}

struct WorkerCtrl {
    handle: usize,
    boosted: bool,
}

/// Per-worker priority-inheritance slot.
///
/// `epoch` is even while the worker is between recordings and odd while it is
/// translating one. External callers (`submitted()`, `Recording::wait()`) can
/// safely raise a preempted worker mid-chunk by matching its active odd `epoch`,
/// using Dekker `SeqCst` ordering so a finishing worker cannot miss the boost.
#[repr(align(64))]
pub(crate) struct WorkerSlot {
    epoch: AtomicU64,
    boosted: AtomicBool,
    ctrl: Mutex<WorkerCtrl>,
}

impl WorkerSlot {
    pub(crate) const fn new() -> Self {
        Self {
            epoch: AtomicU64::new(0),
            boosted: AtomicBool::new(false),
            ctrl: Mutex::new(WorkerCtrl { handle: 0, boosted: false }),
        }
    }

    pub(crate) fn register_current_thread(&self) -> WorkerRegistration<'_> {
        let mut ctrl = held(&self.ctrl);
        debug_assert_eq!(ctrl.handle, 0);
        ctrl.handle = duplicate_current_thread_handle();
        WorkerRegistration(self)
    }

    #[inline]
    pub(crate) fn is_boosted(&self) -> bool {
        // After end_recording(), even the gate before dropping READY must
        // participate in the booster's SeqCst ordering.
        self.boosted.load(SeqCst)
    }

    // A requested compile starts at NORMAL. An earlier waiter may already
    // have raised it while the worker was leaving the queue lock.
    pub(crate) fn if_unboosted(&self, run: impl FnOnce()) {
        let ctrl = held(&self.ctrl);
        if !ctrl.boosted {
            run();
        }
    }

    pub(crate) fn begin_recording(&self) -> u64 {
        self.epoch.fetch_add(1, SeqCst) + 1
    }

    pub(crate) fn end_recording(&self) {
        self.epoch.fetch_add(1, SeqCst);
    }

    fn boost_if_epoch(&self, ep: u64, is_self: bool, blocked: bool) -> bool {
        self.boost_if_epoch_with(ep, is_self, |handle, own, above| {
            let limit = boost_limit(stream_pressure(), blocked);
            reserve_boost(&BOOSTED_WORKERS, limit, || set_thread_priority_os(handle, own, above))
        })
    }

    pub(crate) fn boost_if_epoch_with(
        &self,
        ep: u64,
        is_self: bool,
        set_prio: impl FnOnce(usize, bool, bool) -> bool,
    ) -> bool {
        if ep & 1 == 0 || self.epoch.load(Acquire) != ep || self.boosted.load(Acquire) {
            return false;
        }
        let mut ctrl = held(&self.ctrl);
        if ctrl.boosted || self.epoch.load(SeqCst) != ep {
            return false;
        }
        // Publish `boosted` before re-checking `epoch` (Dekker ordering): if
        // the worker finishes `ep` after this point, its subsequent `ensure_normal`
        // observes the boost and attempts to restore NORMAL once this lock drops.
        self.boosted.store(true, SeqCst);
        if self.epoch.load(SeqCst) != ep {
            self.boosted.store(false, Release);
            return false;
        }
        if set_prio(ctrl.handle, is_self, true) {
            ctrl.boosted = true;
            true
        } else {
            self.boosted.store(false, Release);
            false
        }
    }

    fn ensure_normal(&self) -> bool {
        self.ensure_normal_with(|handle, own, above| {
            if !set_thread_priority_os(handle, own, above) {
                return false;
            }
            BOOSTED_WORKERS.fetch_sub(1, AcqRel);
            true
        })
    }

    fn demote_excess(&self, count: &AtomicUsize, limit: usize, set_prio: impl FnMut(usize, bool, bool) -> bool) {
        // Claim the reduction before entering the OS. A failed restore still
        // owns its boost, including when both handle attempts failed.
        if claim_excess(count, limit) && !self.ensure_normal_with(set_prio) {
            count.fetch_add(1, AcqRel);
        }
    }

    pub(crate) fn ensure_normal_with(&self, mut set_prio: impl FnMut(usize, bool, bool) -> bool) -> bool {
        if !self.is_boosted() {
            return false;
        }
        let mut ctrl = held(&self.ctrl);
        if !ctrl.boosted {
            self.boosted.store(false, Release);
            return false;
        }
        // Only this worker restores its own priority. A zero handle selects
        // GetCurrentThread, also used directly when duplication failed.
        let restored =
            set_prio(ctrl.handle, true, false) || (ctrl.handle != 0 && set_prio(0, true, false));
        if !restored {
            // Keep the boost recorded for a later work cycle. The idle path
            // must still park even if the OS keeps rejecting both handles.
            drop(ctrl);
            static WARNED: std::sync::Once = std::sync::Once::new();
            WARNED.call_once(|| {
                tracing::warn!("could not restore worker priority")
            });
            return false;
        }
        ctrl.boosted = false;
        self.boosted.store(false, Release);
        true
    }
}

static WORKER_SLOTS: [WorkerSlot; MOST_THREADS] = [const { WorkerSlot::new() }; MOST_THREADS];

struct OwnerGuard<'a> {
    owner: &'a AtomicU64,
    worker: &'a WorkerSlot,
    token: u64,
}

impl Drop for OwnerGuard<'_> {
    fn drop(&mut self) {
        // Handoff or rescheduling can publish a successor before we unwind.
        let _ = self.owner.compare_exchange(self.token, 0, Release, Relaxed);
        self.worker.end_recording();
    }
}

static BOOSTED_WORKERS: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);

fn claim_excess(count: &AtomicUsize, limit: usize) -> bool {
    count.fetch_update(AcqRel, Acquire, |n| (n > limit).then(|| n - 1)).is_ok()
}

// One admission spans any number of handoffs. A pressure yield returns
// the admission under READY so the next worker sees the reduced count.
struct ActiveWorker {
    slot: usize,
    counted: bool,
}

impl ActiveWorker {
    fn admit(slot: usize) -> Self {
        ACTIVE_WORKERS.fetch_add(1, AcqRel);
        Self { slot, counted: true }
    }

    fn yield_excess(&mut self, limit: usize) -> bool {
        if self.counted && claim_excess(&ACTIVE_WORKERS, limit) {
            self.counted = false;
            return true;
        }
        false
    }
}

impl Drop for ActiveWorker {
    fn drop(&mut self) {
        if self.counted {
            ACTIVE_WORKERS.fetch_sub(1, Release);
        }
    }
}

fn background_limit(n: usize, pressure: Pressure) -> usize {
    if pressure == Pressure::Calm { n } else { (n / 2).clamp(1, 3) }
}

fn boost_cap(logical: usize, n: usize, pressure: Pressure) -> usize {
    if pressure == Pressure::Calm { n } else {
        (logical / 2).saturating_sub(1).clamp(1, n)
    }
}

fn frame_threads() -> usize {
    static LOGICAL: OnceLock<usize> = OnceLock::new();
    *LOGICAL.get_or_init(crate::host::effective_frame_threads)
}

fn boost_limit(pressure: Pressure, blocked: bool) -> usize {
    if pressure == Pressure::Calm {
        return threads();
    }
    let logical = frame_threads();
    // Reserve one donation for the list the submitter actually sleeps on.
    boost_cap(logical, threads(), pressure) - usize::from(!blocked)
}

fn reserve_boost(count: &AtomicUsize, limit: usize, apply: impl FnOnce() -> bool) -> bool {
    if count.fetch_update(AcqRel, Acquire, |n| (n < limit).then_some(n + 1)).is_err() {
        return false;
    }
    if apply() {
        return true;
    }
    count.fetch_sub(1, AcqRel);
    false
}

fn should_demote(required: bool, waiting: bool) -> bool {
    !required && !waiting
}

fn boost_owner(rec: &Recording, blocked: bool) {
    if priority_mode().peak_priority() == 0 {
        return;
    }
    let packed = rec.owner.load(Acquire);
    if let Some((slot, ep)) = unpack_owner(packed) {
        WORKER_SLOTS[slot].boost_if_epoch(ep, false, blocked);
    }
}

fn wake_workers(wake_count: usize) {
    if wake_count > 1 {
        WORK.notify_all();
    } else if wake_count == 1 {
        WORK.notify_one();
    }
}

/// Optional per-submission wall times. Worker activity can overlap every
/// interval. This cannot by itself attribute time to the GPU or driver.
fn trace_us() -> u64 {
    static US: OnceLock<u64> = OnceLock::new();
    *US.get_or_init(|| {
        std::env::var("LARP_THIN_TRACE_MS")
            .ok()
            .and_then(|raw| raw.trim().parse::<u64>().ok())
            .unwrap_or(0)
            .saturating_mul(1_000)
    })
}


/// Maximum cached back-lists per host list type (`[0]` direct, `[1]` compute):
/// `BACKS_MOST * 2 <= 96` total (NOT Whiskey's 512) so idle lists never hoard
/// `Pool::Bind` / allocator VRAM.
const BACKS_MOST: usize = 48;

/// Idle lists are pooled by host command list type, direct in `[0]`
/// and compute in `[1]`.
static BACKS: [Mutex<Vec<usize>>; 2] = [Mutex::new(Vec::new()), Mutex::new(Vec::new())];

/// A title list's calls, handed over in chunks, and the list of ours they
/// are made on.
pub(crate) struct Recording {
    kind: u32,
    inner: Mutex<Inner>,
    /// Translated to its end.
    done: AtomicBool,
    /// Set before submission closes this recording. A reset gets a fresh one.
    required: AtomicBool,
    /// Number of threads currently waiting on [`Self::moved`]; avoids calling
    /// `Condvar::notify_all()` on every chunk when no submitter is waiting.
    waiters: std::sync::atomic::AtomicU32,
    /// Mirror of `inner.back` for lock-free reads once created.
    back_ptr: std::sync::atomic::AtomicUsize,
    /// Told when chunks are translated and when it is done.
    moved: Condvar,
    abandoned: AtomicBool,
    /// Chunks handed over, and translated.
    handed: AtomicU64,
    translated: AtomicU64,
    /// Command words handed over, and translated (finer-grained LPT estimate).
    handed_words: AtomicU64,
    translated_words: AtomicU64,
    /// Packed `(slot + 1) | (epoch << 8)` of the worker currently translating
    /// this recording (0 when none), for instant priority inheritance.
    owner: AtomicU64,
}

#[derive(Default)]
struct Inner {
    trace: Option<Arc<RecordingTrace>>,
    /// Keep translated chunks in front of the pending ones. Commands can
    /// name places in their buffers until CLOSE.
    chunks: Vec<Vec<u64>>,
    finished: usize,
    /// COM objects (`This`) pinned via `AddRef` for the duration of this
    /// recording; released after `CLOSE` finishes translating or on `Drop`.
    refs: Vec<usize>,
    /// It is among [`READY`] or being translated.
    scheduled: bool,
    /// The list of ours (0: none yet).
    back: usize,
    /// External calls need intermediate progress. Submitters only need CLOSE.
    /// Registered and checked under the same lock as the translated count.
    progress_waiters: usize,
    /// That list was closed by the stream.
    closed: bool,
}

impl Inner {
    // Only a completed recording can have a reader. Keep its snapshot stable
    // even if a stream unexpectedly has more work after CLOSE.
    fn trace_mut(&mut self) -> Option<&mut RecordingTrace> {
        self.trace.as_mut().map(Arc::make_mut)
    }

    fn needs_wake(&self, closed: bool, waiters: &std::sync::atomic::AtomicU32) -> bool {
        self.progress_waiters != 0 || (closed && waiters.load(Acquire) != 0)
    }

    /// Only advance these counters under the recording lock. With writers
    /// serialized, a release store publishes the new count to waiters.
    fn advance(&mut self, count: &AtomicU64) {
        self.advance_by(count, 1);
    }

    fn advance_by(&mut self, count: &AtomicU64, delta: u64) {
        count.store(count.load(Relaxed).wrapping_add(delta), Release);
    }

    fn has_pending(&self) -> bool {
        self.finished < self.chunks.len()
    }

    /// The one scheduled translator takes a chunk out while the front can
    /// append more. Moving the Vec leaves the command words at the same address.
    fn next_chunk(&mut self) -> Option<Vec<u64>> {
        self.chunks.get_mut(self.finished).map(std::mem::take)
    }

    fn finish_chunk(&mut self, words: Vec<u64>) {
        debug_assert!(self.chunks[self.finished].is_empty());
        self.chunks[self.finished] = words;
        self.finished += 1;
    }

    fn take_finished(&mut self) -> Vec<Vec<u64>> {
        let mut chunks = std::mem::take(&mut self.chunks);
        let finished = std::mem::take(&mut self.finished);
        // CLOSE normally ends the stream. Leave any later chunks queued.
        if finished < chunks.len() {
            self.chunks = chunks.split_off(finished);
        }
        chunks
    }

    fn take_all(&mut self) -> Vec<Vec<u64>> {
        let mut chunks = std::mem::take(&mut self.chunks);
        let finished = std::mem::take(&mut self.finished);
        if finished < chunks.len() {
            // As before, return pending buffers before translated ones. A
            // panicking translator has already dropped its in-flight buffer.
            chunks.rotate_left(finished);
            if chunks[0].is_empty() {
                chunks.remove(0);
            }
        }
        chunks
    }
}

impl Recording {
    fn new(kind: u32) -> Self {
        Recording {
            kind,
            inner: Mutex::new(Inner {
                trace: (trace_us() != 0).then(Arc::<RecordingTrace>::default),
                ..Inner::default()
            }),
            done: AtomicBool::new(false),
            required: AtomicBool::new(false),
            waiters: std::sync::atomic::AtomicU32::new(0),
            back_ptr: std::sync::atomic::AtomicUsize::new(0),
            moved: Condvar::new(),
            abandoned: AtomicBool::new(false),
            handed: AtomicU64::new(0),
            translated: AtomicU64::new(0),
            handed_words: AtomicU64::new(0),
            translated_words: AtomicU64::new(0),
            owner: AtomicU64::new(0),
        }
    }

    /// Remaining untranslated work for LPT (`largest_first`) scheduling:
    /// prefers exact command word count when populated, falling back to chunk count.
    #[inline]
    fn remaining_work(&self) -> u64 {
        let words = self.handed_words.load(Relaxed).saturating_sub(self.translated_words.load(Relaxed));
        if words != 0 {
            words
        } else {
            self.handed.load(Relaxed).saturating_sub(self.translated.load(Relaxed))
        }
    }

    fn done(&self) -> bool {
        self.done.load(Acquire)
    }

    /// The list of ours it went to (null: none yet).
    fn back(&self) -> This {
        let p = self.back_ptr.load(Acquire);
        if p != 0 {
            return p as This;
        }
        held(&self.inner).back as This
    }

    /// Takes it out of [`READY`] if no thread has taken it yet: the caller
    /// translates it ([`Self::run`]).
    fn claim(self: &Arc<Self>) -> bool {
        let mut ready = held(&READY);
        match ready.queue.iter().position(|r| Arc::ptr_eq(r, self)) {
            Some(i) => {
                ready.queue.remove(i);
                true
            }
            None => false,
        }
    }

    /// Waits until the chunks handed over so far are translated (and with
    /// `whole`, until it is done); translates it here if no thread of ours
    /// has taken it.
    fn wait(self: &Arc<Self>, whole: bool) {
        let target = self.handed.load(Acquire);
        loop {
            let finished = if whole { self.done() } else { self.translated.load(Acquire) >= target };
            if finished {
                return;
            }
            if self.claim() {
                self.run_guarded();
                continue;
            }
            let inner = held(&self.inner);
            let finished = if whole { self.done() } else { self.translated.load(Acquire) >= target };
            if finished {
                return;
            }
            // A claim can race the worker that takes the next chunk.
            self.wait_for_change(inner, whole, std::time::Duration::from_millis(2));
        }
    }

    fn wait_for_change(
        &self,
        mut inner: std::sync::MutexGuard<'_, Inner>,
        whole: bool,
        timeout: std::time::Duration,
    ) -> bool {
        if !whole {
            inner.progress_waiters += 1;
        }
        self.waiters.fetch_add(1, AcqRel);
        // Publish the waiter before donating so the next chunk cannot
        // mistake this for a completed external call and immediately demote.
        boost_owner(self, true);
        let (mut inner, result) = self.moved.wait_timeout(inner, timeout).unwrap_or_else(|e| e.into_inner());
        self.waiters.fetch_sub(1, Release);
        if !whole {
            inner.progress_waiters -= 1;
        }
        !result.timed_out()
    }

    fn run_guarded(self: &Arc<Self>) {
        // An inline caller must finish its work before returning.
        let _ = self.run_slice(None);
    }

    fn run_slice(self: &Arc<Self>, active: Option<&mut ActiveWorker>) -> Option<Arc<Self>> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run_inner(active.is_some(), active)))
            .unwrap_or_else(|_| crate::host::fail(format_args!("a thread that translates lists panicked")))
    }

    #[cfg(test)]
    fn run(self: &Arc<Self>, worker: bool) -> Option<Arc<Self>> {
        self.run_inner(worker, None)
    }

    /// Translates what there is. Combines recording the previous chunk's
    /// completion with taking the next chunk under a single `self.inner` lock.
    fn run_inner(self: &Arc<Self>, worker: bool, mut active: Option<&mut ActiveWorker>) -> Option<Arc<Self>> {
        let slot = active.as_ref().map(|worker| worker.slot);
        let mode = priority_mode();
        let demand_prio = slot.is_some() && mode == PriorityMode::Demand;
        let active_epoch = slot.map(|s| (s, WORKER_SLOTS[s].begin_recording()));
        let _owner_guard = active_epoch.map(|(s, ep)| {
            let token = pack_owner(s, ep);
            self.owner.store(token, Release);
            OwnerGuard {
                owner: &self.owner,
                worker: &WORKER_SLOTS[s],
                token,
            }
        });
        if demand_prio
            && let Some((s, ep)) = active_epoch
            && self.required.load(Acquire)
            && SUBMITTING.load(Acquire) != 0
        {
            WORKER_SLOTS[s].boost_if_epoch(ep, true, false);
        }

        let by_size = largest_first();
        let mut completed = 0usize;
        let mut prev: Option<(Vec<u64>, bool)> = None;
        let mut tracing = false;
        let mut timing = None;
        let mut back: This = std::ptr::null();
        loop {
            let (chunk, wake_done, need_back) = {
                let mut inner = held(&self.inner);
                if let Some((done_chunk, closed)) = prev.take() {
                    if let Some(t) = inner.trace_mut() && let Some(sample) = timing.take() {
                        t.chunk(sample);
                    }
                    let done_words = done_chunk.len() as u64;
                    inner.finish_chunk(done_chunk);
                    inner.advance_by(&self.translated_words, done_words);
                    inner.advance(&self.translated);
                    // Waking a submitter for each chunk makes it rescan a
                    // batch that is still running. handoff() still checks
                    // every waiter, including those waiting for CLOSE.
                    let wake = inner.needs_wake(closed, &self.waiters);
                    if closed {
                        inner.closed = true;
                        let kept = inner.take_finished();
                        let next_chunk = inner.next_chunk();
                        let refs = if next_chunk.is_none() {
                            inner.scheduled = false;
                            std::mem::take(&mut inner.refs)
                        } else {
                            Vec::new()
                        };
                        self.done.store(true, Release);
                        drop(inner);
                        // Completion has already been published. A sleeping
                        // submitter need not wait for recycling or COM cleanup.
                        if wake {
                            self.moved.notify_all();
                        }
                        give_back(kept);
                        if !refs.is_empty() {
                            release_refs(refs);
                        }
                        (next_chunk?, false, false)
                    } else {
                        completed += 1;
                        // When a burst starts mid-recording, return excess
                        // background work at a chunk boundary. Keep scheduled
                        // set and never surrender a recording with a waiter.
                        if let Some(active) = active.as_deref_mut()
                            && !wake && inner.has_pending() && !self.required.load(Acquire)
                            && self.waiters.load(Acquire) == 0 && SUBMITTING.load(Acquire) == 0
                        {
                            let limit = background_limit(threads(), stream_pressure());
                            if ACTIVE_WORKERS.load(Acquire) > limit
                                && let Ok(mut ready) = READY.try_lock()
                                && active.yield_excess(limit)
                            {
                                ready.queue.push_back(self.clone());
                                return None;
                            }
                        }
                        if worker
                            && SUBMITTING.load(Acquire) != 0
                            && completed.is_multiple_of(WORKER_QUANTUM)
                            && !self.required.load(Acquire)
                            && inner.has_pending()
                            && !wake
                            && let Ok(mut ready) = READY.try_lock()
                            && let Some(next) = handoff(&mut ready.queue, self, by_size)
                        {
                            // Exchange one active recording for one queued one.
                            // The number of runnable jobs has not changed.
                            if let Some(t) = inner.trace_mut() {
                                t.queued = Some(std::time::Instant::now());
                                t.handoffs += 1;
                            }
                            return Some(next);
                        }
                        let next_chunk = inner.next_chunk();
                        if next_chunk.is_none() {
                            inner.scheduled = false;
                            drop(inner);
                            if wake {
                                self.moved.notify_all();
                            }
                            return None;
                        }
                        (next_chunk.unwrap(), wake, false)
                    }
                } else {
                    let Some(chunk) = inner.next_chunk() else {
                        inner.scheduled = false;
                        let wake = self.waiters.load(Acquire) != 0;
                        drop(inner);
                        if wake {
                            self.moved.notify_all();
                        }
                        return None;
                    };
                    if let Some(t) = inner.trace_mut() {
                        tracing = true;
                        t.resume(std::time::Instant::now());
                    }
                    let existing_back = inner.back;
                    if existing_back != 0 {
                        back = existing_back as This;
                    }
                    (chunk, false, existing_back == 0)
                }
            };
            if wake_done {
                self.moved.notify_all();
            }
            // Allocate/pop the host back-list off `self.inner` so recording and
            // submitting threads never stall behind `BACKS` or `CreateCommandList`.
            if need_back {
                let b = back_list(self.kind) as usize;
                self.back_ptr.store(b, Release);
                held(&self.inner).back = b;
                back = b as This;
            }
            if mode.peak_priority() > 0 && let Some((s, ep)) = active_epoch {
                let slot = &WORKER_SLOTS[s];
                let required = self.required.load(Acquire);
                let waiting = self.waiters.load(Acquire) != 0;
                if slot.is_boosted() {
                    if demand_prio && should_demote(required, waiting) {
                        slot.ensure_normal();
                    } else {
                        let limit = boost_limit(stream_pressure(), waiting);
                        slot.demote_excess(&BOOSTED_WORKERS, limit, set_thread_priority_os);
                    }
                } else if mode == PriorityMode::AboveNormal || waiting || required && SUBMITTING.load(Acquire) != 0 {
                    slot.boost_if_epoch(ep, true, waiting);
                }
            }
            // (A global table is read under [`reading`], at each draw.)
            let start = tracing.then(trace::Start::now);
            let (calls, closed) = translate(back, &chunk, &self.abandoned);
            if let Some(start) = start {
                timing = Some(start.finish(calls, closed, worker));
            }
            prev = Some((chunk, closed));
        }
    }
}

/// At the last recording reference the title has reset or released its front
/// and translation has finished. Detached work keeps its own host leases.
/// Drop queue-borrow pins here, before an idle back can keep them indefinitely.
fn retire_back(list: &mut Recorded) -> Option<usize> {
    list.pins.clear();
    if !list.taken {
        // Synchronous or abandoned. No queue took this payload or replaced
        // its host with an empty spare. Release it outside the pool lock.
        if let Some(host) = &list.host {
            host.release();
        }
        list.uploads.clear();
        list.earlier.clear();
        list.gate.clear();
        list.state.clear();
    }
    // A hostless back cannot be opened on reuse.
    list.host.as_ref().map(|host| usize::from(host.compute))
}

impl Drop for Recording {
    fn drop(&mut self) {
        let inner = self.inner.get_mut().unwrap_or_else(|e| e.into_inner());
        if inner.back != 0 {
            if !inner.closed {
                // Left in the middle.
                super::close(inner.back as This);
            }
            // SAFETY: back_list transferred this box to the recording. At
            // final drop no recorder or submitter still borrows the back.
            let mut back = unsafe { Box::from_raw(inner.back as *mut List) };
            crate::dlssfg::discard_recording(inner.back as This);
            let list = back.recorded.get_mut().unwrap_or_else(|e| e.into_inner());
            if let Some(pool) = retire_back(list) {
                let mut backs = held(&BACKS[pool]);
                if backs.len() < BACKS_MOST {
                    backs.push(Box::into_raw(back) as usize);
                }
            }
        }
        // A partial recording can still refer to its words while close flushes it.
        give_back(inner.take_all());
        let refs = std::mem::take(&mut inner.refs);
        if !refs.is_empty() {
            release_refs(refs);
        }
    }
}

/// A list of ours, closed (opened by its stream's first call, a reset).
/// [`retire_back`] picks a pool by the list's host type on return.
/// [`compute_for`] selects the matching pool for this queue.
fn back_list(kind: u32) -> This {
    let compute = compute_for(kind);
    let kept = held(&BACKS[usize::from(compute)]).pop();
    if let Some(back) = kept {
        // SAFETY: a list of ours nobody uses.
        unsafe { (*(back as *mut List)).kind = kind };
        return back as This;
    }
    Box::into_raw(super::back_list_boxed(kind)).cast_const().cast()
}

thread_local! {
    /// This thread is one of ours that translates.
    static TRANSLATOR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn fast_cores_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        matches!(
            std::env::var("LARP_THIN_CORES").ok().as_deref().map(str::trim),
            Some("1" | "fast" | "pcores" | "FAST" | "PCORES")
        )
    })
}

static TOPOLOGY: OnceLock<(usize, usize)> = OnceLock::new();

/// Called by thread placement before the first title list.
pub fn set_stream_topology(physical: usize, background: usize) {
    let _ = TOPOLOGY.set((physical, background));
}

fn threads_for(logical: usize, physical: usize, explicit: Option<usize>) -> usize {
    if let Some(n) = explicit.filter(|&n| n != 0) {
        n.min(MOST_THREADS)
    } else if logical <= 6 || (1..=4).contains(&physical) {
        2
    } else if logical <= 8 {
        3
    } else {
        (logical / 2).min(8)
    }
}

fn threads() -> usize {
    static COUNT: OnceLock<usize> = OnceLock::new();
    *COUNT.get_or_init(|| {
        let explicit = std::env::var("LARP_THIN_THREADS").ok().and_then(|s| s.trim().parse().ok());
        threads_for(crate::host::effective_frame_threads(), TOPOLOGY.get().map_or(0, |t| t.0), explicit)
    })
}

#[cfg(test)]
fn priority_for(asked: Option<&str>) -> i32 {
    PriorityMode::parse(asked).peak_priority()
}

pub(super) fn priority() -> i32 {
    priority_mode().peak_priority()
}

fn start() {
    let n = threads();
    let prio_mode = priority_mode();
    let fast_cores = fast_cores_enabled();
    let by_size = largest_first();
    for i in 0..n {
        let worker = move || {
            TRANSLATOR.set(true);
            let slot = i.min(MOST_THREADS - 1);
            SHARD.set(slot);
            if fast_cores {
                crate::host::frame_thread();
            }
            if prio_mode.disable_throttling() {
                crate::host::disable_thread_power_throttling();
            }
            let _registration = (prio_mode.peak_priority() > 0)
                .then(|| WORKER_SLOTS[slot].register_current_thread());
            loop {
                let (mut recording, mut active) = {
                    let mut ready = held(&READY);
                    let mut tried_restore = false;
                    loop {
                        let submitting = SUBMITTING.load(Acquire) != 0;
                        let capped = !ready.queue.is_empty() && !submitting
                            && ACTIVE_WORKERS.load(Acquire) >= background_limit(n, stream_pressure());
                        if !capped && let Some(r) = take_ready(&mut ready.queue, submitting, by_size) {
                            // Admissions are serialized by READY. Count calm work too so a
                            // pressure transition sees already-running background slices.
                            break (r, ActiveWorker::admit(slot));
                        }
                        // Only a worker about to park must restore unconditionally.
                        // Recheck READY after the OS call, even if it failed.
                        if !tried_restore && prio_mode.peak_priority() > 0 && WORKER_SLOTS[slot].is_boosted() {
                            drop(ready);
                            WORKER_SLOTS[slot].ensure_normal();
                            tried_restore = true;
                            ready = held(&READY);
                            continue;
                        }
                        ready.idle += 1;
                        ready = if capped {
                            // Hysteresis can expire without another producer event.
                            WORK.wait_timeout(ready, std::time::Duration::from_millis(20))
                                .unwrap_or_else(|e| e.into_inner()).0
                        } else {
                            WORK.wait(ready).unwrap_or_else(|e| e.into_inner())
                        };
                        ready.idle -= 1;
                    }
                };
                loop {
                    if prio_mode == PriorityMode::Demand
                        && WORKER_SLOTS[slot].is_boosted()
                        && (!recording.required.load(Acquire) || SUBMITTING.load(Acquire) == 0)
                    {
                        WORKER_SLOTS[slot].ensure_normal();
                    }
                    match recording.run_slice(Some(&mut active)) {
                        Some(next) => recording = next,
                        None => break,
                    }
                }
            }
        };
        // A draw can make the pipeline it needs on this thread (make_here).
        let thread = crate::pipeline::worker_builder().name(format!("larp-list-{i}"));
        if let Err(e) = thread.spawn(worker) {
            tracing::warn!(error = %e, "deferred lists: a thread less to translate them");
        }
    }
    tracing::info!(
        threads = n,
        early_priority = early_priority(),
        largest_first = by_size,
        priority = prio_mode.label(),
        disable_throttling = prio_mode.disable_throttling(),
        cores = if fast_cores { "fast" } else { "all" },
        "deferred lists: list calls are written down and translated by threads of ours (LARP_DEFER_LISTS=1, or auto: as tried)"
    );
}

/// The front of a title list whose calls are written down.
fn front<'a>(this: This) -> &'a mut Front {
    // SAFETY: only open-list recording methods call this. The title gives
    // one thread exclusive recording access until close. All submission
    // paths (including the priority pass) use locked_front instead.
    unsafe { (*this.cast_mut().cast::<List>()).thin.get_mut() }.unwrap_or_else(|e| e.into_inner())
}

fn locked_front<'a>(this: This) -> MutexGuard<'a, Front> {
    // SAFETY: a live front. Serialize only this list's handoff, and release
    // the guard before waiting for translation or touching another front.
    held(unsafe { &(*this.cast::<List>()).thin })
}

/// Whether `this` is a title list whose calls are written down.
pub(crate) fn is_front(this: This) -> bool {
    if this.is_null() {
        return false;
    }
    // SAFETY: an object whose first field is its function table.
    let table = unsafe { this.cast::<*const ()>().read() };
    table == super::THIN_FUNCTIONS.0.as_ptr().cast() || table == super::NEWER_THIN_FUNCTIONS.0.as_ptr().cast()
}

/// The list of ours to use for `this` now, for a call made outside the
/// stream (a method not written down, an upscaler's or a ray tracing
/// build's recording): what was handed over before is translated first, so
/// the call takes its place in order. `this` itself if it is not a title
/// list written down; null if it has no recording.
pub(crate) fn for_external(this: This) -> This {
    if !is_front(this) {
        return this;
    }
    let recording = {
        let mut front = locked_front(this);
        front.hand_over();
        front.recording.clone()
    };
    let Some(recording) = recording else { return std::ptr::null() };
    recording.wait(false);
    recording.back()
}

/// The list a submission of `this` will name in its place ([`submitted`]):
/// the list of ours of its recording so far (no wait), else `this`.
pub(crate) fn submitted_as(this: This) -> This {
    if !is_front(this) {
        return this;
    }
    match &locked_front(this).recording {
        Some(recording) => recording.back(),
        None => this,
    }
}

fn largest_first() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        default_on_flag(std::env::var("LARP_THIN_LARGEST_FIRST").ok().as_deref())
    })
}

// Adapted from Tequila v0.2.0. Only reorder translation work, never the
// submission slots. Cache each key once as workers advance during the sort.
fn promote_pending(
    pending: &mut [Arc<Recording>],
    queue: &Mutex<ReadyQueue>,
    by_size: bool,
) -> (Option<Arc<Recording>>, usize) {
    if pending.len() > 1 && (by_size || pending.iter().any(|r| r.kind != 0)) {
        pending.sort_by_cached_key(|r| std::cmp::Reverse(work_key(r, by_size)));
    }
    let mut promoted = smallvec::SmallVec::<[Arc<Recording>; 8]>::new();
    let mut ready = held(queue);
    if ready.queue.is_empty() {
        return (None, 0);
    }
    for rec in pending {
        if !rec.done()
            && let Some(pos) = ready.queue.iter().position(|r| Arc::ptr_eq(r, rec))
            && let Some(r) = ready.queue.remove(pos)
        {
            promoted.push(r);
        }
    }
    let mut ordered = promoted.into_iter();
    let first = ordered.next();
    let remaining = ordered.len();
    for r in ordered.rev() {
        ready.queue.push_front(r);
    }
    let wake = remaining.min(ready.idle);
    (first, wake)
}

/// The lists of ours for the title lists of a submission, in order, each
/// translated to its end (lists not written down as they are).
///
/// Batch-aware submission drain (VODKA Wave 8 + v0.7.3): marks the entire batch
/// `required` upfront so workers immediately preempt background/next-frame lists
/// and inherit `ABOVE_NORMAL` priority on demand, promotes still-queued recordings
/// largest-first to the front of [`READY`], wakes idle workers, and lets the
/// submitting thread steal & translate queued work before waiting on in-flight lists.
pub(crate) fn submitted(lists: &[This]) -> Vec<This> {
    let thin_t0 = std::time::Instant::now();
    let threshold = trace_us();
    let prioritize = early_priority();
    let by_size = largest_first();
    let demand_boost = priority_mode() == PriorityMode::Demand;
    let mut priority = None;
    let mut inline_us = 0u64;
    let mut sleep_us = 0u64;
    let mut inline_lists = 0usize;
    let mut waits = 0usize;
    let mut out = Vec::with_capacity(lists.len());
    let mut slots: Vec<Option<Arc<Recording>>> = Vec::with_capacity(lists.len());
    let mut pending: Vec<Arc<Recording>> = Vec::new();
    // Pre-mark every incomplete recording in this batch before closing any list
    // so workers waking or hitting a chunk boundary immediately see the full
    // batch (including large recordings near the end of `lists`).
    if prioritize && lists.len() > 1 {
        for &l in lists {
            if is_front(l)
                && let Some(r) = &locked_front(l).recording
                && !r.done()
            {
                priority.get_or_insert_with(Submission::begin);
                r.required.store(true, Release);
            }
        }
    }
    for &l in lists {
        if !is_front(l) {
            out.push(l);
            slots.push(None);
            continue;
        }
        let mut front = locked_front(l);
        // Workers may take work while this loop closes the rest of the batch.
        if prioritize && let Some(r) = &front.recording && !r.done() {
            priority.get_or_insert_with(Submission::begin);
            r.required.store(true, Release);
        }
        front.close();
        front.submitted = true;
        if let Some(recording) = front.recording.clone() {
            if !recording.done() {
                pending.push(recording.clone());
            }
            out.push(std::ptr::null());
            slots.push(Some(recording));
        }
    }
    let closed_us = if threshold != 0 { thin_t0.elapsed().as_micros() as u64 } else { 0 };
    let incomplete = pending.len();
    if !pending.is_empty() {
        // Immediately elevate any worker already translating an in-flight
        // recording from this batch so it runs in parallel with our inline work.
        if demand_boost {
            for rec in &pending {
                boost_owner(rec, false);
            }
        }
        let mut run_inline = |rec: Arc<Recording>| {
            let start = (threshold != 0).then(std::time::Instant::now);
            rec.run_guarded();
            if let Some(start) = start {
                inline_us += start.elapsed().as_micros() as u64;
                inline_lists += 1;
            }
        };
        // Claim the first (largest) queued recording and leave the rest at the
        // front of `READY` for workers, waking any idle workers immediately.
        let (first, wake) = promote_pending(&mut pending, &READY, by_size);
        wake_workers(wake);
        if let Some(rec) = first {
            run_inline(rec);
        }
        // Drain all remaining incomplete recordings: prefer stealing any
        // queued item in this batch over sleeping on an in-flight item.
        let mut check_ready = true;
        loop {
            pending.retain(|r| !r.done());
            if pending.is_empty() {
                break;
            }
            if check_ready {
                let claimed = {
                    let mut ready = held(&READY);
                    let mut found = None;
                    for rec in &pending {
                        if let Some(pos) = ready.queue.iter().position(|r| Arc::ptr_eq(r, rec)) {
                            found = ready.queue.remove(pos);
                            break;
                        }
                    }
                    found
                };
                if let Some(rec) = claimed {
                    run_inline(rec);
                    continue;
                }
                // All remaining recordings are closed and actively running on
                // workers (none can be re-queued while `required` or with
                // `SUBMITTING == 0`); skip re-locking `READY` unless a wait times out.
                check_ready = false;
            }
            if demand_boost {
                for rec in &pending {
                    boost_owner(rec, false);
                }
            }
            // All remaining recordings are actively running on `larp-list-*`
            // threads; wait on the first (largest) one.
            let target = &pending[0];
            let inner = held(&target.inner);
            if !target.done() {
                let start = (threshold != 0).then(std::time::Instant::now);
                let notified = target.wait_for_change(inner, true, std::time::Duration::from_millis(5));
                if !notified {
                    check_ready = true;
                }
                if let Some(start) = start {
                    sleep_us += start.elapsed().as_micros() as u64;
                    waits += 1;
                }
            }
        }
    }
    drop(priority);
    let last_done = if threshold != 0 && thin_t0.elapsed().as_micros() >= u128::from(threshold) {
        trace::last_done(&slots, thin_t0)
    } else {
        None
    };
    // Resolve placeholders in submission order in the original output buffer.
    // Only a missing translated list removes a slot, so written never passes i.
    let mut written = 0;
    for (i, slot) in slots.into_iter().enumerate() {
        let list = match slot {
            None => out[i],
            Some(recording) => {
                let back = recording.back();
                if back.is_null() {
                    continue;
                }
                back
            }
        };
        out[written] = list;
        written += 1;
    }
    out.truncate(written);
    let total_us = thin_t0.elapsed().as_micros() as u64;
    crate::host::note_hitch_us(crate::host::HITCH_THIN_WAIT, total_us);
    if threshold != 0 && total_us >= threshold {
        tracing::info!(
            total_us, closed_us, inline_us, sleep_us, inline_lists, waits, incomplete,
            lists = lists.len(),
            other_us = total_us.saturating_sub(closed_us + inline_us + sleep_us),
            "deferred lists: submission time on the calling thread"
        );
        if let Some(t) = last_done {
            t.report(thin_t0);
        }
    }
    out
}

/// Before the title rewrites a global block's table (once a frame): while the
/// returned guard lives, each persistent table this thread writes is kept from
/// the draws being translated, from its first write on ([`table_writing`]).
/// The caller lets one rewrite run at a time (the front end's lock): a rewrite
/// takes tables' locks in the order it writes them. (Waiting first for
/// everything handed over to be translated cost the title's threads ~119 ms a
/// frame at a heavy spot.)
pub(crate) fn drain() -> Option<Rewriting> {
    on().then(Rewriting::begin)
}

/// The title's persistent tables: 62 global blocks, two frame halves each. A
/// set of them is a `u128`; more tables would share locks.
const TABLES: usize = 128;

/// Per persistent table, a lock per translating thread (and one for the
/// others), each on its own cache line: a draw being translated reads a table
/// under its thread's ([`reading`]); a rewrite takes them all. With one lock
/// for all tables every draw stayed out of any rewrite: in a trace of a heavy
/// spot, seven or eight of eight translating threads stood at it a quarter of
/// the time a submission waited for them. A draw holds one table's lock at a
/// time and waits for no other, so a rewrite may take them in any order.
#[repr(align(64))]
struct Shard(std::sync::RwLock<()>);
const SHARDS: usize = MOST_THREADS + 1;
static LOCKS: [[Shard; SHARDS]; TABLES] = [const { [const { Shard(std::sync::RwLock::new(())) }; SHARDS] }; TABLES];

/// The locks a table has in use: one for each translating thread and one for
/// the others.
fn lanes() -> usize {
    static LANES: OnceLock<usize> = OnceLock::new();
    *LANES.get_or_init(|| threads().min(MOST_THREADS) + 1)
}

thread_local! {
    /// This thread's lock of each table.
    static SHARD: std::cell::Cell<usize> = const { std::cell::Cell::new(MOST_THREADS) };
    /// A rewrite is under way on this thread (what it hands over then goes to
    /// threads of ours, whatever [`adapt`] says), the tables it has locked,
    /// and their locks.
    static REWRITING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    #[cfg(windows)]
    static REWRITE_PREV_PRIO: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
    static LOCKED: std::cell::Cell<u128> = const { std::cell::Cell::new(0) };
    static HELD: std::cell::RefCell<Vec<std::sync::RwLockWriteGuard<'static, ()>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A rewrite of a global table under way on this thread (not `Send`: the locks
/// it takes are the thread's).
pub(crate) struct Rewriting(std::marker::PhantomData<*const ()>);

impl Rewriting {
    fn begin() -> Self {
        REWRITING.set(true);
        Rewriting(std::marker::PhantomData)
    }
}

impl Drop for Rewriting {
    fn drop(&mut self) {
        REWRITING.set(false);
        LOCKED.set(0);
        HELD.with_borrow_mut(Vec::clear);
        #[cfg(windows)]
        if let Some(previous) = REWRITE_PREV_PRIO.take() {
            set_rewrite_priority(previous);
        }
    }
}

#[cfg(windows)]
fn set_rewrite_priority(level: i32) -> bool {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority};
    #[cfg(test)]
    HELD.with_borrow(|held| assert!(held.is_empty(), "priority changed while holding table locks"));
    // SAFETY: the rewrite and its non-Send guard run on this same thread.
    unsafe { SetThreadPriority(GetCurrentThread(), level) != 0 }
}

#[cfg(windows)]
fn elevate_writer() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
    // SAFETY: synchronous query on this thread. The error sentinel is i32::MAX.
    let before = unsafe { GetThreadPriority(GetCurrentThread()) };
    if before < THREAD_PRIORITY_ABOVE_NORMAL && set_rewrite_priority(THREAD_PRIORITY_ABOVE_NORMAL) {
        REWRITE_PREV_PRIO.set(Some(before));
    }
}

/// Whether this thread is rewriting a global table.
pub(crate) fn rewriting() -> bool {
    REWRITING.get()
}

/// Persistent table `i` is about to be written on this thread: in a rewrite,
/// no draw reads it until the rewrite ends.
pub(crate) fn table_writing(i: u32) {
    if i as usize >= TABLES {
        // Tables past the locks' count share them (more waiting, no lock missed): said once.
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!(table = i, locks = TABLES, "deferred lists: a table past the lock count; it shares a lock"));
    }
    let table = i as usize % TABLES;
    if !REWRITING.get() || LOCKED.get() >> table & 1 != 0 {
        return;
    }
    #[cfg(windows)]
    if LOCKED.get() == 0 && priority_mode().peak_priority() > 0 {
        elevate_writer();
    }
    HELD.with_borrow_mut(|held| {
        let shards = &LOCKS[table][..lanes()];
        // Grow before taking the first lane so allocation never stalls
        // readers behind a partially acquired table.
        held.reserve(shards.len());
        held.extend(shards.iter().map(|s| s.0.write().unwrap_or_else(|e| e.into_inner())));
    });
    LOCKED.set(LOCKED.get() | 1 << table);
}

/// Protect a draw's snapshot of table `i` and its write count. Descriptor
/// construction can proceed from those words after releasing this guard.
pub(crate) fn reading(i: u32) -> Option<std::sync::RwLockReadGuard<'static, ()>> {
    if !on() {
        return None;
    }
    let lane = SHARD.get().min(lanes() - 1);
    Some(LOCKS[i as usize % TABLES][lane].0.read().unwrap_or_else(|e| e.into_inner()))
}

// ---------------------------------------------------------------------------
// The words of a call.

/// An argument as a word.
trait Word: Copy {
    fn word(self) -> u64;
    fn unword(w: u64) -> Self;
    /// Retain any COM object pointer carried by this argument.
    #[inline]
    fn retain(self, _front: &mut Front) {}
}
macro_rules! words {
    ($($t:ty),*) => { $(impl Word for $t {
        #[inline]
        fn word(self) -> u64 { self as u64 }
        #[inline]
        fn unword(w: u64) -> Self { w as $t }
    })* };
}
words!(u8, u32, i32, u64);
impl Word for This {
    #[inline]
    fn word(self) -> u64 {
        self as u64
    }
    #[inline]
    fn unword(w: u64) -> Self {
        w as This
    }
    #[inline]
    fn retain(self, front: &mut Front) {
        front.retain(self);
    }
}
impl Word for f32 {
    #[inline]
    fn word(self) -> u64 {
        u64::from(self.to_bits())
    }
    #[inline]
    fn unword(w: u64) -> Self {
        f32::from_bits(w as u32)
    }
}

/// The methods whose arguments are all plain values: the one the title
/// calls, and the call made of it later.
macro_rules! plain {
    ($($op:ident $name:ident = $was:path, ($($a:ident: $t:ty),*);)*) => {
        #[allow(clippy::upper_case_acronyms, non_camel_case_types)]
        #[repr(u64)]
        enum Plain { $($op),* , END }
        $(extern "system" fn $name(this: This $(, $a: $t)*) {
            let f = front(this);
            $(Word::retain($a, f);)*
            f.put(Plain::$op as u64, &[$(Word::word($a)),*]);
        })*
        /// Whether `op` was one of them; made on `list`.
        #[inline]
        fn run_plain(op: u64, list: This, w: &[u64]) -> bool {
            match op {
                $(n if n == Plain::$op as u64 => {
                    let mut words = w.iter();
                    $(let $a: $t = Word::unword(words.next().copied().unwrap_or(0));)*
                    let _ = words;
                    let _ = $was(list $(, $a)*);
                })*
                _ => return false,
            }
            true
        }
    };
}

plain! {
    TOPOLOGY topology = state::topology, (v: u32);
    STENCIL_REF stencil_ref = state::stencil_ref, (v: u32);
    DEPTH_BOUNDS depth_bounds = state::depth_bounds, (min: f32, max: f32);
    QUAD_MASK quad_mask = state::quad_mask, (mask: u64);
    COMPUTE_CONSTANT compute_constant = state::compute_constant, (slot: u32, value: u32, offset: u32);
    GRAPHICS_CONSTANT graphics_constant = state::graphics_constant, (slot: u32, value: u32, offset: u32);
    COMPUTE_VIEW compute_view = state::compute_view, (slot: u32, address: u64);
    GRAPHICS_VIEW graphics_view = state::graphics_view, (slot: u32, address: u64);
    SET_PIPELINE set_pipeline = super::set_pipeline, (pipeline: This);
    DRAW draw = state::draw, (vertices: u32, instances: u32, first: u32, first_instance: u32);
    DRAW_INDEXED draw_indexed = state::draw_indexed, (indices: u32, instances: u32, first: u32, base: i32, first_instance: u32);
    DISPATCH dispatch = state::dispatch, (x: u32, y: u32, z: u32);
    DISPATCH_X dispatch_x = super::dispatch_x, (x: u32, y: u32, z: u32, flags: u32);
    DISPATCH_MESH dispatch_mesh = state::dispatch_mesh, (x: u32, y: u32, z: u32);
    DISPATCH_MESH_X dispatch_mesh_x = state::dispatch_mesh_x, (x: u32, flags: u64, indirect: u64, payload: u64);
    COPY_BUFFER copy_buffer_region = super::copy_buffer_region, (dst: This, dst_offset: u64, src: This, src_offset: u64, len: u64);
    COPY_RESOURCE copy_resource = super::copy_resource, (dst: This, src: This);
    COPY_RESOURCE_X copy_resource_x = super::copy_resource_x, (dst: This, src: This, flags: u32);
    COPY_MEMORY copy_memory = super::copy_memory, (dst: u64, src: u64, len: u64, flags: u32);
    RESOLVE resolve = super::resolve, (dst: This, dst_sub: u32, src: This, src_sub: u32, format: u32);
    BEGIN_QUERY begin_query = super::begin_query, (heap: This, kind: u32, index: u32);
    END_QUERY end_query = super::end_query, (heap: This, kind: u32, index: u32);
    RESOLVE_QUERIES resolve_queries = super::resolve_queries, (heap: This, kind: u32, first: u32, count: u32, buffer: This, offset: u64);
    EXECUTE_INDIRECT execute_indirect = super::execute_indirect, (signature: This, max: u32, arguments: This, offset: u64, count: This, count_offset: u64);
    WRITE32 write32 = super::write32, (address: u64, value: u32, flush: u32, flags: u32);
    WRITE64 write64 = super::write64, (address: u64, value: u64, flush: u32, flags: u32);
    WAIT_VALUE wait_value = super::wait_value, (address: u64, comparison: u32, reference: u32, mask: u32, flags: u32);
    WAIT_VALUE64 wait_value64 = super::wait_value64, (address: u64, comparison: u32, reference: u64, flags: u32);
    SYNC_CACHE sync_cache = super::sync_cache, (flags: u32, control: u32, address: u64, size: u64);
    SYNC_WAIT sync_wait = super::sync_wait, (flags: u32, control: u32, address: u64, size: u64);
}

const fn after(n: u64) -> u64 {
    Plain::END as u64 + n
}
const RESET: u64 = after(0);
const CLOSE: u64 = after(1);
const UPLOAD: u64 = after(2);
const BARRIER: u64 = after(3);
const BARRIER_GROUPS: u64 = after(4);
const VIEWPORTS: u64 = after(5);
const SCISSORS: u64 = after(6);
const BLEND_FACTOR: u64 = after(7);
const HEAPS: u64 = after(8);
const COMPUTE_CONSTANTS: u64 = after(9);
const GRAPHICS_CONSTANTS: u64 = after(10);
const INDEX_BUFFER: u64 = after(11);
const VERTEX_BUFFERS: u64 = after(12);
const TARGETS: u64 = after(13);
const CLEAR_RTV: u64 = after(14);
const CLEAR_DSV: u64 = after(15);
const COPY_TEXTURE: u64 = after(16);
const TABLE: u64 = after(17);
const ROOT_VIEW: u64 = after(18);
// after(19) .. after(21): UAV clears and discards, recorded where the list has them (not in this line:
// its list table leaves those methods unimplemented, so they are not written down).

/// The bytes of `count` things at `items` (none if null).
fn bytes_of<'a, T>(items: *const T, count: usize) -> &'a [u8] {
    if items.is_null() || count == 0 {
        return &[];
    }
    // SAFETY: the title passes `count` items.
    unsafe { std::slice::from_raw_parts(items.cast(), count * size_of::<T>()) }
}

/// Where the things are in a stream (null for none).
fn at<T>(w: &[u64], from: usize, count: usize) -> *const T {
    if count == 0 || from >= w.len() { std::ptr::null() } else { w[from..].as_ptr().cast() }
}

/// [`at`] where an empty array is not null.
fn at_or<T>(w: &[u64], from: usize) -> *const T {
    // SAFETY: at most one past the end.
    unsafe { w.as_ptr().add(from.min(w.len())).cast() }
}

/// A render target or depth view's record: as large as `RtvRecord` (the
/// title's view slots are 128 bytes apart).
const RECORD: usize = size_of::<crate::descriptor::RtvRecord>().div_ceil(8);
fn record(handle: u64) -> [u64; RECORD] {
    let mut words = [0u64; RECORD];
    if handle != 0 {
        // SAFETY: a view slot the title passes (larger than a record).
        unsafe {
            std::ptr::copy_nonoverlapping(
                handle as *const u8,
                words.as_mut_ptr().cast(),
                size_of::<crate::descriptor::RtvRecord>(),
            )
        };
    }
    words
}

// ---------------------------------------------------------------------------
// The methods that write their calls down.

extern "system" fn list_close(this: This) -> HRESULT {
    locked_front(this).close();
    S_OK
}
extern "system" fn list_reset(this: This, allocator: This, pipeline: This) -> HRESULT {
    if allocator.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: the title passes one of our lists.
    let kind = unsafe { (*this.cast::<List>()).kind };
    locked_front(this).begin(kind, pipeline);
    S_OK
}
extern "system" fn list_reset_x(this: This, allocator: This, pipeline: This, _flags: u32) -> HRESULT {
    list_reset(this, allocator, pipeline)
}

/// A block handed out by [`allocate_upload`]: ours until the list of ours
/// takes it (its stream's `UPLOAD`).
struct Upload {
    block: Vec<u8>,
    place: u64,
    size: u64,
    #[cfg(test)]
    _lifetime: Option<Arc<()>>,
}

/// As [`super::allocate_upload`]: the block is made now (the title writes
/// it at once); the list of ours keeps it and its state is told its range
/// in order.
extern "system" fn allocate_upload(this: This, size: u32, alignment: u32) -> *mut u8 {
    let (size, align) = (u64::from(size), (alignment as usize).max(16));
    let Some(len) = usize::try_from(size).ok().and_then(|s| s.checked_add(align)) else {
        return std::ptr::null_mut();
    };
    if this.is_null() || !align.is_power_of_two() {
        return std::ptr::null_mut();
    }
    let mut f = locked_front(this);
    let mut block = vec![0u8; len];
    let start = block.as_mut_ptr();
    // SAFETY: the offset is below `align`, so `size` bytes fit after it.
    let place = unsafe { start.add(start.align_offset(align)) };
    if f.closed || f.recording.is_none() {
        // Not null: without the deferral a block is handed out whatever the
        // list's state, and the title reads through what it is given.
        f.unrecorded.push(block);
        return place;
    }
    // (Moving the vector keeps its heap block where it is.)
    let upload = Box::new(Upload {
        block,
        place: place as u64,
        size,
        #[cfg(test)]
        _lifetime: None,
    });
    f.put(UPLOAD, &[Box::into_raw(upload) as u64]);
    place
}

extern "system" fn barrier(this: This, count: u32, barriers: *const Barrier) -> u32 {
    if !barriers.is_null() {
        let f = front(this);
        // SAFETY: the title passes `count` barriers.
        let slice = unsafe { std::slice::from_raw_parts(barriers, count as usize) };
        for b in slice {
            f.retain(b.first);
            if b.kind == 1 {
                f.retain(b.second as This);
            }
        }
        f.put_with(BARRIER, &[u64::from(count)], &[bytes_of(barriers, count as usize)]);
    }
    0
}

/// `D3D12_BARRIER_GROUP` as the title builds it (`crate::barriers`): its
/// records' size by kind (global, texture, buffer).
#[repr(C)]
#[derive(Clone, Copy)]
struct Group {
    kind: u32,
    count: u32,
    records: *const u8,
}
const _: () = assert!(size_of::<Group>() == 16);
fn group_record_size(kind: u32) -> Option<usize> {
    match kind {
        0 => Some(16),
        1 => Some(64),
        2 => Some(40),
        _ => None,
    }
}
/// The most groups and records a call has (as `crate::barriers` reads them).
const MOST_GROUPS: u32 = 256;
const MOST_RECORDS: u32 = 1024;

/// The groups and their records copied: `(count, carried)`, then per group
/// its kind and count, then the records. Not carried (a group of a kind
/// unknown, too many): null groups, which `crate::barriers` takes as a full
/// barrier.
extern "system" fn barrier_groups(this: This, count: u32, groups: *const u8) {
    let carried = !groups.is_null() && count > 0 && count <= MOST_GROUPS && {
        // SAFETY: the title passes `count` groups.
        let gs = unsafe { std::slice::from_raw_parts(groups.cast::<Group>(), count as usize) };
        gs.iter().all(|g| {
            group_record_size(g.kind).is_some() && (g.count == 0 || (!g.records.is_null() && g.count <= MOST_RECORDS))
        })
    };
    if !carried {
        front(this).put(BARRIER_GROUPS, &[u64::from(count), 0]);
        return;
    }
    // SAFETY: as above.
    let gs = unsafe { std::slice::from_raw_parts(groups.cast::<Group>(), count as usize) };
    let f = front(this);
    let mut args: smallvec::SmallVec<[u64; 10]> = smallvec::SmallVec::with_capacity(2 + gs.len());
    args.push(u64::from(count));
    args.push(1);
    let mut blobs: smallvec::SmallVec<[&[u8]; 8]> = smallvec::SmallVec::with_capacity(gs.len());
    for g in gs {
        args.push(u64::from(g.kind) | u64::from(g.count) << 32);
        let size = group_record_size(g.kind).unwrap_or(0);
        let bytes = bytes_of(g.records, size * g.count as usize);
        // Retain every `ID3D12Resource*` referenced by texture (offset 24, stride 64)
        // or buffer (offset 16, stride 40) barrier records.
        let res_off = match g.kind {
            1 => Some(24usize),
            2 => Some(16usize),
            _ => None,
        };
        if let Some(off) = res_off
            && size >= off + size_of::<usize>()
        {
            for rec in bytes.chunks_exact(size) {
                let raw = usize::from_ne_bytes(rec[off..off + size_of::<usize>()].try_into().unwrap());
                f.retain(raw as This);
            }
        }
        blobs.push(bytes);
    }
    f.put_with(BARRIER_GROUPS, &args, &blobs);
}

extern "system" fn viewports(this: This, count: u32, items: *const D3D12_VIEWPORT) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(VIEWPORTS, &[u64::from(count)], &[bytes_of(items, count as usize)]);
}
extern "system" fn scissors(this: This, count: u32, items: *const RECT) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(SCISSORS, &[u64::from(count)], &[bytes_of(items, count as usize)]);
}
extern "system" fn blend_factor(this: This, factor: *const [f32; 4]) {
    let given = !factor.is_null();
    front(this).put_with(BLEND_FACTOR, &[u64::from(given)], &[bytes_of(factor, usize::from(given))]);
}
extern "system" fn heaps(this: This, count: u32, items: *const This) {
    let count = if items.is_null() { 0 } else { count };
    let f = front(this);
    if count > 0 {
        // SAFETY: the title passes `count` descriptor heap pointers.
        for &heap in unsafe { std::slice::from_raw_parts(items, count as usize) } {
            f.retain(heap);
        }
    }
    f.put_with(HEAPS, &[u64::from(count)], &[bytes_of(items, count as usize)]);
}
fn constants(this: This, op: u64, slot: u32, count: u32, values: *const u32, offset: u32) {
    let count = if values.is_null() { 0 } else { count };
    front(this).put_with(
        op,
        &[u64::from(slot) | u64::from(offset) << 32, u64::from(count)],
        &[bytes_of(values, count as usize)],
    );
}
extern "system" fn compute_constants(this: This, slot: u32, count: u32, values: *const u32, offset: u32) {
    constants(this, COMPUTE_CONSTANTS, slot, count, values, offset);
}
extern "system" fn graphics_constants(this: This, slot: u32, count: u32, values: *const u32, offset: u32) {
    constants(this, GRAPHICS_CONSTANTS, slot, count, values, offset);
}

/// A table bound: with the layout of the fill this thread made just before
/// (`crate::tablefill::noted`, taken now: it is this thread's).
fn bind_table(this: This, compute: bool, slot: u32, handle: u64) {
    let noted = crate::tablefill::noted(handle);
    front(this).put(
        TABLE,
        &[u64::from(compute) | u64::from(noted.is_some()) << 1 | u64::from(slot) << 32, handle, noted.unwrap_or(0)],
    );
}
extern "system" fn compute_table(this: This, slot: u32, handle: u64) {
    bind_table(this, true, slot, handle);
}
extern "system" fn graphics_table(this: This, slot: u32, handle: u64) {
    bind_table(this, false, slot, handle);
}

/// A root shader resource or unordered access view: with the size the
/// engine's setter stored on this thread (`crate::rootsize`, taken now).
fn root_view(this: This, compute: bool, uav: bool, slot: u32, address: u64) {
    let size = state::root_size(compute, uav, slot, address);
    front(this).put(ROOT_VIEW, &[u64::from(compute) | u64::from(slot) << 32, address, size]);
}
extern "system" fn compute_srv(this: This, slot: u32, address: u64) {
    root_view(this, true, false, slot, address);
}
extern "system" fn graphics_srv(this: This, slot: u32, address: u64) {
    root_view(this, false, false, slot, address);
}
extern "system" fn compute_uav(this: This, slot: u32, address: u64) {
    root_view(this, true, true, slot, address);
}
extern "system" fn graphics_uav(this: This, slot: u32, address: u64) {
    root_view(this, false, true, slot, address);
}

extern "system" fn index_buffer(this: This, view: *const IndexView) {
    let given = !view.is_null();
    front(this).put_with(INDEX_BUFFER, &[u64::from(given)], &[bytes_of(view, usize::from(given))]);
}
extern "system" fn vertex_buffers(this: This, start: u32, count: u32, views: *const VertexView) {
    let given = !views.is_null();
    front(this).put_with(
        VERTEX_BUFFERS,
        &[u64::from(start) | u64::from(count) << 32, u64::from(given)],
        &[bytes_of(views, if given { count as usize } else { 0 })],
    );
}
extern "system" fn targets(this: This, count: u32, handles: *const u64, one_range: i32, depth: *const u64) {
    let count = if handles.is_null() { 0 } else { (count as usize).min(8) };
    // SAFETY: the title passes a handle or null.
    let depth = unsafe { depth.as_ref() }.copied().unwrap_or(0);
    let mut records = [0u64; RECORD * 9];
    let mut present = 0u64;
    for i in 0..count {
        // SAFETY: the title passes `count` handles, or the first of a range
        // of views 128 bytes apart.
        let handle = unsafe { if one_range != 0 { *handles + 128 * i as u64 } else { *handles.add(i) } };
        present |= u64::from(handle != 0) << i;
        records[i * RECORD..(i + 1) * RECORD].copy_from_slice(&record(handle));
    }
    records[count * RECORD..(count + 1) * RECORD].copy_from_slice(&record(depth));
    let records = &records[..(count + 1) * RECORD];
    front(this).put_with(
        TARGETS,
        &[count as u64, present, u64::from(depth != 0)],
        &[bytes_of(records.as_ptr(), records.len())],
    );
}
extern "system" fn clear_rtv(this: This, handle: u64, color: *const [f32; 4], count: u32, rects: *const Rect) {
    if handle == 0 || color.is_null() {
        return;
    }
    let count = if rects.is_null() { 0 } else { count };
    let view = record(handle);
    front(this).put_with(
        CLEAR_RTV,
        &[u64::from(count)],
        &[bytes_of(view.as_ptr(), RECORD), bytes_of(color, 1), bytes_of(rects, count as usize)],
    );
}
extern "system" fn clear_dsv(
    this: This,
    handle: u64,
    flags: u32,
    depth: f32,
    stencil: u8,
    count: u32,
    rects: *const Rect,
) {
    if handle == 0 {
        return;
    }
    let count = if rects.is_null() { 0 } else { count };
    let view = record(handle);
    front(this).put_with(
        CLEAR_DSV,
        &[u64::from(count), u64::from(flags) | u64::from(stencil) << 32, Word::word(depth)],
        &[bytes_of(view.as_ptr(), RECORD), bytes_of(rects, count as usize)],
    );
}
extern "system" fn copy_texture_region(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
) {
    if dst.is_null() || src.is_null() {
        return;
    }
    let f = front(this);
    // SAFETY: checked non-null; the title passes copy locations.
    unsafe {
        f.retain((*dst).resource);
        f.retain((*src).resource);
    }
    let boxed = !source_box.is_null();
    f.put_with(
        COPY_TEXTURE,
        &[u64::from(x) | u64::from(y) << 32, u64::from(z) | u64::from(boxed) << 32],
        &[bytes_of(dst, 1), bytes_of(src, 1), bytes_of(source_box, usize::from(boxed))],
    );
}
#[allow(clippy::too_many_arguments)] // the method's own arguments
extern "system" fn copy_texture_region_x(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
    _flags: u32,
) {
    copy_texture_region(this, dst, x, y, z, src, source_box);
}

// ---------------------------------------------------------------------------
// The calls made of the words.

/// Both translation and abandonment must skip complete payloads, including
/// inline data that happens to look like an upload command.
#[inline]
fn commands(mut stream: &[u64]) -> impl Iterator<Item = (u64, &[u64])> {
    std::iter::from_fn(move || {
        let (&header, rest) = stream.split_first()?;
        let (args, next) = rest.split_at(((header >> 16) as usize).min(rest.len()));
        stream = next;
        Some((header & 0xffff, args))
    })
}

#[inline(always)]
fn word(w: &[u64], i: usize) -> u64 {
    w.get(i).copied().unwrap_or(0)
}

/// Typed slice of `count` values packed into `w[from..]` (alignment <= 8).
#[inline]
fn at_slice<T>(w: &[u64], from: usize, count: usize) -> &[T] {
    debug_assert!(align_of::<T>() <= align_of::<u64>());
    if count == 0 || from >= w.len() {
        return &[];
    }
    let avail_bytes = (w.len() - from) * size_of::<u64>();
    let Some(need_bytes) = count.checked_mul(size_of::<T>()) else {
        return &[];
    };
    if need_bytes > avail_bytes {
        return &[];
    }
    // SAFETY: `w[from..]` is 8-byte aligned and holds at least `need_bytes` bytes.
    unsafe { std::slice::from_raw_parts(w[from..].as_ptr().cast::<T>(), count) }
}

/// Makes the calls of a stream on `list`: how many, and whether the last
/// one closed it. A recording let go of passes its calls over (all but
/// its reset and close, and the upload blocks it took).
fn translate(list: This, stream: &[u64], abandoned: &AtomicBool) -> (u64, bool) {
    let (mut calls, mut closed) = (0u64, false);
    let mut counts = ChunkCounts::default();
    let mut skip = abandoned.load(Acquire);
    // Helper re-borrows `back` freshly per opcode so cold `super::*` calls
    // (such as `RESET`, `WAIT_*`, `WRITE*`, `CLOSE`) never alias an active recording borrow.
    let back_mut = || -> &mut Recorded {
        // SAFETY: `list` is always a non-thin back `List` owned exclusively by this translator.
        unsafe { super::recording(list) }
    };
    for (op, w) in commands(stream) {
        calls += 1;
        if calls % 64 == 0 {
            skip = abandoned.load(Acquire);
        }
        if op == UPLOAD {
            // SAFETY: made by `allocate_upload`, named once.
            let Upload { block, place, size, .. } = *unsafe { Box::from_raw(w[0] as *mut Upload) };
            let back = back_mut();
            back.uploads.push(block);
            if back.host.is_some() && !skip {
                back.state.upload_block(place, size);
            }
            continue;
        }
        if skip && op != CLOSE && op != RESET {
            continue;
        }
        let n = w.first().map_or(0, |&n| n as usize);
        match op {
            op if op == Plain::SET_PIPELINE as u64 => {
                let _zone = larp_tracy::zone_fine!("list: set pipeline");
                let pipeline = word(w, 0) as This;
                crate::pipeline::bound(pipeline);
                super::with_back_state(back_mut(), |_, s| s.set_pipeline(pipeline));
            }
            TABLE => {
                let _zone = larp_tracy::zone_fine!("list: table");
                let (compute, noted, slot) = (w[0] & 1 != 0, w[0] & 2 != 0, (w[0] >> 32) as u32);
                let (handle, layout) = (w[1], noted.then_some(w[2]));
                super::with_back_state(back_mut(), |_, s| s.set_table_noted(compute, slot, handle, layout));
            }
            ROOT_VIEW => {
                let _zone = larp_tracy::zone_fine!("list: root view");
                let (compute, slot) = (w[0] & 1 != 0, (w[0] >> 32) as u32);
                let (address, size) = (w[1], w[2]);
                super::with_back_state(back_mut(), |_, s| s.set_view(compute, slot, address, size));
            }
            op if op == Plain::GRAPHICS_VIEW as u64 => {
                let _zone = larp_tracy::zone_fine!("list: root view");
                let (slot, address) = (word(w, 0) as u32, word(w, 1));
                #[cfg(feature = "diagnostics")]
                crate::writers::view(false, slot, address, false);
                super::with_back_state(back_mut(), |_, s| s.set_view(false, slot, address, 0));
            }
            op if op == Plain::COMPUTE_VIEW as u64 => {
                let _zone = larp_tracy::zone_fine!("list: root view");
                let (slot, address) = (word(w, 0) as u32, word(w, 1));
                #[cfg(feature = "diagnostics")]
                crate::writers::view(true, slot, address, false);
                super::with_back_state(back_mut(), |_, s| s.set_view(true, slot, address, 0));
            }
            op if op == Plain::GRAPHICS_CONSTANT as u64 => {
                let (slot, value, offset) = (word(w, 0) as u32, word(w, 1) as u32, word(w, 2) as u32);
                super::with_back_state(back_mut(), |_, s| s.set_constants(false, slot, &[value], offset));
            }
            op if op == Plain::COMPUTE_CONSTANT as u64 => {
                let (slot, value, offset) = (word(w, 0) as u32, word(w, 1) as u32, word(w, 2) as u32);
                super::with_back_state(back_mut(), |_, s| s.set_constants(true, slot, &[value], offset));
            }
            GRAPHICS_CONSTANTS => {
                let _zone = larp_tracy::zone_fine!("list: constants");
                let (slot, offset, count) = (w[0] as u32, (w[0] >> 32) as u32, w[1] as usize);
                let values = at_slice::<u32>(w, 2, count);
                super::with_back_state(back_mut(), |_, s| s.set_constants(false, slot, values, offset));
            }
            COMPUTE_CONSTANTS => {
                let _zone = larp_tracy::zone_fine!("list: constants");
                let (slot, offset, count) = (w[0] as u32, (w[0] >> 32) as u32, w[1] as usize);
                let values = at_slice::<u32>(w, 2, count);
                super::with_back_state(back_mut(), |_, s| s.set_constants(true, slot, values, offset));
            }
            op if op == Plain::DRAW_INDEXED as u64 => {
                let _zone = larp_tracy::zone_fine!("list: draw");
                counts.draws += 1;
                let (indices, instances, first, base, first_instance) = (
                    word(w, 0) as u32,
                    word(w, 1) as u32,
                    word(w, 2) as u32,
                    word(w, 3) as i32,
                    word(w, 4) as u32,
                );
                super::with_back_state(back_mut(), |host, s| {
                    s.draw_indexed(host, indices, instances, first, base, first_instance)
                });
            }
            op if op == Plain::DRAW as u64 => {
                let _zone = larp_tracy::zone_fine!("list: draw");
                counts.draws += 1;
                let (vertices, instances, first, first_instance) = (
                    word(w, 0) as u32,
                    word(w, 1) as u32,
                    word(w, 2) as u32,
                    word(w, 3) as u32,
                );
                super::with_back_state(back_mut(), |host, s| {
                    s.draw(host, vertices, instances, first, first_instance)
                });
            }
            op if op == Plain::DISPATCH as u64 => {
                let _zone = larp_tracy::zone_fine!("list: dispatch");
                counts.dispatches += 1;
                let (x, y, z) = (word(w, 0) as u32, word(w, 1) as u32, word(w, 2) as u32);
                super::with_back_state(back_mut(), |host, s| s.dispatch(host, x, y, z, false));
            }
            op if op == Plain::DISPATCH_X as u64 => {
                let _zone = larp_tracy::zone_fine!("list: dispatch");
                counts.dispatches += 1;
                let (x, y, z, flags) = (
                    word(w, 0) as u32,
                    word(w, 1) as u32,
                    word(w, 2) as u32,
                    word(w, 3) as u32,
                );
                #[cfg(feature = "diagnostics")]
                super::note_dispatch_x_flags(flags);
                let threads = flags & super::USE_THREAD_DIMENSIONS != 0;
                super::with_back_state(back_mut(), |host, s| s.dispatch(host, x, y, z, threads));
            }
            op if op == Plain::DISPATCH_MESH as u64 => {
                let _zone = larp_tracy::zone_fine!("list: mesh dispatch");
                counts.draws += 1;
                let (x, y, z) = (word(w, 0) as u32, word(w, 1) as u32, word(w, 2) as u32);
                if y * z != 1 {
                    static ONCE: std::sync::Once = std::sync::Once::new();
                    ONCE.call_once(|| {
                        tracing::warn!(x, y, z, "mesh dispatches: one with y or z groups; only x is run (said once)")
                    });
                }
                super::with_back_state(back_mut(), |host, s| s.dispatch_mesh(host, x));
            }
            op if op == Plain::DISPATCH_MESH_X as u64 => {
                let _zone = larp_tracy::zone_fine!("list: mesh dispatch");
                counts.draws += 1;
                let (x, indirect) = (word(w, 0) as u32, word(w, 2));
                if indirect != 0 {
                    static ONCE: std::sync::Once = std::sync::Once::new();
                    ONCE.call_once(|| tracing::warn!("mesh dispatches: an indirect one dropped (said once)"));
                } else {
                    super::with_back_state(back_mut(), |host, s| s.dispatch_mesh(host, x));
                }
            }
            op if op == Plain::EXECUTE_INDIRECT as u64 => {
                counts.draws += 1;
                super::execute_indirect_back(
                    back_mut(),
                    word(w, 0) as This,
                    word(w, 1) as u32,
                    word(w, 2) as This,
                    word(w, 3),
                    word(w, 4) as This,
                    word(w, 5),
                );
            }
            VERTEX_BUFFERS => {
                let _zone = larp_tracy::zone_fine!("list: vertex buffers");
                let (start, count) = (w[0] as u32, (w[0] >> 32) as u32);
                if w[1] == 0 {
                    super::with_back_state(back_mut(), |_, s| s.clear_vertex_buffers(start, count));
                } else {
                    let views = at_slice::<VertexView>(w, 2, count as usize);
                    super::with_back_state(back_mut(), |_, s| s.set_vertex_buffers(start, views));
                }
            }
            INDEX_BUFFER => {
                let _zone = larp_tracy::zone_fine!("list: index buffer");
                let view = at_slice::<IndexView>(w, 1, n).first();
                super::with_back_state(back_mut(), |_, s| s.set_index_buffer(view));
            }
            op if op == Plain::TOPOLOGY as u64 => {
                let topology = word(w, 0) as u32;
                super::with_back_state(back_mut(), |host, s| s.set_topology(host, topology));
            }
            VIEWPORTS => {
                let items = at_slice::<D3D12_VIEWPORT>(w, 1, n);
                super::with_back_state(back_mut(), |host, s| s.set_viewports(host, items));
            }
            SCISSORS => {
                let items = at_slice::<RECT>(w, 1, n);
                super::with_back_state(back_mut(), |host, s| s.set_scissors(host, items));
            }
            op if op == Plain::STENCIL_REF as u64 => {
                let reference = word(w, 0) as u32;
                super::with_back_state(back_mut(), |host, s| s.set_stencil_ref(host, reference));
            }
            BLEND_FACTOR => {
                let factor = at_slice::<[f32; 4]>(w, 1, n).first();
                super::with_back_state(back_mut(), |host, s| s.set_blend_factor(host, factor));
            }
            op if op == Plain::DEPTH_BOUNDS as u64 => {
                let (min, max) = (f32::unword(word(w, 0)), f32::unword(word(w, 1)));
                super::with_back_state(back_mut(), |host, s| s.set_depth_bounds(host, min, max));
            }
            op if op == Plain::QUAD_MASK as u64 => {
                let mask = word(w, 0);
                super::with_back_state(back_mut(), |_, s| s.set_quad_mask(mask));
            }
            HEAPS => {
                let items = at_slice::<This>(w, 1, n);
                super::with_back_state(back_mut(), |_, s| s.set_heaps(items));
            }
            TARGETS => {
                let _zone = larp_tracy::zone_fine!("list: targets");
                let count = n.min(8);
                let mut handles = [0u64; 8];
                let place = |k: usize| w[3 + k * RECORD..].as_ptr() as u64;
                for (k, h) in handles.iter_mut().enumerate().take(count) {
                    if w[1] >> k & 1 != 0 {
                        *h = place(k);
                    }
                }
                let depth = if w[2] != 0 { place(count) } else { 0 };
                super::with_back_state(back_mut(), |host, s| s.set_targets(host, &handles[..count], depth));
            }
            RESET => {
                // (Only whether there is an allocator is looked at.)
                let allocator: This = std::ptr::NonNull::<u64>::dangling().as_ptr().cast_const().cast();
                super::reset(list, allocator, w[0] as This);
            }
            CLOSE => {
                super::close(list);
                closed = true;
            }
            BARRIER => {
                super::barrier(list, n as u32, at_or(w, 1));
            }
            BARRIER_GROUPS => {
                let carried = w.get(1) == Some(&1);
                if !carried {
                    super::barrier_groups(list, n as u32, std::ptr::null());
                    continue;
                }
                let mut groups: smallvec::SmallVec<[Group; 8]> = smallvec::SmallVec::with_capacity(n);
                let mut from = 2 + n;
                for k in 0..n {
                    let head = w[2 + k];
                    let (kind, count) = (head as u32, (head >> 32) as u32);
                    let bytes = group_record_size(kind).unwrap_or(0) * count as usize;
                    groups.push(Group { kind, count, records: at(w, from, bytes) });
                    from += bytes.div_ceil(8);
                }
                super::barrier_groups(list, n as u32, groups.as_ptr().cast());
            }
            CLEAR_RTV => {
                super::clear_rtv(list, w[1..].as_ptr() as u64, at_or(w, 1 + RECORD), n as u32, at(w, 1 + RECORD + 2, n));
            }
            CLEAR_DSV => {
                super::clear_dsv(
                    list,
                    w[3..].as_ptr() as u64,
                    w[1] as u32,
                    Word::unword(w[2]),
                    (w[1] >> 32) as u8,
                    n as u32,
                    at(w, 3 + RECORD, n),
                );
            }
            COPY_TEXTURE => {
                let step = size_of::<CopyLocation>().div_ceil(8);
                let boxed = (w[1] >> 32) as usize;
                super::copy_texture_region(
                    list,
                    at_or(w, 2),
                    w[0] as u32,
                    (w[0] >> 32) as u32,
                    w[1] as u32,
                    at_or(w, 2 + step),
                    at(w, 2 + 2 * step, boxed),
                );
            }
            _ => {
                let _ = run_plain(op, list, w);
            }
        }
    }
    (calls, closed)
}

/// The table of a list whose calls are written down: that of the others
/// with the methods that record replaced (slots as in [`super::METHODS`]).
pub(super) const fn table(newer: bool) -> [*const (); 160] {
    let mut f = super::list_table(newer);
    let mut i = 0;
    while i < MINE.len() {
        let (slot, method) = MINE[i];
        f[if newer { newer_slot(slot) } else { slot }] = method;
        i += 1;
    }
    if newer {
        f[142] = quad_mask as *const ();
        f[146] = barrier_groups as *const ();
        f[148] = allocate_upload as *const ();
    }
    f
}

const MINE: [(usize, *const ()); 56] = [
    (9, list_close as *const ()),
    (10, list_reset as *const ()),
    (12, draw as *const ()),
    (13, draw_indexed as *const ()),
    (14, dispatch as *const ()),
    (15, copy_buffer_region as *const ()),
    (16, copy_texture_region as *const ()),
    (17, copy_resource as *const ()),
    (19, resolve as *const ()),
    (20, topology as *const ()),
    (21, viewports as *const ()),
    (22, scissors as *const ()),
    (23, blend_factor as *const ()),
    (24, stencil_ref as *const ()),
    (25, set_pipeline as *const ()),
    (26, barrier as *const ()),
    (28, begin_query as *const ()),
    (29, end_query as *const ()),
    (30, resolve_queries as *const ()),
    (32, heaps as *const ()),
    (35, compute_table as *const ()),
    (36, graphics_table as *const ()),
    (37, compute_constant as *const ()),
    (38, graphics_constant as *const ()),
    (39, compute_constants as *const ()),
    (40, graphics_constants as *const ()),
    (41, compute_view as *const ()),
    (42, graphics_view as *const ()),
    (43, compute_srv as *const ()),
    (44, graphics_srv as *const ()),
    (45, compute_uav as *const ()),
    (46, graphics_uav as *const ()),
    (47, index_buffer as *const ()),
    (48, vertex_buffers as *const ()),
    (50, targets as *const ()),
    (51, clear_dsv as *const ()),
    (52, clear_rtv as *const ()),
    (59, execute_indirect as *const ()),
    (60, copy_memory as *const ()),
    (68, depth_bounds as *const ()),
    (69, write32 as *const ()),
    (70, write64 as *const ()),
    (71, wait_value as *const ()),
    (72, wait_value64 as *const ()),
    (78, dispatch_x as *const ()),
    (83, copy_texture_region_x as *const ()),
    (84, copy_resource_x as *const ()),
    (98, dispatch_mesh_x as *const ()),
    (127, dispatch_mesh as *const ()),
    (129, sync_cache as *const ()),
    (130, sync_wait as *const ()),
    (137, list_reset_x as *const ()),
    // (Kept as they are, written here so the table says so: they do not
    // touch the list.)
    (33, super::ignored_state as *const ()),
    (34, super::ignored_state as *const ()),
    (73, super::ignored_state as *const ()),
    (124, super::ignored_state as *const ()),
];

#[cfg(test)]
mod scheduler_tests {
    use super::*;

    #[test]
    fn normal_unthrottled_changes_only_priority() {
        assert!(!PriorityMode::Normal.disable_throttling());
        assert!(PriorityMode::Demand.disable_throttling());
        for asked in ["normal-unthrottled", " NORMAL-UNTHROTTLED "] {
            let mode = PriorityMode::parse(Some(asked));
            assert_eq!(mode, PriorityMode::NormalUnthrottled);
            assert_eq!(mode.peak_priority(), 0);
            assert!(mode.disable_throttling());
            assert_eq!(mode.label(), "normal-unthrottled");
        }
    }

    #[test]
    fn translator_priority_preserves_the_existing_normal_overrides() {
        for asked in [None, Some("fast"), Some("Normal"), Some(""), Some("demand"), Some("auto")] {
            assert_eq!(priority_for(asked), 1);
            assert_eq!(PriorityMode::parse(asked), PriorityMode::Demand);
        }
        for asked in ["normal", "NORMAL", " normal ", "0", "off", "OFF"] {
            assert_eq!(priority_for(Some(asked)), 0);
            assert_eq!(PriorityMode::parse(Some(asked)), PriorityMode::Normal);
        }
        for asked in ["1", "on", "true", "above", "above_normal", "always", " ABOVE "] {
            assert_eq!(priority_for(Some(asked)), 1);
            assert_eq!(PriorityMode::parse(Some(asked)), PriorityMode::AboveNormal);
        }
    }

    #[test]
    fn early_priority_and_largest_first_default_on_with_opt_out() {
        for asked in [None, Some(""), Some("1"), Some("on"), Some("true"), Some("yes")] {
            assert!(default_on_flag(asked));
        }
        for asked in ["0", "off", "OFF", "false", "FALSE", "no", " NO "] {
            assert!(!default_on_flag(Some(asked)));
        }
    }

    fn job(required: bool) -> Arc<Recording> {
        let r = Arc::new(Recording::new(0));
        r.required.store(required, Release);
        r
    }

    #[test]
    fn submitted_keeps_direct_and_duplicate_slots_after_a_missing_back() {
        let direct = super::upload_tests::closed_list();
        let direct_ptr: This = (&raw const *direct).cast();
        let back = super::upload_tests::closed_list();
        let back_ptr: This = (&raw const *back).cast();
        let finished = |ptr: This| {
            let mut list = super::upload_tests::closed_list();
            list.object = Object::new(&THIN_FUNCTIONS);
            let recording = job(false);
            // The fixture owns the list. Publish only the completed pointer,
            // keeping it out of the recording's recycling pool.
            recording.back_ptr.store(ptr as usize, Release);
            recording.done.store(true, Release);
            list.thin.get_mut().unwrap().recording = Some(recording);
            list
        };
        let mut missing = finished(std::ptr::null());
        let mut translated = finished(back_ptr);
        let gap: This = (&raw mut *missing).cast_const().cast();
        let front: This = (&raw mut *translated).cast_const().cast();
        assert_eq!(
            submitted(&[gap, direct_ptr, front, gap, std::ptr::null(), front]),
            [direct_ptr, back_ptr, std::ptr::null(), back_ptr]
        );
        assert!(submitted(&[gap]).is_empty());
    }

    #[test]
    fn frame_pool_sizing_honours_physical_cores_and_overrides() {
        for (logical, physical, expected) in [(6, 6, 2), (8, 4, 2), (8, 8, 3), (12, 6, 6),
            (16, 8, 8), (24, 12, 8)]
        {
            assert_eq!(threads_for(logical, physical, None), expected);
            assert_eq!(threads_for(logical, physical, Some(7)), 7);
        }
        assert!(can_shed(12, 6, 0));
        assert!(!can_shed(16, 8, 0));
        assert!(!can_shed(12, 6, 2));
        assert!(!can_shed(12, 6, 4));
    }

    #[test]
    fn pressure_ages_without_new_reads_and_steps_down_only_after_quiet_intervals() {
        use Pressure::*;
        let bus = StreamPressure::default();
        let sample = |now| bus.sample(now, true, true);
        assert_eq!(sample(0), Calm);
        bus.publish(1, 10, false);
        assert_eq!(sample(21), Calm);
        assert_eq!(sample(22), Active);
        assert_eq!(sample(50), Critical);
        bus.publish(0, 0, false);
        assert_eq!(sample(51), Critical);
        assert_eq!(sample(250), Critical);
        bus.publish(4, 250, false);
        assert_eq!(sample(250), Critical);
        bus.publish(0, 0, false);
        assert_eq!(sample(251), Critical);
        assert_eq!(sample(450), Critical);
        assert_eq!(sample(451), Active);
        assert_eq!(sample(600), Active);
        assert_eq!(sample(601), Calm);
        bus.publish(1, 700, true);
        assert_eq!(sample(700), Calm);
        assert_eq!(sample(711), Calm);
        assert_eq!(sample(712), Active);
        assert_eq!(sample(715), Critical);
        assert_eq!(bus.sample(716, false, true), Calm);
    }

    #[test]
    fn active_pressure_can_expire_under_light_continuous_streaming() {
        use Pressure::*;
        let bus = StreamPressure::default();
        bus.publish(4, 0, false);
        assert_eq!(bus.sample(0, true, true), Active);
        bus.detiles.store(3, Release);
        for now in 1..=151 {
            bus.publish(1, now, true);
            assert_eq!(bus.sample(now, true, true), if now < 151 { Active } else { Calm });
        }
        bus.publish(16, 0, true);
        bus.detiles.store(24, Release);
        assert_eq!(bus.sample(200, false, true), Calm);
        assert_eq!(bus.state.load(Acquire), 0);
    }

    #[test]
    fn read_publication_and_urgent_reader_boost_share_the_stream_switch() {
        for asked in [None, Some(""), Some("0"), Some("off"), Some("false"), Some("no")] {
            assert!(!opt_in_flag(asked));
        }
        for asked in ["1", "on", "ON", "true", "TRUE", "yes", " YES "] {
            assert!(opt_in_flag(Some(asked)));
        }
        let enabled = opt_in_flag(std::env::var("LARP_THIN_STREAM_YIELD").ok().as_deref());
        assert_eq!(update_dstorage_pressure(16, Some(std::time::Instant::now()), true), enabled);
        let bus = stream();
        assert_eq!(bus.reads.load(Acquire) != 0, enabled);
        if !enabled {
            assert_eq!(stream_pressure(), Pressure::Calm);
        }
        update_dstorage_pressure(0, None, false);
    }

    #[test]
    fn detile_markers_balance_on_another_thread_without_sharing_test_pressure() {
        let bus = stream();
        let markers: Vec<_> = (0..8).map(|_| DetileQueued::new()).collect();
        assert_eq!(bus.detiles.load(Acquire), if stream_enabled() { 8 } else { 0 });
        std::thread::spawn(move || {
            assert_eq!(stream().detiles.load(Acquire), 0);
            drop(markers);
            assert_eq!(stream().detiles.load(Acquire), 0);
        }).join().unwrap();
        assert_eq!(bus.detiles.load(Acquire), 0);
    }

    #[test]
    fn pressure_sources_combine_and_large_or_hybrid_cpus_never_shed() {
        use Pressure::*;
        for shed in [true, false] {
            let bus = StreamPressure::default();
            let active = if shed { Active } else { Calm };
            let severe = if shed { Critical } else { Calm };
            bus.publish(4, 1, false);
            assert_eq!(bus.sample(1, true, shed), active);
            bus.publish(16, 1, false);
            assert_eq!(bus.sample(1, true, shed), severe);
            let bus = StreamPressure::default();
            bus.detiles.store(8, Release);
            assert_eq!(bus.sample(1, true, shed), active);
            bus.detiles.store(24, Release);
            assert_eq!(bus.sample(2, true, shed), severe);
            bus.publish(0, 0, false);
            assert_eq!(bus.sample(500, true, shed), severe);
            assert!(!translate_inline(true, true, || unreachable!()));
            assert_eq!(translate_inline(true, false, || severe), shed);
            assert!(!translate_inline(true, false, || Calm));
            assert!(translate_inline(false, false, || unreachable!()));
        }
    }

    #[test]
    fn pressure_keeps_the_calm_pool_and_limits_boosts_during_bursts() {
        let count = AtomicUsize::new(0);
        for (logical, n) in [(6, 2), (8, 3), (12, 6), (16, 8)] {
            assert_eq!(background_limit(n, Pressure::Calm), n);
            assert_eq!(boost_cap(logical, n, Pressure::Calm), n);
            assert_eq!(background_limit(n, Pressure::Active), (n / 2).clamp(1, 3));
            let cap = boost_cap(logical, n, Pressure::Active);
            assert!(cap <= logical - 2);
            assert!(!reserve_boost(&count, cap, || false));
            for _ in 0..cap - 1 {
                assert!(reserve_boost(&count, cap - 1, || true));
            }
            assert!(!reserve_boost(&count, cap - 1, || unreachable!()));
            assert!(reserve_boost(&count, cap, || true));
            assert!(!reserve_boost(&count, cap, || unreachable!()));
            count.store(0, Release);
        }
    }

    #[test]
    fn concurrent_step_down_only_demotes_excess_workers_and_retries_failed_restores() {
        let count = AtomicUsize::new(8);
        let calls = AtomicUsize::new(0);
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let slot = WorkerSlot::new();
                    let epoch = slot.begin_recording();
                    assert!(slot.boost_if_epoch_with(epoch, true, |_, _, _| true));
                    start.wait();
                    slot.demote_excess(&count, 3, |_, _, above| {
                        assert!(!above);
                        calls.fetch_add(1, Relaxed);
                        true
                    });
                    slot.end_recording();
                });
            }
        });
        assert_eq!(calls.load(Relaxed), 5);
        assert_eq!(count.load(Relaxed), 3);
        assert!(!claim_excess(&count, 3));
        let slot = WorkerSlot::new();
        let epoch = slot.begin_recording();
        assert!(slot.boost_if_epoch_with(epoch, true, |_, _, _| true));
        slot.demote_excess(&count, 2, |_, _, _| false);
        assert_eq!(count.load(Relaxed), 3);
        assert!(slot.is_boosted());
        slot.demote_excess(&count, 2, |_, _, _| true);
        assert_eq!(count.load(Relaxed), 2);
        assert!(!slot.is_boosted());
        slot.end_recording();
    }

    #[test]
    fn external_donation_ends_at_the_first_unblocked_chunk() {
        let r = job(false);
        let slot = WorkerSlot::new();
        let epoch = slot.begin_recording();
        assert!(slot.boost_if_epoch_with(epoch, false, |_, _, _| true));
        for (required, waiters) in [(false, 1), (true, 0), (false, 0)] {
            r.required.store(required, Release);
            r.waiters.store(waiters, Release);
            if should_demote(r.required.load(Acquire), r.waiters.load(Acquire) != 0) {
                assert!(slot.ensure_normal_with(|_, _, above| !above));
            }
            assert_eq!(slot.is_boosted(), required || waiters != 0);
        }
        slot.end_recording();
    }

    #[test]
    fn copies_and_compute_precede_graphics_without_reordering_equal_work() {
        let make = |kind, words| {
            let r = Arc::new(Recording::new(kind));
            r.required.store(true, Release);
            r.handed_words.store(words, Release);
            r
        };
        let [small, big, compute, copy] = [make(0, 90), make(0, 4000), make(2, 32), make(3, 32)];
        for by_size in [false, true] {
            let mut pending = [small.clone(), compute.clone(), big.clone(), copy.clone()];
            let mut queue = VecDeque::from(pending.clone());
            let expected = if by_size { [&compute, &copy, &big, &small] } else { [&compute, &copy, &small, &big] };
            for r in expected {
                assert!(Arc::ptr_eq(&take_required(&mut queue, by_size).unwrap(), r));
            }
            let queue = Mutex::new(ReadyQueue { queue: VecDeque::from(pending.clone()), idle: 3 });
            let (first, wake) = promote_pending(&mut pending, &queue, by_size);
            assert!(Arc::ptr_eq(&first.unwrap(), &compute));
            assert_eq!(wake, 3);
            for (got, want) in pending.iter().zip(expected) {
                assert!(Arc::ptr_eq(got, want));
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn rewrite_boost_is_lazy_and_restored_only_with_no_held_lanes() {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadPriority, SetThreadPriority};
        std::thread::spawn(|| {
            // SAFETY: all priority operations are local to this test worker.
            let thread = unsafe { GetCurrentThread() };
            let priority = || unsafe { GetThreadPriority(thread) };
            assert_ne!(unsafe { SetThreadPriority(thread, -1) }, 0);
            drop(Rewriting::begin());
            assert_eq!(priority(), -1);
            let guard = Rewriting::begin();
            assert_eq!(priority(), -1);
            table_writing(118);
            table_writing(118);
            table_writing(119);
            let enabled = priority_mode().peak_priority() > 0;
            assert_eq!(priority(), if enabled { 1 } else { -1 });
            assert_eq!(REWRITE_PREV_PRIO.get(), enabled.then_some(-1));
            HELD.with_borrow(|held| assert_eq!(held.len(), 2 * lanes()));
            drop(guard); // set_rewrite_priority asserts HELD is empty.
            assert_eq!(priority(), -1);
            assert_eq!(REWRITE_PREV_PRIO.get(), None);
        }).join().unwrap();
    }

    #[test]
    fn promotion_orders_only_pending_work_and_claims_each_recording_once() {
        let [small, big, tie, running, other] = std::array::from_fn(|_| job(false));
        small.handed.store(10, Release);
        small.translated.store(9, Release);
        big.handed.store(5, Release);
        tie.handed.store(7, Release);
        tie.translated.store(2, Release);
        running.handed.store(20, Release);
        let slots = [small.clone(), big.clone(), running.clone(), tie.clone(), big.clone()];
        for by_size in [false, true] {
            let mut pending = slots.clone();
            let queue = Mutex::new(ReadyQueue {
                queue: VecDeque::from([other.clone(), tie.clone(), small.clone(), big.clone()]),
                idle: 4,
            });
            let (first, wake) = promote_pending(&mut pending, &queue, by_size);
            let first = first.unwrap();
            assert_eq!(wake, 2);
            let expected = if by_size { [&big, &tie, &small] } else { [&small, &big, &tie] };
            assert!(Arc::ptr_eq(&first, expected[0]));
            let ready = held(&queue);
            assert_eq!(ready.queue.len(), 3);
            assert!(Arc::ptr_eq(&ready.queue[0], expected[1]));
            assert!(Arc::ptr_eq(&ready.queue[1], expected[2]));
            assert!(Arc::ptr_eq(&ready.queue[2], &other));
        }
    }

    #[test]
    fn promotion_caps_wake_count_to_idle_workers_and_prefers_word_volume() {
        let [tiny_one_chunk, heavy_one_chunk, multi_chunk] = std::array::from_fn(|_| job(true));
        tiny_one_chunk.handed.store(1, Release);
        tiny_one_chunk.handed_words.store(4, Release);
        heavy_one_chunk.handed.store(1, Release);
        heavy_one_chunk.handed_words.store(360, Release);
        multi_chunk.handed.store(3, Release);
        multi_chunk.handed_words.store(1100, Release);
        multi_chunk.translated_words.store(384, Release); // 716 remaining > 360 > 4

        let mut pending = [tiny_one_chunk.clone(), heavy_one_chunk.clone(), multi_chunk.clone()];
        let queue = Mutex::new(ReadyQueue {
            queue: VecDeque::from([tiny_one_chunk.clone(), heavy_one_chunk.clone(), multi_chunk.clone()]),
            idle: 1,
        });
        let (first, wake) = promote_pending(&mut pending, &queue, true);
        assert!(Arc::ptr_eq(&first.unwrap(), &multi_chunk));
        // 2 remaining promoted items, but only 1 idle worker -> wake == 1.
        assert_eq!(wake, 1);
        let ready = held(&queue);
        assert!(Arc::ptr_eq(&ready.queue[0], &heavy_one_chunk));
        assert!(Arc::ptr_eq(&ready.queue[1], &tiny_one_chunk));
    }

    #[test]
    fn submission_waits_for_close_but_external_calls_see_each_chunk() {
        let rec = job(false);
        let mut inner = held(&rec.inner);
        assert!(!inner.needs_wake(true, &rec.waiters));
        rec.waiters.store(1, Release);
        assert!(!inner.needs_wake(false, &rec.waiters));
        assert!(inner.needs_wake(true, &rec.waiters));
        inner.progress_waiters += 1;
        rec.waiters.fetch_add(1, AcqRel);
        assert!(inner.needs_wake(false, &rec.waiters));
        assert!(inner.needs_wake(true, &rec.waiters));
        inner.progress_waiters -= 1;
        rec.waiters.fetch_sub(1, Release);
        assert!(!inner.needs_wake(false, &rec.waiters));
        assert!(inner.needs_wake(true, &rec.waiters));
    }

    #[test]
    fn partial_and_close_waiters_are_notified_before_timeout() {
        let rec = job(false);
        // Exercise the real worker with a CPU-only back list. A live D3D
        // list must be reset before CLOSE, which this fixture never submits.
        let back = Box::into_raw(super::upload_tests::closed_list()) as usize;
        held(&rec.inner).back = back;
        rec.back_ptr.store(back, Release);
        for whole in [false, true] {
            {
                let mut inner = held(&rec.inner);
                inner.scheduled = true;
                inner.chunks.push(if whole { vec![CLOSE] } else { vec![] });
                inner.advance(&rec.handed);
            }
            std::thread::scope(|scope| {
                let (tx, rx) = std::sync::mpsc::channel();
                let r = &rec;
                let waiter = scope.spawn(move || {
                    let mut inner = held(&r.inner);
                    tx.send(()).unwrap();
                    while if whole { !r.done() } else { r.translated.load(Acquire) == 0 } {
                        assert!(r.wait_for_change(inner, whole, std::time::Duration::from_secs(5)));
                        inner = held(&r.inner);
                    }
                });
                rx.recv().unwrap();
                // The worker cannot acquire the lock until registration.
                assert!(rec.run(false).is_none());
                waiter.join().unwrap();
            });
            assert_eq!(rec.done(), whole);
            assert_eq!(rec.waiters.load(Acquire), 0);
            assert_eq!(held(&rec.inner).progress_waiters, 0);
        }
        let back = std::mem::take(&mut held(&rec.inner).back);
        rec.back_ptr.store(0, Release);
        // SAFETY: the scoped workers have joined. Reclaim the test fixture
        // here so the CPU-only list never enters the device recycling pool.
        unsafe { drop(Box::from_raw(back as *mut List)) };
    }

    #[test]
    fn early_priority_is_stable_and_normal_work_stays_fifo() {
        let [a, b, c, d] = [job(false), job(true), job(false), job(true)];
        let mut queue = VecDeque::from([a.clone(), b.clone(), c.clone(), d.clone()]);
        let mut fifo = queue.clone();
        for expected in [&b, &d, &a, &c] {
            assert!(Arc::ptr_eq(&take_ready(&mut queue, true, false).unwrap(), expected));
        }
        assert!(queue.is_empty());
        for expected in [&a, &b, &c, &d] {
            assert!(Arc::ptr_eq(&take_ready(&mut fifo, false, true).unwrap(), expected));
        }
    }

    #[test]
    fn take_required_largest_first_picks_heaviest_and_breaks_ties_fifo() {
        let [bg, small, tie_a, huge, tie_b] = [job(false), job(true), job(true), job(true), job(true)];
        bg.handed_words.store(9999, Release);
        small.handed_words.store(100, Release);
        tie_a.handed_words.store(500, Release);
        huge.handed_words.store(2000, Release);
        tie_b.handed_words.store(500, Release);
        let mut queue = VecDeque::from([bg.clone(), small.clone(), tie_a.clone(), huge.clone(), tie_b.clone()]);
        for expected in [&huge, &tie_a, &tie_b, &small, &bg] {
            assert!(Arc::ptr_eq(&take_ready(&mut queue, true, true).unwrap(), expected));
        }
        assert!(queue.is_empty());
    }

    #[test]
    fn handoff_only_exchanges_a_background_job_for_a_required_one() {
        let active = job(false);
        let other = job(false);
        let small_urgent = job(true);
        let big_urgent = job(true);
        small_urgent.handed_words.store(120, Release);
        big_urgent.handed_words.store(900, Release);
        let mut queue = VecDeque::from([other.clone()]);
        let mut inner = held(&active.inner);
        inner.scheduled = true;
        inner.chunks.extend([vec![0], vec![11], vec![22]]);
        let first = inner.next_chunk().unwrap();
        inner.finish_chunk(first);
        assert!(inner.has_pending());
        assert!(handoff(&mut queue, &active, true).is_none());
        queue.push_back(small_urgent.clone());
        queue.push_back(big_urgent.clone());
        active.waiters.store(1, Release);
        assert!(handoff(&mut queue, &active, true).is_none());
        active.waiters.store(0, Release);
        active.required.store(true, Release);
        assert!(handoff(&mut queue, &active, true).is_none());
        active.required.store(false, Release);
        assert!(Arc::ptr_eq(&handoff(&mut queue, &active, true).unwrap(), &big_urgent));
        assert_eq!(queue.len(), 3);
        assert!(Arc::ptr_eq(&queue[0], &other));
        assert!(Arc::ptr_eq(&queue[1], &small_urgent));
        assert!(Arc::ptr_eq(&queue[2], &active));
        assert!(inner.scheduled);
        drop(inner);
        let resumed = queue.pop_back().unwrap();
        let mut inner = held(&resumed.inner);
        for value in [11, 22] {
            let next = inner.next_chunk().unwrap();
            assert_eq!(next, [value]);
            inner.finish_chunk(next);
        }
        assert!(!inner.has_pending());
        assert_eq!(inner.take_finished(), [vec![0], vec![11], vec![22]]);
    }

    #[test]
    fn outgoing_owner_does_not_clear_a_successor_after_handoff() {
        let first = WorkerSlot::new();
        let next = WorkerSlot::new();
        let token = pack_owner(0, first.begin_recording());
        let owner = AtomicU64::new(token);
        let outgoing = OwnerGuard {
            owner: &owner,
            worker: &first,
            token,
        };

        let successor = pack_owner(1, next.begin_recording());
        owner.store(successor, Release);
        let incoming = OwnerGuard {
            owner: &owner,
            worker: &next,
            token: successor,
        };
        drop(outgoing);
        assert_eq!(owner.load(Acquire), successor);
        assert_eq!(first.epoch.load(Acquire), 2);
        assert_eq!(next.epoch.load(Acquire), 1);
        drop(incoming);
        assert_eq!(owner.load(Acquire), 0);
        assert_eq!(next.epoch.load(Acquire), 2);
    }

    #[test]
    fn worker_priority_inheritance_boosts_matching_epoch_and_restores_cleanly() {
        use std::sync::atomic::AtomicI32;

        let slot = WorkerSlot::new();
        held(&slot.ctrl).handle = 0x1234;
        let level = AtomicI32::new(0);
        let calls = AtomicU64::new(0);
        let mock_set = |handle: usize, is_self: bool, above: bool| {
            if handle == 0 && !is_self {
                return false;
            }
            calls.fetch_add(1, Relaxed);
            level.store(i32::from(above), Relaxed);
            true
        };

        // Even epoch (idle): external boost is rejected.
        assert!(!slot.boost_if_epoch_with(0, false, mock_set));
        assert!(!slot.is_boosted());
        assert_eq!(calls.load(Relaxed), 0);

        // Begin recording (epoch 1, odd): external boost succeeds once and is idempotent.
        let ep1 = slot.begin_recording();
        assert_eq!(ep1, 1);
        let packed = pack_owner(3, ep1);
        assert_eq!(unpack_owner(packed), Some((3, 1)));
        assert_eq!(unpack_owner(0), None);
        assert!(slot.boost_if_epoch_with(ep1, false, mock_set));
        assert!(slot.is_boosted());
        assert_eq!(level.load(Relaxed), 1);
        assert_eq!(calls.load(Relaxed), 1);
        // Redundant boost does not repeat the OS call.
        assert!(!slot.boost_if_epoch_with(ep1, true, mock_set));
        assert_eq!(calls.load(Relaxed), 1);

        // End recording (epoch 2, even): restore drops priority back to NORMAL.
        slot.end_recording();
        assert!(slot.ensure_normal_with(mock_set));
        assert!(!slot.is_boosted());
        assert_eq!(level.load(Relaxed), 0);
        assert_eq!(calls.load(Relaxed), 2);
        // Second restore is a lock-free no-op.
        assert!(!slot.ensure_normal_with(mock_set));
        assert_eq!(calls.load(Relaxed), 2);

        // Start a second recording (epoch 3): stale epoch 1 boost is ignored.
        let ep3 = slot.begin_recording();
        assert_eq!(ep3, 3);
        assert!(!slot.boost_if_epoch_with(ep1, false, mock_set));
        assert!(!slot.is_boosted());
        assert_eq!(calls.load(Relaxed), 2);

        // Missing handle rejects non-self external boost, but still allows self boost.
        held(&slot.ctrl).handle = 0;
        assert!(!slot.boost_if_epoch_with(ep3, false, mock_set));
        assert!(!slot.is_boosted());
        assert!(slot.boost_if_epoch_with(ep3, true, mock_set));
        assert!(slot.is_boosted());
        slot.end_recording();
        assert!(slot.ensure_normal_with(mock_set));
        assert_eq!(level.load(Relaxed), 0);
    }

    #[test]
    fn worker_priority_restore_falls_back_to_the_current_thread() {
        let slot = WorkerSlot::new();
        held(&slot.ctrl).handle = 0x1234;
        let ep = slot.begin_recording();
        assert!(slot.boost_if_epoch_with(ep, false, |_, _, _| true));
        slot.end_recording();

        let mut calls = Vec::new();
        assert!(slot.ensure_normal_with(|handle, is_self, above| {
            calls.push((handle, is_self, above));
            handle == 0 && is_self
        }));
        assert_eq!(calls, [(0x1234, true, false), (0, true, false)]);
        assert!(!slot.is_boosted());
        assert!(!held(&slot.ctrl).boosted);
    }

    #[test]
    fn worker_priority_restore_bounds_failed_attempts_and_can_recover() {
        for handle in [0, 0x1234] {
            let slot = WorkerSlot::new();
            held(&slot.ctrl).handle = handle;
            let ep = slot.begin_recording();
            assert!(slot.boost_if_epoch_with(ep, true, |_, _, _| true));
            slot.end_recording();

            let mut calls = 0;
            assert!(!slot.ensure_normal_with(|_, _, _| {
                calls += 1;
                assert!(calls <= 2);
                false
            }));
            assert_eq!(calls, if handle == 0 { 1 } else { 2 });
            assert!(slot.is_boosted());
            assert!(held(&slot.ctrl).boosted);
            assert!(slot.ensure_normal_with(|_, _, _| true));
            assert!(!slot.is_boosted());
        }
    }

    #[test]
    fn worker_priority_inheritance_never_stays_stuck_boosted_under_concurrent_finish() {
        use std::sync::atomic::AtomicI32;

        struct StopBooster<'a>(&'a AtomicBool);
        impl Drop for StopBooster<'_> {
            fn drop(&mut self) {
                self.0.store(true, Release);
            }
        }

        let slot = WorkerSlot::new();
        held(&slot.ctrl).handle = 0x5678;
        let level = AtomicI32::new(0);
        let mock_set = |_handle: usize, _is_self: bool, above: bool| {
            level.store(i32::from(above), Release);
            true
        };
        let owner = AtomicU64::new(0);
        let done = AtomicBool::new(false);

        std::thread::scope(|scope| {
            let booster = scope.spawn(|| {
                while !done.load(Acquire) {
                    if let Some((_, ep)) = unpack_owner(owner.load(Acquire)) {
                        slot.boost_if_epoch_with(ep, false, mock_set);
                    }
                    std::hint::spin_loop();
                }
            });
            // Drop before scope joins the booster, including on assertion panic.
            let stop = StopBooster(&done);
            for _ in 0..4_000 {
                let ep = slot.begin_recording();
                owner.store(pack_owner(0, ep), Release);
                std::hint::spin_loop();
                owner.store(0, Release);
                slot.end_recording();
                slot.ensure_normal_with(mock_set);
                // A stale booster can transiently publish true before rejecting
                // this epoch. Inspect only the state committed under ctrl.
                let ctrl = held(&slot.ctrl);
                assert!(!ctrl.boosted);
                assert!(!slot.is_boosted());
                assert_eq!(level.load(Acquire), 0);
            }
            drop(stop);
            booster.join().unwrap();
        });
        assert!(!slot.is_boosted());
        assert_eq!(level.load(Acquire), 0);
    }

    #[test]
    fn closed_front_releases_its_chunk_buffer_instead_of_hoarding_it() {
        let mut front = Front::default();
        front.begin(0, std::ptr::null());
        assert!(front.words.capacity() >= chunk());
        let recording = front.recording.clone().unwrap();
        held(&recording.inner).scheduled = true;
        front.close();
        assert!(front.words.is_empty());
        assert_eq!(front.words.capacity(), 0);
        assert!(recording.remaining_work() > 0);
    }
}

#[cfg(test)]
mod pool_tests {
    use super::*;

    #[test]
    fn the_pool_keeps_at_most_its_bytes() {
        let mut pool = Pool::new();
        // 1,024 streams grown to the most a stream may be kept at: 48 MiB
        // without the ceiling.
        for _ in 0..1024 {
            pool.keep(&mut Vec::with_capacity(16 * CHUNK));
        }
        assert!(pool.bytes <= POOL_BYTES, "{} bytes kept", pool.bytes);
        assert_eq!(pool.bytes, pool.streams.iter().map(|s| s.capacity() * 8).sum::<usize>());
        // Bigger than a stream is kept at: freed.
        let before = pool.streams.len();
        let mut pool2 = Pool::new();
        pool2.keep(&mut Vec::with_capacity(16 * CHUNK + 1));
        assert!(pool2.streams.is_empty() && pool2.bytes == 0);
        // Taking gives the bytes back, and room for another.
        let mut s = pool.take().expect("a stream kept");
        assert!(s.is_empty());
        assert_eq!(pool.streams.len(), before - 1);
        assert_eq!(pool.bytes, pool.streams.iter().map(|s| s.capacity() * 8).sum::<usize>());
        pool.keep(&mut s);
        assert_eq!(pool.streams.len(), before);
        assert!(pool.bytes <= POOL_BYTES);
    }

    #[test]
    fn only_accepted_streams_transfer_their_storage() {
        let mut pool = Pool::new();
        let mut oversized = vec![7; 16 * CHUNK + 1];
        pool.keep(&mut oversized);
        assert_eq!(oversized.len(), 16 * CHUNK + 1);

        let mut reused = vec![9; CHUNK];
        let storage = reused.as_ptr();
        pool.keep(&mut reused);
        assert_eq!(reused.capacity(), 0);
        let buffer = pool.take().unwrap();
        assert_eq!(buffer.as_ptr(), storage);
        assert!(buffer.is_empty());
        assert_eq!(pool.bytes, 0);
    }

    #[test]
    fn streams_fill_local_slots_before_the_shared_pool_and_skip_oversized_buffers() {
        std::thread::spawn(|| {
            let mut streams = vec![vec![1; 16 * CHUNK + 1], vec![2; CHUNK]];
            let first = streams[1].as_ptr();
            streams.extend((1..TLS_WORDS_MAX).map(|_| vec![3; CHUNK]));
            let shared = Mutex::new(Pool::new());
            let a = vec![4; CHUNK];
            let b = vec![5; 2 * CHUNK];
            let storage = [a.as_ptr(), b.as_ptr()];
            let bytes = (a.capacity() + b.capacity()) * 8;
            streams.extend([a, vec![6; 16 * CHUNK + 1], b]);

            give_back_to(streams, &shared);
            TLS_WORDS.with_borrow(|local| {
                assert_eq!(local.len(), TLS_WORDS_MAX);
                assert_eq!(local[0].as_ptr(), first);
                assert!(local.iter().all(Vec::is_empty));
            });
            let mut pool = shared.into_inner().unwrap();
            assert_eq!(pool.streams.len(), 2);
            assert_eq!(pool.bytes, bytes);
            for ptr in storage.into_iter().rev() {
                let stream = pool.take().unwrap();
                assert!(stream.is_empty());
                assert_eq!(stream.as_ptr(), ptr);
            }
            assert_eq!(pool.bytes, 0);
        })
        .join()
        .unwrap();
    }

    #[test]
    fn streams_of_the_usual_size_are_kept_as_before() {
        let mut pool = Pool::new();
        for _ in 0..2000 {
            pool.keep(&mut Vec::with_capacity(chunk() + 256));
        }
        // The count, not the bytes, is what stops them (5 MiB < 8 MiB).
        assert_eq!(pool.streams.len(), 1024);
        let mut extra = vec![42; CHUNK];
        pool.keep(&mut extra);
        assert_eq!(extra.len(), CHUNK);
        assert!(pool.bytes <= POOL_BYTES);
        while pool.take().is_some() {}
        assert_eq!(pool.bytes, 0);
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    /// Methods of the list table that a list written down may keep as they
    /// are: they do not touch the list's host side, or only for PIX (a
    /// front list has no host list, so its markers are logged only).
    fn kept_as_is() -> [*const (); 6] {
        [
            super::super::list_query as *const (),
            super::super::list_release as *const (),
            object::parent_device as *const (),
            super::super::list_type as *const (),
            super::super::ignored_state as *const (),
            super::super::driver_hint as *const (),
        ]
    }

    /// Every method the list table implements is written down by a list
    /// whose calls are written down, or is one of [`kept_as_is`]: a method
    /// added to the table later and not written down would reach the front
    /// list, which has no host list, and its call would be lost.
    #[test]
    fn every_implemented_list_method_is_written_down_or_kept_on_purpose() {
        let missing = object::d3d12_object(object::missing_table::<LIST, 160>());
        let kept = kept_as_is();
        for newer in [false, true] {
            let plain = super::super::list_table(newer);
            let thin = table(newer);
            for slot in 0..160 {
                if plain[slot] == missing[slot] {
                    assert_eq!(thin[slot], missing[slot], "slot {slot} (newer {newer}) is new in the thin table only");
                    continue;
                }
                if kept.contains(&plain[slot]) {
                    continue;
                }
                assert_ne!(
                    thin[slot], plain[slot],
                    "slot {slot} (newer {newer}): implemented by the list table but not written down (thin::MINE)"
                );
            }
        }
    }
}

#[cfg(test)]
mod chunk_tests {
    use super::*;

    #[test]
    fn appending_during_translation_preserves_order_and_word_addresses() {
        let mut inner = Inner::default();
        inner.chunks.push(vec![0]);
        let first = inner.next_chunk().unwrap();
        let words = first.as_ptr();
        for i in 1..=128 {
            inner.chunks.push(vec![i]);
        }
        inner.finish_chunk(first);
        for i in 1..=128 {
            let next = inner.next_chunk().unwrap();
            assert_eq!(next, [i]);
            inner.finish_chunk(next);
        }
        assert!(inner.next_chunk().is_none());
        let slots = inner.chunks.as_ptr();
        let kept = inner.take_finished();
        assert_eq!(kept.as_ptr(), slots);
        assert_eq!(kept.len(), 129);
        assert_eq!(kept[0].as_ptr(), words);
        assert_eq!(kept[128], [128]);
        assert!(inner.chunks.is_empty());
        assert_eq!(inner.finished, 0);
    }

    #[test]
    fn close_recycles_only_the_completed_prefix() {
        let mut inner = Inner::default();
        inner.chunks.extend([vec![1], vec![2], vec![3]]);
        let first = inner.next_chunk().unwrap();
        inner.finish_chunk(first);
        assert_eq!(inner.take_finished(), [vec![1]]);
        let second = inner.next_chunk().unwrap();
        assert_eq!(second, [2]);
        inner.finish_chunk(second);
        inner.chunks.push(vec![4]);
        assert_eq!(inner.take_all(), [vec![3], vec![4], vec![2]]);
    }

    #[test]
    fn drop_skips_the_slot_of_a_lost_chunk() {
        let mut inner = Inner::default();
        inner.chunks.extend([vec![1], vec![2], vec![3]]);
        let first = inner.next_chunk().unwrap();
        inner.finish_chunk(first);
        drop(inner.next_chunk().unwrap());
        assert_eq!(inner.take_all(), [vec![3], vec![1]]);
    }

    #[test]
    fn hand_over_counts_nonempty_chunks_across_a_pause() {
        let mut front = Front::default();
        front.begin(0, std::ptr::null());
        let recording = front.recording.clone().unwrap();
        // Reserve the job here so no global worker races either drain.
        held(&recording.inner).scheduled = true;
        let words = front.words.as_ptr();
        front.hand_over();
        front.hand_over();
        assert_eq!(recording.handed.load(Acquire), 1);
        assert!(recording.run(true).is_none());
        assert_eq!(recording.translated.load(Acquire), 1);
        assert!(!recording.done());
        {
            let mut inner = held(&recording.inner);
            assert!(!inner.scheduled && !inner.has_pending());
            assert_eq!(inner.finished, 1);
            assert_eq!(inner.chunks[0].as_ptr(), words);
            assert_eq!(inner.chunks[0][0] & 0xffff, RESET);
            inner.scheduled = true;
        }
        front.close();
        front.close();
        assert_eq!(recording.handed.load(Acquire), 2);
        assert_eq!(recording.translated.load(Acquire), 1);
        assert!(recording.run(false).is_none());
        assert_eq!(recording.translated.load(Acquire), 2);
        assert!(recording.done());
        let inner = held(&recording.inner);
        assert!(inner.closed && !inner.scheduled);
        assert!(inner.chunks.is_empty());
        assert_eq!(inner.finished, 0);
    }
}

#[cfg(test)]
mod table_lock_tests {
    use super::*;

    /// No lock of table `i` is held for writing.
    fn free(i: usize) -> bool {
        LOCKS[i][..lanes()].iter().all(|s| s.0.try_read().is_ok())
    }

    #[test]
    fn a_rewrite_covers_the_inline_lane_and_every_worker_until_drop() {
        const TABLE: usize = 23;
        let rewrite = Rewriting::begin();
        table_writing(TABLE as u32);
        table_writing(TABLE as u32);
        assert_eq!(HELD.with_borrow(Vec::len), lanes());
        for shard in &LOCKS[TABLE][..lanes()] {
            assert!(matches!(shard.0.try_read(), Err(std::sync::TryLockError::WouldBlock)));
        }
        drop(rewrite);
        assert!(free(TABLE));
        assert!(HELD.with_borrow(Vec::is_empty));
    }

    #[test]
    fn a_rewrite_keeps_draws_from_the_tables_it_writes_and_no_others() {
        // Outside a rewrite nothing is taken.
        table_writing(6);
        assert!(free(6));
        let rewrite = Rewriting::begin();
        assert!(free(6) && free(9));
        table_writing(6);
        table_writing(6);
        assert!(!free(6) && free(9));
        // A second table of the same rewrite (a block's setter binding another).
        table_writing(9);
        assert!(!free(6) && !free(9));
        drop(rewrite);
        assert!(free(6) && free(9) && !rewriting());
    }
}

#[cfg(test)]
mod upload_tests {
    use super::super::*;

    pub(super) fn closed_list() -> Box<List> {
        let mut list = boxed(0, std::ptr::null(), Made::Front);
        list.object = Object::new(&NEWER_LIST_FUNCTIONS);
        list.thin.get_mut().unwrap().closed = true;
        list
    }

    /// A list closed (or never recorded) still gets a block, aligned and
    /// kept until its next reset, as without the deferral: the title reads
    /// through the pointer it is given.
    #[test]
    fn a_closed_list_still_gets_an_upload_block() {
        let mut list = closed_list();
        let this: This = (&raw mut *list).cast_const().cast();
        let place = super::allocate_upload(this, 100, 256);
        assert!(!place.is_null());
        assert_eq!(place as usize % 256, 0);
        // SAFETY: 100 bytes were handed out.
        unsafe { std::ptr::write_bytes(place, 0xab, 100) };
        assert_eq!(list.thin.get_mut().unwrap().unrecorded.len(), 1);
        assert!(list.thin.get_mut().unwrap().words.is_empty(), "nothing is written down on a closed list");
    }

    #[test]
    fn reset_and_drop_release_only_unhanded_uploads() {
        use super::{Front, Upload, UPLOAD, RESET};
        use std::sync::Arc;

        let owners = Arc::new(());
        let record = |front: &mut Front| {
            let upload = Box::new(Upload {
                block: vec![0; 64],
                place: 0,
                size: 64,
                _lifetime: Some(owners.clone()),
            });
            front.put(UPLOAD, &[Box::into_raw(upload) as u64]);
        };
        let mut front = Front::default();
        front.begin(0, std::ptr::null());
        record(&mut front);
        // A payload can look like an upload header. Only visit command boundaries.
        front.put(RESET, &[UPLOAD | (1 << 16), 0]);
        record(&mut front);
        assert_eq!(Arc::strong_count(&owners), 3);
        front.begin(0, std::ptr::null());
        assert_eq!(Arc::strong_count(&owners), 1);
        record(&mut front);
        drop(front);
        assert_eq!(Arc::strong_count(&owners), 1);
    }

    #[test]
    fn a_worker_still_owns_uploads_after_the_front_is_dropped() {
        let mut list = closed_list();
        list.thin.get_mut().unwrap().begin(0, std::ptr::null());
        let recording = list.thin.get_mut().unwrap().recording.clone().unwrap();
        super::held(&recording.inner).scheduled = true;
        let this: This = (&raw mut *list).cast_const().cast();
        let place = super::allocate_upload(this, 64, 16);
        assert!(!place.is_null());
        list.thin.get_mut().unwrap().hand_over();
        drop(list);
        // No worker was scheduled. Only this drain can take the upload.
        assert!(recording.run(false).is_none());
        assert_eq!(recording.translated.load(std::sync::atomic::Ordering::Acquire), 1);
        let back = recording.back();
        assert!(!back.is_null());
        let back = locked_recording(back);
        let blocks = &back.uploads;
        assert!(blocks.iter().any(|block| {
            let range = block.as_ptr_range();
            range.contains(&place.cast_const()) && range.end as usize - place as usize >= 64
        }));
    }

    #[test]
    fn deferred_recording_pins_com_objects_until_drop() {
        use std::sync::atomic::{AtomicBool, Ordering};
        #[repr(C)]
        struct Dummy {
            object: Object,
            dropped: *const AtomicBool,
        }
        impl Drop for Dummy {
            fn drop(&mut self) {
                unsafe { (*self.dropped).store(true, Ordering::SeqCst) };
            }
        }
        extern "system" fn dummy_release(this: This) -> u32 {
            object::release_boxed::<Dummy>(this)
        }
        static DUMMY_TABLE: Table<8> = {
            let mut f = object::missing_table::<{ object::PIPELINE }, 8>();
            f[2] = dummy_release as *const ();
            Table(f)
        };

        let dropped = AtomicBool::new(false);
        let dummy = Box::into_raw(Box::new(Dummy {
            object: Object::new(&DUMMY_TABLE),
            dropped: &dropped,
        }))
        .cast_const()
        .cast::<Object>();
        object::add_ref(dummy); // title's initial ref = 1

        let mut list = closed_list();
        let this: This = (&raw mut *list).cast_const().cast();
        // Closed list must not retain.
        list.thin.get_mut().unwrap().retain(dummy);
        assert!(list.thin.get_mut().unwrap().refs.is_empty());

        // Begin a recording and bind `dummy` as pipeline.
        list.thin.get_mut().unwrap().begin(0, dummy);
        // Repeated consecutive bind is deduplicated (still 1 retained ref).
        super::set_pipeline(this, dummy);
        assert_eq!(list.thin.get_mut().unwrap().refs.len(), 1);

        // Simulate title releasing its own reference while the deferred recording is still live!
        assert_eq!(dummy_release(dummy), 1);
        assert!(!dropped.load(Ordering::SeqCst), "recording must keep COM object alive");

        // Leaving/dropping the recording must release the pinned ref and free `Dummy`.
        list.thin.get_mut().unwrap().leave();
        assert!(dropped.load(Ordering::SeqCst), "pinned COM object must be released when recording ends");
    }

    #[test]
    fn idle_back_drops_borrow_pins_without_retiring_queued_work() {
        let lease = || {
            Arc::new(HostLease {
                host: None,
                ran: false.into(),
            })
        };
        let queued = lease();
        let completed = lease();
        let done = Arc::downgrade(&completed);
        let mut back = closed_list();
        let list = back.recorded.get_mut().unwrap();
        list.taken = true;
        list.pins.extend([completed, Arc::clone(&queued)]);

        assert_eq!(super::retire_back(list), None);
        assert!(done.upgrade().is_none());
        assert_eq!(Arc::strong_count(&queued), 1);
        assert!(list.pins.is_empty());
    }

    #[test]
    fn idle_back_discards_undetached_parts_and_uploads() {
        let mut back = closed_list();
        let list = back.recorded.get_mut().unwrap();
        let host = Arc::new(HostLease {
            host: None,
            ran: false.into(),
        });
        let part = Arc::downgrade(&host);
        list.earlier.push(Part {
            waits: Vec::new(),
            host,
        });
        list.uploads.push(vec![42; 4096]);
        list.gate.push(ValueWait {
            address: 0,
            comparison: 8,
            reference: 0,
            mask: None,
        });

        assert_eq!(super::retire_back(list), None);
        assert!(part.upgrade().is_none());
        assert!(list.earlier.is_empty());
        assert!(list.uploads.is_empty());
        assert!(list.gate.is_empty());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires an isolated D3D12 device and empty back-list pools"]
    fn idle_back_reopens_after_abandonment_and_detach() {
        use std::ptr::{NonNull, null};
        let allocator = NonNull::<u64>::dangling().as_ptr().cast_const().cast();
        for kind in [0, 2] {
            let back = super::back_list(kind);
            let mut recording = super::Recording::new(kind);
            recording.inner.get_mut().unwrap().back = back as usize;
            assert_eq!(reset(back, allocator, null()), S_OK);
            assert!(!allocate_upload(back, 256, 16).is_null());
            assert!(!locked_recording(back).host.as_ref().unwrap().released());
            drop(recording);

            let reused = super::back_list(kind);
            let mut recording = super::Recording::new(kind);
            recording.inner.get_mut().unwrap().back = reused as usize;
            assert_eq!(back, reused);
            {
                let list = locked_recording(reused);
                assert!(list.uploads.is_empty());
                assert!(list.host.as_ref().unwrap().released());
            }
            assert_eq!(reset(reused, allocator, null()), S_OK);
            close(reused);
            recording.inner.get_mut().unwrap().closed = true;
            assert_eq!(host_lists_of(reused).len(), 1);
            let (queued, _) = detach(&[reused]);
            assert_eq!(queued.len(), 1);
            assert_eq!(Arc::strong_count(&queued[0].host), 2);
            drop(recording);
            assert_eq!(Arc::strong_count(&queued[0].host), 1);
            assert!(!queued[0].host.released());
        }
    }

    #[test]
    fn backs_cache_is_tightly_bounded_well_below_whiskey() {
        // Direct + compute back-list cache stays <= 96 total (NOT Whiskey's 512)
        // so idle back-lists cannot hoard Bind/upload VRAM.
        assert!(super::BACKS_MOST <= 48);
        assert!(super::BACKS_MOST * 2 <= 96);
    }

    #[test]
    fn concurrent_thin_handoff_detach_and_tables_done_share_one_recording() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let mut back = closed_list();
        let data = back.recorded.get_mut().unwrap();
        data.uploads.push(vec![42]);
        data.state.set_quad_mask(0x1234);
        let addr = (&raw mut *back) as usize;
        let mut front = closed_list();
        front.object = Object::new(&THIN_FUNCTIONS);
        let recording = Arc::new(super::Recording::new(0));
        // Publish a completed, fixture-owned back without putting it in
        // the worker pool. Both lists live until all submitters have joined.
        recording.back_ptr.store(addr, Ordering::Release);
        recording.done.store(true, Ordering::Release);
        front.thin.get_mut().unwrap().recording = Some(recording);
        let title = (&raw mut *front) as usize;
        let barrier = std::sync::Barrier::new(4);
        let transfers = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for worker in 0..4 {
                let barrier = &barrier;
                let transfers = &transfers;
                scope.spawn(move || {
                    barrier.wait();
                    for _ in 0..64 {
                        let lists = super::submitted(&[title as This, title as This]);
                        assert_eq!(lists, [addr as This; 2]);
                        assert_eq!(super::submitted_as(title as This), addr as This);
                        if worker < 2 {
                            tables_done(&lists);
                            continue;
                        }
                        if worker == 2 {
                            assert!(detach(&lists).0.is_empty());
                        } else {
                            assert!(detach_parts(&lists).is_empty());
                        }
                        // A hostless fixture cannot swap a D3D12 list. Exercise
                        // the same payload transfer under the production guard.
                        let (uploads, _state) = locked_recording(lists[0]).take_payload();
                        if !uploads.is_empty() {
                            assert_eq!(uploads, [vec![42]]);
                            transfers.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        assert!(front.thin.get_mut().unwrap().submitted);
        assert_eq!(transfers.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn sharded_list_counters_and_direct_translate_accumulate_draws_and_dispatches() {
        // Keep the unwind check in this test so no parallel counter drain
        // can consume its increments.
        let _ = super::super::take_counts();
        let unwound = std::panic::catch_unwind(|| {
            let _counts = ChunkCounts { draws: 7, dispatches: 3 };
            panic!("interrupted translation");
        });
        assert!(unwound.is_err());
        let (draws, dispatches) = super::super::take_counts();
        assert!(draws >= 7 && dispatches >= 3);

        let barrier = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let mut front_list = closed_list();
                    front_list.thin.get_mut().unwrap().begin(0, std::ptr::null());
                    let front_this: This = (&raw mut *front_list).cast_const().cast();
                    super::draw(front_this, 3, 1, 0, 0);
                    super::draw_indexed(front_this, 6, 1, 0, 0, 0);
                    super::dispatch_mesh(front_this, 2, 1, 1);
                    super::dispatch(front_this, 4, 1, 1);
                    super::dispatch_x(front_this, 64, 1, 1, super::super::USE_THREAD_DIMENSIONS);
                    let stream = std::mem::take(&mut front_list.thin.get_mut().unwrap().words);

                    let mut back = closed_list();
                    let back_this: This = (&raw mut *back).cast_const().cast();
                    let abandoned = std::sync::atomic::AtomicBool::new(false);

                    barrier.wait();
                    let (calls, closed) = super::translate(back_this, &stream, &abandoned);
                    assert_eq!(calls, 6); // RESET + 3 draws + 2 dispatches
                    assert!(!closed);
                });
            }
        });
        let (draws, dispatches) = super::super::take_counts();
        assert!(draws >= 12, "expected at least 12 sharded draws across 4 threads, got {draws}");
        assert!(dispatches >= 8, "expected at least 8 sharded dispatches across 4 threads, got {dispatches}");
    }

    #[test]
    fn stack_barrier_groups_round_trips_inline_and_spilled_batches() {
        for group_count in [1usize, 4, 8, 12] {
            let mut list = closed_list();
            list.thin.get_mut().unwrap().begin(0, std::ptr::null());
            list.thin.get_mut().unwrap().words.clear();
            let this: This = (&raw mut *list).cast_const().cast();

            let global_recs: Vec<[u32; 4]> = (0..group_count)
                .map(|i| [i as u32, (i as u32) + 1, 0x10, 0x20])
                .collect();
            let groups: Vec<super::Group> = global_recs
                .iter()
                .map(|rec| super::Group {
                    kind: 0, // global barrier (16 bytes)
                    count: 1,
                    records: rec.as_ptr().cast(),
                })
                .collect();
            super::barrier_groups(this, group_count as u32, groups.as_ptr().cast());
            let stream = std::mem::take(&mut list.thin.get_mut().unwrap().words);

            let cmds: Vec<_> = super::commands(&stream).collect();
            assert_eq!(cmds.len(), 1);
            let (op, w) = cmds[0];
            assert_eq!(op, super::BARRIER_GROUPS);
            assert_eq!(w[0], group_count as u64);
            assert_eq!(w[1], 1);
            for k in 0..group_count {
                let head = w[2 + k];
                assert_eq!(head as u32, 0);
                assert_eq!((head >> 32) as u32, 1);
            }

            // Translate on a hostless back list (verifies SmallVec decode without panic/OOB).
            let mut back = closed_list();
            let back_this: This = (&raw mut *back).cast_const().cast();
            let abandoned = std::sync::atomic::AtomicBool::new(false);
            let (calls, closed) = super::translate(back_this, &stream, &abandoned);
            assert_eq!(calls, 1);
            assert!(!closed);
        }
    }
}
