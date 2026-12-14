//! The title's views of its physical pages, as the runtime maps them
//! (`larp_hle` xmem: each allocation of physical pages a section, each
//! mapping a view of consecutive pages of it): which title memory views
//! show now ([`shown`], what makes it readable in place), and which other
//! addresses show the same bytes ([`aliases_of_block`], [`aliases_of_range`],
//! for the write guards).

use std::collections::BTreeMap;
use std::sync::RwLock;
use std::sync::atomic::{
    AtomicBool, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};

/// The unit of [`Views::by_section`]: the write guards' block.
const ALIAS_BLOCK: usize = 64 << 10;

/// Maximum number of coalesced contiguous spans published in the lock-free
/// [`SHOWN`] cache. Beyond this, [`shown`] falls back to [`VIEWS`]'s read lock.
const SHOWN_INLINE: usize = 64;

#[inline]
fn is_whole_aligned(at: usize, len: usize, offset: u64) -> bool {
    at.is_multiple_of(ALIAS_BLOCK) && offset.is_multiple_of(ALIAS_BLOCK as u64) && len.is_multiple_of(ALIAS_BLOCK)
}

#[inline]
fn aligned_blocks(at: usize, len: usize, offset: u64) -> Option<(u64, usize)> {
    if !at.is_multiple_of(ALIAS_BLOCK) || !offset.is_multiple_of(ALIAS_BLOCK as u64) {
        return None;
    }
    let blocks = len / ALIAS_BLOCK;
    (blocks > 0).then_some((offset / ALIAS_BLOCK as u64, blocks))
}

/// View-level index of one section's block-aligned mappings, bucketed by
/// power-of-two block count (`block_count.ilog2()`).
#[derive(Default)]
struct SectionIndex {
    /// Active size classes sorted by `class = block_count.ilog2()`, each
    /// mapping `(section_block, view_base) -> block_count`.
    classes: Vec<(u8, BTreeMap<(u64, usize), usize>)>,
    count: usize,
    /// Active non-empty views in this section not fully covered by `classes`
    /// (unaligned base/offset or non-block-multiple length). While > 0,
    /// `insert_view` conservatively keeps `watch::views_mapped` enabled.
    unindexed: usize,
    /// True once any two indexed views in this section overlap in section-block
    /// space; cleared whenever `count <= 1`.
    has_overlap: bool,
}

impl SectionIndex {
    fn is_empty(&self) -> bool {
        self.count == 0 && self.unindexed == 0
    }

    fn each_overlapping(&self, start: u64, end: u64, mut f: impl FnMut(u64, u64, usize) -> bool) {
        debug_assert!(start < end);
        for &(class, ref map) in &self.classes {
            let max_len = (1u64 << (u32::from(class) + 1)) - 1;
            let lo = start.saturating_sub(max_len - 1);
            for (&(v_blk, v_at), &v_cnt) in map.range((lo, 0)..(end, 0)) {
                let v_end = v_blk.saturating_add(v_cnt as u64);
                if v_end > start && !f(v_blk, v_end, v_at) {
                    return;
                }
            }
        }
    }

    /// Inserts an aligned view and returns whether it overlapped an existing one.
    fn insert(&mut self, sec_block: u64, view_at: usize, block_count: usize) -> bool {
        debug_assert!(block_count > 0);
        let mut overlaps = false;
        if self.count > 0 {
            self.each_overlapping(sec_block, sec_block.saturating_add(block_count as u64), |_, _, _| {
                overlaps = true;
                false
            });
            self.has_overlap |= overlaps;
        }
        let class = block_count.ilog2() as u8;
        let inserted = match self.classes.binary_search_by_key(&class, |&(c, _)| c) {
            Ok(i) => self.classes[i].1.insert((sec_block, view_at), block_count).is_none(),
            Err(i) => {
                self.classes.insert(i, (class, BTreeMap::from([((sec_block, view_at), block_count)])));
                true
            }
        };
        self.count += usize::from(inserted);
        overlaps
    }

    fn remove(&mut self, sec_block: u64, view_at: usize, block_count: usize) {
        let class = block_count.ilog2() as u8;
        if let Ok(i) = self.classes.binary_search_by_key(&class, |&(c, _)| c)
            && self.classes[i].1.remove(&(sec_block, view_at)).is_some()
        {
            self.count -= 1;
            if self.classes[i].1.is_empty() {
                self.classes.remove(i);
            }
            if self.count <= 1 {
                self.has_overlap = false;
            }
        }
    }

    fn views_overlapping(&self, start: u64, end: u64, out: &mut Vec<(u64, u64, usize)>) {
        out.clear();
        self.each_overlapping(start, end, |s, e, a| {
            out.push((s, e, a));
            true
        });
    }

    fn aliases_at_into(&self, sec_block: u64, exclude_at: usize, out: &mut Vec<usize>) {
        out.clear();
        self.each_overlapping(sec_block, sec_block.saturating_add(1), |v_blk, _, v_at| {
            let alias = v_at + ((sec_block - v_blk) as usize) * ALIAS_BLOCK;
            if alias != exclude_at {
                out.push(alias);
            }
            true
        });
        if out.len() > 1 {
            out.sort_unstable();
            out.dedup();
        }
    }
}

/// Lock-free seqlock cache of coalesced `[start, end)` mapped spans for [`shown`].
///
/// Adjacent views (e.g. hundreds of 4 MiB views across a 6.1 GiB region)
/// coalesce into a handful of contiguous spans. Readers verify an even
/// sequence number with zero locks and zero atomic RMWs, falling back to
/// [`VIEWS`]'s read lock while a writer updates or if `spans.len() > SHOWN_INLINE`.
struct ShownCache {
    seq: AtomicUsize,
    count: AtomicUsize,
    slots: [(AtomicUsize, AtomicUsize); SHOWN_INLINE],
}

impl ShownCache {
    const fn new() -> Self {
        Self {
            seq: AtomicUsize::new(0),
            count: AtomicUsize::new(0),
            slots: [const { (AtomicUsize::new(0), AtomicUsize::new(0)) }; SHOWN_INLINE],
        }
    }

    /// Publishes `spans` into the lock-free snapshot (caller holds `VIEWS` write lock).
    fn publish(&self, spans: &BTreeMap<usize, usize>) {
        let n = spans.len();
        if n > SHOWN_INLINE && self.count.load(Relaxed) == usize::MAX {
            return;
        }
        let s = self.seq.load(Relaxed);
        self.seq.store(s.wrapping_add(1), Relaxed);
        std::sync::atomic::fence(Release);
        if n <= SHOWN_INLINE {
            for (i, (&start, &end)) in spans.iter().enumerate() {
                self.slots[i].0.store(start, Relaxed);
                self.slots[i].1.store(end, Relaxed);
            }
            self.count.store(n, Relaxed);
        } else {
            self.count.store(usize::MAX, Relaxed);
        }
        self.seq.store(s.wrapping_add(2), Release);
    }

    #[inline]
    fn try_contains(&self, at: usize, end: usize) -> Option<bool> {
        let s1 = self.seq.load(Acquire);
        let count = self.count.load(Relaxed);
        if s1 & 1 != 0 || count > SHOWN_INLINE { return None; }
        let (mut lo, mut hi) = (0usize, count);
        while lo < hi {
            let mid = lo + ((hi - lo) >> 1);
            if self.slots[mid].0.load(Relaxed) <= at { lo = mid + 1; } else { hi = mid; }
        }
        let found = lo > 0 && {
            let (b, e) = (self.slots[lo - 1].0.load(Relaxed), self.slots[lo - 1].1.load(Relaxed));
            b <= at && end <= e
        };
        std::sync::atomic::fence(Acquire);
        (self.seq.load(Relaxed) == s1).then_some(found)
    }
}

struct Views {
    /// By address: bytes, the section's handle, the offset in it.
    views: BTreeMap<usize, (usize, usize, u64)>,
    /// Maximal coalesced contiguous non-empty `[start, end)` spans of `views`.
    spans: BTreeMap<usize, usize>,
    /// By section handle: block-aligned views of that section (e.g. Bink's
    /// video planes mapped at more than one address for [`aliases_of_block`]).
    by_section: BTreeMap<usize, SectionIndex>,
}

static VIEWS: RwLock<Views> = RwLock::new(Views::new());
static SHOWN: ShownCache = ShownCache::new();
static HAS_VIEWS: AtomicBool = AtomicBool::new(false);

impl Views {
    const fn new() -> Self {
        Self { views: BTreeMap::new(), spans: BTreeMap::new(), by_section: BTreeMap::new() }
    }

    fn add_index(&mut self, at: usize, (len, section, offset): (usize, usize, u64)) -> bool {
        if len == 0 { return false; }
        let index = self.by_section.entry(section).or_default();
        if !is_whole_aligned(at, len, offset) { index.unindexed += 1; }
        let overlaps = aligned_blocks(at, len, offset).is_some_and(|(blk, n)| index.insert(blk, at, n));
        overlaps || index.unindexed > 0
    }

    fn remove_index(&mut self, at: usize, (len, section, offset): (usize, usize, u64)) {
        if len == 0 { return; }
        if let Some(index) = self.by_section.get_mut(&section) {
            if !is_whole_aligned(at, len, offset) { index.unindexed = index.unindexed.saturating_sub(1); }
            if let Some((sec_block, blocks)) = aligned_blocks(at, len, offset) { index.remove(sec_block, at, blocks); }
            if index.is_empty() { self.by_section.remove(&section); }
        }
    }

    fn add_span(&mut self, at: usize, len: usize) -> bool {
        let end = at.saturating_add(len);
        if len == 0 || end <= at { return false; }
        let (mut new_start, mut new_end) = (at, end);
        if let Some((&ps, &pe)) = self.spans.range(..=at).next_back() {
            if pe >= end { return false; }
            if pe >= at {
                self.spans.remove(&ps);
                new_start = ps;
            }
        }
        while let Some((&ns, &ne)) = self.spans.range(new_start..=new_end).next() {
            self.spans.remove(&ns);
            new_end = new_end.max(ne);
        }
        self.spans.insert(new_start, new_end);
        true
    }

    fn remove_span(&mut self, r_start: usize, r_len: usize) -> bool {
        let r_end = r_start.saturating_add(r_len);
        if r_len == 0 || r_end <= r_start { return false; }
        let Some((&s, &e)) = self.spans.range(..=r_start).next_back().filter(|&(_, &e)| e > r_start) else { return false };
        self.spans.remove(&s);
        if s < r_start { self.spans.insert(s, r_start); }
        if r_end < e { self.spans.insert(r_end, e); }
        if let Some((&vb, &(vlen, ..))) = self.views.range(..=r_start).next_back() && vb.saturating_add(vlen) > r_start {
            self.add_span(vb, vlen);
        }
        let after = r_start.saturating_add(1);
        if after < r_end && self.views.range(after..r_end).next().is_some() {
            let rest: Vec<(usize, usize)> = self.views.range(after..r_end).map(|(&b, &(n, ..))| (b, n)).collect();
            for (vb, vlen) in rest { self.add_span(vb, vlen); }
        }
        true
    }

    /// Inserts or replaces a view and returns `(spans_changed, needs_notify)`.
    fn insert_view(&mut self, at: usize, len: usize, section: usize, offset: u64) -> (bool, bool) {
        let spans_changed = if let Some(old) = self.views.insert(at, (len, section, offset)) {
            self.remove_index(at, old);
            if old.0 == len { false } else { self.remove_span(at, old.0) | self.add_span(at, len) }
        } else {
            self.add_span(at, len)
        };
        let may_alias = self.add_index(at, (len, section, offset));
        if len == 0 { return (spans_changed, false); }
        let (end, after) = (at.saturating_add(len), at.saturating_add(1));
        (spans_changed, may_alias || (after < end && self.views.range(after..end).next().is_some()))
    }

    /// Removes all views touching `[at, at + len)`. Returns `(views_changed, spans_changed)`.
    fn remove_views(&mut self, at: usize, len: usize) -> (bool, bool) {
        if len == 0 || self.views.is_empty() { return (false, false); }
        let (end, after) = (at.saturating_add(len), at.saturating_add(1));
        let first = self.views.range(..=at).next_back().filter(|(b, w)| (**b).saturating_add(w.0) > at).map(|(&b, _)| b);
        if !(after < end && self.views.range(after..end).next().is_some()) {
            let Some(base) = first else { return (false, false) };
            let Some(view) = self.views.remove(&base) else { return (false, false) };
            self.remove_index(base, view);
            return (true, self.remove_span(base, view.0));
        }
        let gone: Vec<usize> = first.into_iter().chain(self.views.range(after..end).map(|(&b, _)| b)).collect();
        let (mut vc, mut sc) = (false, false);
        for base in gone {
            if let Some(view) = self.views.remove(&base) {
                self.remove_index(base, view);
                sc |= self.remove_span(base, view.0);
                vc = true;
            }
        }
        (vc, sc)
    }

    fn contains_span(&self, at: usize, end: usize) -> bool {
        self.spans.range(..=at).next_back().is_some_and(|(_, &span_end)| end <= span_end)
    }

    fn aliases_of_block(&self, block: usize) -> Vec<usize> {
        let Some((&base, &(len, section, offset))) = self.views.range(..=block).next_back().filter(|(b, w)| (**b).saturating_add(w.0) > block) else { return Vec::new() };
        let sec_off = offset + (block - base) as u64;
        if !sec_off.is_multiple_of(ALIAS_BLOCK as u64) { return Vec::new(); }
        let Some(index) = self.by_section.get(&section) else { return Vec::new() };
        if !index.has_overlap && aligned_blocks(base, len, offset).is_some_and(|(_, blocks)| block - base < blocks * ALIAS_BLOCK) { return Vec::new(); }
        let mut out = Vec::new();
        index.aliases_at_into(sec_off / ALIAS_BLOCK as u64, block, &mut out);
        out
    }

    fn aliases_of_range(&self, at: usize, len: usize, fewer_than: usize, mut each: impl FnMut(usize)) {
        if len == 0 || fewer_than == 0 || self.views.is_empty() {
            return;
        }
        let (first, end) = (at / ALIAS_BLOCK, at.saturating_add(len).div_ceil(ALIAS_BLOCK));
        let (mut buf, mut overlapping) = (Vec::new(), Vec::new());
        let mut b = first;
        while b < end {
            let block = b * ALIAS_BLOCK;
            let Some((&base, &(vlen, section, offset))) =
                self.views.range(..=block).next_back().filter(|(base, w)| (**base).saturating_add(w.0) > block)
            else {
                if let Some((&next_base, _)) = self.views.range(block.saturating_add(1)..).next() {
                    b = (next_base / ALIAS_BLOCK).max(b + 1);
                } else {
                    break;
                }
                continue;
            };
            let Some(index) = self.by_section.get(&section).filter(|idx| idx.count > 0) else {
                b = base.saturating_add(vlen).div_ceil(ALIAS_BLOCK).max(b + 1);
                continue;
            };
            // Aligned view run: one section-index query covers all consecutive blocks in this view.
            if let Some((v_sec_blk, v_blocks)) = aligned_blocks(base, vlen, offset) {
                let aligned_end = base.saturating_add(v_blocks * ALIAS_BLOCK);
                if block < aligned_end {
                    let mut run_end_b = end.min(aligned_end / ALIAS_BLOCK);
                    if let Some((&nb, _)) = self.views.range(block.saturating_add(1)..aligned_end).next() {
                        run_end_b = run_end_b.min((nb / ALIAS_BLOCK).max(b + 1));
                    }
                    if index.has_overlap {
                        let (run_blocks, sec_blk0) = (run_end_b - b, v_sec_blk + ((block - base) / ALIAS_BLOCK) as u64);
                        index.views_overlapping(sec_blk0, sec_blk0 + run_blocks as u64, &mut overlapping);
                        let other = overlapping.len() > 1
                            || overlapping.first().is_some_and(|&(vb, _, va)| vb != v_sec_blk || va != base);
                        if other {
                            for k in 0..run_blocks {
                                let (cur_block, cur_sec) = ((b + k) * ALIAS_BLOCK, sec_blk0 + k as u64);
                                buf.clear();
                                for &(v_blk, v_end, v_at) in &overlapping {
                                    if cur_sec >= v_blk && cur_sec < v_end {
                                        let alias = v_at + ((cur_sec - v_blk) as usize) * ALIAS_BLOCK;
                                        if alias != cur_block { buf.push(alias); }
                                    }
                                }
                                if buf.len() > 1 { buf.sort_unstable(); buf.dedup(); }
                                if buf.len() < fewer_than { buf.iter().copied().for_each(&mut each); }
                            }
                        }
                    }
                    b = run_end_b;
                    continue;
                }
            }
            let sec_off = offset + (block - base) as u64;
            if sec_off.is_multiple_of(ALIAS_BLOCK as u64) {
                index.aliases_at_into(sec_off / ALIAS_BLOCK as u64, block, &mut buf);
                if buf.len() < fewer_than { buf.iter().copied().for_each(&mut each); }
            }
            b += 1;
        }
    }
}

/// The other addresses (block starts) whose views show the same section
/// bytes as the block at `block` (a block start), if a view holds it.
pub(crate) fn aliases_of_block(block: usize) -> Vec<usize> {
    if !HAS_VIEWS.load(Acquire) {
        return Vec::new();
    }
    views_read().aliases_of_block(block)
}

/// For each block of `[at, at + len)` (block starts, from the one `at`
/// lies in): the other addresses that show its bytes, as
/// [`aliases_of_block`] gives them, where they are fewer than `fewer_than`
/// (else none). One look at the views for the whole range.
pub(crate) fn aliases_of_range(at: usize, len: usize, fewer_than: usize, each: impl FnMut(usize)) {
    if !HAS_VIEWS.load(Acquire) {
        return;
    }
    views_read().aliases_of_range(at, len, fewer_than, each);
}

fn views_read() -> std::sync::RwLockReadGuard<'static, Views> {
    VIEWS.read().unwrap_or_else(|e| e.into_inner())
}

fn views_write() -> std::sync::RwLockWriteGuard<'static, Views> {
    VIEWS.write().unwrap_or_else(|e| e.into_inner())
}

/// The runtime mapped `[at, at + len)` as a view of `section` from
/// `offset` on. Call after [`crate::title_memory_remapped`] of the range.
pub fn title_memory_view(at: usize, len: usize, section: usize, offset: u64) {
    let needs_notify = {
        let mut v = views_write();
        let (spans_changed, notify) = v.insert_view(at, len, section, offset);
        if spans_changed {
            SHOWN.publish(&v.spans);
        }
        HAS_VIEWS.store(!v.views.is_empty(), Release);
        notify
    };
    if needs_notify {
        // Writable from now on: guarded blocks at other addresses of these
        // bytes are noted written (`crate::watch`; not under our lock, which
        // the guards take after their own).
        crate::watch::views_mapped(at, len);
    }
}

/// What `[at, at + len)` showed is gone ([`crate::title_memory_remapped`]):
/// the views that touch it are forgotten (the runtime tells again those it
/// maps anew).
pub(crate) fn views_gone(at: usize, len: usize) {
    if len == 0 || !HAS_VIEWS.load(Acquire) {
        return;
    }
    let mut v = views_write();
    let (views_changed, spans_changed) = v.remove_views(at, len);
    if spans_changed {
        SHOWN.publish(&v.spans);
    }
    if views_changed {
        HAS_VIEWS.store(!v.views.is_empty(), Release);
    }
}

/// Whether views the runtime mapped show every byte of `[at, at + len)`
/// now (`crate::safecopy::read`: what makes a step's source readable
/// in place). Holds only while the caller excludes changes of the mapping
/// over the range (`crate::watch::title_memory_reading_now`).
pub(crate) fn shown(at: usize, len: usize) -> bool {
    let Some(end) = at.checked_add(len.max(1)) else {
        return false;
    };
    SHOWN.try_contains(at, end).unwrap_or_else(|| views_read().contains_span(at, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::Barrier;

    /// Maps `[at, at + len)` as a view of `section` from `offset`, as
    /// [`title_memory_view`] does, without telling the write guards.
    fn map(at: usize, len: usize, section: usize, offset: u64) {
        let mut v = views_write();
        if v.insert_view(at, len, section, offset).0 {
            SHOWN.publish(&v.spans);
        }
        HAS_VIEWS.store(!v.views.is_empty(), Release);
    }

    /// What [`aliases_of_range`] gives, as the blocks' own answers would.
    fn by_block(at: usize, len: usize, fewer_than: usize) -> Vec<usize> {
        (at / ALIAS_BLOCK..(at + len).div_ceil(ALIAS_BLOCK))
            .flat_map(|b| {
                let aliases = aliases_of_block(b * ALIAS_BLOCK);
                if aliases.len() < fewer_than {
                    aliases
                } else {
                    Vec::new()
                }
            })
            .collect()
    }

    fn by_range(at: usize, len: usize, fewer_than: usize) -> Vec<usize> {
        let mut out = Vec::new();
        aliases_of_range(at, len, fewer_than, |a| out.push(a));
        out
    }

    #[test]
    fn a_range_gives_what_its_blocks_give() {
        let (section, base) = (0x5ec7_1001, 0x7400_0000_0000);
        let b = ALIAS_BLOCK;
        // Two views of 8 blocks, the second an alias of the first's last 4
        // and 4 blocks of their own; a third view at an unaligned address;
        // and a hole between the views.
        map(base, 8 * b, section, 0);
        map(base + 16 * b, 8 * b, section, 4 * b as u64);
        map(base + 30 * b + 0x1000, 2 * b, section, 0);
        // A block shown at 5 other addresses: listed under 6, not under 5.
        for i in 0..5 {
            map(base + (40 + i) * b, b, section, 2 * b as u64);
        }
        for (at, len) in [
            (base, 8 * b),
            (base + 16 * b, 8 * b),
            (base + 4 * b + 0x10, 20 * b),
            (base, 46 * b),
            (base + 29 * b, 3 * b),
        ] {
            for fewer_than in [5, 6, 64] {
                assert_eq!(
                    by_range(at, len, fewer_than),
                    by_block(at, len, fewer_than),
                    "at {at:#x} len {len:#x} under {fewer_than}"
                );
            }
        }
        // The second view's first 4 blocks show the first view's last 4.
        assert_eq!(
            by_range(base + 16 * b, 4 * b, 64),
            (4..8).map(|i| base + i * b).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_range_no_view_holds_has_no_aliases() {
        assert!(by_range(0x7500_0000_0000, 8 * ALIAS_BLOCK, 64).is_empty());
    }

    #[test]
    fn cuts_joins_and_address_reuse_match_a_page_grid() {
        use std::ops::Range;

        const BASE: usize = 0x7700_0000_0000;
        const BLOCKS: usize = 32;
        let (a, b) = (0x5ec7_1003, 0x5ec7_1004);
        let address = |i: usize| BASE + i * ALIAS_BLOCK;
        let mut mapped: Vec<(Range<usize>, usize, usize)> = Vec::new();
        let mut step = 0;
        let mut update = |range: Range<usize>, source: Option<(usize, usize)>| {
            step += 1;
            let at = address(range.start);
            let len = range.len() * ALIAS_BLOCK;
            if let Some((section, offset)) = source {
                map(at, len, section, (offset * ALIAS_BLOCK) as u64);
                mapped.retain(|(r, ..)| r.start != range.start);
                mapped.push((range, section, offset));
            } else {
                views_gone(at, len);
                // Even a partial cut retires the whole view until xmem
                // announces the surviving pieces separately.
                mapped.retain(|(r, ..)| r.end <= range.start || r.start >= range.end);
            }

            // Rebuild from scratch, without either of the two indexes.
            let mut pages = [None; BLOCKS];
            for (r, section, offset) in &mapped {
                for (delta, i) in r.clone().enumerate() {
                    assert!(pages[i].replace((*section, *offset + delta)).is_none());
                }
            }
            let mut expected = Vec::new();
            for (i, &key) in pages.iter().enumerate() {
                let mut covered = true;
                for (j, page) in pages.iter().enumerate().skip(i) {
                    covered &= page.is_some();
                    assert_eq!(
                        shown(address(i), address(j + 1) - address(i)),
                        covered,
                        "step {step}, blocks {i}..={j}"
                    );
                }
                let aliases: Vec<_> = (0..BLOCKS)
                    .filter(|&j| j != i && key.is_some() && pages[j] == key)
                    .map(address)
                    .collect();
                assert_eq!(aliases_of_block(address(i)), aliases, "step {step}, block {i}");
                expected.extend(aliases);
            }
            assert_eq!(by_range(BASE, BLOCKS * ALIAS_BLOCK, BLOCKS), expected, "step {step}");
        };

        // Keep both sources visible so stale reverse entries are observable
        // even when the middle is empty. Insert enough scattered views to
        // exercise more than one tree node, then retire them in one sweep.
        update(0..8, Some((a, 0)));
        update(24..32, Some((b, 0)));
        for i in 0..16 {
            let start = 8 + (i * 5) % 16;
            update(start..start + 1, Some((if i < 8 { a } else { b }, i % 8)));
        }
        update(8..24, None);
        update(8..16, Some((a, 0)));
        for source in [(a, 2), (b, 2), (a, 3), (b, 3)] {
            update(10..13, None);
            update(8..10, Some((a, 0)));
            update(13..16, Some((a, 5)));
            update(10..13, Some(source));
            update(10..13, None);
            update(10..13, None);
            // xmem lifts both neighbours before publishing the joined view.
            update(8..10, None);
            update(13..16, None);
            update(8..16, Some((a, 0)));
        }
        // A shorter replacement at the same base must drop the old tail.
        update(8..11, Some((b, 4)));
        update(0..BLOCKS, None);
    }

    /// Not a check: how long the views of a frame reset take to look up, by
    /// block and by range (`cargo test --release -p larp-gpu -- --ignored
    /// --nocapture titleviews`). The shape measured in game: about 28,000
    /// views, most of 5 to 33 or more blocks, most blocks shown at a few
    /// other addresses.
    #[test]
    #[ignore]
    fn time_a_frame_reset_of_views() {
        let (section, base) = (0x5ec7_1002, 0x7600_0000_0000);
        let b = ALIAS_BLOCK;
        let (views_n, blocks, shown_at) = (28_000usize, 24usize, 4usize);
        let mut ranges = Vec::new();
        for i in 0..views_n {
            let at = base + i * (blocks + 1) * b;
            // Every `shown_at` views show the same bytes.
            map(
                at,
                blocks * b,
                section,
                ((i / shown_at) * blocks * b) as u64,
            );
            ranges.push(at);
        }
        let t = std::time::Instant::now();
        let mut n = 0;
        for &at in &ranges {
            n += by_block(at, blocks * b, 64).len();
        }
        let old = t.elapsed();
        let t = std::time::Instant::now();
        let mut m = 0;
        for &at in &ranges {
            aliases_of_range(at, blocks * b, 64, |_| m += 1);
        }
        let new = t.elapsed();
        assert_eq!(n, m);
        println!(
            "{views_n} views of {blocks} blocks, each shown at {shown_at} addresses: by block {old:?}, by range {new:?} ({n} aliases)"
        );
    }

    /// Reference implementation mirroring the original `BTreeMap` + per-block
    /// `BTreeSet` table, used for randomized equivalence testing and benchmarks.
    #[derive(Default)]
    struct ReferenceViews {
        views: BTreeMap<usize, (usize, usize, u64)>,
        by_bytes: BTreeMap<(usize, u64), BTreeSet<usize>>,
    }

    impl ReferenceViews {
        fn index(&mut self, at: usize, (len, section, offset): (usize, usize, u64), add: bool) {
            let Some((sec_block, blocks)) = aligned_blocks(at, len, offset) else { return };
            for i in 0..blocks {
                let (key, addr) = ((section, (sec_block + i as u64) * ALIAS_BLOCK as u64), at + i * ALIAS_BLOCK);
                if add {
                    self.by_bytes.entry(key).or_default().insert(addr);
                } else if let Some(set) = self.by_bytes.get_mut(&key) {
                    set.remove(&addr);
                    if set.is_empty() { self.by_bytes.remove(&key); }
                }
            }
        }
        fn insert_view(&mut self, at: usize, len: usize, section: usize, offset: u64) {
            if let Some(old) = self.views.insert(at, (len, section, offset)) { self.index(at, old, false); }
            self.index(at, (len, section, offset), true);
        }
        fn remove_views(&mut self, at: usize, len: usize) {
            if len == 0 || self.views.is_empty() { return; }
            let (end, after) = (at.saturating_add(len), at.saturating_add(1));
            let first = self.views.range(..=at).next_back().filter(|(b, w)| (**b).saturating_add(w.0) > at).map(|(&b, _)| b);
            let gone: Vec<usize> = first.into_iter().chain((after < end).then(|| self.views.range(after..end).map(|(&b, _)| b)).into_iter().flatten()).collect();
            for base in gone {
                if let Some(view) = self.views.remove(&base) { self.index(base, view, false); }
            }
        }
        fn shown(&self, at: usize, len: usize) -> bool {
            let Some(end) = at.checked_add(len.max(1)) else { return false };
            let Some((&base, &(bytes, ..))) = self.views.range(..=at).next_back().filter(|(b, w)| (**b).saturating_add(w.0) > at) else { return false };
            let mut reached = base.saturating_add(bytes);
            while reached < end {
                let Some(&(bytes, ..)) = self.views.get(&reached).filter(|w| w.0 > 0) else { return false };
                reached = reached.saturating_add(bytes);
            }
            true
        }
        fn aliases_of_block(&self, block: usize) -> Vec<usize> {
            let Some((&base, &(_, section, offset))) = self.views.range(..=block).next_back().filter(|(b, w)| (**b).saturating_add(w.0) > block) else { return Vec::new() };
            let key = (section, offset + (block - base) as u64);
            self.by_bytes.get(&key).map(|s| s.iter().copied().filter(|&a| a != block).collect()).unwrap_or_default()
        }
    }

    #[test]
    fn coalescing_overflow_aliases_and_global_api() {
        let (mut views, cache, mut reference) = (Views::new(), ShownCache::new(), ReferenceViews::default());
        let check = |v: &Views, c: &ShownCache, at: usize, len: usize| {
            let end = at.checked_add(len.max(1)).unwrap();
            let slow = v.contains_span(at, end);
            if let Some(fast) = c.try_contains(at, end) { assert_eq!(fast, slow); }
            slow
        };
        assert_eq!(views.insert_view(0x10_0000, ALIAS_BLOCK, 1, 0), (true, false));
        assert_eq!(views.insert_view(0x11_0000, ALIAS_BLOCK, 2, 0), (true, false));
        cache.publish(&views.spans);
        assert_eq!(views.spans.len(), 1);
        assert!(check(&views, &cache, 0x10_0000, 2 * ALIAS_BLOCK) && check(&views, &cache, 0x11_FFFF, 0));
        assert!(!check(&views, &cache, 0x12_0000, 0) && !check(&views, &cache, 0x10_0000, 2 * ALIAS_BLOCK + 1));
        assert_eq!(views.remove_views(0x10_0000, ALIAS_BLOCK), (true, true));
        assert_eq!(views.remove_views(0x11_0000, 0), (false, false));
        cache.publish(&views.spans);
        assert!(!check(&views, &cache, 0x10_0000, 1) && check(&views, &cache, 0x11_0000, ALIAS_BLOCK));

        let slot = |i: usize| 0x1000_0000 + i * 2 * ALIAS_BLOCK;
        for i in 0..(SHOWN_INLINE + 16) { views.insert_view(slot(i), ALIAS_BLOCK, 10, (i * ALIAS_BLOCK) as u64); }
        cache.publish(&views.spans);
        assert_eq!(cache.count.load(Relaxed), usize::MAX);
        assert!(cache.try_contains(slot(0), slot(0) + 1).is_none());
        for i in 0..(SHOWN_INLINE + 16) {
            assert!(check(&views, &cache, slot(i), ALIAS_BLOCK) && !check(&views, &cache, slot(i) + ALIAS_BLOCK, ALIAS_BLOCK));
        }
        for i in 20..(SHOWN_INLINE + 16) { views.remove_views(slot(i), ALIAS_BLOCK); }
        cache.publish(&views.spans);
        assert!((9..=SHOWN_INLINE).contains(&cache.count.load(Relaxed)));
        for i in 0..20 {
            assert_eq!(cache.try_contains(slot(i), slot(i) + ALIAS_BLOCK), Some(true));
            assert_eq!(cache.try_contains(slot(i) + ALIAS_BLOCK, slot(i) + ALIAS_BLOCK + 1), Some(false));
        }

        let mut aviews = Views::new();
        for (at, len, sec, off, expect) in [
            (0x1_0000_0000, 64 * ALIAS_BLOCK, 7, 0u64, false),
            (0x2_0000_0000, 2 * ALIAS_BLOCK, 7, (3 * ALIAS_BLOCK) as u64, true),
            (0x3_0000_0000, ALIAS_BLOCK, 7, (4 * ALIAS_BLOCK) as u64, true),
            (0x4_0000_1000, 2 * ALIAS_BLOCK, 7, (ALIAS_BLOCK - 0x1000) as u64, true),
        ] {
            assert_eq!(aviews.insert_view(at, len, sec, off).1, expect);
            reference.insert_view(at, len, sec, off);
        }
        for b in [0x1_0000_0000, 0x1_0003_0000, 0x1_0004_0000, 0x1_0005_0000, 0x2_0000_0000, 0x2_0001_0000, 0x3_0000_0000, 0x4_0000_2000, 0x4_0001_2000] {
            assert_eq!(aviews.aliases_of_block(b), reference.aliases_of_block(b), "at {b:#x}");
        }
        for (at, len) in [(0x2_0000_0000, 2 * ALIAS_BLOCK), (0x3_0000_0000, ALIAS_BLOCK)] {
            aviews.remove_views(at, len);
            reference.remove_views(at, len);
        }
        assert_eq!(aviews.aliases_of_block(0x4_0000_2000), reference.aliases_of_block(0x4_0000_2000));
        assert_eq!(aviews.aliases_of_block(0x1_0001_0000), reference.aliases_of_block(0x1_0001_0000));

        // Aligned view added after an existing unaligned/partial view keeps notify on until removed.
        let mut uviews = Views::new();
        assert!(uviews.insert_view(0x2_0000, 0x2_0000, 99, 0x1000).1);
        assert!(uviews.insert_view(0x1_0000, 0x1_0000, 99, 0).1);
        uviews.remove_views(0x2_0000, 0x2_0000);
        assert!(!uviews.insert_view(0x3_0000, 0x1_0000, 99, 0x2_0000).1);
        assert!(uviews.insert_view(0x4_0000, 0x1_8000, 100, 0).1);
        assert!(uviews.insert_view(0x6_0000, 0x1_0000, 100, 0x1_0000).1);

        let (base, alias, section) = (0x6A00_0000_0000usize, 0x6B00_0000_0000usize, 0x7FFF_1234usize);
        title_memory_view(base, 2 * ALIAS_BLOCK, section, 0);
        assert!(shown(base, 2 * ALIAS_BLOCK) && aliases_of_block(base).is_empty());
        title_memory_view(alias, ALIAS_BLOCK, section, ALIAS_BLOCK as u64);
        assert_eq!(aliases_of_block(base + ALIAS_BLOCK), vec![alias]);
        assert_eq!(aliases_of_block(alias), vec![base + ALIAS_BLOCK]);
        views_gone(base, 2 * ALIAS_BLOCK);
        views_gone(alias, ALIAS_BLOCK);
        assert!(!shown(base, 1) && !shown(alias, 1));
    }

    #[test]
    fn randomized_equivalence_with_reference() {
        let (mut views, cache, mut reference) = (Views::new(), ShownCache::new(), ReferenceViews::default());
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        const SLOTS: usize = 48;
        const BASE: usize = 0x10_0000_0000;
        let publish = |sc: bool, v: &Views| if sc { cache.publish(&v.spans); };
        for _ in 0..800 {
            if next() % 10 < 5 {
                let at = BASE + ((next() as usize) % SLOTS) * ALIAS_BLOCK;
                let len = [1, 2, 3, 4, 7, 8, 16][(next() as usize) % 7] * ALIAS_BLOCK;
                let (section, mut sec_off) = (((next() as usize) % 4) + 1, (next() % 24) * ALIAS_BLOCK as u64);
                if next() % 10 == 0 { sec_off += 0x1000; }
                if !((next() % 5) == 0 && views.views.get(&at).is_some_and(|&(old, ..)| len <= old)) {
                    publish(views.remove_views(at, len).1, &views);
                    reference.remove_views(at, len);
                }
                let (sc, notify) = views.insert_view(at, len, section, sec_off);
                publish(sc, &views);
                reference.insert_view(at, len, section, sec_off);
                if !notify {
                    for b in at / ALIAS_BLOCK..at.saturating_add(len).div_ceil(ALIAS_BLOCK) {
                        assert!(reference.aliases_of_block(b * ALIAS_BLOCK).is_empty());
                    }
                }
            } else {
                let (at, len) = (BASE + ((next() as usize) % SLOTS) * ALIAS_BLOCK, ((next() as usize) % 6) * ALIAS_BLOCK);
                publish(views.remove_views(at, len).1, &views);
                reference.remove_views(at, len);
            }
            for _ in 0..8 {
                let at = BASE + (next() as usize) % ((SLOTS + 4) * ALIAS_BLOCK);
                let len = [0, 1, 16, 4096, ALIAS_BLOCK, 3 * ALIAS_BLOCK][(next() as usize) % 6];
                let (expected, end) = (reference.shown(at, len), at + len.max(1));
                assert_eq!(views.contains_span(at, end), expected);
                assert_eq!(cache.try_contains(at, end), Some(expected));
                let block = BASE + ((next() as usize) % (SLOTS + 2)) * ALIAS_BLOCK;
                assert_eq!(views.aliases_of_block(block), reference.aliases_of_block(block));
            }
            let (r_at, r_len) = (BASE + ((next() as usize) % SLOTS) * ALIAS_BLOCK, (((next() as usize) % 10) + 1) * ALIAS_BLOCK);
            let mut got = Vec::new();
            views.aliases_of_range(r_at, r_len, 4, |a| got.push(a));
            let want: Vec<usize> = (r_at / ALIAS_BLOCK..(r_at + r_len).div_ceil(ALIAS_BLOCK))
                .flat_map(|b| { let a = reference.aliases_of_block(b * ALIAS_BLOCK); if a.len() < 4 { a } else { Vec::new() } })
                .collect();
            assert_eq!(got, want);
        }
    }

    #[test]
    fn concurrent_shown_seqlock_stress() {
        // Alternates `slots[0]`/`slots[1]` between Layout A (`[0b,4b)+[8b,12b)`)
        // and Layout B (`[6b,10b)`): torn A.start+B.end matches `[4b,6b)`/`[2b,8b)`,
        // while `[8b,10b)` migrates between `slots[1]` and `slots[0]`.
        let (views, cache, done, start) = (RwLock::new(Views::new()), ShownCache::new(), AtomicBool::new(false), Barrier::new(5));
        let (base, b) = (0x20_0000_0000usize, ALIAS_BLOCK);
        {
            let mut v = views.write().unwrap();
            v.insert_view(base, 4 * b, 1, 0);
            v.insert_view(base + 8 * b, 4 * b, 1, (8 * b) as u64);
            cache.publish(&v.spans);
        }
        let check = |at: usize, len: usize| cache.try_contains(at, at + len).unwrap_or_else(|| views.read().unwrap().contains_span(at, at + len));
        std::thread::scope(|s| {
            for r in 0..4usize {
                let (done, start, check) = (&done, &start, &check);
                s.spawn(move || {
                    start.wait();
                    for i in 0usize.. {
                        if done.load(Acquire) { break; }
                        let off = (i + r * 997) & 0xFFF;
                        assert!(!check(base + 4 * b + off, 2 * b - off), "torn snapshot matched gap");
                        assert!(!check(base + 2 * b, 6 * b), "torn snapshot bridged gap");
                        assert!(check(base + 8 * b + off, 2 * b - off), "torn snapshot missed migrating span");
                    }
                });
            }
            let (views, cache, done, start) = (&views, &cache, &done, &start);
            s.spawn(move || {
                start.wait();
                for round in 0..2_000usize {
                    let mut v = views.write().unwrap();
                    v.remove_views(base, 12 * b);
                    if round & 1 == 0 {
                        v.insert_view(base + 6 * b, 4 * b, 1, (6 * b) as u64);
                    } else {
                        v.insert_view(base, 4 * b, 1, 0);
                        v.insert_view(base + 8 * b, 4 * b, 1, (8 * b) as u64);
                    }
                    if round.is_multiple_of(64) {
                        let overflow = (round / 64) & 1 == 0;
                        for k in 0..(SHOWN_INLINE + 6) {
                            let at = 0x30_0000_0000 + k * 2 * b;
                            if overflow { v.insert_view(at, b, 2, (k * b) as u64); } else { v.remove_views(at, b); }
                        }
                    }
                    cache.publish(&v.spans);
                }
                done.store(true, Release);
            });
        });
    }

    #[test]
    #[ignore = "benchmark"]
    fn benchmark_titleviews_shown_and_map_joined() {
        use std::sync::Mutex;
        use std::time::{Duration, Instant};

        let (mut old_ref, mut new_views, new_cache) = (ReferenceViews::default(), Views::new(), ShownCache::new());
        for region in 0..4usize {
            let rbase = 0x1_0000_0000usize * (region + 1);
            for i in 0..375usize {
                let (len, at, off) = (64 * ALIAS_BLOCK, rbase + i * 64 * ALIAS_BLOCK, (i * 64 * ALIAS_BLOCK) as u64);
                old_ref.insert_view(at, len, region + 1, off);
                new_views.insert_view(at, len, region + 1, off);
            }
        }
        new_cache.publish(&new_views.spans);
        let (old_lock, new_lock) = (Mutex::new(old_ref), RwLock::new(new_views));
        let probes = [(0x1_1234_0000, 0x1000), (0x2_3FFF_F000, 0x2000), (0x4_2000_0000, 0x4000), (0x9_0000_0000, 0x1000)];
        let run_8t = |f: &(dyn Fn(usize, usize) -> bool + Sync)| -> Duration {
            let t = Instant::now();
            std::thread::scope(|s| {
                for _ in 0..8usize {
                    s.spawn(|| {
                        let mut hits = 0usize;
                        for i in 0..500_000usize { hits += usize::from(f(probes[i & 3].0, probes[i & 3].1)); }
                        std::hint::black_box(hits);
                    });
                }
            });
            t.elapsed()
        };
        let old_shown = run_8t(&|at, len| old_lock.lock().unwrap().shown(at, len));
        let new_shown = run_8t(&|at, len| new_cache.try_contains(at, at + len.max(1)).unwrap_or_else(|| new_lock.read().unwrap().contains_span(at, at + len.max(1))));
        let run_map = |f: &mut dyn FnMut(usize, u64, usize)| -> Duration {
            let t = Instant::now();
            for chunk in 0..50usize {
                let (base, off) = (0x10_0000_0000 + chunk * 64 * ALIAS_BLOCK, (chunk * 64 * ALIAS_BLOCK) as u64);
                for pages in 1..=64usize { f(base, off, pages); }
            }
            t.elapsed()
        };
        let mut r = ReferenceViews::default();
        let old_map = run_map(&mut |base, off, pages| {
            if pages > 1 { r.remove_views(base, (pages - 1) * ALIAS_BLOCK); }
            r.insert_view(base, pages * ALIAS_BLOCK, 1, off);
            for p in 0..pages { std::hint::black_box(r.aliases_of_block(base + p * ALIAS_BLOCK)); }
        });
        let (mut v, c) = (Views::new(), ShownCache::new());
        let new_map = run_map(&mut |base, off, pages| {
            if pages > 1 && v.remove_views(base, (pages - 1) * ALIAS_BLOCK).1 { c.publish(&v.spans); }
            let (sc, notify) = v.insert_view(base, pages * ALIAS_BLOCK, 1, off);
            if sc { c.publish(&v.spans); }
            if notify { v.aliases_of_range(base, pages * ALIAS_BLOCK, 64, |a| { std::hint::black_box(a); }); }
        });
        eprintln!(
            "shown() 8T x 500k: old={:.2} ms -> new={:.2} ms ({:.2}x); map_joined 50x64: old={:.2} ms -> new={:.2} ms ({:.2}x)",
            old_shown.as_secs_f64() * 1e3, new_shown.as_secs_f64() * 1e3, old_shown.as_secs_f64() / new_shown.as_secs_f64(),
            old_map.as_secs_f64() * 1e3, new_map.as_secs_f64() * 1e3, old_map.as_secs_f64() / new_map.as_secs_f64(),
        );
    }
}
