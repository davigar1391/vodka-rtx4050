use super::*;

const HALF: usize = 4096;

// A real volume layout with an inert texture. Opening it through hand_out
// would ask for a device and start the texture creation worker.
fn open_volume() -> u64 {
    let key = [4, 0, 0, 0, 64, 0, 64, 32, 28, 1, 0, 0x109, 0, 0];
    let shape = crate::texevents::handle_shape(&key, 0).unwrap();
    let change = Change {
        id: 0,
        first: 0,
        new: (0, shape.layout().desc.mips),
        shape: Some(shape),
        hosted: Some(Hosted::for_compaction_test(0)),
        open: 0,
        issued: false,
        done: PieceMasks::new(),
        name: None,
        found: false,
        found_hashes: None,
        hashes: Hashes::new(),
    };
    let r = Record {
        range: Range {
            kind: Kind::InPlace,
            texinfo: 0,
            class: 0,
            desc: key,
            first: 0,
            size: (2 * HALF) as u64,
            cpu_read: true,
            shifted: false,
            content: None,
        },
        key,
        shown: None,
        shown_name: None,
        shown_whole: false,
        shown_hashes: None,
        target: 0,
        changes: VecDeque::from([change]),
        next_change: 1,
        cpu_slices: BTreeMap::new(),
        cpu_image: None,
        loaded: None,
    };
    with_mips(|m| insert(m, r))
}

fn assert_half_pending(handle: u64, at: usize) {
    assert!(reads_pending(handle));
    with_mips(|m| {
        let b = &m.buffers[&at];
        assert_eq!(b.handle, handle);
        assert!(b.failed);
        assert_eq!(b.covered, HALF);
        assert_eq!(b.landed, BTreeMap::from([(HALF, 2 * HALF)]));
        let r = mip_record(m, handle).unwrap();
        assert_eq!(r.changes.len(), 1);
        let c = &r.changes[0];
        assert!(c.issued && c.done.is_empty());
        assert_eq!(c.open, 1);
        assert!(r.shown.is_none() && r.cpu_image.is_none());
    });
}

#[test]
fn cancelled_split_read_closes_only_after_both_halves_land_in_reverse_order() {
    let handle = open_volume();
    let at = read_into(handle, 0, (2 * HALF) as u64) as usize;
    let low = destination(at, HALF);
    let high = destination(at + HALF, HALF);
    issued(handle);
    let (memory, texture) = with_mips(|m| {
        let memory = Arc::downgrade(&m.buffers[&at].memory);
        let change = &mip_record(m, handle).unwrap().changes[0];
        (memory, Arc::downgrade(change.hosted.as_ref().unwrap()))
    });

    landed(high, false);
    assert_half_pending(handle, at);
    landed(low, false);
    assert!(!reads_pending(handle));
    assert!(memory.upgrade().is_none());
    assert!(texture.upgrade().is_none(), "no upload or show may retain the texture");
    with_mips(|m| {
        let r = mip_record(m, handle).unwrap();
        assert!(r.changes.is_empty());
        assert!(r.shown.is_none() && r.cpu_image.is_none());
    });
    release(handle);
}

#[test]
fn dropping_a_split_read_without_landing_it_leaves_the_change_pending() {
    let handle = open_volume();
    let at = read_into(handle, 0, (2 * HALF) as u64) as usize;
    let low = destination(at, HALF);
    let high = destination(at + HALF, HALF);
    assert!(matches!(low, Destination::Buffer(_)));
    issued(handle);
    landed(high, false);
    drop(low);
    assert_half_pending(handle, at);

    // Report the omitted cancellation only for cleanup of this handle.
    landed(destination(at, HALF), false);
    release(handle);
}
