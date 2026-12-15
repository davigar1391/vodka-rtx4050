use super::*;

const BASE: Name = Name {
    path: 3,
    index: 2,
    first: 2,
};

fn volume() -> Record {
    // RGBA8, SW_64KB_S. The shape is real, but no host device is needed.
    let key = [4, 0, 0, 0, 64, 0, 64, 32, 28, 1, 0, 0x109, 0, 0];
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

// Only the first request is a hand-out. Later requests use set_levels'
// production delta, even when the first request left nothing shown.
fn hand_out_volume(r: &mut Record) -> &mut Change {
    let new = (r.range.first, levels_of(r));
    enqueue(r, new)
}

fn request(r: &mut Record, first: u32) -> &mut Change {
    let new = level_delta(r, first);
    enqueue(r, new)
}

// Inert identities avoid opening a device and starting the creation worker.
fn enqueue(r: &mut Record, new: (u32, u32)) -> &mut Change {
    let first = new.0;
    let shape = crate::texevents::handle_shape(&r.key, first).unwrap();
    r.changes.push_back(Change {
        id: r.next_change,
        first,
        new,
        shape: Some(shape),
        hosted: Some(Hosted::for_compaction_test(0)),
        open: 0,
        issued: true,
        done: PieceMasks::new(),
        name: Some(Name { first, ..BASE }),
        found: false,
        found_hashes: None,
        hashes: Hashes::new(),
    });
    r.next_change += 1;
    r.target = first;
    r.changes.back_mut().unwrap()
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

fn refuse_partial(c: &mut Change) {
    let d = detile(
        c.shape.as_ref().unwrap(),
        c.hosted.as_ref().unwrap(),
        c.new,
        4096,
        &[0; 4096],
        false,
        None,
        DETILED_BYTES,
        false,
        false,
    );
    assert!(d.misplaced && d.done.is_empty() && d.upload.is_none() && d.gpu.is_empty());
    mark_pieces(&mut c.done, d.done);
}

#[test]
fn refused_first_read_does_not_publish_an_empty_volume() {
    let mut store = Store::default();
    let mut r = volume();
    refuse_partial(hand_out_volume(&mut r));
    advance(&mut store, HANDLE, &mut r);
    assert!(r.changes.is_empty() && r.shown.is_none());
    assert!(store.by_name.is_empty());
}

#[test]
fn refused_growth_cannot_supply_a_retained_level_to_the_next_growth() {
    for queued in [false, true] {
        let mut store = Store::default();
        let mut r = volume();
        let (old, hashes) = show_base(&mut store, &mut r);

        let one = request(&mut r, 1);
        assert_eq!(one.new, (1, 2));
        let rejected = Arc::downgrade(one.hosted.as_ref().unwrap());
        refuse_partial(one);
        one.open = u32::from(queued);
        advance(&mut store, HANDLE, &mut r);
        assert_eq!(r.target, 1);
        assert_eq!(r.changes.len(), usize::from(queued));
        assert!(Arc::ptr_eq(&r.shown.as_ref().unwrap().2, &old));

        // The old logical delta alone is insufficient. Neither another
        // partial read nor an upload of level 0 can supply missing level 1.
        let zero = request(&mut r, 0);
        assert_eq!(zero.new, (0, 7));
        refuse_partial(zero);
        mark_pieces(&mut zero.done, [(0, 0)]);
        if queued {
            advance(&mut store, HANDLE, &mut r);
            assert_eq!(r.changes.len(), 2);
            r.changes[0].open = 0;
        }
        advance(&mut store, HANDLE, &mut r);
        assert!(r.changes.is_empty());
        assert_eq!(r.target, 0);
        assert!(rejected.upgrade().is_none());
        let (first, shape, shown) = r.shown.as_ref().unwrap();
        assert_eq!(*first, 2);
        assert_eq!(subresource(shape, shown, 1, 0), None);
        assert!(Arc::ptr_eq(shown, &old) && r.shown_whole);
        assert!(Arc::ptr_eq(r.shown_hashes.as_ref().unwrap(), &hashes));
        assert_eq!(r.shown_name, Some(BASE));
        assert_eq!(store.by_name.len(), 1);
        assert_eq!(store.by_name[&BASE].users, 1);

        // The store can still answer a drop back to the complete texture.
        let drop = level_delta(&r, 2);
        assert_eq!(drop, (2, 2));
        open_change(&mut store, &mut r, 2, drop);
        assert!(r.changes[0].found);
        assert_eq!(store.by_name[&BASE].users, 2);
        r.changes[0].issued = true;
        advance(&mut store, HANDLE, &mut r);
        assert_eq!(store.by_name[&BASE].users, 1);
        let_go(&mut store, &r);
        assert!(store.by_name.is_empty());
    }
}

// Exercise the selected levels on a complete tiled backing. Simulate only
// the device upload, recording a piece after its CPU detile succeeds.
fn supply_volume(c: &mut Change) {
    let layout = c.shape.as_ref().unwrap().layout();
    let mut bytes = vec![0; layout.size as usize];
    for level in c.new.0..c.new.1 {
        let mip = layout.mips[level as usize];
        let row = (mip.width * layout.desc.element_bytes) as usize;
        let plane = row * mip.height as usize;
        let mut linear = vec![0; plane * mip.depth as usize];
        let mark = (level + 1) as u8;
        bytes[layout.offset(level, 0, 0, mip.depth - 1).unwrap() as usize] = mark;
        layout
            .detile(&bytes, level, 0, &mut linear, row, plane)
            .unwrap();
        assert_eq!(linear[linear.len() - plane], mark);
        mark_pieces(&mut c.done, [(level, 0)]);
    }
}

#[test]
fn whole_read_recovers_after_refused_hand_out_or_growth_in_fifo_order() {
    for hand_out in [true, false] {
        for queued in [false, true] {
            let mut store = Store::default();
            let mut r = volume();
            let failed = if hand_out {
                hand_out_volume(&mut r)
            } else {
                show_base(&mut store, &mut r);
                request(&mut r, 1)
            };
            let before = failed.first;
            let rejected = Arc::downgrade(failed.hosted.as_ref().unwrap());
            failed.open = 1;
            if !queued {
                refuse_partial(failed);
                failed.open = 0;
                advance(&mut store, HANDLE, &mut r);
            }
            assert_eq!(r.target, before);
            let first = before - 1;
            let growth = request(&mut r, first);
            assert_eq!(growth.new, (first, 7));
            supply_volume(growth);
            let recovered = growth.hosted.clone().unwrap();
            if queued {
                advance(&mut store, HANDLE, &mut r);
                assert_eq!(r.changes.len(), 2);
                assert_eq!(r.shown.is_none(), hand_out);
                assert_eq!(r.target, first);
                refuse_partial(&mut r.changes[0]);
                r.changes[0].open = 0;
            }
            let mut published = Vec::new();
            advance_with(&mut store, HANDLE, &mut r, |_, _, base, _, hosted, ops| {
                assert!(
                    ops.is_empty(),
                    "recovery must not copy from the refused texture"
                );
                assert!(Arc::ptr_eq(&hosted, &recovered));
                published.push(base);
            });
            assert_eq!(published, [first]);
            assert!(r.changes.is_empty() && rejected.upgrade().is_none());
            assert_eq!(r.target, first);
            assert!(r.shown_whole && Arc::ptr_eq(&r.shown.as_ref().unwrap().2, &recovered));
            let name = Name { first, ..BASE };
            assert_eq!(r.shown_name, Some(name));
            assert_eq!(store.by_name.len(), 1);
            assert_eq!(store.by_name[&name].users, 1);
            let_go(&mut store, &r);
            assert!(store.by_name.is_empty());
        }
    }
}

#[test]
fn queued_drop_can_be_the_last_whole_source_before_a_failed_growth() {
    let mut store = Store::default();
    let mut r = volume();
    show_base(&mut store, &mut r);
    assert_eq!(request(&mut r, 3).new, (3, 3));
    assert_eq!(request(&mut r, 2).new, (2, 3));
    // The shown base and latest target agree, but base 3 could replace
    // base 2 before the intervening growth fails.
    assert_eq!(level_delta(&r, 1), (1, 7));
}

#[test]
fn non_volume_growth_still_uses_only_the_requested_delta() {
    let mut r = volume();
    r.key[0] = D3D12_RESOURCE_DIMENSION_TEXTURE2D.0 as u32;
    assert_eq!(level_delta(&r, 1), (1, 2));
}
