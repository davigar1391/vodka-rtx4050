use super::*;

const BASE: Name = Name {
    path: 3,
    index: 2,
    first: 2,
};

fn texture_2d() -> Record {
    // One RGBA8 slice, seven levels, SW_64KB_S.
    let key = [3, 0, 0, 0, 64, 0, 64, 0x70001, 28, 1, 0, 0x109, 0, 0];
    let shape = crate::texevents::handle_shape(&key, BASE.first).unwrap();
    Record {
        range: Range {
            kind: Kind::InPlace,
            texinfo: 0,
            class: 0,
            desc: key,
            first: BASE.first,
            size: shape.layout().size,
            cpu_read: false,
            shifted: false,
            content: Some(Content {
                path: BASE.path,
                index: BASE.index,
            }),
        },
        key,
        shown: None,
        shown_name: None,
        shown_whole: false,
        shown_hashes: None,
        target: BASE.first,
        changes: VecDeque::new(),
        next_change: 0,
        cpu_slices: BTreeMap::new(),
        cpu_image: None,
        loaded: None,
    }
}

fn show_base(store: &mut Store, r: &mut Record) -> (Arc<Hosted>, Arc<Hashes>) {
    let shape = crate::texevents::handle_shape(&r.key, BASE.first).unwrap();
    let old = Hosted::for_compaction_test(0);
    let hashes = Arc::new(Hashes::new());
    assert!(store.enter(BASE, r.key, &old, Some(hashes.clone())));
    r.shown = Some((BASE.first, shape, old.clone()));
    r.shown_name = Some(BASE);
    r.shown_whole = true;
    r.shown_hashes = Some(hashes.clone());
    (old, hashes)
}

fn assert_base(store: &Store, r: &Record, old: &Arc<Hosted>, hashes: &Arc<Hashes>) {
    let (first, _, shown) = r.shown.as_ref().unwrap();
    assert_eq!(*first, BASE.first);
    assert!(r.shown_whole && Arc::ptr_eq(shown, old));
    assert_eq!(r.shown_name, Some(BASE));
    assert!(Arc::ptr_eq(r.shown_hashes.as_ref().unwrap(), hashes));
    let entry = &store.by_name[&BASE];
    assert!(Arc::ptr_eq(&entry.hosted, old));
    assert_eq!(entry.users, 1);
}

// Supply the first slice of each requested level. Array tests add any
// remaining slices explicitly. Bypass open_change's device worker.
fn fresh(r: &mut Record, new: (u32, u32)) -> Arc<Hosted> {
    let first = new.0;
    let mut done = PieceMasks::new();
    mark_pieces(&mut done, (first..new.1).map(|level| (level, 0)));
    let hosted = Hosted::for_compaction_test(0);
    r.changes.push_back(Change {
        id: r.next_change,
        first,
        new,
        shape: Some(crate::texevents::handle_shape(&r.key, first).unwrap()),
        hosted: Some(hosted.clone()),
        open: 0,
        issued: true,
        done,
        name: Some(Name { first, ..BASE }),
        found: false,
        found_hashes: None,
        hashes: Hashes::new(),
    });
    r.next_change += 1;
    r.target = first;
    hosted
}

fn fail_allocation(store: &mut Store, r: &mut Record) {
    let hosted = r.changes[0].hosted.as_ref().unwrap();
    hosted.failed_for_test();
    assert!(hosted.unmade());
    advance_with(store, HANDLE, r, |_, _, _, _, _, _| {
        panic!("published a texture whose allocation failed")
    });
    assert!(r.changes.is_empty());
}

#[test]
fn unresolved_growth_holds_the_fifo_until_allocation_is_known() {
    let mut store = Store::default();
    let mut r = texture_2d();
    let (old, hashes) = show_base(&mut store, &mut r);
    let first = fresh(&mut r, (1, 2));
    let pending = advance_ready(&mut store, HANDLE, &mut r).unwrap();
    assert!(Arc::ptr_eq(&first, &pending.hosted));
    assert_eq!(r.changes[0].open, 1);
    // Another completion cannot overtake the front, even after the
    // allocation has failed but before the original owner reacquires MIPS.
    fresh(&mut r, (0, 1));
    let second = fresh(&mut r, (3, 3));
    first.failed_for_test();
    assert!(advance_ready(&mut store, HANDLE, &mut r).is_none());
    assert_eq!(r.changes.len(), 3);
    assert!(!pending.drop_only);
    assert_base(&store, &r, &old, &hashes);
    assert!(pending.resume(&mut r));
    let next = advance_ready(&mut store, HANDLE, &mut r).unwrap();
    assert!(next.drop_only);
    assert!(next.reserved(&r));
    assert!(!next.reserved(&texture_2d()));
    let mut recycled = texture_2d();
    fresh(&mut recycled, (3, 3));
    recycled.changes[0].id = next.id;
    recycled.changes[0].open = 1;
    assert!(
        !next.reserved(&recycled),
        "same change number on a different texture"
    );
    assert_eq!(
        r.changes.len(),
        1,
        "the impossible retained copy needed no allocation"
    );
    assert!(!pending.resume(&mut r));
    assert!(Arc::ptr_eq(&second, &next.hosted));
    second.failed_for_test();
    assert!(next.resume(&mut r));
    assert!(!next.resume(&mut r), "a completion may resume only once");
    advance_with(&mut store, HANDLE, &mut r, |_, _, _, _, _, _| {
        panic!("published a dependent growth without its retained level")
    });
    assert!(r.changes.is_empty());
    assert_base(&store, &r, &old, &hashes);
}

#[test]
fn full_read_can_bridge_a_failed_growth_only_after_every_piece_lands() {
    let mut store = Store::default();
    let mut r = texture_2d();
    let (old, hashes) = show_base(&mut store, &mut r);
    fresh(&mut r, (1, 2));
    let shape = r.changes[0].shape.clone().unwrap();
    let bytes = shape.layout().size as usize;
    assert_eq!(read_levels(&r, &r.changes[0], &shape, 0, bytes), (1, 2));
    let delta = level_delta(&r, 0);
    assert_eq!(delta, (0, 1));
    let recovery = fresh(&mut r, delta);
    let shape = r.changes[1].shape.clone().unwrap();
    let full = (0, shape.layout().desc.mips);
    assert_eq!(read_levels(&r, &r.changes[1], &shape, 0, bytes), full);
    r.changes[1].open = 1;
    r.changes[0].hosted.as_ref().unwrap().failed_for_test();
    advance_with(&mut store, HANDLE, &mut r, |_, _, _, _, _, _| {
        panic!("failed growth")
    });
    assert_base(&store, &r, &old, &hashes);
    assert_eq!(read_levels(&r, &r.changes[0], &shape, 1, bytes), delta);
    assert_eq!(read_levels(&r, &r.changes[0], &shape, 0, bytes - 1), delta);
    r.range.shifted = true;
    assert_eq!(read_levels(&r, &r.changes[0], &shape, 0, bytes), delta);
    r.range.shifted = false;
    let new = read_levels(&r, &r.changes[0], &shape, 0, bytes);
    assert_eq!(new, full);
    let c = &mut r.changes[0];
    c.done.clear();
    record_pieces(c, new, 1, Vec::new());
    assert_eq!(c.new, delta);
    record_pieces(c, new, 2, (0..new.1).map(|level| (level, 0)).collect());
    assert_eq!(c.new, delta, "missing array slice");
    c.done.clear();
    record_pieces(c, new, 1, (0..new.1).map(|level| (level, 0)).collect());
    assert_eq!(c.new, full);
    c.open = 0;
    advance_with(&mut store, HANDLE, &mut r, |_, _, first, _, hosted, ops| {
        assert_eq!(first, 0);
        assert!(Arc::ptr_eq(&hosted, &recovery));
        assert!(ops.is_empty());
    });
    assert!(r.shown_whole && Arc::ptr_eq(&r.shown.as_ref().unwrap().2, &recovery));
}

#[test]
#[ignore = "run alone on a D3D12 hardware adapter with no concurrent mip operations"]
fn hardware_read_drop_and_recovery_queue_only_allocated_textures() {
    use std::time::{Duration, Instant};
    crate::host::offline_host().expect("D3D12 adapter");
    let mut r = texture_2d();
    let size = r.range.size;
    let levels = levels_of(&r);
    let handle = with_mips(|m| {
        open_change(&mut m.store, &mut r, 2, (2, levels));
        insert(m, r)
    });
    let read = || {
        let address = read_into(handle, 0, size);
        let hold = destination(address as usize, size as usize);
        // SAFETY: the handle owns this entire newly reserved read buffer,
        // and its only completion is supplied below.
        unsafe { address.write_bytes(0x7f, size as usize) };
        issued(handle);
        landed(hold, true);
        assert!(!reads_pending(handle));
    };
    let shown = |first| {
        with_mips(|m| {
            let r = mip_record(m, handle).unwrap();
            assert!(r.shown_whole && r.changes.is_empty());
            let (base, _, texture) = r.shown.as_ref().unwrap();
            assert_eq!(*base, first);
            assert!(texture.made().is_some());
            texture.clone()
        })
    };
    read();
    let initial = shown(2);
    assert!(
        matches!(take().last(), Some(Op::Shows { hosted, .. }) if Arc::ptr_eq(hosted, &initial))
    );
    // Hold the real creation worker before issuing the drop. The title
    // must return without waiting and keep the old texture until resume.
    let (resume, hold) = std::sync::mpsc::channel();
    assert_eq!(
        texture_maker().unwrap().give(TextureJob::Hold(hold)),
        Given::Queued
    );
    let start = Instant::now();
    set_levels(handle, 3);
    issued(handle);
    let issue = start.elapsed();
    assert!(reads_pending(handle));
    assert!(take().is_empty());
    with_mips(|m| {
        let r = mip_record(m, handle).unwrap();
        assert!(Arc::ptr_eq(&initial, &r.shown.as_ref().unwrap().2));
    });
    std::thread::sleep(Duration::from_millis(20));
    assert!(reads_pending(handle));
    let held = start.elapsed();
    resume.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while reads_pending(handle) {
        assert!(
            Instant::now() < deadline,
            "drop did not finish on creation worker"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let coarse = shown(3);
    eprintln!("Read-free drop issued in {issue:?}, creation worker held for {held:?}");
    let ops = take();
    assert!(
        matches!(&ops[..], [Op::Copy { from, into, .. }, Op::Shows { hosted, .. }]
        if Arc::ptr_eq(from, &initial) && Arc::ptr_eq(into, &coarse) && Arc::ptr_eq(hosted, &coarse))
    );
    // Simulate an allocation refusal without putting the adapter under
    // memory pressure. The following real full read must bridge level 1.
    with_mips(|m| {
        let r = record_in(&mut m.slots, handle).unwrap();
        fresh(r, (1, 3)).failed_for_test();
        assert!(advance_ready(&mut m.store, handle, r).is_none());
    });
    assert!(Arc::ptr_eq(&coarse, &shown(3)));
    assert!(take().is_empty());
    set_levels(handle, 0);
    read();
    let full = shown(0);
    let ops = take();
    assert!(matches!(ops.last(), Some(Op::Shows { hosted, .. }) if Arc::ptr_eq(hosted, &full)));
    assert!(!ops.iter().any(|op| matches!(op, Op::Copy { .. })));
    release(handle);
}

fn texture_array() -> Record {
    let mut r = texture_2d();
    r.key[7] = 0x70002;
    r.range.desc = r.key;
    let shape = crate::texevents::handle_shape(&r.key, BASE.first).unwrap();
    assert_eq!(shape.layout().slices, 2);
    r.range.size = shape.layout().size;
    r
}

#[test]
#[ignore = "run alone on a D3D12 hardware adapter with no concurrent mip operations"]
fn hardware_read_partial_array_keeps_old_then_recovers() {
    crate::host::offline_host().expect("D3D12 adapter");
    let mut r = texture_array();
    let size = r.range.size;
    let slice = size / 2;
    let levels = levels_of(&r);
    let handle = with_mips(|m| {
        open_change(&mut m.store, &mut r, BASE.first, (BASE.first, levels));
        insert(m, r)
    });
    let buffer = |offset, len| {
        let address = read_into(handle, offset, len);
        assert!(!address.is_null());
        let hold = destination(address as usize, len as usize);
        // SAFETY: this test owns the reserved read until landed below.
        unsafe { address.write_bytes(0x7f, len as usize) };
        hold
    };
    let shown = |first| {
        assert!(!reads_pending(handle));
        with_mips(|m| {
            let r = mip_record(m, handle).unwrap();
            assert!(r.shown_whole && r.changes.is_empty());
            let (base, _, h) = r.shown.as_ref().unwrap();
            assert_eq!(*base, first);
            assert!(h.made().is_some());
            h.clone()
        })
    };
    let whole = buffer(0, size);
    issued(handle);
    landed(whole, true);
    let old = shown(BASE.first);
    assert!(matches!(take().last(), Some(Op::Shows { hosted, .. }) if Arc::ptr_eq(hosted, &old)));

    set_levels(handle, 1);
    let a = buffer(0, slice);
    let b = buffer(slice, slice);
    issued(handle);
    landed(a, true);
    assert!(reads_pending(handle));
    landed(b, false);
    assert!(Arc::ptr_eq(&old, &shown(BASE.first)));
    let ops = take();
    assert!(
        ops.iter()
            .any(|op| matches!(op, Op::Upload { .. } | Op::GpuUpload { .. }))
    );
    assert!(
        !ops.iter()
            .any(|op| matches!(op, Op::Shows { .. } | Op::Copy { .. }))
    );

    set_levels(handle, 0);
    let whole = buffer(0, size);
    issued(handle);
    landed(whole, true);
    let recovered = shown(0);
    let ops = take();
    assert!(
        matches!(ops.last(), Some(Op::Shows { hosted, .. }) if Arc::ptr_eq(hosted, &recovered))
    );
    assert!(!ops.iter().any(|op| matches!(op, Op::Copy { .. })));
    release(handle);
}

#[test]
fn completion_masks_count_each_requested_piece_once() {
    let mut done = PieceMasks::new();
    let mut reference = BTreeSet::new();
    // Cross the inline limit with a gap, then fill holes out of order.
    for batch in [
        &[(15, 3), (15, 3), (0, 0), (1, 2)][..],
        &[(0, 5), (15, 5), (1, 5), (7, 0)],
        &[(0, 4), (15, 1), (15, 2), (15, 0), (15, 4)],
    ] {
        mark_pieces(&mut done, batch.iter().copied());
        reference.extend(batch.iter().copied());
        for slices in [1, 4, 5, 6, 7] {
            for levels in [(0, 16), (15, 16), (1, 7), (0, 1), (7, 7), (16, 20), (5, 3)] {
                let missing = (levels.0..levels.1)
                    .flat_map(|level| (0..slices).map(move |slice| (level, slice)))
                    .filter(|piece| !reference.contains(piece))
                    .count();
                assert_eq!(missing_in_range(&done, levels, slices), missing);
            }
        }
    }
    assert_eq!(missing_in_range(&done, (15, 16), 6), 0);
    assert_eq!(level_mask((15, u32::MAX)), 1 << 15);
    assert_eq!(level_mask((16, u32::MAX)), 0);
}

#[test]
fn partial_array_does_not_reserve_an_allocation_before_rejection() {
    let mut store = Store::default();
    let mut r = texture_array();
    let (old, hashes) = show_base(&mut store, &mut r);
    fresh(&mut r, (1, BASE.first));
    assert!(advance_ready(&mut store, HANDLE, &mut r).is_none());
    assert!(r.changes.is_empty());
    assert_base(&store, &r, &old, &hashes);

    // A valid array needs confirmation before it can displace the old one.
    let next = fresh(&mut r, (1, BASE.first));
    mark_pieces(&mut r.changes[0].done, [(1, 1)]);
    let allocation = advance_ready(&mut store, HANDLE, &mut r).unwrap();
    assert!(Arc::ptr_eq(&next, &allocation.hosted));
    assert!(allocation.reserved(&r));
    assert_base(&store, &r, &old, &hashes);
}

#[test]
fn partial_array_growth_and_replacement_keep_the_complete_texture() {
    let mut store = Store::default();
    let mut r = texture_array();
    let (old, hashes) = show_base(&mut store, &mut r);
    let levels = levels_of(&r);
    for new in [(BASE.first, levels), (1, BASE.first)] {
        fresh(&mut r, new);
        advance_with(&mut store, HANDLE, &mut r, |_, _, _, _, _, _| {
            panic!("partly uploaded array displaced the complete texture")
        });
        assert!(r.changes.is_empty());
        assert_base(&store, &r, &old, &hashes);
    }
    let full = fresh(&mut r, (0, levels));
    mark_pieces(&mut r.changes[0].done, (0..levels).map(|level| (level, 1)));
    let mut shows = 0;
    advance_with(&mut store, HANDLE, &mut r, |_, _, first, _, h, ops| {
        assert!(Arc::ptr_eq(&h, &full));
        assert_eq!(first, 0);
        assert!(ops.is_empty());
        shows += 1;
    });
    assert_eq!(shows, 1);
    assert!(r.shown_whole);
    assert_eq!(store.by_name.len(), 1);
}

#[test]
fn extra_detiled_levels_never_substitute_for_the_requested_level() {
    let mut store = Store::default();
    let mut r = texture_2d();
    fresh(&mut r, (0, 1));
    let c = &mut r.changes[0];
    c.done.clear();
    record_pieces(c, (0, 7), 1, (1..7).map(|mip| (mip, 0)).collect());
    assert_eq!(c.new, (0, 1));
    // An older partial source can supply retained levels, but it cannot
    // supply the requested top level missing from this failed detile.
    let old = Hosted::for_compaction_test(0);
    let shape = crate::texevents::handle_shape(&r.key, 1).unwrap();
    r.shown = Some((1, shape, old.clone()));
    r.shown_whole = false;
    advance_with(&mut store, HANDLE, &mut r, |_, _, _, _, _, _| {
        panic!("published only the retained levels")
    });
    assert!(Arc::ptr_eq(&r.shown.unwrap().2, &old));
}

#[test]
fn failed_first_allocation_leaves_the_handle_unshown() {
    let mut store = Store::default();
    let mut r = texture_2d();
    let all = (BASE.first, levels_of(&r));
    fresh(&mut r, all);
    fail_allocation(&mut store, &mut r);
    assert!(r.shown.is_none() && !r.shown_whole);
    assert!(r.shown_name.is_none() && r.shown_hashes.is_none());
    assert!(store.by_name.is_empty());
}

#[test]
fn failed_same_base_replacement_and_growth_preserve_the_complete_texture() {
    let mut store = Store::default();
    let mut r = texture_2d();
    let (old, hashes) = show_base(&mut store, &mut r);
    // Exercise the same-base no-op and a whole replacement, so the
    // empty-delta shortcut cannot hide a failed replacement.
    let levels = levels_of(&r);
    let same = level_delta(&r, BASE.first);
    let growth = level_delta(&r, 1);
    assert_eq!(growth, (1, BASE.first));
    for new in [same, (BASE.first, levels), growth] {
        fresh(&mut r, new);
        fail_allocation(&mut store, &mut r);
        assert_base(&store, &r, &old, &hashes);
        assert_eq!(store.by_name.len(), 1);
    }

    // A fresh whole read can publish without copying any retained levels.
    let recovered = fresh(&mut r, (1, levels));
    let mut published = Vec::new();
    advance_with(&mut store, HANDLE, &mut r, |_, _, first, _, hosted, ops| {
        assert!(ops.is_empty());
        assert!(Arc::ptr_eq(&hosted, &recovered));
        published.push(first);
    });
    assert_eq!(published, [1]);
    assert!(r.changes.is_empty() && r.shown_whole);
    let name = Name { first: 1, ..BASE };
    assert_eq!(r.shown_name, Some(name));
    assert!(Arc::ptr_eq(&r.shown.as_ref().unwrap().2, &recovered));
    assert_eq!(store.by_name.len(), 1);
    assert_eq!(store.by_name[&name].users, 1);
    assert!(Arc::ptr_eq(&store.by_name[&name].hosted, &recovered));
    let_go(&mut store, &r);
    assert!(store.by_name.is_empty());
}

#[test]
fn failed_store_hit_releases_only_the_pending_hold() {
    let mut store = Store::default();
    let mut r = texture_2d();
    let (old, hashes) = show_base(&mut store, &mut r);
    let name = Name { first: 1, ..BASE };
    let other = Hosted::for_compaction_test(0);
    assert!(store.enter(name, r.key, &other, None));
    let growth = level_delta(&r, name.first);
    open_change(&mut store, &mut r, name.first, growth);
    assert!(r.changes[0].found);
    assert_eq!(store.by_name[&name].users, 2);

    // Store::find skips known failures. Fail the same object only after
    // the change acquired its hold, before it can replace the shown one.
    r.changes[0].issued = true;
    fail_allocation(&mut store, &mut r);
    assert_base(&store, &r, &old, &hashes);
    assert_eq!(store.by_name[&name].users, 1);
    assert!(Arc::ptr_eq(&store.by_name[&name].hosted, &other));
    let_go(&mut store, &r);
    assert_eq!(store.by_name.len(), 1);
    store.release(name, &other);
    assert!(store.by_name.is_empty());
}

#[test]
fn queued_array_recovery_waits_for_incomplete_growth() {
    for missing_piece in [true, false] {
        let mut store = Store::default();
        let mut r = texture_array();
        let (old, hashes) = show_base(&mut store, &mut r);
        let growth = level_delta(&r, 1);
        assert_eq!(growth, (1, BASE.first));
        let first = fresh(&mut r, growth);
        let shape = r.changes[0].shape.clone().unwrap();
        let slice = shape.layout().slice_size as usize;
        let new = read_levels(&r, &r.changes[0], &shape, 0, slice);
        assert_eq!(new, growth);
        let head = &mut r.changes[0];
        head.done.clear();
        record_pieces(head, new, shape.layout().slices, vec![(1, 0)]);
        head.open = 1; // The second slice is still in flight.

        let delta = level_delta(&r, 0);
        assert_eq!(delta, (0, 1));
        let recovery = fresh(&mut r, delta);
        let shape = r.changes[1].shape.clone().unwrap();
        let layout = shape.layout();
        let full = read_levels(&r, &r.changes[1], &shape, 0, r.range.size as usize);
        assert_eq!(full, (0, layout.desc.mips));
        // The control has both slices of level 0, but lacks the very piece
        // that the earlier growth will fail to supply.
        let pieces = (0..layout.desc.mips)
            .flat_map(|level| (0..layout.slices).map(move |slice| (level, slice)))
            .filter(|&piece| !missing_piece || piece != (1, 1))
            .collect();
        let next = &mut r.changes[1];
        next.done.clear();
        record_pieces(next, full, layout.slices, pieces);
        assert_eq!(next.new, if missing_piece { delta } else { full });
        advance_with(&mut store, HANDLE, &mut r, |_, _, _, _, _, _| {
            panic!("completed successor overtook the pending array growth")
        });
        assert_eq!(r.changes.len(), 2);
        assert!(Arc::ptr_eq(r.changes[0].hosted.as_ref().unwrap(), &first));
        assert!(Arc::ptr_eq(r.changes[1].hosted.as_ref().unwrap(), &recovery));
        assert_base(&store, &r, &old, &hashes);
        assert_eq!(store.by_name.len(), 1);

        // The failed second read closes the head without adding any pieces.
        r.changes[0].open -= 1;
        let mut shows = 0;
        advance_with(&mut store, HANDLE, &mut r, |_, before, base, _, h, ops| {
            assert!(Arc::ptr_eq(&before.shown.as_ref().unwrap().2, &old));
            assert_eq!(base, 0);
            assert!(Arc::ptr_eq(&h, &recovery));
            assert!(ops.is_empty(), "full recovery must not copy retained levels");
            shows += 1;
        });
        assert!(r.changes.is_empty());
        assert_eq!(store.by_name.len(), 1);
        if missing_piece {
            assert_eq!(shows, 0);
            assert_base(&store, &r, &old, &hashes);
        } else {
            assert_eq!(shows, 1);
            let name = Name { first: 0, ..BASE };
            assert_eq!(r.shown_name, Some(name));
            assert!(r.shown_whole && Arc::ptr_eq(&r.shown.as_ref().unwrap().2, &recovery));
            assert_eq!(store.by_name[&name].users, 1);
            assert!(Arc::ptr_eq(&store.by_name[&name].hosted, &recovery));
        }
        let_go(&mut store, &r);
        assert!(store.by_name.is_empty());
    }
}
