//! Trims cold NVIDIA DXCache mappings from the Windows working set.

use std::sync::Once;
use std::time::{Duration, Instant};

/// Looks for views, then the thread ends.
const LOOKS: u32 = 5;
const PIECE: usize = 64 << 20;
const PAGE: usize = 4096;

/// Seconds between looks and whether views are taken out; `None` off.
fn switch() -> Option<(u64, bool)> {
    let v = std::env::var("LARP_DRIVER_CACHE_TRIM").unwrap_or_else(|_| "1".to_owned());
    match v.trim() {
        "report" => Some((60, false)),
        "1" => Some((60, true)),
        s => s.parse::<u64>().ok().filter(|&n| n >= 2).map(|n| (n, true)),
    }
}

/// Whether a mapped file is the driver's shader cache, by its path as the
/// system gives it (`\Device\HarddiskVolumeN\...\NVIDIA\DXCache\x.nvph`).
fn is_driver_cache(path: &str) -> bool {
    path.to_ascii_lowercase().contains("\\nvidia\\dxcache\\")
}

/// Called from periodic host maintenance. Scans and trims on its own worker.
pub(crate) fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let Some((every, trim)) = switch() else {
            return;
        };
        if let Err(error) = std::thread::Builder::new()
            .name("larp-driver-cache".into())
            .spawn(move || run(every, trim))
        {
            tracing::warn!(%error, "could not start the driver cache trimmer");
        }
    });
}

#[derive(Clone, PartialEq, Eq)]
struct CacheView {
    base: usize,
    len: usize,
    path: String,
}

fn run(every: u64, trim: bool) {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_IDLE,
    };
    // SAFETY: sets the priority of this background maintenance worker to IDLE
    // so VirtualQuery / VirtualUnlock address-space walks never preempt title
    // or D3D12 threads on 6C/12T CPUs.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE);
    }
    let mut done: Vec<CacheView> = Vec::new();
    for look in 1..=LOOKS {
        std::thread::sleep(Duration::from_secs(every));
        let t0 = Instant::now();
        let views = find();
        done.retain(|view| views.contains(view));
        let mapped: u64 = views.iter().map(|v| v.len as u64).sum();
        let fresh: Vec<_> = views.iter().filter(|v| !done.contains(v)).collect();
        // `resident()` issues hundreds of `K32QueryWorkingSetEx` syscalls across
        // gigabytes of DXCache mappings, holding the process working-set lock
        // for ~15-19 seconds per look. Only query working-set residency in
        // diagnostic `report` mode where no trimming occurs.
        let back: u64 = if !trim {
            done.iter().map(|v| resident(v.base, v.len)).sum()
        } else {
            0
        };
        let before: u64 = if !trim {
            fresh.iter().map(|v| resident(v.base, v.len)).sum()
        } else {
            0
        };
        let mut skipped = 0;
        if trim && !fresh.is_empty() {
            for &view in &fresh {
                let missed = take_out(view);
                skipped += missed;
                if missed == 0 {
                    done.push(view.clone());
                }
            }
        }
        let mb = |b: u64| b >> 20;
        tracing::info!(
            "driver shader cache (LARP_DRIVER_CACHE_TRIM), look {look} of {LOOKS}: {} views of {} MB mapped; new views {} \
             {}; pieces skipped as the range was no longer that view {} (must be 0); {} ms",
            views.len(),
            mb(mapped),
            fresh.len(),
            if trim {
                if fresh.is_empty() {
                    "already trimmed".to_owned()
                } else {
                    "trimmed from working set".to_owned()
                }
            } else {
                format!(
                    "with {} MB in the working set (report: left in); earlier views {} MB resident",
                    mb(before),
                    mb(back),
                )
            },
            skipped,
            t0.elapsed().as_millis(),
        );
    }
}

fn query(at: usize) -> Option<windows_sys::Win32::System::Memory::MEMORY_BASIC_INFORMATION> {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    // SAFETY: plain data filled in by the query.
    let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    (unsafe { VirtualQuery(at as *const _, &mut m, size_of_val(&m)) } != 0).then_some(m)
}

fn mapped_path(at: usize) -> Option<String> {
    use windows_sys::Win32::System::ProcessStatus::K32GetMappedFileNameW;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut name = [0u16; 1024];
    // SAFETY: queries a mapping in this process and writes at most name.len() words.
    let n = unsafe {
        K32GetMappedFileNameW(
            GetCurrentProcess(),
            at as *const _,
            name.as_mut_ptr(),
            name.len() as u32,
        )
    };
    (n > 0 && (n as usize) < name.len()).then(|| String::from_utf16_lossy(&name[..n as usize]))
}

/// Query a whole reservation or mapped view, including regions whose
/// protection differs. Keep the VirtualQuery walk for Wine and older hosts.
fn allocation_end(base: usize, from: usize) -> Option<usize> {
    use std::ffi::c_void;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    use windows_sys::Win32::System::Memory::{MemoryRegionInfo, WIN32_MEMORY_REGION_INFORMATION};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    type Query = unsafe extern "system" fn(*mut c_void, *const c_void, i32, *mut c_void, usize, *mut usize) -> i32;
    static API: std::sync::OnceLock<Option<Query>> = std::sync::OnceLock::new();
    let query = API.get_or_init(|| {
        if crate::host::on_wine() {
            return None;
        }
        // SAFETY: the memory API set resolves to an already loaded system
        // module. The signature matches QueryVirtualMemoryInformation.
        unsafe {
            let module = GetModuleHandleA(c"api-ms-win-core-memory-l1-1-4.dll".as_ptr().cast());
            if module.is_null() {
                return None;
            }
            let proc = GetProcAddress(module, c"QueryVirtualMemoryInformation".as_ptr().cast())?;
            Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(proc))
        }
    });
    let query = query.as_ref()?;

    let mut info = WIN32_MEMORY_REGION_INFORMATION::default();
    // SAFETY: the query inspects our own address space and fills the
    // supplied structure. The allocation can disappear between queries.
    let ok = unsafe {
        query(
            GetCurrentProcess(),
            base as *const _,
            MemoryRegionInfo,
            std::ptr::from_mut(&mut info).cast(),
            size_of_val(&info),
            std::ptr::null_mut(),
        )
    };
    let end = base.checked_add(info.RegionSize)?;
    (ok != 0 && info.AllocationBase as usize == base && end >= from && end.is_multiple_of(PAGE)).then_some(end)
}

/// Skip the allocation in one query where possible, falling back to
/// galloping and binary search with `VirtualQuery` from `from`.
/// Avoids walking tens of thousands of 4KB/64KB sub-regions inside fragmented
/// `MEM_PRIVATE` game arenas or 16 GB DXCache `MEM_MAPPED` views (cut `find()`
/// from ~80,000 ms / 35% kernel CPU down to <50 ms).
fn skip_allocation(alloc_base: usize, from: usize) -> usize {
    allocation_end(alloc_base, from).unwrap_or_else(|| walk_allocation(alloc_base, from))
}

fn walk_allocation(alloc_base: usize, from: usize) -> usize {
    let mut lo = from;
    let mut step = 64usize << 10; // start at 64 KiB
    let mut hi: Option<usize> = None;
    while let Some(probe) = lo.checked_add(step) {
        if let Some(m) = query(probe)
            && m.AllocationBase as usize == alloc_base
        {
            lo = (m.BaseAddress as usize).saturating_add(m.RegionSize);
            step = step.saturating_mul(2).min(1usize << 30);
        } else {
            hi = Some(probe);
            break;
        }
    }
    let Some(mut hi) = hi else {
        return lo;
    };
    while lo < hi {
        let mid = lo + ((hi - lo) / 2);
        let aligned = mid & !(PAGE - 1);
        if aligned <= lo {
            if let Some(m) = query(lo)
                && m.AllocationBase as usize == alloc_base
            {
                lo = (m.BaseAddress as usize).saturating_add(m.RegionSize);
            }
            break;
        }
        if let Some(m) = query(aligned)
            && m.AllocationBase as usize == alloc_base
        {
            lo = (m.BaseAddress as usize).saturating_add(m.RegionSize);
        } else {
            hi = aligned;
        }
    }
    lo
}

/// The views of the driver's shader cache in the process.
fn find() -> Vec<CacheView> {
    use windows_sys::Win32::System::Memory::MEM_MAPPED;
    const MIN_CACHE_REGION: usize = 4 << 20;
    let mut views = Vec::new();
    let mut at = 0usize;
    let mut steps = 0u32;
    while let Some(m) = query(at) {
        let base = m.BaseAddress as usize;
        let mut next = base.checked_add(m.RegionSize);
        if m.Type == MEM_MAPPED {
            // One entry per view: its first region (a view's regions share its allocation base).
            // Compute the full view span in O(log N) before invoking `K32GetMappedFileNameW`
            // (kernel path lookup), so even if a large DXCache view's first page has a distinct
            // protection (<4 MiB first region) we still detect the full multi-GB view.
            let alloc = m.AllocationBase as usize;
            if alloc == base {
                let len = view_len(base);
                if len >= MIN_CACHE_REGION
                    && let Some(path) = mapped_path(base).filter(|p| is_driver_cache(p))
                {
                    views.push(CacheView { base, len, path });
                }
                if len > 0 {
                    next = base.checked_add(len);
                }
            } else if alloc != 0 {
                let end = skip_allocation(alloc, base.saturating_add(m.RegionSize));
                if end > base {
                    next = Some(end);
                }
            }
        } else if !m.AllocationBase.is_null() {
            // Skip entire MEM_PRIVATE / MEM_IMAGE reservations in O(log N) instead
            // of stepping through every 4KB/64KB guarded sub-region of game memory.
            let end = skip_allocation(m.AllocationBase as usize, base.saturating_add(m.RegionSize));
            if end > base {
                next = Some(end);
            }
        }
        steps = steps.wrapping_add(1);
        if steps.is_multiple_of(128) {
            std::thread::sleep(Duration::from_millis(1));
        }
        match next {
            Some(n) if n > at => at = n,
            _ => break,
        }
    }
    views
}

/// The length of the view at `base`: its regions while they share it as
/// their allocation base (O(log N) via [`skip_allocation`]).
fn view_len(base: usize) -> usize {
    let Some(m) = query(base) else {
        return 0;
    };
    if m.AllocationBase as usize != base {
        return 0;
    }
    let end = skip_allocation(base, (m.BaseAddress as usize).saturating_add(m.RegionSize));
    end.saturating_sub(base)
}

/// Whether `at` still lies in a mapped view whose allocation base is `base`.
fn still_view(base: usize, at: usize) -> bool {
    query(at).is_some_and(|m| {
        m.Type == windows_sys::Win32::System::Memory::MEM_MAPPED
            && m.AllocationBase as usize == base
    })
}

/// Bytes of `[base, base + len)` in the working set, by `QueryWorkingSetEx`
/// a piece at a time with a 1 ms pause between.
fn resident(base: usize, len: usize) -> u64 {
    use windows_sys::Win32::System::ProcessStatus::K32QueryWorkingSetEx;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut q: Vec<[usize; 2]> = Vec::with_capacity(PIECE / PAGE);
    let mut pages = 0u64;
    let mut at = base;
    while at < base + len {
        let n = PIECE.min(base + len - at);
        q.clear();
        q.extend((0..n / PAGE).map(|i| [at + i * PAGE, 0]));
        // SAFETY: our own process; `q` holds that many entries of two words
        // (address, attributes), as the call's structure is laid out.
        if unsafe {
            K32QueryWorkingSetEx(
                GetCurrentProcess(),
                q.as_mut_ptr().cast(),
                size_of_val(&q[..]) as u32,
            )
        } != 0
        {
            pages += q.iter().filter(|e| e[1] & 1 != 0).count() as u64;
        }
        at += n;
        std::thread::sleep(Duration::from_millis(1));
    }
    pages * PAGE as u64
}

/// Takes `[base, base + len)` out of the working set, [`PIECE`] bytes at a
/// time with 2 ms between, each piece only while the range is still that
/// view. Returns the pieces skipped (must be 0).
fn take_out(view: &CacheView) -> u64 {
    use windows_sys::Win32::System::Memory::VirtualUnlock;
    let mut at = view.base;
    let end = view.base + view.len;
    let mut skipped = 0;
    while at < end {
        let n = PIECE.min(end - at);
        if !still_view(view.base, at)
            || !still_view(view.base, at + n - 1)
            || mapped_path(at).as_deref() != Some(view.path.as_str())
        {
            skipped += (end - at).div_ceil(PIECE) as u64;
            break;
        }
        // SAFETY: a view of the process's own, checked just above; on memory
        // that is not locked the call fails with ERROR_NOT_LOCKED and has
        // taken the pages out of the working set.
        unsafe { VirtualUnlock(at as *const _, n) };
        at += n;
        std::thread::sleep(Duration::from_millis(2));
    }
    skipped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_a_partly_committed_reservation_without_crossing_its_end() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
        };

        let size = 32 * PAGE;
        // SAFETY: reserve private pages and commit only the first one.
        let ptr = unsafe { VirtualAlloc(std::ptr::null_mut(), size, MEM_RESERVE, PAGE_READWRITE) };
        assert!(!ptr.is_null());
        let base = ptr as usize;
        // SAFETY: the first page lies in our reservation.
        let committed = unsafe { VirtualAlloc(ptr, PAGE, MEM_COMMIT, PAGE_READWRITE) };
        let from = base + PAGE;
        let direct = allocation_end(base, from);
        let walked = walk_allocation(base, from);
        let skipped = skip_allocation(base, from);
        let interior = allocation_end(from, from + PAGE);
        let too_short = allocation_end(base, base + size + PAGE);
        // SAFETY: release the whole reservation by its original base.
        unsafe { VirtualFree(ptr, 0, MEM_RELEASE) };
        assert_eq!(committed, ptr);
        assert_eq!(walked, base + size);
        assert_eq!(skipped, walked);
        assert!(direct.is_none_or(|end| end == walked));
        assert_eq!(interior, None);
        assert_eq!(too_short, None);
    }

    #[test]
    fn names_the_driver_cache() {
        assert!(is_driver_cache(
            r"\Device\HarddiskVolume3\Users\x\AppData\Local\NVIDIA\DXCache\408da91c99a368bd.nvph"
        ));
        assert!(is_driver_cache(
            r"\Device\HarddiskVolume3\Users\x\AppData\Local\NVIDIA\DxCache\0002a91c.nvph"
        ));
        assert!(!is_driver_cache(
            r"\Device\HarddiskVolume3\Users\x\AppData\Local\D3DSCache\31ef\a.dxcache-shm"
        ));
    }
}
