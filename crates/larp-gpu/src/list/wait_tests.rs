use std::mem::transmute;
use std::ptr::null;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_COMPUTE, D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC,
    D3D12_COMPARISON_FUNC_EQUAL,
};

use super::{
    ALLOCATOR_IIDS, LIST_FUNCTIONS, LIST_IIDS, List, NEWER_LIST_FUNCTIONS, Object, PAGEABLE_IIDS,
    S_OK, This, Written, close, create_allocator, defer_write, new_list,
};
use crate::host::wait_test_support::{QueueGate, adapter_name, queue_state};
use crate::host::{Host, host, late};
use crate::queue::{QUEUE_TEST, Releaser, release_held};
use crate::queues::{COMPUTE, GRAPHICS, for_kind};

const DIRECT: u32 = D3D12_COMMAND_LIST_TYPE_DIRECT.0 as u32;
const COMPUTE_KIND: u32 = D3D12_COMMAND_LIST_TYPE_COMPUTE.0 as u32;
const EQUAL: u32 = D3D12_COMPARISON_FUNC_EQUAL.0 as u32;
const TIMEOUT: Duration = Duration::from_secs(5);

#[test]
fn repeated_parts_use_host_slots_even_after_earlier_repeats() {
    let mut groups = vec![super::PartGroup::<u8>::default()];
    let first = super::append_parts(&mut groups, [(vec![], 10)], (vec![], 11));
    assert!(super::repeat_parts(&mut groups, first.as_ref()));
    let next = super::append_parts(&mut groups, [], (vec![], 12));
    assert!(super::repeat_parts(&mut groups, next.as_ref()));
    assert!(super::repeat_parts(&mut groups, first.as_ref()));
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].1, [10, 11, 12]);
    assert_eq!(groups[0].2, [0, 1, 0, 1, 2, 2, 0, 1]);
}

#[test]
fn waits_block_repeats_of_their_list_and_of_earlier_groups() {
    let wait = |reference| super::ValueWait { address: 0, comparison: EQUAL, reference, mask: None };
    let mut groups = vec![super::PartGroup::<u8>::default()];
    let gated = super::append_parts(&mut groups, [], (vec![wait(1)], 10));
    assert!(!super::repeat_parts(&mut groups, gated.as_ref()));
    let plain = super::append_parts(&mut groups, [], (vec![], 11));
    assert!(super::repeat_parts(&mut groups, plain.as_ref()));
    let split = super::append_parts(
        &mut groups,
        [(vec![], 12), (vec![wait(2), wait(3)], 13), (vec![], 14)],
        (vec![wait(4)], 15),
    );
    assert!(!super::repeat_parts(&mut groups, split.as_ref()));
    assert!(!super::repeat_parts(&mut groups, plain.as_ref()));
    assert_eq!(groups.len(), 4);
    assert!(groups[0].1.is_empty());
    assert_eq!(groups[1].0[0].reference, 1);
    assert_eq!(groups[1].1, [10, 11, 12]);
    assert_eq!(groups[1].2, [0, 1, 1, 2]);
    assert_eq!(groups[2].0.iter().map(|w| w.reference).collect::<Vec<_>>(), [2, 3]);
    assert_eq!(groups[2].1, [13, 14]);
    assert_eq!(groups[2].2, [0, 1]);
    assert_eq!(groups[3].0[0].reference, 4);
    assert_eq!(groups[3].1, [15]);
    assert_eq!(groups[3].2, [0]);
}

#[test]
fn recycling_matches_full_membership_search_for_reordered_and_missing_lists() {
    for ran in [&[][..], &[0, 1, 2, 3], &[0, 0, 1, 2], &[3, 1, 0], &[2, 2, 2]] {
        for i in 0..5 {
            if ran.get(i) == Some(&i) {
                assert!(super::ran_list_or(ran, i, || panic!("ordered list must skip the scan")));
            }
            assert_eq!(super::ran_list(ran, i), ran.contains(&i), "{ran:?} index {i}");
        }
    }
}

struct GuestObject(This);

impl GuestObject {
    fn slot(&self, index: usize) -> *const () {
        // All object pointers are live, and the test names slots in the
        // applicable guest interface table.
        unsafe { *(*self.0).table().add(index) }
    }
}

impl Drop for GuestObject {
    fn drop(&mut self) {
        let release: extern "system" fn(This) -> u32 = unsafe { transmute(self.slot(2)) };
        release(self.0);
    }
}

fn queue(kind: u32) -> GuestObject {
    let desc = D3D12_COMMAND_QUEUE_DESC {
        Type: if kind == COMPUTE_KIND {
            D3D12_COMMAND_LIST_TYPE_COMPUTE
        } else {
            D3D12_COMMAND_LIST_TYPE_DIRECT
        },
        ..Default::default()
    };
    let mut result = null();
    assert_eq!(
        crate::queue::create(
            null(),
            (&raw const desc).cast(),
            &PAGEABLE_IIDS[0],
            &mut result,
        ),
        S_OK
    );
    GuestObject(result)
}

fn fence() -> GuestObject {
    let mut result = null();
    assert_eq!(
        crate::fence::create(null(), 0, 0, &crate::fence::FENCE_IIDS[0], &mut result),
        S_OK
    );
    GuestObject(result)
}

#[test]
fn fence_wait_releases_the_following_signal_without_a_present() {
    let _guard = QUEUE_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let consumer = queue(DIRECT);
    let gate = fence();
    let completed = fence();
    let slot = if crate::device::newer() { 16 } else { 14 };
    type FenceCall = extern "system" fn(This, This, u64) -> crate::object::HRESULT;
    let signal: FenceCall = unsafe { transmute(consumer.slot(slot)) };
    let wait: FenceCall = unsafe { transmute(consumer.slot(slot + 1)) };

    assert_eq!(wait(consumer.0, gate.0, 2), S_OK);
    assert_eq!(signal(consumer.0, completed.0, 7), S_OK);
    assert_eq!(crate::fence::signal(gate.0, 1), S_OK);
    assert_eq!(crate::fence::value(completed.0), 0);
    assert_eq!(crate::fence::signal(gate.0, 2), S_OK);
    let deadline = Instant::now() + TIMEOUT;
    while crate::fence::value(completed.0) == 0 && Instant::now() < deadline {
        sleep(Duration::from_millis(1));
    }
    assert_eq!(crate::fence::value(completed.0), 7);
}

fn list(kind: u32, newer: bool) -> GuestObject {
    let mut allocator = null();
    assert_eq!(
        create_allocator(null(), kind, &ALLOCATOR_IIDS[0], &mut allocator),
        S_OK
    );
    let allocator = GuestObject(allocator);
    let mut result = null();
    assert_eq!(
        new_list(kind, allocator.0, null(), &LIST_IIDS[0], &mut result),
        S_OK
    );
    // Select the guest interface independently of the global title profile.
    // The test owns the only reference and restores its count below.
    unsafe {
        (*result.cast_mut().cast::<List>()).object = Object::new(if newer {
            &NEWER_LIST_FUNCTIONS
        } else {
            &LIST_FUNCTIONS
        });
    }
    crate::object::add_ref(result);
    assert!(super::host_list(result).is_some());
    GuestObject(result)
}

fn submit(queue: &GuestObject, list: &GuestObject) {
    assert_eq!(close(list.0), S_OK);
    let execute: extern "system" fn(This, u32, *const This) = unsafe { transmute(queue.slot(10)) };
    execute(queue.0, 1, &list.0);
}

struct GuestWords {
    word: AtomicU64,
    count: AtomicU64,
}

impl GuestWords {
    const fn new(word: u64) -> Self {
        Self {
            word: AtomicU64::new(word),
            count: AtomicU64::new(0),
        }
    }

    fn address(&self) -> u64 {
        self.word.as_ptr() as u64
    }

    fn count(&self) -> u64 {
        self.count.load(Ordering::Acquire)
    }

    fn increment_after(&'static self, list: &GuestObject) {
        static ONE: u64 = 1;
        defer_write(
            list.0,
            self.count.as_ptr() as u64,
            Written::Add((&raw const ONE) as usize),
            8,
        );
    }
}

fn submit_wait32(queue: &GuestObject, newer: bool, words: &'static GuestWords, mask: u32) {
    let list = list(DIRECT, newer);
    let wait: extern "system" fn(This, u64, u32, u32, u32, u32) =
        unsafe { transmute(list.slot(if newer { 73 } else { 71 })) };
    wait(list.0, words.address(), EQUAL, 1, mask, 0);
    words.increment_after(&list);
    submit(queue, &list);
}

fn pump() {
    release_held(false, Releaser::Queue);
}

fn check_runs_once(host: &Host, words: &GuestWords, case: &str) {
    let deadline = Instant::now() + TIMEOUT;
    while words.count() == 0 && Instant::now() < deadline {
        pump();
        sleep(Duration::from_millis(1));
    }
    assert_eq!(words.count(), 1, "{case}");
    let signalled = queue_state(host, GRAPHICS).signalled;
    pump();
    assert_eq!(
        queue_state(host, GRAPHICS).signalled,
        signalled,
        "{case}: repeat poll"
    );
    assert_eq!(words.count(), 1, "{case}: repeat poll");
    println!("{case}: guest counter 1 after the command and after a repeat poll");
}

fn check_held(host: &Host, words: &GuestWords, signalled: u64, case: &str) {
    pump();
    assert_eq!(words.count(), 0, "{case}");
    assert_eq!(
        queue_state(host, GRAPHICS).signalled,
        signalled,
        "{case}: consumer submitted"
    );
    println!("{case}: guest counter 0 after processing ready work");
}

fn check_gpu_producer(host: &Host, consumer: &GuestObject) {
    // The relay can retain these addresses until completion, including
    // when an assertion fails on the test thread.
    static WORDS: GuestWords = GuestWords::new(0x0001_0000);

    let producer = queue(COMPUTE_KIND);
    let producer_list = list(COMPUTE_KIND, false);
    let graphics_before = queue_state(host, GRAPHICS).signalled;
    submit_wait32(consumer, false, &WORDS, 0xffff);
    check_held(
        host,
        &WORDS,
        graphics_before,
        "cross-queue wait before the producer",
    );

    let write: extern "system" fn(This, u64, u32, u32, u32) =
        unsafe { transmute(producer_list.slot(69)) };
    write(producer_list.0, WORDS.address(), 0x1234_0001, 0, 0);

    let compute_before = queue_state(host, COMPUTE).signalled;
    let gate = QueueGate::new(host, COMPUTE, TIMEOUT);
    submit(&producer, &producer_list);

    let compute = queue_state(host, COMPUTE);
    let graphics = queue_state(host, GRAPHICS);
    assert!(
        compute.signalled > compute_before,
        "producer was not submitted"
    );
    assert!(
        graphics.signalled > graphics_before,
        "pending masked write did not release the consumer"
    );
    assert!(
        compute_before < graphics.waited_for_other
            && graphics.waited_for_other <= compute.signalled,
        "consumer did not wait for the producer's fence: {compute:?}, {graphics:?}",
    );
    assert!(
        compute.completed < graphics.waited_for_other,
        "producer finished before the gate opened"
    );
    assert!(
        graphics.completed < graphics.signalled,
        "consumer finished while the gate was closed"
    );
    assert_eq!(WORDS.count(), 0, "consumer ran while the gate was closed");
    assert!(
        gate.is_closed(),
        "the test gate timed out during submission"
    );
    println!(
        "cross-queue wait: producer and consumer submitted, guest counter 0 with producer held"
    );

    let deferred = fence();
    assert!(crate::host::late_signal(deferred.0 as usize, 7));
    let refs = crate::object::add_ref(deferred.0);
    crate::object::release(deferred.0);
    assert_eq!(refs, 3, "the relay must hold its own fence reference");
    drop(deferred);
    drop(gate);
    check_runs_once(host, &WORDS, "cross-queue wait after producer completion");
}

#[test]
#[ignore = "requires LARP_DEFER_LISTS=0 and D3D12 enhanced barriers with two host queues"]
fn wait32_mask_on_guest_queues() {
    let _guard = QUEUE_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let host = host().expect("a D3D12 device with enhanced barriers");
    println!("D3D12 adapter: {}", adapter_name(host));
    assert!(!super::thin::on(), "set LARP_DEFER_LISTS=0 for direct host-list recording");
    assert!(late(), "test requires deferred submissions");
    assert_eq!(
        for_kind(COMPUTE_KIND),
        COMPUTE,
        "test requires separate host queues"
    );
    let consumer = queue(DIRECT);

    static LEGACY: GuestWords = GuestWords::new(0xabcd_0001);
    static NEWER: GuestWords = GuestWords::new(0xabcd_0001);
    submit_wait32(&consumer, false, &LEGACY, 0xffff);
    check_runs_once(host, &LEGACY, "legacy table masked EQUAL");
    submit_wait32(&consumer, true, &NEWER, 0xffff);
    check_runs_once(host, &NEWER, "newer table masked EQUAL");

    static CPU_PUBLISHED: GuestWords = GuestWords::new(0x0001_0000);
    let before = queue_state(host, GRAPHICS).signalled;
    submit_wait32(&consumer, false, &CPU_PUBLISHED, 0xffff);
    check_held(
        host,
        &CPU_PUBLISHED,
        before,
        "masked EQUAL with only high bits set",
    );
    CPU_PUBLISHED.word.store(0x1234_0001, Ordering::Release);
    check_runs_once(host, &CPU_PUBLISHED, "masked EQUAL after CPU publication");

    static WIDE: GuestWords = GuestWords::new(0x0000_0002_0000_0001);
    let wide_list = list(DIRECT, false);
    let wait: extern "system" fn(This, u64, u32, u64, u32) =
        unsafe { transmute(wide_list.slot(72)) };
    let reference = 0x0000_0001_0000_0001;
    wait(wide_list.0, WIDE.address(), EQUAL, reference, 0);
    WIDE.increment_after(&wide_list);
    let before = queue_state(host, GRAPHICS).signalled;
    submit(&consumer, &wide_list);
    check_held(host, &WIDE, before, "64-bit EQUAL with differing high bits");
    WIDE.word.store(reference, Ordering::Release);
    check_runs_once(host, &WIDE, "64-bit EQUAL after exact CPU publication");

    check_gpu_producer(host, &consumer);

    static ZERO_MASK: GuestWords = GuestWords::new(0xffff_ffff);
    let before = queue_state(host, GRAPHICS).signalled;
    submit_wait32(&consumer, false, &ZERO_MASK, 0);
    check_held(
        host,
        &ZERO_MASK,
        before,
        "zero mask with a nonzero reference",
    );
}

#[test]
fn masks_the_observed_word_only() {
    let word = 0x0000_0002_ABCD_0001_u64;
    use super::ValueWait;

    let wait = ValueWait {
        address: std::ptr::from_ref(&word) as u64,
        comparison: 3,
        reference: 1,
        mask: Some(0xffff),
    };
    assert!(wait.met());
    assert!(wait.holds_for(word));

    let unmasked_reference = ValueWait {
        reference: 0xABCD_0001,
        ..wait
    };
    assert!(!unmasked_reference.met());
    assert!(!unmasked_reference.holds_for(word));

    let zero_mask = ValueWait {
        mask: Some(0),
        ..wait
    };
    assert!(!zero_mask.holds_for(u64::MAX));
    let zero_reference = ValueWait {
        reference: 0,
        ..zero_mask
    };
    assert!(zero_reference.holds_for(u64::MAX));
}
