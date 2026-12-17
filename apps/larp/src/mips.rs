//! Mip streaming's functions that name memory, replaced whole.
//!
//! The title kept the address of a range of its memory where a texture's
//! levels lived: in the texture's memory field (+0x18) and in a job entry's
//! memory field (+8); it read the levels' bytes into the range, made its
//! views at the address, mapped and unmapped the range's pages and gave it
//! back to its allocator. The functions that did so are replaced whole here
//! (`larp_loader::replace`, no original kept, no byte edited): each is the
//! title's function transcribed branch for branch from its decompilation and
//! its disassembly, its slot, entry and texture writes and its calls as the
//! title's, and only the lines that named memory changed. Where the title
//! asked its allocator for a range, the layer hands out a handle
//! (`larp_gpu::mips`); a read's destination is the layer's buffer for the
//! handle's open change, and no read is made for a change the layer
//! answered from a texture it has on the card (the kept textures: the
//! handle's range names its content, [`At::content`]); a mapping command is
//! a change of the handle's level set or nothing; a free is the handle's
//! release; a view at a handle is the
//! layer's view. The functions run where the title's did: the mip functions
//! on the stream tick's thread under `g_tex_mip_lock`, the address getter and
//! the view writers on whatever thread makes or views a texture, the reader
//! where the title calls it.
//!
//! The count of the stream pool (`xmem_stream_pool_release`) is the title's,
//! except that a small range (one whose rounded size is not a multiple of
//! 64 KiB: the title's own test at its release) is counted at its size where
//! the console counted the bucket blocks the range lay in: added to the
//! residency update's counter when it is handed out, taken from it (or
//! released) when it is given back. The size each small handle was counted
//! at is kept until its release.
//!
//! A loaded texture (a resource's, placed by `tex_init_loaded_q`) is held
//! under the third kind of handle (`larp_gpu::mips::hand_out_loaded`),
//! handed out with the texture's bytes at its place. Replaced whole for
//! it: `tex_init_loaded_q`, which hands out the handle where the title
//! passed the texture's memory to `tex_create_d3d_resource` and tells the
//! layer whether the memory field names it once that call has returned;
//! `tex_release`, for every texture, which tells the layer the field no
//! longer names a loaded handle; the title's CPU readers of loaded texels:
//! the eight CPU sampler view fills (`tex_cpu_view_fill_*_q`), which give
//! their view a plain image of the texture's level, kept for the process's
//! life, and a layout object of this module's ([`plain_layout`]) whose
//! vtable answers for a plain image; and the wind's two
//! (`tex_bc_readback_sync_level0_q`,
//! `tex_wind_entry_level_readbacks_create_q`), which make their readback
//! items as the title does with no copy out and give each a plain image of
//! its level in the title's own allocation, as the title's copy out does,
//! so that the item owns it and frees it with itself. The images come from
//! the layer (`level_image`), on the reader's thread, which waits for the
//! card if it must. A reader's texture with no handle (the title's own
//! fallback textures) goes the title's way. The colour ramp's sampler
//! (`tex_colour_ramp_sample_cpu_q`) stands, and the two calls in it that
//! name texture memory call this module ([`ramp_address`], [`ramp_layout`]).
//! One reader takes no plain image: `tex_rows_u32_read_from_memory_q` reads
//! the texture's memory itself, linearly, and is given the memory's start
//! as it was placed ([`rows_from_memory`]). If neither the saved bytes nor
//! a reconstruction is available, the object keeps no rows. A view of
//! any texture whose address is a handle is the layer's view of the handle,
//! with a resource object or without one ([`placed_view`]).
//!
//! Notation: `cur` the levels an entry holds now (qword 0 bits 0-2), `w` the
//! levels it wants (bits 61-63), `n` the class's count of levels that reload
//! whole (class dword +4 bits 24-26), `E` the class's level entries (dword +4
//! bits 0-2, one more when the class key is 0x10000000 or above); a count of
//! `k` levels starts at entry `E - k`. Branch labels are the title's addresses.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};

use larp_game::hooks::Function;
use larp_hle::mips::{self as layer, Kind, Range};
use larp_hle::modules::xmem::own_memory;

/// The table of the build and where the image is.
struct At {
    m: &'static larp_game::mips::Mips,
    base: usize,
}

static AT: OnceLock<At> = OnceLock::new();

fn at() -> &'static At {
    AT.get().expect("set before the replacements are placed")
}

/// The job entry's texinfo bits.
const TEXINFO: u64 = 0x1FFF_FFFF_FFFF_FFF8;

/// A value of `T` at `at` (title memory, any alignment).
///
/// # Safety
/// `at` is readable for `T`.
unsafe fn get<T: Copy>(at: usize) -> T {
    unsafe { (at as *const T).read_unaligned() }
}

/// # Safety
/// `at` is writable for `T`.
unsafe fn put<T>(at: usize, value: T) {
    unsafe { (at as *mut T).write_unaligned(value) }
}

/// A block handed to title code by address, as the title's own stack
/// blocks: 16-byte aligned, zeroed.
#[repr(C, align(16))]
struct Block<const N: usize>([u8; N]);

impl<const N: usize> Block<N> {
    fn new() -> Self {
        Self([0; N])
    }
    fn at(&self) -> usize {
        self.0.as_ptr() as usize
    }
    /// The address for title code that writes the block.
    fn at_mut(&mut self) -> usize {
        self.0.as_mut_ptr() as usize
    }
    fn u32(&mut self, offset: usize, value: u32) {
        self.0[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn u64(&mut self, offset: usize, value: u64) {
        self.0[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    fn f32(&mut self, offset: usize, value: f32) {
        self.u32(offset, value.to_bits());
    }
    fn get32(&self, offset: usize) -> u32 {
        u32::from_le_bytes(self.0[offset..offset + 4].try_into().expect("four bytes"))
    }
    fn get_u16(&self, offset: usize) -> u16 {
        u16::from_le_bytes(self.0[offset..offset + 2].try_into().expect("two bytes"))
    }
    fn u16(&mut self, offset: usize, value: u16) {
        self.0[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    fn get64(&self, offset: usize) -> u64 {
        u64::from_le_bytes(self.0[offset..offset + 8].try_into().expect("eight bytes"))
    }
    /// 16 bytes from title memory at `from`.
    ///
    /// # Safety
    /// `from` is readable for 16 bytes.
    unsafe fn copy16(&mut self, offset: usize, from: usize) {
        // SAFETY: by the caller.
        let bytes: [u8; 16] = unsafe { get(from) };
        self.0[offset..offset + 16].copy_from_slice(&bytes);
    }
}

/// The title's calls. Every argument goes as a full register or stack slot.
impl At {
    fn f(&self, rva: usize) -> usize {
        self.base + rva
    }
    fn g(&self, rva: usize) -> usize {
        self.base + rva
    }
    /// # Safety
    /// `rva` is a title function of no argument.
    unsafe fn call0(&self, rva: usize) -> u64 {
        // SAFETY: by the caller.
        let f: extern "system" fn() -> u64 = unsafe { std::mem::transmute(self.f(rva)) };
        f()
    }
    /// # Safety
    /// `rva` is a title function of these arguments.
    unsafe fn call1(&self, rva: usize, a: u64) -> u64 {
        // SAFETY: by the caller.
        let f: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(self.f(rva)) };
        f(a)
    }
    /// # Safety
    /// As [`At::call1`].
    unsafe fn call2(&self, rva: usize, a: u64, b: u64) -> u64 {
        // SAFETY: by the caller.
        let f: extern "system" fn(u64, u64) -> u64 = unsafe { std::mem::transmute(self.f(rva)) };
        f(a, b)
    }
    /// # Safety
    /// As [`At::call1`].
    unsafe fn call3(&self, rva: usize, a: u64, b: u64, c: u64) -> u64 {
        // SAFETY: by the caller.
        let f: extern "system" fn(u64, u64, u64) -> u64 = unsafe { std::mem::transmute(self.f(rva)) };
        f(a, b, c)
    }
    /// # Safety
    /// As [`At::call1`].
    unsafe fn call4(&self, rva: usize, a: u64, b: u64, c: u64, d: u64) -> u64 {
        // SAFETY: by the caller.
        let f: extern "system" fn(u64, u64, u64, u64) -> u64 = unsafe { std::mem::transmute(self.f(rva)) };
        f(a, b, c, d)
    }

    fn pool_release(&self, bytes: u64) {
        // SAFETY: `xmem_stream_pool_release(bytes)`.
        unsafe { self.call1(self.m.calls.pool_release, bytes) };
    }
    fn round_size(&self, bytes: u32) -> u32 {
        // SAFETY: `xmem_mip_round_alloc_size(bytes) -> bytes`.
        unsafe { self.call1(self.m.calls.round_size, u64::from(bytes)) as u32 }
    }
    fn name_hash(&self, texinfo: usize) -> u64 {
        // SAFETY: `tex_mip_texinfo_name_hash(texinfo)`.
        unsafe { self.call1(self.m.calls.name_hash, texinfo as u64) }
    }
    /// `xmem_stream_read_to_address_q` of level entry `entry` (from `extra`
    /// bytes into it) of the texinfo's file into `destination`.
    fn read(&self, texinfo: usize, entry: u32, extra: u32, destination: *mut u8, size: u32) {
        let c = &self.m.calls;
        // SAFETY: the title's texinfo; `tex_mip_file_offset_q(texinfo, entry)`,
        // `tex_mip_file_object_q(file index)` (byte +4), then the read of
        // (file, offset, destination, destination offset, size).
        unsafe {
            let offset = self.call2(c.file_offset, texinfo as u64, u64::from(entry)).wrapping_add(u64::from(extra));
            let file = self.call1(c.file_object, u64::from(get::<u8>(texinfo + 4)));
            let f: extern "system" fn(u64, u64, u64, u64, u64) -> u64 = std::mem::transmute(self.f(c.read));
            f(file, offset, destination as u64, 0, u64::from(size));
        }
    }
    /// [`At::read`] of level entry `entry` (from `extra` bytes into it) into
    /// `handle`'s open change at `offset` of its range, `size` bytes; when
    /// `wants` is false (the layer answered the change from a texture on the
    /// card, `layer::wants_reads`) no read is made, and that is counted.
    #[allow(clippy::too_many_arguments)]
    fn read_for(&self, handle: u64, wants: bool, texinfo: usize, entry: u32, extra: u32, offset: u32, size: u32) {
        if wants {
            self.read(texinfo, entry, extra, layer::read_into(handle, u64::from(offset), u64::from(size)), size);
        } else {
            layer::not_read(u64::from(size));
        }
    }
    fn take_storage(&self, texture: u64, from: u64) {
        // SAFETY: `tex_take_storage_or_release_deferred_q(texture, from)`.
        unsafe { self.call2(self.m.calls.take_storage, texture, from) };
    }
    fn release_ref(&self, texture: u64) {
        // SAFETY: `tex_release_ref(texture)`.
        unsafe { self.call1(self.m.calls.release_ref, texture) };
    }
    fn set_min_mip(&self, texture: u64, first: u32) {
        // SAFETY: `desc_texture_srv_set_min_mip(texture, 2, first)`.
        unsafe { self.call3(self.m.calls.set_min_mip, texture, 2, u64::from(first)) };
    }
    fn slot_set_min_mip(&self, texinfo: usize, first: u32) {
        // SAFETY: `tex_mip_slot_srv_set_min_mip(slot index, first)`.
        unsafe { self.call2(self.m.calls.slot_set_min_mip, u64::from(get::<u16>(texinfo + 6)), u64::from(first)) };
    }
    /// `tex_create_thunk(owner, desc, cpu 1, mapping 2, placement, bind 8,
    /// gpu 0, clear, packed 0, existing 0)`, placed at `address` with a view
    /// of `view_size` bytes, as both mip sites build it.
    fn create_texture(&self, owner: u64, class: Class, address: u64, view_size: u64) -> u64 {
        let mut placement = Block::<48>::new();
        placement.u64(0x10, address);
        placement.u64(0x18, view_size);
        let clear = Block::<16>::new();
        // SAFETY: the title's function of ten arguments; the blocks live
        // through the call.
        unsafe {
            let f: extern "system" fn(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64) -> u64 =
                std::mem::transmute(self.f(self.m.calls.create_texture));
            f(owner, class.desc() as u64, 1, 2, placement.at() as u64, 8, 0, clear.at() as u64, 0, 0)
        }
    }
    /// `tex_desc_to_d3d_desc_thunk(out, desc, bind, 1)`.
    fn d3d_desc(&self, out: &mut Block<56>, desc: usize, bind: u16) {
        // SAFETY: the title's description at `desc`; `out` 56 bytes.
        unsafe { self.call4(self.m.calls.d3d_desc, out.at_mut() as u64, desc as u64, u64::from(bind), 1) };
    }
    fn tracked(&self, texture: usize) -> bool {
        // SAFETY: the title's texture and its global.
        unsafe { get::<u16>(texture + 0x12).wrapping_sub(1) < get::<u16>(self.g(self.m.globals.tracked)) }
    }
    fn class(&self, texinfo: usize) -> Class {
        // SAFETY: the title's texinfo.
        let key = unsafe { get::<u32>(texinfo) };
        Class(self.g(self.m.globals.classes) + 56 * (key as usize & 0xFFF))
    }
    /// What names the texinfo's content but its first level
    /// (`larp_gpu::mips::Content`): the hash of its file's path (the
    /// file record's +36) and its index in the file's texinfos, as
    /// `tex_mip_texinfo_name_hash` 0x1450E2130 computes it. None with no
    /// record, or a texinfo before the record's texinfos.
    fn content(&self, texinfo: usize) -> Option<layer::Content> {
        // SAFETY: the title's texinfo and its array of file records.
        unsafe {
            let file = get::<usize>(self.g(self.m.globals.files) + 8 * usize::from(get::<u8>(texinfo + 4)));
            if file == 0 {
                return None;
            }
            let first = get::<usize>(file);
            let index = texinfo.checked_sub(first)? & 0x7_FFFF_FFF8;
            Some(layer::Content { path: get::<u32>(file + 36), index: (index / 8) as u32 })
        }
    }
    fn slot(&self, texinfo: usize) -> Slot {
        // SAFETY: the title's slot array (a pointer to it) and texinfo.
        unsafe { Slot(get::<usize>(self.g(self.m.globals.slots)) + 16 * usize::from(get::<u16>(texinfo + 6))) }
    }
}

/// A class table entry (56 bytes).
#[derive(Clone, Copy)]
struct Class(usize);

impl Class {
    fn word(self, offset: usize) -> u16 {
        // SAFETY: inside the title's class entry.
        unsafe { get(self.0 + offset) }
    }
    fn key(self) -> u32 {
        // SAFETY: as above.
        unsafe { get(self.0) }
    }
    fn d1(self) -> u32 {
        // SAFETY: as above.
        unsafe { get(self.0 + 4) }
    }
    fn n(self) -> u32 {
        (self.d1() >> 24) & 7
    }
    /// Description flag 0x8000000: the view of a whole swap moves at the
    /// release, not at the swap-in.
    fn late_view(self) -> bool {
        self.d1() & 0x800_0000 != 0
    }
    /// `E`: the class's level entries.
    fn entries(self) -> u32 {
        (self.d1() & 7) + u32::from(self.key() >= 0x1000_0000)
    }
    /// The entry where a count of `k` levels starts.
    fn first(self, k: u32) -> u32 {
        self.entries().wrapping_sub(k)
    }
    /// The level entry's offset and pages in the full layout (4 KiB units).
    fn offset(self, entry: u32) -> u16 {
        self.word(24 + 2 * entry as usize)
    }
    fn pages(self, entry: u32) -> u16 {
        self.word(32 + 2 * entry as usize)
    }
    fn slices(self) -> u16 {
        self.word(40)
    }
    fn stride(self) -> u16 {
        self.word(42)
    }
    /// The full texture's bytes (+44) and the in-place base (+48).
    fn size(self) -> u32 {
        // SAFETY: inside the class entry.
        unsafe { get(self.0 + 44) }
    }
    fn base(self) -> u16 {
        self.word(48)
    }
    fn desc(self) -> usize {
        self.0 + 8
    }
}

/// A mip slot (16 bytes): +0 the texture, +8 a dword, +11 the loads
/// pending, +12 the levels requested, +14 the levels resident.
#[derive(Clone, Copy)]
struct Slot(usize);

impl Slot {
    fn texture(self) -> u64 {
        // SAFETY: the title's slot.
        unsafe { get(self.0) }
    }
    fn set_texture(self, texture: u64) {
        // SAFETY: as above.
        unsafe { put(self.0, texture) }
    }
    fn dword8(self) -> u32 {
        // SAFETY: as above.
        unsafe { get(self.0 + 8) }
    }
    fn pending(self) -> &'static AtomicU8 {
        // SAFETY: the title's byte, which it changes with locked
        // instructions.
        unsafe { &*((self.0 + 11) as *const AtomicU8) }
    }
    fn requested(self) -> u8 {
        // SAFETY: as above.
        unsafe { get(self.0 + 12) }
    }
    fn set_requested(self, levels: u32) {
        // SAFETY: as above.
        unsafe { put(self.0 + 12, levels as u8) }
    }
    fn resident(self) -> u8 {
        // SAFETY: as above.
        unsafe { get(self.0 + 14) }
    }
    fn set_resident(self, levels: u32) {
        // SAFETY: as above.
        unsafe { put(self.0 + 14, levels as u8) }
    }
    /// The first level the view shows: of min(requested, resident) levels,
    /// 15 (the coarsest only) for none.
    fn shown(self, class: Class) -> u32 {
        let levels = self.requested().min(self.resident());
        if levels != 0 { class.first(u32::from(levels)) } else { 15 }
    }
}

/// A job entry (16 bytes): the levels and the texinfo, then the memory.
#[derive(Clone, Copy)]
struct Entry(usize);

impl Entry {
    fn levels(self) -> u64 {
        // SAFETY: the title's job entry.
        unsafe { get(self.0) }
    }
    fn texinfo(self) -> usize {
        (self.levels() & TEXINFO) as usize
    }
    fn cur(self) -> u32 {
        (self.levels() & 7) as u32
    }
    fn wanted(self) -> u32 {
        (self.levels() >> 61) as u32
    }
    fn memory(self) -> u64 {
        // SAFETY: as above.
        unsafe { get(self.0 + 8) }
    }
    fn set_memory(self, memory: u64) {
        // SAFETY: as above.
        unsafe { put(self.0 + 8, memory) }
    }
}

/// A texture's memory field.
fn memory(texture: u64) -> u64 {
    // SAFETY: the title's texture.
    unsafe { get(texture as usize + 0x18) }
}

fn set_memory(texture: u64, value: u64) {
    // SAFETY: the title's texture.
    unsafe { put(texture as usize + 0x18, value) }
}

/// What a premise of these replacements that turns out wrong looks like;
/// each said once (a release build prints them).
#[derive(Clone, Copy)]
enum Warn {
    /// A value the title gives back, or asks about, as a handle is not one.
    NotHandle,
    /// A small handle given back with no size counted for it, or at another
    /// size than it was counted at.
    SmallCount,
    /// `tex_get_gpu_address` asked of a texture whose memory is a mip
    /// handle.
    AddressOfHandle,
    /// A view at a handle through the alias-format path.
    ViewOfHandle,
    /// The CPU reader's texture: none, its memory no handle, or a handle
    /// not handed out for a CPU reader.
    Reader,
    /// The reader's plain image does not fit the item.
    ReaderImage,
    /// A loaded texture placed with no memory, or with a handle already in
    /// its memory field: no handle is handed out for it.
    LoadedMemory,
    /// A level's plain image from the layer does not have the measures of
    /// the layout it is laid out by.
    LoadedImage,
    /// A readback item of a loaded texture with a GPU copy destination
    /// (+0x50): the title recorded a copy from the handle.
    LoadedCopy,
    /// A CPU sampler view's layout from the title (`g_tex_cpu_view_layouts_q`)
    /// missing, or for other measures than its texture's level.
    ViewLayout,
    /// The colour ramp's texture is no loaded handle's, or has no plain
    /// image (a resource object).
    RampTexture,
}

static WARNED: [AtomicBool; 11] = [const { AtomicBool::new(false) }; 11];

fn warn(kind: Warn, what: impl FnOnce() -> String) {
    if !WARNED[kind as usize].swap(true, Ordering::Relaxed) {
        tracing::warn!("mips: {}", what());
    }
}

/// A branch of the title's function that is not transcribed (each named
/// where it stands): one its callers cannot reach, or one where the title
/// itself stops at a breakpoint. Said, then the process stops.
fn unreached(address: u64, what: &str) -> ! {
    tracing::error!("mips: the title's branch at {address:#x} was reached ({what}), which is not transcribed; stopping");
    std::process::abort()
}

/// The size each small whole handle was counted at.
static SMALL: LazyLock<Mutex<HashMap<u64, u32>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The handles handed out for the title's CPU reader.
static CPU_READ: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// The title's test at a release: a rounded size that is not a multiple
/// of 64 KiB is a small range (`(u16)size != 0`).
fn small(size: u32) -> bool {
    size as u16 != 0
}

/// A handle for the class's texture at `texinfo`: `kind`, from level entry
/// `first`, of `size` bytes asked; `hash` the texinfo's name hash.
fn hand_out(t: &At, kind: Kind, texinfo: usize, class: Class, first: u32, size: u32, hash: u64) -> u64 {
    let mut desc = Block::<56>::new();
    t.d3d_desc(&mut desc, class.desc(), 8);
    let cpu_read = hash == t.m.globals.readback_hash;
    // The title's view of a cube in a whole range names level 0 of the
    // description shifted to the range's first level
    // (`desc_rewrite_texture_srv_mip_range` 0x144ECC67F, 0x144ECC6C6): the
    // range's bytes are that image. The description's array size (+4), kind
    // (+6, 2 a cube), levels (+0xA) and flags (+0xC, +0xD), as the view
    // writer reads them from the texture's copy.
    let d = class.desc();
    // SAFETY: the class entry's description.
    let (array, dim, levels, flags12, flags13) =
        unsafe { (get::<u16>(d + 4), get::<u8>(d + 6), get::<u8>(d + 0xA), get::<u8>(d + 0xC), get::<i8>(d + 0xD)) };
    let shifted = kind == Kind::Whole
        && dim == 2
        && array < 7
        && flags13 >= 0
        && flags12 & 0x10 == 0
        && first != u32::from(levels).wrapping_sub(1);
    let range = Range {
        kind,
        texinfo,
        // SAFETY: the class entry's first qword.
        class: unsafe { get(class.0) },
        desc: std::array::from_fn(|i| desc.get32(4 * i)),
        first,
        size: u64::from(size),
        cpu_read,
        shifted,
        content: t.content(texinfo),
    };
    let handle = layer::hand_out(&range);
    if cpu_read {
        CPU_READ.lock().unwrap_or_else(|e| e.into_inner()).insert(handle);
    }
    handle
}

/// A whole handle of `size` (rounded) bytes, counted: a small one at its
/// size into `counter`.
fn hand_out_whole(t: &At, texinfo: usize, class: Class, first: u32, size: u32, hash: u64, counter: &mut i32) -> u64 {
    let handle = hand_out(t, Kind::Whole, texinfo, class, first, size, hash);
    if small(size) {
        SMALL.lock().unwrap_or_else(|e| e.into_inner()).insert(handle, size);
        *counter = counter.wrapping_add(size as i32);
    }
    handle
}

/// Releases `handle`, a whole range the title gives back at `size`
/// (rounded) bytes: the bytes it was counted at if it is small, None if
/// not.
fn release_whole(handle: u64, size: u32) -> Option<u32> {
    if !layer::is_handle(handle) {
        warn(Warn::NotHandle, || format!("a whole range given back is no handle ({handle:#x})"));
        return None;
    }
    let counted = SMALL.lock().unwrap_or_else(|e| e.into_inner()).remove(&handle);
    CPU_READ.lock().unwrap_or_else(|e| e.into_inner()).remove(&handle);
    layer::release(handle);
    match counted {
        Some(bytes) if bytes != size => {
            warn(Warn::SmallCount, || format!("a small handle given back at {size:#x} bytes was counted at {bytes:#x}"));
            Some(bytes)
        }
        Some(bytes) => Some(bytes),
        None if small(size) => {
            warn(Warn::SmallCount, || format!("a small handle given back at {size:#x} bytes was not counted"));
            Some(size)
        }
        None => None,
    }
}

/// Releases an in-place handle.
fn release_in_place(handle: u64) {
    if !layer::is_handle(handle) {
        warn(Warn::NotHandle, || format!("an in-place range given back is no handle ({handle:#x})"));
        return;
    }
    CPU_READ.lock().unwrap_or_else(|e| e.into_inner()).remove(&handle);
    layer::release(handle);
}

/// The in-place handle `handle` holds the levels from entry `first` on.
fn set_levels(handle: u64, first: u32) {
    if layer::is_handle(handle) {
        layer::set_levels(handle, first);
    } else {
        warn(Warn::NotHandle, || format!("an in-place texture's memory is no handle ({handle:#x})"));
    }
}

/// In place of `tex_mip_residency_update_q(job) -> issued seq` 0x140122CE0,
/// with `tex_mip_drop_levels_q`, `tex_mip_commit_levels_q` and
/// `tex_mip_create_texture_fresh_range_q`, which only it calls: the job's
/// drops, then its loads, then the count and the job moved to the reading
/// list, stamped with the reader's issued sequence.
extern "system" fn residency_update(job: u64) -> u64 {
    let t = at();
    let job = job as usize;
    let mut counter: i32 = 0;
    // SAFETY: the title's job, its ring and entries, its lists; under the
    // title's lock.
    unsafe {
        let (read_at, write_at) = (get::<u32>(job + 0x68), get::<u32>(job + 0x6C));
        if write_at != read_at {
            let ring = get::<usize>(job + 0x60);
            let (capacity, entries) = (get::<u32>(ring + 0x10), get::<usize>(ring));
            let mut i = read_at;
            loop {
                let entry = Entry(entries + 16 * i as usize);
                let levels = entry.levels();
                // 0x140122D5C: drops (cur > w) to none, or of an in-place set.
                if (levels & 7) as u8 > (levels >> 61) as u8 {
                    let texinfo = entry.texinfo();
                    if levels < 1 << 61 || u64::from(t.class(texinfo).n()) < levels >> 61 {
                        drop_levels(t, texinfo, entry, &mut counter);
                    }
                }
                i += 1;
                if i == capacity {
                    i = 0;
                }
                if write_at == i {
                    break;
                }
            }
        }
        let out = get::<i32>(job + 0x7C);
        if out < 0 {
            // 0x140122DBB
            t.pool_release(out.wrapping_mul(-65536) as i64 as u64);
        }
        let mut i = get::<u32>(job + 0x68);
        let write_at = get::<u32>(job + 0x6C);
        if write_at != i {
            let ring = get::<usize>(job + 0x60);
            let (capacity, entries) = (get::<u32>(ring + 0x10), get::<usize>(ring));
            loop {
                let entry = Entry(entries + 16 * i as usize);
                let texinfo = entry.texinfo();
                let class = t.class(texinfo);
                let (cur, w, n) = (entry.cur(), entry.wanted(), class.n());
                if cur >= w {
                    // 0x140122E98: a drop to a coarser whole set (or the
                    // same): one read of the set into a new whole range.
                    if w >= 1 && n >= w {
                        let first = class.first(w);
                        let bytes = u32::from(class.pages(first)) << 12;
                        let size = t.round_size(bytes);
                        let handle = hand_out_whole(t, texinfo, class, first, size, t.name_hash(texinfo), &mut counter);
                        entry.set_memory(handle);
                        // 0x140122F1B (none for a set the layer has on
                        // the card)
                        t.read_for(handle, layer::wants_reads(handle), texinfo, first, 0, 0, bytes);
                        layer::issued(handle);
                        t.slot(texinfo).set_requested(entry.wanted());
                    }
                } else {
                    if cur == 0 {
                        let texture = if n >= w {
                            // 0x140123043: the first residency, whole.
                            let size = t.round_size(u32::from(class.pages(class.first(w))) << 12);
                            fresh_range(t, texinfo, class.first(w), size, class.size(), &mut counter)
                        } else {
                            // 0x140122F52: the first residency, in place. The
                            // title placed the texture at its range plus
                            // class+48; nothing is added to a handle.
                            let hash = t.name_hash(texinfo);
                            let handle = hand_out(t, Kind::InPlace, texinfo, class, class.first(w), class.size(), hash);
                            let view = u64::from(class.size().wrapping_sub(u32::from(class.base())));
                            // 0x140122FF3
                            t.create_texture(hash, class, handle, view)
                        };
                        if texture == 0 {
                            unreached(0x1_4012_3060, "tex_create gave no texture for a mip slot");
                        }
                        entry.set_memory(texture);
                    } else if n >= w {
                        // 0x140123015: whole -> whole.
                        let size = t.round_size(u32::from(class.pages(class.first(w))) << 12);
                        let handle = hand_out_whole(t, texinfo, class, class.first(w), size, t.name_hash(texinfo), &mut counter);
                        entry.set_memory(handle);
                    } else if n >= cur {
                        // 0x140122E62: whole -> in place.
                        let hash = t.name_hash(texinfo);
                        let handle = hand_out(t, Kind::InPlace, texinfo, class, class.first(w), class.size(), hash);
                        entry.set_memory(handle);
                    }
                    // 0x14012306D (in place -> in place: the memory as it is).
                    commit_levels(t, entry.texinfo(), entry);
                }
                i += 1;
                if i == capacity {
                    i = 0;
                }
                if write_at == i {
                    break;
                }
            }
        }
        // 0x14012308B
        let pages_in = get::<i32>(job + 0x78);
        t.pool_release((i64::from(pages_in.wrapping_shl(16))).wrapping_sub(i64::from(counter)) as u64);
        put::<u64>(job + 0x58, u64::MAX);
        let pending = t.g(t.m.globals.jobs_pending);
        put::<usize>(pending, get::<usize>(get::<usize>(pending)));
        put::<usize>(job, 0);
        let reading = t.g(t.m.globals.jobs_reading);
        let tail = t.g(t.m.globals.jobs_reading_tail);
        let last = if get::<usize>(reading) != 0 { get::<usize>(tail) } else { reading };
        put::<usize>(last, job);
        put::<usize>(tail, job);
        let seq = t.call0(t.m.calls.issued_seq);
        put::<u64>(job + 0x58, seq);
        seq
    }
}

/// `tex_mip_create_texture_fresh_range_q(texinfo, size, view size,
/// &counter)` 0x145204D60: a whole handle of `size` bytes holding the levels
/// from entry `first` (the residency update's wanted count; the title's
/// function had no use for it), and the texture placed at it with a view of
/// `view` bytes (`size` when 0). The title's allocation could fail and give
/// no texture; a handle is never 0.
fn fresh_range(t: &At, texinfo: usize, first: u32, size: u32, view: u32, counter: &mut i32) -> u64 {
    let class = t.class(texinfo);
    let hash = t.name_hash(texinfo);
    let handle = hand_out_whole(t, texinfo, class, first, size, hash, counter);
    let view = if view != 0 { view } else { size };
    // 0x145204E12
    t.create_texture(hash, class, handle, u64::from(view))
}

/// The slot takes the job's new texture (the residency update's, at
/// `memory`): its storage moves into the slot's texture if it has one,
/// else it becomes the slot's texture.
fn slot_takes(t: &At, slot: Slot, memory: u64) {
    if slot.texture() != 0 {
        t.take_storage(slot.texture(), memory);
    } else {
        slot.set_texture(memory);
        slot.set_resident(0);
    }
}

/// `tex_mip_commit_levels_q(texinfo, entry)` 0x1443C4850: the reads of the
/// job's new levels. A whole set: one read of it into the whole handle. In
/// place: per new level entry (one read of them all for a single slice).
/// The title's mapping of the new levels' pages (pager op 2, per slice) is
/// the handle's level set: set at its hand-out, or here for a growth of the
/// slot texture's handle. Every read asked, the change is issued. A change
/// the layer answered from a texture on the card (`layer::wants_reads`)
/// makes none of the reads; the rest is as the title's (the job's stamp,
/// lists and the pool's count are the residency update's, unchanged).
fn commit_levels(t: &At, texinfo: usize, entry: Entry) {
    let slot = t.slot(texinfo);
    let (cur, w) = (entry.cur(), entry.wanted());
    if cur == 0 && w == 0 {
        // 0x1443C48CF
        slot.set_texture(entry.memory());
        slot.set_resident(0);
        return;
    }
    let class = t.class(texinfo);
    let n = class.n();
    if n >= w {
        // 0x1443C48DF: the whole set into the whole handle.
        let memory = entry.memory();
        let handle = if memory == 0 {
            // 0x1443C490B
            self::memory(slot.texture())
        } else if cur != 0 {
            memory
        } else {
            // The first residency: the handle is the new texture's memory.
            let handle = self::memory(memory);
            slot_takes(t, slot, memory);
            handle
        };
        let first = class.first(entry.wanted());
        let bytes = u32::from(class.pages(first)) << 12;
        // 0x1443C4BD8
        t.read_for(handle, layer::wants_reads(handle), texinfo, first, 0, 0, bytes);
        layer::issued(handle);
        return;
    }
    let (handle, held) = if cur == 0 {
        // 0x1443C48F5: the first residency, in place.
        slot_takes(t, slot, entry.memory());
        (self::memory(slot.texture()), 0)
    } else if n < cur {
        // 0x1443C4945: in place -> in place, the slot texture's handle grows.
        let handle = self::memory(slot.texture());
        set_levels(handle, class.first(w));
        (handle, cur)
    } else {
        // 0x1443C48C1: whole -> in place, every level into the new handle.
        (entry.memory(), 0)
    };
    // The layer may have the new level set on the card: then no read.
    let wants = layer::wants_reads(handle);
    // 0x1443C4962
    let next = class.first(held + 1);
    let start = if held == 0 { 0 } else { class.offset(next) };
    let slices = class.slices();
    if slices != 0 {
        let to = u32::from(class.offset(next)) << 12;
        let last = class.first(w);
        let bytes = u32::from(class.pages(last).wrapping_add(class.offset(last)).wrapping_sub(start)) << 12;
        if slices == 1 {
            // 0x1443C4A7F: the new levels in one read.
            t.read_for(handle, wants, texinfo, next, 0, to, bytes);
            layer::issued(handle);
            return;
        }
    }
    if (held as u8) < (w as u8) {
        let mut k = held;
        loop {
            k += 1;
            let at = class.first(k);
            // SAFETY: the title's texinfo; `tex_mip_class_level_bytes(its
            // first dword, level entry)`.
            let level = unsafe { t.call2(t.m.calls.level_bytes, u64::from(get::<u32>(texinfo)), u64::from(at)) } as u32;
            if slices != 0 {
                let part = level & 0xFFF_0000;
                let mut from = 0u32;
                for slice in 0..u32::from(slices) {
                    let to = u32::from(class.offset(at)).wrapping_add(slice.wrapping_mul(u32::from(class.stride()))) << 12;
                    // 0x1443C4B41
                    t.read_for(handle, wants, texinfo, at, from, to, part);
                    from = from.wrapping_add(part);
                }
            }
            if k == w {
                break;
            }
        }
    }
    layer::issued(handle);
}

/// `tex_mip_drop_levels_q(texinfo, entry, &counter)` 0x1443C4D90: a drop
/// to no level gives the slot texture's handle back and releases or empties
/// the texture; a drop in place shrinks the handle's level set (the title
/// unmapped the dropped levels' pages, pager op 5 per slice).
fn drop_levels(t: &At, texinfo: usize, entry: Entry, counter: &mut i32) {
    let slot = t.slot(texinfo);
    let (cur, w) = (entry.cur(), entry.wanted());
    if cur == 0 && w == 0 {
        // 0x1443C4F03
        if slot.dword8() == 0 && slot.texture() != 0 {
            t.release_ref(slot.texture());
            slot.set_texture(0);
            slot.set_resident(0);
        }
        return;
    }
    let class = t.class(texinfo);
    let n = class.n();
    let keep = if n >= cur {
        // 0x1443C4F1E: a whole set dropped. The residency update calls the
        // drop only for w == 0 or n < w, so with n >= cur > w, w is 0.
        if w != 0 {
            unreached(0x1_443C_4F4E, "a whole set dropped to some levels");
        }
        let size = t.round_size(u32::from(class.pages(class.first(cur))) << 12);
        // 0x1443C4F49: `tex_mip_free_fresh_range_q`.
        let texture = slot.texture();
        if let Some(bytes) = release_whole(self::memory(texture), size) {
            *counter = counter.wrapping_sub(bytes as i32);
        }
        set_memory(texture, 0);
        entry.memory() != 0 || slot.dword8() != 0
    } else if w == 0 {
        // 0x1443C4EC9: in place, to none.
        let (dword8, memory) = (slot.dword8(), entry.memory());
        free_texture_va(slot.texture());
        memory != 0 || dword8 != 0
    } else {
        // 0x1443C4F6D: in place, to fewer.
        let handle = self::memory(slot.texture());
        set_levels(handle, class.first(w));
        layer::issued(handle);
        if u32::from(slot.resident()) > w {
            slot.set_resident(w);
        }
        return;
    };
    if keep {
        // 0x1443C4F88
        t.take_storage(slot.texture(), 0);
        t.set_min_mip(slot.texture(), 0);
    } else {
        // 0x1443C4F5F
        t.release_ref(slot.texture());
        slot.set_texture(0);
    }
    slot.set_resident(0);
}

/// `tex_mip_free_texture_va_q(texture)` 0x14041DB90: an in-place texture's
/// handle released and its memory field cleared (the title gave the range's
/// address space back), with no count.
fn free_texture_va(texture: u64) {
    let handle = memory(texture);
    if handle != 0 {
        release_in_place(handle);
        set_memory(texture, 0);
    }
}

/// In place of `tex_mip_release_levels_q(texinfo, entry)` 0x140121C70: a
/// job whose memory changed gives the old memory back (entry +8) after its
/// swap-in; the slot's counters and view as the title's.
extern "system" fn release_levels(texinfo: u64, entry: u64) -> u64 {
    let t = at();
    let (texinfo, entry) = (texinfo as usize, Entry(entry as usize));
    let cur = entry.cur();
    if cur == 0 {
        return 0;
    }
    let w = entry.wanted();
    let slot = t.slot(texinfo);
    let class = t.class(texinfo);
    let n = class.n();
    if n >= cur {
        // 0x140121D40: the old whole range.
        slot.set_requested(w);
        slot.pending().fetch_sub(1, Ordering::SeqCst);
        if slot.pending().load(Ordering::SeqCst) == 0 {
            slot.set_resident(entry.wanted());
            let first = slot.shown(class);
            if class.late_view() {
                // 0x140121E9A
                t.set_min_mip(slot.texture(), first);
            } else {
                // 0x140121E82
                t.slot_set_min_mip(texinfo, first);
            }
        }
        let size = t.round_size(u32::from(class.pages(class.first(entry.cur()))) << 12);
        // 0x140121EE7: `xmem_mip_free_gpu_only`; 0x140121F02 the count.
        if let Some(bytes) = release_whole(entry.memory(), size).or((!small(size)).then_some(size)) {
            if bytes != 0 {
                t.pool_release(u64::from(bytes));
            }
        }
    } else if n >= w {
        // 0x140121CD4: the old in-place memory (in place -> whole).
        slot.set_requested(w);
        slot.pending().fetch_sub(1, Ordering::SeqCst);
        if slot.pending().load(Ordering::SeqCst) == 0 {
            slot.set_resident(entry.wanted());
            // 0x140121DF5
            t.slot_set_min_mip(texinfo, slot.shown(class));
        }
        let at = class.first(entry.cur());
        let bytes = ((u32::from(class.offset(at)) + u32::from(class.pages(at))) << 12).wrapping_add(0xFFFF) & 0x3FFF_0000;
        // 0x140121E56, 0x140121E62: the unmap and the address space's free.
        release_in_place(entry.memory());
        // 0x140121E73
        t.pool_release(u64::from(bytes));
    }
    0
}

/// In place of `tex_mip_release_ready_q(class key, levels, old memory)`
/// 0x144FD2620: whether the old memory of a releasing job has no read
/// still to land (the title asked whether its pages were I/O-pinned).
extern "system" fn release_ready(key: u64, levels: u64, old: u64) -> u64 {
    let t = at();
    let cur = (levels & 7) as u32;
    if cur == 0 {
        return 1;
    }
    let class = Class(t.g(t.m.globals.classes) + 56 * (key as usize & 0xFFF));
    let n = class.n();
    if n < cur && u64::from(n) < levels >> 61 {
        return 1;
    }
    // 0x144FD2697
    if !layer::is_handle(old) {
        warn(Warn::NotHandle, || format!("a releasing job's old memory is no handle ({old:#x})"));
        return 1;
    }
    u64::from(!layer::reads_pending(old))
}

/// In place of `tex_mip_drop_ready_q(texinfo, levels)` 0x144FD26E0:
/// whether the slot texture's handle has no read still to land (the title
/// asked whether the dropped levels' pages were I/O-pinned).
extern "system" fn drop_ready(texinfo: u64, levels: u64) -> u64 {
    let t = at();
    let texinfo = texinfo as usize;
    let (cur, w) = ((levels & 7) as u32, (levels >> 61) as u32);
    if cur == 0 && w == 0 {
        return 1;
    }
    let class = t.class(texinfo);
    if class.n() < cur {
        // 0x144FD2783
        if class.slices() == 0 {
            return 1;
        }
    } else if w != 0 {
        // 0x144FD272C
        return 1;
    }
    // 0x144FD2818, 0x144FD2762
    let handle = memory(t.slot(texinfo).texture());
    if !layer::is_handle(handle) {
        warn(Warn::NotHandle, || format!("a dropping texture's memory is no handle ({handle:#x})"));
        return 1;
    }
    u64::from(!layer::reads_pending(handle))
}

/// In place of `tex_mip_swap_in_levels(texinfo, entry)` 0x1443C4BF0: the
/// slot texture takes the job's levels. A whole set or a switch to a whole
/// set: the texture's memory becomes the job's handle and the job keeps the
/// old one for its release (the title rounded an old in-place address down
/// to 64 KiB; a handle is kept as it is). The view as the title's.
extern "system" fn swap_in(texinfo: u64, entry: u64) -> u64 {
    let (texinfo, entry) = (texinfo as usize, Entry(entry as usize));
    #[cfg(feature = "diagnostics")]
    let w = entry.wanted();
    swap_levels(at(), texinfo, entry);
    #[cfg(feature = "diagnostics")]
    if texinfo != 0 {
        larp_hle::texevents::mips::swapped(texinfo, w as u8);
    }
    0
}

/// The body of `tex_mip_swap_in_levels`.
fn swap_levels(t: &At, texinfo: usize, entry: Entry) {
    let slot = t.slot(texinfo);
    let texture = slot.texture();
    if texture == 0 {
        return;
    }
    let (cur, w) = (entry.cur(), entry.wanted());
    let class = t.class(texinfo);
    let n = class.n();
    if cur != 0 && (n >= cur || n >= w) {
        let old = memory(texture);
        let pitch = if n >= cur {
            // 0x1443C4C78
            let bytes = if n >= w {
                u32::from(class.pages(class.first(w))) << 12
            } else {
                class.size().wrapping_sub(u32::from(class.base()))
            };
            bytes >> 10
        } else {
            // 0x1443C4C9C
            4 * u32::from(class.pages(class.first(w)))
        };
        set_memory(texture, entry.memory());
        // SAFETY: the title's texture: the word +0xC and the dword +8.
        unsafe {
            let at = texture as usize;
            put::<u16>(at + 0xC, get::<u16>(at + 0xC) & 0xF000 | 0x400);
            put::<u32>(at + 8, pitch);
        }
        entry.set_memory(old);
        slot.pending().fetch_add(1, Ordering::SeqCst);
    } else {
        // 0x1443C4C52: the first residency, or in place -> in place.
        if slot.pending().load(Ordering::SeqCst) == 0 {
            slot.set_resident(entry.wanted());
        }
        entry.set_memory(0);
        slot.set_requested(entry.wanted());
    }
    // 0x1443C4D1E
    if !class.late_view() || entry.memory() == 0 {
        // 0x1443C4D8B
        t.set_min_mip(slot.texture(), slot.shown(class));
    }
}

/// In place of `tex_mip_slot_free_memory_q(texinfo, &slot.texture) ->
/// texture` 0x14516B5D0, with `tex_mip_free_fresh_range_q`: the slot
/// texture's handle released and the count given back (a small range at
/// its size), the slot returned to the free list.
extern "system" fn slot_free_memory(texinfo: u64, at_texture: u64) -> u64 {
    let t = at();
    let texinfo = texinfo as usize;
    // SAFETY: the title's slot field.
    let texture = unsafe { get::<u64>(at_texture as usize) };
    if memory(texture) != 0 {
        let class = t.class(texinfo);
        // SAFETY: the title's texinfo.
        let index = unsafe { get::<u16>(texinfo + 6) };
        let slot = t.slot(texinfo);
        let requested = u32::from(slot.requested());
        let in_place = if requested != 0 { class.n() < requested } else { class.n() == 0 };
        if in_place {
            // 0x14516B649
            free_texture_va(texture);
        } else {
            // SAFETY: the title's texinfo; `tex_mip_slot_requested_bytes_q(its
            // first dword, slot index)`.
            let bytes =
                unsafe { t.call2(t.m.calls.requested_bytes, u64::from(get::<u32>(texinfo)), u64::from(index)) } as u32;
            let size = t.round_size(bytes);
            // 0x14516B682: `tex_mip_free_fresh_range_q`, of the slot's texture.
            let owner = slot.texture();
            let given = release_whole(memory(owner), size).or((!small(size)).then_some(size));
            set_memory(owner, 0);
            if let Some(bytes) = given {
                if bytes != 0 {
                    // 0x14516B69D
                    t.pool_release(u64::from(bytes));
                }
            }
        }
    }
    // SAFETY: as above; `tex_mip_slot_push_free_q(texinfo)`.
    unsafe {
        put::<u64>(at_texture as usize, 0);
        t.call1(t.m.calls.push_free, texinfo as u64);
    }
    texture
}

/// A texture's address: its resource object's GPU address (vt+0x58), or
/// its memory field; a handle as it is. The title converted an address in
/// its CPU window to the GPU window; the two are published at one base.
fn texture_address(texture: usize) -> u64 {
    // SAFETY: the title's texture and, if it has one, its resource object.
    unsafe {
        let resource = get::<usize>(texture + 0x20);
        if resource != 0 {
            let address: extern "system" fn(usize) -> u64 = std::mem::transmute(get::<usize>(get::<usize>(resource) + 0x58));
            address(resource)
        } else {
            get(texture + 0x18)
        }
    }
}

/// In place of `tex_get_gpu_address(texture) -> address` 0x144ECC8F0. Its
/// callers left are not mip textures' (the copies, `tex_release`,
/// `tex_take_storage_or_release_deferred_q` with a resource object, the
/// aliased targets): a mip handle here is said. A loaded handle is asked
/// for by the title's promotion of a dictionary texture
/// (`tex_ensure_d3d_resource_at_address`, which makes a resource object at
/// it) and is given as it is.
extern "system" fn gpu_address(texture: u64) -> u64 {
    let address = texture_address(texture as usize);
    if layer::is_handle(address) && !layer::is_loaded(address) {
        warn(Warn::AddressOfHandle, || {
            format!("tex_get_gpu_address asked of texture {texture:#x}, whose memory is a handle ({address:#x})")
        });
    }
    address
}

/// The placed view of `texture` into `slot`: device method 0x230 through
/// `desc_create_placed_srv`, or, for a texture whose address
/// ([`texture_address`]: its resource object's, else its memory field) is
/// a handle, with a resource object or without one, the layer's view of
/// the handle, then the title's publication of the slot's record. No view
/// call carries a handle to the device.
fn placed_view(t: &At, texture: usize, resource: &Block<56>, view: &Block<64>, slot: u64) -> u64 {
    if layer::is_handle(texture_address(texture)) {
        // SAFETY: the two blocks live through the call; the slot is the
        // view's, then `desc_publish_record(slot, 0)`.
        unsafe {
            layer::view(resource.at() as *const [u32; 14], view.at() as *const [u32; 16], slot);
            t.call2(t.m.calls.publish_record, slot, 0)
        }
    } else {
        // SAFETY: `desc_create_placed_srv(resource desc, view desc, slot)`.
        unsafe { t.call3(t.m.calls.create_placed_srv, resource.at() as u64, view.at() as u64, slot) }
    }
}

/// The view description's 16 dwords of device method 0x230 for `srv`, at
/// the texture's address: `sub_144ECC890`, then the address (dwords
/// 10/11) and dword 15 (-4 for description flag 0x40 of byte +0x45, else 3).
fn view_words(t: &At, texture: usize, srv: &Block<40>) -> Block<64> {
    let mut view = Block::<64>::new();
    // SAFETY: `sub_144ECC890(out, srv)`; the blocks live through the call.
    unsafe { t.call2(t.m.calls.view_desc, view.at_mut() as u64, srv.at() as u64) };
    view.u64(0x28, texture_address(texture));
    // SAFETY: the title's texture.
    let flags = unsafe { get::<u8>(texture + 0x45) };
    view.u32(0x3C, if flags & 0x40 != 0 { 0xFFFF_FFFC } else { 3 });
    view
}

/// In place of `desc_write_texture_srv(view, texture, params) -> bool`
/// 0x14501F530: the title's choice of view kind, format and range; the
/// placed view at a handle is the layer's.
extern "system" fn write_view(view: u64, texture: u64, params: u64) -> u64 {
    let t = at();
    let (view, tex, p) = (view as usize, texture as usize, params as usize);
    let mut slot = 0u64;
    // SAFETY: `desc_view_pool_alloc_thunk(&slot)`; the title's view.
    unsafe {
        t.call1(t.m.calls.view_alloc, &mut slot as *mut u64 as u64);
        put::<u64>(view + 0x18, slot);
    }
    // SAFETY (these four): the title's texture and view parameters, alive
    // for the call.
    let pb = |o: usize| unsafe { get::<u8>(p + o) };
    let tb = |o: usize| unsafe { get::<u8>(tex + o) };
    let p32 = |o: usize| unsafe { get::<u32>(p + o) };
    let p64 = |o: usize| unsafe { get::<u64>(p + o) };
    let mut srv = Block::<40>::new();
    let texture_format = u32::from(tb(0x3F));
    let mut format = if pb(0x1A) != 0 { u32::from(pb(0x1A)) } else { texture_format };
    let mapping = p32(0);
    srv.u32(8, if mapping == 2 { 0x1688 } else { (mapping & 0xFFFF_EFFF) ^ 0x1924 });
    let c = u32::from(pb(0x18));
    // 0x14501F5AD: the format's plane by params+0x18.
    match texture_format {
        0x37 => {
            if c != 1 {
                return 0;
            }
            format = 0x38;
        }
        0x76 => {
            if c.wrapping_sub(1) as u8 > 1 {
                return 0;
            }
            format = 0x77 + u32::from(c == 2);
        }
        0x14 => {
            if c.wrapping_sub(1) as u8 > 1 {
                return 0;
            }
            format = 0x15 + u32::from(c == 2);
        }
        0x28 => {
            if c != 1 {
                return 0;
            }
            format = 0x29;
        }
        _ => {
            if c != 0 && !(c == 1 && texture_format == 0x38) {
                return 0;
            }
        }
    }
    srv.u32(0, format);
    let f14 = p32(0x14) as f32;
    // SAFETY: as above.
    let (array, dim, msaa, flags13) = unsafe { (get::<u16>(tex + 0x3C), tb(0x3E), tb(0x41), get::<i8>(tex + 0x45)) };
    // 0x14501F5F5: the view kind, by params+0x19 or by the texture.
    let kind = match pb(0x19) {
        0 => match dim {
            1 if msaa != 0 => if array > 1 || flags13 < 0 { 7 } else { 6 },
            1 => if array > 1 || flags13 < 0 { 5 } else { 4 },
            0 => if array > 1 || flags13 < 0 { 3 } else { 2 },
            2 => if array > 6 || flags13 < 0 { 10 } else { 9 },
            3 => 8,
            _ => return 0,
        },
        1 | 12 => return 0,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 6,
        6 => 5,
        7 => 7,
        8 => 9,
        9 => 10,
        10 | 11 => 8,
        _ => 0,
    };
    match kind {
        4 => {
            // 0x14501F630
            srv.u32(4, 4);
            srv.f32(0x1C, f14);
            srv.u64(0x10, p64(4));
            srv.u32(0x18, u32::from(format == 0x16 || format == 0x78));
        }
        2 | 9 | 8 => {
            // 0x14501F72F, 0x14501F780, 0x14501F7EF
            srv.u32(4, kind);
            srv.u64(0x10, p64(4));
            srv.f32(0x18, f14);
        }
        5 => {
            // 0x14501F7C0
            srv.u32(4, 5);
            // SAFETY: the parameters' 16 bytes from +4.
            unsafe { srv.copy16(0x10, p + 4) };
            srv.f32(0x24, f14);
        }
        10 => {
            // 0x14501F851
            srv.u32(4, 10);
            srv.u64(0x10, p64(4));
            srv.u32(0x18, p32(0xC).wrapping_mul(6));
            srv.u32(0x1C, p32(0x10));
            srv.f32(0x20, f14);
        }
        3 => {
            // 0x14501F8D5
            srv.u32(4, 3);
            // SAFETY: the parameters' 16 bytes from +4.
            unsafe { srv.copy16(0x10, p + 4) };
            srv.f32(0x20, f14);
        }
        6 => {
            // 0x14501F8AB
            srv.u32(4, 6);
            srv.u32(0x10, 0);
        }
        7 => {
            // 0x14501F8EA
            srv.u32(4, 7);
            srv.u64(0x10, p64(0xC));
        }
        _ => {}
    }
    // 0x14501F664: the alias format's view.
    let alias = if pb(0x1B) == 1 { u32::from(tb(0x4B)) } else { 0 };
    if alias != 0 {
        srv.u32(0, alias);
    } else if t.tracked(tex) {
        // 0x14501F753: `desc_create_srv(resource, srv, slot)`.
        // SAFETY: the texture's resource object; the block lives through it.
        unsafe { t.call3(t.m.calls.create_srv, get::<u64>(tex + 0x20), srv.at() as u64, slot) };
        return 1;
    }
    // 0x14501F686
    let words = view_words(t, tex, &srv);
    let mut resource = Block::<56>::new();
    if alias != 0 {
        // 0x14501F7FC: the resource object's own description (vt+0x50),
        // the alias format, the render-target and unordered-access flags
        // cleared.
        // SAFETY: the texture's resource object, which the title's path
        // takes as there.
        unsafe {
            let object = get::<usize>(tex + 0x20);
            if layer::is_handle(get::<u64>(tex + 0x18)) {
                warn(Warn::ViewOfHandle, || format!("an alias-format view of texture {tex:#x}, whose memory is a handle"));
            }
            let describe: extern "system" fn(usize, usize) -> u64 =
                std::mem::transmute(get::<usize>(get::<usize>(object) + 0x50));
            describe(object, resource.at_mut());
        }
        resource.u32(0x20, alias);
        resource.0[0x30] &= 0xFA;
    } else {
        // SAFETY: the title's texture: its bind flags (+0xE).
        t.d3d_desc(&mut resource, tex + 0x38, unsafe { get::<u16>(tex + 0xE) });
    }
    // 0x14501F6FE
    placed_view(t, tex, &resource, &words, slot);
    1
}

/// In place of `desc_rewrite_texture_srv_mip_range(view, first level,
/// mode)` 0x144ECC510: the view of the texture's levels from `first` on
/// (15: its coarsest only). For a texture whose memory is a handle the cube
/// view keeps the full description and names its first level, as every
/// other kind, where the title shifted the description to start at the
/// level (a range laid out coarsest first, cut at its address).
extern "system" fn rewrite_view(view: u64, first: u64, mode: u64) -> u64 {
    let t = at();
    let view = view as usize;
    // SAFETY: the title's view and its texture.
    let tex = unsafe { get::<usize>(view + 8) };
    let slot = unsafe { get::<u64>(view + 0x18) };
    let tb = |o: usize| unsafe { get::<u8>(tex + o) };
    let format = u32::from(tb(0x3F));
    let levels = u32::from(tb(0x42));
    let mut first = first as u32;
    if first == 15 {
        // 0x144ECC66C
        first = levels.wrapping_sub(1);
    }
    let mut srv = Block::<40>::new();
    srv.u32(0, format);
    let mode = mode as u32;
    srv.u32(8, if mode == 2 { 0x1688 } else { (mode & 0xFFFF_EFFF) ^ 0x1924 });
    // SAFETY: as above.
    let (array, dim, flags12, flags13) = unsafe { (get::<u16>(tex + 0x3C), tb(0x3E), tb(0x44), get::<i8>(tex + 0x45)) };
    let mut shifted = false;
    if (dim < 2 && array >= 2) || (dim == 2 && array >= 7) || flags13 < 0 {
        // 0x144ECC758
        srv.u32(4, 5);
        srv.u32(0x10, first);
        srv.u32(0x14, levels.wrapping_sub(first));
        srv.u32(0x18, 0);
        srv.u32(0x1C, if dim == 3 { 1 } else { u32::from(array) });
        srv.u32(0x20, u32::from(format == 0x16));
        srv.u32(0x24, 0);
    } else if dim == 2 {
        // 0x144ECC67F
        srv.u32(4, 9);
        srv.u32(0x10, first);
        srv.u32(0x14, levels.wrapping_sub(first));
        srv.u32(0x18, 0);
        // SAFETY: as above.
        let handle = unsafe { get::<usize>(tex + 0x20) == 0 && layer::is_handle(get::<u64>(tex + 0x18)) };
        shifted = flags12 & 0x10 == 0 && !t.tracked(tex) && first != levels.wrapping_sub(1) && !handle;
    } else if dim == 3 && array >= 2 {
        // 0x144ECC79C
        srv.u32(4, 8);
        srv.u32(0x10, first);
        srv.u32(0x14, levels.wrapping_sub(first));
        srv.u32(0x18, 0);
    } else {
        // 0x144ECC5B0
        srv.u32(4, 4);
        srv.u32(0x10, first);
        srv.u32(0x14, levels.wrapping_sub(first));
        srv.u32(0x18, u32::from(format == 0x16));
        srv.u32(0x1C, 0);
    }
    if !shifted && t.tracked(tex) {
        // 0x144ECC7D5
        // SAFETY: the texture's resource object; the block lives through it.
        return unsafe { t.call3(t.m.calls.create_srv, get::<u64>(tex + 0x20), srv.at() as u64, slot) };
    }
    if shifted {
        // 0x144ECC6C6: the view from level 0 of a description that starts
        // at `first`.
        srv.u32(0x10, 0);
    }
    let words = view_words(t, tex, &srv);
    let mut resource = Block::<56>::new();
    // SAFETY: the title's texture: its bind flags (+0xE).
    t.d3d_desc(&mut resource, tex + 0x38, unsafe { get::<u16>(tex + 0xE) });
    if shifted {
        let shift = first & 0x3F;
        resource.u64(0x10, resource.get64(0x10) >> shift);
        resource.u32(0x18, resource.get32(0x18) >> (first & 0x1F));
        resource.u16(0x1E, resource.get_u16(0x1E).wrapping_sub(first as u16));
    }
    // 0x144ECC658
    placed_view(t, tex, &resource, &words, slot)
}

/// Calls of the reader that found no plain image of its texture yet.
static NO_IMAGE: AtomicU64 = AtomicU64::new(0);

/// The calling thread's static TLS block exists: as the title tests it
/// (byte +8 of the block) before it uses a readback item, and makes it.
fn tls_ready(t: &At) {
    let array: usize;
    // SAFETY: reads the TEB's pointer to the calling thread's TLS array.
    unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) array, options(nostack, readonly, preserves_flags)) };
    // SAFETY: the thread's TLS array and the title's slot in it; the title's
    // `TlsIndex`.
    unsafe {
        let block = get::<usize>(array + 8 * get::<u32>(t.g(t.m.globals.tls_index)) as usize);
        if get::<u8>(block + 8) == 0 {
            t.call0(t.m.calls.tls_init);
        }
    }
}

/// In place of `tex_hashed_texture_readback_once_q()` 0x140123730: the one
/// mip texture the title's CPU reads, read once into the title's table of
/// 16-byte texels. The title copied the texture's memory to the readback
/// item's buffer on the card and read it three frames later; the layer
/// keeps a plain image of the texture's finest level when it detiles it,
/// and the item is pointed at that image in its plain-image mode (+0x4A),
/// which the title's own texel reader (`tex_readback_item_texel_address_q`)
/// reads in rows. While the layer has no image the reader returns and the
/// title calls it again (counted).
extern "system" fn readback_once() -> u64 {
    let t = at();
    let g = &t.m.globals;
    // SAFETY: the title's globals, dictionary, texture and readback item;
    // the table of texels is the title's (16 bytes each).
    unsafe {
        if get::<u8>(t.g(g.readback_done)) != 0 {
            return 0;
        }
        let dictionary = u64::from(get::<u32>(t.g(g.readback_dict)));
        // 0x14012389D
        if t.call1(t.m.calls.dict_ready, dictionary) as u8 == 0 {
            return 0;
        }
        let texture = t.call2(t.m.calls.texture_by_hash, dictionary, g.readback_hash);
        put::<u64>(t.g(g.readback_texture), texture);
        if texture == 0 {
            // (Not there before its first residency: the title asks again.)
            return 0;
        }
        let handle = memory(texture);
        if !layer::is_handle(handle) {
            warn(Warn::Reader, || format!("the CPU reader's texture's memory is no handle ({handle:#x})"));
            return 0;
        }
        if !CPU_READ.lock().unwrap_or_else(|e| e.into_inner()).contains(&handle) {
            warn(Warn::Reader, || format!("the CPU reader's texture's handle {handle:#x} was not handed out for it"));
        }
        let Some(image) = layer::cpu_image(handle) else {
            if NO_IMAGE.fetch_add(1, Ordering::Relaxed) == 0 {
                tracing::debug!("mips: the CPU reader's texture has no plain image yet; it is asked again at the next call");
            }
            return 0;
        };
        // 0x1401238D4
        let item = t.call1(t.m.calls.readback_item, texture) as usize;
        put::<u64>(t.g(g.readback_item), item as u64);
        if item == 0 {
            return 0;
        }
        tls_ready(t);
        let (width, height) = (u32::from(get::<u16>(item + 8)), u32::from(get::<u16>(item + 0xA)));
        let depth = if get::<u8>(item + 0xE) == 3 { u32::from(get::<u16>(item + 0xC)).max(1) } else { 1 };
        let format = get::<u8>(item + 0xF);
        let blocks =
            format.wrapping_sub(70) < 15 || format.wrapping_sub(94) < 6 || format.wrapping_sub(121) < 4;
        // The image as the item's plain-image mode reads it: rows (of 4x4
        // blocks for a block-compressed format) at a pitch, slices at a pitch.
        let layout: Option<(u32, u32, u64, u64)> = if blocks {
            let block = (2 * t.call1(t.m.calls.bits_per_element, u64::from(format)) as u32) & 0x1FFF_FFFE;
            let (wide, high) = (((width + 3) & !3) >> 2, ((height + 3) & !3) >> 2);
            let row = block.wrapping_mul(wide);
            Some((row, high, u64::from(row), u64::from(row) * u64::from(high)))
        } else {
            let object = get::<usize>(item + 0x38);
            if object != 0 && get::<usize>(get::<usize>(object) + 24) == t.f(t.m.calls.linear_offset) {
                let row = get::<u32>(object + 48).wrapping_mul(width);
                Some((row, height, u64::from(get::<u32>(object + 32)), u64::from(get::<u32>(object + 36))))
            } else {
                None
            }
        };
        let fits = image.width == width && image.height == height && image.depth == depth;
        let Some((row, rows, pitch, slice)) = layout.filter(|_| fits) else {
            warn(Warn::ReaderImage, || {
                format!(
                    "the CPU reader's image ({}x{}x{}) does not fit its item ({width}x{height}x{depth}, format {format}), \
                     or the item's layout is not the title's plain one: its table is left empty",
                    image.width, image.height, image.depth
                )
            });
            finish_readback(t, item);
            return 0;
        };
        if image.row_bytes != row || image.rows != rows || pitch < u64::from(row) {
            warn(Warn::ReaderImage, || {
                format!(
                    "the CPU reader's image has rows of {} bytes, {} a slice; its item reads {row}, {rows} at a pitch of {pitch}",
                    image.row_bytes, image.rows
                )
            });
        }
        let copy = u64::from(image.row_bytes.min(row));
        let length = slice * u64::from(depth - 1) + pitch * u64::from(rows.max(1) - 1) + u64::from(row);
        let mut plain = vec![0u8; length as usize];
        for z in 0..u64::from(depth) {
            for y in 0..u64::from(rows.min(image.rows)) {
                let from = ((z * u64::from(image.rows) + y) * u64::from(image.row_bytes)) as usize;
                let to = (slice * z + pitch * y) as usize;
                if let Some(bytes) = image.bytes.get(from..from + copy as usize) {
                    plain[to..to + copy as usize].copy_from_slice(bytes);
                }
            }
        }
        put::<u64>(item + 0x18, plain.as_ptr() as u64);
        put::<u8>(item + 0x4A, 1);
        // 0x1401237C5: byte +0x121A4 of the context at +0x12A8 of the
        // thread's block of the title's := 1, as the title writes it
        // before its reads.
        put::<u8>(get::<usize>(crate::hooks::title_tls_block() + 0x12A8) + 0x121A4, 1);
        // 0x1401237E6: every texel through the item's reader (vt+0).
        let texel: extern "system" fn(usize, usize, u64, u64, u64, u64, u64, u64, u64) -> u64 =
            std::mem::transmute(get::<usize>(get::<usize>(item)));
        let table = t.g(g.readback_table);
        let mut out = Block::<16>::new();
        let mut row_start = 0i32;
        for x in 0..width {
            for y in 0..height {
                texel(item, out.at_mut(), u64::from(x), u64::from(y), 0, 0, 0, 2, 0);
                let index = row_start.wrapping_add(y as i32) as i64;
                put::<[u8; 16]>((table as i64 + 16 * index) as usize, out.0);
            }
            row_start = row_start.wrapping_add(height as i32);
        }
        drop(plain);
        finish_readback(t, item);
        tracing::debug!(
            "mips: the CPU reader's texture read ({width}x{height}) after {} calls with no image",
            NO_IMAGE.load(Ordering::Relaxed)
        );
    }
    0
}

/// The reader's item freed (its copy destination +0x50, then the item) and
/// the done flag set: 0x140123876.
fn finish_readback(t: &At, item: usize) {
    let g = &t.m.globals;
    tls_ready(t);
    // SAFETY: the title's item and globals.
    unsafe {
        t.call1(t.m.calls.item_free_dest, item as u64);
        t.call1(t.m.calls.item_free, item as u64);
        put::<u64>(t.g(g.readback_item), 0);
        put::<u8>(t.g(g.readback_done), 1);
    }
}

/// In place of `tex_init_loaded_q(texture, &map) -> texture` 0x140325090: a
/// loaded texture's place, the title's lines in the title's order; where
/// the title passed the texture's memory to `tex_create_d3d_resource`, a
/// loaded handle for the description as it then stands, with the bytes at
/// that memory (whole there: a resource's chunks are read before its place).
/// What `tex_create_d3d_resource` does with the handle is the title's own;
/// once it has returned the layer is told whether the memory field names
/// the handle (a handle nothing names is released there by the layer).
extern "system" fn init_loaded(texture: u64, map: u64) -> u64 {
    let t = at();
    let c = &t.m.calls;
    let tex = texture as usize;
    // SAFETY: the title's texture, being placed, and its map; the title's
    // functions of these arguments; the blocks live through each call.
    unsafe {
        // 0x14032509B: the resource base fixes +0x18, +0x28 and +0x30.
        t.call2(c.place_base, texture, map);
        // 0x1403250AB
        put::<usize>(tex, t.g(t.m.globals.loaded_vtable));
        let bind = get::<u16>(tex + 0xE);
        // 0x1403250B4
        if t.call1(c.needs_state_track, u64::from(bind)) as u8 != 0 {
            // 0x1403250D5: slices 1 for a volume, else the array size.
            let slices = if get::<u8>(tex + 0x3E) != 3 { u32::from(get::<u16>(tex + 0x3C)) } else { 1 };
            // 0x1403250D9
            t.call4(c.alloc_state_track, texture, u64::from(get::<u8>(tex + 0x42)), u64::from(slices), u64::from(bind));
        }
        // 0x1403250EB: count * stride, the texture's bytes.
        let size = (u32::from(get::<u16>(tex + 0xC)) & 0xFFF).wrapping_mul(get::<u32>(tex + 8));
        let plain = || t.call1(c.plain_size, (tex + 0x38) as u64) as u32;
        // 0x1403250F6: the level count cut, one at a time and not below 1,
        // while the bytes are under the description's.
        if size < plain() {
            let mut levels = get::<u8>(tex + 0x42).wrapping_sub(1);
            loop {
                put::<u8>(tex + 0x42, levels);
                if levels < 2 {
                    break;
                }
                let bytes = plain();
                levels = levels.wrapping_sub(1);
                if size >= bytes {
                    break;
                }
            }
        }
        // 0x140325118
        let memory = get::<u64>(tex + 0x18);
        let handle = if memory == 0 || layer::is_handle(memory) {
            warn(Warn::LoadedMemory, || {
                format!("loaded texture {tex:#x} placed with memory {memory:#x}: no handle is handed out for it")
            });
            None
        } else {
            let mut desc = Block::<56>::new();
            t.d3d_desc(&mut desc, tex + 0x38, bind);
            let (rows, words) = row_dimensions(get::<u16>(tex + 0x38));
            Some(layer::hand_out_loaded(&layer::Loaded {
                texture: tex,
                desc: std::array::from_fn(|i| desc.get32(4 * i)),
                memory: memory as usize,
                size: u64::from(size),
                row_prefix_len: (rows * words * 4) as usize,
            }))
        };
        // placement {0, 0, memory, count * stride}, dword +32 and byte +36 0.
        let mut placement = Block::<48>::new();
        placement.u64(0x10, handle.unwrap_or(memory));
        placement.u64(0x18, u64::from(size));
        // 0x140325141
        let created = t.call4(c.create_resource, texture, placement.at() as u64, 0, 0) as u8 != 0;
        if let Some(handle) = handle {
            layer::field_names(handle, get::<u64>(tex + 0x18) == handle);
        }
        if !created {
            unreached(0x1_4032_522D, "tex_create_d3d_resource failed for a loaded texture");
        }
        // 0x140325152
        t.call1(c.view_init, get::<u64>(tex + 0x28));
        let srv = get::<usize>(tex + 0x28);
        // 0x14032515B: the view's kind by dimension.
        let (array, flags13) = (get::<u16>(tex + 0x3C), get::<i8>(tex + 0x45));
        let (dimension, kind) = match get::<u8>(tex + 0x3E) {
            // 0x1403251EF
            0 => (0u8, if array <= 1 && flags13 >= 0 { 0x20u8 } else { 0x30 }),
            // 0x140325244
            1 if get::<u8>(tex + 0x41) != 0 => (1, if array <= 1 && flags13 >= 0 { 0x50 } else { 0x70 }),
            // 0x140325179
            1 => (1, if array <= 1 && flags13 >= 0 { 0x40 } else { 0x60 }),
            // 0x14032520D
            2 => (2, if array <= 6 && flags13 >= 0 { 0x80 } else { 0x90 }),
            // 0x14032523B
            3 => (3, 0xA0),
            // 0x140325262
            _ => (4, 0x10),
        };
        // 0x140325199
        put::<usize>(srv + 8, tex);
        put::<u8>(srv + 0x10, kind | dimension);
        put::<u32>(srv + 0x12, u32::MAX);
        put::<u16>(srv + 0x16, u16::MAX);
        // 0x1403251B8: the parameters: +0 the texture's word +0x4C, +4 every
        // level and slice (the title's 16 bytes), +0x14 0.
        let mut params = Block::<32>::new();
        params.copy16(4, t.g(t.m.globals.view_params_all));
        params.u64(0x14, 0);
        params.u32(0, u32::from(get::<u16>(tex + 0x4C)));
        let mut packed = Block::<16>::new();
        // 0x1403251CB
        t.call3(c.view_params_clamp, texture, packed.at_mut() as u64, params.at_mut() as u64);
        // 0x1403251DA: the view writer, replaced above.
        if write_view(srv as u64, texture, params.at() as u64) as u8 == 0 {
            unreached(0x1_4032_5233, "desc_write_texture_srv failed for a loaded texture");
        }
    }
    texture
}

/// In place of `tex_release(texture)` 0x144FB0460, for every texture: its
/// resource object and owned memory given up now, the title's lines; and
/// the layer told that the memory field no longer names a loaded handle
/// (+0x18 is left as the title leaves it).
extern "system" fn release(texture: u64) -> u64 {
    let t = at();
    let c = &t.m.calls;
    let tex = texture as usize;
    // SAFETY: the title's texture, its attribute list and functions; the
    // parts block lives through the call.
    unsafe {
        let memory = get::<u64>(tex + 0x18);
        // 0x144FB0465
        if get::<u8>(tex + 0x44) & 0x40 != 0 && memory != 0 {
            unreached(0x1_44FB_0508, "tex_release of a texture with description flag 0x40 and memory");
        }
        // 0x144FB0479: the parts {+0 the object, +8 the owned memory's
        // address, +0x10 dword +0x14, +0x14 mem & 3, +0x15 mem & 0x40}.
        let mut parts = Block::<32>::new();
        parts.u64(0, get::<u64>(tex + 0x20));
        let mut flags = get::<u16>(tex + 0x10);
        let address = if flags & 4 != 0 {
            // 0x144FB04D2
            let address = gpu_address(texture);
            flags = get::<u16>(tex + 0x10);
            address
        } else {
            0
        };
        parts.u64(8, address);
        parts.u32(0x10, get::<u32>(tex + 0x14));
        parts.0[0x14] = (flags & 3) as u8;
        parts.0[0x15] = ((flags >> 6) & 1) as u8;
        if get::<u8>(tex + 0xE) & 0x40 != 0 {
            // 0x144FB04DD: a depth texture. Not owned: its attribute of kind
            // 2 decides (0xFF at +0x11, or none: a private reservation).
            let private = flags & 4 != 0 || private_memory(tex);
            // 0x144FB04E2
            if private && get::<u8>(tex + 0x45) & 4 != 0 {
                // 0x144FB04F0, 0x144FB0500: VirtualFree(address, 0,
                // MEM_RELEASE) through the title's import.
                let at = t.call2(c.cpu_address_of, memory, get::<u64>(tex + 0x20));
                let free: extern "system" fn(u64, u64, u32) -> i32 =
                    std::mem::transmute(get::<usize>(t.g(t.m.globals.virtual_free)));
                own_memory::take(at as usize);
                free(at, 0, 0x8000);
            }
        }
        // Not the title's: its own block from `tex_create_d3d_resource`'s
        // call of XMemVirtualAlloc, when the lines above did not give it back
        // (any texture but a private depth texture with +0x45 bit 4; the
        // Ultrawide patch sends every texture there), by the depth lines'
        // test and call. A texture over another's memory has the attribute
        // of kind 2 and is left alone.
        if flags & 4 == 0 && own_memory::any() && private_memory(tex) {
            let at = t.call2(c.cpu_address_of, memory, get::<u64>(tex + 0x20));
            if own_memory::take(at as usize) {
                let free: extern "system" fn(u64, u64, u32) -> i32 =
                    std::mem::transmute(get::<usize>(t.g(t.m.globals.virtual_free)));
                free(at, 0, 0x8000);
            }
        }
        // 0x144FB04BC
        t.call1(c.release_parts, parts.at() as u64);
        put::<u64>(tex + 0x20, 0);
        if layer::is_loaded(memory) {
            layer::field_names(memory, false);
            RAMP_IMAGES.write().unwrap_or_else(|e| e.into_inner()).remove(&memory);
            ROWS_MISSING.lock().unwrap_or_else(|e| e.into_inner()).remove(&memory);
        }
    }
    0
}

/// Whether the texture's memory is its own by `tex_release`'s test
/// (0x144FB050E): no attribute of kind 2, or one with 0xFF at +0x11.
///
/// # Safety
/// `tex` is the title's texture.
unsafe fn private_memory(tex: usize) -> bool {
    // SAFETY: the texture's attribute list, as the caller says.
    unsafe {
        let mut node = get::<u64>(tex + 0x30);
        while node != 0 {
            let word = get::<u64>(node as usize);
            if word & 7 == 2 {
                return get::<u8>(node as usize + 0x11) == 0xFF;
            }
            node = word & !7;
        }
    }
    true
}

/// The texture's loaded handle: its address ([`texture_address`]) when
/// that is one.
fn loaded_handle(texture: usize) -> Option<u64> {
    if texture == 0 {
        return None;
    }
    let address = texture_address(texture);
    layer::is_loaded(address).then_some(address)
}

/// The block formats, as the title tests a format byte (70..84, 94..99,
/// 121..124).
fn block_format(format: u8) -> bool {
    format.wrapping_sub(70) < 15 || format.wrapping_sub(94) < 6 || format.wrapping_sub(121) < 4
}

/// The plain image of a texture's level, as the title lays one out
/// (`tex_cpu_detile_copy_q`): rows of `row` bytes (of blocks for a block
/// format) at a pitch of `row`, `rows` of them, `depth` slices at a pitch of
/// `slice`.
#[derive(Clone, Copy)]
struct Measures {
    row: u32,
    slice: u32,
    rows: u32,
    depth: u32,
}

/// Copies `image` into `len` bytes at `to` laid out by `m`; `what` names the
/// reader. Measures that differ from the image's are said; what lies in
/// both is copied.
///
/// # Safety
/// `to` is writable for `len` bytes.
unsafe fn lay_out(image: &layer::CpuImage, m: Measures, to: *mut u8, len: usize, what: &str) {
    let slice = image.row_bytes as usize * image.rows as usize;
    let slices = if slice != 0 { image.bytes.len() / slice } else { 0 };
    if image.row_bytes != m.row || image.rows != m.rows || slices < m.depth as usize {
        warn(Warn::LoadedImage, || {
            format!(
                "{what}: the level's image has rows of {} bytes, {} a slice, {slices} slices; its layout {} bytes, {} \
                 rows, {} slices",
                image.row_bytes, image.rows, m.row, m.rows, m.depth
            )
        });
    }
    let copy = image.row_bytes.min(m.row) as usize;
    for z in 0..(m.depth as usize).min(slices) {
        for y in 0..m.rows.min(image.rows) as usize {
            let from = z * slice + y * image.row_bytes as usize;
            let at = z * m.slice as usize + y * m.row as usize;
            if at + copy <= len
                && let Some(bytes) = image.bytes.get(from..from + copy)
            {
                // SAFETY: inside the caller's `len` bytes.
                unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.add(at), copy) };
            }
        }
    }
}

/// A layout object of this module's: 72 bytes in the shape of the title's
/// XG layout object (`tex_xg_layout_create_q`, `tex_xg_layout_init_q`;
/// vtable `off_1461ECEF0`), its fields what the title's would hold for a
/// plain image of the level, and a vtable whose eight entries answer for
/// that plain image. No XG texture computer (+8 is 0): the title's readers
/// call the vtable's entries, or devirtualise the texel offset only when the
/// slot is the title's own function, which this vtable's is not.
// The fields the layer does not read are the title's to read.
#[allow(dead_code)]
#[repr(C)]
pub struct PlainLayout {
    vtable: &'static LayoutVtable,
    /// +8: the title's XG texture computer; none.
    computer: u64,
    /// +16: the row pitch of the level's tiled image; here the plain one.
    tiled_row: u32,
    /// +20 the level, +24 the subresource (level + slice * levels), +28 the
    /// slice the texel offset takes in place of the caller's z (0: none).
    level: u32,
    subresource: u32,
    slice_index: u32,
    /// +32 the row pitch, +36 the slice pitch, +40 the rows (of blocks),
    /// +44 the slices, as [`Measures`].
    row: u32,
    slice: u32,
    rows: u32,
    depth: u32,
    /// +48: the format's bits per element / 8, as the title's.
    bytes_per_element: u32,
    pad: u32,
    /// +56 the tiled image's bytes, +64 a tiled slice's: here the plain
    /// image's.
    size: u64,
    slice_size: u64,
    /// The layer's, past the title's 72 bytes: the bytes of an element, of
    /// a block for a block format (the readers of a block format pass block
    /// coordinates).
    element: u32,
}

const _: () = assert!(std::mem::offset_of!(PlainLayout, row) == 32);
const _: () = assert!(std::mem::offset_of!(PlainLayout, bytes_per_element) == 48);
const _: () = assert!(std::mem::offset_of!(PlainLayout, slice_size) == 64);
const _: () = assert!(std::mem::offset_of!(PlainLayout, element) == 72);

impl PlainLayout {
    fn measures(&self) -> Measures {
        Measures { row: self.row, slice: self.slice, rows: self.rows, depth: self.depth }
    }
}

/// The title's eight layout entries, in its order.
// Called by title code only.
#[allow(dead_code)]
#[repr(C)]
struct LayoutVtable {
    /// +0 (object, delete) -> object.
    destroy: extern "system" fn(*mut PlainLayout, u32) -> *mut PlainLayout,
    /// +8 -> +48.
    bytes_per_element: extern "system" fn(*const PlainLayout) -> u32,
    /// +16 (object, x, y, z, sample) -> the element's offset.
    texel_offset: extern "system" fn(*const PlainLayout, u32, u32, u32, u32) -> u64,
    /// +24 (object, x, y, z) -> +48 * x + +32 * y + +36 * z.
    linear_offset: extern "system" fn(*const PlainLayout, u32, u32, u32) -> u32,
    /// +32 (object, to the image, from a plain image) -> bool: rows in.
    tile_copy: extern "system" fn(*const PlainLayout, *mut u8, *const u8) -> u8,
    /// +40 (object, to a plain image, from the image) -> bool: rows out.
    detile_copy: extern "system" fn(*const PlainLayout, *mut u8, *const u8) -> u8,
    /// +48 -> +64.
    slice_size: extern "system" fn(*const PlainLayout) -> u64,
    /// +56 -> +36 * +44: the plain image's bytes.
    plain_size: extern "system" fn(*const PlainLayout) -> u32,
}

static LAYOUT_VTABLE: LayoutVtable = LayoutVtable {
    destroy: layout_destroy,
    bytes_per_element: layout_bytes_per_element,
    texel_offset: layout_texel_offset,
    linear_offset: layout_linear_offset,
    tile_copy: layout_copy,
    detile_copy: layout_copy,
    slice_size: layout_slice_size,
    plain_size: layout_plain_size,
};

/// The layer's layout objects live for the process: one asked to be
/// destroyed is left as it is.
extern "system" fn layout_destroy(layout: *mut PlainLayout, _delete: u32) -> *mut PlainLayout {
    layout
}

extern "system" fn layout_bytes_per_element(layout: *const PlainLayout) -> u32 {
    // SAFETY: an object of this module's.
    unsafe { (*layout).bytes_per_element }
}

/// The offset of element (x, y, z) in the plain image: blocks for a block
/// format, as the views' readers pass them (`tex_cpu_view_bc1_fetch_vfn_q`,
/// `tex_cpu_view_bc7_fetch_vfn_q`: x >> 2, y >> 2). z is +28 when that is
/// set, as the title's `tex_xg_layout_texel_offset_vfn_q` takes it.
extern "system" fn layout_texel_offset(layout: *const PlainLayout, x: u32, y: u32, z: u32, _sample: u32) -> u64 {
    // SAFETY: as above.
    let l = unsafe { &*layout };
    let z = if l.slice_index != 0 { l.slice_index } else { z };
    u64::from(x) * u64::from(l.element) + u64::from(y) * u64::from(l.row) + u64::from(z) * u64::from(l.slice)
}

extern "system" fn layout_linear_offset(layout: *const PlainLayout, x: u32, y: u32, z: u32) -> u32 {
    // SAFETY: as above.
    let l = unsafe { &*layout };
    l.bytes_per_element.wrapping_mul(x).wrapping_add(l.row.wrapping_mul(y)).wrapping_add(l.slice.wrapping_mul(z))
}

/// Rows in or out: the image and the plain image are laid out alike.
extern "system" fn layout_copy(layout: *const PlainLayout, to: *mut u8, from: *const u8) -> u8 {
    // SAFETY: as above; the title's caller passes images of the plain size.
    unsafe {
        let bytes = (*layout).slice as usize * (*layout).depth as usize;
        if to as *const u8 != from && bytes != 0 {
            std::ptr::copy_nonoverlapping(from, to, bytes);
        }
    }
    1
}

extern "system" fn layout_slice_size(layout: *const PlainLayout) -> u64 {
    // SAFETY: as above.
    unsafe { (*layout).slice_size }
}

extern "system" fn layout_plain_size(layout: *const PlainLayout) -> u32 {
    // SAFETY: as above.
    unsafe { (*layout).slice.wrapping_mul((*layout).depth) }
}

/// A layout object of the layer's for a plain image, from a description
/// block of the kind the title's `tex_xg_layout_create_q` takes: +0 the
/// texture's `rage_tex_desc` (+0 width, +2 height, +4 depth or array, +6
/// dimension, +7 format, +0xA levels), +16 the level, +20 the slice (+24 the
/// bind and +28 the kind, which a plain image does not need). Its measures
/// are the title's for the level's plain image (`tex_xg_layout_init_q`: the
/// title's own row, slice, extent and depth functions), so an image laid
/// out by them is what the title's detile would have written. The object
/// lives for the process; its address is never 0. For a reader that, like
/// `tex_colour_ramp_sample_cpu_q`, makes its own layout object and reads a
/// plain image of a loaded texture's level (`level_image`) through it.
///
/// # Safety
/// `block` is readable for 24 bytes, the description the title's.
pub unsafe fn plain_layout(block: usize) -> usize {
    let t = at();
    let c = &t.m.calls;
    // SAFETY: by the caller; the title's functions of these arguments.
    let layout = unsafe {
        let format = get::<u8>(block + 7);
        let level = get::<u32>(block + 16);
        let slice_index = get::<u32>(block + 20);
        let shift = if block_format(format) { 2 } else { 0 };
        let bits = t.call1(t.m.calls.bits_per_element, u64::from(format)) as u32;
        let (format, level64) = (u64::from(format), u64::from(level));
        // 0x140979D0C, 0x140979D22, 0x140979D34, 0x140979D4B
        let row = (t.call3(c.row_pitch, u64::from(get::<u16>(block)), format, level64) as u32) << shift;
        let slice = t.call2(c.slice_pitch, block as u64, level64) as u32;
        let rows = (t.call3(c.level_extent, u64::from(get::<u16>(block + 2)), format, level64) as u32) >> shift;
        let depth = t.call3(c.level_depth, u64::from(get::<u16>(block + 4)), u64::from(get::<u8>(block + 6)), level64) as u32;
        PlainLayout {
            vtable: &LAYOUT_VTABLE,
            computer: 0,
            tiled_row: row,
            level,
            subresource: level.wrapping_add(slice_index.wrapping_mul(u32::from(get::<u8>(block + 0xA)))),
            slice_index: 0,
            row,
            slice,
            rows,
            depth,
            bytes_per_element: bits >> 3,
            pad: 0,
            size: u64::from(slice) * u64::from(depth),
            slice_size: u64::from(slice),
            element: if shift != 0 { (2 * bits) & 0x1FFF_FFFE } else { bits >> 3 },
        }
    };
    Box::leak(Box::new(layout)) as *mut PlainLayout as usize
}

/// The plain images given to the views, kept for the process's life (as
/// the title keeps the address it put in a view; a fill after the title's
/// teardown cleared a view adds one).
static VIEW_IMAGES: Mutex<Vec<Box<[u8]>>> = Mutex::new(Vec::new());

/// The fill of view `index` (`larp_game::mips::Mips::fills`), the
/// title's lines: once (the view's address 0 until then), the texture
/// found as the fill finds it, then the layout (+24), the size (+16) and the
/// texels' address (+8, last). A texture whose address is a loaded handle
/// gets a plain image of the level the title's layout names and a layout
/// object of the layer's for it; another (the title's fallback textures)
/// the title's layout and its memory's address.
fn fill(index: usize) {
    use larp_game::mips::{ViewLayout, ViewTexture};
    let t = at();
    let f = &t.m.fills[index];
    let view = t.g(f.view);
    let function = 0x1_4000_0000 + f.function.rva as u64;
    // SAFETY: the title's view, globals, getters and texture.
    unsafe {
        if get::<u64>(view + 8) != 0 {
            return;
        }
        let (texture, swizzle_of) = match f.texture {
            ViewTexture::Global(at) => {
                let texture = get::<usize>(t.g(at));
                if texture == 0 {
                    return;
                }
                (texture, texture)
            }
            ViewTexture::Getter { call, thrice: true } => {
                if t.call0(call) == 0 {
                    return;
                }
                let texture = t.call0(call) as usize;
                let other = t.call0(call) as usize;
                if texture == 0 {
                    return;
                }
                (texture, other)
            }
            ViewTexture::Getter { call, thrice: false } => {
                let texture = t.call0(call) as usize;
                if texture == 0 {
                    return;
                }
                (texture, texture)
            }
        };
        // The layout's entry: 10 more for swizzle mode 9 (+0x40).
        let swizzled = usize::from(get::<u8>(swizzle_of + 0x40) == 9);
        let (width, height) = (get::<u16>(texture + 0x38), get::<u16>(texture + 0x3A));
        let (entry, high) = match f.layout {
            ViewLayout::Fixed(entry) => (entry, height),
            ViewLayout::ByHeight { height: h, at, otherwise } => {
                if height == h { (at, h) } else { (otherwise, height) }
            }
        };
        let title_layout = get::<usize>(t.g(t.m.globals.view_layouts) + 8 * (entry + 10 * swizzled));
        let size = u64::from(high) << 32 | u64::from(width);
        let (layout, texels) = match loaded_handle(texture) {
            Some(handle) => loaded_view(texture, handle, title_layout, function),
            None => (title_layout, t.call2(t.m.calls.cpu_address_of, get(texture + 0x18), get(texture + 0x20))),
        };
        put::<usize>(view + 24, layout);
        put::<u64>(view + 16, size);
        put::<u64>(view + 8, texels);
    }
}

/// A view's layout object and texels for a loaded texture: the level the
/// title's layout names (+20; the title makes them all for level 0), the
/// layer's layout of the texture's own description at that level, and the
/// level's plain image laid out by it.
///
/// # Safety
/// The title's texture and its layout object (or 0).
unsafe fn loaded_view(texture: usize, handle: u64, title_layout: usize, function: u64) -> (usize, u64) {
    // SAFETY: by the caller.
    unsafe {
        let level = if title_layout != 0 {
            get::<u32>(title_layout + 20)
        } else {
            warn(Warn::ViewLayout, || format!("the view filled at {function:#x} has no layout of the title's: level 0 is read"));
            0
        };
        // The description block as `xmem_readback_item_alloc_dest_q` makes
        // one: 14 bytes of the description, the CPU kind, level, slice 0,
        // the bind.
        let mut block = Block::<32>::new();
        block.0[..14].copy_from_slice(&get::<[u8; 14]>(texture + 0x38));
        block.0[14] = (get::<u16>(texture + 0x10) & 3) as u8;
        block.u32(16, level);
        block.u32(24, u32::from(get::<u16>(texture + 0xE)));
        let layout = plain_layout(block.at());
        let l = &*(layout as *const PlainLayout);
        let (title_row, title_rows) =
            if title_layout != 0 { (get::<u32>(title_layout + 32), get::<u32>(title_layout + 40)) } else { (l.row, l.rows) };
        if (title_row, title_rows) != (l.row, l.rows) {
            let (row, rows) = (l.row, l.rows);
            warn(Warn::ViewLayout, || {
                format!(
                    "the view filled at {function:#x}: the title's layout is for rows of {title_row} bytes, {title_rows} \
                     rows; its texture's level {level} has {row}, {rows}"
                )
            });
        }
        let Some(image) = layer::level_image(handle, level) else {
            unreached(function, "a CPU sampler view's texture has no plain image (the layer's premise line says why)");
        };
        let mut plain = vec![0u8; l.size as usize].into_boxed_slice();
        lay_out(&image, l.measures(), plain.as_mut_ptr(), plain.len(), "a CPU sampler view");
        let texels = plain.as_ptr() as u64;
        VIEW_IMAGES.lock().unwrap_or_else(|e| e.into_inner()).push(plain);
        (layout, texels)
    }
}

/// The colour ramp's plain images, by handle, from the first sample of a
/// texture to its release ([`release`]).
static RAMP_IMAGES: LazyLock<std::sync::RwLock<HashMap<u64, Box<[u8]>>>> = LazyLock::new(Default::default);

/// The format the colour ramp reads (it leaves any other alone,
/// 0x14077A770): four bytes a texel.
const RAMP_FORMAT: u64 = 0x1C;

/// At the call of `tex_cpu_address_of_q(memory, resource)` in
/// `tex_colour_ramp_sample_cpu_q` (0x14077A75D), every sample: the address
/// the ramp adds its layout's offsets to. For a loaded handle, level 0's
/// plain image at the title's row pitch for the format the ramp reads, kept
/// until the texture's release; 0 (the ramp skips the sample, 0x14077A76A)
/// when the layer has none. The ramp's layout objects are all
/// [`ramp_layout`]'s, kept by the texture's size, so a texture with no
/// handle, read at its memory through one of them, is said.
extern "system" fn ramp_address(memory: u64, resource: u64) -> u64 {
    let t = at();
    let handle = if resource != 0 {
        // SAFETY: the title's resource object; its address method (vt+0x58).
        unsafe {
            let address: extern "system" fn(u64) -> u64 = std::mem::transmute(get::<usize>(get::<usize>(resource as usize) + 0x58));
            address(resource)
        }
    } else {
        memory
    };
    if !layer::is_loaded(handle) {
        warn(Warn::RampTexture, || {
            format!("the colour ramp's texture (memory {memory:#x}, resource {resource:#x}) has no loaded handle: read at its memory through a plain layout")
        });
        // SAFETY: `tex_cpu_address_of_q(memory, resource)`.
        return unsafe { t.call2(t.m.calls.cpu_address_of, memory, resource) };
    }
    if let Some(image) = RAMP_IMAGES.read().unwrap_or_else(|e| e.into_inner()).get(&handle) {
        return image.as_ptr() as u64;
    }
    let Some(image) = layer::level_image(handle, 0) else {
        warn(Warn::RampTexture, || format!("the colour ramp's texture at handle {handle:#x} has no plain image: not sampled"));
        return 0;
    };
    // SAFETY: `tex_level_row_pitch_q(width, format, level)`.
    let row = unsafe { t.call3(t.m.calls.row_pitch, u64::from(image.width), RAMP_FORMAT, 0) as u32 };
    let m = Measures { row, slice: row.wrapping_mul(image.rows), rows: image.rows, depth: 1 };
    let mut plain = vec![0u8; m.slice as usize].into_boxed_slice();
    // SAFETY: `plain`'s bytes.
    unsafe { lay_out(&image, m, plain.as_mut_ptr(), plain.len(), "the colour ramp") };
    let mut images = RAMP_IMAGES.write().unwrap_or_else(|e| e.into_inner());
    images.entry(handle).or_insert(plain).as_ptr() as u64
}

/// At the call of `tex_xg_layout_create_q(description block)` in
/// `tex_colour_ramp_sample_cpu_q` (0x14077A876), once per texture size: a
/// layout object for a plain image.
extern "system" fn ramp_layout(block: u64) -> u64 {
    // SAFETY: the ramp's description block (0x14077A7FE to 0x14077A873).
    unsafe { plain_layout(block as usize) as u64 }
}

/// The value that ends a row before its length (0x14404D959).
const ROW_END: u32 = 0xFFFF_BBFF;

/// The number of rows and words per row encoded in the title's width.
fn row_dimensions(width: u16) -> (u32, u32) {
    let shift = 8 - (width & 7);
    (u32::from(width) >> shift, 1 << shift)
}

/// In place of `tex_rows_u32_read_from_memory_q(object)` 0x14404D770: the
/// rows of dwords an archetype extension object keeps ({+0x20 capacity,
/// +0x24 count, +0x28 rows of {count, count, values}}), read once per
/// object from the first texture of its archetype's drawable that has
/// memory and a view of its own. The title reads them at the address in
/// the texture's memory field (+0x18), linearly, with no layout object:
/// `width >> (8 - (width & 7))` rows of `0x100 >> (width & 7)` dwords, each
/// up to the first [`ROW_END`]. For a loaded handle, [`rows_memory`] supplies
/// the saved bytes or rebuilds them. Other textures are read in place. A
/// tracked texture's field is 0 on the console too, and is passed over.
extern "system" fn rows_from_memory(object: u64) {
    let t = at();
    let c = &t.m.calls;
    let o = object as usize;
    // SAFETY: the title's object, drawable, texture list and textures, as
    // its function reads them; its allocator's memory.
    unsafe {
        // 0x14404D78E
        let archetype = get::<u64>(o + 8);
        if archetype == 0 {
            return;
        }
        let drawable = t.call1(c.archetype_drawable, archetype) as usize;
        if drawable == 0 {
            return;
        }
        // 0x14404D7B1: the drawable's textures, a list ended by 0.
        let mut list = (get::<u64>(get::<usize>(drawable + 0x10) + 0x30) & !7) as usize;
        // 0x14404D7BD: the rows the object has go.
        let had = get::<u32>(o + 0x24) as usize;
        let rows_at = get::<usize>(o + 0x28);
        for e in (0..had).map(|i| rows_at + 16 * i) {
            put::<u32>(e + 4, 0);
            let values = get::<u64>(e + 8);
            if values != 0 {
                t.call1(c.free, values);
            }
            put::<u32>(e, 0);
            put::<u64>(e + 8, 0);
        }
        put::<u32>(o + 0x24, 0);
        if list == 0 {
            return;
        }
        // 0x14404D81C: the first texture with a view other than the default
        // texture's, memory, and a width that gives a row.
        let default = get::<u64>(t.g(t.m.globals.default_view));
        let (tex, rows, row_len) = loop {
            let tex = get::<usize>(list);
            if tex == 0 {
                return;
            }
            list += 8;
            if get::<u64>(tex + 0x28) != default && get::<u64>(tex + 0x18) != 0 {
                let (rows, words) = row_dimensions(get::<u16>(tex + 0x38));
                if rows != 0 {
                    break (tex, rows, words);
                }
            }
        };
        // 0x14404D87B: fetch the bytes before allocating or publishing rows.
        // If unavailable, keep the count cleared at 0x14404D7BD, just as
        // when no texture qualifies.
        let memory = get::<u64>(tex + 0x18);
        let placed = if layer::is_loaded(memory) {
            let Some(bytes) = rows_memory(memory, (rows * row_len * 4) as usize) else {
                return;
            };
            Some(bytes)
        } else if layer::is_handle(memory) {
            unreached(0x1_4404_D956, "the rows' texture is a mip texture, whose memory is a handle")
        } else {
            None
        };
        if get::<u32>(o + 0x20) < rows {
            // 0x14404D89A: room for the rows.
            let room = t.call2(c.alloc_aligned, 8, u64::from(rows << 4));
            if get::<u32>(o + 0x24) != 0 {
                unreached(0x1_4404_DA28, "the object has rows after they were cleared");
            }
            let old = get::<u64>(o + 0x28);
            if old != 0 {
                t.call1(c.free, old);
            }
            put::<u64>(o + 0x28, room);
            put::<u32>(o + 0x20, rows);
        }
        // 0x14404D8ED
        let rows_at = get::<usize>(o + 0x28);
        if rows_at == 0 {
            unreached(0x1_4404_D8FF, "no memory for the object's rows");
        }
        std::ptr::write_bytes(rows_at as *mut u8, 0, 16 * rows as usize);
        put::<u32>(o + 0x24, rows);
        let mut values = Vec::with_capacity(row_len as usize);
        for row in 0..rows {
            // 0x14404D934: the row's place, by the texture's fields again.
            let at = (u64::from((0x100u32 >> (get::<u8>(tex + 0x38) & 7)).wrapping_mul(row)) << 2) as usize;
            values.clear();
            for i in 0..row_len as usize {
                let value = match &placed {
                    Some(bytes) => match bytes.get(at + 4 * i..at + 4 * i + 4) {
                        Some(b) => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                        None => unreached(0x1_4404_D956, "a row read past the end of its loaded texture's memory"),
                    },
                    None => get::<u32>(get::<usize>(tex + 0x18) + at + 4 * i),
                };
                if value == ROW_END {
                    break;
                }
                values.push(value);
            }
            // 0x14404D975
            let count = values.len() as u32;
            let kept = if count == 0 {
                0
            } else {
                // 0x14404D97D
                let kept = t.call2(c.alloc_aligned, 4, u64::from(count) << 2);
                if kept == 0 {
                    unreached(0x1_4404_DA0A, "no memory for a row's values");
                }
                std::ptr::copy_nonoverlapping(values.as_ptr(), kept as *mut u32, count as usize);
                kept
            };
            // 0x14404D9B4
            let e = get::<usize>(o + 0x28) + 16 * row as usize;
            put::<u32>(e + 4, 0);
            let old = get::<u64>(e + 8);
            if old != 0 {
                t.call1(c.free, old);
            }
            put::<u32>(e, count);
            put::<u32>(e + 4, count);
            put::<u64>(e + 8, kept);
        }
    }
}

/// Warn once per handle until [`release`], but retry on each object.
static ROWS_MISSING: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

fn rows_memory(handle: u64, len: usize) -> Option<std::sync::Arc<[u8]>> {
    match layer::memory_start(handle, len) {
        Ok(bytes) => Some(bytes),
        Err(why) => {
            if ROWS_MISSING.lock().unwrap_or_else(|e| e.into_inner()).insert(handle) {
                tracing::warn!(
                    "mips: cannot read {len} bytes of loaded handle {handle:#x} at 0x14404d956 ({why}), \
                     leaving the object with no rows (said once per handle)"
                );
            }
            None
        }
    }
}

extern "system" fn fill0() -> u64 {
    fill(0);
    0
}
extern "system" fn fill1() -> u64 {
    fill(1);
    0
}
extern "system" fn fill2() -> u64 {
    fill(2);
    0
}
extern "system" fn fill3() -> u64 {
    fill(3);
    0
}
extern "system" fn fill4() -> u64 {
    fill(4);
    0
}
extern "system" fn fill5() -> u64 {
    fill(5);
    0
}
extern "system" fn fill6() -> u64 {
    fill(6);
    0
}
extern "system" fn fill7() -> u64 {
    fill(7);
    0
}

/// The fills in the table's order, and the title's names for them.
const FILLS: [(&str, extern "system" fn() -> u64); 8] = [
    ("tex_cpu_view_fill_rgba8_256x128_q", fill0),
    ("tex_cpu_view_fill_heightmap_bc7_q", fill1),
    ("tex_cpu_view_fill_watersystemheightmap_q", fill2),
    ("tex_cpu_view_fill_efc05bbf_q", fill3),
    ("tex_cpu_view_fill_9eaefcc6_q", fill4),
    ("tex_cpu_view_fill_98d5b7cd_q", fill5),
    ("tex_cpu_view_fill_f8abfe2d_q", fill6),
    ("tex_cpu_view_fill_230beef4_q", fill7),
];

/// `gctx_texture_readback_sync_level_q(texture, level, copy out) -> item`:
/// the item made, the card's work submitted and waited for.
fn readback_item(t: &At, texture: u64, level: u32, copy_out: bool) -> usize {
    // SAFETY: the title's function of these arguments.
    unsafe { t.call3(t.m.calls.readback_sync_level, texture, u64::from(level), u64::from(copy_out)) as usize }
}

/// What the title's copy out (`tex_readback_item_copy_out_q` 0x1456E1930,
/// `tex_readback_item_copy_to_q` 0x140979D80) leaves in `item`, with the
/// layer's plain image of the item's level (+0x40) of loaded `handle` in
/// place of the title's detile of the texture's memory: the image in the
/// title's allocation laid out by the item's layout object (its row and
/// slice pitches, as `tex_cpu_detile_copy_q` writes them), +0x18 the image,
/// +0x24 its size, +0x4A (plain image) and +0x49 (copied out: the item
/// frees the image with itself) set. `site` names the reader.
///
/// # Safety
/// `item` is a readback item the title made for the texture of `handle`.
unsafe fn give_image(t: &At, item: usize, handle: u64, site: u64) {
    let c = &t.m.calls;
    // SAFETY: by the caller; the title's layout object and functions.
    unsafe {
        if get::<u64>(item + 0x50) != 0 {
            warn(Warn::LoadedCopy, || {
                format!("readback item {item:#x} of loaded handle {handle:#x} has a GPU copy destination")
            });
        }
        let layout = get::<usize>(item + 0x38);
        if layout == 0 || get::<usize>(layout) != t.g(t.m.globals.layout_vtable) {
            unreached(site, "a loaded texture's readback item has no layout object of the title's");
        }
        // 0x1456E1941: the plain image's size, layout vt+56.
        let plain_size: extern "system" fn(usize) -> u32 = std::mem::transmute(get::<usize>(get::<usize>(layout) + 56));
        let size = plain_size(layout);
        put::<u32>(item + 0x24, size);
        // 0x1456E195A
        let to = t.call1(c.new16, u64::from(size)) as usize;
        if to == 0 {
            unreached(site, "xmem_new16 gave no memory for a readback item's image");
        }
        // 0x140979D80: in place of the layout's detile (vt+40), the layer's
        // image of the level.
        let level = get::<u32>(item + 0x40);
        let Some(image) = layer::level_image(handle, level) else {
            unreached(site, "a wind readback's texture has no plain image (the layer's premise line says why)");
        };
        let measures = Measures {
            row: get::<u32>(layout + 32),
            slice: get::<u32>(layout + 36),
            rows: get::<u32>(layout + 40),
            depth: get::<u32>(layout + 44),
        };
        lay_out(&image, measures, to as *mut u8, size as usize, "a wind readback item");
        // 0x140979DB7
        t.call1(c.item_free_source, item as u64);
        put::<u64>(item + 0x18, to as u64);
        let mut bytes = get::<u32>(item + 0x24);
        if bytes == 0 {
            // 0x140979DE0
            bytes = t.call1(c.plain_size, (item + 8) as u64) as u32;
        }
        put::<u32>(item + 0x24, bytes);
        put::<u8>(item + 0x4A, 1);
        // 0x1456E1966
        put::<u8>(item + 0x49, 1);
    }
}

/// In place of `tex_bc_readback_sync_level0_q(texture) -> cache`
/// 0x1456E1990: the wind's block cache over level 0 of a block-format
/// texture. A loaded texture's item is made with no copy out and given the
/// layer's image of level 0 ([`give_image`]); another's as the title makes
/// it, copied out.
extern "system" fn bc_level0(texture: u64) -> u64 {
    let t = at();
    let tex = texture as usize;
    // SAFETY: the title's texture and its allocation of the cache.
    unsafe {
        // 0x1456E199E
        let cache = t.call1(t.m.calls.new16, 0x4508) as usize;
        let handle = loaded_handle(tex);
        // 0x1456E19AE
        let item = readback_item(t, texture, 0, handle.is_none());
        if let Some(handle) = handle
            && item != 0
        {
            give_image(t, item, handle, 0x1_456E_19AE);
        }
        put::<u64>(cache, item as u64);
        // 0x1456E19B6
        if !block_format(get::<u8>(tex + 0x3F)) {
            unreached(0x1_456E_1A3C, "the wind's level 0 readback of a texture of no block format");
        }
        // 0x1456E19DE: the tags, then the locks.
        std::ptr::write_bytes((cache + 0x4008) as *mut u8, 0xFF, 0x400);
        std::ptr::write_bytes((cache + 0x4408) as *mut u8, 0, 0x100);
        cache as u64
    }
}

/// In place of `tex_wind_entry_level_readbacks_create_q(entry)`
/// 0x1409782F0: an entry's level caches (every level for entry +0xB9 == 1,
/// else level 0), each with its readback item. A loaded texture's items are
/// made with no copy out and given the layer's image of their level
/// ([`give_image`]), where the title's read the texture's memory in place;
/// another's as the title makes them.
extern "system" fn wind_levels(entry: u64) -> u64 {
    let t = at();
    let c = &t.m.calls;
    let e = entry as usize;
    // SAFETY: the title's entry, its array {+0xD8 capacity, +0xDC count,
    // +0xE0 items} and texture.
    unsafe {
        let texture = get::<u64>(e + 0xD0);
        if texture == 0 || get::<u32>(e + 0xDC) != 0 {
            return texture;
        }
        // 0x14097831C
        let mut levels = 1u32;
        if get::<u8>(e + 0xB9) == 1 {
            // 0x1409783FB
            levels = u32::from(get::<u8>(texture as usize + 0x42));
            if levels == 0 {
                put::<u32>(e + 0xDC, 0);
                return texture;
            }
        }
        // 0x140978331
        let count = if get::<u32>(e + 0xD8) >= levels {
            0
        } else {
            // 0x140978342
            t.call2(c.array_reserve, (e + 0xD8) as u64, u64::from(levels));
            get::<u32>(e + 0xDC)
        };
        if count != levels {
            // 0x140978371
            let items = get::<usize>(e + 0xE0);
            std::ptr::write_bytes((items + 8 * count as usize) as *mut u8, 0, 8 * levels.wrapping_sub(count) as usize);
        }
        put::<u32>(e + 0xDC, levels);
        let handle = loaded_handle(texture as usize);
        for level in 0..levels {
            // 0x140978391
            let cache = t.call1(c.new16, 0x1010) as usize;
            if cache != 0 {
                // 0x1409783AA
                let item = readback_item(t, get::<u64>(e + 0xD0), level, false);
                if let Some(handle) = handle
                    && item != 0
                {
                    give_image(t, item, handle, 0x1_4097_83AA);
                }
                // 0x1409783B1: 256 tags {-1, 0xDEADBEEFDEADBEEF, 0}.
                for i in (0..0x1000).step_by(16) {
                    put::<u32>(cache + i, u32::MAX);
                    put::<u16>(cache + i + 12, 0);
                    put::<u64>(cache + i + 4, 0xDEAD_BEEF_DEAD_BEEF);
                }
                put::<u64>(cache + 0x1008, item as u64);
                put::<u32>(cache + 0x1000, 0x100);
            }
            // 0x1409783E9
            put::<usize>(get::<usize>(e + 0xE0) + 8 * level as usize, cache);
        }
        get::<u64>(e + 0xE0)
    }
}

/// Replaces streamed textures' functions that name memory (mip streaming's
/// and loaded textures') in the image at `base` (`larp_game::mips`). All
/// or none: every entry is compared before the first is written. The layer
/// serves mip levels and loaded textures only under handles, so a build
/// with no table, or an image whose entries are not the code the table
/// names, is an error that stops the run. Call before the title runs, after
/// [`crate::hooks::stream_pager`].
pub fn install(blake3_hex: &str, base: usize) -> Result<(), String> {
    let Some(m) = larp_game::mips::mips(blake3_hex) else {
        return Err("no table of mip streaming's functions for this build (mips): the layer serves mip levels only \
                    under handles, through their replacements"
            .into());
    };
    let mut replacements: Vec<(&str, &Function, usize)> = vec![
        ("tex_mip_residency_update_q", &m.residency_update, residency_update as *const () as usize),
        ("tex_mip_release_levels_q", &m.release_levels, release_levels as *const () as usize),
        ("tex_mip_release_ready_q", &m.release_ready, release_ready as *const () as usize),
        ("tex_mip_drop_ready_q", &m.drop_ready, drop_ready as *const () as usize),
        ("tex_mip_swap_in_levels", &m.swap_in, swap_in as *const () as usize),
        ("tex_mip_slot_free_memory_q", &m.slot_free_memory, slot_free_memory as *const () as usize),
        ("tex_get_gpu_address", &m.gpu_address, gpu_address as *const () as usize),
        ("desc_write_texture_srv", &m.write_view, write_view as *const () as usize),
        ("desc_rewrite_texture_srv_mip_range", &m.rewrite_view, rewrite_view as *const () as usize),
        ("tex_hashed_texture_readback_once_q", &m.readback_once, readback_once as *const () as usize),
        ("tex_init_loaded_q", &m.init_loaded, init_loaded as *const () as usize),
        ("tex_release", &m.release, release as *const () as usize),
        ("tex_bc_readback_sync_level0_q", &m.bc_level0, bc_level0 as *const () as usize),
        ("tex_wind_entry_level_readbacks_create_q", &m.wind_levels, wind_levels as *const () as usize),
        ("tex_rows_u32_read_from_memory_q", &m.rows_from_memory, rows_from_memory as *const () as usize),
    ];
    for ((name, hook), f) in FILLS.iter().zip(&m.fills) {
        replacements.push((*name, &f.function, *hook as *const () as usize));
    }
    // SAFETY: the image is mapped at `base`; each entry's bytes are read.
    let differs = replacements
        .iter()
        .find(|(_, f, _)| unsafe { std::slice::from_raw_parts((base + f.rva) as *const u8, f.entry.len()) } != f.entry);
    if let Some((name, f, _)) = differs {
        return Err(format!(
            "{name} at title+{:#x} is not the code the table names (mips): the layer serves mip levels only under \
             handles, through their replacements",
            f.rva
        ));
    }
    let sites = [
        ("tex_cpu_address_of_q", &m.ramp_address, ramp_address as *const () as usize),
        ("tex_xg_layout_create_q", &m.ramp_layout, ramp_layout as *const () as usize),
    ];
    // SAFETY: as above.
    if let Some((name, site, _)) =
        sites.iter().find(|(_, s, _)| unsafe { std::slice::from_raw_parts((base + s.rva) as *const u8, 5) } != s.bytes)
    {
        return Err(format!(
            "the colour ramp's call of {name} at title+{:#x} is not the code the table names (mips): the layer serves \
             mip levels only under handles, through their replacements",
            site.rva
        ));
    }
    let _ = AT.set(At { m, base });
    // The call whose blocks `release` gives back (a direct call, 0xE8).
    let own = base + m.calls.own_memory_return;
    // SAFETY: the image is mapped at `base`; one byte of it is read.
    if unsafe { get::<u8>(own - 5) } == 0xE8 {
        own_memory::watch(own);
    } else {
        tracing::warn!("tex_create_d3d_resource's call of XMemVirtualAlloc at title+{:#x} is not the code the table names: \
                        its blocks are given back only as the title gives them back", m.calls.own_memory_return - 5);
    }
    for (name, site, hook) in sites {
        // SAFETY: a direct call of this exact image, compared above; the
        // hook has the called function's signature; no title code runs yet.
        match unsafe { larp_loader::call_site(base + site.rva, &site.bytes, hook) } {
            Ok(()) => tracing::debug!("hook: the colour ramp's call of {name} at title+{:#x} calls the layer (mips)", site.rva),
            Err(e) => panic!("the colour ramp's call of {name} at title+{:#x} not changed after it was compared: {e}", site.rva),
        }
    }
    for (name, f, hook) in replacements {
        // SAFETY: the table is for this exact image (its hash), mapped at
        // `base`, its entries compared above, and no title code runs yet.
        match unsafe { larp_loader::replace(base + f.rva, f.entry, hook) } {
            Ok(()) => tracing::debug!("hook: {name} at title+{:#x} replaced (mips)", f.rva),
            // With some replaced and not all, a handle would reach title
            // code that takes it for an address.
            Err(e) => panic!("{name} at title+{:#x} not replaced after its entry was compared: {e}; mip streaming \
                              would be half replaced", f.rva),
        }
    }
    Ok(())
}

#[cfg(test)]
mod row_tests {
    use super::*;

    fn loaded(bytes: &[u8], row_prefix_len: usize) -> u64 {
        // This synthetic description deliberately has no host layout.
        let handle = layer::hand_out_loaded(&layer::Loaded {
            texture: 0,
            desc: [0; 14],
            memory: bytes.as_ptr() as usize,
            size: bytes.len() as u64,
            row_prefix_len,
        });
        layer::field_names(handle, true);
        handle
    }

    #[test]
    fn loaded_rows_survive_placement_without_a_gpu_image() {
        let (rows, words) = row_dimensions(13);
        assert_eq!((rows, words), (1, 8));
        let len = (rows * words * 4) as usize;
        let mut placement: Vec<u8> = [0x12345678, ROW_END, 2, 3, 4, 5, 6, 7, 8]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        let expected = placement[..len].to_vec();
        let handle = loaded(&placement, len);
        placement.fill(0);
        let recovered = rows_memory(handle, len).unwrap();
        layer::field_names(handle, false);
        assert!(layer::memory_start(handle, len).is_err());
        assert_eq!(&*recovered, expected.as_slice());
    }

    #[test]
    fn a_short_placement_supplies_only_its_original_words() {
        // ROW_END can terminate the last row before its nominal end.
        let bytes: Vec<u8> = [42, ROW_END].into_iter().flat_map(u32::to_le_bytes).collect();
        let handle = loaded(&bytes, 32);
        let recovered = rows_memory(handle, 32).unwrap();
        layer::field_names(handle, false);
        assert_eq!(&*recovered, bytes.as_slice());
    }

    #[test]
    fn a_missing_readback_does_not_disable_later_row_reads() {
        let handle = loaded(&[1; 36], 32);
        // More than the saved prefix needs a host image, which is missing.
        assert!(rows_memory(handle, 36).is_none());
        assert_eq!(&*rows_memory(handle, 32).unwrap(), &[1; 32]);
        assert!(ROWS_MISSING.lock().unwrap().remove(&handle));
        layer::field_names(handle, false);
    }
}
