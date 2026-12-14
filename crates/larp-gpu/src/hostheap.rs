//! The layer's own heap (Rust's global allocator, mimalloc) shares the
//! process's address space with the title's `VirtualAlloc` memory, its
//! system heaps and the driver's. Nothing in the system keeps one from the
//! other: a `VirtualFree` the title makes through its import (or one of
//! ours) on an address it no longer owns (released before, its range since
//! handed to mimalloc) takes the pages out from under the layer's live
//! objects. What reads them next faults on memory that is not there
//! (`MEM_FREE`), far from the release that caused it, in whatever the
//! allocator had put there (a crash report of v0.7.0 after 2 h 36 min: an
//! `Arc<bufobj::Object>` of the table of title buffers, read by
//! `shadow::lookup` on a translating thread, its memory released while the
//! table still held it).
//!
//! The binary tells this module how to ask the allocator whether an address
//! lies in one of its pages in use ([`set_check`]: mimalloc's
//! `mi_is_in_heap_region`). [`touches`] answers whether a `VirtualFree`
//! would take any such page; the title's `VirtualFree` (`larp_hle`
//! `modules::vmem`) refuses those, says so with the caller, and counts them
//! ([`refused`]). Releases of the title's own memory go on as before.
//!
//! `LARP_HEAP_CHECKS=1` also checks, at the place the 0.7.0 crash read it,
//! that an object a table holds still lies in the allocator's memory
//! ([`assert_live`]), so a run that reproduces the fault names the object
//! and the table entry instead of faulting on its read (debug builds always
//! check).

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Whether an address lies in a page the allocator has in use.
pub type Check = fn(*const c_void) -> bool;

static CHECK: OnceLock<Check> = OnceLock::new();

/// The allocator's own answer ([`Check`]); set once by the binary, before
/// the title runs. Without it nothing is checked (tools, tests).
pub fn set_check(check: Check) {
    if CHECK.set(check).is_ok() {
        tracing::info!(
            "host heap guard: releases of memory the layer's allocator holds are refused (LARP_HEAP_CHECKS=1 also checks \
             table objects at their reads)"
        );
    }
}

/// The step at which a range is sampled: mimalloc v3's slice (every slice
/// of a page in use maps to its page).
const GRAIN: usize = 64 << 10;

/// Whether `address` lies in a page the allocator has in use. `false` with
/// no check set.
pub fn holds(address: usize) -> bool {
    CHECK.get().is_some_and(|check| check(address as *const c_void))
}

/// Whether any page the allocator has in use lies in `[from, to)`.
pub fn holds_any(from: usize, to: usize) -> bool {
    if CHECK.get().is_none() || from >= to {
        return false;
    }
    let mut at = from & !(GRAIN - 1);
    while at < to {
        if holds(at.max(from)) {
            return true;
        }
        at += GRAIN;
    }
    holds(to - 1)
}

const MEM_DECOMMIT: u32 = 0x4000;
const MEM_RELEASE: u32 = 0x8000;

/// The range `VirtualFree(address, size, kind)` would take: with
/// `MEM_RELEASE` and no size, the whole reservation `address` starts (the
/// system refuses any other address); with a size, `[address, address +
/// size)` (a decommit, or a placeholder's part); a decommit with no size,
/// the rest of the reservation from `address`. `None`: nothing the call
/// could take, or the system would refuse it anyway.
#[cfg(windows)]
fn span(address: usize, size: usize, kind: u32) -> Option<(usize, usize)> {
    use windows_sys::Win32::System::Memory::{MEM_FREE, MEMORY_BASIC_INFORMATION, VirtualQuery};
    if address == 0 || kind & (MEM_DECOMMIT | MEM_RELEASE) == 0 {
        return None;
    }
    if size != 0 {
        return Some((address, address.checked_add(size)?));
    }
    let query = |at: usize| {
        // SAFETY: a zeroed MEMORY_BASIC_INFORMATION is valid; the query reads
        // the address space's bookkeeping, not the memory.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let got = unsafe { VirtualQuery(at as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
        (got != 0 && info.State != MEM_FREE).then_some(info)
    };
    let first = query(address)?;
    let base = first.AllocationBase as usize;
    if kind & MEM_RELEASE != 0 && base != address {
        return None;
    }
    // The reservation's regions, one after another while they are its own.
    let mut end = first.BaseAddress as usize + first.RegionSize;
    while let Some(info) = query(end).filter(|i| i.AllocationBase as usize == base) {
        end = info.BaseAddress as usize + info.RegionSize;
    }
    Some((address, end))
}

#[cfg(not(windows))]
fn span(_: usize, _: usize, _: u32) -> Option<(usize, usize)> {
    None
}

/// Whether `VirtualFree(address, size, kind)` would take pages the
/// allocator has in use. Only the committed parts of the range are asked
/// about: a page the allocator uses is committed, so a large reservation
/// the title committed little of costs little.
pub fn touches(address: usize, size: usize, kind: u32) -> bool {
    if CHECK.get().is_none() {
        return false;
    }
    let Some((from, to)) = span(address, size, kind) else {
        return false;
    };
    committed_held(from, to)
}

/// Whether a page the allocator has in use lies in a committed part of
/// `[from, to)`, by the address space's bookkeeping. Allocates nothing: it
/// runs inside the title's call.
#[cfg(windows)]
fn committed_held(from: usize, to: usize) -> bool {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut at = from;
    while at < to {
        // SAFETY: a zeroed MEMORY_BASIC_INFORMATION is valid; the query reads
        // the address space's bookkeeping, not the memory.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            // Nothing the system can describe: ask about the rest as a whole.
            return holds_any(at, to);
        }
        let end = (info.BaseAddress as usize).saturating_add(info.RegionSize).min(to);
        if end <= at {
            return holds_any(at, to);
        }
        if info.State == MEM_COMMIT && holds_any(at, end) {
            return true;
        }
        at = end;
    }
    false
}

#[cfg(not(windows))]
fn committed_held(from: usize, to: usize) -> bool {
    holds_any(from, to)
}

/// Releases refused ([`touches`]), since the start.
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// Counts a refused release and says it (the first 32 times, then every
/// 1024th): who asked, what, and the range the allocator holds there.
pub fn refused(address: usize, size: usize, kind: u32, caller: &str) {
    let n = REFUSED.fetch_add(1, Relaxed) + 1;
    if n <= 32 || n % 1024 == 0 {
        let (from, to) = span(address, size, kind).unwrap_or((address, address + size));
        tracing::error!(
            address = format_args!("{address:#x}"),
            size = format_args!("{size:#x}"),
            kind = format_args!("{kind:#x}"),
            range = format_args!("{from:#x}..{to:#x}"),
            caller,
            count = n,
            "host heap guard: a VirtualFree over memory the layer's allocator holds was refused (it would have freed \
             live objects of ours; the caller released an address it no longer owns)"
        );
    }
}

/// Refused releases since the start ([`refused`]).
pub fn refused_count() -> u64 {
    REFUSED.load(Relaxed)
}

/// Whether table objects are checked at their reads ([`assert_live`]):
/// always in debug builds, else with `LARP_HEAP_CHECKS=1`.
pub fn checks_objects() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        cfg!(debug_assertions) || std::env::var("LARP_HEAP_CHECKS").is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"))
    })
}

/// With [`checks_objects`]: `object`, about to be read, must lie in the
/// allocator's memory. If it does not, the memory under a live object was
/// taken (a release by someone else, or a corrupted table): the process
/// stops here with `what` (which table, which entry) and the count of
/// refused releases, instead of faulting on the read.
#[track_caller]
pub fn assert_live(object: *const c_void, what: impl FnOnce() -> String) {
    if checks_objects() && CHECK.get().is_some() && !holds(object as usize) {
        let what = what();
        tracing::error!(
            object = format_args!("{:#x}", object as usize),
            refused = refused_count(),
            "host heap guard: an object a table holds is not in the allocator's memory any more: {what}"
        );
        panic!("host heap guard: object {:#x} not in the allocator's memory: {what}", object as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// A stand-in for the allocator: it "holds" `[HEAP_FROM, HEAP_TO)`.
    static HEAP_FROM: AtomicUsize = AtomicUsize::new(0);
    static HEAP_TO: AtomicUsize = AtomicUsize::new(0);
    fn fake_heap(p: *const c_void) -> bool {
        (HEAP_FROM.load(Relaxed)..HEAP_TO.load(Relaxed)).contains(&(p as usize))
    }

    #[cfg(windows)]
    #[test]
    fn a_release_over_the_heap_is_caught_and_one_beside_it_is_not() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
        set_check(fake_heap);
        // SAFETY: reservations of our own, released below.
        unsafe {
            let heap = VirtualAlloc(std::ptr::null(), 8 * GRAIN, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize;
            let title = VirtualAlloc(std::ptr::null(), 4 * GRAIN, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize;
            assert!(heap != 0 && title != 0);
            // The allocator uses one page in the middle of its reservation.
            HEAP_FROM.store(heap + 3 * GRAIN, Relaxed);
            HEAP_TO.store(heap + 4 * GRAIN, Relaxed);
            // Releasing the heap's whole reservation would take that page.
            assert!(touches(heap, 0, MEM_RELEASE));
            // Decommits: one over the page, one before it.
            assert!(touches(heap + 2 * GRAIN, 2 * GRAIN, MEM_DECOMMIT));
            assert!(!touches(heap, 2 * GRAIN, MEM_DECOMMIT));
            // The title's own reservation goes as before.
            assert!(!touches(title, 0, MEM_RELEASE));
            assert!(!touches(title, GRAIN, MEM_DECOMMIT));
            // An address that starts no reservation: the system refuses it itself.
            assert!(!touches(heap + GRAIN, 0, MEM_RELEASE));
            // Only committed memory can hold live objects: a "held" range the
            // system has reserved but not committed is not counted.
            let reserved = VirtualAlloc(std::ptr::null(), 4 * GRAIN, MEM_RESERVE, PAGE_READWRITE) as usize;
            assert_ne!(reserved, 0);
            HEAP_FROM.store(reserved + 2 * GRAIN, Relaxed);
            HEAP_TO.store(reserved + 3 * GRAIN, Relaxed);
            assert!(!touches(reserved, 0, MEM_RELEASE));
            assert!(!touches(reserved + GRAIN, 2 * GRAIN, MEM_DECOMMIT));
            // Once committed, the same range counts.
            assert_ne!(VirtualAlloc((reserved + 2 * GRAIN) as *const c_void, GRAIN, MEM_COMMIT, PAGE_READWRITE), std::ptr::null_mut());
            assert!(touches(reserved, 0, MEM_RELEASE));
            assert!(touches(reserved + GRAIN, 2 * GRAIN, MEM_DECOMMIT));
            assert_ne!(VirtualFree(reserved as *mut c_void, 0, MEM_RELEASE), 0);
            HEAP_FROM.store(heap + 3 * GRAIN, Relaxed);
            HEAP_TO.store(heap + 4 * GRAIN, Relaxed);
            refused(heap, 0, MEM_RELEASE, "test");
            assert!(refused_count() >= 1);
            HEAP_FROM.store(0, Relaxed);
            HEAP_TO.store(0, Relaxed);
            assert_ne!(VirtualFree(heap as *mut c_void, 0, MEM_RELEASE), 0);
            assert_ne!(VirtualFree(title as *mut c_void, 0, MEM_RELEASE), 0);
        }
    }

    #[cfg(windows)]
    #[test]
    fn span_of_a_release_is_the_whole_reservation() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
        // SAFETY: a reservation of our own, committed in part, released below.
        unsafe {
            let base = VirtualAlloc(std::ptr::null(), 4 * GRAIN, MEM_RESERVE, PAGE_READWRITE) as usize;
            assert_ne!(base, 0);
            assert_ne!(VirtualAlloc((base + GRAIN) as *const c_void, GRAIN, MEM_COMMIT, PAGE_READWRITE), std::ptr::null_mut());
            assert_eq!(span(base, 0, MEM_RELEASE), Some((base, base + 4 * GRAIN)));
            // Not the reservation's start: the system refuses it, nothing is taken.
            assert_eq!(span(base + GRAIN, 0, MEM_RELEASE), None);
            assert_eq!(span(base + GRAIN, GRAIN, MEM_DECOMMIT), Some((base + GRAIN, base + 2 * GRAIN)));
            assert_eq!(span(base, 0, 0), None);
            assert_ne!(VirtualFree(base as *mut c_void, 0, MEM_RELEASE), 0);
        }
    }
}
