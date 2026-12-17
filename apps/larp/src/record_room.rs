//! More room in the title's record pool, and no crash when it is full (Series 1.0.2.1).
//!
//! The title keeps a 48-byte record for each set of resources a draw names (`gpupool_record48_rebuild_q`), in a
//! pool of 20,000 made once at start. When all are in use, its allocator (title+0x4f3fad0) looks once more under a
//! lock, returns null and writes the record there: an access violation writing 0x10 at title+0x4f3fc13, on every
//! thread that wants a record at that moment (skuza-oss/vodka #3166, #3594).
//!
//! The pool lies behind the frame heaps in a memory region the title reserves and commits whole, and the rest of
//! that region stays unused. Right after the title lays the region out, the pool's size is raised into that rest.
//! The title makes the pool, its free list and the cards' view of it from this size. No memory is added. Twice the
//! title's records is the most: those given back in a frame go into a list of 40,000 places that nothing checks.
//! Only a region whose rest was seen unused in play is taken ([`RecordRoom::seen`]).
//!
//! When even that is full, the allocator gives the title's own record for none: what each set is created with, and
//! what the title never gives back. The caller's writes go into memory of ours. What asked is drawn without its
//! textures until the title makes its record again.

use larp_game::hooks::RecordRoom;
use std::cell::UnsafeCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Records the pool is made for: twice the title's, and the most ([`RecordRoom::most`]).
const RECORDS: usize = 40_000;

struct Room {
    base: usize,
    room: RecordRoom,
    records: usize,
}

static ROOM: OnceLock<Room> = OnceLock::new();

/// Where a record goes that has no place in the pool. Nothing reads it.
#[repr(align(64))]
struct Nowhere(UnsafeCell<[u8; 64]>);

thread_local! {
    /// One for each thread: the title writes the record before the function that asked for it returns, so no two
    /// writers share one, and it outlives the last write.
    static NOWHERE: Nowhere = const { Nowhere(UnsafeCell::new([0; 64])) };
}

/// Records asked for with none left.
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// The pool is full: where to write the record instead.
extern "system" fn full() -> *mut u8 {
    let n = REFUSED.fetch_add(1, Ordering::Relaxed) + 1;
    if n.is_power_of_two() {
        tracing::warn!(count = n, "record pool: full; drawn without its textures, where the title would have ended");
    }
    NOWHERE.with(|nowhere| nowhere.0.get().cast())
}

/// In place of [`RecordRoom::taken`]: the same, after a null record is turned into [`full`]'s memory and the index of
/// the record for none (at `none`).
fn taken_stub(full: usize, none: usize) -> Vec<u8> {
    let mut stub = vec![0x48, 0x85, 0xFF, 0x75, 0]; // test rdi,rdi; jnz behind
    stub.extend([0x48, 0x83, 0xEC, 0x28, 0x48, 0xB8]); // sub rsp,28h; mov rax, full
    stub.extend((full as u64).to_le_bytes());
    stub.extend([0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x28, 0x48, 0x89, 0xC7, 0x48, 0xB9]); // call rax; add rsp,28h; mov rdi,rax; mov rcx, none
    stub.extend((none as u64).to_le_bytes());
    stub.extend([0x8B, 0x01]); // mov eax,[rcx]
    stub[4] = (stub.len() - 5) as u8;
    stub.extend([0x89, 0x06, 0x48, 0x89, 0xF8, 0xC3]); // mov [rsi],eax; mov rax,rdi; ret
    stub
}

/// `LARP_RECORD_POOL`: how many records to make room for; 0 leaves the title's pool as it is.
fn asked(value: Option<&str>) -> Option<usize> {
    let Some(text) = value.map(str::trim).filter(|text| !text.is_empty()) else {
        return Some(RECORDS);
    };
    match text.parse() {
        Ok(0) => None,
        Ok(records) => Some(records),
        Err(_) => {
            tracing::warn!("record pool: LARP_RECORD_POOL={text} is not a number; using {RECORDS}");
            Some(RECORDS)
        }
    }
}

/// The pool's size in bytes for `records`, from its extent as the title laid it out (address, bytes) and the region
/// it lies in (address, bytes): as much of the region's rest as that takes, and none where the region is not one of
/// [`RecordRoom::seen`] or the extent is not what the title's code makes of it. Never under what the title gave it.
fn bytes(room: &RecordRoom, records: usize, pool: (usize, usize), region: (usize, usize)) -> Option<usize> {
    if !room.seen.contains(&region.1) {
        return None;
    }
    let end = region.0.checked_add(region.1)?;
    if pool.0 < region.0 || pool.1 == 0 || !pool.1.is_multiple_of(room.record) || pool.0.checked_add(pool.1)? > end {
        return None;
    }
    let wanted = (records.min(room.most) * room.record).min(end - pool.0);
    let wanted = wanted - wanted % room.record;
    (wanted > pool.1).then_some(wanted)
}

/// Right after the title's frame heaps are laid out.
fn laid_out(_: usize, _: usize) {
    let Some(Room { base, room, records }) = ROOM.get() else {
        return;
    };
    // SAFETY: globals of the image the table is for, on the thread that has just written them; the pool is made
    // from them later on this thread.
    unsafe {
        let long = |at: usize| ((base + at) as *const usize).read_volatile();
        let size = (base + room.bytes) as *mut u32;
        let was = size.read_volatile() as usize;
        match bytes(room, *records, (long(room.records), was), (long(room.region), long(room.region_size))) {
            Some(now) => {
                size.write_volatile(now as u32);
                tracing::info!("record pool: room for {} records, the title's {}", now / room.record, was / room.record);
            }
            None => tracing::info!("record pool: the title's {} records", was / room.record),
        }
    }
}

/// Raises the pool of the image at `base` and catches its end, if it is a build there is a table for. Call before
/// the title runs.
pub fn install(hash: &str, base: usize) {
    let Some(records) = asked(std::env::var("LARP_RECORD_POOL").ok().as_deref()) else {
        return;
    };
    let Some(room) = larp_game::hooks::hooks(hash).and_then(|h| h.record_room) else {
        return;
    };
    if ROOM.set(Room { base, room, records }).is_err() {
        return;
    }
    // SAFETY: the table names a call in this exact image, whose bytes are compared; the function it names returns;
    // no title code runs yet.
    if let Err(e) = unsafe { larp_loader::call_after(base + room.laid_out.rva, &room.laid_out.bytes, laid_out, 0) } {
        tracing::warn!("record pool: the title's size kept ({e})");
    }
    let stub = taken_stub(full as *const () as usize, base + room.none);
    // SAFETY: two whole instructions of this exact image, whose bytes are compared, entered by no branch but at the
    // first; the stub does the same and leaves what the allocator's last lines need (rsi and rdi are its own, and it
    // sets rcx, rdx and xmm0 again or not at all); the stack is aligned there; no title code runs yet.
    if let Err(e) = unsafe { larp_loader::call_stub(base + room.taken.rva, room.taken.entry, &stub) } {
        tracing::warn!("record pool: its end not caught ({e})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> RecordRoom {
        larp_game::hooks::hooks("b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93").unwrap().record_room.unwrap()
    }

    // As the title lays it out, the same on the Series S and Series X profiles.
    const REGION: (usize, usize) = (0x4EBD_0000, 49_283_072);
    const POOL: (usize, usize) = (0x50FD_0000, 20_000 * 48);

    #[test]
    fn the_pool_grows_into_the_rest_of_its_region_only() {
        let r = room();
        assert_eq!(bytes(&r, RECORDS, POOL, REGION), Some(40_000 * 48));
        assert_eq!(bytes(&r, 25_000, POOL, REGION), Some(25_000 * 48));
        // Not past what the title's code is safe with, nor the region.
        for records in [40_001, 60_000, usize::MAX] {
            assert_eq!(bytes(&r, records, POOL, REGION), Some(40_000 * 48));
        }
        let near_the_end = |records: usize, more: usize| (REGION.0 + REGION.1 - records * 48 - more, POOL.1);
        assert_eq!(bytes(&r, RECORDS, near_the_end(30_000, 7), REGION), Some(30_000 * 48));
        // Never smaller, and nothing to do without room.
        assert_eq!(bytes(&r, 20_000, POOL, REGION), None);
        assert_eq!(bytes(&r, 5_000, POOL, REGION), None);
        assert_eq!(bytes(&r, RECORDS, near_the_end(20_000, 0), REGION), None);
        // Nor in a region whose rest nobody has looked at.
        for size in [REGION.1 - 65_536, REGION.1 + 1, 2 * REGION.1] {
            assert_eq!(bytes(&r, RECORDS, POOL, (REGION.0, size)), None);
        }
    }

    #[test]
    fn an_extent_the_title_would_not_make_is_left_alone() {
        let r = room();
        for pool in [(0, 0), (POOL.0, 0), (POOL.0, 100), (REGION.0 - 48, POOL.1), (REGION.0 + REGION.1, 48), (usize::MAX - 8, 48)] {
            assert_eq!(bytes(&r, RECORDS, pool, REGION), None, "{pool:x?}");
        }
        assert_eq!(bytes(&r, RECORDS, POOL, (0, 0)), None);
        assert_eq!(bytes(&r, RECORDS, POOL, (usize::MAX - 5, REGION.1)), None);
    }

    /// The stub run as the title runs it: rsi points at the caller's index, rdi is the record or null, eax its index.
    #[test]
    fn a_full_pool_gives_the_record_for_none_and_memory_of_ours() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn VirtualAlloc(at: *const u8, bytes: usize, how: u32, protect: u32) -> *mut u8;
        }
        static NONE: u32 = 77;
        let stub = taken_stub(full as *const () as usize, &raw const NONE as usize);
        // push rsi; push rdi; sub rsp,28h; mov rsi,rcx; mov rdi,rdx; mov eax,r8d; call behind; add rsp,28h; pop rdi;
        // pop rsi; ret. The call leaves the stack as the title's own does.
        let mut code = vec![0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE, 0x48, 0x89, 0xD7, 0x44, 0x89, 0xC0];
        code.extend([0xE8, 7, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E, 0xC3]);
        code.extend(&stub);
        // SAFETY: code of ours in a page of its own, called with the signature it is written for.
        let run: extern "system" fn(*mut u32, usize, u32) -> usize = unsafe {
            let page = VirtualAlloc(std::ptr::null(), 4096, 0x3000, 0x40); // reserve and commit, executable and writable
            assert!(!page.is_null());
            std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len());
            std::mem::transmute(page)
        };
        let mut index = 0;
        assert_eq!(run(&mut index, 0x1234_5678_9ABC, 5), 0x1234_5678_9ABC);
        assert_eq!((index, REFUSED.load(Ordering::Relaxed)), (5, 0));
        let here = NOWHERE.with(|nowhere| nowhere.0.get() as usize);
        assert_eq!(run(&mut index, 0, 0xDEAD), here);
        assert_eq!((index, REFUSED.load(Ordering::Relaxed)), (77, 1));

        // Threads at it together: each has a place of its own, aligned, while all of them are there.
        const THREADS: usize = 8;
        let together = std::sync::Barrier::new(THREADS);
        let mut places: Vec<usize> = std::thread::scope(|s| {
            let each: Vec<_> = (0..THREADS)
                .map(|_| {
                    s.spawn(|| {
                        let mut index = 0;
                        together.wait();
                        let place = run(&mut index, 0, 0xDEAD);
                        // SAFETY: what the title does with it: 48 bytes, from this thread.
                        unsafe { std::ptr::write_bytes(place as *mut u8, 0xA5, 48) };
                        together.wait();
                        assert_eq!((index, place % 64), (77, 0));
                        place
                    })
                })
                .collect();
            each.into_iter().map(|t| t.join().unwrap()).collect()
        });
        places.push(here);
        places.sort_unstable();
        assert!(places.windows(2).all(|p| p[1] - p[0] >= 64), "{places:x?}");
        assert_eq!(REFUSED.load(Ordering::Relaxed), 1 + THREADS as u64);
        // The title writes 48 bytes there.
        assert!(size_of::<Nowhere>() >= room().record);
        assert_eq!(room().taken.entry, &stub[stub.len() - 6..stub.len() - 1]);
    }

    #[test]
    fn the_switch_names_records_or_turns_it_off() {
        assert_eq!(asked(None), Some(RECORDS));
        assert_eq!(asked(Some(" ")), Some(RECORDS));
        assert_eq!(asked(Some("0")), None);
        assert_eq!(asked(Some(" 30000 ")), Some(30_000));
        assert_eq!(asked(Some("many")), Some(RECORDS));
    }
}
