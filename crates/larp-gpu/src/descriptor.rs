//! Descriptor heaps: zeroed memory, with handles that are plain addresses
//! (CPU and GPU alike, as on the console).
//!
//! Descriptor sizes: views 32 bytes and samplers 16, the size of RDNA 2's
//! image and sampler descriptors, so a title that copies descriptors itself
//! moves whole ones. Render target and depth views are ours alone; 128 bytes
//! leaves room for whatever stride a title assumes.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::sync::{Arc, Mutex, Weak};

use crate::object::{self, DESCRIPTOR_HEAP, E_INVALIDARG, HRESULT, Iid, Object, Table, This, guid};
use crate::resource::{Memory, PAGEABLE_IIDS};

pub(crate) mod host;
mod setnames;
pub(crate) mod stage;

/// Offline translation as on a host whose view heap ends in the null slot
/// `null_slot`: the translator gets the two clamps the game sets from its
/// heap (`host::probe_view_limit`), the heap's null slot and the end of the
/// title's slots.
pub fn translate_as_host(null_slot: u32) {
    larp_shader::emit::set_view_heap_limit(null_slot);
    larp_shader::emit::set_view_title_limit(host::title_end(null_slot.saturating_add(1)));
}

const HEAP_IIDS: [Iid; 4] = [
    guid(
        0x8efb471d,
        0x616c,
        0x4f49,
        [0x90, 0xf7, 0x12, 0x7b, 0xb7, 0x63, 0xfa, 0x51],
    ),
    PAGEABLE_IIDS[0],
    PAGEABLE_IIDS[1],
    PAGEABLE_IIDS[2],
];

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeapDesc {
    kind: u32,
    count: u32,
    flags: u32,
    nodes: u32,
}

impl HeapDesc {
    fn shader_visible(&self) -> bool {
        self.flags & SHADER_VISIBLE != 0 && matches!(self.kind, VIEWS_KIND | SAMPLERS)
    }
}

/// Newer titles (the title) pass the description followed by
/// memory of their own for the descriptors: an address and its size in
/// bytes, or a null address to have the heap allocate (inferred from the
/// title's call sites; older titles pass the plain description).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct Placement {
    address: u64,
    size: u64,
}

#[repr(C)]
pub(crate) struct Heap {
    object: Object,
    desc: HeapDesc,
    /// The first descriptor: in `memory`, or in the title's own memory.
    pub(crate) start: u64,
    memory: Option<Memory>,
    /// Shader-visible view and sampler heaps get a host heap with the same
    /// descriptor order when a draw first uses them (decision 0007, step
    /// 3); slots written before wait in `pending`.
    host: std::sync::OnceLock<Option<Arc<host::HostHeap>>>,
    pending: std::sync::Mutex<Vec<u32>>,
}

pub(crate) fn heap<'a>(this: This) -> &'a Heap {
    // SAFETY: called from descriptor heap methods only.
    unsafe { &*this.cast::<Heap>() }
}

impl Heap {
    /// Whether this is a sampler heap.
    pub(crate) fn samplers(&self) -> bool {
        self.desc.kind == SAMPLERS
    }

    /// The host heap, made on first use from what the title wrote so far.
    /// Made late because a host view heap the size of the title's
    /// costs over 100 MB of commit, which its boot needs for its page pool.
    pub(crate) fn host(&self) -> Option<&host::HostHeap> {
        if let Some(h) = self.host.get() {
            return h.as_deref();
        }
        if !self.desc.shader_visible() {
            return None;
        }
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        // A recorder can take the fast path as soon as the OnceLock is
        // initialized. Publish only after replaying the queued writes.
        self.host
            .get_or_init(|| {
                let step = u64::from(increment(self.desc.kind)?);
                let h = host::HostHeap::new(self.samplers(), self.desc.count)?;
                for i in pending.drain(..) {
                    h.mirror(i, self.start + u64::from(i) * step, false);
                }
                let h = Arc::new(h);
                if !self.samplers() {
                    let mut heaps = VIEW_HEAPS.lock().unwrap_or_else(|e| e.into_inner());
                    heaps.retain(|(_, heap)| heap.strong_count() != 0);
                    heaps.push((self.start, Arc::downgrade(&h)));
                }
                Some(h)
            })
            .as_deref()
    }

    /// The handle of descriptor `index` of this heap.
    pub(crate) fn handle(&self, index: u32) -> Option<u64> {
        let step = u64::from(increment(self.desc.kind)?);
        (index < self.desc.count).then(|| self.start + u64::from(index) * step)
    }

    /// The descriptor index of `handle` in this heap, if it lies in it.
    pub(crate) fn index(&self, handle: u64) -> Option<u32> {
        let step = u64::from(increment(self.desc.kind)?);
        let at = handle.checked_sub(self.start)?;
        let index = at / step;
        (index < u64::from(self.desc.count)).then_some(index as u32)
    }

    /// The handle past this heap's last descriptor (its start for a kind
    /// with no step, where [`Heap::index`] finds none). A handle at or past
    /// the start lies in the heap exactly when it is below this: for
    /// integers, floor((handle - start) / step) < count is
    /// handle - start < step * count. A run of handles from one that lies in
    /// the heap is so tested with no division.
    pub(crate) fn end(&self) -> u64 {
        increment(self.desc.kind).map_or(self.start, |step| self.start + u64::from(step) * u64::from(self.desc.count))
    }
}

const VIEWS_KIND: u32 = 0;
const SAMPLERS: u32 = 1;
const SHADER_VISIBLE: u32 = 1;

#[cfg(test)]
pub(crate) fn test_view_heap() -> Box<Heap> {
    Box::new(Heap { object: Object::new(&FUNCTIONS),
        desc: HeapDesc { kind: VIEWS_KIND, count: 32, flags: SHADER_VISIBLE, nodes: 0 },
        start: 0, memory: None, host: Default::default(), pending: Default::default() })
}

/// Shader-visible heaps by address range, for mirroring descriptor writes:
/// start, end, heap. Changed when a heap is made or dropped, and held by
/// [`release_dynamic`] over its use of one.
static SHADER_HEAPS: ShaderHeaps = ShaderHeaps {
    ranges: std::sync::RwLock::new(Vec::new()),
    generation: std::sync::atomic::AtomicU64::new(0),
};

type HeapRanges = Vec<(u64, u64, usize)>;

#[derive(Default)]
struct ShaderHeaps {
    ranges: std::sync::RwLock<HeapRanges>,
    generation: std::sync::atomic::AtomicU64,
}

#[derive(Default)]
struct HeapSnapshot {
    ranges: HeapRanges,
    generation: u64,
}

/// A reset can run while the title destroys a descriptor heap. Pin just
/// the host heap for the scan, without reading through a title pointer or
/// holding a registry lock while waiting for individual slots.
static VIEW_HEAPS: Mutex<Vec<(u64, Weak<host::HostHeap>)>> = Mutex::new(Vec::new());

pub(crate) fn unmake_reset_views(keys: &std::collections::HashSet<u64>) -> u32 {
    let heaps: Vec<_> = VIEW_HEAPS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter_map(|(start, heap)| Some((*start, heap.upgrade()?)))
        .collect();
    let step = u64::from(increment(VIEWS_KIND).expect("view descriptor size"));
    heaps.into_iter().map(|(start, heap)| heap.unmake_reset_views(start, step, keys)).sum()
}

impl ShaderHeaps {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, HeapRanges> {
        self.ranges.read().unwrap_or_else(|e| e.into_inner())
    }

    fn change(&self, f: impl FnOnce(&mut HeapRanges)) {
        use std::sync::atomic::Ordering;
        let mut ranges = self.ranges.write().unwrap_or_else(|e| e.into_inner());
        f(&mut ranges);
        let next = self.generation.load(Ordering::Relaxed).saturating_add(1);
        self.generation.store(next, Ordering::Release);
    }

    /// Each recording thread reuses one buffer. Take the read lock only on
    /// a change, keeping the lock's reader count off the descriptor write path.
    fn find(&self, handle: u64, snapshot: &mut HeapSnapshot) -> Option<usize> {
        use std::sync::atomic::Ordering;
        let generation = self.generation.load(Ordering::Acquire);
        // Never let a generation wrap and validate a stale heap address.
        if snapshot.generation != generation || generation == u64::MAX {
            self.refresh(snapshot);
        }
        containing_heap(&snapshot.ranges, handle)
    }

    // Copy the ranges and their generation under the same lock. A writer
    // may already have advanced beyond the generation we saw in find.
    #[cold]
    fn refresh(&self, snapshot: &mut HeapSnapshot) {
        let ranges = self.read();
        snapshot.ranges.clone_from(&ranges);
        snapshot.generation = self.generation.load(std::sync::atomic::Ordering::Relaxed);
    }
}

fn containing_heap(ranges: &[(u64, u64, usize)], handle: u64) -> Option<usize> {
    let &(_, _, at) = ranges
        .iter()
        .find(|&&(start, end, _)| (start..end).contains(&handle))?;
    Some(at)
}

/// The shader-visible heap holding `handle`, and the descriptor's index.
fn shader_slot<'a>(handle: u64) -> Option<(&'a Heap, u32)> {
    thread_local! {
        static LOCAL: std::cell::RefCell<HeapSnapshot> = const {
            std::cell::RefCell::new(HeapSnapshot { ranges: Vec::new(), generation: 0 })
        };
    }
    let at = LOCAL
        .try_with(|local| SHADER_HEAPS.find(handle, &mut local.borrow_mut()))
        .unwrap_or_else(|_| {
            // Thread-local destruction may already have run.
            containing_heap(&SHADER_HEAPS.read(), handle)
        })?;
    // SAFETY: the snapshot copies addresses only. As before, callers must
    // keep the heap live throughout access to its descriptors.
    let heap = unsafe { &*(at as *const Heap) };
    Some((heap, heap.index(handle)?))
}

/// Runs `f` on `handle`'s host heap slot once materialized, or queues `index`
/// in `pending` for replay on first bind when `heap.host` is not yet created.
fn with_host_or_pending(handle: u64, f: impl FnOnce(&host::HostHeap, u32)) {
    let Some((heap, index)) = shader_slot(handle) else {
        return;
    };
    // The host heap is there (it is published once, after the writes that
    // waited were replayed, [`Heap::host`]): nothing waits, and the lock
    // over the waiting writes is not taken.
    if let Some(host) = heap.host.get() {
        if let Some(host) = host {
            f(host, index);
        }
        return;
    }
    let mut pending = heap.pending.lock().unwrap_or_else(|e| e.into_inner());
    match heap.host.get() {
        None => pending.push(index),
        Some(host) => {
            drop(pending);
            if let Some(host) = host {
                f(host, index);
            }
        }
    }
}

/// Makes the host descriptor for what the title wrote at `handle`, if it
/// is in a shader-visible heap.
fn mirror(handle: u64, by: host::By) {
    with_host_or_pending(handle, |host, index| {
        let _ = host.mirror_by(index, handle, by);
    });
}

/// Makes the host slot for the record at `handle` now, inside a
/// submission's drain (`crate::texevents`: after the copy of what it shows
/// is submitted, or once a slot held on what it showed may show it, or its
/// hold ended), or, on the thread that does it, as `crate::slotfree` gives
/// a freed slot back to the title's pool
/// (`crate::texevents::slot_returning`: its record names no view, and the
/// slot is made null).
pub(crate) fn mirror_now(handle: u64) {
    mirror(handle, host::By::Drain);
}

/// The title is about to give the view slot at `handle` back to its pool
/// of single views (`desc_view_pool_free`), which has not run yet: what the
/// slot showed of the texture registry is over (`crate::texevents`
/// `slot_freed`), told before the free because the pool gives the slot to
/// the next view made on any thread.
pub fn view_slot_freeing(handle: u64) {
    crate::texevents::slot_freed(handle);
}

/// The title gave the view slot at `handle` back to its pool of single
/// views (`desc_view_pool_free`), with no device call, and the first word
/// of the slot's record, where our tag is, was cleared for it
/// (`crate::slotfree`, which holds the slot back from the pool and lets the
/// title's function store the free list's link there later). The record
/// names no view from there on ([`view`]), and this is the only word of
/// it: what keeps, from pass to pass, what a slot
/// holding a buffer view reads (`crate::draw`'s pass over the buffer views
/// shaders pick by index) is told the slot changed. On Radeon leave that
/// notification to the drain while a GPU submission can still name it.
pub fn view_slot_freed(handle: u64) {
    if let Some((heap, index)) = shader_slot(handle)
        && let Some(Some(host)) = heap.host.get()
    {
        let held = host.amd && crate::slotfree::active();
        host.buffer_slot_freed(index, held);
    }
}

/// `crate::slotfree` is about to give the view slot at `handle` back to
/// the title's pool: a host slot that still holds a host resource is made
/// from its record, which names no view (null), and lets the resource go.
/// The lists that could pick the slot by an index have run by then, which
/// is all the slot held the resource for, and no view is written in it
/// until the pool has it again. A slot that showed a texture of
/// `crate::texevents`' registry was made so just before
/// (`crate::texevents::slot_returning`); this is for every other: without
/// it a slot that showed a texture object held it until the pool handed the
/// slot out again. The title releases every render-size target at a change
/// of its settings and makes the new ones while the old slots still wait
/// here, so in other slots, and the old targets' memory stayed. On AMD
/// even a deferred view with no kept resource can have metadata in t255.
pub(crate) fn view_slot_returning(handle: u64) {
    if let Some((heap, index)) = shader_slot(handle)
        && let Some(Some(host)) = heap.host.get()
        && (host.amd || host.keeps(index))
    {
        mirror_now(handle);
    }
}

/// Makes the host slot for the record at `handle` again, whatever it was
/// made from (`crate::rt`: a structure view whose top level was built
/// since; a submission's drain: a slot that shows a loaded handle whose
/// levels it sent), as `by` makes it.
pub(crate) fn remake(handle: u64, by: host::By) {
    with_host_or_pending(handle, |host, index| host.remake(index, handle, by));
}

/// The title address of the top level that the structure view at `handle`
/// names, if a shader-visible heap holds one there.
pub(crate) fn structure_view_at(handle: u64) -> Option<u64> {
    shader_slot(handle)?;
    view(handle).as_ref().and_then(structure_address)
}

/// The title address of the top level a structure view (a shader view of
/// dimension 11, `D3D12_SRV_DIMENSION_RAYTRACING_ACCELERATION_STRUCTURE`)
/// names: description words 4 and 5.
pub(crate) fn structure_address(view: &View) -> Option<u64> {
    match view {
        View::Shader(_, Some(d)) if d[1] == 11 => Some(u64::from(d[4]) | u64::from(d[5]) << 32),
        _ => None,
    }
}

/// Makes the host slot behind `handle` null if it shows `texture`, a
/// texture whose memory the title released, at the end of the slot's
/// linger (`crate::texevents::lingered`), and the linger is still over
/// (`host::HostHeap::unmake_shown`). True if it did.
pub(crate) fn unmake_shown(handle: u64, texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource) -> bool {
    let Some((heap, index)) = shader_slot(handle) else {
        return false;
    };
    match heap.host.get() {
        Some(Some(host)) => host.unmake_shown(index, handle, texture),
        _ => false,
    }
}

/// Gives back dynamic slots of the host heap behind the title heap at
/// `heap`, if that heap still exists.
pub(crate) fn release_dynamic(heap: usize, first: u32, n: u32) {
    let heaps = SHADER_HEAPS.read();
    if heaps.iter().any(|&(_, _, h)| h == heap)
        // SAFETY: registered heaps are live (removed when dropped).
        && let Some(Some(host)) = unsafe { &*(heap as *const Heap) }.host.get()
    {
        host.release(first, n);
    }
}

impl Drop for Heap {
    fn drop(&mut self) {
        if self.desc.shader_visible() {
            let at = std::ptr::from_ref::<Heap>(self) as usize;
            SHADER_HEAPS.change(|heaps| heaps.retain(|&(_, _, h)| h != at));
        }
        // Both caches are keyed by the HostHeap's address, which a later
        // Box<Heap> may reuse. Drop them before this heap's fields go.
        if let Some(Some(host)) = self.host.get() {
            crate::draw::forget_heap(host);
            crate::memory::forget_heap(host);
        }
    }
}

/// Bytes per descriptor, by heap type (views, samplers, render targets,
/// depth).
fn increment(kind: u32) -> Option<u32> {
    [32, 16, 128, 128].get(kind as usize).copied()
}

/// Device method.
pub(crate) extern "system" fn increment_size(_: This, kind: u32) -> u32 {
    increment(kind).unwrap_or(0)
}

/// What our render target views hold: the resource and the view
/// description, turned into a host view when a command uses them.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct RtvRecord {
    tag: u32,
    described: u32,
    pub(crate) resource: This,
    desc: [u32; 6],
}
// SAFETY: plain words; `resource` is a title object's address, never
// followed through the record itself (a draw state keeps the records of
// the targets it set, and spare states are shared between threads).
unsafe impl Send for RtvRecord {}
const RTV_TAG: u32 = u32::from_le_bytes(*b"vRTV");
const _: () = assert!(size_of::<RtvRecord>() <= 112);

impl RtvRecord {
    /// The view description in the host's type (the same layout).
    pub(crate) fn desc(
        &self,
    ) -> Option<windows::Win32::Graphics::Direct3D12::D3D12_RENDER_TARGET_VIEW_DESC> {
        const TEXTURE_2D: u32 = 4;
        self.host_desc(TEXTURE_2D)
    }

    /// The depth view description in the host's type (the same layout).
    pub(crate) fn depth_desc(
        &self,
    ) -> Option<windows::Win32::Graphics::Direct3D12::D3D12_DEPTH_STENCIL_VIEW_DESC> {
        const TEXTURE_2D: u32 = 3;
        self.host_desc(TEXTURE_2D)
    }

    /// The description words as a host type, the format as the host has it.
    /// Without one, a typeless host copy gets a 2D view (`dimension`) in
    /// the title's format, which the host needs spelled out.
    fn host_desc<T>(&self, dimension: u32) -> Option<T> {
        assert!(size_of::<T>() <= size_of::<[u32; 6]>());
        let mut words = if self.described != 0 {
            self.desc
        } else {
            [
                crate::resource::view_format(self.resource)?,
                dimension,
                0,
                0,
                0,
                0,
            ]
        };
        // A target or depth view: of a target, in its stand-in format.
        words[0] = crate::resource::target_format(crate::resource::pc_format(words[0]));
        // SAFETY: both host view descriptions are 24 bytes in this layout.
        Some(unsafe { (&raw const words).cast::<T>().read_unaligned() })
    }
}

/// Device method: records the view at `handle` (descriptor memory).
pub(crate) extern "system" fn create_rtv(
    _: This,
    resource: This,
    desc: *const [u32; 6],
    handle: u64,
) {
    if handle == 0 {
        return;
    }
    // SAFETY: the title passes a description or null.
    let described = unsafe { desc.as_ref() };
    let record = RtvRecord {
        tag: RTV_TAG,
        described: u32::from(described.is_some()),
        resource,
        desc: described.copied().unwrap_or_default(),
    };
    // SAFETY: the handle is a descriptor slot, at least 112 bytes.
    unsafe { (handle as *mut RtvRecord).write_unaligned(record) };
}

/// Device method: a depth view, recorded as render target views are.
pub(crate) extern "system" fn create_dsv(
    this: This,
    resource: This,
    desc: *const [u32; 6],
    handle: u64,
) {
    create_rtv(this, resource, desc, handle);
    if handle != 0 {
        // SAFETY: just written by `create_rtv`.
        unsafe { (handle as *mut u32).write_unaligned(DSV_TAG) };
    }
}
const DSV_TAG: u32 = u32::from_le_bytes(*b"vDSV");

/// A shader view or sampler as the title described it (descriptions in the
/// host's layout, kept as words), for the host to build its own from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum View {
    /// Constant buffer: GPU address and size.
    Constant(u64, u32),
    /// Shader resource: resource, description (none: the resource's own).
    Shader(usize, Option<[u32; 10]>),
    /// Unordered access: resource, counter resource, description.
    Unordered(usize, usize, Option<[u32; 10]>),
    Sampler([u32; 13]),
    /// The console's own sampler description: flags, filters per axis,
    /// addressing, LOD and anisotropy settings, border color, then
    /// console-only tuning words.
    ConsoleSampler([u32; 27]),
    /// A view of memory without a resource object: whether it is unordered
    /// access, the resource description, then the view's (the plain one
    /// followed by the memory address and console fields).
    Placed(bool, [u32; 14], [u32; 16]),
}

impl View {
    /// Whether the view reads buffer memory (constant buffers, buffer views
    /// of resources or of memory): such views get host slots only for
    /// draws. So does an unordered-access view of a texture the title
    /// placed, which gets no host view on any path (`host::make`).
    pub(crate) fn is_buffer(&self) -> bool {
        const BUFFER: u32 = 1;
        match self {
            // A shader view of a texture the title placed has its host
            // texture whenever its record is there: the registry's
            // (`crate::texevents`), or the texture of the object at its
            // memory (`host::placed_texture`), whose bytes come at that
            // object's statements or from the card. Its slot is made at
            // the write.
            View::Placed(unordered, resource, _) => *unordered || resource[0] == BUFFER,
            View::Constant(..) => true,
            View::Shader(r, _) | View::Unordered(r, _, _) => {
                crate::resource::buffer_bytes(*r as This).is_some()
            }
            View::Sampler(_) | View::ConsoleSampler(_) => false,
        }
    }
}

/// Every distinct view in use; a descriptor holds a tag, an index into it
/// and the entry's generation, which survive titles copying descriptors as
/// bytes. A view of a resource lives as long as the resource: when the
/// title releases it, its entries are freed for reuse under a new
/// generation, so descriptors (and host slots made from them) naming the
/// old one go stale instead of naming whatever is made at the same address
/// next.
///
/// Views without a resource object have nothing that releases them, and a
/// title copies descriptors as bytes, so nothing says when the last
/// descriptor naming an entry is gone: such entries were kept for the run.
/// The title writes some 14,000 constant buffer views a frame,
/// each at the address its constants have that frame: 2,450,139 entries
/// after four minutes of play, 1,047 MB with the index, and 11,000 more
/// every second. So the two kinds that carry an address are not
/// entries any more: their records name them whole ([`constant_words`],
/// [`placed_words`]), and the table holds only what is bounded: views of
/// resource objects (freed with the resource), samplers (as many as there
/// are sampler states), and the shapes of placed views (their descriptions
/// without the address: as many as the title has kinds of textures and
/// sizes of buffers, however often it moves them).
struct Views {
    /// Each entry's view and generation.
    list: Vec<(View, u32)>,
    index: std::collections::BTreeMap<View, u32>,
    /// Entries naming each resource.
    by_resource: crate::host::FastMap<usize, Vec<u32>>,
    free: Vec<u32>,
    /// How many shapes of views of placed memory there are
    /// ([`SHAPE_PAGES`]; the number of each: [`SHAPE_INDEX`]).
    shapes: usize,
    /// Table entries that have no resource to release them, oldest first.
    ownerless: std::collections::VecDeque<(u32, u32)>,
    /// The lock-free pages this table mirrors its entries to (the global
    /// [`VIEW_PAGES`], or an isolated set for a unit test; `None` for a test
    /// table with no mirror).
    mirror: Option<&'static ViewPages>,
}

/// Bound constant and placed views that do not fit in a compact record.
const fn ownerless_cap() -> usize {
    1 << 20
}

static VIEWS: std::sync::LazyLock<std::sync::Mutex<Views>> = std::sync::LazyLock::new(|| {
    std::sync::Mutex::new(Views {
        list: Vec::new(),
        index: std::collections::BTreeMap::new(),
        by_resource: crate::host::FastMap::default(),
        free: Vec::new(),
        shapes: 0,
        ownerless: std::collections::VecDeque::new(),
        mirror: Some(&VIEW_PAGES),
    })
});

/// Lock-free paged seqlock mirror of [`Views::list`] for zero-mutex `view_at`
/// reads across concurrent command-list translator threads.
const VIEW_PAGE: usize = 1 << 10;
const VIEW_MAX_PAGES: usize = 1 << 12; // 4,194,304 slots; higher indices fall back to VIEWS.lock()

const VIEW_ENC_CONSTANT: u32 = 1;
const VIEW_ENC_SHADER: u32 = 2;
const VIEW_ENC_UNORDERED: u32 = 3;
const VIEW_ENC_SAMPLER: u32 = 4;
const VIEW_ENC_CONSOLE_SAMPLER: u32 = 5;
const VIEW_ENC_PLACED: u32 = 6;

const _: () = assert!(std::mem::size_of::<usize>() <= std::mem::size_of::<u64>());

#[inline(always)]
fn pack_u32_pair(lo: u32, hi: u32) -> u64 {
    u64::from(lo) | (u64::from(hi) << 32)
}

#[inline(always)]
fn unpack_u32_pair(word: u64) -> (u32, u32) {
    (word as u32, (word >> 32) as u32)
}

struct ViewSlot {
    /// `[33-bit monotonic write stamp | 30-bit generation (0 = free/uninit) | 1-bit writing]`.
    seq: std::sync::atomic::AtomicU64,
    words: [std::sync::atomic::AtomicU64; 16],
}

impl ViewSlot {
    fn new() -> Self {
        Self {
            seq: std::sync::atomic::AtomicU64::new(0),
            words: [const { std::sync::atomic::AtomicU64::new(0) }; 16],
        }
    }

    /// Writes `view` and publishes `generation` (must be called under [`VIEWS`]' lock).
    fn write(&self, view: &View, generation: u32) {
        use std::sync::atomic::{Ordering, fence};
        debug_assert!(generation >= 1 && generation <= GENERATIONS);
        let cur = self.seq.load(Ordering::Relaxed);
        let next_stamp = (cur >> 31).wrapping_add(1);
        // Mark odd (writing) before updating payload words.
        self.seq.store((next_stamp << 31) | 1, Ordering::Relaxed);
        fence(Ordering::Release);
        match view {
            View::Constant(addr, size) => {
                self.words[0].store(u64::from(VIEW_ENC_CONSTANT) | (u64::from(*size) << 32), Ordering::Relaxed);
                self.words[1].store(*addr, Ordering::Relaxed);
            }
            View::Shader(r, desc) => {
                self.words[0].store(
                    u64::from(VIEW_ENC_SHADER) | (u64::from(desc.is_some()) << 8),
                    Ordering::Relaxed,
                );
                self.words[1].store(*r as u64, Ordering::Relaxed);
                if let Some(d) = desc {
                    for k in 0..5 {
                        self.words[2 + k].store(pack_u32_pair(d[2 * k], d[2 * k + 1]), Ordering::Relaxed);
                    }
                }
            }
            View::Unordered(r, c, desc) => {
                self.words[0].store(
                    u64::from(VIEW_ENC_UNORDERED) | (u64::from(desc.is_some()) << 8),
                    Ordering::Relaxed,
                );
                self.words[1].store(*r as u64, Ordering::Relaxed);
                self.words[2].store(*c as u64, Ordering::Relaxed);
                if let Some(d) = desc {
                    for k in 0..5 {
                        self.words[3 + k].store(pack_u32_pair(d[2 * k], d[2 * k + 1]), Ordering::Relaxed);
                    }
                }
            }
            View::Sampler(s) => {
                self.words[0].store(u64::from(VIEW_ENC_SAMPLER) | (u64::from(s[0]) << 32), Ordering::Relaxed);
                for k in 0..6 {
                    self.words[1 + k].store(pack_u32_pair(s[1 + 2 * k], s[2 + 2 * k]), Ordering::Relaxed);
                }
            }
            View::ConsoleSampler(s) => {
                self.words[0].store(
                    u64::from(VIEW_ENC_CONSOLE_SAMPLER) | (u64::from(s[0]) << 32),
                    Ordering::Relaxed,
                );
                for k in 0..13 {
                    self.words[1 + k].store(pack_u32_pair(s[1 + 2 * k], s[2 + 2 * k]), Ordering::Relaxed);
                }
            }
            View::Placed(unordered, res, desc) => {
                self.words[0].store(
                    u64::from(VIEW_ENC_PLACED) | (u64::from(*unordered) << 8),
                    Ordering::Relaxed,
                );
                for k in 0..7 {
                    self.words[1 + k].store(pack_u32_pair(res[2 * k], res[2 * k + 1]), Ordering::Relaxed);
                }
                for k in 0..8 {
                    self.words[8 + k].store(pack_u32_pair(desc[2 * k], desc[2 * k + 1]), Ordering::Relaxed);
                }
            }
        }
        self.seq.store((next_stamp << 31) | (u64::from(generation) << 1), Ordering::Release);
    }

    /// Marks the slot retired (`generation = 0`, even) under [`VIEWS`]' lock.
    fn clear_generation(&self) {
        use std::sync::atomic::Ordering;
        let cur = self.seq.load(Ordering::Relaxed);
        let next_stamp = (cur >> 31).wrapping_add(1);
        self.seq.store(next_stamp << 31, Ordering::Release);
    }

    #[inline]
    fn decode_words(&self) -> Option<View> {
        use std::sync::atomic::Ordering;
        let w0 = self.words[0].load(Ordering::Relaxed);
        let tag = (w0 & 0xFF) as u32;
        let flag = ((w0 >> 8) & 1) != 0;
        match tag {
            VIEW_ENC_CONSTANT => {
                let size = (w0 >> 32) as u32;
                let addr = self.words[1].load(Ordering::Relaxed);
                Some(View::Constant(addr, size))
            }
            VIEW_ENC_SHADER => {
                let r = self.words[1].load(Ordering::Relaxed) as usize;
                let desc = if flag {
                    let mut d = [0u32; 10];
                    for k in 0..5 {
                        let (lo, hi) = unpack_u32_pair(self.words[2 + k].load(Ordering::Relaxed));
                        d[2 * k] = lo;
                        d[2 * k + 1] = hi;
                    }
                    Some(d)
                } else {
                    None
                };
                Some(View::Shader(r, desc))
            }
            VIEW_ENC_UNORDERED => {
                let r = self.words[1].load(Ordering::Relaxed) as usize;
                let c = self.words[2].load(Ordering::Relaxed) as usize;
                let desc = if flag {
                    let mut d = [0u32; 10];
                    for k in 0..5 {
                        let (lo, hi) = unpack_u32_pair(self.words[3 + k].load(Ordering::Relaxed));
                        d[2 * k] = lo;
                        d[2 * k + 1] = hi;
                    }
                    Some(d)
                } else {
                    None
                };
                Some(View::Unordered(r, c, desc))
            }
            VIEW_ENC_SAMPLER => {
                let mut s = [0u32; 13];
                s[0] = (w0 >> 32) as u32;
                for k in 0..6 {
                    let (lo, hi) = unpack_u32_pair(self.words[1 + k].load(Ordering::Relaxed));
                    s[1 + 2 * k] = lo;
                    s[2 + 2 * k] = hi;
                }
                Some(View::Sampler(s))
            }
            VIEW_ENC_CONSOLE_SAMPLER => {
                let mut s = [0u32; 27];
                s[0] = (w0 >> 32) as u32;
                for k in 0..13 {
                    let (lo, hi) = unpack_u32_pair(self.words[1 + k].load(Ordering::Relaxed));
                    s[1 + 2 * k] = lo;
                    s[2 + 2 * k] = hi;
                }
                Some(View::ConsoleSampler(s))
            }
            VIEW_ENC_PLACED => {
                let mut res = [0u32; 14];
                for k in 0..7 {
                    let (lo, hi) = unpack_u32_pair(self.words[1 + k].load(Ordering::Relaxed));
                    res[2 * k] = lo;
                    res[2 * k + 1] = hi;
                }
                let mut desc = [0u32; 16];
                for k in 0..8 {
                    let (lo, hi) = unpack_u32_pair(self.words[8 + k].load(Ordering::Relaxed));
                    desc[2 * k] = lo;
                    desc[2 * k + 1] = hi;
                }
                Some(View::Placed(flag, res, desc))
            }
            _ => None,
        }
    }

    /// Reads the view at `generation`, or `None` when the slot holds none at
    /// that generation. A writer holds the slot only for a few stores, so a
    /// short spin is enough; the backoff yields after it so a preempted
    /// writer cannot stall a reader of higher priority.
    #[inline]
    fn read(&self, generation: u32) -> Option<View> {
        use std::sync::atomic::{Ordering, fence};
        let mut spins = 0u32;
        loop {
            let seq1 = self.seq.load(Ordering::Acquire);
            if (seq1 & 1) != 0 {
                backoff(&mut spins);
                continue;
            }
            let cur_gen = ((seq1 >> 1) & u64::from(GENERATIONS)) as u32;
            if cur_gen != generation {
                return None;
            }
            let decoded = self.decode_words();
            fence(Ordering::Acquire);
            let seq2 = self.seq.load(Ordering::Relaxed);
            if seq1 == seq2 {
                return decoded;
            }
            backoff(&mut spins);
        }
    }
}

/// Waits a little for a slot's writer: spin, then yield, then sleep briefly
/// (as `crate::watch::bounded_spin` does for its stripes).
#[inline]
fn backoff(spins: &mut u32) {
    let n = *spins;
    *spins = n.saturating_add(1);
    if n < 64 {
        std::hint::spin_loop();
    } else if n < 256 {
        std::thread::yield_now();
    } else {
        std::thread::sleep(std::time::Duration::from_micros(50));
    }
}

/// The lazily allocated pages of [`ViewSlot`]s. A page (1,024 slots, 136 KiB)
/// is made when the first entry of its range is published and stays for the
/// run; [`ViewPages::new`] also lets a test mirror a table to pages of its own.
struct ViewPages {
    pages: [std::sync::OnceLock<Box<[ViewSlot]>>; VIEW_MAX_PAGES],
}

impl ViewPages {
    const fn new() -> Self {
        Self {
            pages: [const { std::sync::OnceLock::new() }; VIEW_MAX_PAGES],
        }
    }
}

static VIEW_PAGES: ViewPages = ViewPages::new();

fn publish_view(pages: &ViewPages, i: u32, view: &View, generation: u32) {
    let idx = i as usize;
    let page_idx = idx / VIEW_PAGE;
    if page_idx >= VIEW_MAX_PAGES {
        return;
    }
    let page = pages.pages[page_idx].get_or_init(|| (0..VIEW_PAGE).map(|_| ViewSlot::new()).collect());
    page[idx % VIEW_PAGE].write(view, generation);
}

fn unpublish_view(pages: &ViewPages, i: u32) {
    let idx = i as usize;
    let page_idx = idx / VIEW_PAGE;
    if page_idx >= VIEW_MAX_PAGES {
        return;
    }
    if let Some(page) = pages.pages[page_idx].get() {
        page[idx % VIEW_PAGE].clear_generation();
    }
}

/// The view of table entry `i` at `generation` from `pages`, with no lock.
fn view_at_pages(pages: &ViewPages, i: u32, generation: u32) -> Option<View> {
    if generation == 0 {
        return None;
    }
    let idx = i as usize;
    pages.pages.get(idx / VIEW_PAGE)?.get()?[idx % VIEW_PAGE].read(generation)
}
const VIEW_TAG: u32 = u32::from_le_bytes(*b"vVIE");

/// A record is the tag and two words, `i` and `generation` (the host keeps
/// them as one 64-bit key per slot). The top two bits of `generation` say
/// what the other 62 bits are: 0, entry `i` of the table at that
/// generation; [`CONSTANT`], a constant buffer view, whole; [`PLACED`], a
/// view of placed memory: its address and the number of its shape; [`MIP`],
/// a view of a mip handle (`crate::mips`): the handle's generation and
/// index ([`crate::mips::RECORD_BITS`], in the place of the address) and
/// the number of its shape.
const KIND_SHIFT: u32 = 30;
/// Table generations stay below the kind bits (and above 0).
const GENERATIONS: u32 = (1 << KIND_SHIFT) - 1;
const CONSTANT: u32 = 1;
const PLACED: u32 = 2;
const MIP: u32 = 3;
/// Bits of a constant buffer view's address in its record: any address a
/// program can have. The 15 bits above them are its size.
const CONSTANT_ADDRESS_BITS: u32 = 47;
/// Bits of a placed view's address in its record: placed memory is title
/// memory, which lies below 1 TiB. The 22 bits above them number its shape.
const PLACED_ADDRESS_BITS: u32 = 40;
const SHAPES: usize = 1 << (62 - PLACED_ADDRESS_BITS);

/// A view of placed memory without its address: whether it is unordered
/// access, the resource description, and the view's words but the two that
/// hold the address (10 and 11).
type Shape = (bool, [u32; 14], [u32; 14]);

/// The shapes by number, in pages made as the numbers reach them. A shape
/// is written once, under [`VIEWS`]' lock, before any record names its
/// number, and stays: a record's shape is read with no lock ([`shape_at`]).
static SHAPE_PAGES: [std::sync::OnceLock<Box<[std::sync::OnceLock<Shape>]>>; SHAPES / SHAPE_PAGE] =
    [const { std::sync::OnceLock::new() }; SHAPES / SHAPE_PAGE];
const SHAPE_PAGE: usize = 1 << 10;

/// The shape numbered `n`.
fn shape_at(n: usize) -> Option<&'static Shape> {
    SHAPE_PAGES.get(n / SHAPE_PAGE)?.get()?.get(n % SHAPE_PAGE)?.get()
}

/// The shapes' numbers by their words' hash ([`shape_hash`]), read with no
/// lock: at the place a hash begins and the places after it, a shape's
/// number and one; 0 ends the search. A place is stored once, under
/// [`VIEWS`]' lock, after its shape is in its page. Twice as many places as
/// shapes, so a search ends. (The shapes are as many as the title has sizes
/// of buffers bound by address, hundreds of thousands in a session, and a
/// thread's own list holds few of them: what it does not hold is found
/// here, without the lock every recording thread would wait for.)
static SHAPE_INDEX: [std::sync::atomic::AtomicU32; SHAPES * 2] =
    [const { std::sync::atomic::AtomicU32::new(0) }; SHAPES * 2];

/// A shape's hash: its low bits place it in a thread's [`SHAPE_NUMBERS`],
/// its high bits in [`SHAPE_INDEX`].
fn shape_hash(shape: &Shape) -> u64 {
    let mut h = u64::from(shape.0);
    for &word in shape.1.iter().chain(&shape.2) {
        h = (h ^ u64::from(word)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= h >> 29;
    }
    h
}

/// Bits of a [`SHAPE_INDEX`] entry that hold `index + 1` (up to [`SHAPES`],
/// which is `1 << 22`, so `1..=SHAPES` fits in 23 bits). The top 9 bits store
/// a hash tag so linear-probe collisions reject in 1 cycle without chasing
/// [`SHAPE_PAGES`].
const SHAPE_INDEX_MASK: u32 = (1 << 23) - 1;
const SHAPE_TAG_SHIFT: u32 = 23;
const SHAPE_TAG_MASK: u32 = !SHAPE_INDEX_MASK;

#[inline(always)]
fn shape_tag(h: u64) -> u32 {
    ((h as u32) << SHAPE_TAG_SHIFT) & SHAPE_TAG_MASK
}

/// The number of `shape`, whose hash is `h`, from [`SHAPE_INDEX`]; the
/// place for its number if it has none.
fn shape_indexed(shape: &Shape, h: u64) -> Result<u32, usize> {
    const _: () = assert!((SHAPES * 2).is_power_of_two());
    const _: () = assert!(SHAPES <= SHAPE_INDEX_MASK as usize);
    let mask = (SHAPES * 2) - 1;
    let mut at = (h >> (64 - (SHAPES * 2).trailing_zeros())) as usize;
    let tag = shape_tag(h);
    loop {
        let entry = SHAPE_INDEX[at].load(std::sync::atomic::Ordering::Acquire);
        if entry == 0 {
            return Err(at);
        }
        if (entry & SHAPE_TAG_MASK) == tag {
            let n = (entry & SHAPE_INDEX_MASK) - 1;
            if shape_at(n as usize) == Some(shape) {
                return Ok(n);
            }
        }
        at = (at + 1) & mask;
    }
}

/// Sets of a thread's 2-way [`SHAPE_NUMBERS`] cache (4096 sets × 2 ways = 8192 entries).
const SHAPE_NUMBERS_SETS: usize = 1 << 12;

/// Shapes numbered, by where the number was had: the thread's own list,
/// [`SHAPE_INDEX`], under [`VIEWS`]' lock (diagnostics builds).
#[cfg(feature = "diagnostics")]
static SHAPES_NUMBERED: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// The report's line (diagnostics builds).
#[cfg(feature = "diagnostics")]
pub(crate) fn shapes_line(frames: f64) {
    use std::sync::atomic::Ordering::Relaxed;
    let [own, indexed, locked] = [0, 1, 2].map(|i| SHAPES_NUMBERED[i].swap(0, Relaxed) as f64 / frames);
    tracing::debug!(
        "  placed views' shapes numbered per frame: {own:.0} from the thread's own list, {indexed:.0} from the index, \
         {locked:.1} under the views' lock"
    );
}

#[derive(Clone)]
struct CachedShape {
    hash: u64,
    number: u32,
    shape: Shape,
}

thread_local! {
    /// The numbers of the shapes the thread named last, 2-way set-associative
    /// with full 64-bit hash tag check before comparing the 116-byte `Shape`:
    /// slashes conflict misses and avoids full tuple compares on mismatch.
    static SHAPE_NUMBERS: std::cell::RefCell<Vec<[Option<CachedShape>; 2]>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The number of `shape` ([`Views::shape`]): from the thread's own list
/// where it is there, else from [`SHAPE_INDEX`], and under [`VIEWS`]' lock
/// only for a shape that has none yet.
fn shape_number(shape: Shape) -> Option<u32> {
    #[cfg(feature = "diagnostics")]
    let had = |by: usize| SHAPES_NUMBERED[by].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let h = shape_hash(&shape);
    let set = (h as usize) & (SHAPE_NUMBERS_SETS - 1);
    let known = SHAPE_NUMBERS.with_borrow_mut(|kept| {
        let ways = kept.get_mut(set)?;
        if let Some(c) = &ways[0] && c.hash == h && c.shape == shape {
            return Some(c.number);
        }
        if let Some(c) = &ways[1] && c.hash == h && c.shape == shape {
            let number = c.number;
            ways.swap(0, 1);
            return Some(number);
        }
        None
    });
    if known.is_some() {
        #[cfg(feature = "diagnostics")]
        had(0);
        return known;
    }
    let n = match shape_indexed(&shape, h) {
        Ok(n) => {
            #[cfg(feature = "diagnostics")]
            had(1);
            n
        }
        Err(_) => {
            #[cfg(feature = "diagnostics")]
            had(2);
            VIEWS.lock().unwrap_or_else(|e| e.into_inner()).shape(shape, h)?
        }
    };
    SHAPE_NUMBERS.with_borrow_mut(|kept| {
        if kept.is_empty() {
            kept.resize_with(SHAPE_NUMBERS_SETS, || [None, None]);
        }
        let ways = &mut kept[set];
        ways[1] = ways[0].take();
        ways[0] = Some(CachedShape { hash: h, number: n, shape });
    });
    Some(n)
}

/// Views named whole in their records since the start: constant buffer
/// views, views of placed memory (for the memory line of a diagnostics
/// build; the title's recording threads name tens of thousands a frame,
/// and a count all of them write is a line of memory they pass between
/// them).
#[cfg(feature = "diagnostics")]
static NAMED_WHOLE: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// The two record words of the 62 bits `payload` of kind `kind`.
fn kind_words(kind: u32, payload: u64) -> [u32; 2] {
    [payload as u32, kind << KIND_SHIFT | (payload >> 32) as u32]
}

/// The 62 bits two record words carry beside their kind.
fn payload(i: u32, generation: u32) -> u64 {
    u64::from(generation & GENERATIONS) << 32 | u64::from(i)
}

/// The record words that name the constant buffer view of `size` bytes at
/// `address` whole; `None` if they cannot: an address past 47 bits, or a
/// size of 16 KiB or more that is no multiple of 256 or reaches 4 MiB (the
/// size has 15 bits: bytes below 16 KiB, else units of 256 bytes). Such a
/// view is a table entry.
fn constant_words(address: u64, size: u32) -> Option<[u32; 2]> {
    if address >> CONSTANT_ADDRESS_BITS != 0 {
        return None;
    }
    let code = if size < 1 << 14 {
        u64::from(size)
    } else if size.is_multiple_of(256) && size >> 8 < 1 << 14 {
        1 << 14 | u64::from(size >> 8)
    } else {
        return None;
    };
    Some(kind_words(CONSTANT, code << CONSTANT_ADDRESS_BITS | address))
}

/// The constant buffer view [`constant_words`] named.
fn constant_of(i: u32, generation: u32) -> View {
    let payload = payload(i, generation);
    let code = (payload >> CONSTANT_ADDRESS_BITS) as u32;
    let size = if code >> 14 == 0 { code } else { (code & 0x3fff) << 8 };
    View::Constant(payload & ((1 << CONSTANT_ADDRESS_BITS) - 1), size)
}

/// Zeroes struct padding and unused union tail words in a placed view
/// description so uninitialized stack bytes from the title do not create
/// distinct [`Shape`] entries for identical views.
fn normalize_placed_desc(unordered: bool, desc: &[u32; 16]) -> [u32; 16] {
    let mut out = [0u32; 16];
    let used = if unordered {
        match desc[1] {
            1 => 9,  // Buffer (words 0..9; word 9 is tail padding)
            2 => 3,  // Texture1D
            3 => 5,  // Texture1DArray
            4 => 4,  // Texture2D
            5 => 6,  // Texture2DArray
            8 => 5,  // Texture3D
            _ => 10, // Unknown dimension: keep all 10 view words
        }
    } else {
        match desc[1] {
            1 => 9,  // Buffer (word 3 padding, words 4..9 fields, word 9 tail padding)
            2 => 7,  // Texture1D
            3 => 9,  // Texture1DArray
            4 => 8,  // Texture2D
            5 => 10, // Texture2DArray
            6 => 4,  // Texture2DMS
            7 => 6,  // Texture2DMSArray
            8 => 7,  // Texture3D
            9 => 7,  // TextureCube
            10 => 9, // TextureCubeArray
            11 => 6, // RaytracingAccelerationStructure
            _ => 10, // Unknown dimension: keep all 10 view words
        }
    };
    out[..used].copy_from_slice(&desc[..used]);
    if !unordered {
        // Alignment padding between Shader4ComponentMapping (offset 8) and the 8-byte-aligned union (offset 16).
        out[3] = 0;
    }
    out[10] = desc[10];
    out[11] = desc[11];
    // Words 12..16 are console-only trailing fields never read by the host layer.
    out
}

/// A placed view's shape and its address.
fn shape_of(unordered: bool, resource: &[u32; 14], desc: &[u32; 16]) -> (Shape, u64) {
    let mut rest = [0u32; 14];
    rest[..10].copy_from_slice(&desc[..10]);
    rest[10..].copy_from_slice(&desc[12..]);
    (
        (unordered, *resource, rest),
        u64::from(desc[10]) | u64::from(desc[11]) << 32,
    )
}

/// The record words that name the view of placed memory at `address` with
/// shape number `shape`.
fn placed_words(shape: u32, address: u64) -> [u32; 2] {
    kind_words(PLACED, u64::from(shape) << PLACED_ADDRESS_BITS | address)
}

/// The view of placed memory [`placed_words`] named, or of a mip handle
/// [`mip_words`] named.
fn placed_of(i: u32, generation: u32) -> Option<View> {
    let payload = payload(i, generation);
    let bits = payload & ((1 << PLACED_ADDRESS_BITS) - 1);
    if setnames::is_name(generation, payload) {
        return setnames::view(bits);
    }
    let address = if generation >> KIND_SHIFT == MIP { crate::mips::from_record(bits) } else { bits };
    let &(unordered, resource, rest) = shape_at((payload >> PLACED_ADDRESS_BITS) as usize)?;
    let mut desc = [0u32; 16];
    desc[..10].copy_from_slice(&rest[..10]);
    (desc[10], desc[11]) = (address as u32, (address >> 32) as u32);
    desc[12..].copy_from_slice(&rest[10..]);
    Some(View::Placed(unordered, resource, desc))
}

/// The record words that name the view of the mip handle `handle` with
/// shape number `shape`: the handle's [`crate::mips::RECORD_BITS`] bits
/// where a placed view has its address.
fn mip_words(shape: u32, handle: u64) -> [u32; 2] {
    const _: () = assert!(crate::mips::RECORD_BITS == PLACED_ADDRESS_BITS);
    kind_words(MIP, u64::from(shape) << PLACED_ADDRESS_BITS | crate::mips::to_record(handle))
}

impl Views {
    /// The number of `shape`, a new one if it is not there yet; `None` when
    /// the shapes are full (the view is then a table entry).
    fn shape(&mut self, shape: Shape, h: u64) -> Option<u32> {
        // (Another thread may have numbered it since the caller looked.)
        let place = match shape_indexed(&shape, h) {
            Ok(n) => return Some(n),
            Err(place) => place,
        };
        let limit = if setnames::enabled() { setnames::FRAMED_SHAPE as usize } else { SHAPES };
        if self.shapes >= limit {
            return None;
        }
        let at = self.shapes;
        let page = SHAPE_PAGES[at / SHAPE_PAGE].get_or_init(|| (0..SHAPE_PAGE).map(|_| std::sync::OnceLock::new()).collect());
        let _ = page[at % SHAPE_PAGE].set(shape);
        self.shapes += 1;
        SHAPE_INDEX[place].store(shape_tag(h) | (at as u32 + 1), std::sync::atomic::Ordering::Release);
        Some(at as u32)
    }

    /// The record words of `view` as a table entry: its entry (a new or a
    /// freed one if the view is not there yet) and that entry's generation.
    fn entry(&mut self, view: View) -> [u32; 2] {
        self.entry_kept(view, ownerless_cap())
    }

    fn entry_kept(&mut self, view: View, cap: usize) -> [u32; 2] {
        let i = match self.index.get(&view) {
            Some(&i) => i,
            None => {
                let i = match self.free.pop() {
                    Some(i) => {
                        let gen_now = self.list[i as usize].1;
                        self.list[i as usize].0 = view.clone();
                        if let Some(pages) = self.mirror {
                            publish_view(pages, i, &view, gen_now);
                        }
                        i
                    }
                    None => {
                        let i = self.list.len() as u32;
                        self.list.push((view.clone(), 1));
                        if let Some(pages) = self.mirror {
                            publish_view(pages, i, &view, 1);
                        }
                        i
                    }
                };
                for r in view.resources().into_iter().filter(|&r| r != 0) {
                    self.by_resource.entry(r).or_default().push(i);
                }
                let ownerless = matches!(view, View::Constant(..) | View::Placed(..));
                self.index.insert(view, i);
                if ownerless {
                    self.ownerless.push_back((i, self.list[i as usize].1));
                    if self.ownerless.len() > cap
                        && let Some((old, generation)) = self.ownerless.pop_front()
                    {
                        self.free_ownerless(old, generation);
                    }
                }
                i
            }
        };
        [i, self.list[i as usize].1]
    }

    fn free_ownerless(&mut self, i: u32, generation: u32) {
        let (view, current) = &mut self.list[i as usize];
        if *current != generation || self.index.get(view) != Some(&i) {
            return;
        }
        self.index.remove(view);
        // The mirror is cleared before the generation moves: a lock-free
        // reader that sees the moved generation finds no slot at either.
        if let Some(pages) = self.mirror {
            unpublish_view(pages, i);
        }
        *current = ((generation + 1) & GENERATIONS).max(1);
        self.free.push(i);
        let mut ended = ENDED.lock().unwrap_or_else(|e| e.into_inner());
        if ended.len() == ENDED_LOG {
            ended.pop_front();
        }
        ended.push_back((ENDED_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1, i));
        stage::forgot(i, generation);
    }

    /// The title released `resource`: the entries naming it go stale, each
    /// unpublished from the mirror before its generation moves. `freed` is
    /// called under the table's lock for each entry freed, with the
    /// generation it had.
    fn forget_resource(&mut self, resource: usize, mut freed: impl FnMut(u32, u32)) {
        let Some(entries) = self.by_resource.remove(&resource) else {
            return;
        };
        for i in entries {
            let (view, generation) = self.list[i as usize].clone();
            // Entries freed through a view's other resource may hold another
            // view by now.
            if self.index.get(&view) != Some(&i) || !view.resources().contains(&resource) {
                continue;
            }
            self.index.remove(&view);
            if let Some(pages) = self.mirror {
                unpublish_view(pages, i);
            }
            // (Below the bits that say a record is no table entry.)
            self.list[i as usize].1 = ((generation + 1) & GENERATIONS).max(1);
            // The view's other resource (a counter) keeps a stale entry, which
            // `forget` of that resource skips.
            self.free.push(i);
            freed(i, generation);
        }
    }
}

/// The two words that name `view` in a record: the view itself where its
/// kind allows ([`Views`]), else its table entry.
fn words_for(mut view: View) -> [u32; 2] {
    match &mut view {
        View::Constant(address, size) => {
            if let Some(words) = constant_words(*address, *size) {
                #[cfg(feature = "diagnostics")]
                NAMED_WHOLE[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return words;
            }
        }
        View::Placed(unordered, resource, desc) => {
            *resource = crate::resource::placed_desc_key(resource);
            *desc = normalize_placed_desc(*unordered, desc);
            let (shape, address) = shape_of(*unordered, resource, desc);
            if crate::mips::is_handle(address)
                && let Some(shape) = shape_number(shape)
            {
                return mip_words(shape, address);
            }
            if address >> PLACED_ADDRESS_BITS == 0 {
                if !crate::mips::is_handle(address)
                    && resource[0] == 1
                    && setnames::enabled()
                {
                    let len = (u64::from(resource[4]) | u64::from(resource[5]) << 32).max(1);
                    let hash = shape_hash(&shape);
                    if shape_indexed(&shape, hash).is_err()
                        && crate::regions::in_graphics_heap(address as usize, address.saturating_add(len) as usize)
                        && !setnames::recurring(hash)
                        && let Some(name) = setnames::name(&view)
                    {
                        return placed_words(setnames::FRAMED_SHAPE, name);
                    }
                }
                if let Some(shape) = shape_number(shape) {
                    #[cfg(feature = "diagnostics")]
                    NAMED_WHOLE[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return placed_words(shape, address);
                }
            }
        }
        _ => {}
    }
    VIEWS.lock().unwrap_or_else(|e| e.into_inner()).entry(view)
}

/// For the memory line: the distinct views kept ([`Views`]), those of them
/// free for reuse, and the bytes the table and its index hold for them (an
/// estimate: an entry of the table, and one of the index with its share of
/// a tree node; the shapes, and the pages of their index); then the entries that are constant
/// buffer views and views of placed memory (those that did not fit a
/// record), the shapes of
/// placed views kept, and the views named whole in their records since the
/// start: constant buffer views, views of placed memory.
#[cfg(feature = "diagnostics")]
pub(crate) fn views_kept() -> [u64; 8] {
    use std::sync::atomic::Ordering::Relaxed;
    let views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
    let each = size_of::<(View, u32)>() as u64;
    let shape = size_of::<Shape>() as u64;
    let (mut constants, mut placed) = (0, 0);
    for (view, _) in &views.list {
        match view {
            View::Constant(..) => constants += 1,
            View::Placed(..) => placed += 1,
            _ => {}
        }
    }
    [
        views.list.len() as u64,
        views.free.len() as u64,
        views.list.capacity() as u64 * each
            + views.index.len() as u64 * each * 3 / 2
            + views.shapes.next_multiple_of(SHAPE_PAGE) as u64 * shape
            // (The index: a page for each shape until all its pages are touched.)
            + (views.shapes as u64 * 4096).min(SHAPES as u64 * 8),
        constants,
        placed,
        views.shapes as u64,
        NAMED_WHOLE[0].load(Relaxed),
        NAMED_WHOLE[1].load(Relaxed),
    ]
}

impl View {
    /// The resource objects the view names.
    fn resources(&self) -> [usize; 2] {
        match *self {
            View::Shader(r, _) => [r, 0],
            View::Unordered(r, counter, _) => [r, counter],
            _ => [0, 0],
        }
    }

    /// The texture object the view is of, if that texture has no host copy
    /// yet (`crate::resource::host_waits`): a slot written with such a
    /// view is left null until the texture is first used.
    fn waiting_texture(&self) -> Option<usize> {
        match *self {
            View::Shader(r, _) | View::Unordered(r, _, _)
                if crate::resource::host_waits(r as This) =>
            {
                Some(r)
            }
            _ => None,
        }
    }
}

/// Title slots (their handles) written with a view of a texture object
/// that had no host copy then, by texture. A title texture gets its host
/// copy on first use (`resource.rs` `Hosted`), and the title
/// writes each texture's views into its view heap when it creates the
/// texture: making those host slots would make every host copy at once.
/// They are made when the texture is: translated shaders index the heap
/// directly, so a slot is not always made again by the draw that reads it.
/// A texture the title fills gets its copy for them when it has both a
/// statement of the title's and a slot here, whichever comes second: at the
/// view's write if the statement stands (`host::HostHeap::mirror_by`), at
/// the statement if slots wait (`crate::texevents` `feed`). With no
/// statement its slots stay null, which read the zeros its copy would hold.
static WAITING: std::sync::Mutex<std::collections::BTreeMap<usize, Vec<u64>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Textures given their host copy since [`make_waiting`] last ran.
static MADE_LATE: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// Textures the title fills and has stated written whose view a slot made
/// inside a submission's drain was found to hold, with no host copy
/// ([`stated_late`]): the next submission makes their copies.
static STATED_LATE: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// A slot made inside a submission's drain holds a view of `resource`, a
/// texture the title fills and has stated written, which has no host copy.
/// Made there, the copy's fill (`crate::texevents` `object_made`) would be
/// sent with the next submission, behind the lists this one sends: the slot
/// waits ([`wait_for`]) and the next submission makes the copy, then the
/// slot, then sends the fill ([`make_waiting`], `Host::object_send`).
/// So does a slot whose write found no statement and whose texture was
/// stated written before the slot was waiting: that statement found no slot
/// (`host::HostHeap::mirror_by`).
pub(crate) fn stated_late(resource: usize) {
    STATED_LATE.lock().unwrap_or_else(|e| e.into_inner()).push(resource);
}

/// Whether slots wait for the host copy of texture `resource` ([`WAITING`]).
pub(crate) fn waits(resource: usize) -> bool {
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).get(&resource).is_some_and(|slots| !slots.is_empty())
}

/// Diagnostics, since the start: what the title's statements made.
/// Slots made at
/// the write of a shader view the title placed at an object's memory, and
/// those of them the host made no view for; host copies of textures the
/// title fills made at a view's write because the title had stated them
/// written, and such views found by a slot made inside a drain (left to
/// the next submission); host copies made at a statement because slots
/// waited for them.
#[cfg(feature = "diagnostics")]
pub(crate) static MAKINGS: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];
#[cfg(feature = "diagnostics")]
pub(crate) const PLACED_AT_WRITE: usize = 0;
#[cfg(feature = "diagnostics")]
pub(crate) const PLACED_AT_WRITE_NULL: usize = 1;
#[cfg(feature = "diagnostics")]
pub(crate) const COPY_AT_WRITE: usize = 2;
#[cfg(feature = "diagnostics")]
pub(crate) const COPY_LEFT_BY_DRAIN: usize = 3;
#[cfg(feature = "diagnostics")]
pub(crate) const COPY_AT_STATEMENT: usize = 4;

/// The report's line of [`MAKINGS`] (diagnostics builds).
#[cfg(feature = "diagnostics")]
pub(crate) fn makings_line() {
    let [placed, null, write, drain, statement] = MAKINGS.each_ref().map(|c| c.load(std::sync::atomic::Ordering::Relaxed));
    tracing::debug!(
        "texture views made at the title's statements since the start: {placed} slots made at the write of a view \
         placed at an object's memory ({null} of them null: the host made no view); host copies of textures the \
         title fills made because the title had stated them written: {write} at a view's write ({drain} more found \
         by a slot made inside a drain and left to the next submission), {statement} at the statement for slots \
         that waited"
    );
}

/// Title texture `resource` was given its host copy (called under that
/// texture's own lock: nothing else is locked here).
pub(crate) fn texture_made(resource: usize) {
    MADE_LATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(resource);
}

/// The slot at `handle` was written with a view of texture `resource`,
/// which has no host copy: it waits for one.
fn wait_for(resource: usize, handle: u64) {
    /// A texture with more slots waiting than this is in use for all we
    /// know (its views are being copied about): its host copy is made.
    const MOST: usize = 64;
    let many = {
        let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        let slots = waiting.entry(resource).or_default();
        if !slots.contains(&handle) {
            slots.push(handle);
        }
        slots.len() > MOST
    };
    if many {
        // Makes it, and notes it made.
        let _ = crate::resource::host_copy(resource as This);
    } else if !crate::resource::host_waits(resource as This) {
        // Made by another thread since the slot was looked at: that making
        // may have been taken by `make_waiting` before this slot was noted.
        texture_made(resource);
    }
}

/// Makes the host slots that waited for a texture's host copy, for the
/// textures made since the last call. Called before a submission runs, by
/// the thread that submits: a slot is read when a list runs.
pub(crate) fn make_waiting() {
    // The copies a drain left to this submission ([`stated_late`]), first:
    // each making notes its texture made, for the slots below.
    let stated = std::mem::take(&mut *STATED_LATE.lock().unwrap_or_else(|e| e.into_inner()));
    for resource in stated {
        crate::resource::host_copy_stated(resource as This);
    }
    let made = std::mem::take(&mut *MADE_LATE.lock().unwrap_or_else(|e| e.into_inner()));
    for resource in made {
        let handles = WAITING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&resource);
        for handle in handles.into_iter().flatten() {
            // Only if the slot still holds a view of that texture: the
            // title may have written it since (and a view of another
            // texture without a host copy must go on waiting).
            // (Looked up first: the handle is read only while its heap is
            // there.)
            let Some((heap, index)) = shader_slot(handle) else {
                continue;
            };
            let same = match view(handle) {
                Some(View::Shader(r, _) | View::Unordered(r, _, _)) => r == resource,
                _ => false,
            };
            if same && let Some(Some(host)) = heap.host.get() {
                host.mirror(index, handle, true);
            }
        }
    }
}

fn record(handle: u64, view: View) {
    if write_record(handle, view) {
        mirror(handle, host::By::Write);
    }
}

/// Writes `view`'s record at `handle` without making the host slot. False
/// for no slot.
fn write_record(handle: u64, view: View) -> bool {
    if handle == 0 {
        return false;
    }
    // A sampler's slot is 16 bytes; a view's 32, whose words past the
    // record carry nothing.
    let carried = (!matches!(view, View::Sampler(_) | View::ConsoleSampler(_))).then_some([0; 5]);
    let [i, generation] = words_for(view);
    write_words(handle, i, generation, carried);
    true
}

/// Writes the record words of view entry `i` of `generation` at `handle`
/// (not 0); in a view's slot (32 bytes) with the five words `carried`
/// after them ([`Record::carried`]).
fn write_words(handle: u64, i: u32, generation: u32, carried: Option<[u32; 5]>) {
    // A view made straight into a persistent table in a rewrite.
    crate::tablefill::will_write(handle, 1);
    write_words_in_table(handle, i, generation, carried);
}

/// The caller already took the persistent table's rewrite lock, before
/// any host slot lock. Keep the stripe guard around the actual store.
fn write_words_in_table(handle: u64, i: u32, generation: u32, carried: Option<[u32; 5]>) {
    let _writing = writing(handle);
    match carried {
        Some([a, b, c, d, e]) => {
            // SAFETY: the handle is a view's descriptor slot, 32 bytes.
            unsafe { (handle as *mut [u32; 8]).write_unaligned([VIEW_TAG, i, generation, a, b, c, d, e]) };
        }
        // SAFETY: the handle is a descriptor slot, at least 16 bytes.
        None => unsafe { (handle as *mut [u32; 3]).write_unaligned([VIEW_TAG, i, generation]) },
    }
    // Direct creation (including CBVs) and event writes bypass copy_simple.
    // Publish the persistent table's new epoch before releasing the stripe.
    crate::tablefill::written(handle, 1);
}

/// A slot's record is read by threads other than the one that writes it:
/// the title writes records on its threads (view creation, descriptor
/// copies) while recording threads make host slots from them at binds and
/// the submitting thread at its drain ([`read_record`]). A record is
/// several words, and a read that met a write half done would take the
/// index of one record with the generation of another: a lookup that
/// misses, or names another view.
///
/// So every write of a record the layer makes is counted in a stripe of
/// record addresses ([`writing`]): the low bits of the stripe's word count
/// the writes under way, the bits above ([`STRIPE_DONE`]) the writes done.
/// A reader reads the stripe's word, the record, and the word again, and
/// keeps what it read only if no write was under way and none finished
/// meanwhile; else it reads again. The reader pays two loads and takes no
/// lock; writers in a stripe count with no lock either, and the stripes
/// are a line of memory each, so writers of slots apart do not share one
/// (slots in a row lie in stripes in a row).
///
/// The title's own stores into records are not counted: the pool's push
/// of a freed slot (`crate::slotfree`) stores one word, the free list's
/// link, over the tag, and the transient tables' fill
/// (`descriptor_table_fill`) copies each record as one 32-byte store. A
/// reader reads a record's first 16 bytes, which hold the tag, index and
/// generation, as one aligned 16-byte load ([`read_words`]), which the
/// processors with AVX the title needs carry out whole; against those
/// stores it reads the record before or after, never a mix.
#[repr(align(128))]
struct Stripe(std::sync::atomic::AtomicU64);
// A 64-slot stride made unrelated descriptors 2 KiB apart contend on
// the same writer. Mix in the page of slots too, so equal offsets in
// different heaps do not systematically collide.
const STRIPES: usize = 4096;
static STRIPE: [Stripe; STRIPES] = [const { Stripe(std::sync::atomic::AtomicU64::new(0)) }; STRIPES];
// Low 16 bits count writers. Bit 16 asks the last writer to wake all
// parked readers. Higher bits advance on each completed write.
const STRIPE_PARKED: u64 = 1 << 16;
const STRIPE_WRITERS: u64 = STRIPE_PARKED - 1;
const STRIPE_DONE: u64 = STRIPE_PARKED << 1;

/// The stripe of the record at `handle`: by its 32-byte slot.
fn stripe(handle: u64) -> &'static std::sync::atomic::AtomicU64 {
    let slot = (handle >> 5) as usize;
    &STRIPE[(slot ^ (slot >> 12) ^ (slot >> 24)) % STRIPES].0
}

/// A write of the record at a handle under way ([`writing`]).
pub(crate) struct Writing(&'static std::sync::atomic::AtomicU64);

impl Drop for Writing {
    fn drop(&mut self) {
        // The record's words are stored before the write counts done.
        use std::sync::atomic::Ordering;
        let old = self.0.fetch_add(STRIPE_DONE - 1, Ordering::Release);
        if old & (STRIPE_PARKED | STRIPE_WRITERS) == (STRIPE_PARKED | 1) {
            self.0.fetch_and(!STRIPE_PARKED, Ordering::Release);
            crate::fence::wake_address(self.0.as_ptr().cast());
        }
    }
}

/// The layer is about to write the record at `handle` (its stores follow,
/// and end when the guard goes): readers of the stripe read again until it
/// is done ([`Stripe`]). Holds no lock; nothing is to be waited for while
/// a guard is held.
pub(crate) fn writing(handle: u64) -> Writing {
    use std::sync::atomic::{Ordering, fence};
    let stripe = stripe(handle);
    stripe.fetch_add(1, Ordering::Relaxed);
    // The count is seen before any of the record's words.
    fence(Ordering::Release);
    Writing(stripe)
}

// Usually the writer finishes in a handful of instructions. If it was
// descheduled, boosted translation threads spinning on its stripe can
// keep it off the CPU for an entire scheduling quantum. Register only
// against the exact state observed. A change before parking makes the
// address comparison fail. The outer loop validates the record again.
#[cold]
fn wait_for_writer(stripe: &std::sync::atomic::AtomicU64, observed: u64) {
    use std::sync::atomic::Ordering;
    let expected = observed | STRIPE_PARKED;
    if expected != observed
        && stripe.compare_exchange(observed, expected, Ordering::Relaxed, Ordering::Relaxed).is_err()
    {
        return;
    }
    // SAFETY: aligned live u64 values for the duration of the wait.
    unsafe {
        crate::fence::wait_on_address(stripe.as_ptr().cast(), std::ptr::from_ref(&expected).cast(), 8, 1);
    }
}

/// Spin iterations before yielding or parking in `WaitOnAddress` under burst
/// descriptor write contention: keeps fast cache-miss retries without burning
/// SMT sibling cores on <=16T CPUs when a writer is preempted.
const READ_RECORD_YIELD: u32 = 64;
const READ_RECORD_SPINS: u32 = 128;

/// The first `N` words of the record at `handle` (3: tag, index,
/// generation; 8: a view's whole record), never parts of two writes
/// ([`Stripe`]).
#[inline]
pub(crate) fn read_record<const N: usize>(handle: u64) -> [u32; N] {
    read_striped(handle, || read_words::<N>(handle))
}

/// Keep the guest's aligned load width separate from the retry protocol.
/// Tests can exercise the same protocol with concurrently updated Rust atomics.
#[inline]
fn read_striped<const N: usize>(handle: u64, mut read: impl FnMut() -> [u32; N]) -> [u32; N] {
    use std::sync::atomic::Ordering;
    let stripe = stripe(handle);
    #[cfg(feature = "diagnostics")]
    let mut again = false;
    let mut spins: u32 = 0;
    loop {
        let before = stripe.load(Ordering::Acquire);
        if before & STRIPE_WRITERS == 0 {
            let words = read();
            // Pair with writing's release fence before checking the stripe.
            // On x86-64 this acquire fence compiles to a compiler barrier.
            std::sync::atomic::fence(Ordering::Acquire);
            if stripe.load(Ordering::Relaxed) == before {
                #[cfg(feature = "diagnostics")]
                if again {
                    RECORDS[READS_RETRIED].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                return words;
            }
        } else if spins >= READ_RECORD_SPINS {
            wait_for_writer(stripe, before);
            spins = 0;
        }
        spins += 1;
        #[cfg(feature = "diagnostics")]
        {
            again = true;
        }
        if spins == READ_RECORD_YIELD {
            std::thread::yield_now();
        } else {
            std::hint::spin_loop();
        }
    }
}

/// The first `N` words at `handle`: at a 16-byte boundary (a slot of the
/// title's heaps) by 16-byte loads, each one access.
#[inline]
fn read_words<const N: usize>(handle: u64) -> [u32; N] {
    #[cfg(target_arch = "x86_64")]
    if handle & 15 == 0 {
        if N == 8 {
            // Fast path for full 32-byte view records (two aligned 16-byte loads,
            // no zero-init or chunk copy loop).
            let p = handle as *const core::arch::x86_64::__m128i;
            // SAFETY: 32-byte descriptor slot, 16-byte aligned; volatile ensures
            // each 16-byte half is loaded whole.
            let pair = unsafe { [p.read_volatile(), p.add(1).read_volatile()] };
            let mut out = [0u32; N];
            // SAFETY: `N == 8`, so `out` is 32 bytes matching `[__m128i; 2]`.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    (&raw const pair).cast::<u32>(),
                    out.as_mut_ptr(),
                    8,
                );
            }
            return out;
        }
        let mut words = [0; N];
        for (k, part) in words.chunks_mut(4).enumerate() {
            // SAFETY: inside the slot (16 bytes at least, 32 for a view's
            // whole record), aligned; volatile, so one load of the 16 bytes.
            let four: [u32; 4] = unsafe {
                std::mem::transmute(((handle + 16 * k as u64) as *const core::arch::x86_64::__m128i).read_volatile())
            };
            part.copy_from_slice(&four[..part.len()]);
        }
        return words;
    }
    // SAFETY: the handle is a descriptor slot the title passes back.
    unsafe { (handle as *const [u32; N]).read_unaligned() }
}

/// Diagnostics, per frame: record reads that read again for a write of the
/// layer's under way in their stripe ([`read_record`]); records of texture
/// events written ([`event_record`]), and of them those that waited for a
/// making of their slot; ends of a linger refused at the null because the
/// slot was held, shown or made again since (`host::HostHeap::unmake_shown`);
/// slots made again whatever their record ([`remake`]), and of them those
/// kept on what they showed (`host::HostHeap::remake`).
#[cfg(feature = "diagnostics")]
pub(crate) static RECORDS: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];
#[cfg(feature = "diagnostics")]
pub(crate) const READS_RETRIED: usize = 0;
#[cfg(feature = "diagnostics")]
pub(crate) const EVENT_WRITES: usize = 1;
#[cfg(feature = "diagnostics")]
pub(crate) const EVENT_WRITES_WAITED: usize = 2;
#[cfg(feature = "diagnostics")]
pub(crate) const LINGER_REFUSED: usize = 3;
#[cfg(feature = "diagnostics")]
pub(crate) const REMADE: usize = 4;
#[cfg(feature = "diagnostics")]
pub(crate) const REMADE_KEPT: usize = 5;

/// The report's line of [`RECORDS`] (diagnostics builds).
#[cfg(feature = "diagnostics")]
pub(crate) fn records_line(frames: f64) {
    let [retried, events, waited, refused, remade, kept] =
        RECORDS.each_ref().map(|c| c.swap(0, std::sync::atomic::Ordering::Relaxed) as f64 / frames);
    tracing::debug!(
        "  view records per frame: {retried:.2} reads read again for a write under way; {events:.1} written by \
         texture events, {waited:.2} of them after a making of their slot; {refused:.2} ends of a linger refused at \
         the null (the slot held, shown or made again since); {remade:.1} slots made again whatever their record, \
         {kept:.2} of them kept on what they showed"
    );
}

/// Table entries whose view a release ended ([`forget`]): the last
/// [`ENDED_LOG`] of them as (count after it, entry), and in [`ENDED_COUNT`]
/// how many there were. For what keeps, from one frame to the next, what a
/// slot's view reads without a draw naming the slot (`crate::draw`'s pass
/// over the buffer views shaders pick by index): it hears of a release
/// here. A table's entry hears of it at once (`stage::forgot`).
static ENDED: std::sync::Mutex<std::collections::VecDeque<(u64, u32)>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
static ENDED_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Entries [`ENDED`] keeps: after more releases than this between two asks,
/// the asker is told that it does not have them all.
const ENDED_LOG: usize = STREAM_HISTORY;

// A zoom can replace tens of thousands of views in one frame. If either
// history overflows, the next draw has to revisit the entire heap. Grow
// only as entries arrive, up to 10 MiB combined (larpcity/larp#4910).
const STREAM_HISTORY: usize = 1 << 18;

/// Both logs assign consecutive numbers under their write lock. Index
/// the requested window directly, even when later changes have arrived.
/// None preserves the full-scan fallback if any requested entry is lost.
fn history_window(first: u64, len: usize, after: u64, upto: u64) -> Option<std::ops::Range<usize>> {
    if upto <= after {
        return Some(0..0);
    }
    let start = usize::try_from((after + 1).checked_sub(first)?).ok()?;
    let end = usize::try_from(upto.checked_sub(first)?).ok()?.checked_add(1)?;
    (end <= len).then_some(start..end)
}

#[test]
fn streaming_history_retains_bursts_and_detects_gaps() {
    let burst = 48_000;
    assert_eq!(history_window(1, STREAM_HISTORY, 0, burst), Some(0..48_000));
    assert_eq!(history_window(101, STREAM_HISTORY, 100, 104), Some(0..4));
    assert_eq!(history_window(101, STREAM_HISTORY, 99, 104), None);
    assert_eq!(history_window(101, 3, 100, 104), None);
    assert_eq!(history_window(101, 3, 100, 103), Some(0..3));
    assert_eq!(history_window(101, 3, 103, 103), Some(0..0));
    assert_eq!(history_window(u64::MAX, 1, u64::MAX - 1, u64::MAX), Some(0..1));
}

/// How many table entries releases have ended so far. A record read after
/// this count names a view a later release ends only with a later count.
pub(crate) fn ended_count() -> u64 {
    ENDED_COUNT.load(std::sync::atomic::Ordering::SeqCst)
}

/// The table entries whose views releases ended with counts in
/// `(after, upto]`; `None` if the log no longer has them all.
pub(crate) fn ended_in(after: u64, upto: u64) -> Option<Vec<u32>> {
    if upto <= after {
        return Some(Vec::new());
    }
    let log = ENDED.lock().unwrap_or_else(|e| e.into_inner());
    let range = history_window(log.front()?.0, log.len(), after, upto)?;
    Some(log.range(range).rev().map(|e| e.1).collect())
}

/// The table entry the record at `handle` names, if it names one: a view of
/// a resource object, which that resource's release ends ([`forget`]). A
/// view its record holds whole is of no resource object.
pub(crate) fn entry_at(handle: u64) -> Option<u32> {
    if handle == 0 {
        return None;
    }
    let [tag, i, generation] = read_record::<3>(handle);
    (tag == VIEW_TAG && generation >> KIND_SHIFT == 0).then_some(i)
}

/// The exact object views about to expire in `forget`. A counter's index
/// can outlive its view and already name an unrelated resource. Only the
/// primary resource owns the copy shown by the descriptor.
pub(crate) fn pool_view_keys(resource: usize) -> Vec<u64> {
    VIEWS.lock().unwrap_or_else(|e| e.into_inner()).pool_view_keys(resource)
}

impl Views {
    fn pool_view_keys(&self, resource: usize) -> Vec<u64> {
        self.by_resource
            .get(&resource)
            .into_iter()
            .flatten()
            .filter_map(|&i| {
                let (view, generation) = &self.list[i as usize];
                (view.resources()[0] == resource && self.index.get(view) == Some(&i))
                    .then_some(u64::from(*generation) << 32 | u64::from(i))
            })
            .collect()
    }
}

/// The title released `resource`: the views naming it go stale.
pub(crate) fn forget(resource: usize) {
    WAITING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&resource);
    let mut views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
    let mut ended = None;
    views.forget_resource(resource, |i, generation| {
        // Under the views' lock, after the generation is changed: a record read
        // after a count names no view this release ended at or before it.
        let ended = ended.get_or_insert_with(|| ENDED.lock().unwrap_or_else(|e| e.into_inner()));
        if ended.len() == ENDED_LOG {
            ended.pop_front();
        }
        // (The count is given under the log's lock: the log's are in order.)
        ended.push_back((ENDED_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1, i));
        // Under the lock: a staged view made of the entry after this asks
        // for its generation and finds the new one.
        stage::forgot(i, generation);
    });
}

/// The view the record words `i` and `generation` name: the one they hold
/// whole, or the view of entry `i` if `generation` is still its own.
fn view_at(i: u32, generation: u32) -> Option<View> {
    match generation >> KIND_SHIFT {
        0 => {
            if generation == 0 {
                return None;
            }
            let idx = i as usize;
            if idx / VIEW_PAGE < VIEW_MAX_PAGES {
                return view_at_pages(&VIEW_PAGES, i, generation);
            }
            let views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
            let (view, current) = views.list.get(idx)?;
            (*current == generation).then(|| view.clone())
        }
        CONSTANT => Some(constant_of(i, generation)),
        PLACED | MIP => placed_of(i, generation),
        _ => None,
    }
}

/// Diagnostics: what the record at a handle names ([`named`]).
#[cfg(feature = "diagnostics")]
pub(crate) enum Named {
    /// The handle is no slot of a shader-visible view heap.
    Outside,
    /// No record of ours: the record's first word (0 from the title's free
    /// of the slot until its pool has it back, `crate::slotfree`).
    None(u32),
    /// A record of a view that has ended (its resource was released).
    Ended,
    View(View),
}

/// Diagnostics: what the record at `handle` names, for a reader of slot
/// numbers the title wrote into data (`crate::tableslots`).
#[cfg(feature = "diagnostics")]
pub(crate) fn named(handle: u64) -> Named {
    if !shader_slot(handle).is_some_and(|(heap, _)| !heap.samplers()) {
        return Named::Outside;
    }
    let [tag, i, generation] = read_record::<3>(handle);
    if tag != VIEW_TAG {
        return Named::None(tag);
    }
    view_at(i, generation).map_or(Named::Ended, Named::View)
}

/// The view recorded at `handle`, if one is (and its resource is alive).
pub(crate) fn view(handle: u64) -> Option<View> {
    if handle == 0 {
        return None;
    }
    let [tag, i, generation] = read_record::<3>(handle);
    if tag != VIEW_TAG {
        return None;
    }
    view_at(i, generation)
}

/// The address in the record words `i` and `generation`, if they name a
/// view of placed memory whole ([`placed_words`]).
pub(crate) fn placed_address(i: u32, generation: u32) -> Option<u64> {
    if generation >> KIND_SHIFT != PLACED {
        return None;
    }
    let bits = payload(i, generation);
    let address = bits & ((1 << PLACED_ADDRESS_BITS) - 1);
    if setnames::is_name(generation, bits) {
        setnames::view(address).and_then(|view| match view {
            View::Placed(_, _, desc) => Some(u64::from(desc[10]) | u64::from(desc[11]) << 32),
            _ => None,
        })
    } else {
        Some(address)
    }
}

/// A view's record as [`write_words`] wrote it into its 32-byte slot: the
/// words `i` and `generation`, and the five after them. Those carry the
/// staging slot of the host view of a view of per-frame memory, made when
/// the title made the view, or the address and length of the bytes of the
/// fed heap such a view reads (no host view made), or the entry of a shader
/// view of a placed texture or a mip handle (`stage::carry`), for a bind to
/// name without a lookup; zero for any other view. The title's table fill copies a slot's
/// 32 bytes whole (`descriptor_table_fill`) and its device calls copy slots
/// whole ([`copy_simple`]); bytes 12 to 32 are the layer's alone.
#[derive(Clone, Copy)]
pub(crate) struct Record {
    pub(crate) i: u32,
    pub(crate) generation: u32,
    pub(crate) carried: [u32; 5],
}

/// The record at `handle` (a slot of a view heap), if it names a view that
/// is no constant buffer view (those name host memory of the draw's own):
/// what a staged view is found by (`stage`).
#[cfg(feature = "diagnostics")]
pub(crate) fn staged_record(handle: u64) -> Option<Record> {
    // (The handle is a view's descriptor slot the title passes back, 32
    // bytes.)
    let [tag, i, generation, a, b, c, d, e] = read_record::<8>(handle);
    (tag == VIEW_TAG && generation >> KIND_SHIFT != CONSTANT).then_some(Record { i, generation, carried: [a, b, c, d, e] })
}

/// Decoded 32-byte slot record from pre-read `[u64; 4]` words, covering both
/// staged records and inline constant buffer views without re-reading the slot.
#[derive(Clone, Copy)]
pub(crate) enum DecodedRecord {
    Staged(Record),
    Constant(u64, u32),
}

/// Takes a coherent snapshot of the view slot for table comparison and decoding.
#[inline]
pub(crate) fn record_words(handle: u64) -> [u64; 4] {
    // SAFETY: Both arrays have the same size and every bit pattern is valid.
    unsafe { std::mem::transmute(read_record::<8>(handle)) }
}

/// Decodes a valid view slot record from 4 pre-read `u64` words.
#[inline]
pub(crate) fn record_from_words(words: [u64; 4]) -> Option<DecodedRecord> {
    // SAFETY: `[u64; 4]` is 32 bytes, matching eight `u32` words.
    let [tag, i, generation, a, b, c, d, e]: [u32; 8] = unsafe { std::mem::transmute(words) };
    if tag != VIEW_TAG {
        return None;
    }
    if generation >> KIND_SHIFT == CONSTANT {
        let payload = payload(i, generation);
        let code = (payload >> CONSTANT_ADDRESS_BITS) as u32;
        let size = if code >> 14 == 0 { code } else { (code & 0x3fff) << 8 };
        return Some(DecodedRecord::Constant(payload & ((1 << CONSTANT_ADDRESS_BITS) - 1), size));
    }
    Some(DecodedRecord::Staged(Record { i, generation, carried: [a, b, c, d, e] }))
}

/// Resolves the [`View`] of a non-constant [`Record`] (`i`, `generation`) without re-reading memory.
pub(crate) fn view_of_record(r: &Record) -> Option<View> {
    view_at(r.i, r.generation)
}

/// A description of `N` words, if the title passes one.
fn words<const N: usize>(desc: *const [u32; N]) -> Option<[u32; N]> {
    // SAFETY: the title passes a description or null.
    (!desc.is_null()).then(|| unsafe { desc.read_unaligned() })
}

/// Device method.
pub(crate) extern "system" fn create_cbv(_: This, desc: *const [u32; 4], handle: u64) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    if let Some([lo, hi, size, _]) = words(desc) {
        let address = u64::from(lo) | u64::from(hi) << 32;
        record(handle, View::Constant(address, size));
    }
}

/// Device method.
pub(crate) extern "system" fn create_srv(
    _: This,
    resource: This,
    desc: *const [u32; 10],
    handle: u64,
) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    record(handle, View::Shader(resource as usize, words(desc)));
}

/// Device method.
pub(crate) extern "system" fn create_uav(
    _: This,
    resource: This,
    counter: This,
    desc: *const [u32; 10],
    handle: u64,
) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    let view = View::Unordered(resource as usize, counter as usize, words(desc));
    record(handle, view);
}

/// Device methods 0x230 and 0x238: shader resource and unordered access
/// views of memory the title placed itself, `(resource desc, view desc,
/// handle)`.
pub(crate) extern "system" fn create_placed_srv(
    _: This,
    resource: *const [u32; 14],
    desc: *const [u32; 16],
    handle: u64,
) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    if let (Some(resource), Some(desc)) = (words(resource), words(desc)) {
        // A mip handle where the address was: the view of the handle's
        // texture (`crate::mips`; the title's view writers call it directly).
        if crate::mips::is_handle(u64::from(desc[10]) | u64::from(desc[11]) << 32) {
            crate::mips::view_of(&resource, &desc, handle, true);
            return;
        }
        let view = View::Placed(false, resource, normalize_placed_desc(false, &desc));
        // A texture of `crate::texevents`: its levels go up now, and the
        // slot is made after their copy, at the next submission.
        if crate::texevents::takes(&view) {
            crate::texevents::placed(&view);
            if handle != 0 {
                event_record(handle, view);
            }
            return;
        }
        crate::texevents::left(&view);
        placed_record(handle, view);
    }
}

/// The record of `view`, a view of a mip handle (`crate::mips`), written at
/// the title slot `handle`, as a texture event's ([`event_record`]).
pub(crate) fn write_mip_view(handle: u64, view: View) {
    event_record(handle, view);
}

/// The record of a texture event's `view` (a placed texture of
/// `crate::texevents`, [`create_placed_srv`], or a view of a mip handle,
/// [`write_mip_view`]) written at the title slot `handle`, its slot made at
/// the next drain after the texture's copies.
///
/// The record is the slot's own (`crate::texevents::slot_writing`): a
/// making judges a record of the registry by whether it is the slot's own
/// or copied into it (`crate::texevents::hold`), and so the record it reads
/// and the slot's own record it compares with must be of one time. Every
/// making holds its host heap's lock over the slot's records
/// (`host::HostHeap::mirror_by`) from its read of the record to the end of
/// its judgement; the record and its note as the slot's own are written
/// under that lock ([`apart_from_makings`]), so a making reads both before
/// the write or both after it.
fn event_record(handle: u64, view: View) {
    let host = view.clone();
    let [i, generation] = words_for(view);
    let carried = stage::carry(&host, i, generation);
    #[cfg(feature = "diagnostics")]
    RECORDS[EVENT_WRITES].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // A persistent table's lock, if this is one's slot in a rewrite, before
    // the host heap's lock below, not under it.
    crate::tablefill::will_write(handle, 1);
    apart_from_makings(handle, || {
        crate::texevents::slot_writing(handle, u64::from(generation) << 32 | u64::from(i));
        write_words_in_table(handle, i, generation, Some(carried));
    });
    crate::texevents::slot_written(handle);
}

/// Runs `f`, a write at `handle`, while no making of the slot's host slot
/// runs: under its host heap's lock over the slots' records
/// (`host::HostHeap::apart`), or, before the host heap is made, under the
/// lock its making replays the slots written by then under ([`Heap::host`]).
/// `f` may take the texture registry's lock (after those, as every making
/// does) and no lock of this module's.
fn apart_from_makings<R>(handle: u64, f: impl FnOnce() -> R) -> R {
    let Some((heap, index)) = shader_slot(handle) else {
        return f();
    };
    if let Some(host) = heap.host.get() {
        return match host {
            Some(host) => host.apart(index, f),
            None => f(),
        };
    }
    let pending = heap.pending.lock().unwrap_or_else(|e| e.into_inner());
    match heap.host.get() {
        Some(Some(host)) => {
            drop(pending);
            host.apart(index, f)
        }
        _ => f(),
    }
}

pub(crate) extern "system" fn create_placed_uav(
    _: This,
    resource: *const [u32; 14],
    desc: *const [u32; 16],
    handle: u64,
) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    if let (Some(resource), Some(desc)) = (words(resource), words(desc)) {
        placed_record(handle, View::Placed(true, resource, normalize_placed_desc(true, &desc)));
    }
}

/// [`record`] of a view of placed memory: a view of per-frame memory has
/// its host view made now, by the calling thread, and its record carries
/// the slot, or it reads bytes of the fed heap and its record carries their
/// place ([`Record::carried`], `stage::carry`).
fn placed_record(handle: u64, view: View) {
    if handle == 0 {
        return;
    }
    let host = view.clone();
    let [i, generation] = words_for(view);
    let carried = stage::carry(&host, i, generation);
    write_words(handle, i, generation, Some(carried));
    // With the padding normalized ([`normalize_placed_desc`]) a view of a
    // texture placed where one of the same shape was gets the record that
    // view had, so `mirror` would skip the slot (`prev_made == key`) and keep
    // the old texture's copy, which the old texture's release then nulls
    // (`unmake_shown` -> black textures). Always remake on placed create,
    // queuing into `pending` if the shader-visible heap is not yet materialized.
    remake(handle, host::By::Write);
}

/// Device method.
pub(crate) extern "system" fn create_sampler(_: This, desc: *const [u32; 13], handle: u64) {
    if let Some(desc) = words(desc) {
        record(handle, View::Sampler(desc));
    }
}

/// Device method 0x1e8.
pub(crate) extern "system" fn create_sampler_x(_: This, desc: *const [u32; 27], handle: u64) {
    if let Some(desc) = words(desc) {
        record(handle, View::ConsoleSampler(desc));
    }
}

/// Device method: `count` descriptors of `kind` from `src` to `dst`.
pub(crate) extern "system" fn copy_simple(_: This, count: u32, dst: u64, src: u64, kind: u32) {
    let _zone = larp_tracy::zone_fine!("views: the title copies views");
    let step = u64::from(increment(kind).unwrap_or(0));
    let len = u64::from(count) * step;
    if dst != 0 && src != 0 {
        // Slot by slot, each write counted in its stripe ([`writing`]); from
        // the last slot back where the destination overlaps the source past
        // its start, as a copy of the whole range would.
        let back = dst > src && dst < src + len;
        // Before the first slot changes (`crate::list::thin`).
        if kind == VIEWS_KIND {
            crate::tablefill::will_write(dst, len);
        }
        for k in 0..u64::from(count) {
            let at = (if back { u64::from(count) - 1 - k } else { k }) * step;
            let _writing = writing(dst + at);
            // SAFETY: both ranges are descriptor slots the title owns.
            unsafe { std::ptr::copy((src + at) as *const u8, (dst + at) as *mut u8, step as usize) };
        }
        for i in 0..u64::from(count) {
            mirror(dst + i * step, host::By::Write);
        }
        // Advance every persistent table overlapped by the copy.
        if kind == VIEWS_KIND {
            crate::tablefill::written(dst, len);
        }
    }
}

/// Device method: ranges of descriptors (start and count each) gathered
/// from the sources and scattered to the destinations, in order.
#[allow(clippy::too_many_arguments)] // the method's own arguments
pub(crate) extern "system" fn copy(
    _: This,
    dst_ranges: u32,
    dst_starts: *const u64,
    dst_sizes: *const u32,
    src_ranges: u32,
    src_starts: *const u64,
    src_sizes: *const u32,
    kind: u32,
) {
    let _zone = larp_tracy::zone_fine!("views: the title copies views");
    let Some(step) = increment(kind) else {
        return;
    };
    // Each range as (start, count); a null size array means one descriptor
    // per range.
    let ranges = |n: u32, starts: *const u64, sizes: *const u32| -> Vec<(u64, u32)> {
        (0..n as usize)
            .map(|i| {
                // SAFETY: the title passes `n` starts and sizes (or null sizes).
                unsafe {
                    (
                        *starts.add(i),
                        if sizes.is_null() { 1 } else { *sizes.add(i) },
                    )
                }
            })
            .collect()
    };
    if dst_starts.is_null() || src_starts.is_null() {
        return;
    }
    let src = ranges(src_ranges, src_starts, src_sizes);
    let mut dst = ranges(dst_ranges, dst_starts, dst_sizes).into_iter();
    let (mut to, mut room) = dst.next().unwrap_or((0, 0));
    for (mut from, mut left) in src {
        while left > 0 {
            while room == 0 {
                let Some(next) = dst.next() else { return };
                (to, room) = next;
            }
            let n = left.min(room);
            copy_simple(std::ptr::null(), n, to, from, kind);
            let bytes = u64::from(n) * u64::from(step);
            (to, from, room, left) = (to + bytes, from + bytes, room - n, left - n);
        }
    }
}

/// The view recorded at `handle`, if one is.
pub(crate) fn rtv_record(handle: u64) -> Option<RtvRecord> {
    tagged_record(handle, RTV_TAG)
}

/// The depth view recorded at `handle`, if one is.
pub(crate) fn dsv_record(handle: u64) -> Option<RtvRecord> {
    tagged_record(handle, DSV_TAG)
}

fn tagged_record(handle: u64, tag: u32) -> Option<RtvRecord> {
    if handle == 0 {
        return None;
    }
    // SAFETY: the handle is a descriptor slot the title passes back.
    let record = unsafe { (handle as *const RtvRecord).read_unaligned() };
    (record.tag == tag).then_some(record)
}

/// Device method.
pub(crate) extern "system" fn create_heap(
    _: This,
    desc_ptr: *const HeapDesc,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(&desc) = (unsafe { desc_ptr.as_ref() }) else {
        return E_INVALIDARG;
    };
    let Some(size) = increment(desc.kind).map(|i| u64::from(i) * u64::from(desc.count.max(1)))
    else {
        return E_INVALIDARG;
    };
    // SAFETY: read only as a hint: a title that passes the plain
    // description has its own stack or data after it.
    let placement = unsafe { desc_ptr.add(1).cast::<Placement>().read_unaligned() };
    // shortcut: a placement is recognised by its size matching the count,
    // since the plain and extended descriptions share the slot and the
    // interface version; find the flag that tells them apart if a title
    // trips over this.
    let placed = placement.address != 0 && placement.size == size;
    tracing::debug!(?desc, placed, "descriptor heap: created");
    let (start, memory) = if placed {
        (placement.address, None)
    } else {
        match Memory::zeroed(size, 64) {
            Ok(memory) => (memory.address(), Some(memory)),
            Err(hr) => return hr,
        }
    };
    let visible = desc.shader_visible();
    let heap = Box::new(Heap {
        object: Object::new(&FUNCTIONS),
        desc,
        start,
        memory,
        host: std::sync::OnceLock::new(),
        pending: Default::default(),
    });
    if visible {
        let at = std::ptr::from_ref::<Heap>(&heap) as usize;
        SHADER_HEAPS.change(|heaps| heaps.push((start, start + size, at)));
    }
    object::hand_out(DESCRIPTOR_HEAP, heap, iid, &HEAP_IIDS, out)
}

extern "system" fn query(this: This, iid: *const Iid, out: *mut This) -> HRESULT {
    let found = object::is(iid, &HEAP_IIDS).then_some(this);
    object::answer(DESCRIPTOR_HEAP, iid, found, out)
}
extern "system" fn release(this: This) -> u32 {
    object::release_boxed::<Heap>(this)
}
extern "system" fn desc(this: This, out: *mut HeapDesc) {
    if !out.is_null() {
        // SAFETY: checked non-null; the title passes room for a description.
        unsafe { out.write(heap(this).desc) };
    }
}
/// The same address for the CPU and the GPU start.
extern "system" fn start(this: This) -> u64 {
    heap(this).start
}

/// IUnknown 3, object 4, device child 1, heap 3.
static FUNCTIONS: Table<24> = {
    let mut f = object::d3d12_object(object::missing_table::<DESCRIPTOR_HEAP, 24>());
    f[0] = query as *const ();
    f[2] = release as *const ();
    f[7] = object::parent_device as *const (); // 0x38
    f[8] = desc as *const (); // 0x40
    f[9] = start as *const (); // 0x48 CPU
    f[10] = start as *const (); // 0x50 GPU
    Table(f)
};

#[cfg(test)]
mod shader_heap_tests {
    use super::*;

    #[test]
    fn only_shader_visible_views_and_samplers_enter_the_registry() {
        for kind in 0..4 {
            for flags in [0, 2, SHADER_VISIBLE, SHADER_VISIBLE | 2] {
                let desc = HeapDesc {
                    kind,
                    count: 1,
                    flags,
                    nodes: 0,
                };
                assert_eq!(desc.shader_visible(), kind < 2 && flags & 1 != 0);
            }
        }
    }

    #[test]
    fn refresh_reuses_storage_and_preserves_first_match_and_bounds() {
        let heaps = ShaderHeaps::default();
        let mut snapshot = HeapSnapshot::default();
        assert_eq!(heaps.find(32, &mut snapshot), None);
        heaps.change(|ranges| ranges.extend([(32, 96, 1), (64, 128, 2)]));
        assert_eq!(heaps.find(31, &mut snapshot), None);
        assert_eq!(heaps.find(32, &mut snapshot), Some(1));
        assert_eq!(heaps.find(95, &mut snapshot), Some(1));
        assert_eq!(heaps.find(96, &mut snapshot), Some(2));
        assert_eq!(heaps.find(128, &mut snapshot), None);

        let storage = snapshot.ranges.as_ptr();
        std::thread::scope(|s| {
            s.spawn(|| heaps.change(|ranges| ranges.retain(|&(_, _, at)| at != 1)));
        });
        assert_eq!(heaps.find(32, &mut snapshot), None);
        assert_eq!(heaps.find(64, &mut snapshot), Some(2));
        heaps.change(|ranges| ranges.clear());
        assert_eq!(heaps.find(64, &mut snapshot), None);
        heaps.change(|ranges| ranges.push((32, 96, 3)));
        assert_eq!(heaps.find(64, &mut snapshot), Some(3));
        assert_eq!(snapshot.ranges.as_ptr(), storage);
    }

    #[test]
    fn saturated_generation_never_reuses_a_stale_address() {
        let mut heaps = ShaderHeaps::default();
        *heaps.generation.get_mut() = u64::MAX - 1;
        let mut snapshot = HeapSnapshot::default();
        heaps.change(|ranges| ranges.push((0, 32, 1)));
        assert_eq!(heaps.find(0, &mut snapshot), Some(1));
        heaps.change(|ranges| ranges[0].2 = 2);
        assert_eq!(heaps.find(0, &mut HeapSnapshot::default()), Some(2));
        assert_eq!(heaps.find(0, &mut snapshot), Some(2));
        heaps.change(|ranges| ranges.clear());
        assert_eq!(heaps.find(0, &mut snapshot), None);
    }
}

#[cfg(test)]
mod placed_view_tests {
    use super::*;

    #[test]
    fn heap_offsets_and_old_two_kib_aliases_use_independent_stripes() {
        let base = 0x1234_0000;
        for step in [32, 2048, 4096, 131072, 1048576] {
            assert!(!std::ptr::eq(stripe(base), stripe(base + step)));
        }
        assert!(std::ptr::eq(stripe(base), stripe(base + 16)));
    }

    #[test]
    fn descriptor_readers_wait_for_the_last_writer_and_resume_together() {
        use std::sync::atomic::Ordering;
        use std::time::{Duration, Instant};
        let slot = [VIEW_TAG, 17, 23, 1, 2, 3, 4, 5];
        let handle = slot.as_ptr() as u64;
        let a = writing(handle);
        let b = writing(handle);
        std::thread::scope(|scope| {
            let readers: Vec<_> = (0..6)
                .map(|_| scope.spawn(move || read_record::<8>(handle)))
                .collect();
            let until = Instant::now() + Duration::from_secs(5);
            let word = stripe(handle);
            while word.load(Ordering::Acquire) & STRIPE_PARKED == 0 && Instant::now() < until {
                std::thread::yield_now();
            }
            let parked = word.load(Ordering::Acquire) & STRIPE_PARKED != 0;
            drop(a);
            let still_blocked = readers.iter().all(|r| !r.is_finished());
            drop(b);
            assert!(parked && still_blocked);
            for reader in readers {
                assert_eq!(reader.join().unwrap(), slot);
            }
        });
    }

    #[test]
    fn completion_before_registration_does_not_leave_a_waiter() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let word = AtomicU64::new(STRIPE_DONE);
        wait_for_writer(&word, 1);
        assert_eq!(word.load(Ordering::Acquire), STRIPE_DONE);
    }

    #[test]
    fn event_store_keeps_the_full_record_and_carried_entry() {
        let mut slot = [0u32; 8];
        let handle = slot.as_mut_ptr() as u64;
        write_words_in_table(handle, 17, 23, Some([1, 2, 3, 4, 5]));
        assert_eq!(read_record::<8>(handle), [VIEW_TAG, 17, 23, 1, 2, 3, 4, 5]);
        write_words_in_table(handle, 31, 41, None);
        assert_eq!(slot, [VIEW_TAG, 31, 41, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn normalization_keeps_address_and_buffer_fields() {
        let mut desc = [u32::MAX; 16];
        desc[1] = 1;
        let srv = normalize_placed_desc(false, &desc);
        assert_eq!(srv, [u32::MAX, 1, u32::MAX, 0, u32::MAX, u32::MAX, u32::MAX, u32::MAX,
                         u32::MAX, 0, u32::MAX, u32::MAX, 0, 0, 0, 0]);
        let uav = normalize_placed_desc(true, &desc);
        assert_eq!(uav[3], u32::MAX); // Part of FirstElement in a UAV.
        assert_eq!(uav[9..], [0, u32::MAX, u32::MAX, 0, 0, 0, 0]);
    }

    fn empty_views() -> Views {
        Views {
            list: Default::default(),
            index: Default::default(),
            by_resource: Default::default(),
            free: Default::default(),
            shapes: 0,
            ownerless: Default::default(),
            mirror: None,
        }
    }

    #[test]
    fn view_slot_roundtrip_all_variants() {
        let slot = ViewSlot::new();
        assert_eq!(slot.read(1), None);
        let samples = [
            View::Constant(0xDEAD_BEEF_CAFE_BABEu64, 0x1234_5678),
            View::Shader(0x0000_7FFF_1234_5670usize, None),
            View::Shader(0x0000_1234_ABCD_EF00usize, Some([1, 2, 3, 4, 5, 6, 7, 8, 9, u32::MAX])),
            View::Unordered(0x1111_2222, 0x3333_4444, None),
            View::Unordered(0xAAAA_BBBB, 0, Some([10, 20, 30, 40, 50, 60, 70, 80, 90, 100])),
            View::Sampler([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]),
            View::ConsoleSampler([
                1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
                24, 25, 26, 27,
            ]),
            View::Placed(
                false,
                [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
                [101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116],
            ),
            View::Placed(true, [u32::MAX; 14], [0x5A5A_A5A5; 16]),
        ];
        for (idx, sample) in samples.iter().enumerate() {
            let g = (idx as u32) + 1;
            slot.write(sample, g);
            assert_eq!(slot.read(g).as_ref(), Some(sample));
            assert_eq!(slot.read(g + 1), None);
        }
        slot.clear_generation();
        assert_eq!(slot.read(samples.len() as u32), None);
    }

    #[test]
    fn view_slot_seqlock_concurrent_consistency() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let slot = Arc::new(ViewSlot::new());
        let stop = Arc::new(AtomicBool::new(false));
        let mut readers = Vec::new();
        for _ in 0..4 {
            let slot = Arc::clone(&slot);
            let stop = Arc::clone(&stop);
            readers.push(std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    for g in 1..=8u32 {
                        if let Some(v) = slot.read(g) {
                            let expected = View::Placed(
                                g % 2 == 0,
                                [g.wrapping_mul(3); 14],
                                [g.wrapping_mul(7); 16],
                            );
                            assert_eq!(v, expected, "torn read detected for generation {g}");
                        }
                    }
                }
            }));
        }
        for round in 0..4_000u32 {
            let g = (round % 8) + 1;
            let v = View::Placed(g % 2 == 0, [g.wrapping_mul(3); 14], [g.wrapping_mul(7); 16]);
            slot.write(&v, g);
            if round % 5 == 0 {
                slot.clear_generation();
            }
        }
        stop.store(true, Ordering::Relaxed);
        for r in readers {
            r.join().unwrap();
        }
    }

    #[test]
    fn table_mutations_keep_the_lock_free_mirror_in_sync() {
        static PAGES: ViewPages = ViewPages::new();
        let mut views = Views {
            list: Default::default(),
            index: Default::default(),
            by_resource: Default::default(),
            free: Default::default(),
            shapes: 0,
            ownerless: Default::default(),
            mirror: Some(&PAGES),
        };

        // A new entry is published at its generation; another generation is not it.
        let a = View::Constant(0x1000, 16);
        let [i_a, g_a] = views.entry_kept(a.clone(), 1);
        assert_eq!((i_a, g_a), (0, 1));
        assert_eq!(view_at_pages(&PAGES, i_a, g_a), Some(a));
        assert_eq!(view_at_pages(&PAGES, i_a, g_a + 1), None);

        // A second ownerless entry evicts the first: its slot is cleared, and
        // the next entry reuses the slot at the bumped generation.
        let b = View::Constant(0x2000, 16);
        let [i_b, g_b] = views.entry_kept(b.clone(), 1);
        assert_eq!((i_b, g_b), (1, 1));
        assert_eq!(view_at_pages(&PAGES, i_a, g_a), None);
        assert_eq!(view_at_pages(&PAGES, i_b, g_b), Some(b));
        let c = View::Constant(0x3000, 16);
        let [i_c, g_c] = views.entry_kept(c.clone(), 1);
        assert_eq!((i_c, g_c), (i_a, g_a + 1));
        assert_eq!(view_at_pages(&PAGES, i_c, g_c), Some(c));
        assert_eq!(view_at_pages(&PAGES, i_c, g_a), None);
        assert_eq!(view_at_pages(&PAGES, i_b, g_b), None);

        // A resource view is published, then cleared when its resource is
        // forgotten; reusing the entry publishes the new view at a new generation.
        let d = View::Shader(0x5000, None);
        let [i_d, g_d] = views.entry_kept(d.clone(), 1);
        assert_eq!((i_d, g_d), (i_b, g_b + 1));
        assert_eq!(view_at_pages(&PAGES, i_d, g_d), Some(d));
        let mut freed = Vec::new();
        views.forget_resource(0x5000, |i, generation| freed.push((i, generation)));
        assert_eq!(freed, [(i_d, g_d)]);
        assert_eq!(view_at_pages(&PAGES, i_d, g_d), None);
        let e = View::Shader(0x6000, None);
        let [i_e, g_e] = views.entry_kept(e.clone(), 1);
        assert_eq!((i_e, g_e), (i_d, g_d + 1));
        assert_eq!(view_at_pages(&PAGES, i_e, g_e), Some(e));
        assert_eq!(view_at_pages(&PAGES, i_e, g_d), None);
    }

    #[test]
    fn pool_view_keys_exclude_counters_and_reused_table_entries() {
        let mut views = empty_views();
        let resource = 100;
        let counter = 200;
        let view = View::Unordered(resource, counter, None);
        let [index, generation] = views.entry(view.clone());
        let old = u64::from(generation) << 32 | u64::from(index);
        assert_eq!(views.pool_view_keys(resource), [old]);
        assert!(views.pool_view_keys(counter).is_empty());

        // As in forget, an entry released through its counter remains in
        // the primary object's reverse index after the entry is reused.
        views.index.remove(&view);
        views.list[index as usize].1 += 1;
        views.free.push(index);
        let [reused, next] = views.entry(View::Shader(300, None));
        assert_eq!(index, reused);
        assert_ne!(generation, next);
        assert!(views.pool_view_keys(resource).is_empty());
        assert_eq!(views.pool_view_keys(300), [u64::from(next) << 32 | u64::from(index)]);
    }

    #[test]
    fn ownerless_entries_reuse_slots_with_a_new_generation() {
        let mut views = empty_views();
        let a = View::Constant(16, 16);
        let b = View::Constant(32, 16);
        let c = View::Constant(48, 16);
        let first = views.entry_kept(a.clone(), 1);
        assert_eq!(views.entry_kept(a.clone(), 1), first);
        views.entry_kept(b.clone(), 1);
        let third = views.entry_kept(c, 1);
        assert_eq!(views.list.len(), 2);
        assert_eq!(views.index.len(), 1);
        assert!(!views.index.contains_key(&a) && !views.index.contains_key(&b));
        assert_eq!(first[0], third[0]);
        assert_ne!(first[1], third[1]);
    }

    #[test]
    fn read_record_spin_budget_yields_and_concurrent_reads_never_tear() {
        use std::sync::Barrier;
        use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

        assert_eq!(READ_RECORD_SPINS, 128);
        assert_eq!(READ_RECORD_YIELD, 64);
        let slot = [VIEW_TAG, 1, 1, 1, 1, 1, 1, 1].map(AtomicU32::new);
        let handle = slot.as_ptr() as u64;
        let overlap = Barrier::new(2);
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                overlap.wait();
                for v in 2..=2000 {
                    {
                        let _guard = writing(handle);
                        for word in &slot[1..] {
                            word.store(v, Relaxed);
                        }
                    }
                    if v == 2 {
                        overlap.wait();
                    }
                }
            });
            let mut attempts = 0;
            loop {
                let words = read_striped::<8>(handle, || {
                    attempts += 1;
                    std::array::from_fn(|i| {
                        if attempts == 1 && i == 2 {
                            // Force the very first snapshot to straddle a write.
                            overlap.wait();
                            overlap.wait();
                        }
                        slot[i].load(Relaxed)
                    })
                });
                assert!(attempts >= 2);
                assert_eq!(words[0], VIEW_TAG);
                let v = words[1];
                assert!((2..=2000).contains(&v));
                assert_eq!(&words[1..], &[v; 7]);
                if writer.is_finished() {
                    break;
                }
            }
            writer.join().unwrap();
        });
    }
}
