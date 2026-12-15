//! More recording threads than the title's build has: eight (six on pools
//! under eight logical processors), or what
//! `LARP_SUBRENDER_WORKERS` asks (6 to 8; 5 leaves the title as it is), plus
//! a Dynamic LPT render-phase scheduler, 4-way Lighting phase split, phase 11
//! split, and critical-path thread priority boost (Lighting & RT phase 78) on
//! byte-verified retail `1.0.2.1`.
//!
//! Dynamic LPT scheduling, ready-aware worker pop, 4-way Lighting split,
//! phase 11 split, and RT phase 78 boost are adapted from `larp-more-better` /
//! `cuddlyblanket/larp-frontier` (GPL-3.0-or-later).
//!
//! The title records its parallel render phases on five threads, a count
//! compiled into it: its per-thread data are static arrays of five (by the
//! index byte in the thread's TLS block) or six (by index + flag, the
//! render thread first), addressed from some four thousand instructions,
//! and a setter called off those threads changes all six elements with
//! code written out six times. What is done about each, before the title
//! runs (the arrays first, the count last):
//!
//! 1. Every such array is moved to memory near the image with room behind
//!    it, and every instruction that addresses it is aimed there
//!    (`larp_loader::move_data`, which finds them itself and refuses on
//!    a count the build's table does not give). The first elements stay as
//!    they are laid out, so the title's code for its own five is unchanged.
//! 2. An added thread gets an index byte the build never used
//!    (`larp_game::subrender`, `added`), so its elements lie in that
//!    room, and the title's indexed code serves it as written.
//! 3. The setters that change "all six" are detoured to a thunk that runs
//!    each again for every added element (`larp_loader`, `replay`), from
//!    the first start of the recording threads on.
//! 4. What the title counts or encodes by thread: the count itself, the
//!    index byte a thread is given, the waiter's tag in a task's budget
//!    word (the thread's number, so it stays in four bits), the ranks that
//!    have a page reservation, and the mask of slots its contexts take in
//!    the textures' state records (a byte: eight threads at most). A record
//!    has two pointers for each of five such slots; an added thread's are
//!    kept here, by the record's address (`track_cell`).
//! 5. Arrays inside objects (the particle manager's, the async queue's
//!    events, the render-phase objects' viewports): the object is made
//!    longer and the added elements lie behind its end, or the array is
//!    used at its end. Where the title builds or rewrites an array element
//!    by element, with code written out for five, the added elements are
//!    done right after its last (`larp_loader::call_after`): the same
//!    call, or a copy of the last element where the title makes them alike.
//!
//! Async compute is turned off by the title's own switch: each recording
//! thread would have a second context for it, and the title has twelve
//! track slots for all its contexts (the render thread's and five threads'
//! two each are eleven).
//!
//! After the arrays are moved, a step that fails leaves the title's count
//! at five: the moved arrays alone change nothing it does.

use std::cell::{Cell, UnsafeCell};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::sync::{Condvar, Mutex, OnceLock, RwLock};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use larp_game::subrender::{Act, By, Fill, Subrender, Table};

/// The build's recording threads, and the elements it has by slot.
const BUILT: usize = 5;

struct Live {
    table: &'static Subrender,
    base: usize,
    /// Where each of the table's arrays is now.
    homes: Vec<usize>,
    /// The index bytes of the threads added.
    added: &'static [u8],
}

static LIVE: OnceLock<Live> = OnceLock::new();

/// The element of an added thread (its number among the added ones, its
/// index byte) in an array addressed by `by`.
fn element(by: By, k: usize, index: u8) -> usize {
    match by {
        By::Slot => index as usize + 1,
        By::Worker => index as usize,
        By::Thread | By::Rank => BUILT + k,
    }
}

/// The elements the build has in an array, and the elements it gets.
fn elements(by: By, highest: u8) -> (usize, usize) {
    match by {
        By::Slot => (BUILT + 1, highest as usize + 2),
        By::Worker => (BUILT, highest as usize + 1),
        By::Thread | By::Rank => (BUILT, 16),
    }
}

/// The bytes a moved array gets: every row where it is, and the last one
/// as long as the highest element needs.
fn room(t: &Table, highest: u8) -> usize {
    let (built, all) = elements(t.by, highest);
    t.len - built * t.stride + all * t.stride
}

impl Live {
    /// Calls `each` with the address of every added thread's element in
    /// every row of array `i`, and of the build's last element in that row.
    fn added_elements(&self, i: usize, mut each: impl FnMut(usize, usize)) {
        let t = &self.table.tables[i];
        let (built, _) = elements(t.by, 0);
        for &row in t.rows {
            let first = self.homes[i] + row;
            for (k, &index) in self.added.iter().enumerate() {
                each(first + element(t.by, k, index) * t.stride, first + (built - 1) * t.stride);
            }
        }
    }
}

const SHARDS: usize = 64;
const TRACK_CACHE_LEN: usize = 4096;
const VIEW_CACHE_LEN: usize = 64;

#[derive(Default)]
struct RecordHasher(u64);

impl Hasher for RecordHasher {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_usize(byte as usize);
        }
    }

    fn write_usize(&mut self, word: usize) {
        self.0 = (self.0.rotate_left(5) ^ word as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type RecordMap<K, V> = HashMap<K, V, BuildHasherDefault<RecordHasher>>;

#[repr(align(64))]
struct Shard<K, V>(RwLock<Option<RecordMap<K, V>>>);

impl<K: Copy + Eq + Hash, V: Copy> Shard<K, V> {
    const EMPTY: Self = Self(RwLock::new(None));

    fn get(&self, key: K) -> Option<V> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&key).copied()
    }

    #[cold]
    fn get_or_make(&self, key: K, make: impl FnOnce() -> V) -> V {
        if let Some(value) = self.get(key) {
            return value;
        }
        let mut map = self.0.write().unwrap_or_else(|e| e.into_inner());
        *map.get_or_insert_with(Default::default).entry(key).or_insert_with(make)
    }
}

fn cache_slot(hash: u64, len: usize) -> usize {
    // Take high bits so regularly spaced records don't all hit one slot.
    (hash.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - len.ilog2())) as usize
}

type TrackCells = [AtomicU64; 6];
type ViewKey = (usize, usize, usize);

thread_local! {
    static TRACK_CACHE: [Cell<(usize, Option<&'static TrackCells>)>; TRACK_CACHE_LEN] =
        const { [const { Cell::new((0, None)) }; TRACK_CACHE_LEN] };
    static VIEW_CACHE: [Cell<(ViewKey, usize)>; VIEW_CACHE_LEN] =
        const { [const { Cell::new(((0, 0, 0), 0)) }; VIEW_CACHE_LEN] };
}

/// The pointers a texture's state record would hold for the queue slots
/// behind the build's five (two for each: `first_use_rec`, `worker_xrec`),
/// by the record's address. A record's cells are never taken away: the
/// title clears a record it allocates, and so are they then.
static TRACK: [Shard<usize, &'static TrackCells>; SHARDS] = [const { Shard::EMPTY }; SHARDS];

/// Where record `entry` keeps pointer `kind` (0, 1) of queue slot `slot`
/// (5 to 7).
extern "C" fn track_cell(entry: usize, slot: usize, kind: usize) -> *const AtomicU64 {
    let at = ((slot - BUILT) * 2 + kind).min(5);
    let cells = TRACK_CACHE.with(|cache| {
        let cached = &cache[cache_slot((entry >> 4) as u64, TRACK_CACHE_LEN)];
        let (key, cells) = cached.get();
        if key == entry && let Some(cells) = cells {
            return cells;
        }
        let cells = TRACK[(entry >> 6) & (SHARDS - 1)]
            .get_or_make(entry, || Box::leak(Box::new([const { AtomicU64::new(0) }; 6])));
        cached.set((entry, Some(cells)));
        cells
    });
    &cells[at]
}

/// After the title cleared a record it just allocated (`entry`).
fn track_made(entry: usize, _: usize) {
    if let Some(cells) = TRACK[(entry >> 6) & (SHARDS - 1)].get(entry) {
        for cell in cells {
            cell.store(0, Ordering::Relaxed);
        }
    }
}

/// A view as the title keeps it (`rage_tex_view`): the texture at +8, the
/// range of its last transition at +0x12, its descriptor at +0x18.
#[repr(C, align(16))]
struct View([u8; 32]);

/// An added thread's views of the shadow maps' depth targets, by the row,
/// the thread and the target.
static SHADOW_VIEWS: [Shard<ViewKey, usize>; SHARDS] = [const { Shard::EMPTY }; SHARDS];

/// The view of target `index` of the row at `row` for the thread whose
/// index byte is `scaled / 16`. The title's five views of a target differ
/// in nothing but the range each thread writes before it uses its own
/// (they have one descriptor), and a use begins and ends within one call
/// on one thread: an added thread's is a copy of the first thread's, taken
/// again at every use so that it follows the title's making the views anew.
extern "C" fn shadow_view(row: usize, scaled: usize, index: usize) -> usize {
    let key = (row, scaled >> 4, index);
    let view = VIEW_CACHE.with(|cache| {
        let mut hash = RecordHasher::default();
        hash.write_usize(row >> 3);
        hash.write_usize(key.1);
        hash.write_usize(index);
        let cached = &cache[cache_slot(hash.finish(), VIEW_CACHE_LEN)];
        let (known, view) = cached.get();
        if known == key && view != 0 {
            return view;
        }
        let shard = (hash.finish() >> 48) as usize & (SHARDS - 1);
        let view = SHADOW_VIEWS[shard].get_or_make(key, || Box::into_raw(Box::new(View([0; 32]))) as usize);
        cached.set((key, view));
        view
    });
    unsafe {
        let first = *((*(row as *const usize) + index * 8) as *const usize);
        std::ptr::copy_nonoverlapping(first as *const u8, view as *mut u8, 32);
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighting_splits_default_off_only_on_nvidia() {
        // #2676/#2704: unset defaults off on NVIDIA hosts (the striping
        // reports) and on elsewhere; explicit on/off always wins.
        assert!(!split_default(None, true));
        assert!(split_default(None, false));
        assert!(!split_default(Some("bogus"), true));
        assert!(split_default(Some("bogus"), false));
        for off in ["0", "off", "false", "no"] {
            assert!(!split_default(Some(off), false), "{off:?}");
        }
        for on in ["1", " 1 ", "true", "on", "yes"] {
            assert!(split_default(Some(on), true), "{on:?}");
        }
    }

    #[test]
    fn clearing_reused_record_preserves_cached_cells() {
        let entry = 0x1234_5680;
        let cells: [&AtomicU64; 6] = std::array::from_fn(|n| {
            // SAFETY: track_cell returns a cell in the record's leaked allocation.
            unsafe { &*track_cell(entry, BUILT + n / 2, n % 2) }
        });
        for cell in cells {
            cell.store(17, Ordering::Relaxed);
        }
        std::thread::spawn(move || track_made(entry, 0)).join().unwrap();
        for (n, cell) in cells.into_iter().enumerate() {
            assert_eq!(cell.load(Ordering::Relaxed), 0);
            assert_eq!(std::ptr::from_ref(cell), track_cell(entry, BUILT + n / 2, n % 2));
        }
    }

    #[test]
    fn cached_shadow_view_is_copied_again_for_each_use() {
        let original = [1u8; 32];
        let replacement = [2u8; 32];
        let mut targets = [original.as_ptr() as usize];
        let target = targets.as_mut_ptr();
        let row = target as usize;
        let row = std::ptr::from_ref(&row) as usize;

        let view = shadow_view(row, BUILT * 16, 0);
        // SAFETY: shadow_view returns a live 32-byte view, read here by its owner.
        assert_eq!(unsafe { (view as *const [u8; 32]).read() }, original);
        // SAFETY: target points to the first slot of targets above.
        unsafe { target.write(replacement.as_ptr() as usize) };
        assert_eq!(shadow_view(row, BUILT * 16, 0), view);
        // SAFETY: the same view was refreshed by shadow_view.
        assert_eq!(unsafe { (view as *const [u8; 32]).read() }, replacement);
        assert_ne!(shadow_view(row, (BUILT + 1) * 16, 0), view);
    }

    #[test]
    fn default_recording_workers_keep_eight_on_eight_thread_and_larger_pools() {
        // >= 8T (4C/8T, 6C/12T, 4P+4E or 6P+8E bound, 16T+) -> 8 as in v0.7.2;
        // smaller pools (6C/6T) -> 6.
        assert_eq!(default_workers(8, 4), Some(6));
        assert_eq!(default_workers(8, 6), Some(6));
        assert_eq!(default_workers(8, 8), Some(8));
        assert_eq!(default_workers(8, 12), Some(8));
        assert_eq!(default_workers(8, 16), Some(8));
        assert_eq!(default_workers(8, 32), Some(8));
        assert_eq!(default_workers(5, 16), None);

        // Explicit LARP_SUBRENDER_WORKERS always overrides the default scaling.
        assert_eq!(resolve_workers(Some("8"), 8, 12), Some(8));
        assert_eq!(resolve_workers(Some("7"), 8, 12), Some(7));
        assert_eq!(resolve_workers(Some("5"), 8, 16), None);
        assert_eq!(resolve_workers(Some("4"), 8, 16), None);
        assert_eq!(resolve_workers(Some("12"), 8, 12), Some(8));
        assert_eq!(resolve_workers(Some("bad"), 8, 12), Some(8));
        assert_eq!(resolve_workers(Some("6"), 8, 12), Some(6));
        assert_eq!(resolve_workers(None, 8, 12), Some(8));
    }

    #[test]
    fn track_cell_4096_slot_cache_handles_many_distinct_records() {
        assert_eq!(TRACK_CACHE_LEN, 4096);
        let base_addr = 0x2000_0000usize;
        let ptrs: Vec<*const AtomicU64> = (0..512usize)
            .map(|i| {
                let entry = base_addr + i * 0x80;
                track_cell(entry, BUILT, 0)
            })
            .collect();
        for (i, &first_ptr) in ptrs.iter().enumerate() {
            let entry = base_addr + i * 0x80;
            assert_eq!(track_cell(entry, BUILT, 0), first_ptr);
            assert_ne!(track_cell(entry, BUILT, 1), first_ptr);
        }
    }

    #[test]
    fn lpt_mode_and_hoist_dep_parsing_defaults_and_opt_out() {
        assert_eq!(parse_lpt_mode(None), LptMode::Dynamic);
        assert_eq!(parse_lpt_mode(Some("dynamic")), LptMode::Dynamic);
        assert_eq!(parse_lpt_mode(Some("dyn")), LptMode::Dynamic);
        assert_eq!(parse_lpt_mode(Some("auto")), LptMode::Dynamic);
        assert_eq!(parse_lpt_mode(Some("0")), LptMode::Off);
        assert_eq!(parse_lpt_mode(Some("off")), LptMode::Off);
        assert_eq!(parse_lpt_mode(Some("false")), LptMode::Off);
        assert_eq!(parse_lpt_mode(Some("all")), LptMode::All);
        assert_eq!(parse_lpt_mode(Some("top4")), LptMode::TopN(4));
        assert_eq!(parse_lpt_mode(Some("top6")), LptMode::TopN(6));
        assert_eq!(parse_lpt_mode(Some("10")), LptMode::TopN(10));
        assert_eq!(parse_lpt_mode(Some("99")), LptMode::TopN(32));
        assert_eq!(parse_lpt_mode(Some("garbage")), LptMode::Dynamic);

        assert_eq!(parse_hoist_dep_mode(None), (true, 6, "cap6"));
        assert_eq!(parse_hoist_dep_mode(Some("cap6")), (true, 6, "cap6"));
        assert_eq!(parse_hoist_dep_mode(Some("cap5")), (true, 5, "cap5"));
        assert_eq!(parse_hoist_dep_mode(Some("cap7")), (true, 7, "cap7"));
        assert_eq!(parse_hoist_dep_mode(Some("ready")), (true, 128, "ready"));
        assert_eq!(parse_hoist_dep_mode(Some("off")), (false, 128, "off"));
        assert_eq!(parse_hoist_dep_mode(Some("0")), (false, 128, "off"));
    }

    #[test]
    fn dynamic_lpt_orders_heavy_descending_breaks_ties_fifo_and_never_hoists_unready() {
        // (task_ptr, weight_us, fifo_idx)
        // task 100: tiny (400 us), task 101: unready dep (0 us),
        // task 102: 5000 us, task 103: 9000 us, task 104: 5000 us (tie with 102),
        // task 105: 7500 us, task 106: 1200 us (exact threshold), task 107: 1199 us (below threshold).
        let tasks = [
            (100, 400, 0),
            (101, 0, 1),
            (102, 5_000, 2),
            (103, 9_000, 3),
            (104, 5_000, 4),
            (105, 7_500, 5),
            (106, 1_200, 6),
            (107, 1_199, 7),
        ];
        let mut out = [0usize; 8];

        // Dynamic with limit=4 (e.g. 6 workers -> hoist_room=4, keeping 2 FIFO workers):
        // Hoists 103 (9000), 105 (7500), 102 (5000, fifo 2), 104 (5000, fifo 4).
        // Remainder preserves exact FIFO order: 100, 101 (unready), 106, 107.
        let hoisted = lpt_schedule_wave(&tasks, LptMode::Dynamic, 4, &mut out);
        assert_eq!(hoisted, 4);
        assert_eq!(out, [103, 105, 102, 104, 100, 101, 106, 107]);

        // Dynamic with cap6 (limit=6, e.g. 8 workers): only 5 tasks meet >= 1200 us.
        let hoisted = lpt_schedule_wave(&tasks, LptMode::Dynamic, 6, &mut out);
        assert_eq!(hoisted, 5);
        assert_eq!(out, [103, 105, 102, 104, 106, 100, 101, 107]);

        // TopN(2): hoists top 2 strictly by weight with FIFO tie-breaking.
        let hoisted = lpt_schedule_wave(&tasks, LptMode::TopN(2), 2, &mut out);
        assert_eq!(hoisted, 2);
        assert_eq!(out, [103, 105, 100, 101, 102, 104, 106, 107]);

        // Off: strict FIFO identity.
        let hoisted = lpt_schedule_wave(&tasks, LptMode::Off, 6, &mut out);
        assert_eq!(hoisted, 0);
        assert_eq!(out, [100, 101, 102, 103, 104, 105, 106, 107]);
    }

    #[test]
    fn ema_timing_update_and_cold_start_weight_fallback() {
        // Cold start seeds directly with clamped sample.
        assert_eq!(ema_blend(0, 6_400), 6_400);
        assert_eq!(ema_blend(0, 120_000), LPT_EMA_CLAMP_US);

        // Steady-state 7/8 smoothing converges monotonically without overshoot.
        let mut ema = ema_blend(0, 8_000);
        assert_eq!(ema, 8_000);
        ema = ema_blend(ema, 4_000);
        assert_eq!(ema, 7_500); // (8000*7 + 4000) / 8
        for _ in 0..40 {
            ema = ema_blend(ema, 4_000);
        }
        assert!(ema <= 4_050 && ema >= 4_000);

        // Extreme spike is clamped to 50 ms before blending.
        assert_eq!(ema_blend(8_000, u32::MAX), ((8_000u64 * 7 + 50_000) >> 3) as u32);

        // Cold-start fallback weights (ema == 0).
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::Normal, false, false, false, 1, 0x015b_4aa0), 23_000);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::LightA, false, false, false, 1, 0x015b_4aa0), 23_000);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::LightA, true, false, false, 1, 0x015b_4aa0), 11_000);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::LightA, true, true, false, 1, 0x015b_4aa0), 5_000);
        // A duplicate instance of the lighting function is weighed unsplit.
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::Normal, true, true, false, 1, 0x015b_4aa0), 23_000);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::LightA2, true, true, false, 1, 0), 6_000);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::LightB, false, false, false, 1, 0), 22_500);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::LightB, true, true, false, 1, 0), 7_500);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::LightC, true, true, false, 1, 0), 5_500);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::Normal, false, false, false, 11, 0x0125_8ad0), 10_000);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::P11A, false, false, true, 11, 0x0125_8ad0), 4_800);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::P11A, false, false, false, 11, 0x0125_8ad0), 10_000);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::Normal, false, false, true, 11, 0x0125_8ad0), 10_000);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::P11B, false, false, true, 11, 0), 5_200);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::Normal, false, false, false, 78, 0x0093_cd10), 7_900);
        assert_eq!(lpt_resolve_weight(0, PhaseSeedKind::Normal, false, false, false, 99, 0xDEAD_BEEF), 0);

        // Live non-zero EMA overrides cold-start seed weights.
        assert_eq!(lpt_resolve_weight(3_456, PhaseSeedKind::LightB, true, true, false, 1, 0), 3_456);
        assert_eq!(lpt_resolve_weight(9_876, PhaseSeedKind::Normal, false, false, false, 78, 0x0093_cd10), 9_876);
    }

    #[test]
    fn byte_signature_verification_fails_closed_on_mismatched_bytes_and_non_retail_builds() {
        assert!(is_retail_1_0_2_1(RETAIL_1_0_2_1_BLAKE3, RETAIL_RUN_PHASES_RVA));
        assert!(is_retail_1_0_2_1(&RETAIL_1_0_2_1_BLAKE3.to_ascii_uppercase(), RETAIL_RUN_PHASES_RVA));
        assert!(!is_retail_1_0_2_1("0000000000000000000000000000000000000000000000000000000000000000", RETAIL_RUN_PHASES_RVA));
        assert!(!is_retail_1_0_2_1(RETAIL_1_0_2_1_BLAKE3, RETAIL_RUN_PHASES_RVA + 0x10));

        // Synthetic image buffer exercising `verify_call_sites` and `verify_byte_checks`.
        let mut image = vec![0x90u8; 0x100];
        let site_a = CallSitePatch { name: "site_a", rva: 0x10, expected: [0xE8, 0x11, 0x22, 0x33, 0x44] };
        let site_b = CallSitePatch { name: "site_b", rva: 0x30, expected: [0xE8, 0xAA, 0xBB, 0xCC, 0xDD] };
        image[0x10..0x15].copy_from_slice(&site_a.expected);
        image[0x30..0x35].copy_from_slice(&site_b.expected);
        image[0x50..0x57].copy_from_slice(&FREE_PHASE_ENTRY);
        let check = ByteCheck { name: "free_entry", rva: 0x50, expected: &FREE_PHASE_ENTRY };
        let base = image.as_ptr() as usize;

        // SAFETY: `image` covers offsets 0..0x100.
        unsafe {
            assert!(verify_call_sites(base, &[site_a, site_b]).is_ok());
            assert!(verify_byte_checks(base, &[check]).is_ok());
        }

        // Flip a single byte in the second call site: group check must fail closed cleanly.
        image[0x34] ^= 0x01;
        let err = unsafe { verify_call_sites(base, &[site_a, site_b]) }.unwrap_err();
        assert!(err.contains("site_b"), "unexpected error: {err}");
        assert!(err.contains("0x30"), "unexpected error: {err}");

        // Flip a single byte in the prologue check: must fail closed cleanly.
        image[0x53] ^= 0xFF;
        let err = unsafe { verify_byte_checks(base, &[check]) }.unwrap_err();
        assert!(err.contains("free_entry"), "unexpected error: {err}");
        assert!(err.contains("0x50"), "unexpected error: {err}");
    }

    #[test]
    fn retail_call_site_displacements_resolve_to_expected_targets() {
        let target_of = |site: CallSitePatch| -> usize {
            assert_eq!(site.expected[0], 0xE8, "{} must be E8 call rel32", site.name);
            let rel = i32::from_le_bytes(site.expected[1..5].try_into().unwrap());
            (site.rva + 5).wrapping_add_signed(rel as isize)
        };
        assert_eq!(target_of(SITE_WAKE), 0x0000_5930);
        assert_eq!(target_of(SITE_LOCK), 0x04E9_B640);
        assert_eq!(target_of(SITE_POP_LOCK), 0x04E9_B640);
        assert_eq!(target_of(SITE_EXEC), 0x043C_4370);
        assert_eq!(target_of(SITE_LIGHT_3F), 0x0036_9A50);
        assert_eq!(target_of(SITE_LIGHT_5120), 0x050C_CB70);
        assert_eq!(target_of(SITE_LIGHT_47), 0x0036_9A50);
        assert_eq!(target_of(SITE_LIGHT_48), 0x0036_9A50);
        assert_eq!(target_of(SITE_LIGHT_49), 0x0036_9A50);
        assert_eq!(target_of(SITE_LIGHT_49B), 0x0329_8510);
        assert_eq!(target_of(SITE_LIGHT_63B4), 0x052D_22E0);
        assert_eq!(target_of(SITE_LIGHT_4E), 0x0036_9A50);
        assert_eq!(target_of(SITE_P11_58), 0x0036_9A50);
        assert_eq!(target_of(SITE_P11_6D), 0x0036_9A50);
    }

    struct Credits {
        active: AtomicU32,
        initial: AtomicU32,
        workers: AtomicU32,
        pops: u32,
    }

    impl Credits {
        fn new() -> Self {
            Self { active: AtomicU32::new(0), initial: AtomicU32::new(0), workers: AtomicU32::new(8), pops: 0 }
        }

        fn start_wave(&mut self, mode: LptMode, cap_hoist: usize, workers: u32, tracking: bool) -> usize {
            let (room, _) = begin_wave_credits(&self.active, &self.initial, &self.workers, self.pops, workers, tracking);
            self.pops = 0;
            let hoisted = initial_hoist_limit(mode, cap_hoist, room);
            grant_initial_credits(&self.active, &self.initial, hoisted as u32, tracking);
            hoisted
        }

        fn pop(&mut self, count: usize) -> PopCredit {
            let credit = pop_credit(
                self.pops,
                self.initial.load(Ordering::Relaxed),
                self.workers.load(Ordering::Relaxed),
                self.active.load(Ordering::Acquire),
                count,
            );
            self.pops += 1;
            if credit == PopCredit::MayHoist {
                self.active.fetch_add(1, Ordering::AcqRel);
            }
            credit
        }

        fn finish_hoisted(&self) {
            release_credit(&self.active);
        }

        fn active(&self) -> u32 {
            self.active.load(Ordering::Acquire)
        }
    }

    #[test]
    fn fifo_workers_cannot_hoist_while_initial_hoists_fill_room() {
        // 8 workers: cap6 leaves 2 FIFO workers.
        let mut c = Credits::new();
        assert_eq!(c.start_wave(LptMode::Dynamic, 6, 8, true), 6);
        for _ in 0..6 {
            assert_eq!(c.pop(40), PopCredit::InheritInitial);
        }
        assert_eq!(c.pop(34), PopCredit::Fifo);
        assert_eq!(c.pop(33), PopCredit::Fifo);
        assert_eq!(c.active(), 6);
        assert_eq!(hoist_room(8, c.active()), 0);
        assert_eq!(c.pop(32), PopCredit::Fifo);
        assert_eq!(c.active(), 6);

        // 6 workers (LARP_SUBRENDER_WORKERS=6, or a pool under 8T): cap6 clamps to room=4, leaving 2 FIFO workers.
        let mut c6 = Credits::new();
        assert_eq!(c6.start_wave(LptMode::Dynamic, 6, 6, true), 4);
        for _ in 0..4 {
            assert_eq!(c6.pop(40), PopCredit::InheritInitial);
        }
        assert_eq!(c6.pop(36), PopCredit::Fifo);
        assert_eq!(c6.pop(35), PopCredit::Fifo);
        assert_eq!(c6.active(), 4);
        assert_eq!(hoist_room(6, c6.active()), 0);
    }

    #[test]
    fn finished_initial_hoist_frees_one_dynamic_hoist_and_unpopped_credits_carry() {
        let mut c = Credits::new();
        c.start_wave(LptMode::Dynamic, 6, 8, true);
        for _ in 0..8 {
            c.pop(40);
        }
        c.finish_hoisted();
        assert_eq!(c.active(), 5);
        assert_eq!(hoist_room(8, c.active()), 1);
        assert_eq!(c.pop(30), PopCredit::MayHoist);
        assert_eq!(c.active(), 6);
        assert_eq!(c.pop(29), PopCredit::Fifo);
        assert_eq!(c.active(), 6);

        // Unpopped initial hoists keep their credits across wave boundaries.
        let mut u = Credits::new();
        u.start_wave(LptMode::Dynamic, 6, 8, true);
        for _ in 0..4 {
            assert_eq!(u.pop(40), PopCredit::InheritInitial);
        }
        u.finish_hoisted();
        u.finish_hoisted();
        assert_eq!(u.active(), 4);
        assert_eq!(u.start_wave(LptMode::Dynamic, 6, 8, true), 2);
        assert_eq!(u.active(), 6);
        assert_eq!(u.initial.load(Ordering::Relaxed), 4);
        for _ in 0..4 {
            assert_eq!(u.pop(40), PopCredit::InheritInitial);
        }
        for _ in 4..10 {
            assert_eq!(u.pop(30), PopCredit::Fifo);
        }
        assert_eq!(u.active(), 6);
    }

    #[test]
    fn every_mode_and_worker_count_keeps_two_fifo_workers_for_cycle_safety() {
        let modes = [LptMode::TopN(4), LptMode::TopN(6), LptMode::TopN(32), LptMode::Dynamic, LptMode::All];
        for workers in 5..=8u32 {
            for mode in modes {
                for cap_hoist in [5, 6, 7, 128] {
                    for tracking in [true, false] {
                        let mut c = Credits::new();
                        c.active.store(3, Ordering::Release);
                        let hoisted = c.start_wave(mode, cap_hoist, workers, tracking) as u32;
                        if tracking {
                            assert!(3 + hoisted <= workers - 2, "{mode:?} cap={cap_hoist} workers={workers}");
                        } else {
                            assert_eq!(hoisted, 0, "{mode:?} cap={cap_hoist} workers={workers}");
                        }
                        for _ in 0..3 * workers {
                            c.pop(60);
                            assert!(c.active() <= workers - 2, "{mode:?} cap={cap_hoist} workers={workers}");
                        }
                    }
                }
            }
        }
        assert_eq!(wave_workers(3, 8), 3);
        assert_eq!(wave_workers(12, 6), 6);
        assert_eq!(initial_hoist_limit(LptMode::Off, 128, 6), 0);
        assert_eq!(initial_hoist_limit(LptMode::All, 128, 6), 6);

        // Release and wave boundary never underflow.
        let d = Credits::new();
        d.finish_hoisted();
        assert_eq!(d.active(), 0);
        d.active.store(1, Ordering::Release);
        d.finish_hoisted();
        d.finish_hoisted();
        assert_eq!(d.active(), 0);
    }

    #[test]
    fn segment_bound_stops_at_wrapped_sentinel_and_producer_ordering_swaps_a2_first() {
        let bound = 42 << 30 | 126 << 23 | 3 << 16 | 2900;
        for head in [126, 127, 0, 1, 2] {
            assert_eq!(segment_prefix_bound(bound, 42, head), Some(2900));
        }
        for head in [125, 3, 4] {
            assert_eq!(segment_prefix_bound(bound, 42, head), None);
        }
        assert_eq!(segment_prefix_bound(bound, 43, 1), None);

        let mut tasks = [13, 22, 17, 12, 93];
        order_lighting_producer(&mut tasks, 12, 22);
        assert_eq!(tasks, [13, 12, 17, 22, 93]);
        order_lighting_producer(&mut tasks, 12, 27);
        assert_eq!(tasks, [13, 12, 17, 22, 93]);
    }

    #[test]
    fn lighting_49_target_accepts_original_and_tls_relocated_load_and_fails_closed_otherwise() {
        // The old 8-byte check began with the same strict 6-byte `mov eax, [rip + ..]`.
        assert_eq!(LIGHT_49_TARGET_CHECK.prefix, &[0x8B, 0x05, 0xEA, 0x2E, 0x85, 0x05]);
        let check = TlsLoadCheck { name: "light_49", rva: 0x10, prefix: LIGHT_49_TARGET_CHECK.prefix };
        let original = TLS_RCX_LOAD;
        let mut image = vec![0xCCu8; 0x80];
        image[0x10..0x16].copy_from_slice(check.prefix);
        image[0x16..0x1F].copy_from_slice(&original);
        // Valid `larp_loader::tls::thunks` entry for `rcx` (index = 2 -> disp = 16) at offset 0x40.
        let mut rcx_thunk = [0u8; TLS_RCX_THUNK_LEN];
        rcx_thunk[..TLS_LOAD_LEN].copy_from_slice(&TLS_RCX_LOAD);
        rcx_thunk[TLS_LOAD_LEN..TLS_LOAD_LEN + 3].copy_from_slice(&TLS_RCX_THUNK_LEA);
        rcx_thunk[12..16].copy_from_slice(&16u32.to_le_bytes());
        rcx_thunk[16] = 0xC3;
        image[0x40..0x40 + TLS_RCX_THUNK_LEN].copy_from_slice(&rcx_thunk);
        let at = |image: &Vec<u8>| image.as_ptr() as usize;

        // Unrelocated (TLS index 0): the retail `mov rcx, gs:[0x58]`.
        // SAFETY: `image` covers offsets 0..0x80 in every call below.
        assert!(unsafe { verify_tls_load_check(at(&image), &check) }.is_ok());

        // Relocated exactly as `larp_loader::tls::patch` rewrites it: `call thunks[rcx]; nop4`.
        let rel = ((0x40isize - (0x16isize + 5)) as i32).to_le_bytes();
        image[0x16] = 0xE8;
        image[0x17..0x1B].copy_from_slice(&rel);
        image[0x1B..0x1F].copy_from_slice(&TLS_LOAD_RELOCATED_TAIL);
        assert!(unsafe { verify_tls_load_check(at(&image), &check) }.is_ok());

        // Zero displacement must fail closed even with a valid tail.
        image[0x17..0x1B].copy_from_slice(&0i32.to_le_bytes());
        assert!(unsafe { verify_tls_load_check(at(&image), &check) }.is_err());

        // Relocated call targeting a wrong-register or zero-disp thunk must fail closed.
        image[0x17..0x1B].copy_from_slice(&rel);
        image[0x40 + 3] = 0x04; // `mov rax, gs:[0x58]` instead of `rcx`
        assert!(unsafe { verify_tls_load_check(at(&image), &check) }.is_err());
        image[0x40 + 3] = 0x0C;
        image[0x40 + 12..0x40 + 16].copy_from_slice(&0u32.to_le_bytes());
        assert!(unsafe { verify_tls_load_check(at(&image), &check) }.is_err());
        image[0x40 + 12..0x40 + 16].copy_from_slice(&16u32.to_le_bytes());
        assert!(unsafe { verify_tls_load_check(at(&image), &check) }.is_ok());

        // Corrupted relocation tail.
        image[0x1E] = 0x01;
        let err = unsafe { verify_tls_load_check(at(&image), &check) }.unwrap_err();
        assert!(err.contains("light_49") && err.contains("0x10"), "unexpected error: {err}");
        image[0x16..0x1F].copy_from_slice(&original);
        assert!(unsafe { verify_tls_load_check(at(&image), &check) }.is_ok());

        // Corrupted strict prefix.
        image[0x12] ^= 0x01;
        assert!(unsafe { verify_tls_load_check(at(&image), &check) }.is_err());
        image[0x12] ^= 0x01;

        // Wrong register (`mov rax, gs:[0x58]`) and other corrupt forms must fail closed.
        for bad in [
            [0x90; 9],
            [0x65, 0x48, 0x8B, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00],
            [0x65, 0x48, 0x8B, 0x0C, 0x25, 0x59, 0x00, 0x00, 0x00],
            [0x65, 0x48, 0x8B, 0x24, 0x25, 0x58, 0x00, 0x00, 0x00],
            [0x65, 0x4C, 0x8B, 0x0C, 0x25, 0x58, 0x00, 0x00, 0x00],
            [0xE9, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x40, 0x00],
            [0xE8, 0x00, 0x00, 0x00, 0x00, 0x90, 0x90, 0x90, 0x90],
        ] {
            image[0x16..0x1F].copy_from_slice(&bad);
            assert!(unsafe { verify_tls_load_check(at(&image), &check) }.is_err(), "{bad:02x?}");
        }
        assert!(!is_tls_rcx_load_at(at(&image) + 0x16, &original[..8]));
    }

    #[test]
    fn dependency_hoist_off_also_disables_hoisting_in_dynamic_pop() {
        let (allow_off, _, name) = parse_hoist_dep_mode(Some("off"));
        assert_eq!((allow_off, name), (false, "off"));
        let (allow_default, _, _) = parse_hoist_dep_mode(None);
        assert!(allow_default);

        let sem = AtomicI32::new(-1);
        let phase_with = |dep_sem: usize| RagePhase { dep_sem, fn_ptr: 0, this_ptr: 0, arg_u32: 0, phase_id: 78, _pad: [0; 4] };
        let dep = phase_with(std::ptr::from_ref(&sem) as usize);
        let free = phase_with(0);
        let dep_at = std::ptr::from_ref(&dep) as usize;
        let free_at = std::ptr::from_ref(&free) as usize;

        // SAFETY: both phases are live `RagePhase`s; `dep_sem` is 0 or `sem`.
        unsafe {
            // Ready dependent phase: runs normally, never hoisted with `off`.
            let (ready, hoistable, _) = lpt_eval_phase(dep_at, 0, false, false, allow_off);
            assert!(ready && !hoistable);
            let (ready, hoistable, _) = lpt_eval_phase(dep_at, 0, false, true, allow_off);
            assert!(ready && !hoistable);
            // Default cap mode may hoist it.
            let (ready, hoistable, _) = lpt_eval_phase(dep_at, 0, false, false, allow_default);
            assert!(ready && hoistable);
            // No dependency: hoistable either way.
            assert!(lpt_eval_phase(free_at, 0, false, false, allow_off).1);
            // Unready: neither.
            sem.store(0, Ordering::Release);
            let (ready, hoistable, _) = lpt_eval_phase(dep_at, 0, false, true, allow_default);
            assert!(!ready && !hoistable);
        }
        assert!(!dep_hoistable(true, true, false));
        assert!(dep_hoistable(true, true, true));
        assert!(dep_hoistable(true, false, false));
        assert!(!dep_hoistable(false, false, true));
    }

    #[test]
    fn critical_path_boost_defaults_to_above_normal_and_never_lowers_or_restores_unknown() {
        assert_eq!(parse_boost_priority(None), Some(THREAD_PRIORITY_ABOVE_NORMAL));
        assert_eq!(parse_boost_priority(Some("garbage")), Some(THREAD_PRIORITY_ABOVE_NORMAL));
        assert_eq!(parse_boost_priority(Some("0")), None);
        assert_eq!(parse_boost_priority(Some(" off ")), None);
        assert_eq!(parse_boost_priority(Some(" Above ")), Some(THREAD_PRIORITY_ABOVE_NORMAL));
        assert_eq!(parse_boost_priority(Some("highest")), Some(THREAD_PRIORITY_HIGHEST));
        assert_eq!(parse_boost_priority(Some("2")), Some(THREAD_PRIORITY_HIGHEST));
        assert_eq!(parse_boost_priority(Some("critical")), Some(THREAD_PRIORITY_TIME_CRITICAL));
        assert!(THREAD_PRIORITY_ABOVE_NORMAL < THREAD_PRIORITY_HIGHEST);
        assert!(THREAD_PRIORITY_HIGHEST < THREAD_PRIORITY_TIME_CRITICAL);

        assert_eq!(boost_from(0, THREAD_PRIORITY_ABOVE_NORMAL), Some(0));
        assert_eq!(boost_from(-2, THREAD_PRIORITY_ABOVE_NORMAL), Some(-2));
        assert_eq!(boost_from(THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_ABOVE_NORMAL), None);
        assert_eq!(boost_from(THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_ABOVE_NORMAL), None);
        assert_eq!(boost_from(THREAD_PRIORITY_TIME_CRITICAL, THREAD_PRIORITY_HIGHEST), None);
        assert_eq!(boost_from(THREAD_PRIORITY_ERROR_RETURN, THREAD_PRIORITY_ABOVE_NORMAL), None);

        // A real boost on this thread restores exactly the old priority.
        #[cfg(windows)]
        {
            // SAFETY: pseudo-handle of the calling thread.
            let before = unsafe { GetThreadPriority(GetCurrentThread()) };
            let old = boost_current_thread_priority();
            restore_current_thread_priority(old);
            // SAFETY: as above.
            assert_eq!(unsafe { GetThreadPriority(GetCurrentThread()) }, before);
        }
    }

    #[test]
    fn split_set_reuse_is_skipped_while_any_part_is_in_flight() {
        let in_flight = AtomicU32::new(0);
        assert!(claim_split_set(&in_flight, LIGHT_PART_A | LIGHT_PART_B | LIGHT_PART_C));
        assert!(!claim_split_set(&in_flight, LIGHT_PART_A | LIGHT_PART_B));
        release_split_part(&in_flight, LIGHT_PART_A);
        release_split_part(&in_flight, LIGHT_PART_A);
        release_split_part(&in_flight, LIGHT_PART_B);
        assert!(!claim_split_set(&in_flight, LIGHT_PART_A | LIGHT_PART_B), "Part C still running");
        assert_eq!(in_flight.load(Ordering::Relaxed), LIGHT_PART_C);
        release_split_part(&in_flight, LIGHT_PART_C);
        assert!(claim_split_set(&in_flight, LIGHT_PART_A | LIGHT_PART_B));
    }

    /// A fake `run_phases` list: the 128-entry ring at `+0x50`, its indices
    /// at `+0x450..`, and the per-phase parallel flags at `[+0x530]`.
    struct FakeList {
        words: Vec<u64>,
        flags: Vec<u32>,
    }

    impl FakeList {
        fn new(ring: &[usize]) -> Self {
            let mut list = Self { words: vec![0; 0x540 / 8], flags: vec![1; 128] };
            for (j, &phase) in ring.iter().enumerate() {
                list.words[0x50 / 8 + 1 + j] = phase as u64;
            }
            list.set_u32(0x450, ring.len() as u32);
            list.set_u32(0x454, 0);
            list.set_u32(0x458, ring.len() as u32);
            list.words[0x530 / 8] = list.flags.as_ptr() as u64;
            list
        }

        fn set_u32(&mut self, at: usize, v: u32) {
            let w = &mut self.words[at / 8];
            let shift = (at % 8) * 8;
            *w = *w & !(0xFFFF_FFFFu64 << shift) | u64::from(v) << shift;
        }

        fn addr(&self) -> usize {
            self.words.as_ptr() as usize
        }

        fn count(&self) -> usize {
            (self.words[0x458 / 8] & 0xFFFF_FFFF) as usize
        }

        fn ring(&self) -> Vec<usize> {
            (0..self.count()).map(|j| self.words[0x50 / 8 + 1 + j] as usize).collect()
        }
    }

    fn fake_phase(dep_sem: usize, fn_ptr: usize, phase_id: u32) -> Box<RagePhase> {
        Box::new(RagePhase { dep_sem, fn_ptr, this_ptr: 0x7700, arg_u32: 3, phase_id, _pad: [0; 4] })
    }

    #[test]
    fn lighting_split_tracks_exact_source_instance_and_waits_for_drain() {
        let base = 0x10_0000_0000usize;
        let light_fn = base + 0x015B_4AA0;
        let others: Vec<_> = (0..3).map(|n| fake_phase(0, base + 0x100 * n, 40 + n as u32)).collect();
        let first = fake_phase(0, light_fn, 1);
        let dup = fake_phase(0, light_fn, 1);
        let at = |p: &RagePhase| std::ptr::from_ref(p) as usize;
        let ring = [at(&others[0]), at(&first), at(&others[1]), at(&dup), at(&others[2])];

        let list = FakeList::new(&ring);
        assert_eq!(inject_lighting_split_inner(list.addr(), base, true), (true, false, false));
        assert_eq!(list.ring(), [ring[0], ring[1], PART_B_PHASE.addr(), ring[2], ring[3], ring[4]]);
        assert_eq!(LIGHT_SRC_PHASE.load(Ordering::Acquire), at(&first));
        assert_eq!(LIGHT_IN_FLIGHT.load(Ordering::Acquire), LIGHT_PART_A | LIGHT_PART_B);
        assert_eq!(phase_seed_kind(at(&first)), PhaseSeedKind::LightA);
        assert_eq!(phase_seed_kind(at(&dup)), PhaseSeedKind::Normal);

        // The duplicate instance is not Part A: it runs unsplit.
        let kind = classify_exec_phase(at(&dup), 0x015B_4AA0, 1);
        assert_eq!(kind, ExecKind { light: 4, p11: 0, rt_bvh: false });
        assert_eq!(split_part_bits(kind), (0, 0));
        // The injected instance is Part A exactly once.
        let kind = classify_exec_phase(at(&first), 0x015B_4AA0, 1);
        assert_eq!(kind.light, 1);
        assert_eq!(split_part_bits(kind), (LIGHT_PART_A, 0));
        assert_eq!(classify_exec_phase(at(&first), 0x015B_4AA0, 1).light, 4);
        assert_eq!(classify_exec_phase(PART_B_PHASE.addr(), 0, 1).light, 2);

        // Part A finished, Part B still in flight: the next frame stays unsplit
        // and its ring is left alone.
        release_split_part(&LIGHT_IN_FLIGHT, LIGHT_PART_A);
        let next = FakeList::new(&ring);
        assert_eq!(inject_lighting_split_inner(next.addr(), base, true), (false, false, false));
        assert_eq!(next.ring(), ring);
        assert_eq!(LIGHT_SRC_PHASE.load(Ordering::Acquire), 0);

        // Drained: the next frame splits again.
        release_split_part(&LIGHT_IN_FLIGHT, LIGHT_PART_B);
        assert_eq!(inject_lighting_split_inner(next.addr(), base, true), (true, false, false));
        assert_eq!(LIGHT_SRC_PHASE.load(Ordering::Acquire), at(&first));
        assert!(take_split_source(&LIGHT_SRC_PHASE, at(&first)));
        LIGHT_IN_FLIGHT.store(0, Ordering::Release);
    }

    #[test]
    fn p11_split_tracks_exact_source_instance_and_waits_for_drain() {
        let base = 0x20_0000_0000usize;
        let p11_fn = base + 0x0125_8AD0;
        let others: Vec<_> = (0..3).map(|n| fake_phase(0, base + 0x100 * n, 50 + n as u32)).collect();
        let first = fake_phase(0, p11_fn, 0x0B);
        let dup = fake_phase(0, p11_fn, 0x0B);
        let at = |p: &RagePhase| std::ptr::from_ref(p) as usize;
        let ring = [at(&others[0]), at(&first), at(&others[1]), at(&dup), at(&others[2])];

        let list = FakeList::new(&ring);
        assert!(inject_p11_split_inner(list.addr(), base, true));
        assert_eq!(list.ring(), [ring[0], ring[1], P11_B_PHASE.addr(), ring[2], ring[3], ring[4]]);
        assert_eq!(P11_SRC_PHASE.load(Ordering::Acquire), at(&first));
        assert_eq!(P11_IN_FLIGHT.load(Ordering::Acquire), P11_PART_A | P11_PART_B);

        assert_eq!(classify_exec_phase(at(&dup), 0x0125_8AD0, 0x0B).p11, 3);
        assert_eq!(classify_exec_phase(at(&first), 0x0125_8AD0, 0x0B).p11, 1);
        assert_eq!(classify_exec_phase(at(&first), 0x0125_8AD0, 0x0B).p11, 3);
        assert_eq!(classify_exec_phase(P11_B_PHASE.addr(), 0, 0x0B).p11, 2);

        // P11 Part B still in flight: no reuse of `P11_B_PHASE` this frame.
        release_split_part(&P11_IN_FLIGHT, P11_PART_A);
        let next = FakeList::new(&ring);
        assert!(!inject_p11_split_inner(next.addr(), base, true));
        assert_eq!(next.ring(), ring);

        release_split_part(&P11_IN_FLIGHT, P11_PART_B);
        assert!(inject_p11_split_inner(next.addr(), base, true));
        assert!(take_split_source(&P11_SRC_PHASE, at(&first)));
        P11_IN_FLIGHT.store(0, Ordering::Release);
    }

    // Stands in for a title function whose `call larp_light_at_5120_target`
    // was replaced by a `jmp` to the split stub (`SiteHook::Jump`): the stub
    // must make the call itself, with the arguments and stack of the call
    // site, and come back to the instruction after it with the result.
    std::arch::global_asm!(
        "
        .globl larp_test_site_5120
    larp_test_site_5120:
        push rbx
        sub rsp, 0x20
        mov rbx, rsp
        jmp larp_light_at_5120
        .globl larp_test_resume_5120
    larp_test_resume_5120:
        cmp rbx, rsp
        jne 2f
        add rsp, 0x20
        pop rbx
        ret
    2:
        ud2
        "
    );

    unsafe extern "C" {
        fn larp_test_site_5120(a: u64, b: u64) -> u64;
        fn larp_test_resume_5120();
    }

    extern "C" fn fake_5120_callee(a: u64, b: u64) -> u64 {
        a.wrapping_mul(3) ^ b
    }

    #[test]
    fn jumped_split_stub_makes_the_original_call_and_resumes_after_the_site() {
        LIGHT_5120_TARGET.store(fake_5120_callee as *const () as usize, Ordering::Release);
        LIGHT_5120_RESUME.store(larp_test_resume_5120 as *const () as usize, Ordering::Release);
        assert_eq!(TLS_LIGHT_TIER.with(Cell::get), 0);
        for (a, b) in [(1u64, 2u64), (0xDEAD_BEEF, 0x1234_5678_9ABC), (u64::MAX, 7)] {
            // SAFETY: the stub passes through (no split tier on this thread).
            assert_eq!(unsafe { larp_test_site_5120(a, b) }, a.wrapping_mul(3) ^ b);
        }
    }

    std::arch::global_asm!(
        "
        .globl larp_test_site_3f
    larp_test_site_3f:
        push rbx
        push rdi
        push rbp
        push r12
        sub rsp, 0x28
        mov rbp, rsp
        mov rbx, r8
        mov rdi, r9
        mov r12, r9
        jmp larp_light_at_3f
        .globl larp_test_resume_3f
    larp_test_resume_3f:
        cmp rbp, rsp
        jne 2f
        cmp rdi, r12
        jne 2f
        add rsp, 0x28
        pop r12
        pop rbp
        pop rdi
        pop rbx
        ret
    2:
        ud2
        "
    );

    unsafe extern "C" {
        fn larp_test_site_3f(a: u64, b: u64, fake_rbx: u64, fake_rdi: u64) -> u64;
        fn larp_test_resume_3f();
    }

    #[test]
    fn light_3f_stub_passthrough_preserves_stack_and_rdi() {
        LIGHT_MARKER_TARGET.store(fake_5120_callee as *const () as usize, Ordering::Release);
        LIGHT_3F_RESUME.store(larp_test_resume_3f as *const () as usize, Ordering::Release);
        assert_eq!(TLS_LIGHT_ROLE.with(Cell::get), 0);
        for (a, b, rbx_v, rdi_v) in [
            (7u64, 11u64, 0x1000_0100, 0xCAFE_BABE_0000_0001),
            (0xDEAD_BEEF, 42, 0x2000_0000, 0x0),
        ] {
            // SAFETY: `TLS_LIGHT_ROLE == 0`, so `larp_light_at_3f` takes the passthrough path.
            assert_eq!(unsafe { larp_test_site_3f(a, b, rbx_v, rdi_v) }, a.wrapping_mul(3) ^ b);
        }
    }

    #[test]
    fn three_way_sync_defaults_to_past46_and_accepts_overrides() {
        assert_eq!(parse_three_way_sync(None), ThreeWaySync::Past46);
        assert_eq!(parse_three_way_sync(Some("")), ThreeWaySync::Past46);
        assert_eq!(parse_three_way_sync(Some("unknown")), ThreeWaySync::Past46);
        assert_eq!(parse_three_way_sync(Some("past46")), ThreeWaySync::Past46);
        assert_eq!(parse_three_way_sync(Some("46")), ThreeWaySync::Past46);
        assert_eq!(parse_three_way_sync(Some("past47")), ThreeWaySync::Past47);
        assert_eq!(parse_three_way_sync(Some("47")), ThreeWaySync::Past47);
        assert_eq!(parse_three_way_sync(Some("full")), ThreeWaySync::Full);
        assert_eq!(parse_three_way_sync(Some("all")), ThreeWaySync::Full);
        assert_eq!(parse_three_way_sync(Some("none")), ThreeWaySync::None);
        assert_eq!(parse_three_way_sync(Some("0")), ThreeWaySync::None);
        assert_eq!(parse_three_way_sync(Some("off")), ThreeWaySync::None);
    }

    #[test]
    fn read_light_a2_dil_matches_retail_conjunction_and_handles_null() {
        let null_slot: usize = 0;
        // SAFETY: `null_slot` is a valid stack `usize` holding null.
        assert_eq!(unsafe { read_light_a2_dil(&null_slot) }, 0);

        let mut backing = vec![0u8; 0x260];
        let slot: usize = backing.as_ptr() as usize;
        // SAFETY: `backing` covers `+0x8` (u32) and `+0x248` (u64).
        unsafe {
            assert_eq!(read_light_a2_dil(&slot), 0);
            *(backing.as_mut_ptr().add(0x248) as *mut u64) = 0x1234;
            assert_eq!(read_light_a2_dil(&slot), 0);
            *(backing.as_mut_ptr().add(0x008) as *mut u32) = 1;
            assert_eq!(read_light_a2_dil(&slot), 1);
            *(backing.as_mut_ptr().add(0x248) as *mut u64) = 0;
            assert_eq!(read_light_a2_dil(&slot), 0);
        }
    }

    #[test]
    fn clear_p11_rt_active_flag_clears_only_active_state() {
        // SAFETY: null is a safe no-op.
        unsafe { clear_p11_rt_active_flag(0) };

        let mut gctx = vec![0u8; 0x12380];
        let base = gctx.as_mut_ptr() as usize;
        // SAFETY: `gctx` covers offset `+0x1237c`.
        unsafe {
            gctx[0x1237C] = 1;
            clear_p11_rt_active_flag(base);
            assert_eq!(gctx[0x1237C], 0);
            // Non-1 sentinel values must stay untouched, matching `cmp byte [rcx+0x1237c], 1; jne`.
            gctx[0x1237C] = 2;
            clear_p11_rt_active_flag(base);
            assert_eq!(gctx[0x1237C], 2);
        }
    }
}

unsafe extern "C" {
    fn larp_shadow_view_r12();
    fn larp_shadow_view_r15();
    fn larp_track_load_first();
    fn larp_track_store_first();
    fn larp_track_clear_second();
    fn larp_track_load_second();
    fn larp_track_store_second();
    fn larp_track_clear_first();
}

// One routine for each of the six instructions (`track_slots`), called in
// its place: the instruction itself for a slot below five, else the same
// on the cell `track_cell` gives. `larp_track_cell` takes the record,
// the slot and the kind on the stack, returns the cell in rax and keeps
// every other register and the flags; the two that clear keep the flags
// themselves, the others stand before a `test` or a `cmp`.
std::arch::global_asm!(
    "
    .globl larp_track_cell
larp_track_cell:
    pushfq
    push rbp
    mov rbp, rsp
    push rcx
    push rdx
    push r8
    push r9
    push r10
    push r11
    lea rsp, [rsp - 0x80]
    and rsp, -16
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    movups [rsp + 0x60], xmm4
    movups [rsp + 0x70], xmm5
    mov rcx, [rbp + 40]
    mov rdx, [rbp + 32]
    mov r8, [rbp + 24]
    call {cell}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    movups xmm4, [rsp + 0x60]
    movups xmm5, [rsp + 0x70]
    lea rsp, [rbp - 48]
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdx
    pop rcx
    pop rbp
    popfq
    ret

    .globl larp_shadow_view
larp_shadow_view:
    pushfq
    push rbp
    mov rbp, rsp
    push rcx
    push rdx
    push r8
    push r9
    push r10
    push r11
    lea rsp, [rsp - 0x80]
    and rsp, -16
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    movups [rsp + 0x60], xmm4
    movups [rsp + 0x70], xmm5
    mov rcx, [rbp + 40]
    mov rdx, [rbp + 32]
    mov r8, [rbp + 24]
    call {view}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    movups xmm4, [rsp + 0x60]
    movups xmm5, [rsp + 0x70]
    lea rsp, [rbp - 48]
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdx
    pop rcx
    pop rbp
    popfq
    ret

    .globl larp_shadow_view_r12
larp_shadow_view_r12:
    pushfq
    cmp eax, 80
    jae 1f
    mov rax, [rax + rdx]
    mov r12, [rax + rcx*8]
    popfq
    ret
1:  push rdx
    push rax
    push rcx
    call larp_shadow_view
    lea rsp, [rsp + 24]
    mov r12, rax
    popfq
    ret

    .globl larp_shadow_view_r15
larp_shadow_view_r15:
    pushfq
    cmp eax, 80
    jae 1f
    mov rax, [rax + rdx]
    mov r15, [rax + rcx*8]
    popfq
    ret
1:  push rdx
    push rax
    push rcx
    call larp_shadow_view
    lea rsp, [rsp + 24]
    mov r15, rax
    popfq
    ret

    .globl larp_track_load_first
larp_track_load_first:
    cmp edi, 5
    jae 1f
    mov r12, [r13 + rdi*8]
    ret
1:  push rax
    push r13
    push rdi
    push 0
    call larp_track_cell
    lea rsp, [rsp + 24]
    mov r12, [rax]
    pop rax
    ret

    .globl larp_track_store_first
larp_track_store_first:
    cmp edi, 5
    jae 1f
    mov [r13 + rdi*8], r12
    ret
1:  push rax
    push r13
    push rdi
    push 0
    call larp_track_cell
    lea rsp, [rsp + 24]
    mov [rax], r12
    pop rax
    ret

    .globl larp_track_clear_second
larp_track_clear_second:
    pushfq
    cmp edi, 5
    jae 1f
    mov qword ptr [r13 + rdi*8 + 0x28], 0
    popfq
    ret
1:  push rax
    push r13
    push rdi
    push 1
    call larp_track_cell
    lea rsp, [rsp + 24]
    mov qword ptr [rax], 0
    pop rax
    popfq
    ret

    .globl larp_track_load_second
larp_track_load_second:
    cmp r12d, 5
    jae 1f
    mov rbx, [r14 + r12*8 + 0x28]
    ret
1:  push rax
    push r14
    push r12
    push 1
    call larp_track_cell
    lea rsp, [rsp + 24]
    mov rbx, [rax]
    pop rax
    ret

    .globl larp_track_store_second
larp_track_store_second:
    cmp r12d, 5
    jae 1f
    mov [r14 + r12*8 + 0x28], rbx
    ret
1:  push rax
    push r14
    push r12
    push 1
    call larp_track_cell
    lea rsp, [rsp + 24]
    mov [rax], rbx
    pop rax
    ret

    .globl larp_track_clear_first
larp_track_clear_first:
    pushfq
    cmp r12d, 5
    jae 1f
    mov qword ptr [r14 + r12*8], 0
    popfq
    ret
1:  push rax
    push r14
    push r12
    push 0
    call larp_track_cell
    lea rsp, [rsp + 24]
    mov qword ptr [rax], 0
    pop rax
    popfq
    ret
    ",
    cell = sym track_cell,
    view = sym shadow_view,
);

/// `frame_run_render_phases` as it was.
static RUN_PHASES: AtomicUsize = AtomicUsize::new(0);

/// In place of `frame_run_render_phases(list)`, whose first call makes the
/// recording threads: before that call, the added threads' elements of the
/// arrays marked so become copies of the build's last one (which no thread
/// has had for its own yet), their wait semaphores are made, and the
/// setters start to run for them too.
extern "system" fn run_phases(list: usize, b: usize, c: usize, d: usize) -> u64 {
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| {
        let Some(live) = LIVE.get() else { return };
        let s = live.table;
        for (i, t) in s.tables.iter().enumerate() {
            if t.fill == Fill::Copy {
                // SAFETY: elements of an array of ours, `stride` long each;
                // no thread has an added element's index yet.
                live.added_elements(i, |element, last| unsafe {
                    std::ptr::copy_nonoverlapping(last as *const u8, element as *mut u8, t.stride);
                    for &at in t.fix {
                        let pointer = (element + at) as *mut usize;
                        if let Some(inside) = pointer.read().checked_sub(last).filter(|&inside| inside < t.stride) {
                            pointer.write(element + inside);
                        }
                    }
                });
            }
        }
        // SAFETY: the title's own maker of these semaphores, on its render
        // thread; the table of handles is ours, 16 long.
        let create: extern "system" fn(u32) -> usize = unsafe { std::mem::transmute(live.base + s.semaphore_create) };
        live.added_elements(s.wait_semaphores, |element, _| unsafe { (element as *mut usize).write(create(0)) });
        larp_loader::replay_for(live.added);
    });
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(RUN_PHASES.load(Ordering::Acquire)) };
    let base = LPT_BASE.load(Ordering::Acquire);
    let (split, split_3way, split_4way) = if base != 0 && lighting_split_installed() {
        inject_lighting_split(list, base)
    } else {
        (false, false, false)
    };
    let p11_split = if base != 0 && p11_split_installed() {
        inject_p11_split(list, base)
    } else {
        false
    };
    SPLIT_ACTIVE_THIS_FRAME.store(split, Ordering::Release);
    SPLIT_3WAY_ACTIVE_THIS_FRAME.store(split_3way, Ordering::Release);
    SPLIT_4WAY_ACTIVE_THIS_FRAME.store(split_4way, Ordering::Release);
    P11_SPLIT_ACTIVE_THIS_FRAME.store(p11_split, Ordering::Release);
    let result = original(list, b, c, d);
    // Wake any worker whose start was still deferred before the frame's
    // flags go. Split roles do not depend on these flags (a part is known by
    // its address or exact source instance, its tier fixed at injection),
    // and the next frame splits only once every part has finished
    // (`LIGHT_IN_FLIGHT` / `P11_IN_FLIGHT`); the flags only weigh the
    // scheduling of this frame's waves.
    lpt_flush_pending_wakes();
    SPLIT_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
    SPLIT_3WAY_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
    SPLIT_4WAY_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
    P11_SPLIT_ACTIVE_THIS_FRAME.store(false, Ordering::Release);
    result
}

// ============================================================================
// Dynamic LPT Scheduler, 4-Way Lighting Split, P11 Split & RT P78 Boost
// Adapted from `larp-more-better` / `cuddlyblanket/larp-frontier`
// (GPL-3.0-or-later), strictly gated and byte-verified against retail 1.0.2.1.
// ============================================================================

/// Retail `1.0.2.1` executable BLAKE3 digest (`larp_game::hooks`).
const RETAIL_1_0_2_1_BLAKE3: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const RETAIL_RUN_PHASES_RVA: usize = 0x43C_38A0;

const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
const THREAD_PRIORITY_HIGHEST: i32 = 2;
const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;
const THREAD_PRIORITY_ERROR_RETURN: i32 = i32::MAX;

#[cfg(windows)]
#[repr(C)]
struct MemoryBasicInformation {
    base_address: usize,
    allocation_base: usize,
    allocation_protect: u32,
    partition_id: u16,
    region_size: usize,
    state: u32,
    protect: u32,
    kind: u32,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThread() -> isize;
    fn GetThreadPriority(thread: isize) -> i32;
    fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    fn VirtualQuery(
        address: *const core::ffi::c_void,
        buffer: *mut MemoryBasicInformation,
        length: usize,
    ) -> usize;
}

/// Returns true only for the exact byte-verified retail `1.0.2.1` executable.
fn is_retail_1_0_2_1(blake3_hex: &str, run_phases_rva: usize) -> bool {
    blake3_hex.eq_ignore_ascii_case(RETAIL_1_0_2_1_BLAKE3) && run_phases_rva == RETAIL_RUN_PHASES_RVA
}

#[derive(Clone, Copy)]
struct ByteCheck {
    name: &'static str,
    rva: usize,
    expected: &'static [u8],
}

#[derive(Clone, Copy)]
struct CallSitePatch {
    name: &'static str,
    rva: usize,
    expected: [u8; 5],
}

/// Formats bytes as lowercase hex for mismatch diagnostics.
fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Verifies every expected byte signature at `base + rva` before any patch is
/// written. Fails closed with a descriptive error on the first mismatch.
///
/// # Safety
/// Every `[base + check.rva .. base + check.rva + check.expected.len()]` range
/// must point to readable mapped memory.
unsafe fn verify_byte_checks(base: usize, checks: &[ByteCheck]) -> Result<(), String> {
    for check in checks {
        // SAFETY: caller guarantees readable mapped memory for this image.
        let actual = unsafe { std::slice::from_raw_parts((base + check.rva) as *const u8, check.expected.len()) };
        if actual != check.expected {
            return Err(format!(
                "{} at title+{:#x} byte mismatch (expected {}, got {})",
                check.name,
                check.rva,
                hex_bytes(check.expected),
                hex_bytes(actual),
            ));
        }
    }
    Ok(())
}

/// Verifies every 5-byte `E8 rel32` call site at `base + rva` before any hook
/// in the group is installed.
///
/// # Safety
/// Every `[base + site.rva .. base + site.rva + 5]` range must point to
/// readable mapped memory.
unsafe fn verify_call_sites(base: usize, sites: &[CallSitePatch]) -> Result<(), String> {
    for site in sites {
        if site.expected[0] != 0xE8 {
            return Err(format!("{} at title+{:#x} is not a direct call (E8)", site.name, site.rva));
        }
        // SAFETY: caller guarantees readable mapped memory for this image.
        let actual = unsafe { std::slice::from_raw_parts((base + site.rva) as *const u8, 5) };
        if actual != site.expected {
            return Err(format!(
                "{} at title+{:#x} byte mismatch (expected {}, got {})",
                site.name,
                site.rva,
                hex_bytes(&site.expected),
                hex_bytes(actual),
            ));
        }
    }
    Ok(())
}

// Retail 1.0.2.1 byte-verified call sites and target prologues.
const SITE_LOCK: CallSitePatch = CallSitePatch { name: "lpt_lock_and_wake", rva: 0x43C_3B41, expected: [0xE8, 0xFA, 0x7A, 0xAD, 0x00] };
const SITE_WAKE: CallSitePatch = CallSitePatch { name: "lpt_defer_wake", rva: 0x43C_407A, expected: [0xE8, 0xB1, 0x18, 0xC4, 0xFB] };
const SITE_POP_LOCK: CallSitePatch = CallSitePatch { name: "lpt_worker_lock_and_pick", rva: 0x43C_42AC, expected: [0xE8, 0x8F, 0x73, 0xAD, 0x00] };
const SITE_EXEC: CallSitePatch = CallSitePatch { name: "lpt_exec_task", rva: 0x43C_430F, expected: [0xE8, 0x5C, 0x00, 0x00, 0x00] };

const FREE_PHASE_RVA: usize = 0x04EA_5B20;
const FREE_PHASE_ENTRY: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20];
const FREE_PHASE_CHECKS: [ByteCheck; 2] = [
    ByteCheck { name: "free_phase entry", rva: FREE_PHASE_RVA, expected: &FREE_PHASE_ENTRY },
    // `mov qword ptr [rax + 0x10e8], 0` replicated in `safe_free_phase`.
    ByteCheck {
        name: "free_phase tls clear",
        rva: 0x04EA_5B43,
        expected: &[0x48, 0xC7, 0x80, 0xE8, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    },
];

const SITE_LIGHT_3F: CallSitePatch = CallSitePatch { name: "light_at_3f", rva: 0x015B_4B71, expected: [0xE8, 0xDA, 0x4E, 0xDB, 0xFE] };
const SITE_LIGHT_5120: CallSitePatch = CallSitePatch { name: "light_at_5120", rva: 0x015B_5120, expected: [0xE8, 0x4B, 0x7A, 0xB1, 0x03] };
const SITE_LIGHT_47: CallSitePatch = CallSitePatch { name: "light_at_47", rva: 0x015B_58AE, expected: [0xE8, 0x9D, 0x41, 0xDB, 0xFE] };
const SITE_LIGHT_48: CallSitePatch = CallSitePatch { name: "light_at_48", rva: 0x015B_5C14, expected: [0xE8, 0x37, 0x3E, 0xDB, 0xFE] };
const SITE_LIGHT_49: CallSitePatch = CallSitePatch { name: "light_at_49", rva: 0x015B_5C66, expected: [0xE8, 0xE5, 0x3D, 0xDB, 0xFE] };
const SITE_LIGHT_49B: CallSitePatch = CallSitePatch { name: "light_at_49b", rva: 0x015B_6207, expected: [0xE8, 0x04, 0x23, 0xCE, 0x01] };
const SITE_LIGHT_63B4: CallSitePatch = CallSitePatch { name: "light_at_63b4", rva: 0x015B_63B4, expected: [0xE8, 0x27, 0xBF, 0xD1, 0x03] };
const SITE_LIGHT_4E: CallSitePatch = CallSitePatch { name: "light_at_4e", rva: 0x015B_644A, expected: [0xE8, 0x01, 0x36, 0xDB, 0xFE] };

const LIGHT_2WAY_TARGET_CHECKS: [ByteCheck; 2] = [
    ByteCheck { name: "lighting body", rva: 0x015B_4AB0, expected: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54] },
    ByteCheck { name: "lighting epilog", rva: 0x015B_6D84, expected: &[0xE8, 0xF7, 0x65, 0xA7, 0x00, 0xE8, 0xD2, 0xD3, 0xA4, 0x03] },
];
/// `0x15b5c3c`: `mov eax, [rip + 0x5852eea]` (strict), then the title's TLS
/// array load at `0x15b5c42`, which `larp_loader::tls` rewrites when the
/// image's TLS index is not 0.
const LIGHT_49_TARGET_CHECK: TlsLoadCheck =
    TlsLoadCheck { name: "lighting 0x49 target", rva: 0x015B_5C3C, prefix: &[0x8B, 0x05, 0xEA, 0x2E, 0x85, 0x05] };

/// A strict byte prefix followed by one 9-byte `mov r64, gs:[0x58]`.
#[derive(Clone, Copy)]
struct TlsLoadCheck {
    name: &'static str,
    rva: usize,
    prefix: &'static [u8],
}

/// Length of `mov rcx, gs:[0x58]` (`65 48 8B 0C 25 58 00 00 00`).
const TLS_LOAD_LEN: usize = 9;
/// Exact retail `mov rcx, gs:[0x58]` at `0x15b5c42`.
const TLS_RCX_LOAD: [u8; TLS_LOAD_LEN] = [0x65, 0x48, 0x8B, 0x0C, 0x25, 0x58, 0x00, 0x00, 0x00];
/// What `larp_loader::tls::patch` leaves after its `call thunks[1]` (`nop4`).
const TLS_LOAD_RELOCATED_TAIL: [u8; 4] = [0x0F, 0x1F, 0x40, 0x00];
/// `lea rcx, [rcx + disp32]` emitted by `larp_loader::tls::thunks` for `rcx` (`reg = 1`).
const TLS_RCX_THUNK_LEA: [u8; 3] = [0x48, 0x8D, 0x89];
/// Exact length of the `rcx` thunk: `mov rcx, gs:[0x58]` (9) + `lea rcx, [rcx + disp32]` (7) + `ret` (1).
const TLS_RCX_THUNK_LEN: usize = 17;

/// True when `[addr .. addr + len]` lies inside one committed, readable page range.
#[cfg(windows)]
fn is_readable_range(addr: usize, len: usize) -> bool {
    const MEM_COMMIT: u32 = 0x1000;
    const PAGE_NOACCESS: u32 = 0x01;
    const PAGE_GUARD: u32 = 0x100;
    const PAGE_READ_MASK: u32 = 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80;
    let Some(end) = addr.checked_add(len) else {
        return false;
    };
    let mut mbi = core::mem::MaybeUninit::<MemoryBasicInformation>::zeroed();
    // SAFETY: `VirtualQuery` probes process address-space metadata without dereferencing `addr`.
    let got = unsafe {
        VirtualQuery(
            addr as *const core::ffi::c_void,
            mbi.as_mut_ptr(),
            core::mem::size_of::<MemoryBasicInformation>(),
        )
    };
    if got < core::mem::size_of::<MemoryBasicInformation>() {
        return false;
    }
    // SAFETY: `VirtualQuery` initialized `mbi` when returning `>= size_of`.
    let mbi = unsafe { mbi.assume_init() };
    let Some(region_end) = mbi.base_address.checked_add(mbi.region_size) else {
        return false;
    };
    mbi.state == MEM_COMMIT
        && (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0
        && (mbi.protect & PAGE_READ_MASK) != 0
        && addr >= mbi.base_address
        && end <= region_end
}

#[cfg(not(windows))]
fn is_readable_range(_addr: usize, _len: usize) -> bool {
    false
}

/// True when `bytes` is the exact `rcx` thunk generated by `larp_loader::tls::thunks`:
/// `mov rcx, gs:[0x58]; lea rcx, [rcx + index*8]; ret` (`index >= 1`).
fn is_tls_rcx_thunk(bytes: &[u8]) -> bool {
    let Ok(bytes) = <&[u8; TLS_RCX_THUNK_LEN]>::try_from(bytes) else {
        return false;
    };
    let disp = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    bytes[..TLS_LOAD_LEN] == TLS_RCX_LOAD
        && bytes[TLS_LOAD_LEN..TLS_LOAD_LEN + 3] == TLS_RCX_THUNK_LEA
        && disp != 0
        && disp % 8 == 0
        && bytes[16] == 0xC3
}

/// True for the exact retail `mov rcx, gs:[0x58]` or for `larp_loader::tls::patch`'s
/// `call thunks[rcx]; nop4` pointing to a validated `rcx` TLS thunk.
fn is_tls_rcx_load_at(load_addr: usize, bytes: &[u8]) -> bool {
    let Ok(bytes) = <&[u8; TLS_LOAD_LEN]>::try_from(bytes) else {
        return false;
    };
    if *bytes == TLS_RCX_LOAD {
        return true;
    }
    if bytes[0] != 0xE8 || bytes[5..] != TLS_LOAD_RELOCATED_TAIL {
        return false;
    }
    let rel = i32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
    if rel == 0 {
        return false;
    }
    let Some(next_ip) = load_addr.checked_add(5) else {
        return false;
    };
    let target = next_ip.wrapping_add(rel as isize as usize);
    if !is_readable_range(target, TLS_RCX_THUNK_LEN) {
        return false;
    }
    // SAFETY: `is_readable_range` confirmed `[target .. target + TLS_RCX_THUNK_LEN]` is committed and readable.
    let thunk = unsafe { std::slice::from_raw_parts(target as *const u8, TLS_RCX_THUNK_LEN) };
    is_tls_rcx_thunk(thunk)
}

/// Verifies `check.prefix` byte for byte and the `rcx` TLS array load after it in
/// either of its two forms (see [`is_tls_rcx_load_at`]).
///
/// # Safety
/// `[base + check.rva .. + prefix.len() + 9]` must be readable mapped memory.
unsafe fn verify_tls_load_check(base: usize, check: &TlsLoadCheck) -> Result<(), String> {
    let len = check.prefix.len() + TLS_LOAD_LEN;
    let site_addr = base + check.rva;
    // SAFETY: caller guarantees readable mapped memory for this image.
    let actual = unsafe { std::slice::from_raw_parts(site_addr as *const u8, len) };
    let (prefix, load) = actual.split_at(check.prefix.len());
    if prefix != check.prefix || !is_tls_rcx_load_at(site_addr + check.prefix.len(), load) {
        return Err(format!(
            "{} at title+{:#x} byte mismatch (expected {} + mov rcx, gs:[0x58] or validated TLS thunk call, got {})",
            check.name,
            check.rva,
            hex_bytes(check.prefix),
            hex_bytes(actual),
        ));
    }
    Ok(())
}
const LIGHT_3WAY_TARGET_CHECKS: [ByteCheck; 1] = [
    ByteCheck { name: "lighting 0x63ab target", rva: 0x015B_63AB, expected: &[0x49, 0x8B, 0x4D, 0x00, 0xBA, 0x01, 0x00, 0x00, 0x00] },
];
/// `0x15b4dd8`: `mov rax, [rip + 0x7a27791]` (`0x08fd_c570`), `cmp qword ptr [rax + 0x248], 0`,
/// `setne dil`, `cmp dword ptr [rax + 0x8], 0`, `setne sil` -- replicated for Part A2 in `on_light_at_3f`.
const LIGHT_4WAY_TARGET_CHECKS: [ByteCheck; 1] = [
    ByteCheck {
        name: "lighting dil load",
        rva: 0x015B_4DD8,
        expected: &[
            0x48, 0x8B, 0x05, 0x91, 0x77, 0xA2, 0x07,
            0x48, 0x83, 0xB8, 0x48, 0x02, 0x00, 0x00, 0x00,
            0x40, 0x0F, 0x95, 0xC7,
            0x83, 0x78, 0x08, 0x00,
            0x40, 0x0F, 0x95, 0xC6,
        ],
    },
];

const SITE_P11_58: CallSitePatch = CallSitePatch { name: "p11_at_58", rva: 0x0125_8B62, expected: [0xE8, 0xE9, 0x0E, 0x11, 0xFF] };
const SITE_P11_6D: CallSitePatch = CallSitePatch { name: "p11_at_6d", rva: 0x0125_90BA, expected: [0xE8, 0x91, 0x09, 0x11, 0xFF] };
const P11_TARGET_CHECKS: [ByteCheck; 4] = [
    ByteCheck { name: "p11 body", rva: 0x0125_8AE0, expected: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57] },
    ByteCheck { name: "p11 0x6d target", rva: 0x0125_90B2, expected: &[0x49, 0x8B, 0x0F, 0xBA, 0x6D, 0x00, 0x00, 0x00] },
    ByteCheck { name: "p11 epilog", rva: 0x0125_9375, expected: &[0x48, 0x89, 0xF1, 0xBA, 0xCA, 0x33, 0x36, 0x2F] },
    // `EndRenderTargets` (`0x4addf0`): clears `byte [rcx + 0x1237c]` from 1 to 0, replicated in `on_p11_at_6d`.
    ByteCheck {
        name: "p11 end_rt",
        rva: 0x004A_DDF0,
        expected: &[0x80, 0xB9, 0x7C, 0x23, 0x01, 0x00, 0x01, 0x75, 0x07, 0xC6, 0x81, 0x7C, 0x23, 0x01, 0x00, 0x00, 0xC3],
    },
];

/// Subrender worker-queue scheduling mode (`LARP_SUBRENDER_LPT`):
/// - `Off`: passthrough FIFO (baseline).
/// - `TopN(n)`: hoist the `n` heaviest ready phases to the front of the
///   parallel batch while keeping remaining tasks in original FIFO order.
/// - `Dynamic`: hoist ready phases with live EMA >= 1.2 ms descending by EMA
///   duration (capped to keep >= 2 FIFO workers), keeping tiny tasks in FIFO
///   order so GPU submission stays fed.
/// - `All`: full dynamic LPT (same heavy-threshold hoist under the worker room
///   cap).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LptMode {
    Off,
    TopN(usize),
    Dynamic,
    All,
}

fn parse_lpt_mode(val: Option<&str>) -> LptMode {
    let Some(val) = val else {
        return LptMode::Dynamic;
    };
    let s = val.trim().to_ascii_lowercase();
    match s.as_str() {
        "0" | "off" | "false" | "no" => LptMode::Off,
        "all" | "full" => LptMode::All,
        "dyn" | "dynamic" | "auto" => LptMode::Dynamic,
        "top6" => LptMode::TopN(6),
        "1" | "on" | "true" | "top4" => LptMode::TopN(4),
        _ => match s.parse::<usize>() {
            Ok(0) => LptMode::Off,
            Ok(n) => LptMode::TopN(n.min(32)),
            Err(_) => LptMode::Dynamic,
        },
    }
}

fn lpt_mode() -> LptMode {
    static MODE: OnceLock<LptMode> = OnceLock::new();
    *MODE.get_or_init(|| parse_lpt_mode(std::env::var("LARP_SUBRENDER_LPT").ok().as_deref()))
}

/// Parses `LARP_LPT_HOIST_DEP`:
/// - `"0"` / `"off"` -> never hoist `dep_sem != 0` phases
/// - `"cap5"` / `"cap6"` (default) / `"cap7"` -> hoist ready `dep_sem != 0`
///   phases up to the hoist cap (further bounded by `workers - 2` so at least
///   2 workers always drain strict FIFO)
/// - `"ready"` -> hoist all ready (`sem_val < 0`) `dep_sem != 0` phases up to
///   the worker room bound
fn parse_hoist_dep_mode(val: Option<&str>) -> (bool, usize, &'static str) {
    let s = val.unwrap_or("cap6").trim().to_ascii_lowercase();
    match s.as_str() {
        "0" | "off" | "false" | "no" => (false, 128, "off"),
        "cap5" => (true, 5, "cap5"),
        "cap7" => (true, 7, "cap7"),
        "ready" => (true, 128, "ready"),
        _ => (true, 6, "cap6"),
    }
}

/// `LARP_LPT_HOIST_DEP` as parsed once, shared by the wave reorder
/// (`lpt_lock_and_wake`) and the dynamic worker pop (`lpt_worker_lock_and_pick`).
fn hoist_dep_cfg() -> (bool, usize, &'static str) {
    static DEP_CFG: OnceLock<(bool, usize, &'static str)> = OnceLock::new();
    *DEP_CFG.get_or_init(|| parse_hoist_dep_mode(std::env::var("LARP_LPT_HOIST_DEP").ok().as_deref()))
}

/// Whether a ready phase may be moved ahead of FIFO order: a phase with a
/// dependency semaphore only when dependency hoisting is allowed.
#[inline]
fn dep_hoistable(ready: bool, has_dep_sem: bool, allow_dep: bool) -> bool {
    ready && (!has_dep_sem || allow_dep)
}

static LPT_BASE: AtomicUsize = AtomicUsize::new(0);
static LPT_PENDING_LEN: AtomicUsize = AtomicUsize::new(0);
static LPT_PENDING_EVENTS: [AtomicUsize; 16] = [const { AtomicUsize::new(0) }; 16];

/// Lock-free EMA duration table (microseconds) for dynamic full-wave LPT.
/// Slots `0..499` = mixed `(pid, fn_rva)` (or `pid & 0x7F` when `LARP_LPT_DYNAMIC_POP=0`);
/// `500..506` = split sub-phases.
const EMA_LIGHT_A: usize = 500;
const EMA_LIGHT_A2: usize = 501;
const EMA_LIGHT_B: usize = 502;
const EMA_LIGHT_C: usize = 503;
const EMA_P11_A: usize = 504;
const EMA_P11_B: usize = 505;
const LPT_HEAVY_US: u32 = 1_200;
const LPT_EMA_CLAMP_US: u32 = 50_000;
static LPT_EMA_US: [AtomicU32; 512] = [const { AtomicU32::new(0) }; 512];

static LPT_WAVE_POPS: AtomicU32 = AtomicU32::new(0);
static ACTIVE_DYN_HOISTED: AtomicU32 = AtomicU32::new(0);
static DYN_HOIST_COUNT: AtomicU64 = AtomicU64::new(0);
static DYN_UNREADY_SKIP: AtomicU64 = AtomicU64::new(0);

static INITIAL_HOISTS: AtomicU32 = AtomicU32::new(0);
static WAVE_WORKERS: AtomicU32 = AtomicU32::new(8);
static LPT_THREADS: AtomicU32 = AtomicU32::new(BUILT as u32);
static CREDIT_HOOKS_READY: AtomicBool = AtomicBool::new(false);
static WEIGHT_REVISION: AtomicU64 = AtomicU64::new(0);
static SEGMENT_BOUND: AtomicU64 = AtomicU64::new(0);
const EMA_WRITE_DONE: u64 = 1 << 16;

fn fast_pop_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    CREDIT_HOOKS_READY.load(Ordering::Relaxed)
        && *ENABLED.get_or_init(|| std::env::var("LARP_SUBRENDER_FAST_POP").as_deref() == Ok("1"))
}

fn a2_first_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("LARP_SUBRENDER_A2_FIRST").as_deref() == Ok("1"))
}

fn order_lighting_producer(tasks: &mut [usize], a2: usize, b: usize) {
    let a2_at = tasks.iter().position(|&task| task == a2);
    let b_at = tasks.iter().position(|&task| task == b);
    if let (Some(a2_at), Some(b_at)) = (a2_at, b_at)
        && b_at < a2_at
    {
        tasks.swap(b_at, a2_at);
    }
}

fn hoist_room(workers: u32, active: u32) -> usize {
    workers.saturating_sub(2).saturating_sub(active) as usize
}

fn wave_workers(pending: usize, threads: u32) -> u32 {
    pending.min(threads as usize).min(8) as u32
}

fn begin_wave_credits(
    active: &AtomicU32,
    initial: &AtomicU32,
    wave_workers_slot: &AtomicU32,
    previous_pops: u32,
    workers: u32,
    credit_tracking: bool,
) -> (usize, usize) {
    wave_workers_slot.store(workers, Ordering::Relaxed);
    if !credit_tracking {
        initial.store(0, Ordering::Relaxed);
        active.store(0, Ordering::Release);
        return (0, 0);
    }
    let carried = initial.load(Ordering::Relaxed).saturating_sub(previous_pops);
    initial.store(carried, Ordering::Relaxed);
    (hoist_room(workers, active.load(Ordering::Acquire)), carried as usize)
}

fn initial_hoist_limit(mode: LptMode, cap_hoist: usize, room: usize) -> usize {
    match mode {
        LptMode::Off => 0,
        LptMode::TopN(n) => n.min(room),
        LptMode::Dynamic | LptMode::All => cap_hoist.min(room),
    }
}

fn grant_initial_credits(active: &AtomicU32, initial: &AtomicU32, hoisted: u32, credit_tracking: bool) {
    if credit_tracking && hoisted > 0 {
        initial.fetch_add(hoisted, Ordering::Relaxed);
        active.fetch_add(hoisted, Ordering::AcqRel);
    }
}

fn release_credit(active: &AtomicU32) {
    let mut current = active.load(Ordering::Acquire);
    while current > 0 {
        match active.compare_exchange_weak(current, current - 1, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => break,
            Err(next) => current = next,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PopCredit {
    InheritInitial,
    Fifo,
    MayHoist,
}

fn pop_credit(pop_idx: u32, initial: u32, workers: u32, active: u32, count: usize) -> PopCredit {
    if pop_idx < initial {
        PopCredit::InheritInitial
    } else if count <= 1 || count > 120 || pop_idx < workers || hoist_room(workers, active) == 0 {
        PopCredit::Fifo
    } else {
        PopCredit::MayHoist
    }
}

fn segment_prefix_bound(cached: u64, wave: u64, head: usize) -> Option<u32> {
    if cached == 0 || cached >> 30 != wave {
        return None;
    }
    let start = (cached >> 23) as usize & 127;
    let end = (cached >> 16) as usize & 127;
    let distance = |slot: usize| slot.wrapping_sub(start) & 127;
    (distance(head) < distance(end)).then_some((cached & 0xffff) as u32)
}

/// Orders a wave slice of `(task_ptr, weight_us, fifo_index)` into `out`
/// according to `mode` and hoist `limit`, returning the number of hoisted tasks
/// placed ahead of the FIFO remainder.
///
/// Unready/dependent phases must be passed with `weight_us == 0` so they are
/// never hoisted ahead of their producers. Equal weights always break ties by
/// original FIFO index.
fn lpt_schedule_wave(tasks: &[(usize, u32, u8)], mode: LptMode, limit: usize, out: &mut [usize]) -> usize {
    let count = tasks.len();
    debug_assert!(count <= 128 && out.len() >= count);
    match mode {
        LptMode::Off => {
            for j in 0..count {
                out[j] = tasks[j].0;
            }
            0
        }
        LptMode::Dynamic | LptMode::All => {
            let mut heavy: [(usize, u32, u8); 128] = [(0, 0, 0); 128];
            let mut heavy_n = 0usize;
            for j in 0..count {
                if tasks[j].1 >= LPT_HEAVY_US {
                    heavy[heavy_n] = tasks[j];
                    heavy_n += 1;
                }
            }
            heavy[..heavy_n].sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
            let take_n = heavy_n.min(limit);
            let mut chosen = [false; 128];
            let mut out_len = 0usize;
            for j in 0..take_n {
                chosen[heavy[j].2 as usize] = true;
                out[out_len] = heavy[j].0;
                out_len += 1;
            }
            for j in 0..count {
                if !chosen[j] {
                    out[out_len] = tasks[j].0;
                    out_len += 1;
                }
            }
            take_n
        }
        LptMode::TopN(_) => {
            let mut chosen = [false; 128];
            let mut out_len = 0usize;
            for _ in 0..limit.min(count) {
                let mut best_j: Option<usize> = None;
                let mut best_w = 0u32;
                for j in 0..count {
                    if !chosen[j] && tasks[j].1 > best_w {
                        best_w = tasks[j].1;
                        best_j = Some(j);
                    }
                }
                let Some(bj) = best_j else { break };
                chosen[bj] = true;
                out[out_len] = tasks[bj].0;
                out_len += 1;
            }
            let initial = out_len;
            for j in 0..count {
                if !chosen[j] {
                    out[out_len] = tasks[j].0;
                    out_len += 1;
                }
            }
            initial
        }
    }
}

thread_local! {
    static TLS_DYN_HOISTED: Cell<bool> = const { Cell::new(false) };
    static TLS_B_BLOCKED_US: Cell<u64> = const { Cell::new(0) };
    static TLS_C_BLOCKED_US: Cell<u64> = const { Cell::new(0) };
}

fn lpt_dynamic_pop_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !matches!(
            std::env::var("LARP_LPT_DYNAMIC_POP").ok().as_deref().map(str::trim),
            Some("0" | "false" | "off" | "no")
        );
        tracing::info!("perf: dynamic ready-aware subrender pop + collision-free EMA (LARP_LPT_DYNAMIC_POP) on={on}");
        on
    })
}

/// Computes the next 7/8-smoothed EMA duration (microseconds), clamped to 50 ms.
/// Cold start (`old == 0`) seeds directly with the clamped sample.
#[inline]
fn ema_blend(old: u32, dt_us: u32) -> u32 {
    let clamped = dt_us.min(LPT_EMA_CLAMP_US);
    if old == 0 {
        clamped
    } else {
        ((old as u64 * 7 + clamped as u64) >> 3) as u32
    }
}

#[inline]
fn lpt_ema_update(slot: usize, dt_us: u32) {
    let cell = &LPT_EMA_US[slot & 0x1FF];
    let old = cell.load(Ordering::Relaxed);
    let next = ema_blend(old, dt_us);
    let fast = fast_pop_enabled();
    if fast {
        WEIGHT_REVISION.fetch_add(1, Ordering::AcqRel);
    }
    cell.store(next, Ordering::Relaxed);
    if fast {
        WEIGHT_REVISION.fetch_add(EMA_WRITE_DONE - 1, Ordering::Release);
    }
}

#[inline]
fn lpt_ema_slot(phase: usize, base: usize, fn_ptr: usize, pid: u32) -> usize {
    if phase == PART_A2_PHASE.addr() {
        EMA_LIGHT_A2
    } else if phase == PART_B_PHASE.addr() {
        EMA_LIGHT_B
    } else if phase == PART_C_PHASE.addr() {
        EMA_LIGHT_C
    } else if phase == P11_B_PHASE.addr() {
        EMA_P11_B
    } else if is_split_source(&LIGHT_SRC_PHASE, phase) {
        EMA_LIGHT_A
    } else if is_split_source(&P11_SRC_PHASE, phase) {
        EMA_P11_A
    } else {
        let fn_rva = fn_ptr.wrapping_sub(base);
        if lpt_dynamic_pop_enabled() {
            let h = ((pid as usize).wrapping_mul(0x9E37_79B9) ^ (fn_rva >> 4).wrapping_mul(0x85EB_CA6B)) >> 4;
            h % 499
        } else {
            (pid as usize) & 0x7F
        }
    }
}

/// Empirical open-world CPU weights (units of ~0.1 ms, used as frame-0 seed
/// before live EMA populates) for ready parallel phases.
#[inline]
fn lpt_phase_weight(pid: u32, fn_rva: usize) -> u16 {
    match fn_rva {
        0x015b_4aa0 => 230, // pid=1  lighting
        0x0125_8ad0 => 100, // pid=11 scene/water/SSR (~9.96 ms unsplit)
        0x00f0_8d20 => 95,  // pid=76 (~9.48 ms)
        0x0111_c540 => match pid {
            25 => 92, // pid=25 (~9.17 ms)
            24 => 62, // pid=24 (~6.19 ms)
            _ => 37,  // pid=23 (~3.66 ms)
        },
        0x0093_cd10 => 79,  // pid=78 (~7.90 ms)
        0x00dc_0120 => 59,  // pid=69 (~5.93 ms)
        0x00fd_2d80 => 57,  // pid=67 (~5.73 ms)
        0x0047_df60 => if pid == 84 { 55 } else { 25 },
        0x004a_db60 => 41,  // pid=15 postfx (~4.13 ms)
        0x0135_3d40 => 36,  // pid=65 (~3.62 ms)
        0x00d3_ac60 => 34,  // pid=36 (~3.43 ms)
        0x00c0_2530 => 30,  // pid=58
        0x0130_4dd0 => 28,  // pid=14
        0x011c_e190 => 25,  // pid=74
        0x0107_cbb0 => 24,  // pid=18
        0x0115_44b0 => 22,  // pid=13
        0x0122_d9c0 => 20,  // pid=42
        0x00d0_1b10 => 19,  // pid=81
        0x0065_7280 => 14,  // pid=21 paraboloid shadows
        _ => 0,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PhaseSeedKind {
    /// The exact `phase=1` instance split this frame (Part A / A1).
    LightA,
    LightA2,
    LightB,
    LightC,
    /// The exact `phase=11` instance split this frame (P11 Part A).
    P11A,
    P11B,
    Normal,
}

/// Resolves a phase's scheduling weight in microseconds: prefers live EMA when
/// non-zero, otherwise falls back to cold-start empirical seed weights.
#[inline]
fn lpt_resolve_weight(
    ema: u32,
    kind: PhaseSeedKind,
    split_3way: bool,
    split_4way: bool,
    p11_split: bool,
    pid: u32,
    fn_rva: usize,
) -> u32 {
    if ema > 0 {
        return ema;
    }
    match kind {
        PhaseSeedKind::LightA if split_4way => 5_000,
        PhaseSeedKind::LightA if split_3way => 11_000,
        PhaseSeedKind::LightA2 => 6_000,
        PhaseSeedKind::LightB => if split_3way { 7_500 } else { 22_500 },
        PhaseSeedKind::LightC => 5_500,
        PhaseSeedKind::P11A if p11_split => 4_800,
        PhaseSeedKind::P11B => 5_200,
        // A duplicate instance of a split phase's function is weighed unsplit.
        PhaseSeedKind::LightA | PhaseSeedKind::P11A | PhaseSeedKind::Normal => {
            u32::from(lpt_phase_weight(pid, fn_rva)) * 100
        }
    }
}

#[inline]
fn phase_seed_kind(phase: usize) -> PhaseSeedKind {
    if phase == PART_A2_PHASE.addr() {
        PhaseSeedKind::LightA2
    } else if phase == PART_B_PHASE.addr() {
        PhaseSeedKind::LightB
    } else if phase == PART_C_PHASE.addr() {
        PhaseSeedKind::LightC
    } else if phase == P11_B_PHASE.addr() {
        PhaseSeedKind::P11B
    } else if is_split_source(&LIGHT_SRC_PHASE, phase) {
        PhaseSeedKind::LightA
    } else if is_split_source(&P11_SRC_PHASE, phase) {
        PhaseSeedKind::P11A
    } else {
        PhaseSeedKind::Normal
    }
}

#[inline]
fn lpt_flush_pending_wakes() {
    let n = LPT_PENDING_LEN.swap(0, Ordering::AcqRel);
    if n == 0 {
        return;
    }
    let base = LPT_BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    // SAFETY: `base + 0x5930` is the title's `SetEvent` wrapper; only written
    // and flushed on the Render thread inside `run_phases`.
    unsafe {
        let set_event: extern "system" fn(usize) -> usize = std::mem::transmute(base + 0x5930);
        for slot in &LPT_PENDING_EVENTS[..n.min(16)] {
            let ev = slot.swap(0, Ordering::Relaxed);
            if ev != 0 {
                set_event(ev);
            }
        }
    }
}

/// Replaces `0x43c407a: call 0x5930` (`SetEvent(worker[i].start_event)` on the
/// first parallel task of a batch). Defers worker wakeups until all parallel
/// tasks of the batch have been pushed into the ring queue.
extern "system" fn lpt_defer_wake(event: usize) -> usize {
    let base = LPT_BASE.load(Ordering::Relaxed);
    if lpt_mode() == LptMode::Off || base == 0 {
        // SAFETY: `base + 0x5930` is the title's `SetEvent` wrapper.
        let set_event: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + 0x5930) };
        return set_event(event);
    }
    let idx = LPT_PENDING_LEN.load(Ordering::Relaxed);
    if idx < 16 {
        LPT_PENDING_EVENTS[idx].store(event, Ordering::Relaxed);
        LPT_PENDING_LEN.store(idx + 1, Ordering::Release);
        1
    } else {
        // SAFETY: `base + 0x5930` is the title's `SetEvent` wrapper.
        let set_event: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + 0x5930) };
        set_event(event)
    }
}

/// Replaces `0x43c3b41: call 0x4e9b640` (`lock(queue_mutex)` at the start of
/// the NULL-sentinel flush loop). While holding the queue mutex (before any
/// worker has popped a task), reorders the queued parallel batch in-place
/// (without changing the GPU submission array order) and wakes the deferred
/// worker `start_event`s.
extern "system" fn lpt_lock_and_wake(mutex: usize) -> usize {
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: `base + 0x4e9b640` is the queue mutex lock function.
    let lock_fn: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + 0x4E9_B640) };
    let res = lock_fn(mutex);

    let pending = LPT_PENDING_LEN.load(Ordering::Acquire);
    if pending == 0 || base == 0 {
        return res;
    }
    let previous_pops = LPT_WAVE_POPS.swap(0, Ordering::AcqRel);
    let credit_tracking = CREDIT_HOOKS_READY.load(Ordering::Relaxed);
    let fast = fast_pop_enabled() && lpt_dynamic_pop_enabled();
    let workers = wave_workers(pending, LPT_THREADS.load(Ordering::Relaxed));
    let (room, carried) = begin_wave_credits(
        &ACTIVE_DYN_HOISTED,
        &INITIAL_HOISTS,
        &WAVE_WORKERS,
        previous_pops,
        workers,
        credit_tracking,
    );
    if fast {
        SEGMENT_BOUND.store(0, Ordering::Relaxed);
    }

    let sync_active = lighting_3way_sync() != ThreeWaySync::None;
    let mode = lpt_mode();
    if mode != LptMode::Off && (room > 0 || a2_first_enabled() || sync_active) {
        // SAFETY: we exclusively hold `queue_mutex` and workers have not yet been woken.
        unsafe {
            let ring = (base + 0x9C3_BA30) as *mut usize;
            let write_idx = ((base + 0x9C3_BE48) as *const u32).read_volatile() as usize;
            let read_idx = ((base + 0x9C3_BE4C) as *const u32).read_volatile() as usize;
            let count = ((base + 0x9C3_BE50) as *const u32).read_volatile() as usize;

            if count > 1 && count <= 120 && (read_idx + count) % 128 == write_idx % 128 {
                let bounded = (0..count).take_while(|&j| ring.add((read_idx + 1 + j) & 127).read() != 0).count();
                let pinned = carried.min(bounded);
                let read_idx = read_idx + pinned;
                let count = bounded - pinned;
                let mut tasks: [(usize, u32, u8); 128] = [(0, 0, 0); 128];
                let use_ema = matches!(mode, LptMode::Dynamic | LptMode::All);
                let (allow_dep, cap_hoist, dep_mode_name) = hoist_dep_cfg();
                let limit = initial_hoist_limit(mode, cap_hoist, room);
                let split_3way = SPLIT_3WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire);
                let split_4way = SPLIT_4WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire);
                let p11_split = P11_SPLIT_ACTIVE_THIS_FRAME.load(Ordering::Acquire);
                let mut dep_total = 0u32;
                let mut dep_ready = 0u32;
                let mut dep_neg = 0u32;
                let mut dep_zero = 0u32;
                let mut dep_pos = 0u32;
                for j in 0..count {
                    let ptr = ring.add((read_idx + 1 + j) % 128).read();
                    let weight: u32 = if ptr != 0 {
                        let phase = (ptr as *const usize).read();
                        if phase != 0 {
                            let dep_sem = (phase as *const usize).read();
                            let is_ready = if dep_sem == 0 {
                                true
                            } else {
                                dep_total += 1;
                                let sem_val = (*(dep_sem as *const AtomicI32)).load(Ordering::Acquire);
                                if sem_val < 0 {
                                    dep_neg += 1;
                                    dep_ready += 1;
                                    allow_dep
                                } else if sem_val == 0 {
                                    dep_zero += 1;
                                    false
                                } else {
                                    dep_pos += 1;
                                    false
                                }
                            };
                            if is_ready {
                                let fn_ptr = ((phase + 0x08) as *const usize).read();
                                let pid = ((phase + 0x1C) as *const u32).read();
                                if phase == P11_B_PHASE.addr() && !P11_READY_FAST.load(Ordering::Acquire) {
                                    0
                                } else {
                                    let ema = if use_ema {
                                        let slot = lpt_ema_slot(phase, base, fn_ptr, pid);
                                        LPT_EMA_US[slot].load(Ordering::Relaxed)
                                    } else {
                                        0
                                    };
                                    let fn_rva = fn_ptr.wrapping_sub(base);
                                    lpt_resolve_weight(
                                        ema,
                                        phase_seed_kind(phase),
                                        split_3way,
                                        split_4way,
                                        p11_split,
                                        pid,
                                        fn_rva,
                                    )
                                }
                            } else {
                                0
                            }
                        } else {
                            0
                        }
                    } else {
                        0
                    };
                    tasks[j] = (ptr, weight, j as u8);
                }
                static DEP_LOG_N: AtomicU64 = AtomicU64::new(0);
                if dep_total > 0 {
                    let n = DEP_LOG_N.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == 1 || n == 5 || n == 200 || n == 2000 {
                        tracing::info!(
                            "subrender LPT dep_sem stats (wave {n}): count={count} dep_total={dep_total} neg={dep_neg} zero={dep_zero} pos={dep_pos} ready={dep_ready} p11_split={p11_split} mode={dep_mode_name} dyn_hoists={} unready_skips={}",
                            DYN_HOIST_COUNT.load(Ordering::Relaxed),
                            DYN_UNREADY_SKIP.load(Ordering::Relaxed),
                        );
                    }
                }

                let mut out: [usize; 128] = [0; 128];
                let initial = lpt_schedule_wave(&tasks[..count], mode, limit, &mut out[..count]);

                if split_4way && (a2_first_enabled() || sync_active) {
                    let mut a2 = None;
                    let mut b = None;
                    let mut c = None;
                    for &(task, weight, _) in &tasks[..count] {
                        if weight == 0 {
                            continue;
                        }
                        let phase = (task as *const usize).read();
                        if phase == PART_A2_PHASE.addr() {
                            a2 = Some(task);
                        } else if phase == PART_B_PHASE.addr() {
                            b = Some(task);
                        } else if phase == PART_C_PHASE.addr() {
                            c = Some(task);
                        }
                    }
                    if let Some(a2) = a2 {
                        if a2_first_enabled()
                            && let Some(b) = b
                        {
                            order_lighting_producer(&mut out[..count], a2, b);
                        }
                        if sync_active
                            && let Some(c) = c
                        {
                            order_lighting_producer(&mut out[..count], a2, c);
                        }
                    }
                }
                grant_initial_credits(&ACTIVE_DYN_HOISTED, &INITIAL_HOISTS, initial as u32, credit_tracking);

                for j in 0..count {
                    ring.add((read_idx + 1 + j) % 128).write(out[j]);
                }
            }
        }
    }

    lpt_flush_pending_wakes();
    res
}

/// Computes the ready status, whether it may be hoisted (`LARP_LPT_HOIST_DEP`
/// honored: with `off` a phase with a dependency semaphore is never hoisted),
/// and the EMA/seed weight (microseconds) for a queued phase object.
///
/// # Safety
/// `phase` is 0 or a live `RagePhase` whose `dep_sem` is 0 or a live semaphore.
#[inline]
unsafe fn lpt_eval_phase(phase: usize, base: usize, use_ema: bool, weigh_blocked: bool, allow_dep: bool) -> (bool, bool, u32) {
    unsafe {
        if phase == 0 {
            return (true, true, 0);
        }
        let dep_sem = (phase as *const usize).read();
        let ready = (if dep_sem == 0 {
            true
        } else {
            (*(dep_sem as *const AtomicI32)).load(Ordering::Acquire) < 0
        }) && (phase != P11_B_PHASE.addr() || P11_READY_FAST.load(Ordering::Acquire));
        let hoistable = dep_hoistable(ready, dep_sem != 0, allow_dep);
        if !ready && !weigh_blocked {
            return (false, false, 0);
        }
        let fn_ptr = ((phase + 0x08) as *const usize).read();
        let pid = ((phase + 0x1C) as *const u32).read();
        let ema = if use_ema {
            let slot = lpt_ema_slot(phase, base, fn_ptr, pid);
            LPT_EMA_US[slot].load(Ordering::Relaxed)
        } else {
            0
        };
        let fn_rva = fn_ptr.wrapping_sub(base);
        let w = lpt_resolve_weight(
            ema,
            phase_seed_kind(phase),
            SPLIT_3WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire),
            SPLIT_4WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire),
            P11_SPLIT_ACTIVE_THIS_FRAME.load(Ordering::Acquire),
            pid,
            fn_rva,
        );
        (ready, hoistable, w)
    }
}

/// Replaces `0x43c42ac: call 0x4e9b640` (`lock(queue_mutex)` in the subrender worker pop loop).
/// While holding `queue_mutex`, if a heavy phase whose `dep_sem` was still unready at wave start
/// (e.g. RT BVH `phase=78`, `phase=67/69/76`, `phase=11`) has now become ready (`*dep_sem < 0`),
/// rotates it to the ring head so this worker pops it immediately instead of leaving it stranded
/// at the tail of FIFO. Keeps at least 2 workers draining strict FIFO (`hoist_room > 0`)
/// and never swaps across a NULL wave sentinel.
extern "system" fn lpt_worker_lock_and_pick(mutex: usize) -> usize {
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: `base + 0x4e9b640` is the queue mutex lock function.
    let lock_fn: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base + 0x4E9_B640) };
    let res = lock_fn(mutex);

    if base == 0 || lpt_mode() == LptMode::Off || !CREDIT_HOOKS_READY.load(Ordering::Relaxed) {
        return res;
    }

    // SAFETY: we exclusively hold `queue_mutex` right before `0x43c42b1` pops `ring[(read_idx + 1) % 128]`.
    unsafe {
        let count = ((base + 0x9C3_BE50) as *const u32).read_volatile() as usize;
        let fast = fast_pop_enabled();
        if count == 0 {
            return res;
        }
        let read_idx = ((base + 0x9C3_BE4C) as *const u32).read_volatile() as usize;
        let ring = (base + 0x9C3_BA30) as *mut usize;
        let slot0 = (read_idx + 1) & 127;
        let head_ptr = ring.add(slot0).read();
        if head_ptr == 0 {
            return res;
        }

        let pop_idx = LPT_WAVE_POPS.fetch_add(1, Ordering::Relaxed);
        match pop_credit(
            pop_idx,
            INITIAL_HOISTS.load(Ordering::Relaxed),
            WAVE_WORKERS.load(Ordering::Relaxed),
            ACTIVE_DYN_HOISTED.load(Ordering::Acquire),
            count,
        ) {
            PopCredit::InheritInitial => {
                TLS_DYN_HOISTED.with(|c| c.set(true));
                return res;
            }
            PopCredit::Fifo => return res,
            PopCredit::MayHoist if !lpt_dynamic_pop_enabled() => return res,
            PopCredit::MayHoist => {}
        }

        const DYN_HEAVY_US: u32 = 3_000;
        let use_ema = matches!(lpt_mode(), LptMode::Dynamic | LptMode::All);
        let (allow_dep, _, _) = hoist_dep_cfg();
        let head_phase = (head_ptr as *const usize).read();
        let revision = WEIGHT_REVISION.load(Ordering::Acquire);
        // The head runs next either way: its real readiness decides whether
        // it is skipped, not whether it could itself have been hoisted.
        let (head_ready, _, head_w) = lpt_eval_phase(head_phase, base, use_ema, fast, allow_dep);
        let is_4way = SPLIT_4WAY_ACTIVE_THIS_FRAME.load(Ordering::Acquire);
        let favor_a2_b = a2_first_enabled() && is_4way;
        let favor_a2_c = lighting_3way_sync() != ThreeWaySync::None && is_4way;
        let favor_a2 = favor_a2_b || favor_a2_c;
        let a2 = PART_A2_PHASE.addr();
        let b = PART_B_PHASE.addr();
        let c = PART_C_PHASE.addr();
        let is_a2_consumer = |phase: usize| (favor_a2_b && phase == b) || (favor_a2_c && phase == c);
        let write_idx = ((base + 0x9C3_BE48) as *const u32).read_volatile() as u64 & 127;
        let stamp = (revision / EMA_WRITE_DONE) << 7 | write_idx;
        let stable_bound = fast && revision.is_multiple_of(EMA_WRITE_DONE) && stamp < (1 << 34);
        if stable_bound
            && head_ready
            && !favor_a2
            && let Some(bound) = segment_prefix_bound(SEGMENT_BOUND.load(Ordering::Relaxed), stamp, slot0)
            && (bound < DYN_HEAVY_US || bound <= head_w)
            && revision == WEIGHT_REVISION.load(Ordering::Acquire)
        {
            return res;
        }

        let mut best_j = 0usize;
        let mut best_w = 0u32;
        let mut bound = 0u32;
        let mut segment_end = (slot0 + count) & 127;
        let (mut a2_pick, mut consumer_picks) = (None, (None, None));
        for j in 1..count {
            let ptr = ring.add((read_idx + 1 + j) & 127).read();
            if ptr == 0 {
                segment_end = (slot0 + j) & 127;
                break;
            }
            let phase = (ptr as *const usize).read();
            let (_, hoistable, w) = lpt_eval_phase(phase, base, use_ema, fast, allow_dep);
            bound = bound.max(w);
            if hoistable {
                if favor_a2 {
                    if phase == a2 {
                        a2_pick = Some((j, w));
                    }
                    if favor_a2_b && phase == b {
                        consumer_picks.0 = Some(j);
                    }
                    if favor_a2_c && phase == c {
                        consumer_picks.1 = Some(j);
                    }
                }
                if w > best_w {
                    best_w = w;
                    best_j = j;
                }
            }
        }
        if stable_bound
            && revision == WEIGHT_REVISION.load(Ordering::Acquire)
            && let Ok(bound) = u16::try_from(bound)
        {
            // A later pop must still be inside the same scanned segment.
            let packed = stamp << 30 | (slot0 as u64) << 23 | (segment_end as u64) << 16 | u64::from(bound);
            SEGMENT_BOUND.store(packed, Ordering::Relaxed);
        }

        let best_is_consumer = consumer_picks.0 == Some(best_j) || consumer_picks.1 == Some(best_j);
        let mut prioritize_producer = false;
        if let Some((a2_j, a2_w)) = a2_pick {
            prioritize_producer = head_ready && is_a2_consumer(head_phase);
            if prioritize_producer || best_is_consumer {
                best_j = a2_j;
                if prioritize_producer {
                    best_w = a2_w;
                }
            }
        } else if favor_a2 && head_ready && head_phase == a2 && best_is_consumer {
            return res;
        }
        let should_hoist = best_j > 0
            && (prioritize_producer || !head_ready || (best_w >= DYN_HEAVY_US && best_w > head_w));
        if should_hoist {
            let best_ptr = ring.add((read_idx + 1 + best_j) & 127).read();
            // Rotate ring[0..=best_j] right by 1 so all remaining tasks preserve exact FIFO order.
            for k in (1..=best_j).rev() {
                let src = (read_idx + 1 + k - 1) & 127;
                let dst = (read_idx + 1 + k) & 127;
                ring.add(dst).write(ring.add(src).read());
            }
            ring.add(slot0).write(best_ptr);
            ACTIVE_DYN_HOISTED.fetch_add(1, Ordering::AcqRel);
            TLS_DYN_HOISTED.with(|c| c.set(true));
            if !head_ready {
                DYN_UNREADY_SKIP.fetch_add(1, Ordering::Relaxed);
            } else {
                DYN_HOIST_COUNT.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    res
}

fn lighting_boost_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !matches!(
            std::env::var("LARP_LIGHTING_BOOST").ok().as_deref().map(str::trim),
            Some("0" | "false" | "off" | "no")
        )
    })
}

/// Switches for the lighting/P11 splits: an explicit on/off always wins.
/// Unset, they default on - except on NVIDIA hosts, where the unsynced
/// (`sync=None`) split stripes lit surfaces with flickering colour bands
/// on current drivers (#2676, #2704), interiors first. The sync race
/// itself is #2784's to fix; until it lands, NVIDIA keeps the split
/// available by opt-in (`=1`) and every other vendor keeps the benefit
/// of the split by default.
fn split_default(value: Option<&str>, nvidia: bool) -> bool {
    match value.map(str::trim) {
        Some("1" | "true" | "on" | "yes") => true,
        Some("0" | "false" | "off" | "no") => false,
        _ => !nvidia,
    }
}

fn lighting_split_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        split_default(
            std::env::var("LARP_LIGHTING_SPLIT").ok().as_deref(),
            larp_shader::emit::host_nvidia(),
        )
    })
}

fn lighting_split_3way_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        lighting_split_enabled()
            && !matches!(
                std::env::var("LARP_LIGHTING_SPLIT_3WAY").ok().as_deref().map(str::trim),
                Some("0" | "false" | "off" | "no")
            )
    })
}

fn lighting_split_4way_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        lighting_split_3way_enabled()
            && !matches!(
                std::env::var("LARP_LIGHTING_SPLIT_4WAY").ok().as_deref().map(str::trim),
                Some("0" | "false" | "off" | "no")
            )
    })
}

fn rt_phase_boost_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !matches!(
            std::env::var("LARP_RT_PHASE_BOOST").ok().as_deref().map(str::trim),
            Some("0" | "false" | "off" | "no")
        );
        tracing::info!("perf: critical-path priority boost for RT phase=78 (LARP_RT_PHASE_BOOST) on={on}");
        on
    })
}

fn p11_split_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        split_default(
            std::env::var("LARP_P11_SPLIT").ok().as_deref(),
            larp_shader::emit::host_nvidia(),
        )
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ThreeWaySync {
    None,
    Past46,
    Past47,
    Full,
}

fn parse_three_way_sync(val: Option<&str>) -> ThreeWaySync {
    match val.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("none" | "0" | "off") => ThreeWaySync::None,
        Some("past46" | "46") => ThreeWaySync::Past46,
        Some("past47" | "47") => ThreeWaySync::Past47,
        Some("full" | "all") => ThreeWaySync::Full,
        // Default to `Past46`: Part A2 before Marker 0x47 (`0x15b57e3` / `0x15b57f2`)
        // and Part C (`0x15b64ff`) share four deferred-lighting globals
        // (`0x0876_9dc0`, `0x0876_9dc4`, `0x08d4_22a0`, `0x08d4_22b0`). Waiting
        // for `PAST_46` closes that race while keeping Part C parallel with
        // Part A2 (`0x47..0x48`) and Part B (`0x49..0x4b`).
        _ => ThreeWaySync::Past46,
    }
}

fn lighting_3way_sync() -> ThreeWaySync {
    static MODE: OnceLock<ThreeWaySync> = OnceLock::new();
    *MODE.get_or_init(|| parse_three_way_sync(std::env::var("LARP_LIGHTING_3WAY_SYNC").ok().as_deref()))
}

fn lighting_prof_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        matches!(
            std::env::var("LARP_LIGHTING_PROF").ok().as_deref().map(str::trim),
            Some("1" | "true" | "on" | "yes")
        )
    })
}

// ============================================================================
// Parallel Split of Lighting Phase (`phase=1`, `0x15b4aa0`/`0x15b4ab0`) &
// Phase 11 (`phase=11`, `0x1258ad0`/`0x1258ae0`)
// ============================================================================
// Splits `0x15b4ab0` at exact RT-depth=0, crossing-branches=0 boundaries:
//   - Part A1 (`0x3e..0x15b511b`): depth copy + `UnlockRT`, jumps to Epilog.
//   - Part A2 (`0x15b5120..0x48`): binds per-thread `gctx` globals, signals
//     `PAST_46` at `0x47`, `PAST_47` at `0x48`, `PART_A_DONE` at `0x49`, then
//     jumps to Epilog (`0x15b6d84`).
//   - Part B (`0x49..0x4b`): injected right after Part A/A2 in `run_phases`'s
//     ring so RAGE 9 allocates adjacent GPU command lists in exact submission
//     order with native `rage_tex_track` cross-list barrier resolution. Waits
//     for `PAST_46` before `49b` (`0x15b6207`), signals `PART_B_DONE` at
//     `0x15b63b4`, and jumps to Epilog (or finishes `0x4e..0x53` in 2-way mode).
//   - Part C (`0x15b63ab..0x53`): runs `LockRT(1)` + `0x4e..0x53` + Epilog.

#[repr(C, align(64))]
struct RagePhase {
    dep_sem: usize,  // +0x00
    fn_ptr: usize,   // +0x08
    this_ptr: usize, // +0x10
    arg_u32: u32,    // +0x18
    phase_id: u32,   // +0x1C
    _pad: [u64; 4],  // +0x20..+0x40
}

#[repr(transparent)]
struct StaticPhase(UnsafeCell<RagePhase>);

// SAFETY: Written exclusively on the single Render thread inside `run_phases`
// before subrender workers are woken for the wave, and only after the previous
// split set has drained (`claim_split_set` on `LIGHT_IN_FLIGHT` /
// `P11_IN_FLIGHT`); read-only by workers while the set is in flight.
unsafe impl Sync for StaticPhase {}

impl StaticPhase {
    const fn new(phase_id: u32) -> Self {
        Self(UnsafeCell::new(RagePhase {
            dep_sem: 0,
            fn_ptr: 0,
            this_ptr: 0,
            arg_u32: 0,
            phase_id,
            _pad: [0; 4],
        }))
    }

    #[inline]
    fn addr(&self) -> usize {
        self.0.get() as usize
    }

    /// # Safety
    /// Must only be called on the Render thread after `claim_split_set`
    /// succeeded for this phase's group (no worker is executing it and it is
    /// not queued).
    #[inline]
    unsafe fn write(&self, fn_ptr: usize, this_ptr: usize, arg_u32: u32, phase_id: u32) {
        // SAFETY: exclusive Render-thread access before wave dispatch.
        let p = unsafe { &mut *self.0.get() };
        p.dep_sem = 0;
        p.fn_ptr = fn_ptr;
        p.this_ptr = this_ptr;
        p.arg_u32 = arg_u32;
        p.phase_id = phase_id;
    }
}

static PART_A2_PHASE: StaticPhase = StaticPhase::new(1);
static PART_B_PHASE: StaticPhase = StaticPhase::new(1);
static PART_C_PHASE: StaticPhase = StaticPhase::new(1);
static P11_B_PHASE: StaticPhase = StaticPhase::new(0x0B);

/// The exact title `RagePhase` split this frame (Part A / A1 of lighting, Part
/// A of `phase=11`); 0 when none is pending. Set at injection, taken by the
/// worker that starts it (`take_split_source`), so a second instance of the
/// same phase function runs unsplit.
static LIGHT_SRC_PHASE: AtomicUsize = AtomicUsize::new(0);
static P11_SRC_PHASE: AtomicUsize = AtomicUsize::new(0);
/// Tier of the lighting split set now in flight (2, 3 or 4 ways), set with it.
static LIGHT_TIER: AtomicU8 = AtomicU8::new(0);

/// Parts of the current split set not yet finished (`lpt_exec_task` clears
/// each part's bit after its last signal). A new frame splits only once the
/// previous set has fully drained, so the static phases and the sync state
/// are never reused under a running part.
static LIGHT_IN_FLIGHT: AtomicU32 = AtomicU32::new(0);
static P11_IN_FLIGHT: AtomicU32 = AtomicU32::new(0);
const LIGHT_PART_A: u32 = 1 << 0;
const LIGHT_PART_A2: u32 = 1 << 1;
const LIGHT_PART_B: u32 = 1 << 2;
const LIGHT_PART_C: u32 = 1 << 3;
const P11_PART_A: u32 = 1 << 0;
const P11_PART_B: u32 = 1 << 1;
static LIGHT_UNDRAINED_SKIPS: AtomicU64 = AtomicU64::new(0);
static P11_UNDRAINED_SKIPS: AtomicU64 = AtomicU64::new(0);

/// Marks the parts in `mask` in flight if the previous set has drained;
/// false (and nothing changed) while any part of it still runs or is queued.
#[inline]
fn claim_split_set(in_flight: &AtomicU32, mask: u32) -> bool {
    in_flight.compare_exchange(0, mask, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

/// Marks one part finished. Idempotent.
#[inline]
fn release_split_part(in_flight: &AtomicU32, part: u32) {
    in_flight.fetch_and(!part, Ordering::Release);
}

#[inline]
fn is_split_source(src: &AtomicUsize, phase: usize) -> bool {
    phase != 0 && src.load(Ordering::Acquire) == phase
}

/// Takes the frame's split source if `phase` is that exact instance: true at
/// most once per injection, never for another instance of the same function.
#[inline]
fn take_split_source(src: &AtomicUsize, phase: usize) -> bool {
    phase != 0 && src.compare_exchange(phase, 0, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

/// Logs (rate-limited) a frame that stayed unsplit because the previous
/// split set had not drained.
fn note_undrained(group: &str, skips: &AtomicU64, in_flight: &AtomicU32) {
    let n = skips.fetch_add(1, Ordering::Relaxed) + 1;
    if n == 1 || (n >= 64 && n.is_power_of_two()) {
        tracing::warn!(
            "{group} split: previous split set not drained (parts in flight {:#x}); frame left unsplit (skips={n})",
            in_flight.load(Ordering::Acquire),
        );
    }
}

static SPLIT_INSTALLED: AtomicBool = AtomicBool::new(false);
static SPLIT_3WAY_INSTALLED: AtomicBool = AtomicBool::new(false);
static SPLIT_4WAY_INSTALLED: AtomicBool = AtomicBool::new(false);
static SPLIT_ACTIVE_THIS_FRAME: AtomicBool = AtomicBool::new(false);
static SPLIT_3WAY_ACTIVE_THIS_FRAME: AtomicBool = AtomicBool::new(false);
static SPLIT_4WAY_ACTIVE_THIS_FRAME: AtomicBool = AtomicBool::new(false);
static P11_SPLIT_INSTALLED: AtomicBool = AtomicBool::new(false);
static P11_SPLIT_ACTIVE_THIS_FRAME: AtomicBool = AtomicBool::new(false);
static P11_EPOCH: AtomicU64 = AtomicU64::new(0);
static P11_READY_FAST: AtomicBool = AtomicBool::new(true);
static P11_SYNC: (Mutex<(u64, bool)>, Condvar) = (Mutex::new((0, true)), Condvar::new());
static P11_PROF_FRAMES: AtomicU64 = AtomicU64::new(0);
static P11_PROF_A_US: AtomicU64 = AtomicU64::new(0);
static P11_PROF_B_US: AtomicU64 = AtomicU64::new(0);
static SPLIT_EPOCH: AtomicU64 = AtomicU64::new(0);
static PAST_46_FAST: AtomicBool = AtomicBool::new(true);
static PAST_47_FAST: AtomicBool = AtomicBool::new(true);
static PART_A_DONE_FAST: AtomicBool = AtomicBool::new(true);
static PART_B_DONE_FAST: AtomicBool = AtomicBool::new(true);
// (epoch, past_46, past_47, part_a_done, part_b_done)
static LIGHT_SYNC: (Mutex<(u64, bool, bool, bool, bool)>, Condvar) =
    (Mutex::new((0, true, true, true, true)), Condvar::new());

static ORIG_FREE_PHASE: AtomicUsize = AtomicUsize::new(0);
static TITLE_TLS_INDEX: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_MARKER_TARGET: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_5120_TARGET: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_63B4_TARGET: AtomicUsize = AtomicUsize::new(0);
// Where each jumped-to split stub resumes the title after it has made the
// call it stands in for (the patched call site + 5).
#[unsafe(no_mangle)]
static LIGHT_3F_RESUME: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_5120_RESUME: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_49_RESUME: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static LIGHT_63B4_RESUME: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static P11_58_RESUME: AtomicUsize = AtomicUsize::new(0);
#[unsafe(no_mangle)]
static P11_6D_RESUME: AtomicUsize = AtomicUsize::new(0);

// Lightweight optional profiler counters (`LARP_LIGHTING_PROF=1`)
static LIGHT_PROF_FRAMES: AtomicU64 = AtomicU64::new(0);
static LIGHT_PROF_A_US: AtomicU64 = AtomicU64::new(0);
static LIGHT_PROF_A2_US: AtomicU64 = AtomicU64::new(0);
static LIGHT_PROF_B_US: AtomicU64 = AtomicU64::new(0);
static LIGHT_PROF_C_US: AtomicU64 = AtomicU64::new(0);
static LIGHT_PROF_B_WAIT_US: AtomicU64 = AtomicU64::new(0);
static LIGHT_PROF_C_WAIT_US: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// 0 = normal/unsplit, 1 = Part A / A1, 2 = Part B, 3 = Part C, 4 = Part A2 (4-way)
    static TLS_LIGHT_ROLE: Cell<u8> = const { Cell::new(0) };
    static TLS_LIGHT_EPOCH: Cell<u64> = const { Cell::new(0) };
    /// Tier (2, 3 or 4 ways) of the split set this worker's part belongs to,
    /// fixed when the part starts so it never depends on frame-global flags.
    static TLS_LIGHT_TIER: Cell<u8> = const { Cell::new(0) };
    /// 0 = normal/unsplit, 1 = P11 Part A (0x58..0x6c), 2 = P11 Part B (0x6d..0x6f)
    static TLS_P11_ROLE: Cell<u8> = const { Cell::new(0) };
}

#[inline]
fn lighting_split_installed() -> bool {
    SPLIT_INSTALLED.load(Ordering::Acquire)
}

#[inline]
fn p11_split_installed() -> bool {
    P11_SPLIT_INSTALLED.load(Ordering::Acquire)
}

#[inline]
fn light_prof_now_us() -> u64 {
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
}

#[inline]
unsafe fn read_tls_base() -> usize {
    let idx = TITLE_TLS_INDEX.load(Ordering::Relaxed);
    let table: *const usize;
    unsafe {
        std::arch::asm!("mov {}, gs:[0x58]", out(reg) table, options(nostack, readonly, preserves_flags));
        *table.add(idx)
    }
}

fn light_sync_reset() -> u64 {
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.0 = g.0.wrapping_add(1);
    g.1 = false;
    g.2 = false;
    g.3 = false;
    g.4 = false;
    let epoch = g.0;
    SPLIT_EPOCH.store(epoch, Ordering::Release);
    PAST_46_FAST.store(false, Ordering::Release);
    PAST_47_FAST.store(false, Ordering::Release);
    PART_A_DONE_FAST.store(false, Ordering::Release);
    PART_B_DONE_FAST.store(false, Ordering::Release);
    // A waiter of an older epoch (none once the set has drained) must see it.
    LIGHT_SYNC.1.notify_all();
    epoch
}

fn light_signal_past_46() {
    if PAST_46_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.1 = true;
    LIGHT_SYNC.1.notify_all();
}

fn light_signal_past_47() {
    PAST_46_FAST.store(true, Ordering::Release);
    if PAST_47_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.1 = true;
    g.2 = true;
    LIGHT_SYNC.1.notify_all();
}

fn light_signal_part_a_done() {
    PAST_46_FAST.store(true, Ordering::Release);
    PAST_47_FAST.store(true, Ordering::Release);
    if PART_A_DONE_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.1 = true;
    g.2 = true;
    g.3 = true;
    LIGHT_SYNC.1.notify_all();
}

fn light_signal_part_b_done() {
    if PART_B_DONE_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.4 = true;
    LIGHT_SYNC.1.notify_all();
}

fn light_wait_past_46() {
    if PAST_46_FAST.load(Ordering::Acquire) {
        return;
    }
    let my_epoch = TLS_LIGHT_EPOCH.with(Cell::get);
    let prof = lighting_prof_enabled();
    let start = light_prof_now_us();
    let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    while g.0 == my_epoch && !g.1 {
        g = LIGHT_SYNC.1.wait(g).unwrap_or_else(|e| e.into_inner());
    }
    drop(g);
    let elapsed = light_prof_now_us().saturating_sub(start);
    TLS_B_BLOCKED_US.with(|wait| wait.set(wait.get().saturating_add(elapsed)));
    if prof {
        LIGHT_PROF_B_WAIT_US.fetch_add(elapsed, Ordering::Relaxed);
    }
}

fn light_wait_part_c() {
    let mode = lighting_3way_sync();
    if mode == ThreeWaySync::None {
        return;
    }
    let ready_fast = || match mode {
        ThreeWaySync::None => true,
        ThreeWaySync::Past46 => PAST_46_FAST.load(Ordering::Acquire),
        ThreeWaySync::Past47 => PAST_47_FAST.load(Ordering::Acquire),
        ThreeWaySync::Full => PART_A_DONE_FAST.load(Ordering::Acquire) && PART_B_DONE_FAST.load(Ordering::Acquire),
    };
    if !ready_fast() {
        let start = light_prof_now_us();
        let my_epoch = TLS_LIGHT_EPOCH.with(Cell::get);
        let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
        while g.0 == my_epoch
            && !match mode {
                ThreeWaySync::None => true,
                ThreeWaySync::Past46 => g.1,
                ThreeWaySync::Past47 => g.2,
                ThreeWaySync::Full => g.3 && g.4,
            }
        {
            g = LIGHT_SYNC.1.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        drop(g);
        let elapsed = light_prof_now_us().saturating_sub(start);
        TLS_C_BLOCKED_US.with(|wait| wait.set(wait.get().saturating_add(elapsed)));
        if lighting_prof_enabled() {
            LIGHT_PROF_C_WAIT_US.fetch_add(elapsed, Ordering::Relaxed);
        }
    }
}

fn light_wait_at_4e(role: u8) {
    if role != 2 {
        return;
    }
    if !PART_A_DONE_FAST.load(Ordering::Acquire) {
        let start = light_prof_now_us();
        let my_epoch = TLS_LIGHT_EPOCH.with(Cell::get);
        let mut g = LIGHT_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
        while g.0 == my_epoch && !g.3 {
            g = LIGHT_SYNC.1.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        drop(g);
        let elapsed = light_prof_now_us().saturating_sub(start);
        TLS_B_BLOCKED_US.with(|wait| wait.set(wait.get().saturating_add(elapsed)));
        if lighting_prof_enabled() {
            LIGHT_PROF_B_WAIT_US.fetch_add(elapsed, Ordering::Relaxed);
        }
    }
}

static PART_A2_CALLS: AtomicU64 = AtomicU64::new(0);
static PART_B_CALLS: AtomicU64 = AtomicU64::new(0);
static PART_C_CALLS: AtomicU64 = AtomicU64::new(0);
static P11_B_CALLS: AtomicU64 = AtomicU64::new(0);

/// Entry point of the injected Part A2 `RagePhase` (4-way lighting): invokes
/// `0x15b4ab0` directly so Prolog runs on Part A2's worker thread and
/// `larp_light_at_3f` redirects to `0x15b5120` (after depth copy + `UnlockRT`).
#[inline(never)]
extern "system" fn lighting_part_a2_entry(this_ptr: usize, arg_u32: u32) -> u64 {
    PART_A2_CALLS.fetch_add(1, Ordering::Relaxed);
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: `base + 0x015B_4AB0` is the byte-verified lighting body entry.
    let body: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(base + 0x015B_4AB0) };
    body(this_ptr, arg_u32)
}

/// Entry point of the injected Part B `RagePhase`: invokes `0x15b4ab0` directly
/// so Prolog runs on Part B's worker thread and `larp_light_at_3f` redirects to
/// `0x15b5c3c` (`Marker 0x49`). Distinct static counter prevents `/OPT:ICF`
/// folding with `lighting_part_c_entry`.
#[inline(never)]
extern "system" fn lighting_part_b_entry(this_ptr: usize, arg_u32: u32) -> u64 {
    PART_B_CALLS.fetch_add(1, Ordering::Relaxed);
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: `base + 0x015B_4AB0` is the byte-verified lighting body entry.
    let body: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(base + 0x015B_4AB0) };
    body(this_ptr, arg_u32)
}

/// Entry point of the injected Part C `RagePhase`: invokes `0x15b4ab0` directly
/// so Prolog runs on Part C's worker thread and `larp_light_at_3f` redirects to
/// `0x15b63ab` (`LockRT(1)` + `Marker 0x4e..0x53`).
#[inline(never)]
extern "system" fn lighting_part_c_entry(this_ptr: usize, arg_u32: u32) -> u64 {
    PART_C_CALLS.fetch_add(1, Ordering::Relaxed);
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: `base + 0x015B_4AB0` is the byte-verified lighting body entry.
    let body: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(base + 0x015B_4AB0) };
    body(this_ptr, arg_u32)
}

/// Entry point of the injected `phase=11` Part B `RagePhase`: invokes `0x1258ae0`
/// directly so Prolog runs on Part B's worker thread and `larp_p11_at_58`
/// redirects to `0x12590b2` (`Marker 0x6d..0x6f` + Epilog).
#[inline(never)]
extern "system" fn p11_part_b_entry(this_ptr: usize, arg_u32: u32) -> u64 {
    P11_B_CALLS.fetch_add(1, Ordering::Relaxed);
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: `base + 0x0125_8AE0` is the byte-verified P11 body entry.
    let body: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(base + 0x0125_8AE0) };
    body(this_ptr, arg_u32)
}

/// Detour of `0x4ea5b20(mgr, phase)` (returns a completed `RagePhase` to the
/// title's intrusive free list). Prevents our static injected phases from ever
/// entering the title's pool while still clearing `tls[0x10e8] = 0`.
extern "system" fn safe_free_phase(mgr: usize, phase: usize) -> u64 {
    if phase == PART_A2_PHASE.addr()
        || phase == PART_B_PHASE.addr()
        || phase == PART_C_PHASE.addr()
        || phase == P11_B_PHASE.addr()
    {
        // SAFETY: matches byte-verified `0x4ea5b43: mov qword ptr [rax + 0x10e8], 0`.
        unsafe {
            let tls = read_tls_base();
            *((tls + 0x10E8) as *mut usize) = 0;
        }
        return 0;
    }
    // SAFETY: original trampoline stored by `larp_loader::detour`.
    let orig: extern "system" fn(usize, usize) -> u64 = unsafe { std::mem::transmute(ORIG_FREE_PHASE.load(Ordering::Acquire)) };
    orig(mgr, phase)
}

/// Scans `run_phases(list)`'s 128-entry ring buffer and inserts Lighting split
/// phases (`PART_A2_PHASE`, `PART_B_PHASE`, `PART_C_PHASE`) immediately after
/// `phase=1` (`0x15b4aa0`, `dep_sem == 0`, parallel flag set).
/// Returns `(split_active, three_way_active, four_way_active)`.
fn inject_lighting_split(list: usize, base: usize) -> (bool, bool, bool) {
    inject_lighting_split_inner(list, base, lighting_split_enabled())
}

fn inject_lighting_split_inner(list: usize, base: usize, enabled: bool) -> (bool, bool, bool) {
    if list == 0 || !enabled {
        return (false, false, false);
    }
    let want_3way = SPLIT_3WAY_INSTALLED.load(Ordering::Acquire) && lighting_split_3way_enabled();
    let want_4way = want_3way && SPLIT_4WAY_INSTALLED.load(Ordering::Acquire) && lighting_split_4way_enabled();
    let add_n = if want_4way { 3usize } else if want_3way { 2usize } else { 1usize };
    // SAFETY: called on the single Render thread at entry of `run_phases(list)`
    // before `run_phases` pops from the ring buffer.
    unsafe {
        let entries = (list + 0x50) as *mut usize;
        let write_ptr = (list + 0x450) as *mut u32;
        let read_idx = *((list + 0x454) as *const u32) as usize;
        let count_ptr = (list + 0x458) as *mut u32;
        let write_idx = write_ptr.read() as usize;
        let count = count_ptr.read() as usize;

        if count < 4 || count + add_n > 121 || (read_idx + count) % 128 != write_idx % 128 {
            return (false, false, false);
        }
        let flags = *((list + 0x530) as *const usize);
        if flags == 0 || *((flags + 4) as *const u32) == 0x8000_0000 {
            return (false, false, false);
        }

        let target_fn = base + 0x015B_4AA0;
        let part_a2_addr = PART_A2_PHASE.addr();
        let part_b_addr = PART_B_PHASE.addr();
        let part_c_addr = PART_C_PHASE.addr();
        let mut found_j: Option<usize> = None;
        for j in 0..count {
            let slot = (read_idx + 1 + j) % 128;
            let phase = entries.add(slot).read();
            if phase == 0 || phase == part_a2_addr || phase == part_b_addr || phase == part_c_addr {
                continue;
            }
            let dep_sem = (phase as *const usize).read();
            let fn_ptr = ((phase + 0x08) as *const usize).read();
            let phase_id = ((phase + 0x1C) as *const u32).read();
            if dep_sem == 0 && fn_ptr == target_fn && phase_id == 1 {
                found_j = Some(j);
                break;
            }
        }
        let Some(lj) = found_j else {
            return (false, false, false);
        };

        // The previous frame's parts must have finished before the static
        // phases and the sync state are reused; otherwise this frame runs unsplit.
        let mask = LIGHT_PART_A
            | LIGHT_PART_B
            | if want_3way { LIGHT_PART_C } else { 0 }
            | if want_4way { LIGHT_PART_A2 } else { 0 };
        if !claim_split_set(&LIGHT_IN_FLIGHT, mask) {
            note_undrained("lighting", &LIGHT_UNDRAINED_SKIPS, &LIGHT_IN_FLIGHT);
            return (false, false, false);
        }

        let src_phase = entries.add((read_idx + 1 + lj) % 128).read();
        let src_this = ((src_phase + 0x10) as *const usize).read();
        let src_arg = ((src_phase + 0x18) as *const u32).read();

        LIGHT_TIER.store(if want_4way { 4 } else if want_3way { 3 } else { 2 }, Ordering::Relaxed);
        light_sync_reset();
        // Only this exact instance becomes Part A (`lpt_exec_task`).
        LIGHT_SRC_PHASE.store(src_phase, Ordering::Release);

        if want_4way {
            PART_A2_PHASE.write(lighting_part_a2_entry as *const () as usize, src_this, src_arg, 1);
        }
        PART_B_PHASE.write(lighting_part_b_entry as *const () as usize, src_this, src_arg, 1);
        if want_3way {
            PART_C_PHASE.write(lighting_part_c_entry as *const () as usize, src_this, src_arg, 1);
        }

        for j in (lj + 1..count).rev() {
            let from = (read_idx + 1 + j) % 128;
            let to = (read_idx + 1 + j + add_n) % 128;
            entries.add(to).write(entries.add(from).read());
        }
        if want_4way {
            entries.add((read_idx + 1 + lj + 1) % 128).write(part_a2_addr);
            entries.add((read_idx + 1 + lj + 2) % 128).write(part_b_addr);
            entries.add((read_idx + 1 + lj + 3) % 128).write(part_c_addr);
        } else {
            entries.add((read_idx + 1 + lj + 1) % 128).write(part_b_addr);
            if want_3way {
                entries.add((read_idx + 1 + lj + 2) % 128).write(part_c_addr);
            }
        }
        write_ptr.write(((write_idx + add_n) % 128) as u32);
        count_ptr.write((count + add_n) as u32);

        (true, want_3way, want_4way)
    }
}

fn p11_sync_reset(already_ready: bool) {
    let mut g = P11_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.0 = g.0.wrapping_add(1);
    g.1 = already_ready;
    P11_EPOCH.store(g.0, Ordering::Release);
    P11_READY_FAST.store(already_ready, Ordering::Release);
    // A waiter of an older epoch (none once the set has drained) must see it.
    P11_SYNC.1.notify_all();
}

fn p11_signal_ready() {
    if P11_READY_FAST.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut g = P11_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    g.1 = true;
    P11_SYNC.1.notify_all();
}

fn p11_wait_ready() {
    if P11_READY_FAST.load(Ordering::Acquire) {
        return;
    }
    let my_epoch = P11_EPOCH.load(Ordering::Acquire);
    let mut g = P11_SYNC.0.lock().unwrap_or_else(|e| e.into_inner());
    while g.0 == my_epoch && !g.1 {
        g = P11_SYNC.1.wait(g).unwrap_or_else(|e| e.into_inner());
    }
}

/// Scans `run_phases(list)`'s 128-entry ring buffer and inserts `P11_B_PHASE`
/// immediately after `phase=11` (`0x1258ad0`, parallel flag set) so RAGE 9
/// submits `P11-A` (`0x58..0x6c`) and `P11-B` (`0x6d..0x6f`) as adjacent GPU
/// command lists with native `rage_tex_track` barriers. When `phase=11` has a
/// non-null `dep_sem`, `P11-A` keeps it and signals `P11_READY` immediately
/// upon passing the semaphore wait (`lpt_exec_task` entry), while `P11-B`
/// waits on `P11_READY` if `dep_sem` wasn't already signaled.
fn inject_p11_split(list: usize, base: usize) -> bool {
    inject_p11_split_inner(list, base, p11_split_enabled())
}

fn inject_p11_split_inner(list: usize, base: usize, enabled: bool) -> bool {
    if list == 0 || !enabled {
        return false;
    }
    // SAFETY: called on the single Render thread at entry of `run_phases(list)`.
    unsafe {
        let entries = (list + 0x50) as *mut usize;
        let write_ptr = (list + 0x450) as *mut u32;
        let read_idx = *((list + 0x454) as *const u32) as usize;
        let count_ptr = (list + 0x458) as *mut u32;
        let write_idx = write_ptr.read() as usize;
        let count = count_ptr.read() as usize;

        if count < 4 || count + 1 > 121 || (read_idx + count) % 128 != write_idx % 128 {
            return false;
        }
        let flags = *((list + 0x530) as *const usize);
        if flags == 0 || *((flags + 0x0B * 4) as *const u32) == 0x8000_0000 {
            return false;
        }

        let target_fn = base + 0x0125_8AD0;
        let p11_b_addr = P11_B_PHASE.addr();
        let mut found_j: Option<usize> = None;
        for j in 0..count {
            let slot = (read_idx + 1 + j) % 128;
            let phase = entries.add(slot).read();
            if phase == 0 || phase == p11_b_addr {
                continue;
            }
            let fn_ptr = ((phase + 0x08) as *const usize).read();
            let phase_id = ((phase + 0x1C) as *const u32).read();
            if fn_ptr == target_fn && phase_id == 0x0B {
                found_j = Some(j);
                break;
            }
        }
        let Some(pj) = found_j else {
            return false;
        };

        // The previous frame's P11 parts must have finished before
        // `P11_B_PHASE` and `P11_SYNC` are reused; otherwise run unsplit.
        if !claim_split_set(&P11_IN_FLIGHT, P11_PART_A | P11_PART_B) {
            note_undrained("phase=11", &P11_UNDRAINED_SKIPS, &P11_IN_FLIGHT);
            return false;
        }

        let src_phase = entries.add((read_idx + 1 + pj) % 128).read();
        let src_dep_sem = (src_phase as *const usize).read();
        let src_this = ((src_phase + 0x10) as *const usize).read();
        let src_arg = ((src_phase + 0x18) as *const u32).read();
        let already_ready = if src_dep_sem == 0 {
            true
        } else {
            (*(src_dep_sem as *const AtomicI32)).load(Ordering::Acquire) < 0
        };

        p11_sync_reset(already_ready);
        // Only this exact instance becomes P11 Part A (`lpt_exec_task`).
        P11_SRC_PHASE.store(src_phase, Ordering::Release);
        P11_B_PHASE.write(p11_part_b_entry as *const () as usize, src_this, src_arg, 0x0B);

        for j in (pj + 1..count).rev() {
            let from = (read_idx + 1 + j) % 128;
            let to = (read_idx + 1 + j + 1) % 128;
            entries.add(to).write(entries.add(from).read());
        }
        entries.add((read_idx + 1 + pj + 1) % 128).write(p11_b_addr);
        write_ptr.write(((write_idx + 1) % 128) as u32);
        count_ptr.write((count + 1) as u32);
        true
    }
}

/// Binds a static global CBV (`base + cbv_rva`) into `gctx + 0x5540` under the
/// engine's global var ID at `base + id_rva`, matching `0x3574440` / `0x1d9c50`.
#[inline]
unsafe fn bind_static_cbv(base: usize, gctx: usize, id_rva: usize, cbv_rva: usize) {
    // `gctx + 0x5540` holds 8-byte CBV pointers up to `gctx + 0x70C0` (`0x1B80 / 8 = 880` slots).
    const MAX_GLOBAL_CBV_SLOTS: usize = (0x70C0 - 0x5540) / 8;
    unsafe {
        let id = *((base + id_rva) as *const u16) as u32;
        let slot = (id >> 2) as usize;
        if id == 0 || slot >= MAX_GLOBAL_CBV_SLOTS {
            return;
        }
        let cbv = (base + cbv_rva) as u64;
        let cell = (gctx + 0x5540 + slot * 8) as *mut u64;
        if cell.read() != cbv {
            cell.write(cbv);
            let dirty = (gctx + 0x20) as *mut u64;
            dirty.write(dirty.read() | (0x1000u64 << (id & 3)));
            let notify: extern "system" fn(usize, u32, u32) = std::mem::transmute(base + 0x04DA_8E20);
            notify(gctx, id, 0);
            *((gctx + 0x70C0 + slot * 2) as *mut u16) = 0;
        }
    }
}

/// Evaluates retail `1.0.2.1` (`0x15b4dd8..0x15b4e09`) Part A2 live boolean
/// `dil = (*(u64*)(p + 0x248) != 0) && (*(u32*)(p + 0x8) != 0)`.
#[inline]
unsafe fn read_light_a2_dil(ptr_slot: *const usize) -> usize {
    // SAFETY: caller guarantees `ptr_slot` points to the readable `0x08fd_c570`
    // pointer cell (or a test fixture with the same layout).
    unsafe {
        let p = ptr_slot.read();
        if p == 0 {
            return 0;
        }
        let has_248 = *((p + 0x248) as *const u64) != 0;
        let has_8 = *((p + 0x008) as *const u32) != 0;
        usize::from(has_248 && has_8)
    }
}

/// Matches retail `0x4addf0` (`EndRenderTargets`): clears `gctx + 0x1237c`
/// from 1 to 0 when active so P11 Part A does not leak an open render-target
/// state flag on its worker context when jumping to epilog at Marker `0x6d`.
#[inline]
unsafe fn clear_p11_rt_active_flag(gctx: usize) {
    if gctx == 0 {
        return;
    }
    // SAFETY: caller passes a live worker `gctx` (or test buffer >= `0x1237d`).
    unsafe {
        let flag = (gctx + 0x1237C) as *mut u8;
        if flag.read() == 1 {
            flag.write(0);
        }
    }
}

/// Called by `larp_light_at_3f` (`0x15b4b71`). For Part A2 (`role == 4`),
/// Part B (`role == 2`), or Part C (`role == 3`), binds the pure per-thread
/// `gctx` deferred lighting globals (zero draws), writes the exact `rdi`
/// value the target block expects to `out_rdi`, and returns the target jump address.
extern "C" fn on_light_at_3f(this_ptr: usize, out_rdi: *mut usize) -> usize {
    let role = TLS_LIGHT_ROLE.with(Cell::get);
    if role != 2 && role != 3 && role != 4 {
        return 0;
    }
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: called on Part A2/B/C's subrender worker after Prolog initialized TLS
    // and `gctx`; these helpers are verified pure per-thread `gctx` bindings
    // with zero draws and zero shared global writes.
    unsafe {
        let tls = read_tls_base();
        let gctx = *((tls + 0x12A8) as *const usize);
        // Depth copy (`0x11018c0`) is executed by Part A1 on GPU before Part A2/B/C submits.
        *((tls + 0x973) as *mut u8) = 1;
        *((tls + 0x974) as *mut u32) = 0;
        if role != 4 {
            // Stochastic RT Reflections per-thread TLS state set by Part A2 (`0x15b5723` ->
            // `0x358f5a0(0)` and `0x15b5728` -> `0x3598ef0`) and read by Part B & C.
            *((tls + 0x9A0) as *mut u32) = 0;
            *((tls + 0x9A4) as *mut u8) = 1;
            *((tls + 0x9A5) as *mut u8) = 0;
        }

        let bind_gbuffers: extern "system" fn(usize) = std::mem::transmute(base + 0x050D_0D10);
        if gctx != 0 {
            bind_gbuffers(gctx);
            bind_static_cbv(base, gctx, 0x0876_A790, 0x0876_A750);
            bind_static_cbv(base, gctx, 0x0876_F2E0, 0x0876_F2A0);
        }
        if role != 4 {
            let bind_depth_srv: extern "system" fn() = std::mem::transmute(base + 0x050C_CB70);
            let bind_cbv_1: extern "system" fn() = std::mem::transmute(base + 0x001D_9C50);
            let bind_cbv_2: extern "system" fn() = std::mem::transmute(base + 0x001D_9CF0);
            let bind_gi_cbv: extern "system" fn() = std::mem::transmute(base + 0x0357_4440);
            bind_depth_srv();
            bind_cbv_1();
            bind_cbv_2();
            bind_gi_cbv();
        }
        // Part A2 (`0x15b5120..0x15b59ea`) tests `dil` computed in Part A1
        // (`0x15b4dd8..0x15b4e09`) three times before `0x15b59ed: mov rdi, rbx`.
        // Part B and Part C sit after `0x15b59ed` and expect `rdi == rbx` (`this_ptr`).
        let target_rdi = if role == 4 {
            read_light_a2_dil((base + 0x08FD_C570) as *const usize)
        } else {
            this_ptr
        };
        out_rdi.write(target_rdi);
    }
    match role {
        4 => base + 0x015B_5120,
        3 => base + 0x015B_63AB,
        _ => base + 0x015B_5C3C,
    }
}

/// Called by `larp_light_at_5120` (`0x15b5120: call 0x50ccb70`, right after
/// depth copy + `UnlockRT(0x4fa7ab0)`, at exact RT-depth=0, crossing=0).
/// In 4-way split mode, Part A1 (`role == 1`) jumps directly to Epilog.
extern "C" fn on_light_at_5120() -> usize {
    if TLS_LIGHT_TIER.with(Cell::get) != 4 {
        return 0;
    }
    if TLS_LIGHT_ROLE.with(Cell::get) == 1 {
        return LPT_BASE.load(Ordering::Relaxed) + 0x015B_6D84;
    }
    0
}

/// Called by `larp_light_at_49` (`0x15b5c66`). For Part A (`role == 1` in 2/3-way)
/// or Part A2 (`role == 4` in 4-way), signals `PART_A_DONE` and returns Epilog.
extern "C" fn on_light_at_49() -> usize {
    let role = TLS_LIGHT_ROLE.with(Cell::get);
    if role != 1 && role != 4 {
        return 0;
    }
    light_signal_part_a_done();
    LPT_BASE.load(Ordering::Relaxed) + 0x015B_6D84
}

/// Called by `larp_p11_at_58` (`0x1258b62: call 0x369a50`, Marker `0x58`).
/// For P11 Part B (`role == 2`), binds the per-worker viewport (`0x5003ee0`)
/// and depth/color global (`0x50cc3c0(0)`), then jumps to `0x12590b2` (`0x6d`).
extern "C" fn on_p11_at_58(this_ptr: usize) -> usize {
    if TLS_P11_ROLE.with(Cell::get) != 2 {
        return 0;
    }
    let base = LPT_BASE.load(Ordering::Relaxed);
    // SAFETY: called on P11 Part B's worker after Prolog set `r15 = tls+0x12a8`,
    // `rsi = gctx`, `rdi = this_ptr`. Replays the exact per-worker viewport and
    // global binding active at `0x12590b2`.
    unsafe {
        let tls = read_tls_base();
        let gctx = *((tls + 0x12A8) as *const usize);
        let worker_idx = *((tls + 0x1294) as *const u8) as usize;
        let vp_ptr = this_ptr + 0x7C0 + worker_idx * 0x730;
        let set_vp: extern "system" fn(usize) = std::mem::transmute(base + 0x0500_3EE0);
        let bind_g0: extern "system" fn(u32) = std::mem::transmute(base + 0x050C_C3C0);
        let bind_gbuffers: extern "system" fn(usize) = std::mem::transmute(base + 0x050D_0D10);
        let bind_depth_srv: extern "system" fn() = std::mem::transmute(base + 0x050C_CB70);
        let bind_cbv_1: extern "system" fn() = std::mem::transmute(base + 0x001D_9C50);
        let bind_cbv_2: extern "system" fn() = std::mem::transmute(base + 0x001D_9CF0);
        let bind_gi_cbv: extern "system" fn() = std::mem::transmute(base + 0x0357_4440);
        if gctx != 0 {
            bind_gbuffers(gctx);
            bind_static_cbv(base, gctx, 0x0876_A790, 0x0876_A750);
            bind_static_cbv(base, gctx, 0x0876_F2E0, 0x0876_F2A0);
        }
        set_vp(vp_ptr);
        bind_g0(0);
        bind_depth_srv();
        bind_cbv_1();
        bind_cbv_2();
        bind_gi_cbv();
    }
    base + 0x0125_90B2
}

/// Called by `larp_p11_at_6d` (`0x12590ba: call 0x369a50`, Marker `0x6d`).
/// For P11 Part A (`role == 1`), closes the render-target active flag set at
/// `0x1258f70` (`EndRenderTargets`, `0x4addf0`) and returns Epilog (`0x1259375`).
extern "C" fn on_p11_at_6d() -> usize {
    if TLS_P11_ROLE.with(Cell::get) == 1 {
        // SAFETY: P11 Part A runs on a subrender worker with live TLS and `gctx`.
        unsafe {
            let tls = read_tls_base();
            let gctx = *((tls + 0x12A8) as *const usize);
            clear_p11_rt_active_flag(gctx);
        }
        return LPT_BASE.load(Ordering::Relaxed) + 0x0125_9375;
    }
    0
}

/// Called by `larp_light_at_63b4` (`0x15b63b4: call 0x52d22e0`, right before
/// `LockRT(1)` + `Marker 0x4e..0x53`, at exact RT-depth=0).
/// - In 3/4-way split mode, Part B (`role == 2`) signals `PART_B_DONE` and jumps
///   directly to Epilog (`0x15b6d84`).
/// - Part C (`role == 3`) waits for the configured sync point before calling
///   `0x52d22e0` (`LockRT(1)`) and executing `0x4e..0x53`.
extern "C" fn on_light_at_63b4() -> usize {
    if TLS_LIGHT_TIER.with(Cell::get) < 3 {
        return 0;
    }
    let role = TLS_LIGHT_ROLE.with(Cell::get);
    if role == 2 {
        light_signal_part_b_done();
        return LPT_BASE.load(Ordering::Relaxed) + 0x015B_6D84;
    }
    if role == 3 {
        light_wait_part_c();
    }
    0
}

/// Replaces `0x15b58ae: call 0x369a50` (`Marker 0x47`). Part A / A2 signals `PAST_46`.
extern "system" fn light_at_47(ctx: usize, marker_id: u32) -> u64 {
    let role = TLS_LIGHT_ROLE.with(Cell::get);
    if role == 1 || role == 4 {
        light_signal_past_46();
    }
    // SAFETY: `LIGHT_MARKER_TARGET` points to `base + 0x0036_9A50`.
    let f: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(LIGHT_MARKER_TARGET.load(Ordering::Relaxed)) };
    f(ctx, marker_id)
}

/// Replaces `0x15b5c14: call 0x369a50` (`Marker 0x48`). Part A / A2 signals `PAST_47`.
extern "system" fn light_at_48(ctx: usize, marker_id: u32) -> u64 {
    let role = TLS_LIGHT_ROLE.with(Cell::get);
    if role == 1 || role == 4 {
        light_signal_past_47();
    }
    // SAFETY: `LIGHT_MARKER_TARGET` points to `base + 0x0036_9A50`.
    let f: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(LIGHT_MARKER_TARGET.load(Ordering::Relaxed)) };
    f(ctx, marker_id)
}

/// Replaces `0x15b6207: call 0x3298510` (`49b`). Part B waits for `PAST_46`
/// before `0x25eed00` could touch ping-pong history `0x076b9000`.
extern "system" fn light_at_49b(a: usize, b: usize, c: usize, d: usize) -> u64 {
    if TLS_LIGHT_ROLE.with(Cell::get) == 2 {
        light_wait_past_46();
    }
    // SAFETY: `base + 0x0329_8510` is the byte-verified `49b` target.
    let f: extern "system" fn(usize, usize, usize, usize) -> u64 =
        unsafe { std::mem::transmute(LPT_BASE.load(Ordering::Relaxed) + 0x0329_8510) };
    f(a, b, c, d)
}

/// Replaces `0x15b644a: call 0x369a50` (`Marker 0x4e`). In 2-way mode, Part B
/// waits for `PART_A_DONE`; in 3/4-way mode, Part C syncs at `0x15b63b4` via
/// `LARP_LIGHTING_3WAY_SYNC` (default `past46`).
extern "system" fn light_at_4e(ctx: usize, marker_id: u32) -> u64 {
    let role = TLS_LIGHT_ROLE.with(Cell::get);
    if role == 2 || role == 3 {
        light_wait_at_4e(role);
    }
    // SAFETY: `LIGHT_MARKER_TARGET` points to `base + 0x0036_9A50`.
    let f: extern "system" fn(usize, u32) -> u64 = unsafe { std::mem::transmute(LIGHT_MARKER_TARGET.load(Ordering::Relaxed)) };
    f(ctx, marker_id)
}

unsafe extern "C" {
    fn larp_light_at_3f();
    fn larp_light_at_5120();
    fn larp_light_at_49();
    fn larp_light_at_63b4();
    fn larp_p11_at_58();
    fn larp_p11_at_6d();
}

// The six split stubs are entered by a `jmp` written over a title `call`
// (`install_sites`, `SiteHook::Jump`), so no return address is pushed on
// either the stack or a CET shadow stack. Each stub keeps the call's
// integer and float argument registers, asks its Rust helper (a normal
// `call` that returns with `ret`) where to go, and then either jumps into
// the title (a split part's redirect: the stack is exactly as it was at the
// call site) or makes the original call itself, at the call site's stack
// pointer so the callee sees the same frame, and jumps back to the
// instruction after the patched call. Every `call` here is matched by its
// `ret`, so a shadow stack stays balanced on every path.
//
// Stack: the title's call site has rsp 16-aligned; four pushes keep it so,
// and `sub rsp, 0x60` reserves the 32-byte shadow space plus xmm0..xmm3.
std::arch::global_asm!(
    "
    .globl larp_light_at_3f
larp_light_at_3f:
    push rcx
    push rdx
    push r8
    push r9
    sub rsp, 0x70
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    mov rcx, rbx
    lea rdx, [rsp + 0x60]
    call {on_3f}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    mov r10, [rsp + 0x60]
    add rsp, 0x70
    pop r9
    pop r8
    pop rdx
    pop rcx
    test rax, rax
    jnz 1f
    call qword ptr [rip + {marker_target}]
    jmp qword ptr [rip + {resume_3f}]
1:
    mov rdi, r10
    jmp rax

    .globl larp_light_at_5120
larp_light_at_5120:
    push rcx
    push rdx
    push r8
    push r9
    sub rsp, 0x60
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    call {on_5120}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    add rsp, 0x60
    pop r9
    pop r8
    pop rdx
    pop rcx
    test rax, rax
    jnz 1f
    call qword ptr [rip + {target_5120}]
    jmp qword ptr [rip + {resume_5120}]
1:
    jmp rax

    .globl larp_light_at_49
larp_light_at_49:
    push rcx
    push rdx
    push r8
    push r9
    sub rsp, 0x60
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    call {on_49}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    add rsp, 0x60
    pop r9
    pop r8
    pop rdx
    pop rcx
    test rax, rax
    jnz 1f
    call qword ptr [rip + {marker_target}]
    jmp qword ptr [rip + {resume_49}]
1:
    jmp rax

    .globl larp_light_at_63b4
larp_light_at_63b4:
    push rcx
    push rdx
    push r8
    push r9
    sub rsp, 0x60
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    call {on_63b4}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    add rsp, 0x60
    pop r9
    pop r8
    pop rdx
    pop rcx
    test rax, rax
    jnz 1f
    call qword ptr [rip + {target_63b4}]
    jmp qword ptr [rip + {resume_63b4}]
1:
    jmp rax

    .globl larp_p11_at_58
larp_p11_at_58:
    push rcx
    push rdx
    push r8
    push r9
    sub rsp, 0x60
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    mov rcx, rdi
    call {on_p11_58}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    add rsp, 0x60
    pop r9
    pop r8
    pop rdx
    pop rcx
    test rax, rax
    jnz 1f
    call qword ptr [rip + {marker_target}]
    jmp qword ptr [rip + {resume_p11_58}]
1:
    jmp rax

    .globl larp_p11_at_6d
larp_p11_at_6d:
    push rcx
    push rdx
    push r8
    push r9
    sub rsp, 0x60
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    call {on_p11_6d}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    add rsp, 0x60
    pop r9
    pop r8
    pop rdx
    pop rcx
    test rax, rax
    jnz 1f
    call qword ptr [rip + {marker_target}]
    jmp qword ptr [rip + {resume_p11_6d}]
1:
    jmp rax
    ",
    on_3f = sym on_light_at_3f,
    on_5120 = sym on_light_at_5120,
    on_49 = sym on_light_at_49,
    on_63b4 = sym on_light_at_63b4,
    on_p11_58 = sym on_p11_at_58,
    on_p11_6d = sym on_p11_at_6d,
    marker_target = sym LIGHT_MARKER_TARGET,
    target_5120 = sym LIGHT_5120_TARGET,
    target_63b4 = sym LIGHT_63B4_TARGET,
    resume_3f = sym LIGHT_3F_RESUME,
    resume_5120 = sym LIGHT_5120_RESUME,
    resume_49 = sym LIGHT_49_RESUME,
    resume_63b4 = sym LIGHT_63B4_RESUME,
    resume_p11_58 = sym P11_58_RESUME,
    resume_p11_6d = sym P11_6D_RESUME,
);

/// Parses `LARP_SUBRENDER_BOOST_PRIORITY`, the priority critical-path phases
/// (lighting parts, RT `phase=78`) run at. Defaults to `above` (+1) so
/// critical recording stays ahead of background work while staying strictly
/// below Opus/DSP audio workers (`HIGHEST`, +2) and XMA/mixer (`TIME_CRITICAL`,
/// +15), and without preempting `Host::submit` / `thin` on <=16T CPUs.
/// Set `0`/`off` to disable, or `highest` (+2) / `critical` (+15) on request.
fn parse_boost_priority(val: Option<&str>) -> Option<i32> {
    match val.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "none" | "normal") => None,
        Some("above" | "above_normal" | "1") => Some(THREAD_PRIORITY_ABOVE_NORMAL),
        Some("highest" | "2") => Some(THREAD_PRIORITY_HIGHEST),
        Some("critical" | "time_critical" | "15") => Some(THREAD_PRIORITY_TIME_CRITICAL),
        _ => Some(THREAD_PRIORITY_ABOVE_NORMAL),
    }
}

fn boost_priority() -> Option<i32> {
    static PRIORITY: OnceLock<Option<i32>> = OnceLock::new();
    *PRIORITY.get_or_init(|| {
        let priority = parse_boost_priority(std::env::var("LARP_SUBRENDER_BOOST_PRIORITY").ok().as_deref());
        tracing::info!(?priority, "perf: critical-path subrender priority boost (LARP_SUBRENDER_BOOST_PRIORITY)");
        priority
    })
}

/// The priority to restore after a boost to `target`, or `None` when no
/// boost is due: the old priority is unknown (`GetThreadPriority` failed) or
/// already at least `target` (never lowered).
fn boost_from(old: i32, target: i32) -> Option<i32> {
    (old != THREAD_PRIORITY_ERROR_RETURN && old < target).then_some(old)
}

/// Boosts the current thread to [`boost_priority`] if it runs lower, returning
/// its previous priority only when the boost took effect, so the caller
/// restores exactly what it changed.
#[inline]
fn boost_current_thread_priority() -> Option<i32> {
    #[cfg(windows)]
    // SAFETY: Win32 pseudo-handle for the calling thread.
    unsafe {
        let target = boost_priority()?;
        let h = GetCurrentThread();
        let old = boost_from(GetThreadPriority(h), target)?;
        if SetThreadPriority(h, target) != 0 {
            Some(old)
        } else {
            static FAILED: AtomicBool = AtomicBool::new(false);
            if !FAILED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    "subrender: SetThreadPriority({target}) failed: {}; critical-path boost skipped",
                    std::io::Error::last_os_error()
                );
            }
            None
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[inline]
fn restore_current_thread_priority(old: Option<i32>) {
    #[cfg(windows)]
    if let Some(old) = old {
        // SAFETY: Win32 pseudo-handle for the calling thread.
        let ok = unsafe { SetThreadPriority(GetCurrentThread(), old) } != 0;
        if !ok {
            static FAILED: AtomicBool = AtomicBool::new(false);
            if !FAILED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    "subrender: restoring thread priority {old} failed: {}",
                    std::io::Error::last_os_error()
                );
            }
        }
    }
    #[cfg(not(windows))]
    let _ = old;
}

/// What a worker is about to run.
/// `light`: 0 = other, 1 = Part A / A1, 2 = Part B, 3 = Part C, 4 = lighting unsplit, 5 = Part A2 (4-way).
/// `p11`:   0 = other, 1 = P11 Part A, 2 = P11 Part B, 3 = P11 unsplit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ExecKind {
    light: u8,
    p11: u8,
    rt_bvh: bool,
}

/// Classifies the phase a worker is about to run: the injected parts by
/// their static address, and Part A of either split only for the exact
/// instance injected this frame (taken here, so at most once). Any other
/// instance of the same phase function runs unsplit: it neither skips its
/// second half nor signals the split's waiters.
fn classify_exec_phase(phase: usize, fn_rva: usize, pid: u32) -> ExecKind {
    let mut kind = ExecKind::default();
    if phase == PART_A2_PHASE.addr() {
        kind.light = 5;
    } else if phase == PART_B_PHASE.addr() {
        kind.light = 2;
    } else if phase == PART_C_PHASE.addr() {
        kind.light = 3;
    } else if phase == P11_B_PHASE.addr() {
        kind.p11 = 2;
    } else if take_split_source(&LIGHT_SRC_PHASE, phase) {
        kind.light = 1;
    } else if take_split_source(&P11_SRC_PHASE, phase) {
        kind.p11 = 1;
    } else if fn_rva == 0x015B_4AA0 {
        kind.light = 4;
    } else if fn_rva == 0x0125_8AD0 {
        kind.p11 = 3;
    } else if pid == 0x4E && fn_rva == 0x0093_CD10 {
        kind.rt_bvh = true;
    }
    kind
}

/// The `LIGHT_IN_FLIGHT` / `P11_IN_FLIGHT` bit of a split part (0 if none).
fn split_part_bits(kind: ExecKind) -> (u32, u32) {
    let light = match kind.light {
        1 => LIGHT_PART_A,
        2 => LIGHT_PART_B,
        3 => LIGHT_PART_C,
        5 => LIGHT_PART_A2,
        _ => 0,
    };
    let p11 = match kind.p11 {
        1 => P11_PART_A,
        2 => P11_PART_B,
        _ => 0,
    };
    (light, p11)
}

/// Replaces `0x43c430f: call 0x43c4370` in the subrender worker loop so the
/// critical-path lighting phase (`Part A1/A2/B`) and RT BVH phase (`phase=78`)
/// run at the boost priority (`THREAD_PRIORITY_ABOVE_NORMAL` by default), track
/// split roles / profiling cleanly, release each split part's in-flight bit
/// after its last signal, and feed the live dynamic EMA LPT table.
extern "system" fn lpt_exec_task(task: usize, gctx: usize, async_ctx: usize) -> u64 {
    let base = LPT_BASE.load(Ordering::Relaxed);
    let mut kind = ExecKind::default();
    let mut ema_slot: Option<usize> = None;
    if task != 0 && base != 0 {
        // SAFETY: `task` is a live record in `[0x9c3be60..]`; `[task]` is the phase object.
        unsafe {
            let phase = (task as *const usize).read();
            if phase != 0 {
                let fn_ptr = ((phase + 0x08) as *const usize).read();
                let pid = ((phase + 0x1C) as *const u32).read();
                kind = classify_exec_phase(phase, fn_ptr.wrapping_sub(base), pid);
                ema_slot = Some(match (kind.light, kind.p11) {
                    (1, _) => EMA_LIGHT_A,
                    (_, 1) => EMA_P11_A,
                    _ => lpt_ema_slot(phase, base, fn_ptr, pid),
                });
            }
        }
    }
    let (light_kind, p11_kind, is_rt_bvh) = (kind.light, kind.p11, kind.rt_bvh);
    let (light_part, p11_part) = split_part_bits(kind);
    let is_lighting = light_kind != 0;
    let rt_boost = is_rt_bvh && rt_phase_boost_enabled();
    // The tier of the set this part belongs to, fixed when the set was injected.
    let tier = if light_part != 0 { LIGHT_TIER.load(Ordering::Acquire) } else { 0 };
    let is_4way = tier == 4;
    let prev_prio = if rt_boost || (is_lighting && lighting_boost_enabled() && light_kind != 3) {
        boost_current_thread_priority()
    } else {
        None
    };

    if is_lighting {
        let tls_role = match light_kind {
            1 => 1,
            2 => 2,
            3 => 3,
            5 => 4,
            _ => 0,
        };
        TLS_LIGHT_ROLE.with(|c| c.set(tls_role));
        TLS_LIGHT_TIER.with(|c| c.set(tier));
        TLS_LIGHT_EPOCH.with(|c| c.set(SPLIT_EPOCH.load(Ordering::Acquire)));
    } else if p11_kind != 0 {
        if p11_kind == 1 {
            // `subrender_exec_task` runs right after `0x43c42f1` cleared `dep_sem`.
            p11_signal_ready();
        } else if p11_kind == 2 {
            p11_wait_ready();
        }
        let p11_role = if p11_kind == 1 || p11_kind == 2 { p11_kind } else { 0 };
        TLS_P11_ROLE.with(|c| c.set(p11_role));
    }

    let track_ema = ema_slot.is_some() && matches!(lpt_mode(), LptMode::Dynamic | LptMode::All);
    let t0 = if track_ema || ((is_lighting || p11_kind != 0) && lighting_prof_enabled()) {
        light_prof_now_us()
    } else {
        0
    };

    if light_kind == 2 {
        TLS_B_BLOCKED_US.with(|wait| wait.set(0));
    } else if light_kind == 3 {
        TLS_C_BLOCKED_US.with(|wait| wait.set(0));
    }

    // SAFETY: `base + 0x43c4370` is `subrender_exec_task`.
    let exec: extern "system" fn(usize, usize, usize) -> u64 = unsafe { std::mem::transmute(base + 0x43C_4370) };
    let res = exec(task, gctx, async_ctx);

    let dt = if t0 != 0 { light_prof_now_us().saturating_sub(t0) } else { 0 };
    if track_ema
        && let Some(slot) = ema_slot
    {
        // Exclude condvar sync wait from LPT's work-duration EMA; otherwise a
        // waiting Part B or Part C looks heavier than Part A2 and gets hoisted
        // ahead of its producer in a self-reinforcing convoy.
        let blocked = match light_kind {
            2 => TLS_B_BLOCKED_US.with(Cell::get),
            3 => TLS_C_BLOCKED_US.with(Cell::get),
            _ => 0,
        };
        let elapsed = dt.saturating_sub(blocked);
        lpt_ema_update(slot, elapsed.min(u64::from(u32::MAX)) as u32);
    }

    if is_lighting {
        // Deadlock-proof safety net: if Part A/A2 or Part B exits by any path, always unblock waiters.
        if (light_kind == 1 && !is_4way) || light_kind == 5 {
            light_signal_part_a_done();
        } else if light_kind == 2 {
            light_signal_part_b_done();
        }
        TLS_LIGHT_ROLE.with(|c| c.set(0));
        TLS_LIGHT_TIER.with(|c| c.set(0));
        if light_part != 0 {
            // Last: every signal of this part is out, so the next frame may
            // reuse the static phases and reset the sync state.
            release_split_part(&LIGHT_IN_FLIGHT, light_part);
        }

        if lighting_prof_enabled() && dt >= 1000 {
            if light_kind == 5 {
                LIGHT_PROF_A2_US.fetch_add(dt, Ordering::Relaxed);
            } else if light_kind == 2 {
                LIGHT_PROF_B_US.fetch_add(dt, Ordering::Relaxed);
            } else if light_kind == 3 {
                LIGHT_PROF_C_US.fetch_add(dt, Ordering::Relaxed);
            } else {
                LIGHT_PROF_A_US.fetch_add(dt, Ordering::Relaxed);
                let fr = LIGHT_PROF_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
                if fr % 120 == 0 {
                    let a_ms = LIGHT_PROF_A_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let a2_ms = LIGHT_PROF_A2_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let b_ms = LIGHT_PROF_B_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let c_ms = LIGHT_PROF_C_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let wb_ms = LIGHT_PROF_B_WAIT_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let wc_ms = LIGHT_PROF_C_WAIT_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    tracing::info!(
                        "LIGHTING_SPLIT_PROF (120fr): partA1={a_ms:.2}ms partA2={a2_ms:.2}ms partB={b_ms:.2}ms(wait={wb_ms:.2}ms) partC={c_ms:.2}ms(wait4e={wc_ms:.2}ms)"
                    );
                }
            }
        }
    } else if p11_kind != 0 {
        if p11_kind == 1 {
            p11_signal_ready();
        }
        TLS_P11_ROLE.with(|c| c.set(0));
        if p11_part != 0 {
            release_split_part(&P11_IN_FLIGHT, p11_part);
        }
        if lighting_prof_enabled() && dt >= 500 {
            if p11_kind == 2 {
                P11_PROF_B_US.fetch_add(dt, Ordering::Relaxed);
            } else {
                P11_PROF_A_US.fetch_add(dt, Ordering::Relaxed);
                let fr = P11_PROF_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
                if fr % 120 == 0 {
                    let a_ms = P11_PROF_A_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    let b_ms = P11_PROF_B_US.swap(0, Ordering::Relaxed) as f64 / 120_000.0;
                    tracing::info!("P11_SPLIT_PROF (120fr): p11A={a_ms:.2}ms p11B={b_ms:.2}ms");
                }
            }
        }
    }
    restore_current_thread_priority(prev_prio);
    if TLS_DYN_HOISTED.with(|c| c.replace(false)) {
        release_credit(&ACTIVE_DYN_HOISTED);
    }
    res
}

/// Installs the Dynamic LPT scheduler, 4-way Lighting split, P11 split, and
/// RT P78 / Lighting priority boost on retail `1.0.2.1`. Every feature group
/// pre-verifies all its byte signatures before patching any site and fails
/// closed cleanly on any mismatch.
fn install_lpt_scheduler(blake3_hex: &str, s: &Subrender, base: usize, threads: usize) {
    if !is_retail_1_0_2_1(blake3_hex, s.run_phases) {
        tracing::info!("subrender LPT/splits: skipping (build is not byte-verified retail 1.0.2.1)");
        return;
    }
    let mode = lpt_mode();
    let want_lpt = mode != LptMode::Off;
    let want_light_split = lighting_split_enabled();
    let want_p11_split = p11_split_enabled();
    let want_light_boost = lighting_boost_enabled();
    let want_rt_boost = rt_phase_boost_enabled();
    let want_exec = want_lpt || want_light_split || want_p11_split || want_light_boost || want_rt_boost || lighting_prof_enabled();
    if !want_exec {
        tracing::info!("subrender LPT/splits: all features disabled by environment");
        return;
    }

    LPT_THREADS.store(threads as u32, Ordering::Relaxed);
    LPT_BASE.store(base, Ordering::Release);
    let tls_ok = match larp_loader::title_tls_index() {
        Some(tls_idx) => {
            TITLE_TLS_INDEX.store(tls_idx as usize, Ordering::Release);
            true
        }
        None => false,
    };
    LIGHT_MARKER_TARGET.store(base + 0x0036_9A50, Ordering::Release);
    LIGHT_5120_TARGET.store(base + 0x050C_CB70, Ordering::Release);
    LIGHT_63B4_TARGET.store(base + 0x052D_22E0, Ordering::Release);
    LIGHT_3F_RESUME.store(base + SITE_LIGHT_3F.rva + 5, Ordering::Release);
    LIGHT_5120_RESUME.store(base + SITE_LIGHT_5120.rva + 5, Ordering::Release);
    LIGHT_49_RESUME.store(base + SITE_LIGHT_49.rva + 5, Ordering::Release);
    LIGHT_63B4_RESUME.store(base + SITE_LIGHT_63B4.rva + 5, Ordering::Release);
    P11_58_RESUME.store(base + SITE_P11_58.rva + 5, Ordering::Release);
    P11_6D_RESUME.store(base + SITE_P11_6D.rva + 5, Ordering::Release);

    let call = |f: usize| SiteHook::Call(f);
    let jump = |f: usize| SiteHook::Jump(f);

    // SAFETY: image is retail `1.0.2.1` mapped at `base`, before any title thread runs.
    // Every group pre-verifies all expected bytes before patching any site and
    // is placed whole or not at all (`install_sites`).
    unsafe {
        // 1. Exec wrapper (feeds live EMA, thread priority boosts, and split TLS roles).
        let exec_ok = match install_sites(base, &[(SITE_EXEC, call(lpt_exec_task as *const () as usize))]) {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!("subrender LPT: exec hook not placed, disabling LPT/boosts/splits: {e}");
                false
            }
        };

        // 2. Wave-level LPT reordering + dynamic ready-aware worker pop. The
        //    credits hoisted tasks take are released by the exec wrapper, so
        //    without it no wave hook goes in.
        let mut lpt_wave_ok = false;
        if want_lpt && exec_ok {
            match install_sites(
                base,
                &[
                    (SITE_LOCK, call(lpt_lock_and_wake as *const () as usize)),
                    (SITE_WAKE, call(lpt_defer_wake as *const () as usize)),
                ],
            ) {
                Ok(()) => lpt_wave_ok = true,
                Err(e) => tracing::warn!("subrender LPT: wave hooks not placed, falling back to FIFO: {e}"),
            }
        } else if want_lpt {
            tracing::warn!("subrender LPT: exec hook missing, wave hooks not placed (FIFO)");
        }

        if lpt_wave_ok {
            match install_sites(base, &[(SITE_POP_LOCK, call(lpt_worker_lock_and_pick as *const () as usize))]) {
                Ok(()) => CREDIT_HOOKS_READY.store(true, Ordering::Release),
                Err(e) => tracing::warn!("subrender LPT: worker pop-lock hook not placed: {e}"),
            }
        }

        // 3. Phase splitting prerequisites: `run_phases` detour, `lpt_exec_task`
        //    hook, known title TLS index, and byte-verified `safe_free_phase`.
        let splits_eligible = exec_ok && tls_ok && RUN_PHASES.load(Ordering::Acquire) != 0;
        let free_ok = if splits_eligible && (want_light_split || want_p11_split) {
            match verify_byte_checks(base, &FREE_PHASE_CHECKS) {
                Ok(()) => match larp_loader::detour(
                    base + FREE_PHASE_RVA,
                    &FREE_PHASE_ENTRY,
                    &[],
                    safe_free_phase as *const () as usize,
                    &ORIG_FREE_PHASE,
                ) {
                    Ok(()) => true,
                    Err(e) => {
                        tracing::warn!("subrender splits: safe_free_phase detour failed, splits disabled: {e}");
                        false
                    }
                },
                Err(e) => {
                    tracing::warn!("subrender splits: free_phase signature check failed, splits disabled: {e}");
                    false
                }
            }
        } else {
            false
        };

        // 4. Lighting split (2-way -> 3-way -> 4-way). Each tier is verified
        //    and placed whole or not at all; a later tier failing leaves the
        //    earlier, complete tiers in use. The split stubs are entered by
        //    `jmp` (CET shadow-stack balanced, see the stubs' comment).
        if free_ok && want_light_split {
            let two_way = verify_byte_checks(base, &LIGHT_2WAY_TARGET_CHECKS)
                .and_then(|()| verify_tls_load_check(base, &LIGHT_49_TARGET_CHECK))
                .and_then(|()| {
                    install_sites(
                        base,
                        &[
                            (SITE_LIGHT_3F, jump(larp_light_at_3f as *const () as usize)),
                            (SITE_LIGHT_47, call(light_at_47 as *const () as usize)),
                            (SITE_LIGHT_49, jump(larp_light_at_49 as *const () as usize)),
                            (SITE_LIGHT_49B, call(light_at_49b as *const () as usize)),
                            (SITE_LIGHT_4E, call(light_at_4e as *const () as usize)),
                        ],
                    )
                });
            match two_way {
                Ok(()) => {
                    SPLIT_INSTALLED.store(true, Ordering::Release);
                    let mut three_way_ok = false;
                    let mut four_way_ok = false;
                    if lighting_split_3way_enabled() {
                        let three_way = verify_byte_checks(base, &LIGHT_3WAY_TARGET_CHECKS).and_then(|()| {
                            install_sites(
                                base,
                                &[
                                    (SITE_LIGHT_48, call(light_at_48 as *const () as usize)),
                                    (SITE_LIGHT_63B4, jump(larp_light_at_63b4 as *const () as usize)),
                                ],
                            )
                        });
                        match three_way {
                            Ok(()) => {
                                SPLIT_3WAY_INSTALLED.store(true, Ordering::Release);
                                three_way_ok = true;
                            }
                            Err(e) => tracing::warn!("lighting split: 3-way not placed ({e}); falling back to 2-way"),
                        }
                    }
                    if three_way_ok && lighting_split_4way_enabled() {
                        let four_way = verify_byte_checks(base, &LIGHT_4WAY_TARGET_CHECKS).and_then(|()| {
                            install_sites(base, &[(SITE_LIGHT_5120, jump(larp_light_at_5120 as *const () as usize))])
                        });
                        match four_way {
                            Ok(()) => {
                                SPLIT_4WAY_INSTALLED.store(true, Ordering::Release);
                                four_way_ok = true;
                            }
                            Err(e) => tracing::warn!("lighting split: 4-way not placed ({e}); falling back to 3-way"),
                        }
                    }
                    tracing::info!(
                        "lighting split: installed (3-way={three_way_ok} 4-way={four_way_ok} sync={:?}: A1=0x3e..0x15b511b, A2=0x15b5120..0x48, B=0x49..0x4b, C=0x15b63ab..0x53)",
                        lighting_3way_sync(),
                    );
                }
                Err(e) => tracing::warn!("lighting split: not placed, falling back to unsplit: {e}"),
            }
        }

        // 5. Phase 11 split (verified and placed whole or not at all).
        if free_ok && want_p11_split {
            let p11 = verify_byte_checks(base, &P11_TARGET_CHECKS).and_then(|()| {
                install_sites(
                    base,
                    &[
                        (SITE_P11_58, jump(larp_p11_at_58 as *const () as usize)),
                        (SITE_P11_6D, jump(larp_p11_at_6d as *const () as usize)),
                    ],
                )
            });
            match p11 {
                Ok(()) => {
                    P11_SPLIT_INSTALLED.store(true, Ordering::Release);
                    tracing::info!("phase=11 split: installed (Part A=0x58..0x6c, Part B=0x6d..0x6f)");
                }
                Err(e) => tracing::warn!("phase=11 split: not placed, falling back to unsplit: {e}"),
            }
        }

        tracing::info!(
            "subrender LPT: mode={mode:?} wave_lpt={lpt_wave_ok} dyn_pop={} workers={threads} lighting_boost={want_light_boost} rt_p78_boost={want_rt_boost}",
            CREDIT_HOOKS_READY.load(Ordering::Relaxed) && lpt_dynamic_pop_enabled(),
        );
    }
}

/// How a verified 5-byte `E8 rel32` call site is hooked.
#[derive(Clone, Copy, Debug)]
enum SiteHook {
    /// Still a call, now to this function, which stands in for the callee
    /// at this site (same signature) and returns with `ret`.
    Call(usize),
    /// A `jmp` to this stub in place of the call: no return address is
    /// pushed (nor a shadow-stack entry). The stub makes the original call
    /// itself and jumps back to the site + 5, or jumps elsewhere in the
    /// title as a split part's redirect.
    Jump(usize),
}

/// Writes one hook over a verified call site.
///
/// # Safety
/// As [`install_sites`].
unsafe fn place_site(base: usize, site: &CallSitePatch, hook: SiteHook) -> Result<(), larp_loader::DetourError> {
    let at = base + site.rva;
    match hook {
        // SAFETY: as this function's contract.
        SiteHook::Call(f) => unsafe { larp_loader::call_site(at, &site.expected, f) },
        // `replace` writes `jmp rel32` (through a relay of its own when the
        // stub is out of reach) over exactly these five bytes after
        // comparing them: one whole instruction that no branch enters but at
        // its first byte, never run again, which is all it needs. The
        // jumped-to stub replays the call.
        // SAFETY: as this function's contract.
        SiteHook::Jump(f) => unsafe { larp_loader::replace(at, &site.expected, f) },
    }
}

/// Puts the original call back over a site placed by [`place_site`].
///
/// # Safety
/// As [`install_sites`]; the site holds what `place_site` wrote.
unsafe fn restore_site(base: usize, site: &CallSitePatch) -> Result<(), larp_loader::DetourError> {
    let at = base + site.rva;
    // SAFETY: the five bytes `place_site` wrote, in mapped code.
    let now: [u8; 5] = unsafe { std::ptr::read_unaligned(at as *const [u8; 5]) };
    // SAFETY: as this function's contract.
    unsafe { larp_loader::patch(at, &now, &site.expected) }
}

/// Places every hook of one feature tier, or none: all its call sites are
/// verified before the first write, and if one cannot be placed (no relay
/// room in reach, protection) those already placed are restored to the
/// title's call. A restore that itself fails is logged: those hooks then
/// stay and pass straight through, as no split role or tier flag of a tier
/// that was not installed is ever set.
///
/// # Safety
/// `base` is the mapped retail image the sites are for, and no title thread
/// runs yet (hooks go in before the title runs).
unsafe fn install_sites(base: usize, sites: &[(CallSitePatch, SiteHook)]) -> Result<(), String> {
    let checks: Vec<CallSitePatch> = sites.iter().map(|&(site, _)| site).collect();
    // SAFETY: as this function's contract.
    unsafe { verify_call_sites(base, &checks)? };
    for (n, (site, hook)) in sites.iter().enumerate() {
        // SAFETY: verified above; as this function's contract.
        if let Err(e) = unsafe { place_site(base, site, *hook) } {
            for (placed, _) in sites[..n].iter().rev() {
                // SAFETY: placed above by `place_site`.
                if let Err(undo) = unsafe { restore_site(base, placed) } {
                    tracing::error!(
                        "subrender: {} at title+{:#x} could not be restored ({undo}); it stays as a pass-through hook",
                        placed.name,
                        placed.rva,
                    );
                }
            }
            return Err(format!("{} at title+{:#x}: {e}", site.name, site.rva));
        }
    }
    Ok(())
}

/// The function of `reset` as it was.
static RESET: AtomicUsize = AtomicUsize::new(0);

/// In place of the function that sets every element of an array to -1: the
/// function, then the same for the added threads' elements.
extern "system" fn reset(a: usize, b: usize, c: usize, d: usize) -> u64 {
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(RESET.load(Ordering::Acquire)) };
    let result = original(a, b, c, d);
    if let Some(live) = LIVE.get() {
        let i = live.table.reset.1;
        let stride = live.table.tables[i].stride;
        // SAFETY: elements of an array of ours.
        live.added_elements(i, |element, _| unsafe { std::ptr::write_bytes(element as *mut u8, 0xFF, stride) });
    }
    result
}

/// After call `k` of `built`, whose rcx was `first`: the same for each
/// added thread's element, which lies as far behind the build's last as
/// its index says.
fn built(first: usize, k: usize) {
    let Some(live) = LIVE.get() else { return };
    let built = &live.table.built[k];
    let (count, _) = elements(built.by, 0);
    let rel = i32::from_le_bytes([built.call.bytes[1], built.call.bytes[2], built.call.bytes[3], built.call.bytes[4]]);
    let callee = (live.base + built.call.rva + 5).wrapping_add_signed(rel as isize);
    for &row in built.rows {
        let last = first.wrapping_add_signed(row);
        for (k, &index) in live.added.iter().enumerate() {
            let added = match built.into {
                Some(table) => live.homes[table] + element(built.by, k, index) * built.stride,
                None => last + (element(built.by, k, index) - (count - 1)) * built.stride,
            };
            // SAFETY: an element of an array of ours, or of an object the
            // title allocated as long as `grown` says; the function is the
            // one the title's call names, which takes the element only.
            unsafe {
                match built.act {
                    Act::Call => {
                        let call: extern "system" fn(usize) -> usize = std::mem::transmute(callee);
                        call(added);
                    }
                    Act::Copy => std::ptr::copy_nonoverlapping(last as *const u8, added as *mut u8, built.stride),
                }
            }
        }
    }
}

/// The functions that make and that refresh the slots' viewports, as they
/// were.
static VIEWPORTS_CREATE: AtomicUsize = AtomicUsize::new(0);
static VIEWPORTS_REFRESH: AtomicUsize = AtomicUsize::new(0);

/// The added threads' viewports of the table of seven: allocated if the
/// build's last is and they are not, and its bytes.
fn slot_viewports() {
    let Some(live) = LIVE.get() else { return };
    let v = &live.table.slot_viewports;
    let table = live.homes[v.table] as *mut usize;
    // SAFETY: the table of ours, as long as the highest index needs; the
    // title's allocator, on a thread of the title's.
    unsafe {
        let last = table.add(BUILT + 1).read();
        if last == 0 {
            return;
        }
        let allocate: extern "system" fn(usize) -> usize = std::mem::transmute(live.base + v.allocate);
        for &index in live.added {
            // A thread's slot, and the one after it.
            for entry in [index as usize + 1, index as usize + 2] {
                let mut viewport = table.add(entry).read();
                if viewport == 0 {
                    viewport = allocate(v.size);
                    if viewport == 0 {
                        continue;
                    }
                }
                std::ptr::copy_nonoverlapping(last as *const u8, viewport as *mut u8, v.size);
                table.add(entry).write(viewport);
            }
        }
    }
}

extern "system" fn viewports_create(a: usize, b: usize, c: usize, d: usize) -> u64 {
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(VIEWPORTS_CREATE.load(Ordering::Acquire)) };
    let result = original(a, b, c, d);
    slot_viewports();
    result
}

extern "system" fn viewports_refresh(a: usize, b: usize, c: usize, d: usize) -> u64 {
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> u64 = unsafe { std::mem::transmute(VIEWPORTS_REFRESH.load(Ordering::Acquire)) };
    let result = original(a, b, c, d);
    slot_viewports();
    result
}

/// The particle manager's three arrays at its end: (offset, bytes, fill).
fn particle_arrays(s: &Subrender) -> ([(usize, usize, u8); 3], usize) {
    let all = *s.added.iter().max().unwrap_or(&0) as usize + 1;
    let mut at = s.particles.size;
    let arrays = s.particles.arrays.map(|(_, stride, fill)| {
        let array = (at, all * stride, fill);
        at += (all * stride).next_multiple_of(8);
        array
    });
    (arrays, at.next_multiple_of(16))
}

/// The particle manager's constructor as it was.
static PARTICLES: AtomicUsize = AtomicUsize::new(0);

/// In place of the particle manager's constructor: the constructor, then
/// the arrays at the object's end filled as it fills the build's.
extern "system" fn particles(this: usize, b: usize, c: usize, d: usize) -> usize {
    // SAFETY: the address the detour stored, of the function's moved start.
    let original: extern "system" fn(usize, usize, usize, usize) -> usize = unsafe { std::mem::transmute(PARTICLES.load(Ordering::Acquire)) };
    let result = original(this, b, c, d);
    if let Some(live) = LIVE.get() {
        for (at, bytes, fill) in particle_arrays(live.table).0 {
            // SAFETY: the object is allocated as long as these arrays need.
            unsafe { std::ptr::write_bytes((this + at) as *mut u8, fill, bytes) };
        }
    }
    result
}

/// The async queue's length with an event for every slot.
fn async_queue_size(s: &Subrender) -> usize {
    (s.async_queue.events_at + (*s.added.iter().max().unwrap_or(&0) as usize + 2) * 8).next_multiple_of(16)
}

/// In place of the call of the async queue's constructor: the call, then
/// an event for every slot behind the build's six.
extern "system" fn async_queue(this: usize, b: usize, c: usize, d: usize) -> usize {
    let Some(live) = LIVE.get() else { return 0 };
    let q = &live.table.async_queue;
    let rel = i32::from_le_bytes([q.construct.bytes[1], q.construct.bytes[2], q.construct.bytes[3], q.construct.bytes[4]]);
    let target = (live.base + q.construct.rva + 5).wrapping_add_signed(rel as isize);
    // SAFETY: the constructor the title's call names, and its own maker of
    // these events; the object is allocated as long as the events need.
    unsafe {
        let constructor: extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(target);
        let result = constructor(this, b, c, d);
        let create: extern "system" fn() -> usize = std::mem::transmute(live.base + q.event_create);
        for slot in BUILT + 1..(async_queue_size(live.table) - q.events_at) / 8 {
            ((this + q.events_at + slot * 8) as *mut usize).write(create());
        }
        result
    }
}

/// `mov byte [rax + flag], 1` as the title has it, then the index byte:
/// the thread's number (sil) for the build's five, an added one's from
/// `added`, which are consecutive.
fn index_store_stub(s: &Subrender) -> Vec<u8> {
    let mut stub = s.index_store.old.to_vec();
    stub.extend([0x40, 0x80, 0xFE, BUILT as u8, 0x72, 0x04]); // cmp sil, 5; jb +4
    stub.extend([0x40, 0x80, 0xC6, s.added[0] - BUILT as u8]); // add sil, first - 5
    stub.extend([0x40, 0x88, 0xB0]); // mov [rax + index], sil
    stub.extend((s.index_at as u32).to_le_bytes());
    stub.push(0xC3);
    stub
}

/// `movzx r10d, byte [rax + index]` as the title has it, then the
/// thread's number from an added thread's index byte.
fn tag_stub(s: &Subrender) -> Vec<u8> {
    let mut stub = s.tag_index.old.to_vec();
    stub.extend([0x41, 0x80, 0xFA, s.added[0], 0x72, 0x04]); // cmp r10b, first; jb +4
    stub.extend([0x41, 0x83, 0xEA, s.added[0] - BUILT as u8]); // sub r10d, first - 5
    stub.push(0xC3);
    stub
}

/// Default recording-thread count when `LARP_SUBRENDER_WORKERS` is unset.
///
/// `most` (eight, as up to v0.7.2) once the effective title/frame pool has
/// eight or more logical processors (4C/8T, 6C/12T, 4P+4E or 6P+8E bound
/// pools, 8C/16T+). v0.7.3 used half the pool here (six on <= 12T), which
/// lengthened the render phases' critical path and raised `thin_wait_ms`
/// from ~5.5 to ~18.8 ms on 12T CPUs (#2486, #2301); deferred-list
/// translators are already sized at half the pool in `larp_gpu`. Only pools
/// under eight logical processors (e.g. 6C/6T, where eight recording threads
/// would really oversubscribe the cores) stay at `BUILT + 1`, so the title's
/// async-compute switch remains unchanged unless the user asks for `5`.
fn default_workers(most: usize, logical_frame_threads: usize) -> Option<usize> {
    if most <= BUILT {
        return None;
    }
    Some(if logical_frame_threads >= 8 { most } else { BUILT + 1 })
}

/// Parses `LARP_SUBRENDER_WORKERS` if set, otherwise returns [`default_workers`].
fn resolve_workers(asked: Option<&str>, most: usize, logical_frame_threads: usize) -> Option<usize> {
    let Some(text) = asked else {
        return default_workers(most, logical_frame_threads);
    };
    match text.trim().parse::<usize>() {
        Ok(n) if n <= BUILT => {
            if n < BUILT {
                tracing::warn!("recording threads: LARP_SUBRENDER_WORKERS={text} is below {BUILT}; clamping to {BUILT}");
            }
            None
        }
        Ok(n) if n > most => {
            tracing::warn!("recording threads: LARP_SUBRENDER_WORKERS={text} exceeds max {most}; clamping to {most}");
            (most > BUILT).then_some(most)
        }
        Ok(n) => Some(n),
        Err(_) => {
            let fallback = default_workers(most, logical_frame_threads);
            let shown = fallback.unwrap_or(BUILT);
            tracing::warn!("recording threads: LARP_SUBRENDER_WORKERS={text} is not a number ({BUILT} to {most}); using {shown}");
            fallback
        }
    }
}

/// The recording threads to run, if more than the build's: what
/// `LARP_SUBRENDER_WORKERS` asks for, else [`default_workers`] for the
/// effective title/frame processor pool.
fn asked(most: usize) -> Option<usize> {
    let logical = larp_hle::modules::placement::effective_frame_threads();
    resolve_workers(std::env::var("LARP_SUBRENDER_WORKERS").ok().as_deref(), most, logical)
}

/// Gives the title in the image at `base` the recording threads
/// [`asked`] says, if it is a build we have the table
/// for. Call before any other hook is placed (a detour's moved
/// instructions would keep an address this aims elsewhere) and before the
/// title runs.
pub fn recording_threads(blake3_hex: &str, base: usize) {
    let Some(s) = larp_game::hooks::hooks(blake3_hex).and_then(|h| h.subrender) else {
        tracing::warn!("hook: none for this build (recording threads); the title keeps its {BUILT}");
        return;
    };
    // Eight at most: a recording thread's context takes a bit of a byte.
    let Some(threads) = asked((BUILT + s.added.len().min(larp_loader::MAX_ADDED)).min(8)) else {
        install_lpt_scheduler(blake3_hex, s, base, BUILT);
        return;
    };
    let added = &s.added[..threads - BUILT];
    let Some(tls) = larp_loader::title_tls_index() else {
        tracing::warn!("recording threads: the title's TLS index is not known; the title keeps its {BUILT}");
        return;
    };
    let highest = *s.added.iter().max().unwrap_or(&0);

    // 1. The arrays.
    let moved: Vec<larp_loader::Moved> = s
        .tables
        .iter()
        .map(|t| larp_loader::Moved { rva: t.rva as u32, len: t.len as u32, room: room(t, highest) as u32, sites: t.sites, extra: t.extra, fields: t.fields })
        .collect();
    // SAFETY: the table is for this exact image (its hash), mapped at
    // `base`; no title code has run and no hook is placed.
    let homes = match unsafe { larp_loader::move_data(base, &moved) } {
        Ok(homes) => homes,
        Err(e) => {
            tracing::warn!("recording threads: the title's arrays not moved: {e}; the title keeps its {BUILT}");
            return;
        }
    };
    let sites: u32 = s.tables.iter().map(|t| t.sites).sum();
    tracing::debug!("hook: recording threads: {} arrays moved, {sites} instructions aimed at them", s.tables.len());
    let live = LIVE.get_or_init(|| Live { table: s, base, homes, added });
    for (i, t) in s.tables.iter().enumerate() {
        if t.fill == Fill::Ones {
            // SAFETY: elements of an array of ours.
            live.added_elements(i, |element, _| unsafe { std::ptr::write_bytes(element as *mut u8, 0xFF, t.stride) });
        }
    }

    match place(s, base, tls, threads) {
        Ok(replayed) => {
            install_lpt_scheduler(blake3_hex, s, base, threads);
            tracing::info!(
                "recording threads: {threads} (index bytes {added:?} for the added ones), {replayed} setters reach each; async compute off"
            );
        }
        Err(e) => tracing::warn!("recording threads: {e}; the title keeps its {BUILT}"),
    }
}

/// Steps 3 to 5, the count last: with any of them missing the title keeps
/// its five threads.
fn place(s: &'static Subrender, base: usize, tls: u32, threads: usize) -> Result<usize, String> {
    // SAFETY (every call below): the table is for this exact image (its
    // hash), mapped at `base`; each patch compares the bytes it replaces,
    // each detour decodes the function it is placed in, and no title code
    // runs yet.
    let patch = |what: &str, rva: usize, old: &[u8], new: &[u8]| unsafe {
        larp_loader::patch(base + rva, old, new).map_err(|e| format!("{what} at title+{rva:#x} not patched: {e}"))
    };
    let ends = |starts: &[usize]| -> Result<Vec<(usize, usize)>, String> {
        let rvas: Vec<u32> = starts.iter().map(|&f| f as u32).collect();
        unsafe { larp_loader::function_ends(base, &rvas) }
            .iter()
            .zip(starts)
            .map(|(end, &start)| end.map(|end| (base + start, base + end as usize)).ok_or(format!("title+{start:#x} is no function of the image")))
            .collect()
    };
    let detour = |what: &str, rva: usize, hook: usize, original: &AtomicUsize| -> Result<(), String> {
        let (start, end) = ends(&[rva])?[0];
        unsafe { larp_loader::detour_found(start, end, hook, original) }.map_err(|e| format!("{what} at title+{rva:#x} not placed: {e}"))
    };
    let with_last = |site: &larp_game::subrender::Site, last: &[u8]| -> Vec<u8> {
        let mut new = site.old.to_vec();
        let at = new.len() - last.len();
        new[at..].copy_from_slice(last);
        new
    };

    // 3. The setters.
    larp_loader::replay_bytes(tls, s.flag_at, s.index_at);
    let dirty = LIVE.get().map_or(0, |live| live.homes[s.dirty_words]);
    larp_loader::replay_dirty(std::array::from_fn(|row| dirty + s.tables[s.dirty_words].rows[row]));
    let starts: Vec<usize> = s.replay.iter().map(|&(start, _)| start).collect();
    let functions: Vec<(usize, usize, u32)> = ends(&starts)?.iter().zip(s.replay).map(|(&(start, end), &(_, dirty))| (start, end, dirty)).collect();
    let failed = unsafe { larp_loader::replay_install(&functions) };
    if let Some((at, e)) = failed.first() {
        return Err(format!("{} of {} setters not detoured, the first at {at:#x}: {e}", failed.len(), s.replay.len()));
    }

    // 5. Arrays inside objects, and elements the title constructs.
    let p = &s.particles;
    let (arrays, size) = particle_arrays(s);
    patch("the particle manager's size", p.alloc.rva, p.alloc.old, &with_last(&p.alloc, &(size as u32).to_le_bytes()))?;
    patch("the particle manager's size", p.free.rva, p.free.old, &with_last(&p.free, &(size as u32).to_le_bytes()))?;
    detour("the particle manager's constructor", p.constructor, particles as *const () as usize, &PARTICLES)?;
    for &(rva, array) in p.uses {
        patch("a particle array's offset", rva, &(p.arrays[array].0 as u32).to_le_bytes(), &(arrays[array].0 as u32).to_le_bytes())?;
    }
    let q = &s.async_queue;
    let size = (async_queue_size(s) as u32).to_le_bytes();
    patch("the async queue's size", q.alloc.rva, q.alloc.old, &with_last(&q.alloc, &size))?;
    patch("the async queue's size", q.free.rva, q.free.old, &with_last(&q.free, &size))?;
    unsafe { larp_loader::call_site(base + q.construct.rva, &q.construct.bytes, async_queue as *const () as usize) }
        .map_err(|e| format!("the async queue's constructor call not replaced: {e}"))?;
    for (k, b) in s.built.iter().enumerate() {
        unsafe { larp_loader::call_after(base + b.call.rva, &b.call.bytes, built, k) }
            .map_err(|e| format!("the call at title+{:#x} not replaced: {e}", b.call.rva))?;
    }
    for (site, size) in s.grown {
        patch("an object's size", site.rva, site.old, &with_last(site, &size.to_le_bytes()))?;
    }
    detour("the slot viewports' maker", s.slot_viewports.create, viewports_create as *const () as usize, &VIEWPORTS_CREATE)?;
    detour("the slot viewports' refresh", s.slot_viewports.refresh, viewports_refresh as *const () as usize, &VIEWPORTS_REFRESH)?;
    detour("the reset of an array", s.reset.0, reset as *const () as usize, &RESET)?;

    // 4. Counted or encoded by thread.
    unsafe { larp_loader::call_stub(base + s.tag_index.rva, s.tag_index.old, &tag_stub(s)) }
        .map_err(|e| format!("the waiter's tag at title+{:#x} not patched: {e}", s.tag_index.rva))?;
    unsafe { larp_loader::call_stub(base + s.index_store.rva, s.index_store.old, &index_store_stub(s)) }
        .map_err(|e| format!("the index byte's store at title+{:#x} not patched: {e}", s.index_store.rva))?;
    // Every rank the table of ours has an entry for; the title fills as
    // many as it has threads and the rest stay 0, which is what a rank
    // without an entry gets.
    for bound in &s.rank_bounds {
        patch("a rank bound", bound.rva, bound.old, &with_last(bound, &[(BUILT + s.added.len() - 1) as u8]))?;
    }
    let routines: [unsafe extern "C" fn(); 6] = [
        larp_track_load_first,
        larp_track_store_first,
        larp_track_clear_second,
        larp_track_load_second,
        larp_track_store_second,
        larp_track_clear_first,
    ];
    for (site, routine) in s.track_slots.iter().zip(routines) {
        // `jmp [rip]` and the routine's address: the title's call of the
        // stub goes on into the routine, which returns to the title.
        let mut stub = vec![0xFF, 0x25, 0, 0, 0, 0];
        stub.extend((routine as usize as u64).to_le_bytes());
        unsafe { larp_loader::call_stub(base + site.rva, site.old, &stub) }
            .map_err(|e| format!("a state record's slot at title+{:#x} not patched: {e}", site.rva))?;
    }
    let views: [unsafe extern "C" fn(); 2] = [larp_shadow_view_r12, larp_shadow_view_r15];
    for (site, routine) in s.shadow_views.iter().zip(views) {
        let mut stub = vec![0xFF, 0x25, 0, 0, 0, 0];
        stub.extend((routine as usize as u64).to_le_bytes());
        unsafe { larp_loader::call_stub(base + site.rva, site.old, &stub) }
            .map_err(|e| format!("a shadow map's view at title+{:#x} not patched: {e}", site.rva))?;
    }
    unsafe { larp_loader::call_after(base + s.track_made.rva, &s.track_made.bytes, track_made, 0) }
        .map_err(|e| format!("the state record's clearing at title+{:#x} not replaced: {e}", s.track_made.rva))?;
    patch("the contexts' slot mask", s.context_slots.rva, s.context_slots.old, &with_last(&s.context_slots, &[((1u32 << threads) - 1) as u8]))?;
    detour("frame_run_render_phases", s.run_phases, run_phases as *const () as usize, &RUN_PHASES)?;
    patch("async compute's switch", s.async_compute.rva, s.async_compute.old, &with_last(&s.async_compute, &[0]))?;
    patch("the count", s.count.rva, s.count.old, &with_last(&s.count, &(threads as u32).to_le_bytes()))?;
    Ok(s.replay.len())
}
