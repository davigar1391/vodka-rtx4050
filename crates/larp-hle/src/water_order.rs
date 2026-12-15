//! The order of the title's render-side water disturbers against their
//! per-frame rotation, build 1.0.2.1 only: `LARP_WATER_DISTURBER_ORDER`
//! (off by default, read once at start). With it on, foam and ripples on
//! small water bodies stop dropping out and doubling from frame to frame.
//! Any other build, or any checked byte that differs, places nothing.
//!
//! **What goes wrong.** The title keeps its water disturbers in two
//! managers (A at `0xA4DC080`, B `0x220760` above it), each with two
//! banks of records and a selector (a 0/1 toggle) naming the bank writers
//! append to; readers use the other one. Writers append through `0xED0890`,
//! reached from the router's tail jump at `0xED06AA`. Once a frame a job
//! worker rotates both managers (`0x395990`, through the thunk at
//! `0x395980`, some milliseconds after the engine's frame swap `0x8DE430`):
//! it flips both selectors and empties the new write banks, and returns
//! still holding both managers' locks, which the title releases later. The
//! render-side water pass (the call at `0xA8DE37` inside `0xA8DDE0`, which
//! submits through `0x8E0B50` at `0xAA453B`, `0xAA49ED` and `0xAA4B0A`) runs
//! on a recording thread before or after that rotation with nothing ordering
//! the two. Two things then break:
//!
//! 1. A pass that runs before its frame's rotation appends into the
//!    generation that is about to be published with the previous frame's
//!    records: that generation holds two frames, the next none.
//! 2. Inside one water pass the title reads the published bank's record
//!    count (`0x62B420`) once under the manager's lock (`0x62AEF0`) and then
//!    again at seven sites without it. A rotation between the reads hands
//!    the later ones another bank's count.
//!
//! **What this does.** (1) Records the water pass submits are copied (the
//! `0xB0` bytes `0xED0890` reads) into a per-thread set instead of being
//! appended. When the pass returns the set is committed under both
//! managers' locks, taken with the title's own lock routine in the order
//! the rotation takes them (A, then B): appended at once if its frame's
//! rotation has run and the current generation holds no other pass's set,
//! else kept (one set) and appended when the next rotation returns, while
//! it still holds both locks, so no newer set can overtake it. Every record
//! still goes through the title's own `0xED0890`, which accepts or refuses
//! it as it always does. (2) Inside `0xA8DDE0`, the count read under the
//! lock is kept per manager on the thread, and the unlocked reads after it
//! get that count. Outside the pass, or before its locked read, the title's
//! own count is returned.
//!
//! `LARP_WATER_DISTURBER_ORDER=probe` changes nothing: it places the same
//! hooks, lets every record and count take the title's path, and counts how
//! passes fall around rotations (generations closed with no pass or more
//! than one) and how often the unlocked count reads differ from the locked
//! one, so the race can be measured on any machine with the fix off.
//!
//! **Fallbacks, each counted on the `water order:` line (every 150 frame
//! swaps when a count changed).** The first record past `SET_CAP` (128) commits
//! the set as it stands (in order, under both locks) and leaves the rest of
//! the pass to the title. Sets before the first rotation, while rotations
//! have stopped (two swaps without one: loads, pauses), or while a set
//! already waits are appended at once, as the title would; a waiting set
//! found by a stall is appended first. A waiting set whose rotation came
//! late is still appended into the bank it opens, and one met by a rotation
//! that did not flip both selectors (something else rotated) is appended
//! there without claiming the generation. Lock ownership or reentry that
//! does not match the title's protocol, or a panic in a hook, turns the
//! switch off for the run, after which everything takes the title's path; a
//! set still waiting then is counted as dropped.
//!
//! Host-side ordering of the title's own code: no GDK counterpart.
//!
//! The switch stays opt-in until matched off/on runs show it on Windows
//! NVIDIA, Windows AMD and Linux/Proton, on the Series X and the Series S
//! profiles; then it becomes the default and the switch is removed.

use std::cell::{Cell, UnsafeCell};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release, SeqCst};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize};
use std::sync::{Mutex, MutexGuard};

/// BLAKE3 of build 1.0.2.1's image, the only build the offsets below describe.
const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_WATER_DISTURBER_ORDER";
/// The switch's words: the usual on and off words, and `probe`.
const WORDS: [&str; 9] = ["1", "on", "true", "yes", "0", "off", "false", "no", "probe"];

/// The two disturber managers, and offsets in each.
const MANAGERS: [usize; 2] = [0xa4dc080, 0xa6fc7e0];
/// The manager's guest lock: a 64-bit word whose high half is the owner's id.
const LOCK: usize = 0x40;
/// Which bank writers append to (0 or 1; readers use the other).
const SELECTOR: usize = 0x9d310;
/// Bank headers: capacity (u32) then count (u32), bank 0 and bank 1.
const BANKS: [usize; 2] = [0x2d2f0, 0x65300];
/// Bytes of a submitted record that `0xED0890` reads (its highest read is a
/// qword at `0xA0`).
const RECORD: usize = 0xb0;
/// Records one water pass may hold back; the first one past it commits the
/// set as it stands and the rest of the pass takes the title's path.
const SET_CAP: usize = 128;
/// In the title's thread-local block: the id its lock routine writes as the owner.
const GUEST_ID: usize = 0x1454;
/// Rotations are taken to have stopped once this many swaps pass without one.
const STALL_SWAPS: u64 = 2;
/// Frame swaps between two looks at the counts for the log line.
const LOG_EVERY_SWAPS: u64 = 150;

// The fields are read as atomics: each must sit at its size's alignment
// (the image base is page aligned, so the offsets carry it).
const _: () = {
    let mut i = 0;
    while i < MANAGERS.len() {
        assert!((MANAGERS[i] + LOCK).is_multiple_of(8));
        assert!((MANAGERS[i] + SELECTOR).is_multiple_of(4));
        assert!((MANAGERS[i] + BANKS[0] + 4).is_multiple_of(4));
        assert!((MANAGERS[i] + BANKS[1] + 4).is_multiple_of(4));
        i += 1;
    }
    assert!(GUEST_ID.is_multiple_of(4));
};

const PASS_FN: usize = 0x2623bd0;
const SUBMIT_FN: usize = 0x8e0b50;
const APPEND_FN: usize = 0xed0890;
const ROTATE_FN: usize = 0x395990;
const SWAP_FN: usize = 0x8de430;
const LOCK_FN: usize = 0x4b40;
const UNLOCK_FN: usize = 0x4d9dab0;
/// The water pass's caller, hooked whole: `push rbx; sub rsp, 20h`, no
/// RIP-relative operand. Its one argument is an integer in `ecx`.
const WATER_PASS_OUTER_FN: usize = 0xa8dde0;
const WATER_PASS_DISPLACED: [u8; 5] = [0x53, 0x48, 0x83, 0xec, 0x20];
/// The published bank's record count, `count(manager) -> i32`.
const COUNT_FN: usize = 0x62b420;
const COUNT_PROLOGUE: [u8; 9] = [0x56, 0x53, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xce];

/// A five-byte direct call (`E8`) or jump (`E9`) of the title's that a hook
/// takes over: where it is, its bytes, and the function they reach.
#[derive(Clone, Copy, Debug)]
struct Site {
    at: usize,
    bytes: [u8; 5],
    to: usize,
}

impl Site {
    /// Where the branch's 32-bit displacement takes it.
    const fn decoded(&self) -> usize {
        let b = self.bytes;
        let rel = i32::from_le_bytes([b[1], b[2], b[3], b[4]]);
        (self.at as i64 + 5 + rel as i64) as usize
    }
}

const fn call(at: usize, bytes: [u8; 5], to: usize) -> Site {
    Site { at, bytes, to }
}

/// The water pass.
const PASS_SITE: Site = call(0xa8de37, [0xe8, 0x94, 0x5d, 0xb9, 0x01], PASS_FN);
/// The pass's three submissions.
const SUBMIT_SITES: [Site; 3] = [
    call(0xaa453b, [0xe8, 0x10, 0xc6, 0xe3, 0xff], SUBMIT_FN),
    call(0xaa49ed, [0xe8, 0x5e, 0xc1, 0xe3, 0xff], SUBMIT_FN),
    call(0xaa4b0a, [0xe8, 0x41, 0xc0, 0xe3, 0xff], SUBMIT_FN),
];
/// The engine's frame swap.
const SWAP_SITE: Site = call(0x8de424, [0xe8, 0x07, 0x00, 0x00, 0x00], SWAP_FN);
/// Tail jumps: the router's into the append (`rcx` manager, `rdx` record),
/// the thunk's into the rotation (`rcx` manager A).
const ROUTE_TAIL: Site = call(0xed06aa, [0xe9, 0xe1, 0x01, 0x00, 0x00], APPEND_FN);
const ROTATE_TAIL: Site = call(0x395984, [0xe9, 0x07, 0x00, 0x00, 0x00], ROTATE_FN);
/// The count read under the manager's lock (in `0x62AE70`).
const COUNT_LOCKED_SITE: Site = call(0x62aef0, [0xe8, 0x2b, 0x05, 0x00, 0x00], COUNT_FN);
/// The count reads without it.
const COUNT_UNLOCKED_SITES: [Site; 7] = [
    call(0x62ad32, [0xe8, 0xe9, 0x06, 0x00, 0x00], COUNT_FN),
    call(0x88cf4a, [0xe8, 0xd1, 0xe4, 0xd9, 0xff], COUNT_FN),
    call(0x1534db0, [0xe8, 0x6b, 0x66, 0x0f, 0xff], COUNT_FN),
    call(0xaa3aaa, [0xe8, 0x71, 0x79, 0xb8, 0xff], COUNT_FN),
    call(0x1fe3b4e, [0xe8, 0xcd, 0x78, 0x64, 0xfe], COUNT_FN),
    call(0xd30f0e, [0xe8, 0x0d, 0xa5, 0x8f, 0xff], COUNT_FN),
    call(0xd30fcf, [0xe8, 0x4c, 0xa4, 0x8f, 0xff], COUNT_FN),
];

/// Every site a hook takes over.
fn sites() -> impl Iterator<Item = Site> {
    [PASS_SITE, SWAP_SITE, ROUTE_TAIL, ROTATE_TAIL, COUNT_LOCKED_SITE]
        .into_iter()
        .chain(SUBMIT_SITES)
        .chain(COUNT_UNLOCKED_SITES)
}

/// The lock routine's `mov rax, gs:[0x58]` at `0x4b52`, which
/// `larp_loader::tls::redirect` rewrites to `call thunk; nop4` whenever the
/// title image gets a nonzero TLS index.
const LOCK_TLS_LOAD_AT: usize = 0x4b52;
const LOCK_TLS_LOAD_RAW: [u8; 9] = [0x65, 0x48, 0x8b, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00];
const LOCK_TLS_LOAD_NOP4: [u8; 4] = [0x0f, 0x1f, 0x40, 0x00];

fn tls_load_matches(got: &[u8], redirected: bool) -> bool {
    if redirected {
        got.len() == LOCK_TLS_LOAD_RAW.len() && got[0] == 0xe8 && got[5..9] == LOCK_TLS_LOAD_NOP4
    } else {
        got == LOCK_TLS_LOAD_RAW
    }
}

/// The title's code that the offsets above describe, compared before
/// anything is written.
const VERIFY: [(usize, &[u8], &str); 16] = [
    (0x395980, &[0x48, 0x8b, 0x49, 0x38], "the rotation thunk's manager A"),
    (
        ROTATE_FN,
        &[0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xce, 0x48, 0x83, 0xc1, 0x40],
        "the rotation's lock of A",
    ),
    (0x3959b2, &[0x48, 0x8d, 0xbe, 0x60, 0x07, 0x22, 0x00], "the rotation's B = A + 0x220760"),
    (0x3959e0, &[0x8b, 0x81, 0x10, 0xd3, 0x09, 0x00], "the selector flip"),
    (0x395a15, &[0x48, 0x69, 0xc0, 0x10, 0x80, 0x03, 0x00], "the bank stride"),
    (
        0x395a1c,
        &[0x48, 0xc7, 0x84, 0x06, 0xf0, 0xd2, 0x02, 0x00, 0x00, 0x04, 0x00, 0x00],
        "the new write bank's reset",
    ),
    (
        0x395a30,
        &[0x89, 0xc8, 0xc1, 0xe9, 0x1f, 0x01, 0xc1, 0x83, 0xe1, 0xfe, 0x29, 0xc8, 0xc3],
        "the bank of a selector",
    ),
    (0xed08fb, &[0x48, 0x8d, 0x71, 0x40], "the append's lock at +0x40"),
    (0xed0921, &[0x42, 0x8b, 0x84, 0x37, 0xf4, 0xd2, 0x02, 0x00], "the append's count at +4"),
    (
        0xed0a40,
        &[0x8b, 0x48, 0x04, 0x8d, 0x51, 0x01, 0x48, 0x69, 0xc9, 0xe0, 0x00, 0x00, 0x00, 0x89, 0x50, 0x04],
        "the append's count increment",
    ),
    (LOCK_FN, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53], "the lock routine"),
    (
        0x4b5b,
        &[0x48, 0x89, 0xce, 0x48, 0x8b, 0x00, 0x8b, 0xb8, 0x54, 0x14, 0x00, 0x00],
        "the lock's owner id at TLS +0x1454",
    ),
    (
        0x4b70,
        &[0x48, 0x89, 0xd8, 0x48, 0xc1, 0xe8, 0x20, 0x39, 0xc7],
        "the lock owner in the high half",
    ),
    (UNLOCK_FN, &[0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a], "the unlock routine"),
    (COUNT_FN, &COUNT_PROLOGUE, "the count routine"),
    (WATER_PASS_OUTER_FN, &WATER_PASS_DISPLACED, "the water pass's caller"),
];

// ---------------------------------------------------------------------------
// The switch.

/// What the switch asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Mode {
    Off = 0,
    /// Order the writes and hold the counts steady.
    On = 1,
    /// Change nothing; count how the race falls.
    Probe = 2,
}

/// The mode a switch word names: an on word is [`Mode::On`], `probe` is
/// [`Mode::Probe`], anything else (unset, an off word) is [`Mode::Off`].
fn mode_of(word: Option<&str>) -> Mode {
    match word {
        Some(w) if w.eq_ignore_ascii_case("probe") => Mode::Probe,
        Some(w) if ["1", "on", "true", "yes"].iter().any(|on| w.eq_ignore_ascii_case(on)) => Mode::On,
        _ => Mode::Off,
    }
}

/// The mode the environment asks for (warns on a value none of [`WORDS`]).
fn asked_mode() -> Mode {
    mode_of(larp_core::switch::word(SWITCH, &WORDS))
}

// ---------------------------------------------------------------------------
// The writers' order, free of guest memory (unit-tested below).

/// What a pass's set does when the pass returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// Append now: the current generation is this pass's.
    Now,
    /// Keep it; append when the next rotation returns.
    Defer,
    /// Append now, as the title would.
    Native(Why),
    /// Rotations have stopped: append now, as the title would, after the
    /// waiting set when there was one (`flush_waiting`).
    Stalled { flush_waiting: bool },
}

/// Why a set takes the title's own order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    /// Before the first rotation.
    Unsynced,
    /// The set passed [`SET_CAP`] and was committed during the pass.
    Overflow,
    /// Another pass's set is already waiting.
    Extra,
    /// The switch went off while the pass ran.
    Off,
}

/// What a rotation's return does with the waiting set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rotated {
    Idle,
    /// Append the waiting set: it owns the generation this rotation opened.
    Replay,
    /// As [`Rotated::Replay`], for a rotation that came more than one swap
    /// after the set's pass began.
    ReplayStale,
    /// The selectors did not both flip (something else rotated): append the
    /// waiting set into the bank now open, without claiming the generation.
    FlushForeign,
}

/// What an overflow write inside a pass does under both managers' locks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OverflowWrite {
    /// The rotation count (generation) receiving this write.
    generation: u64,
    /// Rotations had stopped while an older set waited: append that
    /// waiting set before this pass's records.
    flush_waiting: bool,
}

/// The set that waits for the next rotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Waiting {
    pass: u64,
    /// Swap count when its pass began.
    began: u64,
}

/// One generation per rotation; at most one pass's set in each; at most
/// one set waiting.
#[derive(Debug)]
struct Ledger {
    rotations: u64,
    /// Swap count at the last rotation.
    rotated_at: u64,
    /// The pass that owns the current generation (0: none).
    owner: u64,
    waiting: Option<Waiting>,
    selectors: [u32; 2],
}

impl Ledger {
    const fn new() -> Self {
        Self { rotations: 0, rotated_at: 0, owner: 0, waiting: None, selectors: [0; 2] }
    }

    /// An overflowing pass is about to append directly into the bank now
    /// open at swap count `swaps`. If rotations have stopped while an older
    /// set waits, drains that waiter so it is appended before the new pass's
    /// records. Claims ownership of the current generation when it is live
    /// and unowned, and reports the generation that receives the write.
    fn overflow_write(&mut self, pass: u64, swaps: u64) -> OverflowWrite {
        if self.rotations == 0 {
            return OverflowWrite { generation: 0, flush_waiting: false };
        }
        if swaps >= self.rotated_at.saturating_add(STALL_SWAPS) {
            self.owner = 0;
            return OverflowWrite {
                generation: self.rotations,
                flush_waiting: self.waiting.take().is_some(),
            };
        }
        if self.owner == 0 {
            self.owner = pass;
        }
        OverflowWrite { generation: self.rotations, flush_waiting: false }
    }

    /// Pass `pass`, begun at swap count `began`, has returned at swap count
    /// `swaps` with a set (`overflow_gen`: when the pass overflowed and
    /// committed during the pass, the last generation that received a write).
    fn pass_end(&mut self, pass: u64, began: u64, swaps: u64, overflow_gen: Option<u64>) -> End {
        if self.rotations == 0 {
            return End::Native(Why::Unsynced);
        }
        if swaps >= self.rotated_at.saturating_add(STALL_SWAPS) {
            self.owner = 0;
            return End::Stalled { flush_waiting: self.waiting.take().is_some() };
        }
        if let Some(written) = overflow_gen {
            if written == self.rotations && self.owner == 0 {
                self.owner = pass;
            }
            return End::Native(Why::Overflow);
        }
        // A pass that began before its swap interval's rotation belongs to
        // the generation that rotation opens, never to the one still
        // current, even when that one is empty (else an early pass followed
        // by a late one leaves a generation empty).
        let early = self.rotated_at < began;
        if !early && (self.owner == 0 || self.owner == pass) {
            self.owner = pass;
            return End::Now;
        }
        if self.waiting.is_none() {
            self.waiting = Some(Waiting { pass, began });
            return End::Defer;
        }
        End::Native(Why::Extra)
    }

    /// The rotation has run at swap count `swaps`, leaving `selectors`.
    fn rotated(&mut self, swaps: u64, selectors: [u32; 2]) -> Rotated {
        let first = self.rotations == 0;
        let flipped = selectors[0] == self.selectors[0] ^ 1 && selectors[1] == self.selectors[1] ^ 1;
        self.rotations = self.rotations.saturating_add(1);
        self.rotated_at = swaps;
        self.selectors = selectors;
        self.owner = 0;
        let Some(waiting) = self.waiting.take() else {
            return Rotated::Idle;
        };
        if !first && !flipped {
            return Rotated::FlushForeign;
        }
        self.owner = waiting.pass;
        if swaps > waiting.began.saturating_add(1) { Rotated::ReplayStale } else { Rotated::Replay }
    }
}

// ---------------------------------------------------------------------------
// The probe's measure of the title's own order (unit-tested below).

/// Snapshot captured when a probed water pass begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ProbeOpen {
    /// Generation (`ProbeLedger::rotations`) active when the pass began; `0`
    /// means before the first rotation.
    generation: u64,
    /// Whether the pass began before its swap's rotation (`rotated_at < began`).
    early: bool,
}

/// How the passes fell around the rotations, in the title's own order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ProbeLedger {
    rotations: u64,
    rotated_at: u64,
    /// Passes that began in the current generation.
    passes_here: u64,
    passes: u64,
    records: u64,
    /// Non-split passes after their frame's rotation (the fix appends these at once).
    late: u64,
    /// Non-split passes before it (the fix holds these back).
    early: u64,
    /// Passes a rotation ran in the middle of.
    split: u64,
    /// Generations closed by a rotation one swap after the last.
    closed: u64,
    /// Of those, the ones where no pass or more than one began.
    anomalous: u64,
}

impl ProbeLedger {
    const fn new() -> Self {
        Self {
            rotations: 0,
            rotated_at: 0,
            passes_here: 0,
            passes: 0,
            records: 0,
            late: 0,
            early: 0,
            split: 0,
            closed: 0,
            anomalous: 0,
        }
    }

    /// A pass has begun at swap count `began`: counts it once in the
    /// generation it opened in so a rotation mid-pass does not leave that
    /// generation empty and double-count the next one, and records whether it
    /// began before its swap's rotation.
    fn pass_begin(&mut self, began: u64) -> ProbeOpen {
        if self.rotations == 0 {
            return ProbeOpen::default();
        }
        self.passes_here = self.passes_here.saturating_add(1);
        ProbeOpen { generation: self.rotations, early: self.rotated_at < began }
    }

    /// The pass described by `opened` has returned after submitting `records`.
    fn pass_end(&mut self, opened: ProbeOpen, records: u64) {
        self.passes = self.passes.saturating_add(1);
        self.records = self.records.saturating_add(records);
        if opened.generation == 0 {
            return;
        }
        if opened.generation != self.rotations {
            self.split = self.split.saturating_add(1);
        } else if opened.early {
            self.early = self.early.saturating_add(1);
        } else {
            self.late = self.late.saturating_add(1);
        }
    }

    /// The rotation has run at swap count `swaps`.
    fn rotated(&mut self, swaps: u64) {
        if self.rotations != 0 && swaps == self.rotated_at.saturating_add(1) {
            self.closed = self.closed.saturating_add(1);
            if self.passes_here != 1 {
                self.anomalous = self.anomalous.saturating_add(1);
            }
        }
        self.rotations = self.rotations.saturating_add(1);
        self.rotated_at = swaps;
        self.passes_here = 0;
    }
}

// ---------------------------------------------------------------------------
// The readers' counts, free of guest memory (unit-tested below).

/// One of the two disturber managers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Manager {
    A = 0,
    B = 1,
}

impl Manager {
    const BOTH: [Manager; 2] = [Manager::A, Manager::B];

    fn index(self) -> usize {
        self as usize
    }
}

/// The counts one thread's water pass has read under each manager's lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ReaderCache {
    /// A water pass is running on this thread.
    active: bool,
    staged: [Option<i32>; 2],
}

/// What an unlocked count read gives back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Read {
    value: i32,
    /// The pass had read this manager's count under its lock.
    hit: bool,
    /// ... and the title's count has changed since.
    tear: bool,
}

impl ReaderCache {
    const IDLE: Self = Self { active: false, staged: [None; 2] };
    const ENTERED: Self = Self { active: true, staged: [None; 2] };

    /// The count read under `manager`'s lock; a later one replaces it.
    fn record(&mut self, manager: Manager, count: i32) {
        if self.active {
            self.staged[manager.index()] = Some(count);
        }
    }

    /// An unlocked read of `manager`'s count that found `live`: the count
    /// read under the lock when there is one and `substitute` asks for it,
    /// else `live`.
    fn resolve(&self, manager: Manager, live: i32, substitute: bool) -> Read {
        match self.staged[manager.index()] {
            Some(staged) if self.active => Read {
                value: if substitute { staged } else { live },
                hit: true,
                tear: live != staged,
            },
            _ => Read { value: live, hit: false, tear: false },
        }
    }
}

// ---------------------------------------------------------------------------
// Counters (read by the log line).

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
enum Count {
    /// Pass sets ended under the locks.
    Sets,
    /// Records committed through the title's append.
    Records,
    /// Records the title's append refused (its bank was full).
    Rejected,
    Now,
    Deferred,
    /// Waiting sets appended at their rotation.
    Replayed,
    /// Waiting sets appended early: before a stalled pass's or by a foreign rotation.
    Recovered,
    Unsynced,
    Stalled,
    Overflow,
    Extra,
    /// Sets ended after the switch went off.
    AfterOff,
    Stale,
    Foreign,
    /// Waiting sets left when the switch went off (at most one).
    Dropped,
    ReaderHits,
    ReaderTears,
    Len,
}

/// A counter on a cache line of its own: they are written from several threads.
#[repr(align(64))]
struct Slot(AtomicU64);

static COUNTS: [Slot; Count::Len as usize] = [const { Slot(AtomicU64::new(0)) }; Count::Len as usize];

fn bump(c: Count) {
    bump_by(c, 1);
}

fn bump_by(c: Count, n: u64) {
    COUNTS[c as usize].0.fetch_add(n, Relaxed);
}

fn counted(c: Count) -> u64 {
    COUNTS[c as usize].0.load(Relaxed)
}

// ---------------------------------------------------------------------------
// Guest side.

/// The title image's base; stored before the first hook is placed.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Set once every hook is placed; cleared for the run when the title's
/// protocol is not as verified or a hook panics.
static ACTIVE: AtomicBool = AtomicBool::new(false);
static MODE: AtomicU8 = AtomicU8::new(Mode::Off as u8);
/// The water pass's caller as it was, for its detour.
static WATER_PASS_ORIG: AtomicUsize = AtomicUsize::new(0);
static PASSES: AtomicU64 = AtomicU64::new(0);
/// Frame swaps so far: a count compared between threads, which publishes
/// no data, so every access is `Relaxed`.
static SWAPS: AtomicU64 = AtomicU64::new(0);
/// The shared ledger has a set waiting (kept in step under both locks).
static HAS_WAITING: AtomicBool = AtomicBool::new(false);
/// The waiting set left when the switch went off has been counted.
static DROP_COUNTED: AtomicBool = AtomicBool::new(false);
static PROBE: Mutex<ProbeLedger> = Mutex::new(ProbeLedger::new());

/// A copy of one submitted record. The title's append reads it with
/// aligned 16-byte loads, so it is 16-byte aligned.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct Record([u8; RECORD]);

struct Entry {
    manager: Manager,
    record: Record,
}

const _: () = assert!(std::mem::align_of::<Record>() == 16);
const _: () = assert!(std::mem::offset_of!(Entry, record).is_multiple_of(16));

/// One pass's records, in submission order.
struct Set {
    pass: u64,
    began: u64,
    /// The set passed [`SET_CAP`] and was committed during the pass.
    overflow: bool,
    /// The last generation that received an overflow write during this pass.
    written_gen: Option<u64>,
    /// Never grows past [`SET_CAP`]: allocated once per buffer.
    entries: Vec<Entry>,
}

impl Set {
    fn new() -> Box<Self> {
        Box::new(Self {
            pass: 0,
            began: 0,
            overflow: false,
            written_gen: None,
            entries: Vec::with_capacity(SET_CAP),
        })
    }

    fn reset(&mut self, pass: u64, began: u64) {
        self.pass = pass;
        self.began = began;
        self.overflow = false;
        self.written_gen = None;
        self.entries.clear();
    }
}

thread_local! {
    /// The set of the pass open on this thread; taken out of the cell
    /// whenever it is worked on, so no reference into the cell lives across
    /// a call into the title.
    static STAGE: Cell<Option<Box<Set>>> = const { Cell::new(None) };
    /// A water pass is open on this thread.
    static OPEN: Cell<bool> = const { Cell::new(false) };
    /// The record the water pass is submitting on this thread right now.
    static INPUT: Cell<usize> = const { Cell::new(0) };
    /// Records the open pass submitted (the probe).
    static PROBE_RECORDS: Cell<u64> = const { Cell::new(0) };
    static READER_CACHE: Cell<ReaderCache> = const { Cell::new(ReaderCache::IDLE) };
}

/// The ledger and the buffer of the one waiting set, touched only by a
/// thread that owns both managers' guest locks.
struct State {
    ledger: Ledger,
    /// The waiting set while the ledger has one; otherwise an empty buffer.
    spare: Option<Box<Set>>,
}

struct SharedState(UnsafeCell<State>);

// SAFETY: the state is reached only through a `Shared` guard, which a
// thread holds only while it owns both managers' guest locks and has
// taken BUSY, so at most one guard exists at a time.
unsafe impl Sync for SharedState {}

static SHARED: SharedState = SharedState(UnsafeCell::new(State { ledger: Ledger::new(), spare: None }));
/// A guard is out: a reentry check, never a wait.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Exclusive access to [`SHARED`].
struct Shared {
    /// The guard stays on the thread that owns the locks.
    _not_send: PhantomData<*const ()>,
}

impl Shared {
    /// The guard, when the calling thread (guest id `id`) owns both
    /// managers' locks and no guard is out; otherwise turns the switch off
    /// for the run.
    fn enter(id: u32) -> Option<Self> {
        if !owns(Manager::A, id) || !owns(Manager::B, id) {
            latch_off("the title's manager locks are not held as verified");
            return None;
        }
        // Acquire: pairs with the Release store in `drop`, so this holder
        // sees what the previous one wrote to the state.
        if BUSY.swap(true, Acquire) {
            latch_off("its shared state was entered twice");
            return None;
        }
        Some(Self { _not_send: PhantomData })
    }

    /// The state, for as long as this borrow of the guard lasts; callers
    /// let it end before they call into the title.
    fn state(&mut self) -> &mut State {
        // SAFETY: this guard holds BUSY, so no other reference to the state
        // exists, and the borrow is tied to `&mut self`.
        unsafe { &mut *SHARED.0.get() }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let waiting = self.state().ledger.waiting.is_some();
        // SeqCst: this store, then the load of ACTIVE, against `latch_off`'s
        // store of ACTIVE, then its load of HAS_WAITING; one of the two sees
        // the other's store, so a set left waiting is counted.
        HAS_WAITING.store(waiting, SeqCst);
        if waiting && !ACTIVE.load(SeqCst) {
            count_dropped();
        }
        // Release: pairs with the Acquire swap in `enter`.
        BUSY.store(false, Release);
    }
}

/// Turns the switch off for the rest of the run (said once).
fn latch_off(why: &str) {
    // SeqCst: see `Shared::drop`.
    if ACTIVE.swap(false, SeqCst) {
        tracing::warn!(
            "water order: {why}; off for the rest of this run, every water disturber takes the title's own path (said once)"
        );
    }
    if HAS_WAITING.load(SeqCst) {
        count_dropped();
    }
}

/// Counts the waiting set the switch left behind when it went off: once,
/// since nothing appends a waiting set after that.
fn count_dropped() {
    if !DROP_COUNTED.swap(true, Relaxed) {
        bump(Count::Dropped);
        tracing::warn!(
            "water order: one held set of water disturbers was dropped when the switch went off; that frame may miss its ripples (said once)"
        );
    }
}

/// Runs a hook's own logic without letting a panic unwind into the
/// title's frames; a panic turns the switch off for the run.
fn guarded<R>(f: impl FnOnce() -> R) -> Option<R> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => Some(r),
        Err(_) => {
            latch_off("a hook panicked");
            None
        }
    }
}

type Title1 = unsafe extern "system" fn(usize) -> usize;
type Title2 = unsafe extern "system" fn(usize, usize) -> usize;
type Title4 = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
type CountFn = unsafe extern "system" fn(usize) -> i32;

fn base() -> usize {
    // Acquire: pairs with the Release store in `install`, made before any hook could run.
    BASE.load(Acquire)
}

fn manager(m: Manager) -> usize {
    base() + MANAGERS[m.index()]
}

/// Which manager `addr` is, if either.
fn manager_at(addr: usize) -> Option<Manager> {
    Manager::BOTH.into_iter().find(|&m| manager(m) == addr)
}

fn lock_of(m: Manager) -> usize {
    manager(m) + LOCK
}

/// Calls the title function at `rva` with the argument registers a hook received.
fn call4(rva: usize, a: usize, b: usize, c: usize, d: usize) -> usize {
    // SAFETY: `rva` is one of the title functions `checks` verified before
    // BASE was stored, called on the thread that reached the hook with the
    // registers it passed; none of them takes a vector or stack argument.
    unsafe { std::mem::transmute::<usize, Title4>(base() + rva)(a, b, c, d) }
}

fn call1(rva: usize, a: usize) -> usize {
    // SAFETY: as `call4`; the lock and unlock routines take one argument.
    unsafe { std::mem::transmute::<usize, Title1>(base() + rva)(a) }
}

/// The title's append of `record` to manager `m`'s write bank.
fn append(m: usize, record: usize) -> usize {
    // SAFETY: as `call4`; the append reads only `rcx` (manager) and `rdx`
    // (record), and `record` points at a whole, 16-byte aligned copy.
    unsafe { std::mem::transmute::<usize, Title2>(base() + APPEND_FN)(m, record) }
}

/// The title's count of manager `m`'s published bank.
fn count_of(m: usize) -> i32 {
    // SAFETY: as `call4`; the count reads only `rcx`.
    unsafe { std::mem::transmute::<usize, CountFn>(base() + COUNT_FN)(m) }
}

fn load_u32(addr: usize) -> u32 {
    // SAFETY: a 4-aligned field of the mapped image or of the title's
    // thread-local block (checked in `checks`); the title writes it from
    // other threads, so it is read as an atomic.
    unsafe { AtomicU32::from_ptr(addr as *mut u32) }.load(Relaxed)
}

fn load_u64(addr: usize) -> u64 {
    // SAFETY: as `load_u32`, 8-aligned (asserted on the offsets).
    unsafe { AtomicU64::from_ptr(addr as *mut u64) }.load(Relaxed)
}

fn selector(m: Manager) -> u32 {
    load_u32(manager(m) + SELECTOR)
}

/// How many records manager `m`'s write bank holds.
fn write_count(m: Manager) -> u32 {
    load_u32(manager(m) + BANKS[(selector(m) & 1) as usize] + 4)
}

/// The guest owner id of this thread, as the title's lock routine writes
/// it; 0 when this thread has no title TLS block (never owns a lock).
fn guest_id() -> u32 {
    larp_loader::title_tls_block().map_or(0, |block| load_u32(block + GUEST_ID))
}

/// The calling thread (guest id `id`) owns `m`'s lock.
fn owns(m: Manager, id: u32) -> bool {
    id != 0 && id != u32::MAX && (load_u64(lock_of(m)) >> 32) as u32 == id
}

/// Both managers' guest locks, taken A then B (the order the rotation takes
/// them) through the title's own lock routine, and released B then A, also
/// when a panic unwinds.
struct TitleLocks(());

impl TitleLocks {
    fn take() -> Self {
        call1(LOCK_FN, lock_of(Manager::A));
        call1(LOCK_FN, lock_of(Manager::B));
        Self(())
    }
}

impl Drop for TitleLocks {
    fn drop(&mut self) {
        call1(UNLOCK_FN, lock_of(Manager::B));
        call1(UNLOCK_FN, lock_of(Manager::A));
    }
}

/// Appends one record through the title's own append; counts if the title
/// refused it. The caller owns both managers' locks.
fn append_checked(m: Manager, record: usize) {
    let before = write_count(m);
    append(manager(m), record);
    if write_count(m) == before {
        bump(Count::Rejected);
    }
}

/// Appends one overflowing record and counts it. The caller owns both locks.
fn commit_one(m: Manager, record: usize) {
    append_checked(m, record);
    bump(Count::Records);
}

/// Appends a set, in order, through the title's own append; counts what it
/// refused. The caller owns both managers' locks.
fn commit(set: &Set) {
    for entry in &set.entries {
        append_checked(entry.manager, entry.record.0.as_ptr() as usize);
    }
    bump_by(Count::Records, set.entries.len() as u64);
}

/// Appends the waiting set the ledger has just let go of, leaving its
/// buffer empty in the state. The caller owns both locks.
fn flush_spare(shared: &mut Shared) {
    let Some(mut waiting) = shared.state().spare.take() else {
        return;
    };
    commit(&waiting);
    waiting.entries.clear();
    shared.state().spare = Some(waiting);
}

fn emptied(mut set: Box<Set>) -> Box<Set> {
    set.entries.clear();
    set.overflow = false;
    set.written_gen = None;
    set
}

/// What a water pass opened on this thread; closing it clears `OPEN`.
struct OpenPass {
    mode: Mode,
    /// The probe's snapshot when the pass began.
    opened: ProbeOpen,
}

impl Drop for OpenPass {
    fn drop(&mut self) {
        OPEN.set(false);
    }
}

fn open_pass() -> Option<OpenPass> {
    if !ACTIVE.load(Acquire) || OPEN.get() {
        return None;
    }
    let mode = mode();
    let pass = PASSES.fetch_add(1, Relaxed) + 1;
    let began = SWAPS.load(Relaxed);
    let opened = match mode {
        Mode::On => {
            let mut set = STAGE.try_with(Cell::take).ok()?.unwrap_or_else(Set::new);
            set.reset(pass, began);
            STAGE.try_with(|s| s.set(Some(set))).ok()?;
            ProbeOpen::default()
        }
        Mode::Probe => {
            PROBE_RECORDS.set(0);
            probe().pass_begin(began)
        }
        Mode::Off => return None,
    };
    OPEN.set(true);
    Some(OpenPass { mode, opened })
}

fn close_pass(open: OpenPass) {
    let (mode, opened) = (open.mode, open.opened);
    // OPEN is false from here: appends, ours included, take the title's path.
    drop(open);
    match mode {
        Mode::On => {
            let Ok(Some(set)) = STAGE.try_with(Cell::take) else {
                return;
            };
            let keep = if set.entries.is_empty() && !set.overflow { Some(set) } else { end(set) };
            let _ = STAGE.try_with(|s| s.set(keep));
        }
        Mode::Probe => {
            if ACTIVE.load(Acquire) {
                probe().pass_end(opened, PROBE_RECORDS.get());
            }
        }
        Mode::Off => {}
    }
}

fn mode() -> Mode {
    match MODE.load(Relaxed) {
        1 => Mode::On,
        2 => Mode::Probe,
        _ => Mode::Off,
    }
}

fn probe() -> MutexGuard<'static, ProbeLedger> {
    PROBE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Commits the closed pass's `set` under both managers' locks as the ledger
/// decides; returns the buffer this thread keeps for its next pass (its
/// own, emptied, or the spare one when its set now waits).
fn end(set: Box<Set>) -> Option<Box<Set>> {
    let _locks = TitleLocks::take();
    let swaps = SWAPS.load(Relaxed);
    bump(Count::Sets);
    if set.overflow {
        bump(Count::Overflow);
    }
    let Some(mut shared) = Shared::enter(guest_id()) else {
        // The lock protocol is not as verified (the switch is now off): the title's own path.
        commit(&set);
        return Some(emptied(set));
    };
    let end = if ACTIVE.load(Acquire) {
        shared.state().ledger.pass_end(set.pass, set.began, swaps, set.written_gen)
    } else {
        End::Native(Why::Off)
    };
    let keep = match end {
        End::Defer => {
            bump(Count::Deferred);
            shared.state().spare.replace(set).map(emptied)
        }
        End::Stalled { flush_waiting } => {
            if flush_waiting {
                flush_spare(&mut shared);
                bump(Count::Recovered);
            }
            commit(&set);
            bump(Count::Stalled);
            Some(emptied(set))
        }
        End::Now | End::Native(_) => {
            commit(&set);
            match end {
                End::Now => bump(Count::Now),
                End::Native(Why::Unsynced) => bump(Count::Unsynced),
                End::Native(Why::Extra) => bump(Count::Extra),
                End::Native(Why::Off) => bump(Count::AfterOff),
                // Counted above, from the set.
                End::Native(Why::Overflow) | End::Defer | End::Stalled { .. } => {}
            }
            Some(emptied(set))
        }
    };
    // The guard goes before the locks: it publishes HAS_WAITING under them.
    drop(shared);
    keep
}

/// One record arriving after [`SET_CAP`] at swap count `swaps`.
struct OverflowInput {
    manager: Manager,
    record: usize,
    swaps: u64,
}

/// Flushes an overflowing pass's stalled waiter (if any), its staged prefix
/// (if still present), and `input` in order, tracking the generation that
/// received them. Runs under both managers' locks so no rotation can
/// interleave with the writes.
fn flush_overflow<C>(
    ctx: &mut C,
    set: &mut Set,
    input: OverflowInput,
    enter_ledger: impl FnOnce(&mut C, u64, u64) -> OverflowWrite,
    flush_waiting: impl FnOnce(&mut C),
    flush_prefix: impl FnOnce(&mut C, &Set),
    flush_one: impl FnOnce(&mut C, Manager, usize),
) {
    let step = enter_ledger(ctx, set.pass, input.swaps);
    if step.flush_waiting {
        flush_waiting(ctx);
    }
    if !set.entries.is_empty() {
        flush_prefix(ctx, set);
        set.entries.clear();
    }
    flush_one(ctx, input.manager, input.record);
    set.overflow = true;
    set.written_gen = Some(step.generation);
}

/// Keeps a copy of `record` in the open pass's set. Past [`SET_CAP`], drains
/// any stalled waiting set first, commits the staged prefix (if any) and the
/// new record under both managers' locks, and records which generation
/// received the write.
fn keep(set: &mut Set, manager: Manager, record: usize) -> bool {
    if !set.overflow && set.entries.len() < SET_CAP {
        // SAFETY: `record` is the record the water pass is submitting on this
        // thread right now (INPUT matched it), which the router hands to the
        // append; RECORD covers every byte the append reads.
        let bytes = unsafe { (record as *const [u8; RECORD]).read_unaligned() };
        set.entries.push(Entry { manager, record: Record(bytes) });
        return true;
    }
    let _locks = TitleLocks::take();
    let swaps = SWAPS.load(Relaxed);
    let Some(mut shared) = Shared::enter(guest_id()) else {
        if !set.entries.is_empty() {
            commit(set);
            set.entries.clear();
        }
        set.overflow = true;
        return false;
    };
    if !ACTIVE.load(Acquire) {
        if !set.entries.is_empty() {
            commit(set);
            set.entries.clear();
        }
        set.overflow = true;
        drop(shared);
        return false;
    }
    flush_overflow(
        &mut shared,
        set,
        OverflowInput { manager, record, swaps },
        |s, pass, sw| s.state().ledger.overflow_write(pass, sw),
        |s| {
            flush_spare(s);
            bump(Count::Recovered);
        },
        |_, prefix| commit(prefix),
        |_, m, r| commit_one(m, r),
    );
    // The guard goes before the locks: it publishes HAS_WAITING under them.
    drop(shared);
    true
}

/// Whether the record the router hands to the append was kept (`true`) or
/// is the title's to append (`false`).
fn stage(m: usize, record: usize) -> bool {
    if record == 0 || !OPEN.get() || INPUT.get() != record || !ACTIVE.load(Acquire) {
        return false;
    }
    let Some(manager) = manager_at(m) else {
        return false;
    };
    match mode() {
        Mode::Probe => {
            PROBE_RECORDS.set(PROBE_RECORDS.get().saturating_add(1));
            false
        }
        Mode::On => {
            let Ok(Some(mut set)) = STAGE.try_with(Cell::take) else {
                return false;
            };
            let kept = keep(&mut set, manager, record);
            let _ = STAGE.try_with(|s| s.set(Some(set)));
            kept
        }
        Mode::Off => false,
    }
}

fn rotated(m: usize) {
    if !ACTIVE.load(Acquire) || manager_at(m) != Some(Manager::A) {
        return;
    }
    let swaps = SWAPS.load(Relaxed);
    match mode() {
        Mode::Probe => probe().rotated(swaps),
        Mode::On => {
            let selectors = [selector(Manager::A), selector(Manager::B)];
            // The rotation returns holding both locks; `enter` checks that.
            let Some(mut shared) = Shared::enter(guest_id()) else {
                return;
            };
            match shared.state().ledger.rotated(swaps, selectors) {
                Rotated::Idle => {}
                Rotated::Replay => {
                    flush_spare(&mut shared);
                    bump(Count::Replayed);
                }
                Rotated::ReplayStale => {
                    flush_spare(&mut shared);
                    bump(Count::Replayed);
                    bump(Count::Stale);
                }
                Rotated::FlushForeign => {
                    flush_spare(&mut shared);
                    bump(Count::Recovered);
                    bump(Count::Foreign);
                }
            }
        }
        Mode::Off => {}
    }
}

/// Restores this thread's reader cache to what it was when the water pass's
/// caller was entered (nested calls included).
struct ReaderScope(ReaderCache);

impl ReaderScope {
    fn enter() -> Self {
        Self(READER_CACHE.replace(ReaderCache::ENTERED))
    }
}

impl Drop for ReaderScope {
    fn drop(&mut self) {
        READER_CACHE.set(self.0);
    }
}

/// Restores the record the outer submission was submitting.
struct InputScope(usize);

impl InputScope {
    fn enter(record: usize) -> Self {
        Self(INPUT.replace(record))
    }
}

impl Drop for InputScope {
    fn drop(&mut self) {
        INPUT.set(self.0);
    }
}

// ---------------------------------------------------------------------------
// The hooks. Each passes the title's call through whatever it decides; the
// title's function runs exactly once, outside any `catch_unwind`.

/// The water pass (replaces the call at `0xA8DE37`).
extern "system" fn pass(a: usize, b: usize, c: usize, d: usize) -> usize {
    let open = guarded(open_pass).flatten();
    let r = call4(PASS_FN, a, b, c, d);
    if let Some(open) = open {
        guarded(move || close_pass(open));
    }
    r
}

/// A submission from the water pass (replaces the three calls in `0xAA4300`).
extern "system" fn submit(record: usize, b: usize, c: usize, d: usize) -> usize {
    let _input = InputScope::enter(record);
    call4(SUBMIT_FN, record, b, c, d)
}

/// The router's tail jump into the append (replaces the jump at `0xED06AA`).
extern "system" fn route(m: usize, record: usize) -> usize {
    if guarded(|| stage(m, record)).unwrap_or(false) {
        return 0; // the water pass's submissions do not read the result
    }
    append(m, record)
}

/// The rotation (replaces the thunk's tail jump at `0x395984`); returns
/// holding both locks, as the title's rotation does.
extern "system" fn rotate(a: usize, b: usize, c: usize, d: usize) -> usize {
    let r = call4(ROTATE_FN, a, b, c, d);
    guarded(|| rotated(a));
    r
}

/// The engine's frame swap (replaces the call at `0x8DE424`).
extern "system" fn swap(a: usize, b: usize, c: usize, d: usize) -> usize {
    let r = call4(SWAP_FN, a, b, c, d);
    let n = SWAPS.fetch_add(1, Relaxed) + 1;
    if n.is_multiple_of(LOG_EVERY_SWAPS) {
        guarded(log_counts);
    }
    r
}

/// The water pass's caller (detoured at `0xA8DDE0`): the span the readers'
/// counts are held for.
extern "system" fn water_pass_outer(a: usize) -> usize {
    let scope = ACTIVE.load(Acquire).then(ReaderScope::enter);
    // SAFETY: `detour` stored the original's entry (Release) before it
    // patched the function, so this Acquire load sees it whenever this hook
    // runs; the title caller passes one integer argument in `ecx`.
    let r = unsafe { std::mem::transmute::<usize, Title1>(WATER_PASS_ORIG.load(Acquire))(a) };
    drop(scope);
    r
}

/// The count read under the manager's lock (replaces the call at `0x62AEF0`):
/// kept on the thread, nothing else.
extern "system" fn count_locked(m: usize) -> i32 {
    let count = count_of(m);
    if ACTIVE.load(Acquire)
        && let Some(manager) = manager_at(m)
    {
        let mut cache = READER_CACHE.get();
        cache.record(manager, count);
        READER_CACHE.set(cache);
    }
    count
}

/// A count read without the lock (replaces the seven unlocked calls).
extern "system" fn count_unlocked(m: usize) -> i32 {
    let live = count_of(m);
    guarded(|| resolve_count(m, live)).unwrap_or(live)
}

fn resolve_count(m: usize, live: i32) -> i32 {
    if !ACTIVE.load(Acquire) {
        return live;
    }
    let Some(manager) = manager_at(m) else {
        return live;
    };
    let read = READER_CACHE.get().resolve(manager, live, mode() == Mode::On);
    if read.hit {
        bump(Count::ReaderHits);
    }
    if read.tear {
        bump(Count::ReaderTears);
    }
    read.value
}

/// The counts' sum when last logged.
static LOGGED: AtomicU64 = AtomicU64::new(u64::MAX);

fn log_counts() {
    let probed = (mode() == Mode::Probe).then(|| *probe());
    let sum = COUNTS
        .iter()
        .map(|c| c.0.load(Relaxed))
        .chain(probed.iter().flat_map(|p| [p.passes, p.records, p.closed]))
        .fold(0u64, u64::wrapping_add);
    if LOGGED.swap(sum, Relaxed) == sum {
        return;
    }
    let state = if ACTIVE.load(Acquire) { "on" } else { "off for this run" };
    let (hits, tears) = (counted(Count::ReaderHits), counted(Count::ReaderTears));
    if let Some(p) = probed {
        tracing::info!(
            "water order (probe, {state}): {passes} water passes since start ({records} records): {late} after their frame's rotation, {early} before it, {split} with a rotation inside\n  generations closed one swap apart: {closed}, {anomalous} where no pass or more than one began\n  unlocked count reads after the locked one: {hits}, {tears} found another count",
            passes = p.passes,
            records = p.records,
            late = p.late,
            early = p.early,
            split = p.split,
            closed = p.closed,
            anomalous = p.anomalous,
        );
        return;
    }
    tracing::info!(
        "water order ({state}): {sets} pass sets since start ({records} records, {rejected} refused by the title): {now} appended at once, {deferred} held for their rotation, {replayed} replayed at it ({stale} of them late)\n  title's order kept: {unsynced} before the first rotation, {stalled} with rotations stopped, {overflow} past {SET_CAP} records, {extra} with a set already waiting, {after_off} after the switch went off\n  waiting sets: {recovered} appended early, {foreign} after another rotation (expected 0), {dropped} dropped (expected 0)\n  unlocked count reads held to the locked one: {hits}, {tears} of them would have read another count",
        sets = counted(Count::Sets),
        records = counted(Count::Records),
        rejected = counted(Count::Rejected),
        now = counted(Count::Now),
        deferred = counted(Count::Deferred),
        replayed = counted(Count::Replayed),
        stale = counted(Count::Stale),
        unsynced = counted(Count::Unsynced),
        stalled = counted(Count::Stalled),
        overflow = counted(Count::Overflow),
        extra = counted(Count::Extra),
        after_off = counted(Count::AfterOff),
        recovered = counted(Count::Recovered),
        foreign = counted(Count::Foreign),
        dropped = counted(Count::Dropped),
    );
}

// ---------------------------------------------------------------------------
// Installation.

/// `len` bytes of the image at `at`, if they lie inside its `size` bytes.
///
/// # Safety
/// `size` bytes are mapped and readable at `base`.
unsafe fn image_bytes<'a>(base: usize, size: usize, at: usize, len: usize) -> Option<&'a [u8]> {
    let end = at.checked_add(len)?;
    // SAFETY: inside the mapped image (checked against its size above).
    (end <= size).then(|| unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) })
}

/// Every byte, site and field above, checked against the image before
/// anything is written.
///
/// # Safety
/// `size` bytes are mapped and readable at `base`.
unsafe fn checks(base: usize, size: usize) -> Result<(), String> {
    let tls_redirected = larp_loader::title_tls_index().is_some_and(|i| i != 0);
    // SAFETY: the caller's image.
    checks_with(size, tls_redirected, |at, len| unsafe { image_bytes(base, size, at, len) })
}

fn checks_with<'a>(
    size: usize,
    tls_redirected: bool,
    mut bytes: impl FnMut(usize, usize) -> Option<&'a [u8]>,
) -> Result<(), String> {
    for (at, want, what) in VERIFY {
        if bytes(at, want.len()) != Some(want) {
            return Err(format!("{what} at title+{at:#x} is not as verified"));
        }
    }
    if !bytes(LOCK_TLS_LOAD_AT, LOCK_TLS_LOAD_RAW.len())
        .is_some_and(|got| tls_load_matches(got, tls_redirected))
    {
        return Err(format!("the lock's TLS load at title+{LOCK_TLS_LOAD_AT:#x} is not as verified"));
    }
    for site in sites() {
        if bytes(site.at, 5) != Some(&site.bytes[..]) || site.decoded() != site.to || site.to >= size {
            return Err(format!("the branch at title+{:#x} is not the one to title+{:#x}", site.at, site.to));
        }
    }
    for m in MANAGERS {
        for (field, len) in [(LOCK, 8), (SELECTOR, 4), (BANKS[0], 8), (BANKS[1], 8)] {
            if m.checked_add(field).and_then(|f| f.checked_add(len)).is_none_or(|end| end > size) {
                return Err(format!("the manager at title+{m:#x} lies past the image"));
            }
        }
    }
    Ok(())
}

/// Takes over `site` (a call or a tail jump, by its opcode) for `hook`.
///
/// # Safety
/// As `larp_loader::call_site` and `larp_loader::jmp_site`; `hook` has the
/// signature of `site.to`.
unsafe fn take_over(base: usize, site: Site, hook: usize) -> Result<(), larp_loader::DetourError> {
    // SAFETY: the caller's promise.
    unsafe {
        if site.bytes[0] == 0xe9 {
            larp_loader::jmp_site(base + site.at, &site.bytes, hook)
        } else {
            larp_loader::call_site(base + site.at, &site.bytes, hook)
        }
    }
}

/// Places every hook, readers first; stops at the first failure.
///
/// # Safety
/// `base` is the image `checks` passed; no title thread runs yet.
unsafe fn place(base: usize) -> Result<(), larp_loader::DetourError> {
    // SAFETY: verified sites of the image (`checks`), each replacement with
    // the replaced callee's signature; no title thread runs yet.
    unsafe {
        larp_loader::detour(
            base + WATER_PASS_OUTER_FN,
            &WATER_PASS_DISPLACED,
            &[],
            water_pass_outer as *const () as usize,
            &WATER_PASS_ORIG,
        )?;
        take_over(base, COUNT_LOCKED_SITE, count_locked as *const () as usize)?;
        for site in COUNT_UNLOCKED_SITES {
            take_over(base, site, count_unlocked as *const () as usize)?;
        }
        take_over(base, PASS_SITE, pass as *const () as usize)?;
        for site in SUBMIT_SITES {
            take_over(base, site, submit as *const () as usize)?;
        }
        take_over(base, SWAP_SITE, swap as *const () as usize)?;
        take_over(base, ROUTE_TAIL, route as *const () as usize)?;
        take_over(base, ROTATE_TAIL, rotate as *const () as usize)
    }
}

/// Hooks the water disturbers' writers and readers of the image (BLAKE3
/// `blake3_hex`, `size` bytes at `base`) when `LARP_WATER_DISTURBER_ORDER`
/// asks (`1` or `probe`) and the image is build 1.0.2.1 with every checked
/// byte as expected. One line in the log either way; on another build
/// nothing is read or written.
///
/// # Safety
/// `base` is the mapped title image of `size` bytes; no title thread runs
/// yet.
pub unsafe fn install(blake3_hex: &str, base: usize, size: usize) {
    let mode = asked_mode();
    if mode == Mode::Off {
        tracing::debug!("water order: off ({SWITCH}=1 or =probe turns it on), nothing placed");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(RETAIL_BUILD) {
        tracing::info!("water order: not for this game build (1.0.2.1 only), {SWITCH} ignored");
        return;
    }
    // SAFETY: the caller's image.
    if let Err(why) = unsafe { checks(base, size) } {
        tracing::warn!("water order: left out, nothing placed: {why}");
        return;
    }
    // Published to the hooks by ACTIVE's Release store below.
    MODE.store(mode as u8, Relaxed);
    // Release: pairs with `base()`. Stored before the first hook is placed,
    // so if a later one fails, those already placed still reach the title.
    BASE.store(base, Release);
    // SAFETY: the image `checks` passed; no title thread runs yet.
    match unsafe { place(base) } {
        Ok(()) => {
            // Release: pairs with the hooks' Acquire loads; MODE and BASE are set.
            ACTIVE.store(true, Release);
            match mode {
                Mode::Probe => tracing::info!(
                    "water order: probe for build 1.0.2.1 ({SWITCH}=probe): measures how the water pass falls around its rotation, changes nothing"
                ),
                _ => tracing::info!(
                    "water order: on for build 1.0.2.1 ({SWITCH}=1): water disturbers kept in the frame they were made for, the water pass's count reads held steady; {SWITCH}=0 turns it off"
                ),
            }
        }
        Err(e) => tracing::warn!(
            "water order: a hook could not be placed ({e}); those placed pass straight through, {SWITCH} ignored"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn mode_said(value: &str) -> Mode {
        mode_of(larp_core::switch::word_in(SWITCH, Some(OsStr::new(value)), &WORDS))
    }

    #[test]
    fn the_switch_reads_off_on_and_probe() {
        for off in ["0", "off", "false", "no", " OFF "] {
            assert_eq!(mode_said(off), Mode::Off, "{off:?}");
        }
        for on in ["1", "on", "true", "yes", " On\t"] {
            assert_eq!(mode_said(on), Mode::On, "{on:?}");
        }
        for probe in ["probe", " PROBE ", "Probe"] {
            assert_eq!(mode_said(probe), Mode::Probe, "{probe:?}");
        }
        assert_eq!(mode_of(None), Mode::Off, "unset");
        assert_eq!(mode_said(""), Mode::Off, "empty");
        // Decoys: near misses of the words are no word at all.
        assert_eq!(mode_said("probes"), Mode::Off);
        assert_eq!(mode_said("2"), Mode::Off);
    }

    #[test]
    fn a_branch_decodes_to_where_its_displacement_points() {
        // Worked by hand: a zero displacement reaches the next instruction,
        // -5 reaches the branch itself.
        let at = |bytes: [u8; 5]| Site { at: 0x1000, bytes, to: 0 }.decoded();
        assert_eq!(at([0xe8, 0x00, 0x00, 0x00, 0x00]), 0x1005);
        assert_eq!(at([0xe9, 0xfb, 0xff, 0xff, 0xff]), 0x1000);
        assert_eq!(at([0xe8, 0x00, 0x01, 0x00, 0x00]), 0x1105);
    }

    #[test]
    fn every_hooked_branch_reaches_the_function_it_is_said_to() {
        let calls = [PASS_SITE, SWAP_SITE, COUNT_LOCKED_SITE].into_iter().chain(SUBMIT_SITES).chain(COUNT_UNLOCKED_SITES);
        for site in calls {
            assert_eq!(site.bytes[0], 0xe8, "{site:x?} must be a call");
            assert_eq!(site.decoded(), site.to, "{site:x?}");
        }
        for site in [ROUTE_TAIL, ROTATE_TAIL] {
            assert_eq!(site.bytes[0], 0xe9, "{site:x?} must be a jump");
            assert_eq!(site.decoded(), site.to, "{site:x?}");
        }
        assert_eq!(sites().count(), 15, "every site is placed and checked");
        // Control: one byte of displacement off reaches somewhere else.
        let mut off = PASS_SITE;
        off.bytes[1] ^= 1;
        assert_ne!(off.decoded(), off.to);
    }

    #[test]
    fn image_bytes_stay_inside_the_image() {
        let image = [1u8, 2, 3, 4];
        let base = image.as_ptr() as usize;
        // SAFETY: `image` is 4 readable bytes at `base`.
        unsafe {
            assert_eq!(image_bytes(base, 4, 1, 3), Some(&image[1..]));
            assert_eq!(image_bytes(base, 4, 1, 4), None, "one past the end");
            assert_eq!(image_bytes(base, 4, usize::MAX, 2), None, "offset overflow");
        }
    }

    fn synced() -> Ledger {
        let mut l = Ledger::new();
        assert_eq!(l.rotated(1, [1, 1]), Rotated::Idle);
        l
    }

    #[test]
    fn before_the_first_rotation_the_title_order_is_kept() {
        let mut l = Ledger::new();
        assert_eq!(l.pass_end(1, 0, 0, None), End::Native(Why::Unsynced));
    }

    #[test]
    fn a_late_pass_appends_now_and_owns_the_generation() {
        let mut l = synced();
        assert_eq!(l.pass_end(1, 1, 1, None), End::Now);
        assert_eq!(l.pass_end(1, 1, 1, None), End::Now, "the same pass keeps its generation");
    }

    #[test]
    fn an_early_pass_waits_for_the_rotation_and_then_owns_it() {
        let mut l = synced();
        assert_eq!(l.pass_end(1, 1, 1, None), End::Now);
        assert_eq!(l.pass_end(2, 2, 2, None), End::Defer, "generation already holds pass 1");
        assert_eq!(l.rotated(2, [0, 0]), Rotated::Replay);
        assert_eq!(l.pass_end(3, 2, 2, None), End::Defer, "pass 2 owns the new generation");
    }

    #[test]
    fn a_second_waiting_set_takes_the_title_order() {
        let mut l = synced();
        assert_eq!(l.pass_end(1, 1, 1, None), End::Now);
        assert_eq!(l.pass_end(2, 1, 1, None), End::Defer);
        assert_eq!(l.pass_end(3, 1, 1, None), End::Native(Why::Extra));
        assert_eq!(l.rotated(2, [0, 0]), Rotated::Replay, "the first waiting set still replays");
    }

    #[test]
    fn a_late_rotation_replays_the_waiting_set_instead_of_dropping_it() {
        let mut l = synced();
        assert_eq!(l.pass_end(1, 1, 1, None), End::Now);
        assert_eq!(l.pass_end(2, 1, 1, None), End::Defer);
        assert_eq!(l.rotated(3, [0, 0]), Rotated::ReplayStale);
        assert_eq!(l.pass_end(3, 3, 3, None), End::Defer, "the replayed pass 2 owns the generation");
    }

    #[test]
    fn stopped_rotations_flush_the_waiting_set_before_the_new_one() {
        let mut l = synced();
        assert_eq!(l.pass_end(1, 1, 1, None), End::Now);
        assert_eq!(l.pass_end(2, 1, 1, None), End::Defer);
        assert_eq!(l.pass_end(3, 3, 3, None), End::Stalled { flush_waiting: true });
        assert_eq!(l.pass_end(4, 3, 3, None), End::Stalled { flush_waiting: false }, "nothing waits any more");
        assert_eq!(l.rotated(3, [0, 0]), Rotated::Idle, "the stall already appended the waiting set");
    }

    #[test]
    fn a_rotation_by_someone_else_flushes_the_waiting_set_without_owning_it() {
        let mut l = synced();
        assert_eq!(l.pass_end(1, 1, 1, None), End::Now);
        assert_eq!(l.pass_end(2, 1, 1, None), End::Defer);
        assert_eq!(l.rotated(2, [1, 1]), Rotated::FlushForeign, "the selectors did not flip");
        assert_eq!(l.pass_end(3, 2, 2, None), End::Now, "the generation is free for the next late pass");
        // Control: with nothing waiting a foreign rotation does nothing.
        assert_eq!(l.rotated(3, [1, 1]), Rotated::Idle);
    }

    #[test]
    fn an_overflowing_set_is_appended_at_once_and_owns_the_generation() {
        let mut l = synced();
        let step = l.overflow_write(1, 1);
        assert_eq!(step, OverflowWrite { generation: 1, flush_waiting: false });
        assert_eq!(l.pass_end(1, 1, 1, Some(step.generation)), End::Native(Why::Overflow));
        assert_eq!(l.pass_end(2, 1, 1, None), End::Defer, "the overflowed pass owns the generation");
    }

    #[test]
    fn stalled_waiter_keeps_its_slot_on_both_sides_of_set_cap() {
        fn tagged(tag: u32) -> Record {
            let mut bytes = [0u8; RECORD];
            bytes[..4].copy_from_slice(&tag.to_le_bytes());
            Record(bytes)
        }
        fn tag_of(rec: &Record) -> u32 {
            u32::from_le_bytes(rec.0[..4].try_into().expect("4 bytes"))
        }
        struct Sim {
            ledger: Ledger,
            spare: Option<Box<Set>>,
            attempted: Vec<u32>,
            rejected: Vec<u32>,
            recovered: u64,
            bank_free: usize,
        }
        impl Sim {
            fn append_tag(&mut self, tag: u32) {
                self.attempted.push(tag);
                if self.bank_free > 0 {
                    self.bank_free -= 1;
                } else {
                    self.rejected.push(tag);
                }
            }
            fn append_set(&mut self, s: &Set) {
                for e in &s.entries {
                    self.append_tag(tag_of(&e.record));
                }
            }
            fn drain_spare(&mut self) {
                if let Some(mut w) = self.spare.take() {
                    self.append_set(&w);
                    w.entries.clear();
                    self.spare = Some(w);
                }
                self.recovered += 1;
            }
        }

        // Test both 128 records (no overflow) and 129 records (overflow) with
        // a 129-slot bank: tag 1 (the stalled waiter) must always land first.
        for new_count in [SET_CAP, SET_CAP + 1] {
            let mut p1 = Set::new();
            p1.reset(1, 2);
            p1.entries.push(Entry { manager: Manager::B, record: tagged(1) });
            let mut sim = Sim {
                ledger: synced(), // rotate at swap 1
                spare: None,
                attempted: Vec::new(),
                rejected: Vec::new(),
                recovered: 0,
                bank_free: SET_CAP + 1, // 129 slots
            };
            // Pass 1 defers tag 1 at swap 2.
            assert_eq!(sim.ledger.pass_end(p1.pass, p1.began, 2, p1.written_gen), End::Defer);
            sim.spare = Some(p1);

            // Pass 2 submits tags 2..=(1 + new_count) at swap 3 with no further rotation.
            let mut p2 = Set::new();
            p2.reset(2, 3);
            for tag in 2..=(1 + new_count as u32) {
                let rec = tagged(tag);
                if !p2.overflow && p2.entries.len() < SET_CAP {
                    p2.entries.push(Entry { manager: Manager::B, record: rec });
                } else {
                    flush_overflow(
                        &mut sim,
                        &mut p2,
                        OverflowInput { manager: Manager::B, record: rec.0.as_ptr() as usize, swaps: 3 },
                        |s, pass, sw| s.ledger.overflow_write(pass, sw),
                        Sim::drain_spare,
                        Sim::append_set,
                        |s, _m, ptr| {
                            // SAFETY: `rec` is live on the stack for this call.
                            let r = unsafe { &*(ptr as *const Record) };
                            s.append_tag(tag_of(r));
                        },
                    );
                }
            }
            match sim.ledger.pass_end(p2.pass, p2.began, 3, p2.written_gen) {
                End::Stalled { flush_waiting } => {
                    if flush_waiting {
                        sim.drain_spare();
                    }
                    sim.append_set(&p2);
                }
                other => panic!("new_count={new_count}: expected Stalled, got {other:?}"),
            }

            let expected_order: Vec<u32> = (1..=(1 + new_count as u32)).collect();
            assert_eq!(sim.attempted, expected_order, "new_count={new_count}: waiter must precede new records");
            assert_eq!(sim.recovered, 1, "new_count={new_count}: waiter recovered once");
            if new_count == SET_CAP {
                assert_eq!(sim.rejected, Vec::<u32>::new(), "128 new + 1 waiter fit in 129 slots");
            } else {
                assert_eq!(sim.rejected, vec![(1 + new_count) as u32], "newest record rejected, not waiter tag 1");
            }
        }
    }

    #[test]
    fn overflow_followed_by_rotation_before_close_leaves_new_generation_open() {
        // Case A: all 129 records land in generation 1, rotation opens
        // generation 2 before close -> generation 2 stays unowned, so the
        // next three late passes land in generations 2, 3, 4.
        let mut l = synced(); // gen 1 at swap 1
        let mut set = Set::new();
        set.reset(1, 1);
        for _ in 0..SET_CAP {
            set.entries.push(Entry { manager: Manager::B, record: Record([0; RECORD]) });
        }
        flush_overflow(
            &mut l,
            &mut set,
            OverflowInput { manager: Manager::B, record: 0, swaps: 1 },
            |ledger, pass, sw| ledger.overflow_write(pass, sw),
            |_| panic!("nothing waiting"),
            |_, _| {},
            |_, _, _| {},
        );
        assert_eq!(set.written_gen, Some(1));
        assert_eq!(l.rotated(2, [0, 0]), Rotated::Idle); // gen 2 at swap 2 before close
        assert_eq!(l.pass_end(set.pass, set.began, 2, set.written_gen), End::Native(Why::Overflow));

        let mut sel = 0u32;
        for (pass, swap, expected_gen) in [(2u64, 2u64, 2u64), (3, 3, 3), (4, 4, 4)] {
            if swap > 2 {
                sel ^= 1;
                assert_eq!(l.rotated(swap, [sel, sel]), Rotated::Idle);
            }
            assert_eq!(l.rotations, expected_gen);
            assert_eq!(
                l.pass_end(pass, swap, swap, None),
                End::Now,
                "late pass {pass} must land directly in generation {expected_gen}"
            );
        }

        // Case B: a pass-through tail write after rotation 2 DOES land in
        // generation 2 and claims it; rotating to 3 before close leaves 3 open.
        let mut l2 = synced();
        let mut s2 = Set::new();
        s2.reset(1, 1);
        for _ in 0..SET_CAP {
            s2.entries.push(Entry { manager: Manager::B, record: Record([0; RECORD]) });
        }
        flush_overflow(
            &mut l2,
            &mut s2,
            OverflowInput { manager: Manager::B, record: 0, swaps: 1 },
            |l, p, sw| l.overflow_write(p, sw),
            |_| {},
            |_, _| {},
            |_, _, _| {},
        );
        assert_eq!(s2.written_gen, Some(1));
        assert_eq!(l2.rotated(2, [0, 0]), Rotated::Idle); // gen 2
        flush_overflow(
            &mut l2,
            &mut s2,
            OverflowInput { manager: Manager::B, record: 0, swaps: 2 },
            |l, p, sw| l.overflow_write(p, sw),
            |_| {},
            |_, _| {},
            |_, _, _| {},
        );
        assert_eq!(s2.written_gen, Some(2), "tail write landed in generation 2");
        assert_eq!(l2.pass_end(2, 2, 2, None), End::Defer, "generation 2 is owned by the tail write");
        assert_eq!(l2.rotated(3, [1, 1]), Rotated::Replay); // pass 2 replays into gen 3
        assert_eq!(l2.rotated(4, [0, 0]), Rotated::Idle); // gen 4 opens before s2 closes
        assert_eq!(l2.pass_end(s2.pass, s2.began, 4, s2.written_gen), End::Native(Why::Overflow));
        assert_eq!(l2.pass_end(3, 4, 4, None), End::Now, "generation 4 received no write and stays open");
    }

    /// Every order of 12 passes that each run just before or just after
    /// their frame's rotation (one pass per frame, one rotation per swap)
    /// yields exactly one pass's set in every generation from the second on,
    /// and keeps pass order. The control below shows the title's own order
    /// failing it.
    #[test]
    fn every_early_late_history_gives_one_set_per_generation() {
        const FRAMES: u32 = 12;
        for history in 0u32..(1 << FRAMES) {
            let mut l = Ledger::new();
            let mut sel = 0u32;
            let mut gens: Vec<Vec<u64>> = vec![Vec::new()];
            let mut waiting: Option<u64> = None;
            for f in 0..u64::from(FRAMES) {
                let swaps = f + 1;
                let pass = f + 1;
                let early = history & (1 << f) != 0;
                let run_pass = |l: &mut Ledger, gens: &mut Vec<Vec<u64>>, waiting: &mut Option<u64>| {
                    match l.pass_end(pass, swaps, swaps, None) {
                        End::Defer => *waiting = Some(pass),
                        End::Now | End::Native(Why::Unsynced) => gens.last_mut().expect("a generation").push(pass),
                        other => panic!("history {history:#b}: unexpected {other:?}"),
                    }
                };
                if early {
                    run_pass(&mut l, &mut gens, &mut waiting);
                }
                sel ^= 1;
                gens.push(Vec::new());
                match l.rotated(swaps, [sel, sel]) {
                    Rotated::Replay => gens.last_mut().expect("a generation").push(waiting.take().expect("a waiting set")),
                    Rotated::Idle => {}
                    other => panic!("history {history:#b}: unexpected {other:?}"),
                }
                if !early {
                    run_pass(&mut l, &mut gens, &mut waiting);
                }
            }
            // Generation 0 is before the first rotation (the title's order),
            // and generation 1 is empty when pass 1 went that way. From
            // generation 2 on, every closed generation holds exactly one
            // pass, in order.
            let closed = &gens[2..gens.len() - 1];
            let mut last = 0;
            for (i, g) in closed.iter().enumerate() {
                assert_eq!(g.len(), 1, "history {history:#b}: generation {} holds {g:?}", i + 2);
                assert!(g[0] > last, "history {history:#b}: order broken at {g:?}");
                last = g[0];
            }
        }
    }

    /// The title's own order: each pass lands in whatever generation is
    /// current. Closed generations (from the first rotation on) and the
    /// passes in each, for a 12-frame `history` (bit set: early).
    fn native_generations(history: u32, frames: u32) -> Vec<u64> {
        let mut gens = vec![0u64];
        for f in 0..frames {
            let early = history & (1 << f) != 0;
            if early {
                *gens.last_mut().expect("a generation") += 1;
            }
            gens.push(0);
            if !early {
                *gens.last_mut().expect("a generation") += 1;
            }
        }
        gens[1..gens.len() - 1].to_vec()
    }

    /// The control for the ledger's property: the title's own order breaks
    /// as soon as early and late passes mix, so the property is not
    /// trivially true.
    #[test]
    fn the_titles_own_order_breaks_mixed_histories() {
        assert_eq!(native_generations(0b0000, 4), vec![1, 1, 1], "all late: fine");
        assert_eq!(native_generations(0b1111, 4), vec![1, 1, 1], "all early: fine");
        assert_eq!(native_generations(0b0010, 4), vec![2, 0, 1], "late, early, late: a doubled and an empty generation");
    }

    #[test]
    fn the_probe_counts_the_titles_own_doubled_and_empty_generations() {
        const FRAMES: u32 = 12;
        for history in 0u32..(1 << FRAMES) {
            let mut p = ProbeLedger::new();
            for f in 0..u64::from(FRAMES) {
                let swaps = f + 1;
                let early = history & (1 << f) != 0;
                if early {
                    let opened = p.pass_begin(swaps);
                    p.pass_end(opened, 3);
                }
                p.rotated(swaps);
                if !early {
                    let opened = p.pass_begin(swaps);
                    p.pass_end(opened, 3);
                }
            }
            let expected = native_generations(history, FRAMES).iter().filter(|&&n| n != 1).count() as u64;
            assert_eq!(p.anomalous, expected, "history {history:#b}");
            assert_eq!(p.closed, u64::from(FRAMES) - 1, "history {history:#b}");
            assert_eq!(p.passes, u64::from(FRAMES));
            assert_eq!(p.records, 3 * u64::from(FRAMES));
            // Frame 0's early pass comes before any rotation and is not judged.
            let judged_early = u64::from((history & !1).count_ones());
            assert_eq!(p.early, judged_early, "history {history:#b}");
            assert_eq!(p.late, u64::from(FRAMES - history.count_ones()), "history {history:#b}");
            assert_eq!(p.split, 0);
        }
        let mut all_late = ProbeLedger::new();
        let mut all_early = ProbeLedger::new();
        for f in 0..12 {
            let o = all_early.pass_begin(f + 1);
            all_early.pass_end(o, 1);
            all_early.rotated(f + 1);
            all_late.rotated(f + 1);
            let o = all_late.pass_begin(f + 1);
            all_late.pass_end(o, 1);
        }
        assert_eq!((all_late.anomalous, all_early.anomalous), (0, 0));
        let mut mixed = ProbeLedger::new();
        // late, early, late: generation 1 gets two passes, generation 2 none.
        mixed.rotated(1);
        let o1 = mixed.pass_begin(1);
        mixed.pass_end(o1, 1);
        let o2 = mixed.pass_begin(2);
        mixed.pass_end(o2, 1);
        mixed.rotated(2);
        mixed.rotated(3);
        let o3 = mixed.pass_begin(3);
        mixed.pass_end(o3, 1);
        mixed.rotated(4);
        assert_eq!((mixed.closed, mixed.anomalous), (3, 2), "{mixed:?}");
    }

    #[test]
    fn the_probe_counts_a_pass_a_rotation_ran_inside() {
        let mut p = ProbeLedger::new();
        p.rotated(1);
        let opened = p.pass_begin(1);
        p.rotated(2);
        p.pass_end(opened, 1);
        assert_eq!(p.split, 1);
        assert_eq!((p.early, p.late), (0, 0), "a split pass is counted as split, not late");
        // A stall (two swaps between rotations) closes no judged generation.
        p.rotated(4);
        assert_eq!((p.closed, p.anomalous), (1, 0));
    }

    #[test]
    fn a_split_pass_does_not_skew_generation_anomalies() {
        // Case A: steady 1-pass-per-generation stream where pass 1 begins in
        // gen 1 before rotation 2 and finishes in gen 2. Both generations had
        // one pass begin, so anomalous stays 0 and split is disjoint from late.
        let mut p = ProbeLedger::new();
        p.rotated(1);
        let o1 = p.pass_begin(2);
        p.rotated(2);
        p.pass_end(o1, 1);
        let o2 = p.pass_begin(3);
        p.pass_end(o2, 1);
        p.rotated(3);
        assert_eq!(
            (p.closed, p.anomalous, p.split, p.early, p.late),
            (2, 0, 1, 1, 0),
            "{p:?}"
        );

        // Case B: gen 1's pass splits into gen 2, and gen 2 genuinely has no
        // pass start in it -> gen 1 is normal (1 start), gen 2 is anomalous
        // (0 starts; not masked by gen 1's return).
        let mut missing = ProbeLedger::new();
        missing.rotated(1);
        let m1 = missing.pass_begin(2);
        missing.rotated(2);
        missing.pass_end(m1, 1);
        missing.rotated(3);
        assert_eq!((missing.closed, missing.anomalous, missing.split), (2, 1, 1), "{missing:?}");

        // Case C: a pass opened before the first rotation that returns after
        // rotation 1 is not judged and does not pollute gen 1.
        let mut pre = ProbeLedger::new();
        let p0 = pre.pass_begin(1);
        pre.rotated(1);
        pre.pass_end(p0, 1);
        let p1 = pre.pass_begin(1);
        pre.pass_end(p1, 1);
        pre.rotated(2);
        assert_eq!(
            (pre.passes, pre.records, pre.closed, pre.anomalous, pre.split, pre.early, pre.late),
            (2, 2, 1, 0, 0, 0, 1),
            "{pre:?}"
        );
    }

    #[test]
    fn the_reader_cache_keeps_each_managers_count_apart() {
        let mut c = ReaderCache::ENTERED;
        c.record(Manager::A, 5);
        assert_eq!(c.resolve(Manager::B, 7, true), Read { value: 7, hit: false, tear: false }, "B was not read under its lock");
        assert_eq!(c.resolve(Manager::A, 5, true), Read { value: 5, hit: true, tear: false });
        c.record(Manager::B, 9);
        assert_eq!(c.resolve(Manager::B, 9, true), Read { value: 9, hit: true, tear: false });
        assert_eq!(c.resolve(Manager::A, 5, true).value, 5, "B's read leaves A's");
    }

    #[test]
    fn a_second_locked_read_replaces_the_first() {
        let mut c = ReaderCache::ENTERED;
        c.record(Manager::A, 5);
        c.record(Manager::A, 8);
        assert_eq!(c.resolve(Manager::A, 8, true), Read { value: 8, hit: true, tear: false });
    }

    #[test]
    fn a_torn_read_gets_the_locked_count_when_on_and_the_live_one_when_probing() {
        let mut c = ReaderCache::ENTERED;
        c.record(Manager::A, 5);
        assert_eq!(c.resolve(Manager::A, 3, true), Read { value: 5, hit: true, tear: true });
        assert_eq!(c.resolve(Manager::A, 3, false), Read { value: 3, hit: true, tear: true });
    }

    #[test]
    fn outside_a_pass_the_live_count_is_returned() {
        let mut c = ReaderCache::IDLE;
        c.record(Manager::A, 5);
        assert_eq!(c, ReaderCache::IDLE, "no pass: nothing is kept");
        assert_eq!(c.resolve(Manager::A, 3, true), Read { value: 3, hit: false, tear: false });
        let entered = ReaderCache::ENTERED;
        assert_eq!(entered.resolve(Manager::A, 3, true), Read { value: 3, hit: false, tear: false }, "before the locked read");
    }

    #[test]
    fn the_reader_scope_clears_on_exit_and_restores_an_outer_pass() {
        assert_eq!(READER_CACHE.get(), ReaderCache::IDLE);
        {
            let _outer = ReaderScope::enter();
            let mut c = READER_CACHE.get();
            c.record(Manager::A, 5);
            READER_CACHE.set(c);
            {
                let _inner = ReaderScope::enter();
                assert_eq!(READER_CACHE.get(), ReaderCache::ENTERED, "a nested pass starts clean");
                let mut c = READER_CACHE.get();
                c.record(Manager::A, 8);
                READER_CACHE.set(c);
            }
            assert_eq!(READER_CACHE.get().resolve(Manager::A, 5, true).value, 5, "the outer pass's count is back");
        }
        assert_eq!(READER_CACHE.get(), ReaderCache::IDLE, "cleared when the pass returns");
    }

    #[test]
    fn checks_accept_the_locks_tls_load_before_and_after_redirection() {
        const IMAGE_SIZE: usize = MANAGERS[1] + SELECTOR + 4;
        const REDIRECTED: [u8; 9] = [0xe8, 0x12, 0x34, 0x56, 0x00, 0x0f, 0x1f, 0x40, 0x00];
        const BAD_NOP: [u8; 9] = [0xe8, 0x12, 0x34, 0x56, 0x00, 0x90, 0x90, 0x90, 0x90];

        let all_sites: Vec<Site> = sites().collect();
        let run = |tls_bytes: &[u8], tls_redirected: bool| {
            checks_with(IMAGE_SIZE, tls_redirected, |at, len| {
                if at == LOCK_TLS_LOAD_AT && len == tls_bytes.len() {
                    return Some(tls_bytes);
                }
                if let Some((_, want, _)) = VERIFY.iter().find(|&&(v_at, w, _)| v_at == at && w.len() == len) {
                    return Some(want);
                }
                (len == 5).then(|| all_sites.iter().find(|s| s.at == at).map(|s| s.bytes.as_slice())).flatten()
            })
        };

        assert_eq!(run(&LOCK_TLS_LOAD_RAW, false), Ok(()));
        assert_eq!(run(&REDIRECTED, true), Ok(()));
        assert!(run(&REDIRECTED, false).is_err(), "redirected bytes must fail when unredirected");
        assert!(run(&LOCK_TLS_LOAD_RAW, true).is_err(), "raw bytes must fail when redirected");
        assert!(run(&BAD_NOP, true).is_err(), "non-nop4 tail must fail when redirected");
    }

    #[test]
    fn hooks_keep_their_title_target_signatures() {
        let _: extern "system" fn(usize) -> usize = water_pass_outer;
        let _: extern "system" fn(usize, usize) -> usize = route;
    }
}
