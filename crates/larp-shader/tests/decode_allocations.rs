//! Requested heap bytes during gfx10::decode, including reallocation requests.
use larp_shader::gfx10::decode;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    // Count only the decode on this thread, excluding the test runner and input buffer.
    static REQUESTED: Cell<Option<usize>> = const { Cell::new(None) };
}

fn record(bytes: usize) {
    let _ = REQUESTED.try_with(|count| {
        if let Some(total) = count.get() {
            count.set(Some(total.saturating_add(bytes)));
        }
    });
}

struct CountingAllocator;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

// SAFETY: every operation delegates to System with the original pointer and layout.
// Recording uses a const-initialized thread-local integer and never allocates.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn decode_bytes(words: usize, target: u16) -> usize {
    // s_branch takes a signed dword displacement from the following instruction.
    let branch = 0xbf82_0000 | u32::from(target - 1);
    let offset = usize::from(target) * 4;
    let mut code = vec![0xa5; words * 4];
    code[..4].copy_from_slice(&branch.to_le_bytes());
    code[offset..offset + 4].copy_from_slice(&0xbf81_0000u32.to_le_bytes()); // s_endpgm

    REQUESTED.set(Some(0));
    let result = decode(&code);
    let bytes = REQUESTED.replace(None).unwrap();

    let instructions = result.unwrap();
    assert_eq!(instructions.len(), 2);
    assert_eq!(
        (instructions[0].offset, instructions[1].offset),
        (0, offset)
    );
    bytes
}

#[test]
fn decode_allocations_stay_bounded_across_suffixes_and_forward_jumps() {
    const FAR: u16 = 32_000;
    // Both inputs exceed the decoder's initial reservations. A far target also
    // exercises the cost of the skipped words, independently of the suffix.
    let measurements = [1, FAR].map(|target| {
        let small = decode_bytes(32_768, target);
        let large = decode_bytes(262_144, target);
        println!("target word {target}: 128 KiB input = {small} B, 1 MiB input = {large} B");
        (target, small, large)
    });
    for (target, small, large) in measurements {
        assert!(small > 0, "the counter did not observe any decode allocations");
        assert_eq!(
            small, large,
            "allocation grew with the suffix at target {target}"
        );
    }

    // Both programs decode two instructions. Allow up to twice the space for
    // the far index, but catch a second growth just to insert the target.
    let [(_, near, _), (_, far, _)] = measurements;
    let index_bytes = (usize::from(FAR) + 1) * size_of::<u32>();
    assert!(far <= near + 2 * index_bytes, "far jump requested {far} B vs {near} B");
}
