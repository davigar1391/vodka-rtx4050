//! Host copies of memory the GPU owns outside the title's alias pool
//! (`crate::shadow`'s owned copies), placed in heaps shared by many.
//!
//! Each such copy was a committed buffer of its own. Making one is a call
//! into the kernel, 1 to 3 ms on an RTX 5060, on the title's render thread
//! that binds the view asking for it. A frame reset made about 210 of them
//! in one frame (190 to 370 ms of the reset's stall), and the world's entry
//! 2,320 (640 ms). Placing a buffer in a heap made already takes
//! microseconds.
//!
//! A copy is placed at the next free offset of the heap made last, and a
//! range is never placed twice: a heap is zeroed when it is made, so a copy
//! starts with zeroed bytes, as a committed buffer did. When a copy does not
//! fit, a new heap is made and the last one is let go here: each placed copy
//! holds its heap (`crate::poolheap::hold`), so a heap goes with the last
//! copy in it, after the card is done with that copy. A copy larger than
//! [`LARGEST`] is committed as before, and so is one whose heap or placement
//! the host refuses.
//!
//! **What heaps keep.** A copy that lives on keeps its whole heap, with the
//! ranges of copies gone before it. So the bytes of the copies alive
//! (`Counts::live`) and of the heaps they keep (`Counts::kept`) are
//! counted, and a heap is made only while the heaps kept, with it, stay
//! within twice the copies alive and [`SLACK`] ([`may_grow`]). Past that a
//! copy is committed on its own until copies are let go. So the heaps
//! kept never pass twice the most bytes of copies alive at once, the slack
//! and the heap being filled; a committed buffer each kept the bytes alive.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_HEAP_DESC, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS, D3D12_HEAP_PROPERTIES,
    D3D12_HEAP_TYPE_DEFAULT, ID3D12Heap,
};

/// The bytes of a heap.
const HEAP: u64 = 16 << 20;
/// The largest copy placed: one heap holds 16 of them at least.
const LARGEST: u64 = 1 << 20;
/// A buffer's placement alignment.
const ALIGN: u64 = 1 << 16;
/// What the heaps kept may hold past twice the copies alive.
const SLACK: u64 = 64 << 20;

/// The bytes of copies placed and alive, and of the heaps that hold them
/// (with the one placed in now).
#[derive(Default)]
struct Counts {
    live: AtomicU64,
    kept: AtomicU64,
}

static COUNTS: Counts = Counts {
    live: AtomicU64::new(0),
    kept: AtomicU64::new(0),
};

/// A heap's share of `Counts::kept`, given back when the last copy in it
/// and the heap's turn as the one placed in are over.
struct Book {
    counts: &'static Counts,
}

impl Drop for Book {
    fn drop(&mut self) {
        self.counts.kept.fetch_sub(HEAP, Relaxed);
    }
}

/// A copy's place: kept with the copy, it counts the copy's bytes as alive
/// and its heap as kept until the copy is let go.
pub(crate) struct Placed {
    kind: PlacedKind,
    bytes: u64,
}

enum PlacedKind {
    Bump {
        book: Arc<Book>,
    },
    Reusable {
        pool: Arc<dyn FreeSink>,
        counts: &'static Counts,
        heap_id: u64,
        offset: u64,
        deferred: Option<windows::Win32::Graphics::Direct3D12::ID3D12Resource>,
        pinned: bool,
    },
}

trait FreeSink: Send + Sync {
    fn release(&self, heap_id: u64, offset: u64, bytes: u64, pinned: bool);
    fn defer(
        &self,
        heap_id: u64,
        offset: u64,
        bytes: u64,
        resource: windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    );
}

impl Placed {
    /// Defer returning a reusable range to the free list until `resource` has
    /// no external COM references left (`references(&resource) == 1`).
    pub(crate) fn defer_until_unreferenced(
        &mut self,
        resource: windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    ) {
        if let PlacedKind::Reusable { deferred, .. } = &mut self.kind {
            *deferred = Some(resource);
        }
    }

    /// Prevent a reusable range from returning to the free list when dropped.
    #[cfg(test)]
    pub(crate) fn pin_range(&mut self) {
        if let PlacedKind::Reusable { pinned, .. } = &mut self.kind {
            *pinned = true;
        }
    }
}

impl Drop for Placed {
    fn drop(&mut self) {
        match &mut self.kind {
            PlacedKind::Bump { book } => {
                book.counts.live.fetch_sub(self.bytes, Relaxed);
            }
            PlacedKind::Reusable { pool, counts, heap_id, offset, deferred, pinned } => {
                counts.live.fetch_sub(self.bytes, Relaxed);
                if let Some(resource) = deferred.take() {
                    pool.defer(*heap_id, *offset, self.bytes, resource);
                } else {
                    pool.release(*heap_id, *offset, self.bytes, *pinned);
                }
            }
        }
    }
}

/// Where in a heap whose next free offset is `next` a buffer of `size`
/// bytes goes (the offset, and the next free one after it); `None` if it
/// does not fit.
fn fit(next: u64, size: u64) -> Option<(u64, u64)> {
    let at = next.checked_next_multiple_of(ALIGN)?;
    let end = at.checked_add(size.checked_next_multiple_of(ALIGN)?)?;
    (end <= HEAP).then_some((at, end))
}

/// Whether one more heap may be made for a copy of `size` bytes, with
/// `live` bytes of copies alive and `kept` bytes of heaps kept.
fn may_grow(live: u64, kept: u64, size: u64) -> bool {
    kept.saturating_add(HEAP)
        <= live
            .saturating_add(size)
            .saturating_mul(2)
            .saturating_add(SLACK)
}

/// The heap placed in now, and its next free offset.
struct Now<H> {
    heap: H,
    next: u64,
    book: Arc<Book>,
}

/// The heaps copies are placed in, of `H` (a host heap; a stand-in in the
/// tests).
struct Slabs<H> {
    counts: &'static Counts,
    now: Option<Now<H>>,
}

impl<H: Clone> Slabs<H> {
    /// A heap and an offset in it, never placed before, for a buffer of
    /// `size` bytes, made by `make` if the last does not hold it; `None`
    /// for a copy to commit on its own.
    fn place(&mut self, size: u64, make: impl FnOnce() -> Option<H>) -> Option<(H, u64, Placed)> {
        if size == 0 || size > LARGEST {
            return None;
        }
        let bytes = size.next_multiple_of(ALIGN);
        let counts = self.counts;
        if let Some(n) = self.now.as_mut()
            && let Some((at, end)) = fit(n.next, bytes)
        {
            n.next = end;
            counts.live.fetch_add(bytes, Relaxed);
            let placed = Placed {
                kind: PlacedKind::Bump { book: n.book.clone() },
                bytes,
            };
            return Some((n.heap.clone(), at, placed));
        }
        // The last heap is let go here: the copies in it hold it.
        self.now = None;
        if !may_grow(counts.live.load(Relaxed), counts.kept.load(Relaxed), bytes) {
            return None;
        }
        let heap = make()?;
        counts.kept.fetch_add(HEAP, Relaxed);
        let book = Arc::new(Book { counts });
        let (at, end) = fit(0, bytes)?;
        counts.live.fetch_add(bytes, Relaxed);
        let placed = Placed {
            kind: PlacedKind::Bump { book: book.clone() },
            bytes,
        };
        self.now = Some(Now {
            heap: heap.clone(),
            next: end,
            book,
        });
        Some((heap, at, placed))
    }
}

/// A heap in [`ReusableSlabs`] whose freed 64 KiB ranges are coalesced and
/// reused for uploaded buffer objects (which are always overwritten on first
/// upload before the GPU reads them).
struct ReusableHeap<H> {
    id: u64,
    heap: H,
    /// Sorted, disjoint free ranges `(start, end)` aligned to [`ALIGN`].
    free: Vec<(u64, u64)>,
    live_bytes: u64,
    pinned_bytes: u64,
}

struct DeferredRange {
    heap_id: u64,
    offset: u64,
    bytes: u64,
    resource: windows::Win32::Graphics::Direct3D12::ID3D12Resource,
}

struct ReusableSlabs<H> {
    counts: &'static Counts,
    pinned_total: &'static AtomicU64,
    next_id: u64,
    allocs_since_reap: u32,
    heaps: Vec<ReusableHeap<H>>,
    deferred: Vec<DeferredRange>,
}

impl<H: Clone + Send + 'static> ReusableSlabs<H> {
    fn new(counts: &'static Counts, pinned_total: &'static AtomicU64) -> Self {
        Self {
            counts,
            pinned_total,
            next_id: 1,
            allocs_since_reap: 0,
            heaps: Vec::new(),
            deferred: Vec::new(),
        }
    }

    fn reap_deferred(&mut self) {
        if self.deferred.is_empty() {
            return;
        }
        let mut ready = Vec::new();
        let mut i = 0;
        while i < self.deferred.len() {
            if crate::host::references(&self.deferred[i].resource) == 1 {
                ready.push(self.deferred.swap_remove(i));
            } else {
                i += 1;
            }
        }
        for item in ready {
            let DeferredRange { heap_id, offset, bytes, resource } = item;
            // Destroy the old D3D12Resource before returning its range to the free list.
            drop(resource);
            self.release_range(heap_id, offset, bytes, false);
        }
        self.pinned_total.store(self.deferred.len() as u64, Relaxed);
    }

    fn find_best_fit(&self, bytes: u64) -> Option<(usize, usize)> {
        let mut best: Option<(usize, usize, u64)> = None;
        for (hi, h) in self.heaps.iter().enumerate() {
            for (ri, &(s, e)) in h.free.iter().enumerate() {
                let len = e - s;
                if len >= bytes && best.is_none_or(|(_, _, bl)| len < bl) {
                    best = Some((hi, ri, len));
                    if len == bytes {
                        return Some((hi, ri));
                    }
                }
            }
        }
        best.map(|(hi, ri, _)| (hi, ri))
    }

    fn place(
        pool: &Arc<Mutex<Self>>,
        size: u64,
        make: impl FnOnce() -> Option<H>,
    ) -> Option<(H, u64, Placed)> {
        if size == 0 || size > LARGEST {
            return None;
        }
        let bytes = size.next_multiple_of(ALIGN);
        let mut inner = pool.lock().unwrap_or_else(|e| e.into_inner());
        let counts = inner.counts;

        inner.allocs_since_reap = inner.allocs_since_reap.wrapping_add(1);
        if !inner.deferred.is_empty() && inner.allocs_since_reap % 32 == 0 {
            inner.reap_deferred();
        }

        let mut best = inner.find_best_fit(bytes);
        if best.is_none() && !inner.deferred.is_empty() {
            inner.reap_deferred();
            best = inner.find_best_fit(bytes);
        }

        if let Some((hi, ri)) = best {
            let h = &mut inner.heaps[hi];
            let (s, e) = h.free[ri];
            let end = s + bytes;
            if end == e {
                h.free.remove(ri);
            } else {
                h.free[ri] = (end, e);
            }
            h.live_bytes += bytes;
            let heap_id = h.id;
            let heap = h.heap.clone();
            counts.live.fetch_add(bytes, Relaxed);
            let placed = Placed {
                kind: PlacedKind::Reusable {
                    pool: Arc::clone(pool) as Arc<dyn FreeSink>,
                    counts,
                    heap_id,
                    offset: s,
                    deferred: None,
                    pinned: false,
                },
                bytes,
            };
            return Some((heap, s, placed));
        }

        // Allocate a new heap outside any extra lock contention: make() is fast
        // and serialized under this pool's mutex just like bump Slabs.
        let heap = make()?;
        counts.kept.fetch_add(HEAP, Relaxed);
        let heap_id = inner.next_id;
        inner.next_id += 1;
        let mut free = Vec::with_capacity(4);
        if bytes < HEAP {
            free.push((bytes, HEAP));
        }
        inner.heaps.push(ReusableHeap {
            id: heap_id,
            heap: heap.clone(),
            free,
            live_bytes: bytes,
            pinned_bytes: 0,
        });
        counts.live.fetch_add(bytes, Relaxed);
        let placed = Placed {
            kind: PlacedKind::Reusable {
                pool: Arc::clone(pool) as Arc<dyn FreeSink>,
                counts,
                heap_id,
                offset: 0,
                deferred: None,
                pinned: false,
            },
            bytes,
        };
        Some((heap, 0, placed))
    }

    fn defer_range(
        &mut self,
        heap_id: u64,
        offset: u64,
        bytes: u64,
        resource: windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    ) {
        if crate::host::references(&resource) == 1 {
            drop(resource);
            self.release_range(heap_id, offset, bytes, false);
            return;
        }
        self.deferred.push(DeferredRange { heap_id, offset, bytes, resource });
        self.pinned_total.store(self.deferred.len() as u64, Relaxed);
    }

    fn release_range(&mut self, heap_id: u64, offset: u64, bytes: u64, pinned: bool) {
        let Some(pos) = self.heaps.iter().position(|h| h.id == heap_id) else {
            return;
        };
        let h = &mut self.heaps[pos];
        h.live_bytes = h.live_bytes.saturating_sub(bytes);
        if pinned {
            h.pinned_bytes += bytes;
            self.pinned_total.fetch_add(1, Relaxed);
        } else {
            let end = offset + bytes;
            let idx = h.free.partition_point(|&(s, _)| s < offset);
            let merge_left = idx > 0 && h.free[idx - 1].1 == offset;
            let merge_right = idx < h.free.len() && h.free[idx].0 == end;
            match (merge_left, merge_right) {
                (true, true) => {
                    h.free[idx - 1].1 = h.free[idx].1;
                    h.free.remove(idx);
                }
                (true, false) => {
                    h.free[idx - 1].1 = end;
                }
                (false, true) => {
                    h.free[idx].0 = offset;
                }
                (false, false) => {
                    h.free.insert(idx, (offset, end));
                }
            }
        }

        // Drop a heap once no live copies remain in it: if any pinned COM
        // resource still exists, `poolheap::hold` keeps the D3D12Heap alive
        // until that resource is released. Keep at most 1 completely empty
        // spare heap to avoid CreateHeap/DestroyHeap churn at a heap boundary.
        let empty_now = h.live_bytes == 0;
        let has_pinned = h.pinned_bytes != 0;
        if empty_now {
            if has_pinned {
                self.heaps.remove(pos);
                self.counts.kept.fetch_sub(HEAP, Relaxed);
            } else {
                let empty_unpinned = self.heaps.iter().filter(|x| x.live_bytes == 0 && x.pinned_bytes == 0).count();
                if empty_unpinned > 1 {
                    self.heaps.remove(pos);
                    self.counts.kept.fetch_sub(HEAP, Relaxed);
                }
            }
        }
    }
}

impl<H: Clone + Send + 'static> FreeSink for Mutex<ReusableSlabs<H>> {
    fn release(&self, heap_id: u64, offset: u64, bytes: u64, pinned: bool) {
        self.lock()
            .unwrap_or_else(|e| e.into_inner())
            .release_range(heap_id, offset, bytes, pinned);
    }

    fn defer(
        &self,
        heap_id: u64,
        offset: u64,
        bytes: u64,
        resource: windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    ) {
        self.lock()
            .unwrap_or_else(|e| e.into_inner())
            .defer_range(heap_id, offset, bytes, resource);
    }
}

static UPLOADED_COUNTS: Counts = Counts {
    live: AtomicU64::new(0),
    kept: AtomicU64::new(0),
};
static UPLOADED_PINNED: AtomicU64 = AtomicU64::new(0);
static UPLOADED_SLABS: std::sync::LazyLock<Arc<Mutex<ReusableSlabs<ID3D12Heap>>>> =
    std::sync::LazyLock::new(|| Arc::new(Mutex::new(ReusableSlabs::new(&UPLOADED_COUNTS, &UPLOADED_PINNED))));

/// Reusable VRAM slab placement for uploaded buffer objects (`Shadow::uploaded_copy`),
/// whose bytes are always uploaded before first GPU read.
pub(crate) fn uploaded_buffer(
    size: u64,
) -> Option<(windows::Win32::Graphics::Direct3D12::ID3D12Resource, Placed)> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !crate::perf_flags::env_bool(&ON, "LARP_UPLOADED_SLAB_REUSE", "reuse freed slab ranges for uploaded buffer objects") {
        return shadow_buffer(size, false);
    }
    static SLABS_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if size == 0
        || size > LARGEST
        || !crate::perf_flags::env_bool(&SLABS_ON, "LARP_SHADOW_SLABS", "pool small shadow buffers")
    {
        return None;
    }
    let (heap, offset, placed) = ReusableSlabs::place(&UPLOADED_SLABS, size, || make_for(&UPLOADED_COUNTS, false))?;
    let buffer = crate::host::host()?.uav_buffer_from(&heap, offset, size)?;
    if !crate::poolheap::hold(&buffer, &heap) {
        return None;
    }
    crate::host::note_buffer("unordered access", &buffer, size);
    Some((buffer, placed))
}

// The two heap types have different budgets and mapping requirements.
// Do not let system memory occupancy prevent a VRAM allocation or vice
// versa. A slab never reuses a range, so a partial copy still starts zeroed.
static SHARED_COUNTS: Counts = Counts {
    live: AtomicU64::new(0),
    kept: AtomicU64::new(0),
};
static SLABS: Mutex<Slabs<ID3D12Heap>> = Mutex::new(Slabs { counts: &COUNTS, now: None });
static SHARED: Mutex<Slabs<ID3D12Heap>> = Mutex::new(Slabs { counts: &SHARED_COUNTS, now: None });

/// Owned-copy slab placement defaults on (VGLALALA, vodka#1634).
fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_COPY_SLAB", "owned-copy slab heaps")
}

/// A fresh range for an owned copy, or None to commit on its own.
pub(crate) fn place(size: u64) -> Option<(ID3D12Heap, u64, Placed)> {
    place_owned(&SLABS, size, enabled(), || make(false))
}

fn place_owned<H: Clone>(
    slabs: &Mutex<Slabs<H>>,
    size: u64,
    enabled: bool,
    make: impl FnOnce() -> Option<H>,
) -> Option<(H, u64, Placed)> {
    if !enabled {
        return None;
    }
    slabs.lock().unwrap_or_else(|e| e.into_inner()).place(size, make)
}

/// Adapted from larpcity/larp#5400. Retain the heap on the resource
/// itself before publishing it, including when it is a staging buffer
/// whose lifetime can extend past the shadow's.
pub(crate) fn shadow_buffer(size: u64, shared: bool) -> Option<(windows::Win32::Graphics::Direct3D12::ID3D12Resource, Placed)> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if size == 0 || size > LARGEST || !crate::perf_flags::env_bool(&ON, "LARP_SHADOW_SLABS", "pool small shadow buffers") {
        return None;
    }
    let (heap, offset, placed) = if shared {
        SHARED.lock().unwrap_or_else(|e| e.into_inner()).place(size, || make(true))?
    } else {
        place(size)?
    };
    let buffer = crate::host::host()?.uav_buffer_from(&heap, offset, size)?;
    if !crate::poolheap::hold(&buffer, &heap) {
        return None;
    }
    crate::host::note_buffer(if shared { "shared" } else { "unordered access" }, &buffer, size);
    Some((buffer, placed))
}

fn properties(shared: bool) -> D3D12_HEAP_PROPERTIES {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_CPU_PAGE_PROPERTY_WRITE_BACK, D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L0,
    };
    if shared {
        D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_CUSTOM,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
            MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
            ..Default::default()
        }
    } else {
        D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }
    }
}

fn make(shared: bool) -> Option<ID3D12Heap> {
    let counts = if shared { &SHARED_COUNTS } else { &COUNTS };
    make_for(counts, shared)
}

fn make_for(counts: &Counts, shared: bool) -> Option<ID3D12Heap> {
    let host = crate::host::host()?;
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: HEAP,
        Properties: properties(shared),
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation.
    let made = unsafe { host.device.CreateHeap(&desc, &mut heap) };
    let Some(heap) = made.as_ref().ok().and(heap) else {
        static SAID: [std::sync::Once; 2] = [const { std::sync::Once::new() }; 2];
        SAID[usize::from(shared)].call_once(|| {
            tracing::warn!(error = ?made.err(), shared, "host copies: no heap to place them in: each is made on its own (said once)")
        });
        return None;
    };
    crate::hostmem::heap(crate::hostmem::Pool::Copies, &heap);
    crate::host::name(&heap, || if shared { "shared buffer copies".to_owned() } else { "GPU buffer copies".to_owned() });
    tracing::debug!(
        shared,
        live_mb = counts.live.load(Relaxed) >> 20,
        kept_mb = (counts.kept.load(Relaxed) + HEAP) >> 20,
        "host copies: a heap made for buffer copies"
    );
    Some(heap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts() -> &'static Counts {
        Box::leak(Box::default())
    }

    #[test]
    fn disabled_copy_slabs_fall_back_without_allocating_or_consuming_a_range() {
        let c = counts();
        let slabs = Mutex::new(Slabs { counts: c, now: None });
        assert!(place_owned(&slabs, ALIGN, false, || unreachable!()).is_none());
        assert!(place_owned(&slabs, ALIGN, true, || None).is_none());
        let a = place_owned(&slabs, ALIGN, true, || Some(1u32)).unwrap();
        assert!(place_owned(&slabs, ALIGN, false, || unreachable!()).is_none());
        let b = place_owned(&slabs, ALIGN, true, || unreachable!()).unwrap();
        assert_eq!((a.0, a.1, b.0, b.1), (1, 0, 1, ALIGN));
        assert_eq!((c.live.load(Relaxed), c.kept.load(Relaxed)), (2 * ALIGN, HEAP));
    }

    #[test]
    fn shared_placements_match_the_committed_buffer_mapping_and_have_their_own_budget() {
        use windows::Win32::Graphics::Direct3D12::*;
        let shared = properties(true);
        assert_eq!(shared.Type, D3D12_HEAP_TYPE_CUSTOM);
        assert_eq!(shared.CPUPageProperty, D3D12_CPU_PAGE_PROPERTY_WRITE_BACK);
        assert_eq!(shared.MemoryPoolPreference, D3D12_MEMORY_POOL_L0);
        assert_eq!(properties(false).Type, D3D12_HEAP_TYPE_DEFAULT);
        assert!(!std::ptr::eq(&COUNTS, &SHARED_COUNTS));
        assert!(shadow_buffer(0, true).is_none());
        assert!(shadow_buffer(LARGEST + 1, false).is_none());
    }

    #[test]
    fn copies_are_placed_one_after_another_on_64_kib() {
        assert_eq!(fit(0, 1), Some((0, ALIGN)));
        assert_eq!(fit(ALIGN, 3 * ALIGN), Some((ALIGN, 4 * ALIGN)));
        assert_eq!(fit(ALIGN + 1, ALIGN), Some((2 * ALIGN, 3 * ALIGN)));
    }

    #[test]
    fn a_copy_that_does_not_fit_asks_for_a_new_heap() {
        assert_eq!(fit(HEAP - ALIGN, ALIGN), Some((HEAP - ALIGN, HEAP)));
        assert_eq!(fit(HEAP - ALIGN, ALIGN + 1), None);
        assert_eq!(fit(HEAP, 1), None);
        assert_eq!(fit(u64::MAX - 1, ALIGN), None);
    }

    #[test]
    fn the_largest_copy_fits_a_fresh_heap_many_times() {
        const { assert!(LARGEST <= HEAP / 16) };
        assert_eq!(fit(0, LARGEST), Some((0, LARGEST)));
    }

    #[test]
    fn copies_and_heaps_are_counted_until_let_go() {
        let c = counts();
        let mut slabs = Slabs::<u32> {
            counts: c,
            now: None,
        };
        let a = slabs.place(1, || Some(1)).unwrap();
        let b = slabs.place(ALIGN + 1, || unreachable!()).unwrap();
        assert_eq!((a.0, a.1, b.0, b.1), (1, 0, 1, ALIGN));
        assert_eq!(
            (c.live.load(Relaxed), c.kept.load(Relaxed)),
            (3 * ALIGN, HEAP)
        );
        assert!(slabs.place(LARGEST + 1, || unreachable!()).is_none());
        drop((a, b));
        assert_eq!(c.live.load(Relaxed), 0);
        // The heap placed in now is still kept.
        assert_eq!(c.kept.load(Relaxed), HEAP);
        slabs.now = None;
        assert_eq!(c.kept.load(Relaxed), 0);
    }

    /// Places 200,000 copies of 64 KiB, the `n`th let go `life(n)` copies
    /// later (never for `None`), and checks after each that the heaps kept
    /// stay within twice the most copies alive so far, the slack and the
    /// heap being filled. Returns the copies placed, those left to commit,
    /// and the bytes of copies alive and of heaps kept at the end.
    fn churn(life: impl Fn(u32) -> Option<u32>) -> (u32, u32, u64, u64) {
        let c = counts();
        let mut slabs = Slabs::<u32> {
            counts: c,
            now: None,
        };
        let mut alive: std::collections::BTreeMap<u32, Vec<Placed>> = Default::default();
        let mut forever = Vec::new();
        let (mut placed, mut committed, mut most) = (0, 0, 0);
        for n in 0..200_000u32 {
            alive.remove(&n);
            match slabs.place(ALIGN, || Some(n)) {
                Some((_, _, p)) => {
                    placed += 1;
                    match life(n) {
                        Some(l) => alive.entry(n + l.max(1)).or_default().push(p),
                        None => forever.push(p),
                    }
                }
                None => committed += 1,
            }
            let (live, kept) = (c.live.load(Relaxed), c.kept.load(Relaxed));
            most = most.max(live);
            assert!(
                kept <= 2 * most + SLACK + HEAP,
                "kept {kept} most alive {most} at {n}"
            );
        }
        (
            placed,
            committed,
            c.live.load(Relaxed),
            c.kept.load(Relaxed),
        )
    }

    /// Copies let go after a few hundred others, as a frame's are: all are
    /// placed.
    #[test]
    fn short_lived_copies_are_all_placed() {
        let (placed, committed, _, kept) = churn(|n| Some(200 + n % 300));
        assert_eq!((placed, committed), (200_000, 0));
        // The copies of about two heaps alive at the end.
        assert!(kept <= 3 * HEAP, "kept {kept}");
    }

    /// Lifetimes from one copy to about 100,000, spread: the heaps kept stay
    /// within the bound, and every copy is placed or committed.
    #[test]
    fn staggered_lifetimes_stay_within_the_bound() {
        let (placed, committed, _, _) = churn(|n| Some(n.wrapping_mul(2_654_435_761) % 100_000));
        assert_eq!(placed + committed, 200_000);
    }

    /// One copy in seven kept for good pins every heap: past the bound the
    /// rest are committed on their own, and the heaps kept stay within it.
    #[test]
    fn copies_kept_for_good_fall_back_to_their_own_buffers() {
        let (placed, committed, _, _) = churn(|n| (n % 7 != 0).then_some(300));
        assert!(
            placed > 0 && committed > 0,
            "placed {placed} committed {committed}"
        );
    }

    #[test]
    fn reusable_slabs_coalesce_reuse_and_trim_empty_heaps() {
        let c = counts();
        let pinned: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(0)));
        let pool = Arc::new(Mutex::new(ReusableSlabs::<u64>::new(c, pinned)));
        let mut next = 0u64;
        let mut mk = || {
            next += 1;
            Some(next)
        };

        // Allocate 3 adjacent 64 KiB blocks in heap 1.
        let (h1, o1, p1) = ReusableSlabs::place(&pool, ALIGN, &mut mk).unwrap();
        let (h2, o2, p2) = ReusableSlabs::place(&pool, ALIGN, &mut mk).unwrap();
        let (h3, o3, p3) = ReusableSlabs::place(&pool, ALIGN, &mut mk).unwrap();
        assert_eq!((h1, h2, h3), (1, 1, 1));
        assert_eq!((o1, o2, o3), (0, ALIGN, 2 * ALIGN));
        assert_eq!(c.kept.load(Relaxed), HEAP);
        assert_eq!(c.live.load(Relaxed), 3 * ALIGN);

        // Drop first two -> must coalesce into [0, 2*ALIGN) and fit a 128 KiB block!
        drop(p1);
        drop(p2);
        let (h4, o4, p4) = ReusableSlabs::place(&pool, 2 * ALIGN, &mut mk).unwrap();
        assert_eq!((h4, o4), (1, 0));
        assert_eq!(c.kept.load(Relaxed), HEAP);

        // Sustained churn with one long-lived copy per heap must NOT grow heaps.
        let mut ring: Vec<Placed> = Vec::new();
        for i in 0..4000u64 {
            let sz = ((i % 4) + 1) * ALIGN;
            let (_, _, p) = ReusableSlabs::place(&pool, sz, &mut mk).unwrap();
            ring.push(p);
            if ring.len() > 64 {
                ring.remove(0);
            }
        }
        // 64 * max 256 KiB <= 16 MiB, so at most 2 heaps kept after 4000 churned allocs.
        assert!(c.kept.load(Relaxed) <= 2 * HEAP, "kept {}", c.kept.load(Relaxed));

        // Dropping everything trims down to at most 1 spare heap.
        drop(ring);
        drop(p3);
        drop(p4);
        assert_eq!(c.live.load(Relaxed), 0);
        assert!(c.kept.load(Relaxed) <= HEAP, "kept {}", c.kept.load(Relaxed));
    }

    #[test]
    fn reusable_slabs_pin_range_never_reuses_externally_referenced_slot() {
        let c = counts();
        let pinned: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(0)));
        let pool = Arc::new(Mutex::new(ReusableSlabs::<u64>::new(c, pinned)));
        let mut next = 0u64;
        let mut mk = || {
            next += 1;
            Some(next)
        };

        let (_, o1, mut p1) = ReusableSlabs::place(&pool, ALIGN, &mut mk).unwrap();
        let (_, _, p2) = ReusableSlabs::place(&pool, ALIGN, &mut mk).unwrap();
        assert_eq!(o1, 0);
        p1.pin_range();
        drop(p1);
        assert_eq!(pinned.load(Relaxed), 1);

        // Next allocation must NOT get offset 0 (it is pinned).
        let (_, o3, p3) = ReusableSlabs::place(&pool, ALIGN, &mut mk).unwrap();
        assert_ne!(o3, 0);
        drop(p2);
        drop(p3);
        // Once no live ranges remain, the heap with a pinned slot is removed from the pool.
        assert_eq!(c.kept.load(Relaxed), 0);
    }
}
