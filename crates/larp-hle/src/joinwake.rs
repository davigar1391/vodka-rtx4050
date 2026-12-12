//! `LARP_JOIN_WAKE=0|report|1|all` (default `1` on known build; set `0` or `off` to disable):
//! when the title's main thread enters a task-graph join (`TaskGraph_WaitAndReset` 0x145098940)
//! whose graph is not done, sleeping job workers are woken for the work queued in their pools,
//! instead of leaving that work stranded until Windows schedules a previously-signaled worker.
//!
//! Ported as a standalone, byte-verified module from GimzzyLarp V4 (`joinwake.rs` +
//! `graphnodes.rs`'s `TaskGraph_WaitAndReset` entry hook).
//!
//! Only the title's main thread acts (learned at its world join, `World_JoinGraphUpdate`
//! 0x14067b774); joins made by job workers are not touched. All 8 code sites are compared
//! byte-for-byte before any hook is installed.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_loader::callhook::{self, Regs};

const KNOWN_BLAKE3: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Off,
    Report,
    Queued,
    All,
}

impl Mode {
    fn text(self) -> &'static str {
        match self {
            Mode::Off => "0",
            Mode::Report => "report",
            Mode::Queued => "1",
            Mode::All => "all",
        }
    }
    fn wakes(self) -> bool {
        matches!(self, Mode::Queued | Mode::All)
    }
}

/// `LARP_JOIN_WAKE` (default `1` = `Queued`; `0`/`off` disables; `report` measures only; `all` wakes all).
fn requested() -> Mode {
    match std::env::var("LARP_JOIN_WAKE").ok().as_deref().map(str::trim) {
        None | Some("") | Some("1") | Some("on") | Some("true") => Mode::Queued,
        Some("0") | Some("off") | Some("false") => Mode::Off,
        Some("report") => Mode::Report,
        Some("all") => Mode::All,
        Some(other) => {
            tracing::warn!("join wake (LARP_JOIN_WAKE={other}): not 0, report, 1 or all; nothing placed");
            Mode::Off
        }
    }
}

// ---- places (image offsets for retail build b99f876b74d4a77f) ----

const WAIT_RESET: usize = 0x0509_8940;
const WAIT_RESET_PROLOGUE: [u8; 5] = [0x56, 0x48, 0x83, 0xec, 0x20];

const WAIT_END: usize = 0x0509_8990;
const WAIT_END_BYTES: [u8; 7] = [0xc7, 0x41, 0x48, 0x00, 0x00, 0x00, 0x00];
const WAIT_END_AFTER: [u8; 2] = [0xeb, 0xb3];

const CREATE_POOL: usize = 0x0582_cab0;
const CREATE_POOL_BYTES: [u8; 21] =
    [0x89, 0xc8, 0x49, 0x89, 0xd0, 0x89, 0xca, 0x48, 0x8d, 0x0d, 0x42, 0x32, 0x99, 0x01, 0x48, 0xc1, 0xe0, 0x06, 0x48, 0x01, 0xc1];
const POOL_POP: usize = 0x04d9_d9f0;
const POOL_POP_BYTES: [u8; 33] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x63, 0x79, 0x18, 0x48, 0x85, 0xff, 0x78, 0x44, 0x48, 0x69, 0xdf, 0x08, 0x60, 0x00,
    0x00, 0x48, 0x89, 0xce, 0x48, 0xff, 0xc7, 0x48, 0x8b, 0x4e, 0x08,
];
const QUEUE_EMPTY: usize = 0x04d9_da50;
const QUEUE_EMPTY_BYTES: [u8; 11] = [0x8b, 0x01, 0x8b, 0x49, 0x04, 0x39, 0xc8, 0x0f, 0x94, 0xc0, 0xc3];
const QUEUE_POP: usize = 0x04d9_da60;
const QUEUE_POP_BYTES: [u8; 15] = [0x8b, 0x41, 0x04, 0x41, 0x89, 0xc0, 0x89, 0xc2, 0x41, 0x81, 0xe0, 0xff, 0x07, 0x00, 0x00];
const SIGNAL_PENDING: usize = 0x04da_4200;
const SIGNAL_BYTES: [u8; 60] = [
    0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x89, 0xd6, 0x48, 0x89, 0xcf, 0x83, 0xc6, 0x0f, 0xc1, 0xee,
    0x04, 0x89, 0xf2, 0xe8, 0x28, 0x00, 0x00, 0x00, 0x2b, 0x77, 0x14, 0x85, 0xf6, 0x7e, 0x09, 0x48,
    0x8b, 0x4f, 0x28, 0x48, 0x85, 0xc9, 0x75, 0x07, 0x48, 0x83, 0xc4, 0x28, 0x5f, 0x5e, 0xc3, 0x89,
    0xf2, 0x48, 0x83, 0xc4, 0x28, 0x5f, 0x5e, 0xe9, 0x04, 0x00, 0x00, 0x00,
];
const WAKE_WORKERS: usize = 0x04da_4240;
const WAKE_BYTES: [u8; 150] = [
    0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x20, 0x8b, 0x71, 0x14, 0x48, 0x85, 0xf6,
    0x74, 0x79, 0x48, 0x8b, 0x01, 0x39, 0xf2, 0x49, 0x89, 0xf0, 0x0f, 0x4d, 0xd6, 0x49, 0xc1, 0xe0,
    0x06, 0x45, 0x31, 0xc9, 0x66, 0x66, 0x66, 0x2e, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x46, 0x8b, 0x54, 0x08, 0x10, 0x49, 0x83, 0xc1, 0x40, 0x44, 0x29, 0xd2, 0x4d, 0x39, 0xc8, 0x75,
    0xef, 0x85, 0xd2, 0x7e, 0x46, 0xbf, 0x01, 0x00, 0x00, 0x00, 0xbb, 0x10, 0x00, 0x00, 0x00, 0x48,
    0x8b, 0x01, 0x44, 0x8b, 0x04, 0x18, 0x45, 0x85, 0xc0, 0x75, 0x20, 0xc7, 0x04, 0x18, 0x01, 0x00,
    0x00, 0x00, 0xff, 0xca, 0x49, 0x89, 0xce, 0x48, 0x8b, 0x44, 0x18, 0x08, 0x89, 0xd5, 0x48, 0x89,
    0xc1, 0xe8, 0x7a, 0x16, 0x26, 0xfb, 0x4c, 0x89, 0xf1, 0x89, 0xea, 0x48, 0x39, 0xf7, 0x73, 0x0b,
    0x48, 0xff, 0xc7, 0x48, 0x83, 0xc3, 0x40, 0x85, 0xd2, 0x7f, 0xc4, 0x48, 0x83, 0xc4, 0x20, 0x5b,
    0x5d, 0x5f, 0x5e, 0x41, 0x5e, 0xc3,
];

/// The four pool objects (0x40 each) from 0x1471bfd00.
const POOLS: usize = 0x071b_fd00;
const POOL_STRIDE: usize = 0x40;
/// The world join's return address (call at 0x14067b774): the main thread.
const MAIN_JOIN_RET: u64 = 0x0067_b779;

// ---- state ----

static MODE: AtomicU32 = AtomicU32::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static POOLS_OK: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static MAIN_TID: AtomicU32 = AtomicU32::new(0);
static MARK_MS: AtomicU64 = AtomicU64::new(12);
static TICKS_PER_MS: AtomicU64 = AtomicU64::new(1);
static SEEN_MADE: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];

struct Counters {
    joins: AtomicU64,
    queued0: AtomicU64,
    queued_any: AtomicU64,
    could_help: AtomicU64,
    wake_calls: AtomicU64,
    woken: [AtomicU64; 2],
    woken_spill: AtomicU64,
    would_wake: AtomicU64,
    under_woke: AtomicU64,
    over_woke: AtomicU64,
    under_not: AtomicU64,
    over_not: AtomicU64,
    ticks: AtomicU64,
    ended: AtomicU64,
    longest: AtomicU64,
    bad_pool: AtomicU64,
    bad_link: AtomicU64,
    nested: AtomicU64,
    before_main: AtomicU64,
}

static C: Counters = Counters {
    joins: AtomicU64::new(0),
    queued0: AtomicU64::new(0),
    queued_any: AtomicU64::new(0),
    could_help: AtomicU64::new(0),
    wake_calls: AtomicU64::new(0),
    woken: [AtomicU64::new(0), AtomicU64::new(0)],
    woken_spill: AtomicU64::new(0),
    would_wake: AtomicU64::new(0),
    under_woke: AtomicU64::new(0),
    over_woke: AtomicU64::new(0),
    under_not: AtomicU64::new(0),
    over_not: AtomicU64::new(0),
    ticks: AtomicU64::new(0),
    ended: AtomicU64::new(0),
    longest: AtomicU64::new(0),
    bad_pool: AtomicU64::new(0),
    bad_link: AtomicU64::new(0),
    nested: AtomicU64::new(0),
    before_main: AtomicU64::new(0),
};

thread_local! {
    /// The join this thread is in: graph, start (ticks), 1 if we woke someone.
    static OPEN: Cell<(u64, u64, u64)> = const { Cell::new((0, 0, 0)) };
}

#[inline]
fn tsc() -> u64 {
    // SAFETY: RDTSC has no preconditions on x86_64.
    unsafe { core::arch::x86_64::_rdtsc() }
}

fn mode() -> Mode {
    match MODE.load(Relaxed) {
        1 => Mode::Report,
        2 => Mode::Queued,
        3 => Mode::All,
        _ => Mode::Off,
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct PoolState {
    n: u32,
    busy: u32,
    queued: u32,
}

fn pool_addr(i: usize) -> usize {
    BASE.load(Relaxed) + POOLS + i * POOL_STRIDE
}

fn queued_from(cursors: &[(u32, u32)]) -> u32 {
    cursors.iter().map(|&(push, pop)| push.wrapping_sub(pop)).filter(|&d| d <= 2048).sum()
}

fn state(i: usize) -> Option<PoolState> {
    if !POOLS_OK.load(Relaxed) || i > 3 {
        return None;
    }
    let p = pool_addr(i);
    // SAFETY: pool objects live in image .data (verified at install); arrays are created at process init.
    unsafe {
        let workers = (p as *const usize).read_volatile();
        let queues = ((p + 8) as *const usize).read_volatile();
        let index = ((p + 0x10) as *const u32).read_volatile();
        let n = ((p + 0x14) as *const u32).read_volatile();
        let levels = ((p + 0x18) as *const i32).read_volatile();
        if workers == 0 || queues == 0 || index as usize != i || !(1..=64).contains(&n) || !(0..16).contains(&levels) {
            return None;
        }
        let busy = (0..n as usize).map(|k| ((workers + k * 0x40 + 0x10) as *const u32).read_volatile().min(1)).sum();
        let mut cursors = [(0u32, 0u32); 16];
        for (l, c) in cursors.iter_mut().enumerate().take(levels as usize + 1) {
            let q = queues + l * 0x6008;
            *c = ((q as *const u32).read_volatile(), ((q + 4) as *const u32).read_volatile());
        }
        Some(PoolState { n, busy, queued: queued_from(&cursors[..levels as usize + 1]) })
    }
}

type WakeFn = unsafe extern "C" fn(u64, u32);

fn title_wake(pool: usize, ask: u32) {
    // SAFETY: `Job_PoolWakeWorkers` bytes were verified at install; `pool` was validated by `state()`.
    unsafe {
        let f: WakeFn = std::mem::transmute::<usize, WakeFn>(BASE.load(Relaxed) + WAKE_WORKERS);
        f(pool as u64, ask);
    }
}

unsafe extern "C" fn wait_entered(regs: *mut Regs) {
    if !ACTIVE.load(Relaxed) {
        return;
    }
    let t = tsc();
    // SAFETY: `callhook`'s saved registers.
    let (graph, ret) = unsafe { ((*regs).rcx, (*regs).ret) };
    if graph == 0 {
        return;
    }
    // SAFETY: `graph` is the title's task graph (at least 0x5b8 bytes); +0x48 and +0xb0 are valid u32 fields.
    let (count, nodes) = unsafe {
        (
            ((graph + 0x48) as *const u32).read_unaligned(),
            ((graph + 0xb0) as *const u32).read_unaligned(),
        )
    };
    let ret_off = ret.wrapping_sub(BASE.load(Relaxed) as u64);
    entered(graph, ret_off, count, nodes, t);
}

fn entered(graph: u64, ret_off: u64, count: u32, nodes: u32, t: u64) {
    // SAFETY: Win32 thread ID query.
    let tid = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    let main = MAIN_TID.load(Relaxed);
    if main == 0 {
        if ret_off == MAIN_JOIN_RET {
            MAIN_TID.store(tid, Relaxed);
        } else {
            if count != 0 && nodes != 0 {
                C.before_main.fetch_add(1, Relaxed);
            }
            return;
        }
    } else if main != tid {
        return;
    }
    if count == 0 || nodes == 0 {
        return;
    }
    let m = mode();
    let plan: [(usize, u32); 3] = std::panic::catch_unwind(|| {
        C.joins.fetch_add(1, Relaxed);
        if OPEN.try_with(|o| o.get().0).unwrap_or(0) != 0 {
            C.nested.fetch_add(1, Relaxed);
        }
        let mut plan = [(0usize, 0u32); 3];
        let s: [Option<PoolState>; 2] = [state(0), state(1)];
        for i in 0..2 {
            if s[i].is_some() {
                SEEN_MADE[i].store(true, Relaxed);
            } else if SEEN_MADE[i].load(Relaxed) {
                C.bad_pool.fetch_add(1, Relaxed);
            }
        }
        if s[0].is_some_and(|p| p.queued > 0) {
            C.queued0.fetch_add(1, Relaxed);
        }
        if s.iter().flatten().any(|p| p.queued > 0) {
            C.queued_any.fetch_add(1, Relaxed);
        }
        if s.iter().flatten().any(|p| p.queued > 0 && p.busy < p.n) {
            C.could_help.fetch_add(1, Relaxed);
        }
        for i in 0..2 {
            if let Some(p) = s[i] {
                let ask = match m {
                    Mode::All => p.n,
                    _ => (p.busy + p.queued).min(p.n),
                };
                let wake = ask.saturating_sub(p.busy);
                if m == Mode::Report {
                    C.would_wake.fetch_add(u64::from((p.busy + p.queued).min(p.n).saturating_sub(p.busy)), Relaxed);
                } else if wake > 0 {
                    plan[i] = (pool_addr(i), ask);
                    C.woken[i].fetch_add(u64::from(wake), Relaxed);
                }
            }
        }
        if m == Mode::Queued
            && let Some(p) = s[0]
        {
            let excess = (p.busy + p.queued).saturating_sub(p.n);
            if excess > 0 {
                // SAFETY: pool 0 verified by `state()`.
                let link = unsafe { ((pool_addr(0) + 0x28) as *const usize).read_volatile() };
                if link != 0 {
                    match (0..4).find(|&k| pool_addr(k) == link) {
                        Some(k) if k != 0 => {
                            if let Some(q) = state(k) {
                                let ask = (q.busy + excess).min(q.n);
                                let wake = ask.saturating_sub(q.busy);
                                if wake > 0 {
                                    if k == 1 && plan[1].0 != 0 {
                                        plan[1].1 = plan[1].1.max(ask);
                                    } else {
                                        plan[2] = (link, ask);
                                    }
                                    C.woken_spill.fetch_add(u64::from(wake), Relaxed);
                                }
                            } else {
                                C.bad_pool.fetch_add(1, Relaxed);
                            }
                        }
                        Some(_) => {}
                        None => {
                            C.bad_link.fetch_add(1, Relaxed);
                        }
                    }
                }
            }
        }
        plan
    })
    .unwrap_or([(0, 0); 3]);

    let mut woke = 0u64;
    if m.wakes() {
        for &(pool, ask) in plan.iter().filter(|p| p.0 != 0) {
            C.wake_calls.fetch_add(1, Relaxed);
            title_wake(pool, ask);
            woke = 1;
        }
    }
    let _ = OPEN.try_with(|o| o.set((graph, t, woke)));
}

unsafe extern "C" fn ended(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers.
    let graph = unsafe { (*regs).rcx };
    let Ok(open) = OPEN.try_with(Cell::get) else { return };
    if open.0 == 0 || open.0 != graph {
        return;
    }
    let _ = OPEN.try_with(|o| o.set((0, 0, 0)));
    let t = tsc();
    let _ = std::panic::catch_unwind(|| {
        let d = t.saturating_sub(open.1);
        let over = d >= MARK_MS.load(Relaxed) * TICKS_PER_MS.load(Relaxed).max(1);
        let c = match (open.2 != 0, over) {
            (true, false) => &C.under_woke,
            (true, true) => &C.over_woke,
            (false, false) => &C.under_not,
            (false, true) => &C.over_not,
        };
        c.fetch_add(1, Relaxed);
        C.ended.fetch_add(1, Relaxed);
        C.ticks.fetch_add(d, Relaxed);
        C.longest.fetch_max(d, Relaxed);
    });
}

unsafe fn verify_pools(base: usize) -> bool {
    BASE.store(base, Relaxed);
    let checks: [(&str, usize, &[u8]); 8] = [
        ("TaskGraph_WaitAndReset", WAIT_RESET, &WAIT_RESET_PROLOGUE),
        ("Job_CreatePoolN", CREATE_POOL, &CREATE_POOL_BYTES),
        ("Job_PoolPop", POOL_POP, &POOL_POP_BYTES),
        ("the queue-empty test", QUEUE_EMPTY, &QUEUE_EMPTY_BYTES),
        ("Job_QueuePop", QUEUE_POP, &QUEUE_POP_BYTES),
        ("Job_PoolSignalPending", SIGNAL_PENDING, &SIGNAL_BYTES),
        ("Job_PoolWakeWorkers", WAKE_WORKERS, &WAKE_BYTES),
        ("TaskGraph_WaitAndReset's end", WAIT_END, &WAIT_END_BYTES),
    ];
    for (what, off, want) in checks {
        // SAFETY: inside mapped title image.
        let found = unsafe { std::slice::from_raw_parts((base + off) as *const u8, want.len()) };
        if found != want {
            tracing::warn!(
                "join wake: {what} at {:#x} did not match expected bytes; nothing placed",
                0x1_4000_0000usize + off
            );
            return false;
        }
    }
    // SAFETY: inside mapped title image.
    let after = unsafe { std::slice::from_raw_parts((base + WAIT_END + WAIT_END_BYTES.len()) as *const u8, 2) };
    if after != WAIT_END_AFTER {
        tracing::warn!("join wake: bytes after 0x145098990 did not match; nothing placed");
        return false;
    }
    POOLS_OK.store(true, Relaxed);
    true
}

/// Installs the task-graph join wake hook on the known retail build before the title runs.
///
/// # Safety
/// `base` is the mapped title image and no title code runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    let mode = requested();
    if mode == Mode::Off {
        tracing::info!("join wake (LARP_JOIN_WAKE=0): disabled");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(KNOWN_BLAKE3) {
        return;
    }
    // SAFETY: mapped image before title execution.
    if !unsafe { verify_pools(base) } {
        return;
    }
    if let Some(v) = std::env::var("LARP_JOIN_WAKE_MS").ok().and_then(|v| v.trim().parse::<u64>().ok()) {
        MARK_MS.store(v.clamp(1, 1000), Relaxed);
    }
    let (t0, i0) = (tsc(), Instant::now());
    std::thread::sleep(Duration::from_millis(20));
    let elapsed_us = (i0.elapsed().as_micros() as u64).max(1);
    TICKS_PER_MS.store(((tsc().wrapping_sub(t0) * 1000) / elapsed_us).max(1), Relaxed);

    // SAFETY: bytes verified above; no title threads running yet.
    if let Err(e) = unsafe { callhook::hook_entry(base + WAIT_END, &WAIT_END_BYTES, ended) } {
        tracing::warn!("join wake: failed to hook join end ({e}); nothing placed");
        return;
    }
    if let Err(e) = unsafe { callhook::hook_entry(base + WAIT_RESET, &WAIT_RESET_PROLOGUE, wait_entered) } {
        tracing::warn!("join wake: failed to hook TaskGraph_WaitAndReset ({e}); nothing placed");
        return;
    }
    MODE.store(
        match mode {
            Mode::Report => 1,
            Mode::Queued => 2,
            Mode::All => 3,
            Mode::Off => 0,
        },
        Relaxed,
    );
    ACTIVE.store(true, Relaxed);
    tracing::info!(
        "join wake (LARP_JOIN_WAKE={}, mark {} ms): active on TaskGraph_WaitAndReset 0x145098940 (main thread only)",
        mode.text(),
        MARK_MS.load(Relaxed),
    );
}
