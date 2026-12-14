//! Temporary names for placed buffer views of per-frame memory.
//!
//! A compact descriptor record carries a ring slot and epoch. A slot may
//! be reused after 300 idle frames. Stale records then resolve to no view.
//! Shapes that recur across frames are numbered in the permanent table.

use std::sync::OnceLock;
use std::sync::atomic::{
    AtomicU32, AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
};

use super::{KIND_SHIFT, PLACED, PLACED_ADDRESS_BITS, View};

pub(super) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        !std::env::var("LARP_VIEW_SHAPES").is_ok_and(|v| matches!(v.trim(), "0" | "off"))
    })
}

pub(super) fn is_name(generation: u32, payload: u64) -> bool {
    generation >> KIND_SHIFT == PLACED
        && (payload >> PLACED_ADDRESS_BITS) as u32 == FRAMED_SHAPE
        && enabled()
}

/// The shape number reserved for records named by the ring (never given to
/// a shape while the switch is set).
pub(super) const FRAMED_SHAPE: u32 = (super::SHAPES - 1) as u32;
const RING_BITS: u32 = 20;
/// The ring starts at 262,144 slots and doubles up to this limit.
const RING: usize = 1 << RING_BITS;
static LIMIT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1 << 18);
const EPOCH_BITS: u32 = PLACED_ADDRESS_BITS - RING_BITS;
const EPOCH_MASK: u64 = (1 << EPOCH_BITS) - 1;
const WRITING: u64 = 1 << EPOCH_BITS;
const FRAME_SHIFT: u32 = EPOCH_BITS + 1;
/// Frames a slot's view must be unused before the slot is taken again.
pub(super) const AGE: u64 = 300;
const PAGE: usize = 1 << 10;
/// A placed view as words: whether unordered, the resource description,
/// the view's description.
const WORDS: usize = 31;

struct Slot {
    /// Last-used frame, write flag, and epoch. Readers update the frame
    /// in the same word that a writer claims when recycling the slot.
    state: AtomicU64,
    words: [AtomicU32; WORDS],
}

impl Slot {
    fn new() -> Self {
        Self {
            state: AtomicU64::new(0),
            words: [const { AtomicU32::new(0) }; WORDS],
        }
    }

    fn write(&self, frame: u64, words: &[u32; WORDS]) -> Option<u64> {
        let state = self.state.load(Acquire);
        let used = state >> FRAME_SHIFT;
        let epoch = (state & EPOCH_MASK) + 1;
        if state & WRITING != 0 || (used != 0 && used + AGE > frame) || epoch > EPOCH_MASK {
            return None;
        }
        self.state
            .compare_exchange(state, state | WRITING, AcqRel, Relaxed)
            .ok()?;
        for (cell, word) in self.words.iter().zip(words) {
            cell.store(*word, Release);
        }
        self.state.store(frame << FRAME_SHIFT | epoch, Release);
        Some(epoch)
    }

    fn read(&self, epoch: u64, frame: u64) -> Option<[u32; WORDS]> {
        if epoch == 0 {
            return None;
        }
        let mut state = self.state.load(Acquire);
        loop {
            if state & (EPOCH_MASK | WRITING) != epoch {
                return None;
            }
            if state >> FRAME_SHIFT >= frame {
                break;
            }
            match self.state.compare_exchange_weak(
                state,
                frame << FRAME_SHIFT | epoch,
                AcqRel,
                Acquire,
            ) {
                Ok(_) => break,
                Err(current) => state = current,
            }
        }
        let words = std::array::from_fn(|i| self.words[i].load(Acquire));
        // A reader can be suspended while a writer recycles the slot.
        // Acquiring any new word also observes that writer's claim.
        (self.state.load(Relaxed) & (EPOCH_MASK | WRITING) == epoch).then_some(words)
    }
}

static PAGES: [OnceLock<Box<[Slot]>>; RING / PAGE] = [const { OnceLock::new() }; RING / PAGE];
static CURSOR: AtomicU64 = AtomicU64::new(0);

fn page(n: usize) -> &'static [Slot] {
    PAGES[n].get_or_init(|| (0..PAGE).map(|_| Slot::new()).collect())
}

fn encode(view: &View) -> Option<[u32; WORDS]> {
    let View::Placed(unordered, resource, desc) = view else {
        return None;
    };
    let mut w = [0u32; WORDS];
    w[0] = u32::from(*unordered);
    w[1..15].copy_from_slice(resource);
    w[15..].copy_from_slice(desc);
    Some(w)
}

fn decode(w: &[u32; WORDS]) -> View {
    let mut resource = [0u32; 14];
    let mut desc = [0u32; 16];
    resource.copy_from_slice(&w[1..15]);
    desc.copy_from_slice(&w[15..]);
    View::Placed(w[0] != 0, resource, desc)
}

fn now() -> u64 {
    crate::frame::current() + 1
}

/// A ring name for `view`:
/// the 40 bits a record holds in the place of the address. None if no slot
/// near the cursor is idle long enough.
pub(super) fn name(view: &View) -> Option<u64> {
    let words = encode(view)?;
    let now = now();
    for tries in 0..192 {
        // (No idle slot in 64 looks: the ring grows, while it can.)
        if tries > 0 && tries % 64 == 0 {
            let limit = LIMIT.load(Relaxed);
            if limit >= RING {
                break;
            }
            let _ = LIMIT.compare_exchange(limit, limit * 2, Relaxed, Relaxed);
        }
        // `LIMIT` is always a power of two (it starts at 1 << 18 and is only
        // ever doubled, up to `RING`, 1 << 20), so masking wraps exactly as
        // the modulo did.
        let idx = CURSOR.fetch_add(1, Relaxed) as usize & (LIMIT.load(Relaxed) - 1);
        if let Some(epoch) = page(idx / PAGE)[idx % PAGE].write(now, &words) {
            return Some(epoch << RING_BITS | idx as u64);
        }
    }
    None
}

/// The view ring name `name` (40 bits) names; none if its slot was taken
/// again since.
pub(super) fn view(name: u64) -> Option<View> {
    let idx = (name & (RING as u64 - 1)) as usize;
    let epoch = name >> RING_BITS;
    let slot = PAGES[idx / PAGE].get()?.get(idx % PAGE)?;
    Some(decode(&slot.read(epoch, now())?))
}

/// Of each shape hash's place, the top 32 bits of the hash, the number of
/// distinct frames it was seen in (8 bits, saturating) and the low 24 bits
/// of the frame it was last seen in, for [`recurring`].
const SEEN_BITS: u32 = 20;
static SEEN: [AtomicU64; 1 << SEEN_BITS] = [const { AtomicU64::new(0) }; 1 << SEEN_BITS];

/// Distinct frames a shape of per-frame memory must be seen in before it is
/// numbered (`LARP_VIEW_SHAPES_FRAMES`, default 8; 2 was F15's rule). F15:
/// with 2, 15 shapes a frame were numbered, nearly all views of the fed heap
/// whose width and element count vary, seen in two frames and never again.
fn frames_to_number() -> u64 {
    static K: OnceLock<u64> = OnceLock::new();
    *K.get_or_init(|| {
        std::env::var("LARP_VIEW_SHAPES_FRAMES")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|&k| k >= 2)
            .map_or(8, |k| k.min(255))
    })
}

/// Whether the shape whose hash is `h` has been seen in
/// [`frames_to_number`] distinct frames, this one included (and so is
/// numbered as today); notes it seen in this one. A collision of hashes
/// only numbers a shape, or names one more view by the ring.
pub(super) fn recurring(h: u64) -> bool {
    let place = &SEEN[(h >> 8) as usize & ((1 << SEEN_BITS) - 1)];
    let frame = crate::frame::current() & 0xFF_FFFF;
    let mine = h >> 32 << 32;
    let mut was = place.load(Relaxed);
    loop {
        let count = if was >> 32 << 32 != mine {
            1
        } else if was & 0xFF_FFFF == frame {
            (was >> 24) & 0xFF
        } else {
            (((was >> 24) & 0xFF) + 1).min(255)
        };
        match place.compare_exchange_weak(was, mine | count << 24 | frame, Relaxed, Relaxed) {
            Ok(_) => return count >= frames_to_number(),
            Err(now) => was = now,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_reads_extend_slot_life_and_recycling_invalidates_the_old_epoch() {
        let slot = Slot::new();
        let first = slot.write(1, &[1; WORDS]).unwrap();
        assert_eq!(slot.read(first, 10), Some([1; WORDS]));
        assert_eq!(slot.write(9 + AGE, &[2; WORDS]), None);
        let second = slot.write(10 + AGE, &[2; WORDS]).unwrap();
        assert_ne!(first, second);
        assert_eq!(slot.read(first, 10 + AGE), None);
        assert_eq!(slot.read(second, 10 + AGE), Some([2; WORDS]));
    }
}
