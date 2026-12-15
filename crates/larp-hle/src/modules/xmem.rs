//! `xmem.dll`: console memory, served from host memory. The GPU side works
//! from CPU addresses (unified memory), so memory types and bandwidth
//! classes change nothing here; what constrains addresses (alignment,
//! 2 MiB pages, address-bit limits) is honoured.
#![allow(non_snake_case)]
// Title code calls these through its import table, passing pointers the real
// API would trust.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::alloc::{Layout, alloc, dealloc};
use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_COMMITMENT_LIMIT, ERROR_NOT_ENOUGH_MEMORY, ERROR_OUTOFMEMORY, GetLastError,
    HANDLE, INVALID_HANDLE_VALUE, SetLastError,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MEM_ADDRESS_REQUIREMENTS, MEM_COMMIT, MEM_EXTENDED_PARAMETER,
    MEM_PRESERVE_PLACEHOLDER, MEM_RELEASE, MEM_REPLACE_PLACEHOLDER, MEM_RESERVE,
    MEM_RESERVE_PLACEHOLDER, MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile3,
    MemExtendedParameterAddressRequirements, PAGE_NOACCESS, PAGE_READWRITE, SEC_COMMIT,
    SEC_RESERVE, UnmapViewOfFile2, VirtualAlloc, VirtualAlloc2, VirtualFree, VirtualQueryEx,
};
use windows_sys::Win32::System::ProcessStatus::{
    K32GetPerformanceInfo, K32GetProcessMemoryInfo, PERFORMANCE_INFORMATION,
    PROCESS_MEMORY_COUNTERS,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::core::BOOL;

use crate::{HleModule, hle_export};

const MIB: usize = 1 << 20;

/// Standard memory the title has handed to the system.
static TRANSFERRED: AtomicUsize = AtomicUsize::new(0);

/// The layout of every live `XMemAllocDefault` block, by the user pointer
/// handed out: the trusted record a free is checked against (the header
/// below the pointer is the title's to corrupt and proves nothing).
static REGISTRY: [LazyLock<Mutex<HashMap<usize, Layout>>>; 32] =
    [const { LazyLock::new(|| Mutex::new(HashMap::new())) }; 32];

fn registry_for(user: usize) -> &'static Mutex<HashMap<usize, Layout>> {
    // Mix in higher bits so page-aligned blocks also spread across shards.
    &REGISTRY[((user >> 6) ^ (user >> 14)) & (REGISTRY.len() - 1)]
}

/// Records `user`'s layout in `registry`, reserving room for the entry
/// first, under the same lock acquisition: `false` (nothing recorded) when
/// the reserve fails. Reserving fallibly matters because this runs inside
/// `XMemAllocDefault`, an `extern "system"` allocator: an infallible
/// `insert` that had to grow the map under memory pressure would abort
/// across that boundary instead of letting the caller return null.
fn register_block(
    registry: &Mutex<HashMap<usize, Layout>>,
    user: usize,
    layout: Layout,
    reserve: impl FnOnce(&mut HashMap<usize, Layout>) -> Result<(), std::collections::TryReserveError>,
) -> bool {
    let mut registry = registry.lock().unwrap_or_else(|e| e.into_inner());
    if reserve(&mut registry).is_err() {
        return false;
    }
    // Cannot allocate: the reserve above made room for this entry while
    // holding this same lock.
    registry.insert(user, layout);
    true
}

// Console additions to the host's flags.
/// 2 MiB pages; the host reads this bit as large pages, which need a
/// privilege.
const PAGES_2M: u32 = 0x2000_0000;
/// With `PAGES_2M`: 64 KiB pages; the host reads it as AWE memory.
const PAGES_64K_BIT: u32 = 0x40_0000;
const PAGES_64K: u32 = PAGES_2M | PAGES_64K_BIT;
/// The host's protection constants and `PAGE_GUARD`. Above them the console
/// adds GPU access bits (0x800-0x40000). Write-combining and uncached are
/// dropped too: our GPU side reads this memory through the CPU.
const HOST_PROTECTION: u32 = 0x1ff;
/// XMem flags of memory both processors reach: all of ours.
const GRAPHICS: u64 = 3;
/// XMem flag bit of 32-bit graphics memory.
const ADDRESS_32BIT: u64 = 4;
/// The host's write watching (not in windows-sys' memory module).
const MEM_WRITE_WATCH: u32 = 0x20_0000;
/// With `MEM_RELEASE`: joins placeholders that lie side by side (not in
/// windows-sys' memory module).
const MEM_COALESCE_PLACEHOLDERS: u32 = 0x1;

/// The addresses XMem `flags` allow, first and last: the low 4 GiB for
/// 32-bit memory; else from 4 GiB (kept for 32-bit requests, which the
/// title's big pools would otherwise crowd out) up to 46 down to 40 bits
/// from the field at bit 12, or 40 bits without one: the console keeps
/// title memory there, and its ray-tracing structures must be (
/// the title's BVH builder refuses one above; the title asks for its GPU heap
/// with no field). Decision 0001.
fn address_range(flags: u64) -> (usize, usize) {
    let bits = match (flags & ADDRESS_32BIT, flags >> 12 & 7) {
        (0, 0) => 40,
        (0, field) => 47 - field,
        _ => return (0, u32::MAX as usize),
    };
    (1 << 32, (1 << bits) - 1)
}

/// Keep a contiguous range available for the title's 185 MiB graphics heap
/// during device creation. Driver cache mappings can otherwise fragment the
/// low 4 GiB even on a machine with ample RAM (DriifterSelf, LarpCity #736).
static LOW4G_CUSHION: Mutex<Option<usize>> = Mutex::new(None);

/// A private reservation only. It has no commit charge or GPU bookkeeping.
pub fn reserve_low4g_cushion() {
    let mut held = LOW4G_CUSHION.lock().unwrap_or_else(|e| e.into_inner());
    if held.is_some() {
        return;
    }
    for mb in [512, 384, 256] {
        if let Ok(at) = host_alloc(
            std::ptr::null_mut(),
            mb * MIB,
            MEM_RESERVE,
            PAGE_NOACCESS,
            ADDRESS_32BIT,
            0,
        ) {
            *held = Some(at as usize);
            tracing::info!(
                mb,
                "xmem: reserved low address space for 32-bit title allocations"
            );
            return;
        }
    }
    tracing::warn!("xmem: could not reserve low address space before device creation");
}

fn host_alloc(
    base: *mut c_void,
    size: usize,
    kind: u32,
    protect: u32,
    flags: u64,
    alignment: usize,
) -> Result<*mut c_void, u32> {
    let (lowest, highest) = address_range(flags);
    let mut requirements = MEM_ADDRESS_REQUIREMENTS {
        LowestStartingAddress: lowest as *mut c_void,
        HighestEndingAddress: highest as *mut c_void,
        Alignment: alignment,
    };
    let mut parameter = MEM_EXTENDED_PARAMETER::default();
    parameter.Anonymous1._bitfield = MemExtendedParameterAddressRequirements as u64;
    parameter.Anonymous2.Pointer = (&raw mut requirements).cast();
    let constrained = base.is_null();
    // SAFETY: the address requirements live through the call and are only
    // passed when the host chooses the address.
    let at = unsafe {
        VirtualAlloc2(
            GetCurrentProcess(),
            base,
            size,
            kind,
            protect,
            if constrained {
                &mut parameter
            } else {
                std::ptr::null_mut()
            },
            constrained.into(),
        )
    };
    if at.is_null() {
        // SAFETY: read this thread's error before any logging or cleanup.
        Err(unsafe { GetLastError() })
    } else {
        Ok(at)
    }
}

fn allocate_with_cushion(
    cushion: &Mutex<Option<usize>>,
    base: *mut c_void,
    flags: u64,
    mut allocate: impl FnMut() -> Result<*mut c_void, u32>,
) -> Result<*mut c_void, u32> {
    if !base.is_null() || flags & ADDRESS_32BIT == 0 {
        return allocate();
    }
    // Serialize low-address requests through the retry so another title
    // allocation cannot take the freed span before this request uses it.
    let mut held = cushion.lock().unwrap_or_else(|e| e.into_inner());
    let first = allocate();
    let (Err(ERROR_NOT_ENOUGH_MEMORY | ERROR_OUTOFMEMORY), Some(at)) = (first, *held) else {
        return first;
    };
    // SAFETY: only the base of our own private reservation is stored here.
    if unsafe { VirtualFree(at as *mut c_void, 0, MEM_RELEASE) } == 0 {
        // SAFETY: VirtualFree just failed on this thread.
        let error = unsafe { GetLastError() };
        tracing::warn!(error, "xmem: could not release low address space");
        return first;
    }
    *held = None;
    let result = allocate();
    drop(held);
    tracing::info!(
        recovered = result.is_ok(),
        "xmem: released low address space and retried 32-bit allocation"
    );
    result
}

pub extern "system" fn XMemVirtualAlloc(
    base: *mut c_void,
    size: usize,
    kind: u32,
    flags: u64,
    protect: u32,
) -> *mut c_void {
    let started = std::time::Instant::now();
    let (asked_kind, asked_protect) = (kind, protect);
    let alignment = if kind & (PAGES_2M | PAGES_64K_BIT) == PAGES_2M {
        2 * MIB
    } else {
        0
    };
    let mut protect = match protect & HOST_PROTECTION {
        0 => PAGE_NOACCESS,
        p => p,
    };
    // A reservation of 64 KiB pages takes physical pages later
    // (`XMemMapPhysicalPages`); on the host only a placeholder can.
    // shortcut: committing part of such a reservation later would fail
    // (the title's 23 calls never do); replace that part of the
    // placeholder then.
    let placeholder = kind & PAGES_64K == PAGES_64K && kind & MEM_COMMIT == 0;
    if placeholder {
        if kind & MEM_REPLACE_PLACEHOLDER != 0 {
            // Part of a placeholder the title split: it stays one.
            larp_gpu::regions::reserved(base as usize, size, asked_kind, flags, asked_protect, true);
            return base;
        }
        protect = PAGE_NOACCESS;
    }
    let mut kind = kind & !(PAGES_2M | PAGES_64K_BIT);
    // The write-combined heap is committed as the title allocates from it
    // (`larp_gpu::wcdemand`), where its allocator's entries are hooked.
    let on_demand = base.is_null() && larp_gpu::wcdemand::on_demand(asked_kind, flags, asked_protect);
    if on_demand {
        kind &= !MEM_COMMIT;
    }
    if placeholder {
        kind |= MEM_RESERVE | MEM_RESERVE_PLACEHOLDER;
    }
    // A small block of 2 MiB pages at an address of our choice
    // takes a place in an arena of ours (`slots`) instead of a reservation of
    // its own. The write-combined heap's reservation, when it is made
    // without its commit, is far larger and stays on the path below.
    if base.is_null()
        && alignment == 2 * MIB
        && !on_demand
        && size != 0
        && size <= slots::MOST
        && flags & ADDRESS_32BIT == 0
    {
        match slots::alloc(size, kind, (asked_kind, flags, asked_protect), protect) {
            Ok(Some(at)) => return at,
            // No arena could be reserved: a reservation of its own.
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(
                    size,
                    kind = format_args!("{kind:#x}"),
                    flags = format_args!("{flags:#x}"),
                    error,
                    "XMemVirtualAlloc: failed (a small block's pages could not be committed)"
                );
                // SAFETY: restore the allocation error for the title after logging.
                unsafe { SetLastError(error) };
                return std::ptr::null_mut();
            }
        }
    }
    // Address requirements apply to reservations at an address of our choice.
    let constrained = base.is_null();
    if constrained {
        kind |= MEM_RESERVE;
        // The GPU side copies only the pages the title wrote since its last
        // copy (`larp_gpu`, decision 0007); placeholders cannot be
        // watched (their physical-page views are copied whole).
        if kind & MEM_RESERVE_PLACEHOLDER == 0 {
            kind |= MEM_WRITE_WATCH;
        }
    }
    let at = match allocate_with_cushion(&LOW4G_CUSHION, base, flags, || {
        host_alloc(base, size, kind, protect, flags, alignment)
    }) {
        Ok(at) => at,
        Err(error) => {
            tracing::warn!(
                size,
                kind = format_args!("{kind:#x}"),
                flags = format_args!("{flags:#x}"),
                constrained,
                error,
                "XMemVirtualAlloc: failed"
            );
            // SAFETY: restore the allocation error for the title after logging.
            unsafe { SetLastError(error) };
            return std::ptr::null_mut();
        }
    };
    if constrained && flags & ADDRESS_32BIT != 0 && kind & MEM_RESERVE_PLACEHOLDER != 0 {
        tracing::info!(size, "XMemVirtualAlloc: reserved 32-bit title placeholder");
    } else if constrained {
        tracing::debug!(
            size,
            kind = format_args!("{kind:#x}"),
            flags = format_args!("{flags:#x}"),
            at = format_args!("{at:p}"),
            "XMemVirtualAlloc: placed by the host"
        );
    }
    larp_gpu::regions::reserved(at as usize, size, asked_kind, flags, asked_protect, !base.is_null());
    if on_demand {
        larp_gpu::wcdemand::reserved(at as usize, size, protect);
    }
    // What physical pages are mapped into, for their places
    // (`Physical::wanted`).
    if kind & MEM_RESERVE_PLACEHOLDER != 0 {
        physical().reservations.insert(at as usize, size);
    }
    slots::other(started);
    at
}

/// The title's `VirtualFree` of an address in
/// one of the arenas of [`slots`], answered here; `None` for any other
/// address (the host's call is made by `super::memfree`).
pub(crate) fn title_free(address: usize, size: usize, free_type: u32) -> Option<BOOL> {
    slots::free(address, size, free_type)
}

/// A `VirtualFree` of the title's that went to the host, and
/// whether it succeeded, for the figures in the log.
pub(crate) fn title_freed(done: bool) {
    slots::host_free(done);
}

/// Places for the title's small blocks of 2 MiB
/// pages.
///
/// The title asks `XMemVirtualAlloc(0, 4 KiB, MEM_RESERVE | MEM_COMMIT | 2 MiB
/// pages, ..)` once for a texture it places (seen from
/// `tex_create_d3d_resource`, about 35 times a second while driving) and, as
/// far as could be seen, never gives such a block back. Each used to become
/// a reservation of its own at a 2 MiB step: after an hour the process held
/// over 300 000 of them, the host needed 10 to 70 ms to find the next free
/// step (`VirtualAlloc2` with address requirements searches upward from the
/// lowest address), and `larp_gpu::regions` kept and searched a record for
/// each (its graphics heap's runs are made again whenever a reservation is
/// told). Frames arrived unevenly from about 35 minutes of play on.
///
/// Here such a block gets the next place in a large reservation made once
/// (an arena, told to `larp_gpu::regions` as one reservation with the same
/// arguments), still at a 2 MiB step and committed as asked. A block the
/// title does give back (`VirtualFree` with `MEM_RELEASE`, through
/// `super::memfree`) has its pages decommitted and its place handed out
/// again. Every 30 seconds a line in the log says how many blocks were
/// handed out and given back and how long a request took.
mod slots {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    use windows_sys::Win32::Foundation::{ERROR_INVALID_ADDRESS, GetLastError, SetLastError};
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE, VirtualAlloc, VirtualFree};

    use super::{MEM_WRITE_WATCH, MIB, host_alloc};

    /// The largest request that takes a place here.
    pub(super) const MOST: usize = 64 << 10;
    /// From one place to the next: the alignment the title asked for.
    const STRIDE: usize = 2 * MIB;
    /// One arena: 16 384 places.
    const CHUNK: usize = 32 << 30;
    const PLACES: usize = CHUNK / STRIDE;
    /// The host's page.
    const HOST_PAGE: usize = 4096;

    /// The arenas for one set of `XMemVirtualAlloc` arguments (kind, flags,
    /// protection as asked): each arena's base and the places handed out of
    /// it so far, and the places given back.
    struct Arenas {
        asked: (u32, u64, u32),
        chunks: Vec<(usize, usize)>,
        free: Vec<usize>,
    }

    struct State {
        arenas: Vec<Arenas>,
        /// Live blocks by address: the index of their arenas.
        live: HashMap<usize, usize>,
    }

    static STATE: Mutex<Option<State>> = Mutex::new(None);
    /// The lowest base and highest end of any arena, for a free of another
    /// address to pass without the lock.
    static BOUNDS: [AtomicUsize; 2] = [AtomicUsize::new(usize::MAX), AtomicUsize::new(0)];
    /// Whether an arena could not be reserved (said once).
    static FULL: AtomicBool = AtomicBool::new(false);

    const HANDED: usize = 0;
    const RETURNED: usize = 1;
    const REUSED: usize = 2;
    const CHUNKS: usize = 3;
    const N: usize = 4;
    const NS: usize = 5;
    const LONGEST_NS: usize = 6;
    const OTHER_N: usize = 7;
    const OTHER_NS: usize = 8;
    const OTHER_LONGEST_NS: usize = 9;
    const HOST_FREES: usize = 10;
    const HOST_FREES_FAILED: usize = 11;
    const SAID_AT: usize = 12;
    const HANDED_SAID: usize = 13;
    const NOT_LIVE: usize = 14;
    static COUNTS: [AtomicU64; 15] = [const { AtomicU64::new(0) }; 15];

    fn add(i: usize, n: u64) -> u64 {
        COUNTS[i].fetch_add(n, Relaxed)
    }

    /// A place for `size` bytes asked with `asked` (kind, flags, protection),
    /// committed with the host protection `protect` if `kind` commits.
    /// `Ok(None)` when no arena can be reserved; the host's error when the
    /// pages cannot be committed.
    pub(super) fn alloc(size: usize, kind: u32, asked: (u32, u64, u32), protect: u32) -> Result<Option<*mut c_void>, u32> {
        let started = Instant::now();
        let len = size.next_multiple_of(HOST_PAGE);
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let state = guard.get_or_insert_with(|| State { arenas: Vec::new(), live: HashMap::new() });
        let index = match state.arenas.iter().position(|a| a.asked == asked) {
            Some(index) => index,
            None => {
                state.arenas.push(Arenas { asked, chunks: Vec::new(), free: Vec::new() });
                state.arenas.len() - 1
            }
        };
        let arenas = &mut state.arenas[index];
        let (place, reused) = match arenas.free.pop() {
            Some(place) => (place, true),
            None => {
                if arenas.chunks.last().is_none_or(|&(_, handed)| handed == PLACES) {
                    let base = match host_alloc(std::ptr::null_mut(), CHUNK, MEM_RESERVE | MEM_WRITE_WATCH, protect, asked.1, STRIDE) {
                        Ok(at) => at as usize,
                        Err(error) => {
                            if !FULL.swap(true, Relaxed) {
                                tracing::warn!(
                                    error,
                                    arenas = COUNTS[CHUNKS].load(Relaxed),
                                    "xmem small blocks: no further arena could be reserved, blocks get reservations of their own again"
                                );
                            }
                            return Ok(None);
                        }
                    };
                    larp_gpu::regions::reserved(base, CHUNK, asked.0, asked.1, asked.2, false);
                    BOUNDS[0].fetch_min(base, Relaxed);
                    BOUNDS[1].fetch_max(base + CHUNK, Relaxed);
                    let n = add(CHUNKS, 1) + 1;
                    tracing::info!(
                        base = format_args!("{base:#x}"),
                        gib = CHUNK >> 30,
                        places = PLACES,
                        kind = format_args!("{:#x}", asked.0),
                        flags = format_args!("{:#x}", asked.1),
                        protect = format_args!("{:#x}", asked.2),
                        first_size = size,
                        arenas = n,
                        "xmem small blocks: an arena reserved"
                    );
                    arenas.chunks.push((base, 0));
                }
                let chunk = arenas.chunks.last_mut().expect("an arena with a place left");
                let place = chunk.0 + chunk.1 * STRIDE;
                chunk.1 += 1;
                (place, false)
            }
        };
        if kind & MEM_COMMIT != 0 {
            // SAFETY: pages of a place in an arena of ours that no live block holds.
            let done = unsafe { VirtualAlloc(place as *const c_void, len, MEM_COMMIT, protect) };
            if done.is_null() {
                // SAFETY: read this thread's error before anything else.
                let error = unsafe { GetLastError() };
                arenas.free.push(place);
                return Err(error);
            }
        }
        state.live.insert(place, index);
        drop(guard);
        add(HANDED, 1);
        if reused {
            add(REUSED, 1);
        }
        let ns = started.elapsed().as_nanos() as u64;
        add(N, 1);
        add(NS, ns);
        COUNTS[LONGEST_NS].fetch_max(ns, Relaxed);
        say();
        Ok(Some(place as *mut c_void))
    }

    /// A call of `XMemVirtualAlloc` that took no place here, begun at
    /// `started`: its time, for the line in the log.
    pub(super) fn other(started: Instant) {
        let ns = started.elapsed().as_nanos() as u64;
        add(OTHER_N, 1);
        add(OTHER_NS, ns);
        COUNTS[OTHER_LONGEST_NS].fetch_max(ns, Relaxed);
        say();
    }

    /// The title's `VirtualFree(address, size, free_type)` if `address` lies
    /// in an arena: with `MEM_RELEASE` the block there is given back (its
    /// pages decommitted, its place free again); any other kind is the
    /// host's call on those pages. `None` for an address outside the arenas.
    pub(super) fn free(address: usize, size: usize, free_type: u32) -> Option<i32> {
        if address < BOUNDS[0].load(Relaxed) || address >= BOUNDS[1].load(Relaxed) {
            return None;
        }
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let state = guard.as_mut()?;
        let inside = state.arenas.iter().any(|a| a.chunks.iter().any(|&(base, _)| base <= address && address < base + CHUNK));
        if !inside {
            return None;
        }
        let place = address & !(STRIDE - 1);
        if free_type & MEM_RELEASE == 0 {
            // A decommit (or whatever else): of the pages named, to the end
            // of the place when no size is given.
            let len = if size == 0 { STRIDE - (address - place) } else { size };
            // SAFETY: the title's call on pages of its own block.
            return Some(unsafe { VirtualFree(address as *mut c_void, len, free_type) });
        }
        let Some(index) = (address == place).then(|| state.live.remove(&place)).flatten() else {
            if add(NOT_LIVE, 1) < 8 {
                tracing::warn!(
                    address = format_args!("{address:#x}"),
                    size,
                    "xmem small blocks: the title released an address in an arena that is no live block's"
                );
            }
            // SAFETY: the error the host gives for such an address.
            unsafe { SetLastError(ERROR_INVALID_ADDRESS) };
            return Some(0);
        };
        // SAFETY: the pages of a place of ours that the title has just given up.
        unsafe { VirtualFree(place as *mut c_void, STRIDE, MEM_DECOMMIT) };
        state.arenas[index].free.push(place);
        drop(guard);
        if add(RETURNED, 1) < 8 {
            tracing::info!(
                address = format_args!("{place:#x}"),
                "xmem small blocks: the title gave a block back, its place is free again"
            );
        }
        Some(1)
    }

    /// A `VirtualFree` of the title's outside the arenas went to the host.
    pub(super) fn host_free(done: bool) {
        add(HOST_FREES, 1);
        if !done {
            add(HOST_FREES_FAILED, 1);
        }
    }

    /// The figures, at most every 30 seconds and only when a request comes.
    fn say() {
        static BEGAN: OnceLock<Instant> = OnceLock::new();
        let now = BEGAN.get_or_init(Instant::now).elapsed().as_secs();
        let last = COUNTS[SAID_AT].load(Relaxed);
        if now < last + 30 || COUNTS[SAID_AT].compare_exchange(last, now, Relaxed, Relaxed).is_err() {
            return;
        }
        let seconds = (now - last).max(1);
        let handed = COUNTS[HANDED].load(Relaxed);
        let since = handed - COUNTS[HANDED_SAID].swap(handed, Relaxed).min(handed);
        let returned = COUNTS[RETURNED].load(Relaxed);
        let (n, ns, longest) = (COUNTS[N].swap(0, Relaxed), COUNTS[NS].swap(0, Relaxed), COUNTS[LONGEST_NS].swap(0, Relaxed));
        let (other_n, other_ns, other_longest) =
            (COUNTS[OTHER_N].swap(0, Relaxed), COUNTS[OTHER_NS].swap(0, Relaxed), COUNTS[OTHER_LONGEST_NS].swap(0, Relaxed));
        tracing::info!(
            handed_out = handed,
            given_back = returned,
            live = handed.saturating_sub(returned),
            reused = COUNTS[REUSED].load(Relaxed),
            arenas = COUNTS[CHUNKS].load(Relaxed),
            per_second = format_args!("{:.1}", since as f64 / seconds as f64),
            avg_us = format_args!("{:.1}", ns as f64 / n.max(1) as f64 / 1e3),
            longest_us = format_args!("{:.1}", longest as f64 / 1e3),
            other_calls = other_n,
            other_avg_us = format_args!("{:.1}", other_ns as f64 / other_n.max(1) as f64 / 1e3),
            other_longest_us = format_args!("{:.1}", other_longest as f64 / 1e3),
            title_frees_elsewhere = COUNTS[HOST_FREES].load(Relaxed),
            title_frees_failed = COUNTS[HOST_FREES_FAILED].load(Relaxed),
            "xmem small blocks: places in own arenas, last {seconds} s"
        );
    }
}

/// `MEMORY_BASIC_INFORMATION` (the console's first 0x30 bytes are the
/// same), then the XMem flags and tag.
#[repr(C)]
pub struct BasicInformation {
    host: MEMORY_BASIC_INFORMATION,
    flags: u64,
    tag_code: u32,
    tag: [u8; 4],
}

// shortcut: every committed page reports graphics memory and no tag, since
// all of it is GPU-reachable here (the title's BVH builder, the
// only caller, wants graphics memory); remember the flags of
// `XMemVirtualAlloc` regions if a title tells CPU-only memory apart.
pub extern "system" fn XMemVirtualQuery(
    process: HANDLE,
    address: *const c_void,
    out: *mut BasicInformation,
) -> BOOL {
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    // SAFETY: the title passes room for the whole structure; the host
    // fails on a null one.
    unsafe {
        if VirtualQueryEx(process, address, out.cast(), size) == 0 {
            return 0;
        }
        let info = &mut *out;
        info.flags = if info.host.State == MEM_COMMIT {
            GRAPHICS
        } else {
            0
        };
        info.tag_code = 0;
        info.tag = [0; 4];
    }
    1
}

// `XMemAlloc` attributes: alignment as log2 (5 bits at 24, 4 bytes and up
// from 2), then the memory type, then bit 33: a 32-bit address.
const ALIGNMENT_SHIFT: u64 = 24;
const ALLOC_32BIT: u64 = 1 << 33;
/// Our block header: the block's size and alignment, just below the
/// pointer handed out.
const HEADER: usize = 2 * size_of::<usize>();

fn layout(size: usize, attributes: u64) -> Option<Layout> {
    // An alignment of at least 16 leaves room for the header.
    let align = 1usize << (attributes >> ALIGNMENT_SHIFT & 0x1f).max(4);
    Layout::from_size_align(size.checked_add(align)?, align).ok()
}

type AllocRoutine = extern "system" fn(usize, u64) -> *mut c_void;
type FreeRoutine = extern "system" fn(*mut c_void, u64);

/// The allocation and free routines the title's exe exports as
/// `__XMemAllocationHooks__` (the title does): `XMemAlloc` and
/// `XMemFree` call them, for the title's own calls and its middleware's;
/// the `…Default` exports do not.
fn hooks() -> [usize; 2] {
    static AT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let at = match AT.get() {
        Some(&at) => at,
        // Looked up once the title is mapped, which is before it runs.
        None => match crate::runtime::main_image() {
            Some(base) => *AT.get_or_init(|| {
                use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
                // SAFETY: a mapped image and a NUL-terminated name.
                let at = unsafe {
                    GetProcAddress(base as _, c"__XMemAllocationHooks__".as_ptr().cast())
                }
                .map_or(0, |f| f as usize);
                tracing::debug!(found = at != 0, "xmem allocation hooks: looked up");
                at
            }),
            None => 0,
        },
    };
    if at == 0 {
        return [0; 2];
    }
    // SAFETY: the export is two routine pointers.
    unsafe { (at as *const [usize; 2]).read() }
}

/// The title's general allocator, for middleware too: its hook if it has
/// one, else [`XMemAllocDefault`].
pub extern "system" fn XMemAlloc(size: usize, attributes: u64) -> *mut c_void {
    match hooks()[0] {
        0 => XMemAllocDefault(size, attributes),
        hook => {
            // SAFETY: the title's own routine of this type.
            let alloc: AllocRoutine = unsafe { std::mem::transmute(hook) };
            alloc(size, attributes)
        }
    }
}

/// See [`XMemAlloc`].
pub extern "system" fn XMemFree(address: *mut c_void, attributes: u64) {
    match hooks()[1] {
        0 => XMemFreeDefault(address, attributes),
        hook => {
            // SAFETY: the title's own routine of this type.
            let free: FreeRoutine = unsafe { std::mem::transmute(hook) };
            free(address, attributes)
        }
    }
}

/// The system allocator behind [`XMemAlloc`].
pub extern "system" fn XMemAllocDefault(size: usize, attributes: u64) -> *mut c_void {
    if attributes & ALLOC_32BIT != 0 {
        return XMemVirtualAlloc(
            std::ptr::null_mut(),
            size,
            MEM_RESERVE | MEM_COMMIT,
            GRAPHICS | ADDRESS_32BIT,
            PAGE_READWRITE,
        );
    }
    alloc_default(size, attributes, |user, layout| {
        register_block(registry_for(user), user, layout, |registry| registry.try_reserve(1))
    })
}

/// Allocates one non-32-bit block and records it through `register`
/// (injected so a registration failure is testable without forcing a real
/// one). When registration fails, the block is given back and null returned.
fn alloc_default(
    size: usize,
    attributes: u64,
    register: impl FnOnce(usize, Layout) -> bool,
) -> *mut c_void {
    let Some(layout) = layout(size, attributes) else {
        return std::ptr::null_mut();
    };
    // shortcut: the host heap's addresses lie above 2^40, unlike the
    // console's; nothing seen builds ray-tracing structures in this memory
    // (the title uses its GPU heap). Sub-allocate from a
    // reservation below 2^40 if one does.
    // SAFETY: the layout has a non-zero size.
    let block = unsafe { alloc(layout) };
    if block.is_null() {
        return block.cast();
    }
    // SAFETY: the block holds the alignment (at least the header) and then
    // `size` bytes.
    let user = unsafe { block.add(layout.align()) };
    // SAFETY: the aligned prefix has room for both words. Initialize it
    // before making the block visible to a concurrent free.
    unsafe {
        user.sub(HEADER)
            .cast::<[usize; 2]>()
            .write([layout.size(), layout.align()]);
    }
    if !register(user as usize, layout) {
        // SAFETY: `block` came from `alloc(layout)` above and was never
        // published.
        unsafe { dealloc(block, layout) };
        return std::ptr::null_mut();
    }
    user.cast()
}

/// Frees what [`XMemAllocDefault`] returned, given the same attributes.
pub extern "system" fn XMemFreeDefault(address: *mut c_void, attributes: u64) {
    if address.is_null() {
        return;
    }
    if attributes & ALLOC_32BIT != 0 {
        // SAFETY: the 32-bit path allocates a whole virtual reservation.
        unsafe { VirtualFree(address, 0, MEM_RELEASE) };
        return;
    }
    // A plausible but altered header could select the wrong base. Only
    // the exact pointer registered at allocation can claim the layout.
    let user = address as usize;
    let layout = registry_for(user).lock().unwrap_or_else(|e| e.into_inner()).remove(&user);
    let Some(layout) = layout else {
        tracing::warn!("xmem: ignoring free of unknown block {address:p}");
        return;
    };
    // SAFETY: removing the live entry claims this allocation exactly once.
    unsafe { dealloc(address.cast::<u8>().sub(layout.align()), layout) };
}

/// A retail console has no tools memory.
pub extern "system" fn XMemIsToolsMemAvailable() -> BOOL {
    0
}

// Physical pages: on the console, 64 KiB frames a title maps into its own
// reservations, at more than one address if it likes. Here each allocation
// is a pagefile-backed section, its pages are 64 KiB slices of it, and a
// mapping is a view of consecutive slices in place of a host placeholder.

const PAGE: usize = 64 << 10;

/// A section, and which of its pages are committed (a bit each, in order;
/// `commit`; all of them from the start in a section committed whole): once
/// committed through any view, a page is committed for all.
/// Then its bytes, which of its places hold a page, and whether it is the
/// alias pool's ([`alias_pool_pages`]): a view of such a section is not
/// committed when it is mapped.
struct Section(HANDLE, Box<[std::sync::atomic::AtomicU64]>, usize, Mutex<Places>, bool);

/// The count of pages the title asks for its alias pool, 0 when not known
/// ([`alias_pool_pages`]).
static ALIAS_POOL_PAGES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Pages of the alias pool committed for an access of title memory there.
static ALIAS_POOL_TOUCHED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The title's alias pool is the allocation of `count` physical pages (the
/// count the build's hooks gave the title in place of the console's). The
/// pool's targets and buffers live on the card only and neither the title
/// nor the layer reads or writes their bytes in title memory
/// (`larp_gpu::regions`), so its pages are a reserved section whose
/// views stay uncommitted: addresses for the title to place resources at,
/// and no memory. An access there all the same commits its page, with a
/// warning that counts them. Call before the title runs.
pub fn alias_pool_pages(count: usize) {
    ALIAS_POOL_PAGES.store(count, std::sync::atomic::Ordering::Relaxed);
    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, NTSTATUS};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn touched(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched.
        let r = unsafe { &*(*info).ExceptionRecord };
        if r.ExceptionCode != EXCEPTION_ACCESS_VIOLATION as NTSTATUS || r.NumberParameters < 2 || r.ExceptionInformation[0] > 1 {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let at = r.ExceptionInformation[1];
        // Whether the page is the pool's is read from the host's own record
        // of it, with no lock: the mapping table is held across a whole
        // change of mapping, a wait for readers included, and a fault passed
        // on while it is held is one no later handler serves: the process
        // dies. A reserved page of a mapped view, outside a change of
        // mapping, is a page of the pool:
        // - only this module of the layer makes sections
        //   (`XMemAllocatePhysicalPages`), so a mapped view of ours is a
        //   view of physical pages (a reserved page of a mapped view made
        //   by another library in the process is committed as well, and
        //   warned of below as the pool's: the address it names tells);
        // - a section committed whole has no reserved page;
        // - a section made reserved because it could not be committed whole
        //   has every page of a view committed (`commit`) before the change
        //   that maps it ends, or the view is taken away again;
        // - during a change, a fault inside it is waited out by
        //   `larp_gpu::title_memory_remapping`'s handler, which is registered
        //   after this one (at the first change; this one before the title
        //   runs) and so is called first.
        // The state test also keeps a committed page, whatever protection
        // another part of the layer set on it, from being committed again
        // read-write: its fault is not this handler's.
        use windows_sys::Win32::System::Memory::{MEM_MAPPED, VirtualQuery};
        let page = at & !0xFFF;
        // SAFETY: MEMORY_BASIC_INFORMATION is plain data.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: queries the process's own address space into `info`.
        let known = unsafe { VirtualQuery(page as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } != 0;
        if !known || info.Type != MEM_MAPPED || info.State != MEM_RESERVE {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        // SAFETY: a reserved page of a view of the pool's reserved section.
        // The pool's pages are never marked in `Section`'s committed bits
        // (`commit` returns at once for the pool), so none is left unset here
        // for a later `commit` to trust.
        if unsafe { VirtualAlloc(page as *const c_void, 0x1000, MEM_COMMIT, PAGE_READWRITE) }.is_null() {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let n = ALIAS_POOL_TOUCHED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n <= 8 || n.is_power_of_two() {
            tracing::warn!(
                n,
                at = format_args!("{at:#x}"),
                code = format_args!("{:#x}", r.ExceptionAddress as usize),
                write = r.ExceptionInformation[0] == 1,
                "alias pool: the title accessed its memory, the page committed"
            );
        }
        EXCEPTION_CONTINUE_EXECUTION
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: a handler that reads the record it is given and commits
    // memory of a view of ours.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(touched));
    });
}


/// Which places of a section (64 KiB each, in order) hold a page, a bit
/// each, and where the search for a free one starts.
#[derive(Default)]
struct Places {
    taken: Vec<u64>,
    next: usize,
}

impl Section {
    /// Takes a place for a page: `wanted` if it is in the section and
    /// free, else the first free one. There is one for every page of the
    /// allocation, and none is given back.
    fn take(&self, wanted: Option<usize>) -> usize {
        let n = self.2 / PAGE;
        let mut places = self.3.lock().unwrap_or_else(|e| e.into_inner());
        if places.taken.is_empty() {
            places.taken = vec![0; n.div_ceil(64)];
        }
        let free = |places: &Places, i: usize| places.taken[i / 64] >> (i % 64) & 1 == 0;
        let at = match wanted.filter(|&i| i < n && free(&places, i)) {
            Some(i) => i,
            None => {
                while places.next < n && !free(&places, places.next) {
                    places.next += 1;
                }
                places.next.min(n.saturating_sub(1))
            }
        };
        places.taken[at / 64] |= 1 << (at % 64);
        at
    }
}

// SAFETY: a section handle may be used from any thread.
unsafe impl Send for Section {}
// SAFETY: as above.
unsafe impl Sync for Section {}

impl Drop for Section {
    fn drop(&mut self) {
        // SAFETY: our handle; views keep the section alive on their own.
        unsafe { CloseHandle(self.0) };
    }
}

/// Where a page lives, or what a view starts with: a section and a page
/// index in it.
#[derive(Clone)]
struct Slice {
    section: Arc<Section>,
    index: usize,
}

/// A page the title holds: its section, and its place in it once it has
/// one ([`Physical::slice`]).
struct Page {
    section: Arc<Section>,
    place: Option<usize>,
}

#[derive(Default)]
struct Physical {
    next_page: usize,
    pages: HashMap<usize, Page>,
    /// The title's reservations that take physical pages, by base: their
    /// length ([`Physical::wanted`]).
    reservations: BTreeMap<usize, usize>,
    /// Mapped views by address: their length and what they show.
    views: BTreeMap<usize, (usize, Slice)>,
    /// The placeholders known to cover exactly a range (`map` needs no
    /// split there).
    placeholders: Placeholders,
}

/// Placeholders known to cover exactly `[start, start + len)`, by start:
/// what our own calls left behind. A view taken away with its placeholder
/// kept leaves one of exactly its range, and a split one of exactly the
/// range split out (and, if the placeholder split was known, one of exactly
/// each part left over on either side). The system never joins
/// placeholders on its own, and we never ask it to. A mapping, or anything
/// that makes a belief doubtful, forgets every placeholder it touches.
/// Belief is never trusted: a view mapped where a placeholder is believed
/// to be, and failing, is mapped again after the split the belief spared.
#[derive(Default)]
struct Placeholders(BTreeMap<usize, usize>);

impl Placeholders {
    /// Whether `[base, base + len)` is known to be exactly one placeholder.
    fn exact(&self, base: usize, len: usize) -> bool {
        self.0.get(&base) == Some(&len)
    }

    /// Whether a placeholder is known to start at `at`.
    fn starts(&self, at: usize) -> bool {
        self.0.contains_key(&at)
    }

    /// Whether a placeholder is known to end at `at`.
    fn ends(&self, at: usize) -> bool {
        self.0.range(..at).next_back().is_some_and(|(&start, &len)| start + len == at)
    }

    /// Forgets the placeholders known to meet `[base, base + len)`.
    fn forget(&mut self, base: usize, len: usize) {
        let end = base + len;
        if let Some((&at, &size)) = self.0.range(..base).next_back()
            && at + size > base
        {
            self.0.remove(&at);
        }
        let inside: Vec<usize> = self.0.range(base..end).map(|(&at, _)| at).collect();
        for at in inside {
            self.0.remove(&at);
        }
    }

    /// `[base, base + len)` is now exactly one placeholder: a view of it
    /// taken away with its placeholder kept.
    fn one(&mut self, base: usize, len: usize) {
        self.forget(base, len);
        self.0.insert(base, len);
    }

    /// `[base, base + len)` was split out of the placeholder holding it.
    fn split(&mut self, base: usize, len: usize) {
        let end = base + len;
        let holder = self
            .0
            .range(..=base)
            .next_back()
            .map(|(&at, &size)| (at, at + size))
            .filter(|&(_, past)| past >= end);
        self.one(base, len);
        if let Some((at, past)) = holder {
            if at < base {
                self.0.insert(at, base - at);
            }
            if past > end {
                self.0.insert(end, past - end);
            }
        }
    }
}

impl Physical {
    /// Where `page` lives. A page gets its place in its section the first
    /// time it is asked for: `wanted` if that place is free, else the
    /// first free one. The title chooses which of an allocation's pages go
    /// where, and maps one allocation over a whole reservation in an order
    /// of its own (its graphics heap: the fourth region first); with the
    /// place taken from the address ([`Physical::wanted`]) the section
    /// follows the addresses, and memory that is consecutive for the
    /// title is consecutive in the section.
    fn slice(&mut self, page: usize, wanted: Option<usize>) -> Option<Slice> {
        let p = self.pages.get_mut(&page)?;
        let index = match p.place {
            Some(index) => index,
            None => {
                let index = p.section.take(wanted);
                p.place = Some(index);
                index
            }
        };
        Some(Slice { section: p.section.clone(), index })
    }

    /// Where `page` lives, if it has a place yet.
    fn placed(&self, page: usize) -> Option<Slice> {
        let p = self.pages.get(&page)?;
        Some(Slice { section: p.section.clone(), index: p.place? })
    }

    /// The place that keeps a page mapped at `address` in the order of
    /// the addresses: its distance in pages from the start of the
    /// reservation it is mapped into.
    fn wanted(&self, address: usize) -> Option<usize> {
        let (&base, &len) = self.reservations.range(..=address).next_back()?;
        (address < base + len).then(|| (address - base) / PAGE)
    }
}

static PHYSICAL: LazyLock<Mutex<Physical>> = LazyLock::new(|| {
    Mutex::new(Physical {
        // Page numbers are opaque to titles; 0 stays unused.
        next_page: 0x10_0000,
        ..Default::default()
    })
});

fn physical() -> MutexGuard<'static, Physical> {
    PHYSICAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// `count` is in and out (pages wanted, pages given); all or nothing here.
pub extern "system" fn XMemAllocatePhysicalPages(
    flags: u64,
    count: *mut usize,
    pages: *mut usize,
) -> BOOL {
    if count.is_null() || pages.is_null() {
        return 0;
    }
    // SAFETY: checked non-null.
    let n = unsafe { *count };
    let Some(size) = n.checked_mul(PAGE).filter(|&s| s > 0) else {
        return 0;
    };
    // A pagefile-backed section of `size` bytes, committed whole. Under
    // Wine it is a sparse file, free until touched; on Windows it is
    // charged to the commit limit at once, and the title asks for 6.1 GiB
    // at a time, which a busy host may not have (errors 1450, 1455): then a
    // reserved section, its pages committed when first mapped or written
    // (`commit`).
    let make = |kind| {
        // SAFETY: plain section creation.
        unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE | kind,
                (size as u64 >> 32) as u32,
                size as u32,
                std::ptr::null(),
            )
        }
    };
    let pool = n == ALIAS_POOL_PAGES.load(std::sync::atomic::Ordering::Relaxed);
    let mut handle = if pool { make(SEC_RESERVE) } else { make(SEC_COMMIT) };
    let whole = !pool && !handle.is_null();
    if !whole && !pool {
        let error = std::io::Error::last_os_error();
        tracing::warn!(
            n,
            %error,
            "physical pages: a section could not be committed whole, made reserved with its pages committed as they are mapped"
        );
        handle = make(SEC_RESERVE);
    }
    if handle.is_null() {
        let error = std::io::Error::last_os_error();
        tracing::warn!(n, %error, "XMemAllocatePhysicalPages: failed");
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
        return 0;
    }
    tracing::debug!(
        n,
        flags = format_args!("{flags:#x}"),
        "XMemAllocatePhysicalPages: allocated"
    );
    // Every page of a section committed whole is committed.
    let committed = (0..n.div_ceil(64)).map(|_| std::sync::atomic::AtomicU64::new(if whole { u64::MAX } else { 0 })).collect();
    let section = Arc::new(Section(handle, committed, size, Mutex::default(), pool));
    let mut physical = physical();
    let first = physical.next_page;
    physical.next_page += n * FRAMES;
    for index in 0..n {
        let number = first + index * FRAMES;
        physical.pages.insert(number, Page { section: section.clone(), place: None });
        // SAFETY: the title passes room for `n` page numbers.
        unsafe { pages.add(index).write(number) };
    }
    1
}

/// Page numbers count 4 KiB frames, so a 64 KiB page's is a multiple of
/// 16: the title keeps them as 21-bit `number >> 4` and rebuilds
/// them with `<< 4` (128 GiB of pages at most).
const FRAMES: usize = PAGE >> 12;

/// Pages still mapped stay readable through their views until unmapped.
pub extern "system" fn XMemFreePhysicalPages(n: usize, pages: *const usize) -> BOOL {
    if pages.is_null() {
        return 0;
    }
    let mut physical = physical();
    for i in 0..n {
        // SAFETY: the title passes `n` page numbers.
        physical.pages.remove(&unsafe { *pages.add(i) });
    }
    1
}

/// Maps `n` pages at `address`, in place of what is mapped there; null
/// `pages` unmaps. Returns `address`, or null if a page or the host fails.
pub extern "system" fn XMemMapPhysicalPages(
    address: *mut c_void,
    n: usize,
    pages: *const usize,
) -> *mut c_void {
    let base = address as usize;
    #[cfg(feature = "diagnostics")]
    count_change(n, !pages.is_null());
    let mut physical = physical();
    // Pages already shown where the title maps them are left as they are.
    // Each change of mapping takes whole views away and maps them again,
    // and under Wine each of those holds the lock over the process's memory
    // map across wineserver requests, which every write-watch asking and
    // protection change of ours waits for. Pages that stay where they are
    // show the same bytes: nothing is told to the GPU side either.
    if !pages.is_null() && n > 0 {
        // SAFETY: the title passes `n` page numbers.
        let wanted = unsafe { std::slice::from_raw_parts(pages, n) };
        if shown_already(&physical, base, wanted) {
            larp_gpu::mapping_note(3, n as u64);
            return address;
        }
    }
    // Until the pages are mapped again: `unmap` takes whole views away and
    // maps what stays of them again, and a mapped view is a reservation
    // until it is committed. A read of title memory in place must not fall
    // into that gap (`larp_gpu::title_memory_remapping`); reads of other
    // bytes go on.
    //
    // The table is held across that wait, so a change that waits for a
    // reader in place stops every other mapping call (and `mapped_pages`
    // gives nothing) until the read ends. What that costs is the log's
    // "ms of them waiting for reads in place" on the line of changes of
    // title memory's mapping. No exception handler needs the table
    // (`alias_pool_pages`), so a fault never waits on it. When
    // that figure is no longer zero, the steps that lift it: under the table,
    // compute the range and whether it is shown already; let the table go;
    // wait for the readers holding nothing; take the table again and compute
    // the range again; go on if it lies inside the range waited for, else
    // wait again over the union of the two. The lock order is then the
    // spans' wait before the table, never the table and then the wait.
    let (from, to) = reach(&physical, base, n * PAGE);
    let (from, to) = if pages.is_null() { (from, to) } else { joins(&physical, from, to) };
    let changing = larp_gpu::title_memory_remapping(from, to - from);
    unmap(&mut physical, base, n * PAGE);
    if pages.is_null() {
        return address;
    }
    // SAFETY: the title passes `n` page numbers.
    let pages = unsafe { std::slice::from_raw_parts(pages, n) };
    // Pages mapped for the first time take their places by their
    // addresses (`Physical::slice`).
    let wanted = physical.wanted(base);
    for (k, page) in pages.iter().enumerate() {
        physical.slice(*page, wanted.map(|w| w + k));
    }
    let mut i = 0;
    while i < n {
        let Some(first) = physical.placed(pages[i]) else {
            tracing::warn!(page = pages[i], "XMemMapPhysicalPages: unknown page");
            return std::ptr::null_mut();
        };
        // One view per run of consecutive slices of one section.
        let run = 1 + pages[i + 1..]
            .iter()
            .zip(1..)
            .take_while(|&(page, k)| {
                physical.placed(*page).is_some_and(|s| {
                    Arc::ptr_eq(&s.section, &first.section) && s.index == first.index + k
                })
            })
            .count();
        if let Some(next) = pages.get(i + run).and_then(|page| physical.placed(*page)) {
            let why = if Arc::ptr_eq(&next.section, &first.section) {
                larp_gpu::ViewShort::Place
            } else {
                larp_gpu::ViewShort::Section
            };
            larp_gpu::title_memory_view_short(why, 1);
        }
        if let Err(error) = map_joined(&mut physical, base + i * PAGE, run * PAGE, first) {
            drop(changing);
            drop(physical);
            // SAFETY: report the original mapping failure after all recovery and cleanup.
            unsafe { SetLastError(error) };
            return std::ptr::null_mut();
        }
        i += run;
    }
    address
}

#[cfg(feature = "diagnostics")]
thread_local! {
    /// Whether the thread is in `XMemMapPhysicalPagesScatter`.
    static IN_SCATTER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Diagnostics: an `XMemMapPhysicalPages` call of `n` pages, mapping them
/// (`map`) or clearing them, counted by who called: the scattered mapping,
/// or the title from where it returns to (taken from the stack; first frame
/// skipped is this function, the second `XMemMapPhysicalPages`).
#[cfg(feature = "diagnostics")]
#[inline(never)]
fn count_change(n: usize, map: bool) {
    let origin = if IN_SCATTER.get() {
        larp_gpu::MappingOrigin::Scatter
    } else {
        use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
        let mut frame = std::ptr::null_mut();
        // SAFETY: room for one frame.
        let found = unsafe { RtlCaptureStackBackTrace(2, 1, &mut frame, std::ptr::null_mut()) } == 1;
        larp_gpu::MappingOrigin::Title {
            at: if found { frame as usize } else { 0 },
            image: crate::runtime::main_image().unwrap_or(0),
        }
    };
    larp_gpu::mapping_change(origin, map, n as u64);
}

/// For the alias pool's layout on the host and its diagnostics line
/// (`larp_gpu::regions::pool_pages`, `log_pool`): each 64 KiB page of `[from, to)` a view shows now, as its address and
/// the physical page it shows, named by its section and its place there
/// ([`Physical::slice`]: one place for each page, kept while the page
/// lives). The views are what is mapped, so nothing more is kept for it.
/// `false`, with nothing listed, while a mapping call holds the table: the
/// askers hold locks of `larp_gpu`'s and do not wait for one (a mapping
/// call waits for the title memory's readers under the table's lock).
fn mapped_pages(from: usize, to: usize, out: &mut Vec<(usize, [usize; 2])>) -> bool {
    let physical = match PHYSICAL.try_lock() {
        Ok(physical) => physical,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return false,
    };
    let first = physical
        .views
        .range(..=from)
        .next_back()
        .filter(|(base, (len, _))| **base + len > from)
        .map_or(from, |(&base, _)| base);
    for (&base, (len, slice)) in physical.views.range(first..to) {
        let section = Arc::as_ptr(&slice.section) as usize;
        let mut at = if base < from { base + (from - base).next_multiple_of(PAGE) } else { base };
        while at < (base + len).min(to) {
            out.push((at, [section, slice.index + (at - base) / PAGE]));
            at += PAGE;
        }
    }
    true
}

/// Whether every page of `pages` is shown at `base` on, page after page, by
/// the views mapped now: mapping them there again changes nothing.
fn shown_already(physical: &Physical, base: usize, pages: &[usize]) -> bool {
    pages.iter().enumerate().all(|(k, page)| {
        let at = base + k * PAGE;
        let Some(want) = physical.placed(*page) else {
            return false;
        };
        physical
            .views
            .range(..=at)
            .next_back()
            .filter(|(start, (size, _))| at < *start + size)
            .is_some_and(|(start, (_, slice))| {
                Arc::ptr_eq(&slice.section, &want.section) && slice.index + (at - start) / PAGE == want.index
            })
    })
}

/// One page at each address; null `pages`, or a page number 0, unmaps
/// (the title passes 0 for addresses to clear).
pub extern "system" fn XMemMapPhysicalPagesScatter(
    addresses: *const *mut c_void,
    n: usize,
    pages: *const usize,
) -> BOOL {
    if addresses.is_null() {
        return 0;
    }
    // Addresses that follow one another and are all mapped or all cleared
    // go to `XMemMapPhysicalPages` as one run: one view for the pages that
    // also follow one another in their section, one call to take a run
    // away. A view per page made tens of thousands of views, and under
    // Wine every view mapped or taken away costs a walk of the server's
    // list of them all, under the lock over the process's memory map (0.3
    // to 0.4 ms each with the world loaded). Windows cannot cut
    // a mapped view, so a later change of one page of a run takes its view
    // away whole and maps the rest again; a title thread touching the rest
    // in that moment faults, waits and goes on
    // (`larp_gpu::title_memory_remapping`'s handler).
    #[cfg(feature = "diagnostics")]
    {
        // SAFETY: the title passes `n` addresses and, unless null, `n` pages.
        let (addresses, pages) = unsafe {
            (std::slice::from_raw_parts(addresses, n), (!pages.is_null()).then(|| std::slice::from_raw_parts(pages, n)))
        };
        let clear = |i: usize| pages.is_none_or(|p| p[i] == 0);
        let runs = (0..n)
            .filter(|&i| i == 0 || addresses[i] as usize != addresses[i - 1] as usize + PAGE || clear(i) != clear(i - 1))
            .count();
        larp_gpu::mapping_note(0, 1);
        larp_gpu::mapping_note(1, n as u64);
        larp_gpu::mapping_note(2, runs as u64);
    }
    // The runs' calls below are counted as the scattered mapping's.
    #[cfg(feature = "diagnostics")]
    let _scattering = {
        struct Scattering;
        impl Drop for Scattering {
            fn drop(&mut self) {
                IN_SCATTER.set(false);
            }
        }
        IN_SCATTER.set(true);
        Scattering
    };
    // SAFETY: the title passes `n` addresses and, unless null, `n` pages.
    let address = |i: usize| unsafe { *addresses.add(i) };
    // SAFETY: as above.
    let clear = |i: usize| pages.is_null() || unsafe { *pages.add(i) } == 0;
    // Pages shown already where the title maps them stay out of the runs
    // (a run with one of them inside would be taken away and mapped again
    // whole, a gap over a page that does not change).
    let shown: Vec<bool> = {
        let physical = physical();
        (0..n)
            .map(|i| {
                // SAFETY: inside the title's `n` pages.
                !clear(i) && shown_already(&physical, address(i) as usize, unsafe { std::slice::from_raw_parts(pages.add(i), 1) })
            })
            .collect()
    };
    let mut i = 0;
    while i < n {
        if shown[i] {
            larp_gpu::mapping_note(3, 1);
            i += 1;
            continue;
        }
        let mut run = 1;
        while i + run < n
            && !shown[i + run]
            && address(i + run) as usize == address(i) as usize + run * PAGE
            && clear(i + run) == clear(i)
        {
            run += 1;
        }
        // SAFETY: inside the title's `n` pages.
        let page = if clear(i) { std::ptr::null() } else { unsafe { pages.add(i) } };
        if XMemMapPhysicalPages(address(i), run, page).is_null() {
            return 0;
        }
        i += run;
    }
    1
}

/// The most a view grows to by joining its neighbours ([`map_joined`]). A
/// view is taken away and mapped again whole for every page that joins it
/// and for every page of it the title changes, and for that moment none of
/// it is mapped.
const VIEW_MOST: usize = 64 * PAGE;

/// [`map`], after joining the view to its neighbours: where the view that
/// ends at `base` shows the places just before `slice`'s in the same
/// section, or the view that starts at the range's end those just after,
/// that view is taken away and one view is mapped over both, up to
/// [`VIEW_MOST`]. So the views follow the places whatever the order the
/// title maps its pages in: its pool at start-up goes page by page, 47,380
/// calls, and one view a page left as many views for the system to keep,
/// which under Wine every later change of mapping walks (the server's list
/// of a process's views: 0.3 to 0.4 ms a call with 50,000 of them,
/// in two runs). The caller's change of mapping holds the neighbours
/// too ([`joins`]).
fn map_joined(
    physical: &mut Physical,
    mut base: usize,
    mut len: usize,
    mut slice: Slice,
) -> Result<(), u32> {
    let fresh = (base, base + len);
    let mut joined = 0;
    if let Some((&at, (size, s))) = physical.views.range(..base).next_back()
        && at + size == base
        && size + len <= VIEW_MOST
        && Arc::ptr_eq(&s.section, &slice.section)
        && s.index + size / PAGE == slice.index
    {
        // Same section. Keep our reference and move its start back.
        (base, len, slice.index) = (at, len + size, s.index);
        lift(physical, at);
        joined += 1;
    }
    if let Some((size, s)) = physical.views.get(&(base + len))
        && size + len <= VIEW_MOST
        && Arc::ptr_eq(&s.section, &slice.section)
        && s.index == slice.index + len / PAGE
    {
        let size = *size;
        lift(physical, base + len);
        len += size;
        joined += 1;
    }
    if joined == 0 {
        return map(physical, base, len, slice, fresh);
    }
    larp_gpu::title_memory_view_short(larp_gpu::ViewShort::Joined, joined);
    // One placeholder under the view to be: `map` then maps at once.
    join(physical, base, len);
    map_lifted(physical, base, len, slice, fresh, map)
}

/// Neighbour recovery adapted from pLexiiCoGrapher's #1393 (50352ad53a6b).
/// A failed commit can leave the whole joined range empty. Page fallback
/// can instead leave any prefix mapped, including part of a neighbour.
/// Restore only holes outside `fresh`, still under the caller's table lock
/// and expanded remapping guard. Both neighbours were contiguous with
/// `slice` in the same section, so their offsets follow from the address.
fn map_lifted(
    physical: &mut Physical,
    base: usize,
    len: usize,
    slice: Slice,
    fresh: (usize, usize),
    mut place: impl FnMut(&mut Physical, usize, usize, Slice, (usize, usize)) -> Result<(), u32>,
) -> Result<(), u32> {
    let Err(original) = place(physical, base, len, slice.clone(), fresh) else {
        return Ok(());
    };
    for (mut at, end) in [(base, fresh.0), (fresh.1, base + len)] {
        while at < end {
            if let Some((&start, &(size, _))) = physical.views.range(..=at).next_back()
                && start + size > at
            {
                at = start + size;
                continue;
            }
            let next = physical
                .views
                .range(at..end)
                .next()
                .map_or(end, |(&start, _)| start);
            let missing = Slice {
                section: slice.section.clone(),
                index: slice.index + (at - base) / PAGE,
            };
            if let Err(error) = place(physical, at, next - at, missing, (at, at)) {
                tracing::error!(
                    address = format_args!("{at:#x}"),
                    len = next - at,
                    error,
                    original,
                    "physical pages: could not fully restore lifted neighbour"
                );
            }
            at = next;
        }
    }
    Err(original)
}

/// The bytes a mapping of `[from, to)` changes with the neighbours
/// [`map_joined`] may join: the view ending at `from` and the one starting
/// at `to`, where they could still grow.
fn joins(physical: &Physical, from: usize, to: usize) -> (usize, usize) {
    let mut reach = (from, to);
    if let Some((&at, &(size, _))) = physical.views.range(..from).next_back()
        && at + size == from
        && size < VIEW_MOST
    {
        reach.0 = at;
    }
    if let Some(&(size, _)) = physical.views.get(&to)
        && size < VIEW_MOST
    {
        reach.1 = to + size;
    }
    reach
}

/// Takes the whole view at `at` away, to be mapped again at once as part
/// of a longer one: what it shows does not change, and the GPU side is
/// told so (`larp_gpu::title_memory_view_again`: as for what stays of a
/// view `unmap` cuts).
fn lift(physical: &mut Physical, at: usize) {
    let Some((size, _)) = physical.views.remove(&at) else {
        return;
    };
    larp_gpu::title_memory_view_again(at, size);
    // SAFETY: a view we mapped; it becomes a placeholder again.
    let unmapped = larp_gpu::mapping_call(true, || unsafe {
        UnmapViewOfFile2(GetCurrentProcess(), MEMORY_MAPPED_VIEW_ADDRESS { Value: at as *mut c_void }, MEM_PRESERVE_PLACEHOLDER)
    });
    if unmapped != 0 {
        physical.placeholders.one(at, size);
    }
    larp_gpu::title_memory_view_call(false, size / PAGE, physical.views.len());
}

/// Joins the placeholders `[base, base + len)` lies over into one of
/// exactly that range: its first and last page are split out of the
/// placeholders that hold them, which makes the range's ends placeholder
/// ends, and those between are joined. Whether it is one now. None of that
/// asks the server anything under Wine.
///
/// An end of the range known to be a placeholder's end already is not split
/// out first. A view lifted to be joined leaves a placeholder of exactly its
/// range ([`lift`]), so a page that joins the view before it finds the
/// range's start known: at one frame reset the title mapped 28,700 pages one
/// by one, each joining the view before it, and each join split a first page
/// out that the joining put back. If the join fails without a split the
/// belief was wrong, and the range is joined with both, as it was before.
fn join(physical: &mut Physical, base: usize, len: usize) -> bool {
    if physical.placeholders.exact(base, len) {
        return true;
    }
    let known = [physical.placeholders.starts(base), physical.placeholders.ends(base + len)];
    join_split(physical, base, len, known) || (known != [false; 2] && join_split(physical, base, len, [false; 2]))
}

/// [`join`] with the range's first and last page split out, but for the
/// ends `spared` (the start, the end).
fn join_split(physical: &mut Physical, base: usize, len: usize, spared: [bool; 2]) -> bool {
    for (edge, spared) in [base, base + len - PAGE].into_iter().zip(spared) {
        if spared {
            continue;
        }
        // SAFETY: splits a placeholder around one page (failing harmlessly
        // when the page is the whole placeholder); acts only on
        // placeholders.
        let split = larp_gpu::mapping_call_of(
            larp_gpu::MappingCall::Split,
            || unsafe { VirtualFree(edge as *mut c_void, PAGE, MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER) != 0 },
            |&split| split,
        );
        if split {
            physical.placeholders.split(edge, PAGE);
        }
    }
    // SAFETY: joins placeholders that lie side by side over exactly the
    // range; fails and changes nothing otherwise.
    let joined = larp_gpu::mapping_call_of(
        larp_gpu::MappingCall::Split,
        || unsafe { VirtualFree(base as *mut c_void, len, MEM_RELEASE | MEM_COALESCE_PLACEHOLDERS) != 0 },
        |&joined| joined,
    );
    if joined {
        physical.placeholders.one(base, len);
    }
    joined
}

/// Maps `slice` and the slices after it over `[base, base + len)`, which
/// must lie in one placeholder. `fresh` (start, end) is the part of the
/// range that shows the title something new; the rest showed the same
/// pages a moment ago in a view taken away for this one (what stays of a
/// view cut, a neighbour joined), and the GPU side is told nothing of it
/// but the view.
fn map(
    physical: &mut Physical,
    base: usize,
    len: usize,
    slice: Slice,
    fresh: (usize, usize),
) -> Result<(), u32> {
    // SAFETY: maps the section in place of the placeholder that is exactly
    // the range; changes nothing where there is none.
    // (Timed with larp_gpu's memory-map calls in diagnostics builds.)
    let replace = || {
        larp_gpu::mapping_call(false, || unsafe {
            let view = MapViewOfFile3(
                slice.section.0,
                GetCurrentProcess(),
                base as *const c_void,
                (slice.index * PAGE) as u64,
                len,
                MEM_REPLACE_PLACEHOLDER,
                PAGE_READWRITE,
                std::ptr::null_mut(),
                0,
            );
            if view.Value as usize == base {
                Ok(view)
            } else {
                // Capture the host error before diagnostics or recovery calls.
                Err(GetLastError())
            }
        })
    };
    // Where the range is known to be exactly one placeholder (a page mapped
    // before and taken away since: every mapping of it after the first), a
    // split would fail and change nothing: the view is mapped without one.
    // If that fails the belief was wrong; it is forgotten and the mapping
    // goes on as it would have: split, map.
    let mut view = Err(0);
    if physical.placeholders.exact(base, len) {
        larp_gpu::mapping_note(4, 1);
        view = replace();
        if view.is_err() {
            larp_gpu::mapping_note(5, 1);
            physical.placeholders.forget(base, len);
        }
    }
    if view.is_err() {
        // SAFETY: splits the placeholder around the range (failing
        // harmlessly when the range is the whole placeholder or lies over
        // several); acts only on placeholders.
        let split = larp_gpu::mapping_call_of(
            larp_gpu::MappingCall::Split,
            || unsafe { VirtualFree(base as *mut c_void, len, MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER) != 0 },
            |&split| split,
        );
        if split {
            physical.placeholders.split(base, len);
        }
        view = replace();
    }
    // A range of several pages may lie over several placeholders (pages
    // taken away one by one leave one each, and the split above only works
    // inside one): they are joined into one, which the view replaces.
    if view.is_err() && len > PAGE && join(physical, base, len) {
        view = replace();
    }
    // Still not: page by page, each inside the placeholder that holds it.
    if view.is_err() && len > PAGE {
        larp_gpu::title_memory_view_short(larp_gpu::ViewShort::Placeholders, len / PAGE);
        let mut first_error = None;
        for k in 0..len / PAGE {
            let slice = Slice { index: slice.index + k, section: slice.section.clone() };
            if let Err(error) = map(physical, base + k * PAGE, PAGE, slice, fresh) {
                // Stop the request at its first failure. When putting old pages
                // back, give every remaining page a chance even if one fails.
                if fresh.0 < fresh.1 {
                    return Err(error);
                }
                first_error.get_or_insert(error);
            }
        }
        return first_error.map_or(Ok(()), Err);
    }
    let view = view.inspect_err(|&error| {
        tracing::warn!(
            address = format_args!("{base:#x}"),
            len,
            error = %std::io::Error::from_raw_os_error(error as i32),
            "physical pages: mapping failed"
        );
    })?;
    // A view now: no placeholder there.
    physical.placeholders.forget(base, len);
    // Old pages keep their section commitment (or the pool's lazy policy).
    let (from, to) = (fresh.0.clamp(base, base + len), fresh.1.clamp(base, base + len));
    if from < to {
        if let Err(error) = commit(base, len, &slice) {
            // SAFETY: the view just mapped, back to a placeholder.
            if unsafe { UnmapViewOfFile2(GetCurrentProcess(), view, MEM_PRESERVE_PLACEHOLDER) } != 0 {
                physical.placeholders.one(base, len);
            }
            return Err(error);
        }
        // New contents, read-write: the GPU side's copies no longer guard it.
        larp_gpu::title_memory_remapped(from, to - from);
    }
    // What the range shows now: what the GPU side reads in place, and the
    // addresses that show the same bytes (`larp_gpu` `titleviews`).
    larp_gpu::title_memory_view(base, len, slice.section.0 as usize, (slice.index * PAGE) as u64);
    physical.views.insert(base, (len, slice));
    larp_gpu::title_memory_view_call(true, len / PAGE, physical.views.len());
    Ok(())
}

/// Commits the section pages a view shows, `slice` and those after it (once
/// per page, whichever view: a page committed through one view is committed
/// in the section, for all).
fn commit(base: usize, len: usize, slice: &Slice) -> Result<(), u32> {
    use std::sync::atomic::Ordering::{Acquire, Release};
    let pages = slice.index..slice.index + len.div_ceil(PAGE);
    if slice.section.4 {
        return Ok(());
    }
    let committed = &slice.section.1;
    if pages.clone().all(|i| committed[i / 64].load(Acquire) >> (i % 64) & 1 != 0) {
        return Ok(());
    }
    // SAFETY: `[base, base + len)` is a view of a reserved section.
    if !unsafe { VirtualAlloc(base as *const c_void, len, MEM_COMMIT, PAGE_READWRITE) }.is_null() {
        for i in pages {
            committed[i / 64].fetch_or(1 << (i % 64), Release);
        }
        return Ok(());
    }
    // SAFETY: VirtualAlloc just failed on this thread.
    let code = unsafe { GetLastError() };
    let error = std::io::Error::from_raw_os_error(code as i32);
    if code == ERROR_COMMITMENT_LIMIT {
        let mut info = PERFORMANCE_INFORMATION {
            cb: size_of::<PERFORMANCE_INFORMATION>() as u32,
            ..Default::default()
        };
        // SAFETY: the buffer and size describe a writable PERFORMANCE_INFORMATION.
        let queried = unsafe { K32GetPerformanceInfo(&mut info, info.cb) } != 0;
        larp_loader::log_crash(&commit_limit_message(len, &error, queried.then_some(&info)));
    } else {
        tracing::warn!(len, %error, "physical pages: committing failed");
    }
    Err(code)
}

fn commit_limit_message(
    len: usize,
    error: &std::io::Error,
    info: Option<&PERFORMANCE_INFORMATION>,
) -> String {
    let mut message = format!(
        "larp: Windows commit limit reached while committing {len} bytes of physical pages: {error}.\n"
    );
    if let Some(info) = info {
        use std::fmt::Write;

        let committed = info.CommitTotal * info.PageSize / MIB;
        let limit = info.CommitLimit * info.PageSize / MIB;
        let _ = writeln!(
            message,
            "System commit: {committed} MiB of {limit} MiB in use."
        );
    }
    message.push_str(
        "Close other applications or increase the Windows paging file size, then retry.\n",
    );
    message
}

/// Start and end of the bytes whose mapping `unmap(physical, base, len)`
/// and mapping `[base, base + len)` again change: the range, and the whole
/// of the views reaching out of it (`unmap` takes them away and maps what
/// stays of them again).
fn reach(physical: &Physical, base: usize, len: usize) -> (usize, usize) {
    let end = base.saturating_add(len);
    if len == 0 {
        return (base, end); // `unmap` changes nothing
    }
    let mut reach = (base, end);
    // As `unmap` finds them: the view holding `base`, the last starting
    // inside (views do not overlap).
    if let Some((&at, &(size, _))) = physical.views.range(..=base).next_back()
        && at + size > base
    {
        reach = (at, end.max(at + size));
    }
    if let Some((&at, &(size, _))) = physical.views.range(base + 1..end).next_back() {
        reach.1 = reach.1.max(at + size);
    }
    reach
}

/// Returns `[base, base + len)` to placeholders; views reaching past it
/// are mapped again outside it.
fn unmap(physical: &mut Physical, base: usize, len: usize) {
    // No bytes: no view to return. The search below would still find the
    // view holding `base` and cut it in two there, and its range of views
    // starting inside would run backwards (which `BTreeMap` panics on).
    if len == 0 {
        return;
    }
    let end = base + len;
    // Views do not overlap: the one holding `base`, then those starting
    // inside.
    let first = physical
        .views
        .range(..=base)
        .next_back()
        .filter(|(at, (size, _))| *at + size > base)
        .map(|(at, _)| *at);
    let hit: Vec<usize> = first
        .into_iter()
        .chain(physical.views.range(base + 1..end).map(|(at, _)| *at))
        .collect();
    for at in hit {
        let Some((size, slice)) = physical.views.remove(&at) else {
            continue;
        };
        // The part that goes shows nothing from here on; the rest is mapped
        // again below at the same addresses and shows what it showed: the
        // GPU side gives up its guards there (the new views are read-write)
        // and is told nothing else, so that no page the title still uses
        // reads as gone for a moment (a placed texture looked at again).
        let (gone, gone_end) = (at.max(base), (at + size).min(end));
        larp_gpu::title_memory_remapped(gone, gone_end - gone);
        if at < gone {
            larp_gpu::title_memory_view_again(at, gone - at);
        }
        if gone_end < at + size {
            larp_gpu::title_memory_view_again(gone_end, at + size - gone_end);
        }
        // SAFETY: a view we mapped; it becomes a placeholder again.
        let unmapped = larp_gpu::mapping_call(true, || unsafe {
            UnmapViewOfFile2(
                GetCurrentProcess(),
                MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: at as *mut c_void,
                },
                MEM_PRESERVE_PLACEHOLDER,
            )
        });
        // A placeholder of exactly the view's range (what is mapped again
        // of it below splits it).
        if unmapped != 0 {
            physical.placeholders.one(at, size);
        }
        larp_gpu::title_memory_view_call(false, size / PAGE, physical.views.len());
        let again = base.saturating_sub(at) + (at + size).saturating_sub(end);
        if again > 0 {
            larp_gpu::title_memory_view_cut(again / PAGE);
        }
        if at < base {
            let _ = map(physical, at, base - at, slice.clone(), (at, at));
        }
        if at + size > end {
            let index = slice.index + (end - at) / PAGE;
            let _ = map(physical, end, at + size - end, Slice { index, ..slice }, (end, end));
        }
    }
}

/// The oldest layout we know; newer titles pass other flag values (Minecraft
/// 0x20000001) and read the same leading fields.
#[repr(C)]
#[derive(Debug, Default)]
pub struct WorkingSet {
    pub title_limit: usize,
    pub title_used: usize,
    pub tools_limit: usize,
    pub tools_used: usize,
    pub stack_used: u32,
    pub physical_pages: u32,
    pub gpu_optimal_limit: usize,
    pub gpu_optimal_used: usize,
    pub tools_gpu_optimal_limit: usize,
    pub tools_gpu_optimal_used: usize,
    pub kernel_pool_used: u32,
    pub kernel_pool_limit: u32,
}

/// The title's budget and our process's commit as what it uses. No tools
/// memory: a retail console.
// shortcut: all fields are filled whatever the flags ask for, and use is
// not split by bandwidth class (GPU-optimal use reads 0); track
// allocations per class if a title budgets from that field.
pub extern "system" fn XMemGetWorkingSetStatistics(_which: u32, out: *mut WorkingSet) -> BOOL {
    if out.is_null() {
        return 0;
    }
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: our own process and a sized structure.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    let (gpu_optimal, standard) = larp_gpu::console::current().title_memory();
    let stats = WorkingSet {
        title_limit: gpu_optimal + standard - TRANSFERRED.load(Ordering::Relaxed),
        title_used: counters.PagefileUsage,
        gpu_optimal_limit: gpu_optimal,
        ..Default::default()
    };
    // What the title is told, logged at the first asking and at every
    // 1,024th: "used" is all the process has committed, the layer's own
    // memory and the card's included (27 GB in one run's gameplay against a
    // limit of 13.5 GB). A title that budgets its streaming from these two
    // figures believes it is far over its limit.
    // shortcut: the figure is not yet the title's own memory alone (its
    // heaps and the pages it mapped); count those if this line shows the
    // title asking.
    static ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let asked = ASKED.fetch_add(1, Ordering::Relaxed);
    if asked.is_multiple_of(1024) {
        tracing::debug!(
            asked = asked + 1,
            which = _which,
            limit_mb = stats.title_limit >> 20,
            used_mb = stats.title_used >> 20,
            "title memory: the title asked how much it uses"
        );
    }
    // SAFETY: checked non-null; the title passes room for the structure.
    unsafe { out.write(stats) };
    1
}

/// Hands title memory (standard, in 2 MiB pages) to the system. The other
/// transfers involve tools memory, which a retail console has none of.
pub extern "system" fn XMemTransferMemory(kind: u32, size: usize) -> BOOL {
    const TITLE_TO_SYSTEM: u32 = 0;
    tracing::debug!(kind, size, "XMemTransferMemory: called");
    if size == 0 {
        return 1;
    }
    let Some(size) = size.checked_next_multiple_of(2 * MIB) else {
        return 0;
    };
    let standard = larp_gpu::console::current().title_memory().1;
    let moved = kind == TITLE_TO_SYSTEM
        && TRANSFERRED
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |t| {
                t.checked_add(size).filter(|&t| t <= standard)
            })
            .is_ok();
    moved.into()
}

pub(crate) fn module() -> HleModule {
    larp_gpu::regions::mapped_pages_from(mapped_pages);
    HleModule {
        name: "xmem",
        dlls: &["xmem.dll"],
        exports: vec![
            hle_export!(XMemAlloc),
            hle_export!(XMemFree),
            hle_export!(XMemAllocDefault),
            hle_export!(XMemFreeDefault),
            hle_export!(XMemIsToolsMemAvailable),
            hle_export!(XMemAllocatePhysicalPages),
            hle_export!(XMemFreePhysicalPages),
            hle_export!(XMemMapPhysicalPages),
            hle_export!(XMemMapPhysicalPagesScatter),
            hle_export!(XMemVirtualAlloc),
            hle_export!(XMemVirtualQuery),
            hle_export!(XMemGetWorkingSetStatistics),
            hle_export!(XMemTransferMemory),
        ],
    }
}

#[cfg(test)]
mod low4g_tests {
    use super::*;
    use std::ptr::null_mut;

    const LOW: u64 = GRAPHICS | ADDRESS_32BIT;

    // One private 64 KiB reservation per test. Never touch the process-wide
    // slot or fill the address space to force a failure.
    fn reserve() -> *mut c_void {
        let at = host_alloc(null_mut(), PAGE, MEM_RESERVE, PAGE_NOACCESS, LOW, 0).unwrap();
        assert!((at as usize) + PAGE <= 1 << 32);
        at
    }

    #[test]
    fn a_failed_low_request_releases_once_and_retries_as_a_placeholder() {
        let held = Mutex::new(Some(reserve() as usize));
        let mut calls = 0;
        let placed = allocate_with_cushion(&held, null_mut(), LOW, || {
            calls += 1;
            if calls == 1 {
                return Err(ERROR_NOT_ENOUGH_MEMORY);
            }
            host_alloc(
                null_mut(),
                PAGE,
                MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
                PAGE_NOACCESS,
                LOW,
                0,
            )
        })
        .unwrap();
        assert_eq!(calls, 2);
        assert!(held.lock().unwrap().is_none());
        assert!((placed as usize) + PAGE <= 1 << 32);
        // SAFETY: release the test's new placeholder at its original base.
        assert_ne!(unsafe { VirtualFree(placed, 0, MEM_RELEASE) }, 0);
    }

    #[test]
    fn fixed_high_successful_and_unrelated_failures_keep_the_reservation() {
        let at = reserve();
        let held = Mutex::new(Some(at as usize));
        for (base, flags, answer) in [
            (at, LOW, Err(ERROR_NOT_ENOUGH_MEMORY)),
            (null_mut(), GRAPHICS, Err(ERROR_NOT_ENOUGH_MEMORY)),
            (null_mut(), LOW, Err(ERROR_COMMITMENT_LIMIT)),
            (null_mut(), LOW, Ok(at)),
        ] {
            let mut calls = 0;
            let result = allocate_with_cushion(&held, base, flags, || {
                calls += 1;
                answer
            });
            assert_eq!(calls, 1);
            assert_eq!(result, answer);
            assert_eq!(*held.lock().unwrap(), Some(at as usize));
        }
        // SAFETY: all four cases left our reservation intact.
        assert_ne!(unsafe { VirtualFree(at, 0, MEM_RELEASE) }, 0);
    }

    #[test]
    fn retry_failure_surfaces_the_last_error_and_cannot_retry_again() {
        let held = Mutex::new(Some(reserve() as usize));
        let mut errors = [ERROR_OUTOFMEMORY, ERROR_COMMITMENT_LIMIT, ERROR_OUTOFMEMORY].into_iter();
        for expected in [ERROR_COMMITMENT_LIMIT, ERROR_OUTOFMEMORY] {
            let result =
                allocate_with_cushion(&held, null_mut(), LOW, || Err(errors.next().unwrap()));
            assert_eq!(result, Err(expected));
            assert!(held.lock().unwrap().is_none());
        }
        assert_eq!(errors.next(), None);
    }
}

#[cfg(test)]
mod joined_mapping_tests {
    use super::*;

    // Only section identity is used. The static retains the inert handle
    // for the process lifetime, so even Drop makes no host calls.
    static SECTION: LazyLock<Arc<Section>> = LazyLock::new(|| {
        Arc::new(Section(
            std::ptr::null_mut(),
            Box::default(),
            32 * PAGE,
            Mutex::default(),
            false,
        ))
    });

    // Three old pages, two requested pages and three old pages. Simulate
    // the views left by the first attempt, then record each repair in pages.
    fn simulate(
        original: Result<(), u32>,
        existing: &[(usize, usize)],
        fail_restore: Option<usize>,
    ) -> Vec<(usize, usize)> {
        const BASE: usize = 11 * PAGE;
        const INDEX: usize = 17;
        let fresh = (BASE + 3 * PAGE, BASE + 5 * PAGE);
        let mut physical = Physical::default();
        let mut attempts = Vec::new();
        let mut first = true;
        let result = map_lifted(
            &mut physical,
            BASE,
            8 * PAGE,
            Slice { section: Arc::clone(&SECTION), index: INDEX },
            fresh,
            |physical, at, len, slice, new| {
                let page = (at - BASE) / PAGE;
                assert!(Arc::ptr_eq(&slice.section, &SECTION));
                assert_eq!(slice.index, INDEX + page);
                if first {
                    first = false;
                    assert_eq!((at, len, new), (BASE, 8 * PAGE, fresh));
                    for &(start, size) in existing {
                        let shown = Slice { section: Arc::clone(&SECTION), index: INDEX + start };
                        physical.views.insert(BASE + start * PAGE, (size * PAGE, shown));
                    }
                    return original;
                }
                assert_eq!(new, (at, at), "recovery must never request fresh contents");
                assert!(len > 0 && len.is_multiple_of(PAGE));
                assert!(at + len <= fresh.0 || at >= fresh.1);
                assert!(physical.views.iter().all(|(&start, &(size, _))| {
                    start + size <= at || start >= at + len
                }));
                attempts.push((page, len / PAGE));
                if fail_restore == Some(page) {
                    return Err(ERROR_OUTOFMEMORY);
                }
                physical.views.insert(at, (len, slice));
                Ok(())
            },
        );
        assert!(!first);
        assert_eq!(result, original);
        for &(start, size) in existing {
            let (len, shown) = &physical.views[&(BASE + start * PAGE)];
            assert_eq!((*len, shown.index), (size * PAGE, INDEX + start));
        }
        attempts
    }

    #[test]
    fn middle_failure_after_left_fallback_restores_right() {
        let left = [(0, 1), (1, 1), (2, 1)];
        assert_eq!(simulate(Err(ERROR_NOT_ENOUGH_MEMORY), &left, None), [(5, 3)]);
        let partial_request = [(0, 3), (3, 1)];
        assert_eq!(
            simulate(Err(ERROR_NOT_ENOUGH_MEMORY), &partial_request, None),
            [(5, 3)]
        );
    }

    #[test]
    fn partial_neighbours_resume_at_the_missing_section_offset() {
        let failed = Err(ERROR_NOT_ENOUGH_MEMORY);
        assert_eq!(simulate(failed, &[(0, 1)], None), [(1, 2), (5, 3)]);
        // A later failure leaves the requested pages mapped too.
        assert_eq!(simulate(failed, &[(0, 3), (3, 2), (5, 1)], None), [(6, 2)]);
    }

    #[test]
    fn recovery_preserves_views_inside_and_across_the_edges_of_a_gap() {
        let existing = [(1, 1), (3, 3), (7, 1)];
        assert_eq!(
            simulate(Err(ERROR_NOT_ENOUGH_MEMORY), &existing, None),
            [(0, 1), (2, 1), (6, 1)]
        );
    }

    #[test]
    fn failed_commit_restores_both_neighbours_and_leaves_the_request_empty() {
        assert_eq!(simulate(Err(ERROR_COMMITMENT_LIMIT), &[], None), [(0, 3), (5, 3)]);
    }

    #[test]
    fn a_failed_repair_keeps_the_original_error_and_still_attempts_the_other_side() {
        assert_eq!(simulate(Err(ERROR_COMMITMENT_LIMIT), &[], Some(0)), [(0, 3), (5, 3)]);
    }

    #[test]
    fn successful_join_needs_no_repair() {
        assert!(simulate(Ok(()), &[(0, 8)], None).is_empty());
    }
}

#[cfg(test)]
mod placeholder_tests {
    use super::*;

    #[cfg(all(windows, target_arch = "x86_64"))]
    mod wine_sentinel;

    /// A reservation of `PAGES` placeholder pages cut at `cuts` (pages from
    /// its start), with the placeholders `known` (start and length in
    /// pages) believed, and a view mapped in place of the placeholder that
    /// starts at page `view`: its base and the beliefs.
    fn placeholders_cut(cuts: &[usize], known: &[(usize, usize)], view: Option<usize>) -> (usize, Physical) {
        // SAFETY: reserves a placeholder of our own.
        let base = unsafe {
            VirtualAlloc2(
                std::ptr::null_mut(),
                std::ptr::null(),
                PAGES * PAGE,
                MEM_RESERVE | MEM_RESERVE_PLACEHOLDER,
                PAGE_NOACCESS,
                std::ptr::null_mut(),
                0,
            )
        } as usize;
        assert_ne!(base, 0);
        let mut from = 0;
        for &cut in cuts {
            // SAFETY: splits `[from, cut)` out of the placeholder that is the reservation's rest.
            let split = unsafe {
                VirtualFree((base + from * PAGE) as *mut c_void, (cut - from) * PAGE, MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER)
            };
            assert_ne!(split, 0);
            if view == Some(from) {
                let len = (cut - from) * PAGE;
                // SAFETY: a section of our own, mapped in place of the
                // placeholder just split out; the view keeps the section.
                let mapped = unsafe {
                    let section =
                        CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE | SEC_RESERVE, 0, len as u32, std::ptr::null());
                    assert!(!section.is_null());
                    let mapped = MapViewOfFile3(
                        section,
                        GetCurrentProcess(),
                        (base + from * PAGE) as *const c_void,
                        0,
                        len,
                        MEM_REPLACE_PLACEHOLDER,
                        PAGE_READWRITE,
                        std::ptr::null_mut(),
                        0,
                    );
                    CloseHandle(section);
                    mapped
                };
                assert_eq!(mapped.Value as usize, base + from * PAGE);
            }
            from = cut;
        }
        let mut physical = Physical::default();
        for &(at, len) in known {
            physical.placeholders.0.insert(base + at * PAGE, len * PAGE);
        }
        (base, physical)
    }
    const PAGES: usize = 16;

    /// The placeholders (and a view in place of one) the system has over the
    /// reservation at `base` (start and length in pages), which are then
    /// released.
    fn placeholders_there(base: usize) -> Vec<(usize, usize)> {
        let (mut there, mut at) = (Vec::new(), base);
        while at < base + PAGES * PAGE {
            // SAFETY: a plain query of our own reservation.
            let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            let got = unsafe { VirtualQueryEx(GetCurrentProcess(), at as *const c_void, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
            assert_ne!(got, 0);
            assert_eq!(info.AllocationBase as usize, at, "a placeholder starts where the one before ends");
            there.push(((at - base) / PAGE, info.RegionSize / PAGE));
            // SAFETY: releases a placeholder of our own, or takes our view away.
            let released = unsafe {
                if info.Type == windows_sys::Win32::System::Memory::MEM_MAPPED {
                    UnmapViewOfFile2(GetCurrentProcess(), MEMORY_MAPPED_VIEW_ADDRESS { Value: at as *mut c_void }, 0)
                } else {
                    VirtualFree(at as *mut c_void, 0, MEM_RELEASE)
                }
            };
            assert_ne!(released, 0);
            at += info.RegionSize;
        }
        there
    }

    #[cfg(windows)]
    #[test]
    fn failed_join_restores_only_missing_neighbour_pages() {
        use std::sync::atomic::AtomicU64;
        use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;

        fn section(pages: usize) -> Arc<Section> {
            let size = pages * PAGE;
            // SAFETY: unnamed pagefile section, owned and closed by Section.
            let handle = unsafe {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE | SEC_COMMIT,
                    0,
                    size as u32,
                    std::ptr::null(),
                )
            };
            assert!(!handle.is_null());
            let committed = Box::new([AtomicU64::new(u64::MAX)]);
            Arc::new(Section(handle, committed, size, Mutex::default(), false))
        }

        struct Reservation(usize);
        impl Drop for Reservation {
            fn drop(&mut self) {
                // Forget all views before another test can reuse any address,
                // even on assertion failure. Release actual views and holes.
                larp_gpu::title_memory_view_again(self.0, PAGES * PAGE);
                let _ = placeholders_there(self.0);
            }
        }

        // Two old pages, two requested pages, three old pages. A separate
        // view blocks the first request page so fallback maps the left
        // neighbour page by page and stops before reaching the right one.
        let (base, mut physical) = placeholders_cut(&[2, 3, 4, 7], &[], None);
        let _changing = larp_gpu::title_memory_remapping(base, PAGES * PAGE);
        let _reservation = Reservation(base);
        let old = section(10);
        let blocker = section(1);
        let at = |page: usize| base + page * PAGE;
        let original = |page: usize| Slice { section: old.clone(), index: 3 + page };
        for (start, end, slice) in [
            (0, 2, original(0)),
            (2, 3, Slice { section: blocker.clone(), index: 0 }),
            (4, 7, original(4)),
        ] {
            map(&mut physical, at(start), at(end) - at(start), slice, (at(start), at(end))).unwrap();
            for page in start..end {
                // SAFETY: our newly mapped, committed, writable section.
                unsafe { (at(page) as *mut u8).write(0xa0 + page as u8) };
            }
        }

        assert_eq!(physical.views[&base].0, 2 * PAGE);
        assert_eq!(physical.views[&at(4)].0, 3 * PAGE);
        assert!(map_joined(&mut physical, at(2), 2 * PAGE, original(2)).is_err());
        assert_eq!(physical.views[&base].0, PAGE, "fallback split the original left view");
        for page in 0..7 {
            let address = at(page);
            let view = physical
                .views
                .range(..=address)
                .next_back()
                .filter(|(start, (len, _))| **start + len > address);
            let mut byte = 0u8;
            // SAFETY: Windows checks the source even if recovery left a hole.
            let read = unsafe {
                ReadProcessMemory(
                    GetCurrentProcess(),
                    address as *const _,
                    (&raw mut byte).cast(),
                    1,
                    std::ptr::null_mut(),
                )
            };
            if page == 3 {
                assert!(view.is_none());
                assert_eq!(read, 0, "the remaining requested page must stay empty");
                continue;
            }
            let (&start, (_, shown)) = view.unwrap();
            let (section, index) = if page == 2 { (&blocker, 0) } else { (&old, 3 + page) };
            assert!(Arc::ptr_eq(&shown.section, section));
            assert_eq!(shown.index + (address - start) / PAGE, index);
            assert_ne!(read, 0, "page {page} is missing");
            assert_eq!(byte, 0xa0 + page as u8, "page {page} changed");
        }
    }

    /// `join` leaves what it left when it split both ends out every time
    /// (`join_split` with nothing spared, which is the body it had): the same
    /// answer, the same placeholders in the system and the same beliefs,
    /// whether the ends are known, unknown or wrongly believed, and where
    /// the range cannot be joined (it lies over a mapped view).
    #[test]
    fn a_join_that_spares_known_ends_leaves_what_both_splits_left() {
        type Case = (&'static str, &'static [usize], &'static [(usize, usize)], (usize, usize), Option<usize>);
        let cases: [Case; 10] = [
            ("a page joins the view lifted before it", &[2, 6], &[(2, 4)], (2, 5), None),
            ("a page joins the view lifted after it", &[7, 11], &[(7, 4)], (6, 5), None),
            ("a page between two views lifted", &[2, 6, 7, 10], &[(2, 4), (7, 3)], (2, 8), None),
            ("nothing known", &[], &[], (3, 5), None),
            ("pages taken away one by one", &[4, 5, 6, 7, 8], &[(4, 1), (5, 1), (6, 1), (7, 1)], (4, 4), None),
            ("a start wrongly believed", &[], &[(3, 2)], (3, 5), None),
            ("an end wrongly believed", &[2], &[(2, 6)], (2, 5), None),
            ("both ends wrongly believed", &[], &[(3, 2), (6, 2)], (3, 5), None),
            ("a view after the view lifted", &[2, 6, 8], &[(2, 4)], (2, 5), Some(6)),
            ("a view in a range with nothing known", &[4, 6], &[], (3, 5), Some(4)),
        ];
        for (what, cuts, known, (at, len), view) in cases {
            let after = |spare: bool| {
                let (base, mut physical) = placeholders_cut(cuts, known, view);
                let joined = if spare {
                    join(&mut physical, base + at * PAGE, len * PAGE)
                } else {
                    join_split(&mut physical, base + at * PAGE, len * PAGE, [false; 2])
                };
                let believed: Vec<(usize, usize)> =
                    physical.placeholders.0.iter().map(|(&start, &len)| ((start - base) / PAGE, len / PAGE)).collect();
                (joined, placeholders_there(base), believed)
            };
            let (spared, both) = (after(true), after(false));
            assert_eq!(spared, both, "{what}");
            assert_eq!(spared.0, view.is_none(), "{what}");
            // Joined: one placeholder of exactly the range, and known to be.
            assert_eq!(spared.1.contains(&(at, len)), spared.0, "{what}: the system's, {:?}", spared.1);
            assert_eq!(spared.2.contains(&(at, len)), spared.0, "{what}: believed, {:?}", spared.2);
        }
    }

    /// What `Placeholders::starts` and `ends` say of the placeholders known.
    #[test]
    fn placeholders_known_to_start_and_end() {
        let mut known = Placeholders::default();
        known.one(4 * PAGE, 2 * PAGE);
        assert!(known.starts(4 * PAGE) && known.ends(6 * PAGE));
        assert!(!known.starts(5 * PAGE) && !known.starts(6 * PAGE));
        assert!(!known.ends(4 * PAGE) && !known.ends(5 * PAGE) && !known.ends(7 * PAGE));
        known.one(6 * PAGE, PAGE);
        assert!(known.starts(6 * PAGE) && known.ends(6 * PAGE) && known.ends(7 * PAGE));
    }
}

#[cfg(test)]
mod default_allocator_tests {
    use super::*;

    // After a free the heap may immediately reuse that address in another test.
    static ALLOC_TEST: Mutex<()> = Mutex::new(());

    #[test]
    fn a_free_that_names_no_live_block_frees_nothing() {
        let _guard = ALLOC_TEST.lock().unwrap();
        let block = XMemAllocDefault(1000, 0);
        assert!(!block.is_null());
        assert!(registry_for(block as usize).lock().unwrap().contains_key(&(block as usize)));
        // Interior and foreign pointers free nothing and keep the live entry.
        XMemFreeDefault((block as *const u8).wrapping_add(8) as *mut _, 0);
        XMemFreeDefault(0x1_0000usize as *mut _, 0);
        assert!(registry_for(block as usize).lock().unwrap().contains_key(&(block as usize)));
        // The real free removes it; a second free is a no-op.
        XMemFreeDefault(block, 0);
        assert!(!registry_for(block as usize).lock().unwrap().contains_key(&(block as usize)));
        XMemFreeDefault(block, 0);
    }

    #[test]
    fn a_forged_header_does_not_change_the_free() {
        let _guard = ALLOC_TEST.lock().unwrap();
        let block = XMemAllocDefault(1000, 0);
        assert!(!block.is_null());
        // SAFETY: this test owns the block and its two-word prefix.
        unsafe {
            (block as *mut u8)
                .sub(HEADER)
                .cast::<[usize; 2]>()
                .write([2048, 32]);
        }
        XMemFreeDefault(block, 0);
        assert!(!registry_for(block as usize).lock().unwrap().contains_key(&(block as usize)));
    }

    #[test]
    fn registry_shards_mix_aligned_addresses_and_support_cross_thread_frees() {
        let _guard = ALLOC_TEST.lock().unwrap();
        for (i, shard) in REGISTRY.iter().enumerate() {
            assert!(std::ptr::eq(registry_for(i << 6), &**shard));
            assert!(std::ptr::eq(registry_for(i << 14), &**shard));
        }
        // Keep the blocks live until all producers finish, then free each
        // group on a different thread. No address can be reused during checks.
        let groups = std::thread::scope(|scope| {
            let workers = [(); 4].map(|_| {
                scope.spawn(|| {
                    let mut group = Vec::new();
                    for n in 1..=64 {
                        let user = XMemAllocDefault(n * 64, 0) as usize;
                        assert_ne!(user, 0);
                        assert!(registry_for(user).lock().unwrap().contains_key(&user));
                        group.push(user);
                    }
                    group
                })
            });
            workers.map(|worker| worker.join().unwrap())
        });
        std::thread::scope(|scope| {
            for group in groups {
                scope.spawn(move || {
                    for user in group {
                        XMemFreeDefault(user as *mut _, 0);
                        assert!(!registry_for(user).lock().unwrap().contains_key(&user));
                    }
                });
            }
        });
    }

    #[test]
    fn a_failed_registry_reserve_records_nothing() {
        let registry = Mutex::new(HashMap::new());
        let layout = layout(1000, 0).expect("a plain block's layout");
        let failed = register_block(&registry, 42, layout, |map| map.try_reserve(usize::MAX));
        assert!(!failed, "an impossible reserve fails");
        assert!(registry.lock().unwrap().is_empty(), "nothing is recorded on failure");
        let recorded = register_block(&registry, 42, layout, |map| map.try_reserve(1));
        assert!(recorded);
        assert_eq!(registry.lock().unwrap().get(&42), Some(&layout));
    }

    #[test]
    fn an_allocation_whose_registration_fails_is_null() {
        let block = alloc_default(1000, 0, |_, _| false);
        assert!(block.is_null());
    }
}

#[cfg(test)]
mod small_block_tests {
    use super::*;

    const KIND: u32 = MEM_RESERVE | MEM_COMMIT;
    const STEP: usize = 2 * MIB;

    // Each test asks with arguments of its own, so each has arenas of its
    // own whatever order the tests run in.
    fn asked(tag: u32) -> (u32, u64, u32) {
        (PAGES_2M | KIND, 0x283, 0x2004 | tag << 20)
    }

    fn take(tag: u32, size: usize) -> usize {
        slots::alloc(size, KIND, asked(tag), PAGE_READWRITE).unwrap().unwrap() as usize
    }

    #[test]
    fn blocks_take_places_one_step_apart_in_the_title_range() {
        let (a, b) = (take(1, 0x1000), take(1, 0x10000));
        assert_eq!(a % STEP, 0);
        assert_eq!(b, a + STEP);
        assert!(a >= 1 << 32 && b + 0x10000 <= 1 << 40);
        // SAFETY: both blocks were committed read-write for their sizes.
        unsafe {
            (a as *mut u8).write(1);
            ((b + 0xffff) as *mut u8).write(2);
            assert_eq!((a as *const u8).read(), 1);
        }
    }

    #[test]
    fn a_released_block_gives_its_place_to_the_next_and_comes_back_cleared() {
        let (a, b) = (take(2, 0x1000), take(2, 0x1000));
        // SAFETY: a committed block of ours.
        unsafe { (a as *mut u8).write(7) };
        assert_eq!(slots::free(a, 0, MEM_RELEASE), Some(1));
        let again = take(2, 0x1000);
        assert_eq!(again, a);
        assert_ne!(again, b);
        // SAFETY: committed again by the request above.
        assert_eq!(unsafe { (again as *const u8).read() }, 0);
    }

    #[test]
    fn a_release_of_no_live_block_in_an_arena_is_refused() {
        let a = take(3, 0x1000);
        // A place of the arena never handed out, a block's inside, and a
        // block released twice.
        assert_eq!(slots::free(a + 1000 * STEP, 0, MEM_RELEASE), Some(0));
        assert_eq!(slots::free(a + 0x800, 0, MEM_RELEASE), Some(0));
        assert_eq!(slots::free(a, 0, MEM_RELEASE), Some(1));
        assert_eq!(slots::free(a, 0, MEM_RELEASE), Some(0));
    }

    #[test]
    fn an_address_outside_the_arenas_is_left_to_the_host() {
        take(4, 0x1000);
        assert_eq!(slots::free(0x1000, 0, MEM_RELEASE), None);
        assert_eq!(slots::free(usize::MAX & !0xfff, 0, MEM_RELEASE), None);
    }

    #[test]
    fn the_title_s_small_request_is_served_from_an_arena() {
        let at = XMemVirtualAlloc(std::ptr::null_mut(), 0x1000, PAGES_2M | KIND, 0x283, 0x2004 | 5 << 20) as usize;
        assert_ne!(at, 0);
        assert_eq!(at % STEP, 0);
        // SAFETY: committed read-write by the call.
        unsafe { (at as *mut u8).write(9) };
        // The title's release, as `memfree` passes it on.
        assert_eq!(title_free(at, 0, MEM_RELEASE), Some(1));
    }

    #[test]
    fn a_larger_request_keeps_a_reservation_of_its_own() {
        let size = slots::MOST + 0x1000;
        let at = XMemVirtualAlloc(std::ptr::null_mut(), size, PAGES_2M | KIND, 0x283, 0x2004 | 6 << 20);
        assert!(!at.is_null());
        assert_eq!(title_free(at as usize, 0, MEM_RELEASE), None);
        // SAFETY: a reservation of its own, released whole.
        assert_ne!(unsafe { VirtualFree(at, 0, MEM_RELEASE) }, 0);
    }
}
