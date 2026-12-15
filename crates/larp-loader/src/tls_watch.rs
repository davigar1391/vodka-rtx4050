//! A write watch on three words of the title's thread-local block (the
//! diagnostics build only). A title job frees a pointer it reads from one of
//! them and has found a small value there that is no pointer, although the
//! title's own code only stores allocation results in them. The watch names
//! the code that writes such a value. It is a diagnostic, to be deleted once
//! that writer is named.
//!
//! The words are the pointers of three per-thread lists, at +0x188, +0x198
//! and +0x1A8 of the block. A thread watches its own block with debug
//! registers DR0 to DR2 (break on write, 8 bytes, local enable), which it
//! sets itself before title code runs on it ([`arm_this_thread`]): the
//! title's main thread before the title's images attach, and every thread
//! that starts once one is attached, from our TLS callback (`threads`).
//! Threads that were running before the first attach are not watched. A
//! write to this thread's block by another thread does not fire (the
//! registers are per thread), nor does one the kernel makes during a system
//! call (the registers are armed for user mode only).
//!
//! Arming is checked twice: the registers are read back, then each word is
//! written with the value it holds, which must fire the watch once per word.
//!
//! A data breakpoint traps once the writing instruction is done, as a
//! single-step exception whose DR6 names the register that fired. The
//! handler, first in the vectored list, counts each hit; a value that is
//! not zero and is below 0x10000 is no pointer, and the first 16 such writes
//! are logged at once (the process may die soon after) with the instruction
//! pointer and the stack's return addresses.
//!
//! Windows sets a thread's own debug registers through `NtSetContextThread`
//! on the current thread. Wine's ntdll has wineserver write them through
//! ptrace (`PTRACE_POKEUSER`), which ntdll permits for the server with
//! `PR_SET_PTRACER`; that fails when the process is already traced, and the
//! read-back then shows it.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{EXCEPTION_SINGLE_STEP, GetLastError, SetLastError};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, CONTEXT, CONTEXT_DEBUG_REGISTERS_AMD64, EXCEPTION_POINTERS,
    GetThreadContext, SetThreadContext,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, TLS_OUT_OF_INDEXES, TlsAlloc, TlsGetValue, TlsSetValue,
};

use crate::crash::{Aligned16, locate};

/// The watched words' offsets in the title's thread-local block.
const WORDS: [usize; 3] = [0x188, 0x198, 0x1a8];
/// A word below this (and not zero) holds no pointer.
const SMALL: u64 = 0x1_0000;
/// Small-value writes logged in the process.
const LOGGED_SMALL: u32 = 16;

/// DR7 for DR0 to DR2: local enables L0, L1, L2, and for each R/W = 01
/// (data write) and LEN = 10 (8 bytes), at bits 16, 20 and 24.
const DR7_OURS: u64 = 0b01_0101 | (0x999 << 16);
/// Every DR7 bit of DR0 to DR2 (enables, conditions and lengths).
const DR7_MASK: u64 = 0b11_1111 | (0xfff << 16);
/// DR6's BS bit: a single step (trap flag), which is not ours.
const DR6_STEP: u64 = 1 << 14;
/// `CONTEXT_DEBUG_REGISTERS` without the architecture bit.
const CONTEXT_DEBUG: u32 = 0x10;

const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
const EXCEPTION_CONTINUE_EXECUTION: i32 = -1;

// A thread's state, in a dynamic TLS slot of its own: the low three bits
// say how far arming got, bit 3 that a small value was written, and the
// hits on each word are counted in 20 bits from `COUNT_SHIFT`. Not in a
// Rust thread-local: our TLS callback puts Rust's static block back as it
// was after a Rust thread's notices, which would undo what arming wrote.
const STATE: usize = 0b111;
const NONE: usize = 0;
/// Armed; the test writes are running.
const TESTING: usize = 1;
const ARMED: usize = 2;
/// The registers did not read back as set.
const NOT_SET: usize = 3;
/// The registers read back as set, but the test writes did not all fire.
const NOT_FIRING: usize = 4;
const SMALL_SEEN: usize = 1 << 3;
const COUNT_SHIFT: [u32; 3] = [4, 24, 44];
const COUNT_MAX: usize = 0xf_ffff;

/// The dynamic TLS slot holding each thread's state; set when the handler
/// is installed.
static SLOT: OnceLock<u32> = OnceLock::new();

static THREADS_ARMED: AtomicU32 = AtomicU32::new(0);
static THREADS_NOT_SET: AtomicU32 = AtomicU32::new(0);
static THREADS_NOT_FIRING: AtomicU32 = AtomicU32::new(0);
static HITS: AtomicU64 = AtomicU64::new(0);
static SMALL_HITS: AtomicU64 = AtomicU64::new(0);
static LOGGED: AtomicU32 = AtomicU32::new(0);

/// What the watch has done in this process.
#[derive(Clone, Copy, Debug)]
pub struct TlsWatchCounts {
    /// Threads whose registers read back as set and whose test writes fired.
    pub threads_armed: u32,
    /// Threads whose registers did not read back as set.
    pub threads_not_set: u32,
    /// Threads whose registers read back as set but whose test writes did
    /// not all fire.
    pub threads_not_firing: u32,
    /// Writes to the watched words, test writes left out.
    pub hits: u64,
    /// Of those, the writes that left a value that is not zero and is below
    /// 0x10000.
    pub small_hits: u64,
}

/// The watch's counts so far.
pub fn tls_watch_counts() -> TlsWatchCounts {
    TlsWatchCounts {
        threads_armed: THREADS_ARMED.load(Ordering::Relaxed),
        threads_not_set: THREADS_NOT_SET.load(Ordering::Relaxed),
        threads_not_firing: THREADS_NOT_FIRING.load(Ordering::Relaxed),
        hits: HITS.load(Ordering::Relaxed),
        small_hits: SMALL_HITS.load(Ordering::Relaxed),
    }
}

/// Installs the exception handler, at the head of the vectored list; call
/// before any thread arms. Without a free TLS slot nothing is watched.
pub(crate) fn install() {
    // SAFETY: allocates a TLS index of the process.
    let slot = unsafe { TlsAlloc() };
    if slot == TLS_OUT_OF_INDEXES {
        tracing::debug!("TLS write watch: no TLS slot free, nothing is watched");
        return;
    }
    if SLOT.set(slot).is_ok() {
        // SAFETY: the handler only acts on single-step exceptions of
        // registers it set, and lets everything else through.
        unsafe { AddVectoredExceptionHandler(1, Some(on_exception)) };
    }
}

/// This thread's state. Leaves the thread's last error as it was: the
/// handler runs between any two of the title's instructions.
fn state(slot: u32) -> usize {
    // SAFETY: plain reads and writes of the calling thread's own values.
    unsafe {
        let error = GetLastError();
        let state = TlsGetValue(slot).addr();
        SetLastError(error);
        state
    }
}

fn set_state(slot: u32, state: usize) {
    // SAFETY: as in `state`. The slot was set on this thread by arming
    // before the handler writes it, so no allocation happens here.
    unsafe {
        let error = GetLastError();
        TlsSetValue(slot, std::ptr::without_provenance(state));
        SetLastError(error);
    }
}

fn count(state: usize, word: usize) -> usize {
    (state >> COUNT_SHIFT[word]) & COUNT_MAX
}

fn bump(state: usize, word: usize) -> usize {
    if count(state, word) == COUNT_MAX {
        state
    } else {
        state + (1 << COUNT_SHIFT[word])
    }
}

/// The title's thread-local block on this thread, if it has one.
fn title_block() -> Option<usize> {
    crate::tls::title_tls_block()
}

/// Reads the calling thread's debug registers; `None` if that fails.
fn debug_registers() -> Option<Aligned16> {
    // SAFETY: a zeroed CONTEXT is valid; `GetThreadContext` fills the
    // debug-register part of the calling thread's (16-byte aligned) context.
    unsafe {
        let mut context = Aligned16(std::mem::zeroed());
        context.0.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
        (GetThreadContext(GetCurrentThread(), &mut context.0) != 0).then_some(context)
    }
}

/// Watches the three words of this thread's title block, if the title has a
/// block on it; reports a thread whose registers do not take.
pub(crate) fn arm_this_thread() {
    let Some(&slot) = SLOT.get() else { return };
    let Some(block) = title_block() else { return };
    let targets = WORDS.map(|word| (block + word) as u64);
    let set = block.is_multiple_of(8)
        && debug_registers().is_some_and(|mut context| {
            let c = &mut context.0;
            c.ContextFlags = CONTEXT_DEBUG_REGISTERS_AMD64;
            [c.Dr0, c.Dr1, c.Dr2] = targets;
            c.Dr6 = 0;
            c.Dr7 = (c.Dr7 & !DR7_MASK) | DR7_OURS;
            // SAFETY: sets only the debug registers of the calling thread.
            unsafe { SetThreadContext(GetCurrentThread(), c) != 0 }
        })
        && debug_registers().is_some_and(|back| {
            let b = &back.0;
            [b.Dr0, b.Dr1, b.Dr2] == targets && b.Dr7 & DR7_MASK == DR7_OURS
        });
    // SAFETY: a plain query of the calling thread.
    let thread = unsafe { GetCurrentThreadId() };
    if !set {
        set_state(slot, NOT_SET);
        if THREADS_NOT_SET.fetch_add(1, Ordering::Relaxed) == 0 {
            tracing::debug!(
                thread,
                "TLS write watch: the debug registers did not read back as set, this thread is not watched"
            );
        }
        return;
    }
    set_state(slot, TESTING);
    for target in targets {
        let word = target as *mut u64;
        // SAFETY: the word is in this thread's own block, which no other
        // thread writes, and gets back the value it holds.
        unsafe { word.write_volatile(word.read_volatile()) };
    }
    let tested = state(slot);
    if (0..WORDS.len()).all(|word| count(tested, word) == 1) {
        set_state(slot, ARMED);
        if THREADS_ARMED.fetch_add(1, Ordering::Relaxed) == 0 {
            tracing::debug!(thread, block, "TLS write watch: armed (the first thread)");
        }
    } else {
        set_state(slot, NOT_FIRING);
        if THREADS_NOT_FIRING.fetch_add(1, Ordering::Relaxed) == 0 {
            tracing::debug!(
                thread,
                "TLS write watch: the debug registers read back as set, but the test writes did not all fire"
            );
        }
    }
}

unsafe extern "system" fn on_exception(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: the system passes valid exception pointers.
    let (record, context) = unsafe { (&*(*info).ExceptionRecord, &mut *(*info).ContextRecord) };
    if record.ExceptionCode != EXCEPTION_SINGLE_STEP {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let Some(&slot) = SLOT.get() else {
        return EXCEPTION_CONTINUE_SEARCH;
    };
    let mut state = state(slot);
    if matches!(state & STATE, NONE | NOT_SET) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let Some(block) = title_block() else {
        return EXCEPTION_CONTINUE_SEARCH;
    };
    if context.ContextFlags & CONTEXT_DEBUG == 0 {
        // The exception's context lacks the debug registers: they are read
        // and put in it, so that continuing clears DR6 and keeps the rest.
        let Some(registers) = debug_registers() else {
            return EXCEPTION_CONTINUE_SEARCH;
        };
        let r = &registers.0;
        (context.Dr0, context.Dr1, context.Dr2, context.Dr3) = (r.Dr0, r.Dr1, r.Dr2, r.Dr3);
        (context.Dr6, context.Dr7) = (r.Dr6, r.Dr7);
        context.ContextFlags |= CONTEXT_DEBUG_REGISTERS_AMD64;
    }
    let registers = [context.Dr0, context.Dr1, context.Dr2];
    let mut ours = 0;
    for (i, word) in WORDS.into_iter().enumerate() {
        if context.Dr6 & (1 << i) == 0 || registers[i] != (block + word) as u64 {
            continue;
        }
        ours |= 1 << i;
        state = bump(state, i);
        if state & STATE == TESTING {
            continue;
        }
        HITS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the word is in this thread's block, which is live.
        let value = unsafe { ((block + word) as *const u64).read_volatile() };
        if value != 0 && value < SMALL {
            state |= SMALL_SEEN;
            SMALL_HITS.fetch_add(1, Ordering::Relaxed);
            if LOGGED.fetch_add(1, Ordering::Relaxed) < LOGGED_SMALL {
                log_small(word, value, context);
            }
        }
    }
    if ours == 0 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    set_state(slot, state);
    context.Dr6 &= !ours;
    if context.Dr6 & DR6_STEP != 0 {
        // A single step of someone else's as well: theirs to handle.
        return EXCEPTION_CONTINUE_SEARCH;
    }
    EXCEPTION_CONTINUE_EXECUTION
}

/// Logs a write that left a value that is no pointer in a watched word.
fn log_small(word: usize, value: u64, context: &CONTEXT) {
    // SAFETY: a plain query of the calling thread.
    let thread = unsafe { GetCurrentThreadId() };
    let frames: Vec<String> = crate::crash::unwind(*context)
        .into_iter()
        .skip(1)
        .map(|pc| locate(pc as usize))
        .collect();
    tracing::warn!(
        "TLS write watch: thread {thread} wrote {value:#x} to its title block +{word:#x}; \
         the writing instruction is the one before {} (a data breakpoint traps after the \
         write); return addresses: {}",
        locate(context.Rip as usize),
        frames.join(" ")
    );
}

/// Check a word that the crash reporter has already read successfully.
pub(crate) fn watched_small_value(offset: usize, value: u64) -> bool {
    WORDS.contains(&offset) && value != 0 && value < SMALL
}

#[test]
fn only_small_nonzero_values_in_readable_watched_words_trigger_the_report() {
    for offset in (0x180..0x1d0).step_by(8) {
        for value in [0, 1, SMALL - 1, SMALL, u64::MAX] {
            assert_eq!(
                watched_small_value(offset, value),
                matches!(offset, 0x188 | 0x198 | 0x1a8) && (1..SMALL).contains(&value)
            );
        }
    }
}

/// Report what the watch saw on the asserting thread, without rereading TLS.
pub(crate) fn at_assertion(small_now: bool) -> String {
    let Some(&slot) = SLOT.get() else {
        return "  TLS write watch: not installed".into();
    };
    let state = state(slot);
    let armed = match state & STATE {
        NONE => "this thread was never armed",
        TESTING => "this thread was armed, its test writes running",
        ARMED => "this thread was armed",
        NOT_SET => "this thread's debug registers did not read back as set",
        _ => "this thread's debug registers read back as set but its test writes did not fire",
    };
    let hits: Vec<String> = WORDS
        .iter()
        .enumerate()
        .map(|(i, word)| format!("+{word:#x} {}", count(state, i)))
        .collect();
    let seen = state & SMALL_SEEN != 0;
    let mut line = format!(
        "  TLS write watch: {armed}; hits on this thread: {}; small-value write recorded on this thread: {}",
        hits.join(", "),
        if seen { "yes" } else { "no" }
    );
    if small_now && !seen {
        line.push_str(
            "; a word holds a small value no watched write on this thread left: it was written \
             by another thread, by the kernel during a system call (a hardware breakpoint set \
             this way does not fire on a kernel-mode write), or before this thread was armed",
        );
    }
    let c = tls_watch_counts();
    line.push_str(&format!(
        "; in the process: {} threads armed, {} not set, {} not firing, {} hits, {} small",
        c.threads_armed, c.threads_not_set, c.threads_not_firing, c.hits, c.small_hits
    ));
    line
}
