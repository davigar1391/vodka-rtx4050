//! Adapted from MrHumanRebel's VODKA #947 (LarpCity #5698, 660b25f9,
//! f886c7f6). An optional worker places destinations without publishing. A loaded
//! handle can expose its resource directly to a title object, so keep the
//! switch and the drain together in Host::mips_send. No extra GPU queue.

use super::*;

static LAST_REQUEST: AtomicU64 = AtomicU64::new(u64::MAX);
static LAST_TRIM: AtomicU64 = AtomicU64::new(u64::MAX);
static READY: Mutex<Vec<Placement>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug)]
enum Caller {
    Worker,
    Submission,
}

impl Caller {
    // Only the worker may wait behind storage. It takes no other locks
    // into this wait, and never skips a whole frame on a busy wakeup.
    fn acquire(
        self,
        lock: &Mutex<Option<Mips>>,
    ) -> Option<std::sync::MutexGuard<'_, Option<Mips>>> {
        match self {
            Self::Worker => Some(lock.lock().unwrap_or_else(|e| e.into_inner())),
            Self::Submission => match lock.try_lock() {
                Ok(g) => Some(g),
                Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => None,
            },
        }
    }
}

/// At most one pending wake and one batch of unsubmitted destinations.
/// A slow worker samples the current frame, never a backlog of old budgets.
/// Worker placement is opt-in until it also improves slow frames.
pub(super) fn submit(frame: u64) {
    static WORKER: OnceLock<Option<Ahead<()>>> = OnceLock::new();
    if LAST_REQUEST.load(Relaxed) == frame {
        return;
    }
    let mode = current_compaction_mode();
    if mode == CompactionMode::Off {
        if try_trim(&MIPS, &LAST_TRIM, frame) {
            LAST_REQUEST.store(frame, Relaxed);
        }
        return;
    }
    if !publish_ready(&READY, &MIPS) {
        return;
    }
    if mode == CompactionMode::Worker {
        let worker = WORKER.get_or_init(|| {
            Ahead::start("larp-mip-compaction", 1, |()| {
                let Some(mut guard) = Caller::Worker.acquire(&MIPS) else {
                    return;
                };
                let frame = crate::frame::current();
                if LAST_TRIM.swap(frame, Relaxed) == frame {
                    return;
                }
                if let Some(m) = guard.as_mut() {
                    m.store.trim();
                }
                drop(guard);
                prepare(Caller::Worker);
            })
        });
        if let Some(worker) = worker {
            // A full queue already has a wake pending.
            if LAST_REQUEST.swap(frame, Relaxed) == frame || worker.give(()) != Given::Stopped {
                return;
            }
        }
    }
    if try_trim(&MIPS, &LAST_TRIM, frame) {
        prepare(Caller::Submission);
        if publish_ready(&READY, &MIPS) {
            LAST_REQUEST.store(frame, Relaxed);
        }
    }
}

// Optimized replay builds filter debug messages. Avoid timing and logging
// each batch in scored runs, and omit this instrumentation from releases.
#[cfg(feature = "replay")]
fn timing() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("LARP_COMPACT_TIMING").as_deref() == Ok("1"))
}

fn prepare(caller: Caller) {
    #[cfg(feature = "replay")]
    let start = timing().then(std::time::Instant::now);
    if !READY.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
        return;
    }
    let Some(sparse) = sparse_heaps() else { return };
    let Some(host) = crate::host::host() else {
        return;
    };
    let Some(order) = candidates(&MIPS, &sparse, caller) else {
        return;
    };
    #[cfg(feature = "replay")]
    let allocating = start.map(|_| std::time::Instant::now());
    let placed = place(order, |source| {
        let Some(old) = source.made() else {
            return Attempt::Skip;
        };
        let Some(count) = single_plane_subresources(source.desc()) else {
            return Attempt::Skip;
        };
        let Some((texture, bytes)) = crate::texheap::relocate(host, old) else {
            COMPACTED[3].fetch_add(1, Relaxed);
            return Attempt::Refused;
        };
        Attempt::Placed(source.moved(texture, bytes), count, bytes)
    });
    #[cfg(feature = "replay")]
    if let (Some(start), Some(allocating)) = (start, allocating) {
        let end = std::time::Instant::now();
        tracing::info!(
            ?caller,
            prepared = placed.len(),
            allocation_us = end.duration_since(allocating).as_micros() as u64,
            preparation_us = end.duration_since(start).as_micros() as u64,
            "mip relocation prepared"
        );
    }
    if !placed.is_empty() {
        *READY.lock().unwrap_or_else(|e| e.into_inner()) = placed;
    }
}

struct Group {
    rank: usize,
    hosted: Arc<Hosted>,
    name: Option<Name>,
    handles: Vec<Member>,
}

struct Member {
    handle: u64,
    // Reject a change that opened and closed while placing, even if it
    // found the same texture again, and a transient loaded object.
    next_change: u64,
    row_epoch: Option<u64>,
}

struct Placement {
    source: Group,
    destination: Arc<Hosted>,
    count: u32,
    bytes: u64,
}

fn movable(r: &Record, hosted: &Arc<Hosted>) -> bool {
    r.changes.is_empty()
        && hosted.settled()
        && r.loaded
            .as_ref()
            .is_none_or(|l| l.objects == 0 && l.landing.is_none() && l.readback.on_card(hosted))
}

fn users_all_shown(store: &Store, g: &Group) -> bool {
    match g.name {
        Some(name) => store.by_name.get(&name).is_some_and(|s| {
            Arc::ptr_eq(&s.hosted, &g.hosted) && s.users as usize == g.handles.len()
        }),
        None => g.handles.len() == 1,
    }
}

// A compaction pass probes the same list for every kept and shown
// texture. Index longer lists once before taking the handles lock.
fn heap_ranks(sparse: &[u64]) -> crate::host::FastMap<u64, usize> {
    let mut ranks = crate::host::FastMap::with_capacity_and_hasher(sparse.len(), Default::default());
    for (rank, &heap) in sparse.iter().enumerate() {
        ranks.entry(heap).or_insert(rank);
    }
    ranks
}

fn candidates(lock: &Mutex<Option<Mips>>, sparse: &[u64], caller: Caller) -> Option<Vec<Group>> {
    if sparse.len() < 16 {
        return ranked_candidates(lock, caller, |heap| sparse.iter().position(|&h| h == heap));
    }
    let ranks = heap_ranks(sparse);
    ranked_candidates(lock, caller, |heap| ranks.get(&heap).copied())
}

fn ranked_candidates(
    lock: &Mutex<Option<Mips>>,
    caller: Caller,
    rank: impl Fn(u64) -> Option<usize>,
) -> Option<Vec<Group>> {
    let mut guard = caller.acquire(lock)?;
    let m = guard.as_mut()?;
    let dropped = m
        .store
        .drop_where(crate::frame::current(), |s| rank(s.hosted.heap()).is_some());
    COMPACTED[2].fetch_add(dropped, Relaxed);
    let mut groups: HashMap<*const Hosted, Group> = HashMap::new();
    let mut blocked = HashSet::new();
    for (index, slot) in m.slots.iter().enumerate() {
        let Some(r) = slot.record.as_ref() else {
            continue;
        };
        let Some((_, _, hosted)) = r.shown.as_ref() else {
            continue;
        };
        let Some(at) = rank(hosted.heap()) else {
            continue;
        };
        let key = Arc::as_ptr(hosted);
        if !movable(r, hosted) {
            blocked.insert(key);
            continue;
        }
        let group = groups.entry(key).or_insert_with(|| Group {
            rank: at,
            hosted: hosted.clone(),
            name: r.shown_name,
            handles: Vec::new(),
        });
        if group.name != r.shown_name {
            blocked.insert(key);
        }
        group.handles.push(Member {
            handle: handle_of(index as u32, slot.generation),
            next_change: r.next_change,
            row_epoch: r.loaded.as_ref().map(|l| l.row_epoch),
        });
    }
    let mut order: Vec<_> = groups
        .into_iter()
        .filter(|(key, group)| !blocked.contains(key) && users_all_shown(&m.store, group))
        .map(|(_, group)| group)
        .collect();
    drop(guard);
    order.sort_by_key(|group| group.rank);
    Some(order)
}

enum Attempt {
    Skip,
    Refused,
    Placed(Arc<Hosted>, u32, u64),
}

fn place(order: Vec<Group>, mut relocate: impl FnMut(&Hosted) -> Attempt) -> Vec<Placement> {
    let mut placed = Vec::new();
    let (mut total, mut refused) = (0, 0);
    for source in order {
        if placed.len() >= COMPACT_MOST_TEXTURES
            || total >= COMPACT_MOST_BYTES
            || refused >= COMPACT_MOST_REFUSED
        {
            break;
        }
        let remaining = COMPACT_MOST_BYTES - total;
        if source.hosted.bytes().is_some_and(|bytes| bytes > remaining) {
            continue;
        }
        match relocate(&source.hosted) {
            Attempt::Skip => continue,
            Attempt::Refused => refused += 1,
            Attempt::Placed(destination, count, bytes) => {
                if bytes > remaining {
                    continue;
                }
                total += bytes;
                placed.push(Placement {
                    source,
                    destination,
                    count,
                    bytes,
                });
            }
        }
    }
    placed
}

fn still_movable(m: &mut Mips, g: &Group) -> bool {
    users_all_shown(&m.store, g)
        && g.handles.iter().all(|member| {
            record(m, member.handle).is_ok_and(|r| {
                r.next_change == member.next_change
                    && r.loaded.as_ref().map(|l| l.row_epoch) == member.row_epoch
                    && r.shown_name == g.name
                    && r.shown
                        .as_ref()
                        .is_some_and(|(_, _, h)| Arc::ptr_eq(h, &g.hosted))
                    && movable(r, &g.hosted)
            })
        })
}

/// If a storage worker is publishing, leave the batch for the next split.
/// Never wait for placement or a title read. Drop stale destinations after
/// releasing both locks so their retirement cannot delay a storage worker.
fn publish_ready(ready: &Mutex<Vec<Placement>>, lock: &Mutex<Option<Mips>>) -> bool {
    #[cfg(feature = "replay")]
    let timed = timing();
    let Ok(mut batch) = ready.try_lock() else {
        return false;
    };
    if batch.is_empty() {
        return true;
    }
    let Ok(mut guard) = lock.try_lock() else {
        return false;
    };
    let placed = std::mem::take(&mut *batch);
    drop(batch);
    #[cfg(feature = "replay")]
    let start = timed.then(std::time::Instant::now);
    let mut moved = 0;
    let mut bytes = 0;
    if let Some(m) = guard.as_mut() {
        for p in &placed {
            if still_movable(m, &p.source) {
                publish(m, p, exchange);
                moved += 1;
                bytes += p.bytes;
            }
        }
    }
    drop(guard);
    COMPACTED[0].fetch_add(moved, Relaxed);
    COMPACTED[1].fetch_add(bytes, Relaxed);
    #[cfg(feature = "replay")]
    if let Some(start) = start {
        tracing::info!(
            moved,
            rejected = placed.len() as u64 - moved,
            bytes,
            publication_us = start.elapsed().as_micros() as u64,
            "mip relocation released"
        );
    }
    true
}

/// Revalidation and all exchanges are one critical section. Each alias
/// switches to the same destination, after a single copy for the group.
fn publish(
    m: &mut Mips,
    p: &Placement,
    mut show: impl FnMut(u64, &Record, u32, Arc<Shape>, Arc<Hosted>, Vec<Op>),
) {
    let g = &p.source;
    let new = &p.destination;
    let mut ops = vec![Op::Copy {
        from: g.hosted.clone(),
        into: new.clone(),
        subresources: (0..p.count).map(|i| (i, i)).collect(),
    }];
    for member in &g.handles {
        let r = record(m, member.handle).expect("validated compaction handle");
        let (first, shape, _) = r.shown.clone().expect("validated compaction source");
        show(
            member.handle,
            r,
            first,
            shape.clone(),
            new.clone(),
            std::mem::take(&mut ops),
        );
        r.shown = Some((first, shape, new.clone()));
    }
    if let Some(name) = g.name {
        m.store
            .by_name
            .get_mut(&name)
            .expect("validated compaction entry")
            .hosted = new.clone();
    }
}

#[cfg(test)]
mod tests;
