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
    fn acquire_read(
        self,
        lock: &RwLock<Option<Mips>>,
    ) -> Option<std::sync::RwLockReadGuard<'_, Option<Mips>>> {
        match self {
            Self::Worker => Some(lock.read().unwrap_or_else(|e| e.into_inner())),
            Self::Submission => match lock.try_read() {
                Ok(g) => Some(g),
                Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => None,
            },
        }
    }

    fn acquire_write(
        self,
        lock: &RwLock<Option<Mips>>,
    ) -> Option<std::sync::RwLockWriteGuard<'_, Option<Mips>>> {
        match self {
            Self::Worker => Some(lock.write().unwrap_or_else(|e| e.into_inner())),
            Self::Submission => match lock.try_write() {
                Ok(g) => Some(g),
                Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => None,
            },
        }
    }
}

/// At most one pending wake and one batch of unsubmitted destinations.
/// A slow worker samples the current frame, never a backlog of old budgets.
/// Worker placement is the default so D3D12MA/CreatePlacedResource work never
/// blocks the frame submission thread; `LARP_COMPACT_TEXTURES=sync` restores
/// inline submission-thread placement with a tight per-frame time budget.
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
            let lowered = std::sync::Once::new();
            Ahead::start("larp-mip-compaction", 1, move |()| {
                lowered.call_once(|| {
                    // SAFETY: lowers only this background compaction worker's
                    // priority so relocation never preempts title or list threads.
                    unsafe {
                        use windows::Win32::System::Threading::{
                            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
                        };
                        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                    }
                });
                let frame = crate::frame::current();
                if LAST_TRIM.load(Relaxed) == frame {
                    return;
                }
                if KEPT_BYTES.load(Relaxed) != 0 {
                    let Some(mut guard) = Caller::Worker.acquire_write(&MIPS) else {
                        return;
                    };
                    if LAST_TRIM.swap(frame, Relaxed) == frame {
                        return;
                    }
                    if let Some(m) = guard.as_mut() {
                        m.store.trim();
                        sync_kept_bytes(m);
                    }
                } else if LAST_TRIM.swap(frame, Relaxed) == frame {
                    return;
                }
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
    let Some(order) = candidates(&MIPS, &sparse.ids, caller) else {
        return;
    };
    #[cfg(feature = "replay")]
    let allocating = start.map(|_| std::time::Instant::now());
    // Neither the handles lock nor the ready batch is held during driver
    // calls. A racing submit can leave the next pass to the active caller.
    static HISTORY: OnceLock<Mutex<Refusals>> = OnceLock::new();
    let Ok(mut history) = HISTORY.get_or_init(Default::default).try_lock() else { return };
    let limits = Limits::for_pass(caller, sparse.pressure);
    let placed = history.place_limited(order, &sparse, crate::frame::current(), limits, |source| {
        let Some(old) = source.made() else {
            return Ok(Attempt::Skip);
        };
        let Some(count) = single_plane_subresources(source.desc()) else {
            return Ok(Attempt::Skip);
        };
        let Some((texture, bytes)) = crate::texheap::relocate(host, old) else {
            COMPACTED[3].fetch_add(1, Relaxed);
            // SAFETY: synchronous result of this thread's relocation.
            return Err(match unsafe { larp_d3d12ma_last_refusal() } {
                1 => Refusal::NoFit,
                2 => Refusal::Rejected,
                _ => Refusal::Driver,
            });
        };
        Ok(Attempt::Placed(source.moved(texture, bytes), count, bytes))
    });
    drop(history);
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
fn heap_ranks(sparse: &[u64]) -> Option<crate::host::FastMap<u64, usize>> {
    if sparse.len() < 16 {
        return None;
    }
    let mut ranks = crate::host::FastMap::with_capacity_and_hasher(sparse.len(), Default::default());
    for (rank, &heap) in sparse.iter().enumerate() {
        ranks.entry(heap).or_insert(rank);
    }
    Some(ranks)
}

fn candidates(lock: &RwLock<Option<Mips>>, sparse: &[u64], caller: Caller) -> Option<Vec<Group>> {
    let Some(ranks) = heap_ranks(sparse) else {
        return ranked_candidates(lock, caller, |heap| sparse.iter().position(|&h| h == heap));
    };
    ranked_candidates(lock, caller, |heap| ranks.get(&heap).copied())
}

fn ranked_candidates(
    lock: &RwLock<Option<Mips>>,
    caller: Caller,
    rank: impl Fn(u64) -> Option<usize>,
) -> Option<Vec<Group>> {
    let mut guard = caller.acquire_read(lock)?;
    let has_sparse_kept = guard.as_ref().is_some_and(|m| {
        !m.store.kept.is_empty()
            && m.store
                .kept
                .values()
                .any(|name| m.store.by_name.get(name).is_some_and(|s| rank(s.hosted.heap()).is_some()))
    });
    if has_sparse_kept {
        drop(guard);
        let mut write = caller.acquire_write(lock)?;
        if let Some(m) = write.as_mut() {
            let dropped = m
                .store
                .drop_where(crate::frame::current(), |s| rank(s.hosted.heap()).is_some());
            COMPACTED[2].fetch_add(dropped, Relaxed);
            if std::ptr::eq(lock, &MIPS) {
                sync_kept_bytes(m);
            }
        }
        drop(write);
        guard = caller.acquire_read(lock)?;
    }
    let m = guard.as_ref()?;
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
    // Keep the continuation after a full refusal budget stable even
    // though the map groups aliases in arbitrary iteration order.
    order.sort_unstable_by_key(|group| (group.rank, group.handles[0].handle));
    Some(order)
}

enum Attempt {
    Skip,
    Refused,
    Placed(Arc<Hosted>, u32, u64),
}

// HailLucifer666 #1678 and hodenbaer #1580: skip individual refusals,
// never the whole pass. No entry holds a GPU resource alive.
#[derive(Clone, Copy)]
enum Refusal {
    NoFit,
    Rejected,
    Driver,
}

impl Refusal {
    fn retry_after(self) -> u64 {
        match self {
            Self::NoFit => 16,
            Self::Rejected => 8,
            Self::Driver => 0,
        }
    }
}

#[derive(Default)]
struct Refusals {
    pressure: Pressure,
    // (heap, hosted identity) -> (pool revision, retry frame). At most
    // four additions per frame, retained for at most sixteen frames.
    seen: HashMap<(u64, usize), (u64, u64)>,
    // A visit to another allocator page must not erase the continuation
    // for this one. Each cursor holds only numeric identities.
    resume_after: Vec<Option<(u64, usize)>>,
}

/// Per-pass compaction work slice. When VRAM is healthy (`!over_target` and
/// `level == 0`), keep slices smaller so `Host::mips_send` does not absorb a
/// 48-texture / 32 MiB copy & descriptor-remake burst in a single frame.
/// Synchronous submission-thread passes also carry a tight wall-clock deadline.
const COMPACT_SYNC_CALM_US: u64 = 1_000;
const COMPACT_SYNC_PRESSURE_US: u64 = 3_000;

#[derive(Clone, Copy)]
struct Limits {
    max_textures: usize,
    max_bytes: u64,
    deadline: Option<std::time::Instant>,
}

impl Limits {
    #[cfg(test)]
    const fn full() -> Self {
        Self {
            max_textures: COMPACT_MOST_TEXTURES,
            max_bytes: COMPACT_MOST_BYTES,
            deadline: None,
        }
    }

    fn for_pass(caller: Caller, pressure: Pressure) -> Self {
        let under_pressure = pressure.over_target || pressure.at_budget || pressure.level > 0;
        let (max_textures, max_bytes) = if under_pressure {
            (COMPACT_MOST_TEXTURES, COMPACT_MOST_BYTES)
        } else {
            (COMPACT_CALM_TEXTURES, COMPACT_CALM_BYTES)
        };
        let deadline = matches!(caller, Caller::Submission).then(|| {
            let budget_us = if under_pressure {
                COMPACT_SYNC_PRESSURE_US
            } else {
                COMPACT_SYNC_CALM_US
            };
            std::time::Instant::now() + std::time::Duration::from_micros(budget_us)
        });
        Self {
            max_textures,
            max_bytes,
            deadline,
        }
    }
}

impl Refusals {
    #[cfg(test)]
    fn place(
        &mut self,
        order: Vec<Group>,
        sparse: &SparseHeaps,
        frame: u64,
        relocate: impl FnMut(&Hosted) -> Result<Attempt, Refusal>,
    ) -> Vec<Placement> {
        self.place_limited(order, sparse, frame, Limits::full(), relocate)
    }

    fn place_limited(
        &mut self,
        mut order: Vec<Group>,
        sparse: &SparseHeaps,
        frame: u64,
        limits: Limits,
        mut relocate: impl FnMut(&Hosted) -> Result<Attempt, Refusal>,
    ) -> Vec<Placement> {
        if self.pressure != sparse.pressure {
            self.seen.clear();
            self.resume_after.clear();
            self.pressure = sparse.pressure;
        }
        self.seen.retain(|_, &mut (_, retry)| retry > frame);
        let identity = |group: &Group| (group.hosted.heap(), Arc::as_ptr(&group.hosted) as usize);
        // If the prefix is larger than the retry window (or mutates
        // every frame), expiring the oldest refusals could starve the tail.
        if self.resume_after.len() <= sparse.page {
            self.resume_after.resize(sparse.page + 1, None);
        }
        let cursor = &mut self.resume_after[sparse.page];
        if let Some(last) = cursor.take()
            && let Some(i) = order.iter().position(|group| identity(group) == last)
        {
            order.rotate_left(i + 1);
        }
        let mut failures = 0;
        let mut last_refused = None;
        let placed = place_limited(order, limits, |group| {
            let key = identity(group);
            let revision = sparse.revisions[group.rank];
            if self.seen.get(&key).is_some_and(|&(old, _)| old == revision) {
                return Attempt::Skip;
            }
            match relocate(&group.hosted) {
                Ok(attempt) => attempt,
                Err(reason) => {
                    failures += 1;
                    last_refused = Some(key);
                    if failures == COMPACT_MOST_REFUSED {
                        *cursor = Some(key);
                    }
                    let delay = reason.retry_after();
                    if delay != 0 {
                        self.seen.insert(key, (revision, frame.saturating_add(delay)));
                    }
                    Attempt::Refused
                }
            }
        });
        if let Some(key) = last_refused
            && limits.deadline.is_some_and(|deadline| std::time::Instant::now() >= deadline)
        {
            *cursor = Some(key);
        }
        placed
    }
}

#[cfg(test)]
fn place(order: Vec<Group>, relocate: impl FnMut(&Group) -> Attempt) -> Vec<Placement> {
    place_limited(order, Limits::full(), relocate)
}

fn place_limited(
    order: Vec<Group>,
    limits: Limits,
    mut relocate: impl FnMut(&Group) -> Attempt,
) -> Vec<Placement> {
    let mut placed = Vec::new();
    let (mut total, mut refused) = (0, 0);
    let mut attempted = false;
    for source in order {
        if placed.len() >= limits.max_textures
            || total >= limits.max_bytes
            || refused >= COMPACT_MOST_REFUSED
        {
            break;
        }
        if attempted
            && limits.deadline.is_some_and(|deadline| std::time::Instant::now() >= deadline)
        {
            break;
        }
        let remaining = limits.max_bytes - total;
        if source.hosted.bytes().is_some_and(|bytes| bytes > remaining) {
            continue;
        }
        // A failed driver call can consume the entire synchronous slice.
        attempted = true;
        match relocate(&source) {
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
fn publish_ready(ready: &Mutex<Vec<Placement>>, lock: &RwLock<Option<Mips>>) -> bool {
    #[cfg(feature = "replay")]
    let timed = timing();
    let Ok(mut batch) = ready.try_lock() else {
        return false;
    };
    if batch.is_empty() {
        return true;
    }
    let Ok(mut guard) = lock.try_write() else {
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
        if std::ptr::eq(lock, &MIPS) {
            sync_kept_bytes(m);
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
mod refusal_tests {
    use super::*;

    fn snapshot(ids: &[u64]) -> SparseHeaps {
        SparseHeaps {
            ids: ids.to_vec(),
            page: 0,
            revisions: [1; COMPACT_HEAPS],
            pressure: Pressure::default(),
        }
    }

    fn groups(sources: &[Arc<Hosted>]) -> Vec<Group> {
        sources.iter().enumerate().map(|(rank, hosted)| Group {
            rank,
            hosted: hosted.clone(),
            name: None,
            handles: Vec::new(),
        }).collect()
    }

    #[test]
    fn expired_deadline_stops_after_one_failed_relocation() {
        let sources = [1, 2, 3, 4].map(Hosted::for_compaction_test);
        let limits = Limits { deadline: Some(std::time::Instant::now()), ..Limits::full() };
        let mut attempts = 0;
        let placed = place_limited(groups(&sources), limits, |_| {
            attempts += 1;
            Attempt::Refused
        });
        assert!(placed.is_empty());
        assert_eq!(attempts, 1);
    }

    #[test]
    fn four_stuck_heaps_do_not_hide_the_next_texture() {
        let mut history = Refusals::default();
        let sparse = snapshot(&[1, 2, 3, 4, 5]);
        let sources = sparse.ids.iter().copied().map(Hosted::for_compaction_test).collect::<Vec<_>>();
        let attempt = |h: &Hosted| match h.heap() {
            5 => Ok(Attempt::Placed(Hosted::for_compaction_test(6), 1, 4096)),
            4 => Err(Refusal::Rejected),
            _ => Err(Refusal::NoFit),
        };
        assert!(history.place(groups(&sources), &sparse, 1, attempt).is_empty());
        assert_eq!(history.seen.len(), COMPACT_MOST_REFUSED as usize);
        let placed = history.place(groups(&sources), &sparse, 2, attempt);
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].source.hosted.heap(), 5);
    }

    #[test]
    fn allocator_pages_reach_the_only_movable_heap_after_a_blocked_prefix() {
        // Two full pages, then a single candidate. Exercise both empty
        // handle lists and perpetual driver refusals on the earlier pages.
        let ids: Vec<_> = (1..=2 * COMPACT_HEAPS as u64 + 1).collect();
        let sources = ids.iter().copied().map(Hosted::for_compaction_test).collect::<Vec<_>>();
        for missing in [true, false] {
            let mut history = Refusals::default();
            let mut tried = Vec::new();
            let mut moved = Vec::new();
            for scan in 0..4 {
                // SAFETY: the allocator's page selector takes only scalar values.
                let page = unsafe { larp_d3d12ma_sparse_page(scan, ids.len() as u64, COMPACT_HEAPS as u64) } as usize;
                let start = page * COMPACT_HEAPS;
                let end = (start + COMPACT_HEAPS).min(ids.len());
                let mut sparse = snapshot(&ids[start..end]);
                sparse.page = page;
                let order = if missing && page < 2 { Vec::new() } else { groups(&sources[start..end]) };
                moved.extend(history.place(order, &sparse, scan, |h| {
                    tried.push(h.heap());
                    if h.heap() == *ids.last().unwrap() {
                        Ok(Attempt::Placed(Hosted::for_compaction_test(200), 1, 4096))
                    } else {
                        Err(Refusal::Driver)
                    }
                }));
            }
            assert_eq!(moved.len(), 1);
            assert_eq!(moved[0].source.hosted.heap(), *ids.last().unwrap());
            if !missing {
                assert_eq!(&tried[tried.len() - 4..], &[5, 6, 7, 8]);
            }
        }
    }

    #[test]
    fn expired_heads_cannot_starve_a_tail_longer_than_the_retry_window() {
        let mut history = Refusals::default();
        let sparse = snapshot(&(1..=41).collect::<Vec<_>>());
        let sources = sparse.ids.iter().copied().map(Hosted::for_compaction_test).collect::<Vec<_>>();
        let mut tried = Vec::new();
        for frame in 0..=10 {
            history.place(groups(&sources), &sparse, frame, |h| {
                tried.push(h.heap());
                Err(Refusal::Rejected)
            });
        }
        assert_eq!(&tried[..41], sparse.ids);
    }

    #[test]
    fn refusal_expiry_is_per_texture_and_driver_errors_are_never_cached() {
        let mut history = Refusals::default();
        let sparse = snapshot(&[1, 2, 3]);
        let sources = sparse.ids.iter().copied().map(Hosted::for_compaction_test).collect::<Vec<_>>();
        let mut visits = [Vec::new(), Vec::new(), Vec::new()];
        for frame in 0..=16 {
            history.place(groups(&sources), &sparse, frame, |h| {
                let i = h.heap() as usize - 1;
                visits[i].push(frame);
                Err([Refusal::NoFit, Refusal::Rejected, Refusal::Driver][i])
            });
        }
        assert_eq!(visits[0], [0, 16]);
        assert_eq!(visits[1], [0, 8, 16]);
        assert_eq!(visits[2].len(), 17);
    }

    #[test]
    fn pool_mutations_invalidate_only_affected_refusals_and_pressure_reopens_all() {
        let mut history = Refusals::default();
        let mut sparse = snapshot(&[1, 2]);
        let sources = [Hosted::for_compaction_test(1), Hosted::for_compaction_test(2)];
        let mut probe = |sparse: &SparseHeaps, frame| {
            let mut tried = Vec::new();
            history.place(groups(&sources), sparse, frame, |h| {
                tried.push(h.heap());
                Err(Refusal::NoFit)
            });
            tried
        };
        assert_eq!(probe(&sparse, 0), [1, 2]);
        assert!(probe(&sparse, 1).is_empty());
        // Allocation, placement of a move and release all advance the
        // affected pool's revision, even if total bytes stay the same.
        for frame in 2..=4 {
            sparse.revisions[0] += 1;
            assert_eq!(probe(&sparse, frame), [1]);
        }
        sparse.pressure.level += 1;
        assert_eq!(probe(&sparse, 5), [1, 2]);
        sparse.pressure.over_target = true;
        assert_eq!(probe(&sparse, 6), [1, 2]);
        sparse.pressure.at_budget = true;
        assert_eq!(probe(&sparse, 7), [1, 2]);
    }
}

#[cfg(test)]
mod tests;
