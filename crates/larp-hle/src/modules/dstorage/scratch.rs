//! Reuse initialized file and inflate buffers (adapted from eyyun's
//! larpcity/larp #1544). Archive reads and decoded store hits use the same
//! slot. Both slots together retain at most the old store reader's allowance.

use std::cell::RefCell;
use std::collections::TryReserveError;
use std::ops::{Deref, DerefMut};

pub(super) const RETAIN_CAP: usize = 8 << 20;

#[derive(Clone, Copy)]
enum Slot {
    Read,
    Intermediate,
}

thread_local! {
    static IDLE: RefCell<[Vec<u8>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
}

/// A request owns its bytes until its last use, including on decoder replay.
/// The vector keeps its initialized high-water mark. Only the current prefix
/// is visible, and file reads must fill it completely before it can be used.
pub(super) struct Scratch {
    bytes: Vec<u8>,
    len: usize,
    slot: Slot,
}

impl Scratch {
    pub(super) fn read(len: usize) -> Result<Self, TryReserveError> {
        Self::take(Slot::Read, len)
    }

    pub(super) fn intermediate(len: usize) -> Result<Self, TryReserveError> {
        Self::take(Slot::Intermediate, len)
    }

    fn take(slot: Slot, len: usize) -> Result<Self, TryReserveError> {
        let mut bytes = if (1..=RETAIN_CAP).contains(&len) {
            IDLE.with_borrow_mut(|idle| {
                let index = slot as usize;
                let other = 1 - index;
                if len + idle[other].capacity() > RETAIN_CAP {
                    // The other stage has room we cannot retain twice. Keep the
                    // smaller buffer available if both stages run together.
                    if idle[other].len() < len {
                        return Vec::new();
                    }
                    idle.swap(index, other);
                }
                std::mem::take(&mut idle[index])
            })
        } else {
            Vec::new()
        };
        if bytes.len() < len {
            bytes.try_reserve_exact(len - bytes.len())?;
            bytes.resize(len, 0);
        }
        Ok(Self { bytes, len, slot })
    }

    pub(super) fn truncate(&mut self, len: usize) {
        self.len = self.len.min(len);
    }
}

impl Deref for Scratch {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

impl DerefMut for Scratch {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.bytes[..self.len]
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let cap = self.bytes.capacity();
        if !(1..=RETAIN_CAP).contains(&cap) {
            return;
        }
        let _ = IDLE.try_with(|cell| {
            let Ok(mut idle) = cell.try_borrow_mut() else {
                return;
            };
            let slot = self.slot as usize;
            if cap > idle[slot].capacity() && cap + idle[1 - slot].capacity() <= RETAIN_CAP {
                idle[slot] = std::mem::take(&mut self.bytes);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_stages_expose_only_their_prefix_and_reuse_initialized_bytes() {
        let mut source = Scratch::read(8192).unwrap();
        source.fill(0x2a);
        let mut packed = Scratch::intermediate(16384).unwrap();
        packed.fill(0x7a);
        packed.truncate(12);
        assert_eq!(&*packed, &[0x7a; 12]);
        assert_eq!(&*source, &[0x2a; 8192]);
        let addresses = (source.as_ptr(), packed.as_ptr());
        drop((source, packed));
        let source = Scratch::read(4).unwrap();
        let packed = Scratch::intermediate(512).unwrap();
        assert_eq!((source.as_ptr(), packed.as_ptr()), addresses);
        assert_eq!(&*source, &[0x2a; 4]);
        assert_eq!(&*packed, &[0x7a; 512]);
    }

    #[test]
    fn a_large_idle_intermediate_can_serve_reads() {
        let packed = Scratch::intermediate(RETAIN_CAP).unwrap();
        let at = packed.as_ptr();
        drop(packed);
        for _ in 0..3 {
            let source = Scratch::read(1 << 20).unwrap();
            assert_eq!(source.as_ptr(), at);
            assert_eq!(source.len(), 1 << 20);
        }
        IDLE.with_borrow(|idle| assert_eq!(idle.iter().map(Vec::capacity).sum::<usize>(), RETAIN_CAP));
    }

    #[test]
    fn intermediate_can_reuse_a_large_read_buffer_and_keep_both_allocations() {
        const MIB: usize = 1 << 20;
        let mut read = Scratch::read(RETAIN_CAP - MIB).unwrap();
        let mut small = Scratch::intermediate(MIB).unwrap();
        let addresses = (read.as_ptr(), small.as_ptr());
        read[0] = 0x2a;
        small[0] = 0x7a;
        drop((read, small));

        for _ in 0..3 {
            let mut packed = Scratch::intermediate(2 * MIB).unwrap();
            let read = Scratch::read(4).unwrap();
            assert_eq!((packed.as_ptr(), read.as_ptr()), addresses);
            assert_eq!(packed.len(), 2 * MIB);
            assert_eq!((packed[0], read[0]), (0x2a, 0x7a));
            packed.truncate(12);
        }
    }

    #[test]
    fn a_larger_read_leaves_the_small_buffer_for_concurrent_output() {
        const MIB: usize = 1 << 20;
        let small = Scratch::read(MIB).unwrap();
        let large = Scratch::intermediate(RETAIN_CAP - MIB).unwrap();
        let addresses = (large.as_ptr(), small.as_ptr());
        drop((small, large));

        for _ in 0..3 {
            let read = Scratch::read(MIB + 512).unwrap();
            let packed = Scratch::intermediate(MIB).unwrap();
            assert_eq!((read.as_ptr(), packed.as_ptr()), addresses);
        }
    }

    #[test]
    fn two_stages_share_one_retention_limit_and_outliers_leave_warm_storage_intact() {
        let source = Scratch::read(RETAIN_CAP / 2).unwrap();
        let at = source.as_ptr();
        drop(source);
        drop(Scratch::intermediate(RETAIN_CAP / 2).unwrap());
        drop(Scratch::read(RETAIN_CAP / 2 + 1).unwrap());
        drop(Scratch::intermediate(RETAIN_CAP / 2 + 1).unwrap());
        drop(Scratch::read(RETAIN_CAP + 1).unwrap());
        IDLE.with_borrow(|idle| {
            assert!(idle.iter().map(Vec::capacity).sum::<usize>() <= RETAIN_CAP)
        });
        assert_eq!(Scratch::read(1).unwrap().as_ptr(), at);
    }
}
