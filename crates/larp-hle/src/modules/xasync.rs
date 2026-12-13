//! XTaskQueue and XAsync: the runtime's callback queues and async-call
//! blocks, served as the task-queue provider's object from `QueryApiImpl`.
//!
//! As documented for the public API: a queue has a work port and a
//! completion port, each dispatched manually (the title calls dispatch),
//! on a thread pool, serialised on one thread, or immediately on the
//! submitting thread. A null queue handle means the process queue. An
//! async block's system area holds its status and result size, so both
//! stay readable after our state for the call is gone.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::xgameruntime::{Guid, HRESULT, Interface, Methods, Object, S_OK, add_ref, missing};

/// The task-queue provider; it is also the interface id titles ask for.
pub const PROVIDER: Guid = Guid {
    data1: 0x073b_7dcb,
    data2: 0x1fcf,
    data3: 0x4030,
    data4: [0x94, 0xbe, 0xe3, 0xc9, 0xeb, 0x62, 0x34, 0x28],
};

pub const E_PENDING: HRESULT = 0x8000_000A_u32 as i32;
pub const E_ABORT: HRESULT = 0x8000_4004_u32 as i32;
pub const E_NOTIMPL: HRESULT = 0x8000_4001_u32 as i32;
pub const E_INVALIDARG: HRESULT = 0x8007_0057_u32 as i32;
pub const E_NOT_SUFFICIENT_BUFFER: HRESULT = 0x8007_007A_u32 as i32;
pub const E_ILLEGAL_METHOD_CALL: HRESULT = 0x8000_000E_u32 as i32;

const WORK: u32 = 0;
const COMPLETION: u32 = 1;
const INFINITE: u32 = u32::MAX;

type Callback = extern "system" fn(*mut c_void, bool);
type MonitorCallback = extern "system" fn(*mut c_void, *const Queue, u32);
type TerminatedCallback = extern "system" fn(*mut c_void);
type CompletionRoutine = extern "system" fn(*mut AsyncBlock);
type Provider = extern "system" fn(u32, *const ProviderData) -> HRESULT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Manual,
    ThreadPool,
    Serialized,
    Immediate,
}

impl Mode {
    fn from_raw(mode: u32) -> Option<Mode> {
        [
            Mode::Manual,
            Mode::ThreadPool,
            Mode::Serialized,
            Mode::Immediate,
        ]
        .get(mode as usize)
        .copied()
    }
}

/// A queued callback or provider work tied to the call that scheduled it.
enum TaskCallback {
    Queue(Callback),
    Completion(CompletionRoutine), // Captured before status publication (larp #5490).
    // Adapted from s3lverd's larp #4913. Dropping a rejected or discarded task releases its call.
    AsyncWork(Arc<Call>),
    Background(Background),
}

/// A callback and its context (addresses, so tasks can cross threads).
struct Task {
    context: usize,
    callback: TaskCallback,
}

impl Task {
    fn new(context: *mut c_void, callback: Callback) -> Task {
        Task {
            context: context as usize,
            callback: TaskCallback::Queue(callback),
        }
    }

    fn completion(block: *mut AsyncBlock, routine: CompletionRoutine) -> Task {
        Task {
            context: block as usize,
            callback: TaskCallback::Completion(routine),
        }
    }

    fn run(self, canceled: bool) {
        match self.callback {
            TaskCallback::Queue(callback) => callback(self.context as *mut c_void, canceled),
            TaskCallback::Completion(routine) => routine(self.context as *mut AsyncBlock),
            TaskCallback::Background(work) => work(),
            TaskCallback::AsyncWork(scheduled) => {
                let block = self.context as *mut AsyncBlock;
                // The block may have been freed or reused while this task waited.
                // Atomically mark `OP_DO_WORK` active under `CALLS` -> `state` so
                // concurrent `XAsyncCancel` cannot run `OP_CLEANUP` while work runs.
                let started = {
                    let calls = lock(&CALLS);
                    let current = calls
                        .get(&self.context)
                        .is_some_and(|call| Arc::ptr_eq(call, &scheduled));
                    if !current {
                        false
                    } else {
                        let mut state = lock(&scheduled.state);
                        if state.completing {
                            false
                        } else {
                            state.work_thread = Some(std::thread::current().id());
                            true
                        }
                    }
                };
                if !started {
                    return;
                }
                struct ActiveWork<'a>(&'a Call);
                impl Drop for ActiveWork<'_> {
                    fn drop(&mut self) {
                        let mut state = lock(&self.0.state);
                        state.work_thread = None;
                        self.0.finished.notify_all();
                    }
                }
                let hr = {
                    let _active = ActiveWork(&scheduled);
                    if canceled {
                        E_ABORT
                    } else {
                        scheduled.provider(OP_DO_WORK, block, 0, std::ptr::null_mut())
                    }
                };
                complete_call(scheduled, block, hr, 0);
            }
        }
    }
}

/// A termination callback and its context.
struct TermCallback {
    context: usize,
    callback: usize,
}

impl TermCallback {
    fn new(context: *mut c_void, callback: TerminatedCallback) -> Self {
        Self {
            context: context as usize,
            callback: callback as usize,
        }
    }

    fn run(self) {
        // SAFETY: built from a `TerminatedCallback` in `new`.
        let callback: TerminatedCallback = unsafe { std::mem::transmute(self.callback) };
        callback(self.context as *mut c_void);
    }
}

/// Per-queue termination and outstanding-work state owned independently of
/// [`Queue`] and [`Port`] so queued [`ScheduledTask`]s never form a strong
/// reference cycle back to their `Queue`.
struct QueueAccounting {
    terminated: AtomicBool,
    term: Mutex<TermState>,
    term_cv: Condvar,
}

impl QueueAccounting {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            terminated: AtomicBool::new(false),
            term: Mutex::default(),
            term_cv: Condvar::new(),
        })
    }

    fn is_terminated(&self) -> bool {
        self.terminated.load(Ordering::Acquire)
    }

    fn try_acquire_work(self: &Arc<Self>) -> Option<WorkGuard> {
        let mut term = lock(&self.term);
        if term.terminated {
            return None;
        }
        term.outstanding += 1;
        Some(WorkGuard(Some(Arc::clone(self))))
    }

    fn wait_delay(&self, deadline: Instant) -> bool {
        let mut term = lock(&self.term);
        while !term.terminated {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            if remaining.is_zero() {
                return false;
            }
            let (guard, result) = self
                .term_cv
                .wait_timeout(term, remaining)
                .unwrap_or_else(|e| e.into_inner());
            term = guard;
            if result.timed_out() {
                return term.terminated;
            }
        }
        true
    }

    fn take_ready_termination_callbacks(
        self: &Arc<Self>,
        term: &mut TermState,
    ) -> Option<Background> {
        if !term.terminated || term.outstanding != 0 || term.pending_callbacks.is_empty() {
            return None;
        }
        let callbacks = std::mem::take(&mut term.pending_callbacks);
        term.running_callbacks += 1;
        let guard = RunningCallbackGuard(Arc::clone(self));
        Some(Box::new(move || {
            let _guard = guard;
            for callback in callbacks {
                callback.run();
            }
        }))
    }

    fn dispatch_pending_termination_callbacks(self: &Arc<Self>) {
        let dispatch = {
            let mut term = lock(&self.term);
            self.take_ready_termination_callbacks(&mut term)
        };
        if let Some(dispatch) = dispatch {
            background_or_inline(dispatch);
        }
    }
}

/// Tracks one outstanding piece of work belonging to a [`Queue`].
///
/// Created atomically while checking `!terminated`, and dropped only after
/// the callback has returned (or been rejected before `submit` succeeded).
struct WorkGuard(Option<Arc<QueueAccounting>>);

impl WorkGuard {
    fn accounting(&self) -> &Arc<QueueAccounting> {
        self.0.as_ref().expect("live work guard")
    }

    /// Acquires another reservation while `self` keeps `outstanding >= 1`,
    /// so `XTaskQueueTerminate(wait = true)` cannot observe zero early.
    fn clone_active(&self) -> Self {
        let accounting = Arc::clone(self.accounting());
        lock(&accounting.term).outstanding += 1;
        Self(Some(accounting))
    }

    // A disk worker must be able to release the reservation without running
    // title code, even when it makes termination callbacks runnable.
    fn release(&mut self) -> Option<Background> {
        let accounting = self.0.take()?;
        let mut term = lock(&accounting.term);
        term.outstanding -= 1;
        if term.outstanding == 0 {
            accounting.term_cv.notify_all();
            accounting.take_ready_termination_callbacks(&mut term)
        } else {
            None
        }
    }
}

impl Drop for WorkGuard {
    fn drop(&mut self) {
        if let Some(dispatch) = self.release() {
            background_or_inline(dispatch);
        }
    }
}

/// Tracks one executing termination callback so `XTaskQueueTerminate(wait=true)`
/// returns only after termination callbacks have finished.
struct RunningCallbackGuard(Arc<QueueAccounting>);

impl Drop for RunningCallbackGuard {
    fn drop(&mut self) {
        let mut term = lock(&self.0.term);
        term.running_callbacks -= 1;
        if term.running_callbacks == 0 {
            self.0.term_cv.notify_all();
        }
    }
}

/// A task bound to the [`Queue`] it was submitted through via its independent
/// [`QueueAccounting`] token.
struct ScheduledTask {
    task: Task,
    work: WorkGuard,
}

impl ScheduledTask {
    fn belongs_to(&self, accounting: &Arc<QueueAccounting>) -> bool {
        Arc::ptr_eq(self.work.accounting(), accounting)
    }

    fn is_canceled(&self) -> bool {
        self.work.accounting().is_terminated()
    }

    fn run(self, canceled: bool) {
        let Self { task, work } = self;
        task.run(canceled);
        drop(work);
    }
}

fn drain_queue_tasks(
    deque: &mut VecDeque<ScheduledTask>,
    accounting: &Arc<QueueAccounting>,
) -> Vec<ScheduledTask> {
    let mut removed = Vec::new();
    let len = deque.len();
    for _ in 0..len {
        if let Some(task) = deque.pop_front() {
            if task.belongs_to(accounting) {
                removed.push(task);
            } else {
                deque.push_back(task);
            }
        }
    }
    removed
}

struct Port {
    mode: Mode,
    tasks: Mutex<VecDeque<ScheduledTask>>,
    ready: Condvar,
}

impl Port {
    fn new(mode: Mode) -> Arc<Port> {
        let port = Arc::new(Port {
            mode,
            tasks: Mutex::default(),
            ready: Condvar::new(),
        });
        if mode == Mode::Serialized {
            // The worker ends once it holds the last reference (every queue
            // using the port is closed) and nothing is left to run.
            let worker = port.clone();
            std::thread::spawn(move || {
                larp_tracy::thread_name("xasync: serialized port");
                super::placement::title_thread();
                loop {
                    match worker.take(1000, || false) {
                        Some(task) => {
                            let canceled = task.is_canceled();
                            task.run(canceled);
                        }
                        None if Arc::strong_count(&worker) == 1 => break,
                        None => {}
                    }
                }
            });
        }
        port
    }

    fn submit(&self, task: ScheduledTask) -> Result<(), ScheduledTask> {
        match self.mode {
            Mode::Immediate => {
                if task.is_canceled() {
                    return Err(task);
                }
                task.run(false);
                Ok(())
            }
            Mode::ThreadPool => POOL.submit(task),
            Mode::Manual | Mode::Serialized => {
                let mut tasks = lock(&self.tasks);
                if task.is_canceled() {
                    return Err(task);
                }
                tasks.push_back(task);
                drop(tasks);
                self.ready.notify_one();
                Ok(())
            }
        }
    }

    fn drain_for(&self, accounting: &Arc<QueueAccounting>) -> Vec<ScheduledTask> {
        let mut tasks = lock(&self.tasks);
        let removed = drain_queue_tasks(&mut tasks, accounting);
        drop(tasks);
        // Dispatches waiting on this queue end: nothing more will come.
        // (Those of other queues on the port see theirs is open and wait
        // on.) After the lock above, so none misses both flag and wake.
        self.ready.notify_all();
        removed
    }

    /// The next queued task, waiting up to `timeout_ms`, or until `ended`
    /// (checked whenever the port is woken) says no task will come.
    fn take(&self, timeout_ms: u32, ended: impl Fn() -> bool) -> Option<ScheduledTask> {
        let waiting = |t: &mut VecDeque<ScheduledTask>| t.is_empty() && !ended();
        let tasks = lock(&self.tasks);
        let mut tasks = if timeout_ms == INFINITE {
            self.ready
                .wait_while(tasks, waiting)
                .unwrap_or_else(|e| e.into_inner())
        } else {
            let timeout = Duration::from_millis(timeout_ms.into());
            self.ready
                .wait_timeout_while(tasks, timeout, waiting)
                .unwrap_or_else(|e| e.into_inner())
                .0
        };
        if ended() {
            return None;
        }
        tasks.pop_front()
    }
}

/// The thread pool behind thread-pool ports: idle workers are reused, and a
/// new one starts whenever more tasks wait than workers idle, so a callback
/// that blocks on another never starves it. Workers stay for reuse.
struct Pool {
    /// Queued tasks and the number of idle workers.
    state: Mutex<(VecDeque<ScheduledTask>, usize)>,
    ready: Condvar,
}

static POOL: Pool = Pool {
    state: Mutex::new((VecDeque::new(), 0)),
    ready: Condvar::new(),
};

impl Pool {
    fn submit(&'static self, task: ScheduledTask) -> Result<(), ScheduledTask> {
        let mut state = lock(&self.state);
        if task.is_canceled() {
            return Err(task);
        }
        if state.0.len() >= state.1 {
            // Refuse before enqueueing on launch failure. A completion can
            // still use complete_call's inline fallback.
            let worker = std::thread::Builder::new().spawn(move || {
                larp_tracy::thread_name("xasync: worker");
                super::placement::title_thread();
                self.work()
            });
            if worker.is_err() {
                return Err(task);
            }
        } else {
            self.ready.notify_one();
        }
        state.0.push_back(task);
        Ok(())
    }

    fn drain_for(&self, accounting: &Arc<QueueAccounting>) -> Vec<ScheduledTask> {
        let mut state = lock(&self.state);
        drain_queue_tasks(&mut state.0, accounting)
    }

    fn work(&self) {
        let mut state = lock(&self.state);
        loop {
            while state.0.is_empty() {
                state.1 += 1;
                state = self.ready.wait(state).unwrap_or_else(|e| e.into_inner());
                state.1 -= 1;
            }
            let task = state.0.pop_front();
            drop(state);
            if let Some(task) = task {
                let canceled = task.is_canceled();
                task.run(canceled);
            }
            state = lock(&self.state);
        }
    }
}

#[derive(Default)]
struct TermState {
    terminated: bool,
    outstanding: usize,
    pending_callbacks: Vec<TermCallback>,
    running_callbacks: usize,
}

/// A queue handle is `Arc::into_raw` of this; duplicating and closing a
/// handle add and drop a reference.
pub struct Queue {
    ports: [Arc<Port>; 2],
    monitors: Mutex<Vec<(u64, usize, usize)>>,
    accounting: Arc<QueueAccounting>,
}

impl Queue {
    fn new(ports: [Arc<Port>; 2]) -> Arc<Queue> {
        Arc::new(Queue {
            ports,
            monitors: Mutex::default(),
            accounting: QueueAccounting::new(),
        })
    }

    fn is_terminated(&self) -> bool {
        self.accounting.is_terminated()
    }

    fn submit(self: &Arc<Self>, port: u32, delay_ms: u32, task: Task) -> HRESULT {
        if port > COMPLETION {
            return E_INVALIDARG;
        }
        let Some(work) = self.accounting.try_acquire_work() else {
            return E_ABORT;
        };
        let scheduled = ScheduledTask { task, work };
        if delay_ms == 0 {
            if let Err(scheduled) = self.deliver(port, scheduled) {
                drop(scheduled);
                return E_ABORT;
            }
        } else {
            let queue = self.clone();
            let deadline = Instant::now() + Duration::from_millis(delay_ms.into());
            std::thread::spawn(move || {
                // (It delivers: the title's monitor callbacks, and an immediate port's task.)
                super::placement::title_thread();
                if queue.accounting.wait_delay(deadline) {
                    scheduled.run(true);
                } else if let Err(scheduled) = queue.deliver(port, scheduled) {
                    scheduled.run(true);
                }
            });
        }
        S_OK
    }

    /// Delivers `task` unless the queue was terminated; returns `Err(task)` if terminated.
    fn deliver(self: &Arc<Self>, port: u32, task: ScheduledTask) -> Result<(), ScheduledTask> {
        // Keep `outstanding >= 1` until monitor callbacks finish so
        // `XTaskQueueTerminate(wait = true)` cannot return while monitors run.
        let monitor_guard = task.work.clone_active();
        self.ports[port as usize].submit(task)?;
        // Copied out: a monitor may unregister itself.
        let monitors = lock(&self.monitors).clone();
        for (_, context, callback) in monitors {
            // SAFETY: stored from a `MonitorCallback` in `register_monitor`.
            let callback: MonitorCallback = unsafe { std::mem::transmute(callback) };
            callback(context as *mut c_void, Arc::as_ptr(self), port);
        }
        drop(monitor_guard);
        Ok(())
    }

    fn drain_pending_tasks(&self) -> Vec<ScheduledTask> {
        let mut pending = Vec::new();
        let mut uses_pool = false;
        for port in &self.ports {
            if port.mode == Mode::ThreadPool {
                uses_pool = true;
            }
            pending.extend(port.drain_for(&self.accounting));
        }
        if uses_pool {
            pending.extend(POOL.drain_for(&self.accounting));
        }
        pending
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) type Background = Box<dyn FnOnce() + Send>;

/// Host work bypasses the title's ports. Return the task intact on refusal
/// so the caller can choose a safe point for reentrant inline delivery.
pub(super) fn background(work: Background) -> Result<(), Background> {
    static HOST: LazyLock<Arc<QueueAccounting>> = LazyLock::new(QueueAccounting::new);
    let task = Task {
        context: 0,
        callback: TaskCallback::Background(work),
    };
    let work = HOST.try_acquire_work().expect("host pool never terminates");
    POOL.submit(ScheduledTask { task, work })
        .map_err(|rejected| match rejected.task.callback {
            TaskCallback::Background(work) => work,
            _ => unreachable!("submitted host work"),
        })
}

fn background_or_inline(work: Background) {
    if let Err(work) = background(work) {
        work();
    }
}

/// The process queue: `None` until first used (then a thread-pool queue),
/// `Some(None)` once the title clears it.
static PROCESS_QUEUE: Mutex<Option<Option<Arc<Queue>>>> = Mutex::new(None);

fn process_queue() -> Option<Arc<Queue>> {
    lock(&PROCESS_QUEUE)
        .get_or_insert_with(|| {
            Some(Queue::new([
                Port::new(Mode::ThreadPool),
                Port::new(Mode::ThreadPool),
            ]))
        })
        .clone()
}

/// A new reference to the queue behind `handle` (null: the process queue).
fn queue(handle: *const Queue) -> Option<Arc<Queue>> {
    if handle.is_null() {
        return process_queue();
    }
    // SAFETY: a handle we returned, which the title has not closed.
    unsafe {
        Arc::increment_strong_count(handle);
        Some(Arc::from_raw(handle))
    }
}

pub fn XTaskQueueCreate(work: u32, completion: u32, out: *mut *const Queue) -> HRESULT {
    let (Some(work), Some(completion)) = (Mode::from_raw(work), Mode::from_raw(completion)) else {
        return E_INVALIDARG;
    };
    if out.is_null() {
        return E_INVALIDARG;
    }
    let queue = Queue::new([Port::new(work), Port::new(completion)]);
    // SAFETY: checked non-null; the title passes room for a handle.
    unsafe { out.write(Arc::into_raw(queue)) };
    S_OK
}

/// A port handle points at the port, which its queue keeps alive.
pub fn XTaskQueueGetPort(handle: *const Queue, port: u32, out: *mut *const c_void) -> HRESULT {
    let Some(queue) = queue(handle) else {
        return E_INVALIDARG;
    };
    if port > COMPLETION || out.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: checked non-null.
    unsafe { out.write(Arc::as_ptr(&queue.ports[port as usize]).cast()) };
    S_OK
}

pub fn XTaskQueueCreateComposite(
    work: *const c_void,
    completion: *const c_void,
    out: *mut *const Queue,
) -> HRESULT {
    if work.is_null() || completion.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    let port = |p: *const c_void| {
        // SAFETY: a port handle from `XTaskQueueGetPort`, whose queue is open.
        unsafe {
            Arc::increment_strong_count(p.cast::<Port>());
            Arc::from_raw(p.cast::<Port>())
        }
    };
    let queue = Queue::new([port(work), port(completion)]);
    // SAFETY: checked non-null.
    unsafe { out.write(Arc::into_raw(queue)) };
    S_OK
}

pub fn XTaskQueueDuplicateHandle(handle: *const Queue, out: *mut *const Queue) -> HRESULT {
    match queue(handle) {
        Some(queue) if !out.is_null() => {
            // SAFETY: checked non-null.
            unsafe { out.write(Arc::into_raw(queue)) };
            S_OK
        }
        _ => E_INVALIDARG,
    }
}

pub fn XTaskQueueCloseHandle(handle: *const Queue) {
    if !handle.is_null() {
        // SAFETY: a handle we returned; this drops its reference.
        unsafe { Arc::decrement_strong_count(handle) };
    }
}

/// Runs one queued callback of a manual port; false if none came in time,
/// or none can come: the queue was terminated (which ends a wait under way,
/// as a dispatcher thread's loop expects).
pub fn XTaskQueueDispatch(handle: *const Queue, port: u32, timeout_ms: u32) -> bool {
    let Some(queue) = queue(handle) else {
        return false;
    };
    let Some(port) = queue.ports.get(port as usize) else {
        return false;
    };
    if port.mode != Mode::Manual || queue.is_terminated() {
        return false;
    }
    match port.take(timeout_ms, || queue.is_terminated()) {
        Some(task) => {
            let canceled = task.is_canceled();
            task.run(canceled);
            true
        }
        None => false,
    }
}

pub fn XTaskQueueSubmitDelayedCallback(
    handle: *const Queue,
    port: u32,
    delay_ms: u32,
    context: *mut c_void,
    callback: Option<Callback>,
) -> HRESULT {
    match (queue(handle), callback) {
        (Some(queue), Some(callback)) => queue.submit(port, delay_ms, Task::new(context, callback)),
        _ => E_INVALIDARG,
    }
}

/// Cancels what is still queued for this queue (callbacks see `canceled`),
/// refuses new work, and invokes `callback` after all outstanding work for
/// this queue has finished.
///
/// With `wait == true`, blocks until all outstanding work is canceled or
/// completed and `callback` (plus any previously registered termination
/// callbacks) has returned. With `wait == false`, cancellation and termination
/// run asynchronously unless the pool refuses the work, then inline.
pub fn XTaskQueueTerminate(
    handle: *const Queue,
    wait: bool,
    context: *mut c_void,
    callback: Option<TerminatedCallback>,
) -> HRESULT {
    let Some(queue) = queue(handle) else {
        return E_INVALIDARG;
    };
    let mut term_cb = callback.map(|cb| TermCallback::new(context, cb));
    let accounting = Arc::clone(&queue.accounting);
    {
        let mut term = lock(&accounting.term);
        term.terminated = true;
        accounting.terminated.store(true, Ordering::Release);
        if !wait
            && let Some(cb) = term_cb.take()
        {
            term.pending_callbacks.push(cb);
        }
        accounting.term_cv.notify_all();
    }
    let pending = queue.drain_pending_tasks();
    if !wait {
        if !pending.is_empty() {
            background_or_inline(Box::new(move || {
                for task in pending {
                    task.run(true);
                }
            }));
        }
        accounting.dispatch_pending_termination_callbacks();
        return S_OK;
    }

    for task in pending {
        task.run(true);
    }
    accounting.dispatch_pending_termination_callbacks();
    let sync_cb = {
        let term = lock(&accounting.term);
        let mut term = accounting
            .term_cv
            .wait_while(term, |t| {
                t.outstanding > 0 || t.running_callbacks > 0 || !t.pending_callbacks.is_empty()
            })
            .unwrap_or_else(|e| e.into_inner());
        term_cb.map(|cb| {
            term.running_callbacks += 1;
            (cb, RunningCallbackGuard(Arc::clone(&accounting)))
        })
    };
    if let Some((cb, guard)) = sync_cb {
        cb.run();
        drop(guard);
    }
    S_OK
}

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

pub fn XTaskQueueRegisterMonitor(
    handle: *const Queue,
    context: *mut c_void,
    callback: Option<MonitorCallback>,
    token: *mut u64,
) -> HRESULT {
    let (Some(queue), Some(callback)) = (queue(handle), callback) else {
        return E_INVALIDARG;
    };
    if token.is_null() {
        return E_INVALIDARG;
    }
    let id = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
    lock(&queue.monitors).push((id, context as usize, callback as usize));
    // SAFETY: checked non-null.
    unsafe { token.write(id) };
    S_OK
}

pub fn XTaskQueueUnregisterMonitor(handle: *const Queue, token: u64) {
    if let Some(queue) = queue(handle) {
        lock(&queue.monitors).retain(|m| m.0 != token);
    }
}

/// A new handle to the process queue, if there is one.
pub fn XTaskQueueGetCurrentProcessTaskQueue(out: *mut *const Queue) -> bool {
    let found = process_queue();
    if !out.is_null() {
        // SAFETY: checked non-null.
        unsafe { out.write(found.clone().map_or(std::ptr::null(), Arc::into_raw)) };
    }
    found.is_some()
}

pub fn XTaskQueueSetCurrentProcessTaskQueue(handle: *const Queue) {
    let new = if handle.is_null() {
        None
    } else {
        queue(handle)
    };
    *lock(&PROCESS_QUEUE) = Some(new);
}

/// An async block: what the title fills in, then the system area.
#[repr(C)]
pub struct AsyncBlock {
    pub queue: *const Queue,
    pub context: *mut c_void,
    pub callback: Option<CompletionRoutine>,
    /// Ours: [unused, status, result size, unused].
    pub internal: [usize; 4],
}

#[repr(C)]
pub struct ProviderData {
    pub block: *mut AsyncBlock,
    pub buffer_size: usize,
    pub buffer: *mut c_void,
    pub context: *mut c_void,
}

const OP_BEGIN: u32 = 0;
const OP_DO_WORK: u32 = 1;
const OP_GET_RESULT: u32 = 2;
const OP_CANCEL: u32 = 3;
const OP_CLEANUP: u32 = 4;

/// Host work runs outside the title queue. Keep its completion port alive
/// and count the operation even when the title only waits for status.
struct PendingCompletion {
    queue: Arc<Queue>,
    routine: Option<CompletionRoutine>,
    work: WorkGuard,
}

#[derive(Default)]
struct CallState {
    completing: bool,
    result: Option<HRESULT>,
    taking_result: bool,
    work_thread: Option<std::thread::ThreadId>,
    pending: Option<PendingCompletion>,
}

/// One call in flight, until its result is taken or it fails.
struct Call {
    provider: Provider,
    context: usize,
    identity: usize,
    state: Mutex<CallState>,
    finished: Condvar,
}

impl Call {
    fn provider(
        &self,
        op: u32,
        block: *mut AsyncBlock,
        size: usize,
        buffer: *mut c_void,
    ) -> HRESULT {
        let data = ProviderData {
            block,
            buffer_size: size,
            buffer,
            context: self.context as *mut c_void,
        };
        (self.provider)(op, &data)
    }
}

/// Calls by block address.
static CALLS: LazyLock<Mutex<HashMap<usize, Arc<Call>>>> = LazyLock::new(Default::default);

fn call(block: *mut AsyncBlock) -> Option<Arc<Call>> {
    lock(&CALLS).get(&(block as usize)).cloned()
}

/// The block's status and result-size words.
fn words(block: *mut AsyncBlock) -> (&'static AtomicUsize, &'static AtomicUsize) {
    // SAFETY: the title's block outlives the call; its system area is ours.
    unsafe {
        let internal = std::ptr::addr_of_mut!((*block).internal).cast::<AtomicUsize>();
        (&*internal.add(1), &*internal.add(2))
    }
}

fn status(block: *mut AsyncBlock) -> HRESULT {
    words(block).0.load(Ordering::Acquire) as u32 as i32
}

pub fn XAsyncBegin(
    block: *mut AsyncBlock,
    context: *mut c_void,
    identity: *const c_void,
    _identity_name: *const u8,
    provider: Option<Provider>,
) -> HRESULT {
    let Some(provider) = provider else {
        return E_INVALIDARG;
    };
    let call = match register(block, context, identity, Registration::Provider(provider)) {
        Ok(call) => call,
        Err(hr) => return hr,
    };
    // A failed begin fails the call, so the completion routine still runs.
    let hr = call.provider(OP_BEGIN, block, 0, std::ptr::null_mut());
    if hr < 0 {
        complete_call(call, block, hr, 0);
    }
    S_OK
}

enum Registration {
    Provider(Provider),
    HostStatus,
}

fn register(
    block: *mut AsyncBlock,
    context: *mut c_void,
    identity: *const c_void,
    registration: Registration,
) -> Result<Arc<Call>, HRESULT> {
    if block.is_null() {
        return Err(E_INVALIDARG);
    }
    let mut calls = lock(&CALLS);
    let std::collections::hash_map::Entry::Vacant(slot) = calls.entry(block as usize) else {
        return Err(E_INVALIDARG);
    };
    let mut state = CallState::default();
    let provider = match registration {
        Registration::Provider(provider) => provider,
        Registration::HostStatus => {
            extern "system" fn noop(_: u32, _: *const ProviderData) -> HRESULT {
                S_OK
            }
            // Reserve before publishing the call to cancellation or waiters.
            // Admission can hold the save order lock: refusal must leave the
            // block untouched and must never call title code inline.
            // SAFETY: the title supplies a live block and handle at entry.
            let (handle, routine) = unsafe { ((*block).queue, (*block).callback) };
            let queue = queue(handle).ok_or(E_INVALIDARG)?;
            let work = queue.accounting.try_acquire_work().ok_or(E_ABORT)?;
            state.pending = Some(PendingCompletion {
                queue,
                routine,
                work,
            });
            noop
        }
    };
    let call = Arc::new(Call {
        provider,
        context: context as usize,
        identity: identity as usize,
        state: Mutex::new(state),
        finished: Condvar::new(),
    });
    let (status, size) = words(block);
    size.store(0, Ordering::Release);
    status.store(E_PENDING as u32 as usize, Ordering::Release);
    slot.insert(call.clone());
    Ok(call)
}

/// Capture the exact call at registration for a status-only host operation.
/// Cancellation can already have freed or recycled the block by dispatch.
/// Publish against this call before returning any reentrant delivery work.
/// A late finish after cancellation does nothing, even after block reuse.
pub(super) fn pending_status(
    block: *mut AsyncBlock,
    identity: *const c_void,
) -> Result<impl FnOnce(HRESULT) -> Option<Background> + Send + 'static, HRESULT> {
    let call = register(
        block,
        std::ptr::null_mut(),
        identity,
        Registration::HostStatus,
    )?;
    let address = block as usize;
    Ok(move |hr| -> Option<Background> {
        let mut completion = publish_call(call, address as *mut AsyncBlock, hr, 0)?;
        if completion.routine.is_none() {
            // No completion port to submit to. Only termination might need
            // a worker, so ordinary status-only saves stay allocation-free here.
            return completion.work.as_mut()?.release();
        }
        Some(Box::new(move || completion.deliver()))
    })
}

/// Queues the provider's `DoWork` on the block's work port.
pub fn XAsyncSchedule(block: *mut AsyncBlock, delay_ms: u32) -> HRESULT {
    let Some(call) = call(block) else {
        return E_INVALIDARG;
    };
    // SAFETY: a block in flight is valid.
    let handle = unsafe { (*block).queue };
    let Some(queue) = queue(handle) else {
        return E_INVALIDARG;
    };
    let task = Task {
        context: block as usize,
        callback: TaskCallback::AsyncWork(call),
    };
    queue.submit(WORK, delay_ms, task)
}

/// Records the result (the first one wins), wakes waiters and queues the
/// completion routine on the block's completion port.
pub fn XAsyncComplete(block: *mut AsyncBlock, result: HRESULT, required_size: usize) {
    if let Some(call) = call(block) {
        complete_call(call, block, result, required_size);
    }
}

fn complete_call(call: Arc<Call>, block: *mut AsyncBlock, result: HRESULT, required_size: usize) {
    if let Some(completion) = publish_call(call, block, result, required_size) {
        completion.deliver();
    }
}

struct Completion {
    address: usize,
    queue: Option<Arc<Queue>>,
    routine: Option<CompletionRoutine>,
    work: Option<WorkGuard>,
}

impl Completion {
    fn deliver(self) {
        if let Some(routine) = self.routine {
            let block = self.address as *mut AsyncBlock;
            let task = Task::completion(block, routine);
            // Cleanup may have closed the caller's last handle. Keep our
            // reference through the inline callback on queue refusal.
            if self.queue.as_ref().is_none_or(|q| q.submit(COMPLETION, 0, task) != S_OK) {
                routine(block);
            }
        }
        // A queued callback now has its own WorkGuard. If termination raced
        // submission, the inline fallback has returned before we unblock it.
        drop(self.work);
    }
}

fn publish_call(
    call: Arc<Call>,
    block: *mut AsyncBlock,
    result: HRESULT,
    required_size: usize,
) -> Option<Completion> {
    if result == E_PENDING {
        return None;
    }
    let pending = {
        let mut state = lock(&call.state);
        if state.completing {
            return None;
        }
        state.completing = true;
        // Only the winner owns this reservation. A canceled save's stale
        // finish closures may outlive both termination and block reuse.
        state.pending.take()
    };
    // Read and retain before publishing: once the status is set (or `OP_CLEANUP`
    // runs), the title may free or reuse the block and close its queue handle (larp #5490).
    let (completion_queue, routine, pending_work) = match pending {
        Some(pending) => (Some(pending.queue), pending.routine, Some(pending.work)),
        // SAFETY: an ordinary provider's block is live until publication.
        // A host call's original queue handle may already be closed.
        None => unsafe {
            let routine = (*block).callback;
            let q = routine.and_then(|_| queue((*block).queue));
            (q, routine, None)
        },
    };
    let (status, size) = words(block);
    let release_now = result < 0 || required_size == 0;
    if release_now {
        // Wait for any in-flight `OP_DO_WORK` on another thread to exit before
        // running `OP_CLEANUP` and publishing terminal status (which lets the
        // title free or reuse `block`). Re-entrant completion from the worker
        // thread itself does not wait on itself.
        let me = std::thread::current().id();
        let state = lock(&call.state);
        let _state = call
            .finished
            .wait_while(state, |s| s.work_thread.is_some_and(|tid| tid != me))
            .unwrap_or_else(|e| e.into_inner());
        drop(_state);
        // Run cleanup before removing `block` from `CALLS` and publishing
        // `status`: neither `CALLS` nor `call.state` is held during
        // `OP_CLEANUP`, `block` remains valid, and `XAsyncGetStatus(_, true)`
        // keeps waiting until completion is published.
        call.provider(OP_CLEANUP, block, 0, std::ptr::null_mut());
    }
    {
        // Hold `CALLS` across removal and `status.store` so no concurrent
        // `XAsyncGetStatus(block, true)` can miss `block` in `CALLS` while
        // `status(block)` is still `E_PENDING`, and removal precedes
        // `status.store` so a caller seeing the terminal status can reuse
        // `block` immediately.
        let mut calls = lock(&CALLS);
        let mut state = lock(&call.state);
        if release_now
            && calls
                .get(&(block as usize))
                .is_some_and(|cur| Arc::ptr_eq(cur, &call))
        {
            calls.remove(&(block as usize));
        }
        size.store(required_size, Ordering::Release);
        status.store(result as u32 as usize, Ordering::Release);
        state.result = Some(result);
        call.finished.notify_all();
    }
    Some(Completion {
        address: block as usize,
        queue: completion_queue,
        routine,
        work: pending_work,
    })
}

pub fn XAsyncGetStatus(block: *mut AsyncBlock, wait: bool) -> HRESULT {
    if block.is_null() {
        return E_INVALIDARG;
    }
    if wait && let Some(call) = call(block) {
        let state = lock(&call.state);
        let state = call.finished.wait_while(state, |s| s.result.is_none())
            .unwrap_or_else(|e| e.into_inner());
        return state.result.expect("finished async call has a result");
    }
    status(block)
}

pub fn XAsyncGetResultSize(block: *mut AsyncBlock, out: *mut usize) -> HRESULT {
    if block.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    let hr = status(block);
    // Any nonnegative completion carries a result, not just S_OK: S_FALSE
    // is a success code too and a provider may return data with it.
    if hr >= 0 {
        // SAFETY: checked non-null.
        unsafe { out.write(words(block).1.load(Ordering::Acquire)) };
    }
    hr
}

/// Asks the provider to cancel; the call fails with `E_ABORT` unless the
/// provider completed it first.
pub fn XAsyncCancel(block: *mut AsyncBlock) {
    if let Some(call) = call(block) {
        if lock(&call.state).completing {
            return;
        }
        call.provider(OP_CANCEL, block, 0, std::ptr::null_mut());
        complete_call(call, block, E_ABORT, 0);
    }
}

/// Has the provider write the result into `buffer`, then ends the call.
pub fn XAsyncGetResult(
    block: *mut AsyncBlock,
    identity: *const c_void,
    buffer_size: usize,
    buffer: *mut c_void,
    used: *mut usize,
) -> HRESULT {
    if block.is_null() {
        return E_INVALIDARG;
    }
    let hr = status(block);
    let size = words(block).1.load(Ordering::Acquire);
    if hr < 0 || size == 0 {
        if hr >= 0 && !used.is_null() {
            // SAFETY: checked non-null.
            unsafe { used.write(0) };
        }
        return hr;
    }
    let Some(call) = call(block) else {
        return E_ILLEGAL_METHOD_CALL;
    };
    if call.identity != identity as usize {
        return E_INVALIDARG;
    }
    if buffer_size < size || buffer.is_null() {
        return E_NOT_SUFFICIENT_BUFFER;
    }
    {
        let mut state = lock(&call.state);
        if state.taking_result {
            return E_ILLEGAL_METHOD_CALL;
        }
        state.taking_result = true;
    }
    let hr = call.provider(OP_GET_RESULT, block, buffer_size, buffer);
    if !used.is_null() {
        // SAFETY: checked non-null.
        unsafe { used.write(size) };
    }
    call.provider(OP_CLEANUP, block, 0, std::ptr::null_mut());
    lock(&CALLS).remove(&(block as usize));
    hr
}

/// Starts a call on `block` that is already over: it completes with `hr`
/// and no result data, through the block's completion port as usual.
pub fn finished(block: *mut AsyncBlock, identity: *const c_void, hr: HRESULT) -> HRESULT {
    finished_with(
        block,
        identity,
        if hr < 0 { Err(hr) } else { Ok(Vec::new()) },
    )
}

/// Like [`finished`], with the bytes `XAsyncGetResult` hands out for
/// `identity` (an error has none).
pub fn finished_with(
    block: *mut AsyncBlock,
    identity: *const c_void,
    result: Result<Vec<u8>, HRESULT>,
) -> HRESULT {
    type Data = Result<Vec<u8>, HRESULT>;
    extern "system" fn provider(op: u32, data: *const ProviderData) -> HRESULT {
        // SAFETY: the runtime passes valid provider data; the context is the
        // boxed result until cleanup frees it.
        let data = unsafe { &*data };
        let result = data.context.cast::<Data>();
        match op {
            // SAFETY: boxed in `finished_with`; nothing runs after cleanup.
            OP_CLEANUP => drop(unsafe { Box::from_raw(result) }),
            OP_BEGIN => {
                // SAFETY: as above. Copied out: completing may clean up.
                let (hr, len) = match unsafe { &*result } {
                    Ok(bytes) => (S_OK, bytes.len()),
                    Err(hr) => (*hr, 0),
                };
                XAsyncComplete(data.block, hr, len);
            }
            // SAFETY: as above; the runtime checked the buffer's size.
            OP_GET_RESULT => unsafe {
                if let Ok(bytes) = &*result {
                    data.buffer
                        .cast::<u8>()
                        .copy_from(bytes.as_ptr(), bytes.len());
                }
            },
            _ => {}
        }
        S_OK
    }
    let context = Box::into_raw(Box::new(result));
    let hr = XAsyncBegin(
        block,
        context.cast(),
        identity,
        std::ptr::null(),
        Some(provider),
    );
    if hr < 0 {
        // Refused before the call existed, so no cleanup will come.
        // SAFETY: still ours.
        drop(unsafe { Box::from_raw(context) });
    }
    hr
}

/// Like [`finished_with`], but the result comes from `work`, run on a
/// thread of ours; the call stays pending until it returns (a dialog, say).
pub fn pending_with(
    block: *mut AsyncBlock,
    identity: *const c_void,
    work: impl FnOnce() -> Result<Vec<u8>, HRESULT> + Send + 'static,
) -> HRESULT {
    type Data = Mutex<Vec<u8>>;
    extern "system" fn provider(op: u32, data: *const ProviderData) -> HRESULT {
        // SAFETY: the runtime passes valid provider data; the context is the
        // `Arc<Data>` reference given to this call until `OP_CLEANUP` drops it.
        let data = unsafe { &*data };
        let state = data.context.cast::<Data>();
        match op {
            // SAFETY: created with `Arc::into_raw` in `pending_with`; called once.
            OP_CLEANUP => drop(unsafe { Arc::from_raw(state) }),
            // SAFETY: as above; the runtime checked the buffer's size.
            OP_GET_RESULT => unsafe {
                let bytes = (*state).lock().unwrap_or_else(|e| e.into_inner());
                data.buffer
                    .cast::<u8>()
                    .copy_from(bytes.as_ptr(), bytes.len());
            },
            _ => {}
        }
        S_OK
    }
    let state = Arc::new(Mutex::new(Vec::new()));
    let worker_state = Arc::clone(&state);
    let context = Arc::into_raw(state);
    let call = match register(
        block,
        context.cast_mut().cast(),
        identity,
        Registration::Provider(provider),
    ) {
        Ok(call) => call,
        Err(hr) => {
            // SAFETY: refused before the call existed; still ours.
            drop(unsafe { Arc::from_raw(context) });
            return hr;
        }
    };
    let block_addr = block as usize;
    std::thread::spawn(move || {
        larp_tracy::thread_name("xasync: asynchronous work");
        // (Its completion can run the title's callback on this thread.)
        super::placement::title_thread();
        let result = work();
        let (hr, len) = match &result {
            Ok(bytes) => (S_OK, bytes.len()),
            Err(hr) => (*hr, 0),
        };
        if let Ok(bytes) = result {
            *worker_state.lock().unwrap_or_else(|e| e.into_inner()) = bytes;
        }
        // Complete against the registered `Arc<Call>` rather than looking up
        // `block_addr` in `CALLS`: if `XAsyncCancel` already ended and the title
        // reused `block_addr`, this is a safe no-op.
        complete_call(call, block_addr as *mut AsyncBlock, hr, len);
    });
    S_OK
}

/// The result of a call begun with [`finished_with`] for `identity`, as a
/// `T` written through `out`.
pub fn result<T>(block: *mut AsyncBlock, identity: *const c_void, out: *mut T) -> HRESULT {
    XAsyncGetResult(
        block,
        identity,
        size_of::<T>(),
        out.cast(),
        std::ptr::null_mut(),
    )
}

/// The bytes of a value, for [`finished_with`].
pub fn bytes<T: Copy>(value: T) -> Vec<u8> {
    // SAFETY: a `Copy` value is plain data; padding bytes are never read.
    unsafe { std::slice::from_raw_parts((&raw const value).cast::<u8>(), size_of::<T>()) }.to_vec()
}

type Work = extern "system" fn(*mut AsyncBlock) -> HRESULT;

/// Runs `work` on the block's work port as an async call of its own; its
/// return value is the call's result.
pub fn XAsyncRun(block: *mut AsyncBlock, work: Option<Work>) -> HRESULT {
    extern "system" fn provider(op: u32, data: *const ProviderData) -> HRESULT {
        // SAFETY: the runtime passes valid provider data.
        let data = unsafe { &*data };
        match op {
            OP_BEGIN => XAsyncSchedule(data.block, 0),
            OP_DO_WORK => {
                // SAFETY: the context is the `Work` given to `XAsyncRun`.
                let work = unsafe { std::mem::transmute::<*mut c_void, Work>(data.context) };
                work(data.block)
            }
            _ => S_OK,
        }
    }
    let Some(work) = work else {
        return E_INVALIDARG;
    };
    let identity = XAsyncRun as *const c_void;
    XAsyncBegin(
        block,
        work as *mut c_void,
        identity,
        std::ptr::null(),
        Some(provider),
    )
}

// The object `QueryApiImpl` returns. Each method takes the object first,
// then the API's arguments; slot offsets as titles call them.

pub static OBJECT: Object = Object::new("task queue", &VTABLE);

/// Its interface id is the provider's.
pub const INTERFACES: &[Interface] = &[(PROVIDER, PROVIDER, &OBJECT)];

type This = *const Object;
extern "system" fn m_get_status(_: This, b: *mut AsyncBlock, wait: u8) -> HRESULT {
    XAsyncGetStatus(b, wait != 0)
}
extern "system" fn m_get_result_size(_: This, b: *mut AsyncBlock, out: *mut usize) -> HRESULT {
    XAsyncGetResultSize(b, out)
}
extern "system" fn m_cancel(_: This, b: *mut AsyncBlock) {
    XAsyncCancel(b)
}
extern "system" fn m_run(_: This, b: *mut AsyncBlock, work: Option<Work>) -> HRESULT {
    XAsyncRun(b, work)
}
extern "system" fn m_begin(
    _: This,
    b: *mut AsyncBlock,
    context: *mut c_void,
    identity: *const c_void,
    name: *const u8,
    provider: Option<Provider>,
) -> HRESULT {
    XAsyncBegin(b, context, identity, name, provider)
}
extern "system" fn m_schedule(_: This, b: *mut AsyncBlock, delay: u32) -> HRESULT {
    XAsyncSchedule(b, delay)
}
extern "system" fn m_complete(_: This, b: *mut AsyncBlock, hr: HRESULT, size: usize) {
    XAsyncComplete(b, hr, size)
}
extern "system" fn m_get_result(
    _: This,
    b: *mut AsyncBlock,
    identity: *const c_void,
    size: usize,
    buffer: *mut c_void,
    used: *mut usize,
) -> HRESULT {
    XAsyncGetResult(b, identity, size, buffer, used)
}
extern "system" fn m_create(
    _: This,
    work: u32,
    completion: u32,
    out: *mut *const Queue,
) -> HRESULT {
    XTaskQueueCreate(work, completion, out)
}
extern "system" fn m_create_composite(
    _: This,
    work: *const c_void,
    completion: *const c_void,
    out: *mut *const Queue,
) -> HRESULT {
    XTaskQueueCreateComposite(work, completion, out)
}
extern "system" fn m_get_port(
    _: This,
    q: *const Queue,
    port: u32,
    out: *mut *const c_void,
) -> HRESULT {
    XTaskQueueGetPort(q, port, out)
}
extern "system" fn m_duplicate(_: This, q: *const Queue, out: *mut *const Queue) -> HRESULT {
    XTaskQueueDuplicateHandle(q, out)
}
extern "system" fn m_dispatch(_: This, q: *const Queue, port: u32, timeout: u32) -> bool {
    XTaskQueueDispatch(q, port, timeout)
}
extern "system" fn m_close(_: This, q: *const Queue) {
    XTaskQueueCloseHandle(q)
}
extern "system" fn m_submit(
    _: This,
    q: *const Queue,
    port: u32,
    context: *mut c_void,
    callback: Option<Callback>,
) -> HRESULT {
    XTaskQueueSubmitDelayedCallback(q, port, 0, context, callback)
}
extern "system" fn m_submit_delayed(
    _: This,
    q: *const Queue,
    port: u32,
    delay: u32,
    context: *mut c_void,
    callback: Option<Callback>,
) -> HRESULT {
    XTaskQueueSubmitDelayedCallback(q, port, delay, context, callback)
}
extern "system" fn m_terminate(
    _: This,
    q: *const Queue,
    wait: u8,
    context: *mut c_void,
    callback: Option<TerminatedCallback>,
) -> HRESULT {
    XTaskQueueTerminate(q, wait != 0, context, callback)
}
extern "system" fn m_register_monitor(
    _: This,
    q: *const Queue,
    context: *mut c_void,
    callback: Option<MonitorCallback>,
    token: *mut u64,
) -> HRESULT {
    XTaskQueueRegisterMonitor(q, context, callback, token)
}
extern "system" fn m_unregister_monitor(_: This, q: *const Queue, token: u64) {
    XTaskQueueUnregisterMonitor(q, token)
}
extern "system" fn m_get_process_queue(_: This, out: *mut *const Queue) -> bool {
    XTaskQueueGetCurrentProcessTaskQueue(out)
}
extern "system" fn m_set_process_queue(_: This, q: *const Queue) {
    XTaskQueueSetCurrentProcessTaskQueue(q)
}
/// The runtime's debug check that the caller is not a time-critical thread,
/// which every runtime call in a title makes first.
extern "system" fn m_check_thread(_: This) {}

static VTABLE: Methods<31> = Methods([
    missing::<0> as *const (),         // 0x00 QueryInterface
    add_ref as *const (),              // 0x08 AddRef
    add_ref as *const (),              // 0x10 Release: the object is static
    m_get_status as *const (),         // 0x18
    m_get_result_size as *const (),    // 0x20
    m_cancel as *const (),             // 0x28
    m_run as *const (),                // 0x30
    m_begin as *const (),              // 0x38
    missing::<8> as *const (),         // 0x40
    m_schedule as *const (),           // 0x48
    m_complete as *const (),           // 0x50
    m_get_result as *const (),         // 0x58
    m_create as *const (),             // 0x60
    m_create_composite as *const (),   // 0x68
    m_get_port as *const (),           // 0x70
    m_duplicate as *const (),          // 0x78
    m_dispatch as *const (),           // 0x80
    m_close as *const (),              // 0x88
    m_submit as *const (),             // 0x90
    m_submit_delayed as *const (),     // 0x98
    missing::<20> as *const (),        // 0xa0 register a wait handle
    missing::<21> as *const (),        // 0xa8 unregister it
    m_terminate as *const (),          // 0xb0
    m_register_monitor as *const (),   // 0xb8
    m_unregister_monitor as *const (), // 0xc0
    m_get_process_queue as *const (),  // 0xc8
    m_set_process_queue as *const (),  // 0xd0
    missing::<27> as *const (),        // 0xd8 thread time-sensitivity
    missing::<28> as *const (),        // 0xe0
    m_check_thread as *const (),       // 0xe8
    missing::<30> as *const (),        // 0xf0
]);

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    fn manual_queue() -> *const Queue {
        let mut q = std::ptr::null();
        assert_eq!(XTaskQueueCreate(0, 0, &mut q), S_OK);
        q
    }

    #[derive(Default)]
    struct WorkCounts {
        runs: AtomicUsize,
        cleanups: AtomicUsize,
    }

    impl WorkCounts {
        fn begin(&self, block: *mut AsyncBlock) {
            extern "system" fn provider(op: u32, data: *const ProviderData) -> HRESULT {
                // SAFETY: each test keeps the counters alive through cleanup and dispatch.
                let counts = unsafe { &*(*data).context.cast::<WorkCounts>() };
                match op {
                    OP_DO_WORK => counts.runs.fetch_add(1, Ordering::Relaxed),
                    OP_CLEANUP => counts.cleanups.fetch_add(1, Ordering::Relaxed),
                    _ => return S_OK,
                };
                S_OK
            }
            let context = std::ptr::from_ref(self).cast_mut().cast();
            assert_eq!(
                XAsyncBegin(
                    block,
                    context,
                    std::ptr::null(),
                    std::ptr::null(),
                    Some(provider),
                ),
                S_OK
            );
        }

        fn check(&self, runs: usize, cleanups: usize) {
            assert_eq!(self.runs.load(Ordering::Relaxed), runs);
            assert_eq!(self.cleanups.load(Ordering::Relaxed), cleanups);
        }
    }

    fn manual_block() -> AsyncBlock {
        AsyncBlock {
            queue: manual_queue(),
            context: std::ptr::null_mut(),
            callback: None,
            internal: [0; 4],
        }
    }

    struct StatusProbe {
        queue: std::sync::Weak<Queue>,
        // Status and whether termination still counts the callback.
        completions: Mutex<Vec<(HRESULT, bool)>>,
    }

    impl StatusProbe {
        fn attach(block: &mut AsyncBlock) -> Box<Self> {
            extern "system" fn completed(block: *mut AsyncBlock) {
                // SAFETY: the test keeps the probe and block through dispatch.
                let probe = unsafe { &*(*block).context.cast::<StatusProbe>() };
                let counted = probe
                    .queue
                    .upgrade()
                    .is_some_and(|q| lock(&q.accounting.term).outstanding > 0);
                lock(&probe.completions).push((XAsyncGetStatus(block, false), counted));
            }
            let probe = Box::new(Self {
                queue: Arc::downgrade(&queue(block.queue).unwrap()),
                completions: Mutex::default(),
            });
            block.context = std::ptr::from_ref(&*probe).cast_mut().cast();
            block.callback = Some(completed);
            probe
        }
    }

    #[test]
    fn pending_status_termination_waits_through_refused_manual_completion() {
        let mut block = manual_block();
        let probe = StatusProbe::attach(&mut block);
        let accounting = queue(block.queue).unwrap().accounting.clone();
        let finish = pending_status(&mut block, std::ptr::null()).unwrap();
        let handle = block.queue as usize;
        let waiter = std::thread::spawn(move || {
            let q = handle as *const Queue;
            let hr = XTaskQueueTerminate(q, true, std::ptr::null_mut(), None);
            XTaskQueueCloseHandle(q);
            hr
        });

        // Synchronize on termination itself, before allowing the disk result.
        let (term, _) = accounting
            .term_cv
            .wait_timeout_while(lock(&accounting.term), Duration::from_secs(5), |t| {
                !t.terminated
            })
            .unwrap_or_else(|e| e.into_inner());
        assert!(term.terminated);
        assert_eq!(term.outstanding, 1);
        drop(term);
        assert!(!waiter.is_finished());
        assert_eq!(XAsyncGetStatus(&mut block, false), E_PENDING);
        let deliver = finish(S_OK).unwrap();
        assert_eq!(XAsyncGetStatus(&mut block, false), S_OK);
        assert!(!waiter.is_finished());
        deliver();
        assert_eq!(waiter.join().unwrap(), S_OK);
        assert_eq!(*lock(&probe.completions), [(S_OK, true)]);
        assert!(probe.queue.upgrade().is_none());
    }

    #[test]
    fn pending_status_keeps_last_closed_handle_alive_through_immediate_callback() {
        let mut block = AsyncBlock {
            queue: std::ptr::null(),
            context: std::ptr::null_mut(),
            callback: None,
            internal: [0; 4],
        };
        assert_eq!(XTaskQueueCreate(3, 3, &mut block.queue), S_OK);
        let probe = StatusProbe::attach(&mut block);
        let finish = pending_status(&mut block, std::ptr::null()).unwrap();
        XTaskQueueCloseHandle(block.queue);
        assert!(probe.queue.upgrade().is_some());
        let deliver = finish(S_OK).unwrap();
        assert!(probe.queue.upgrade().is_some());
        deliver();
        assert_eq!(*lock(&probe.completions), [(S_OK, true)]);
        assert!(probe.queue.upgrade().is_none());
    }

    #[test]
    fn pending_status_cancel_hands_off_to_manual_dispatch_before_block_reuse() {
        let mut block = manual_block();
        let probe = StatusProbe::attach(&mut block);
        let accounting = queue(block.queue).unwrap().accounting.clone();
        let late = pending_status(&mut block, std::ptr::null()).unwrap();
        assert!(matches!(
            pending_status(&mut block, std::ptr::null()),
            Err(E_INVALIDARG)
        ));
        XAsyncCancel(&mut block);
        assert_eq!(XAsyncGetStatus(&mut block, false), E_ABORT);
        assert!(lock(&probe.completions).is_empty());
        assert_eq!(lock(&accounting.term).outstanding, 1);
        assert!(XTaskQueueDispatch(block.queue, COMPLETION, 0));
        assert_eq!(*lock(&probe.completions), [(E_ABORT, true)]);
        assert_eq!(lock(&accounting.term).outstanding, 0);
        XTaskQueueCloseHandle(block.queue);
        assert!(probe.queue.upgrade().is_none());

        block.queue = manual_queue();
        block.callback = None;
        let replacement = pending_status(&mut block, std::ptr::null()).unwrap();
        let accounting = queue(block.queue).unwrap().accounting.clone();
        assert!(late(S_OK).is_none());
        assert_eq!(XAsyncGetStatus(&mut block, false), E_PENDING);
        assert_eq!(lock(&accounting.term).outstanding, 1);
        assert!(replacement(E_INVALIDARG).is_none());
        assert_eq!(XAsyncGetStatus(&mut block, false), E_INVALIDARG);
        assert_eq!(lock(&accounting.term).outstanding, 0);
        assert!(!XTaskQueueDispatch(block.queue, COMPLETION, 0));
        XTaskQueueCloseHandle(block.queue);
    }

    #[test]
    fn pending_status_refuses_terminated_queue_without_publication_or_callback() {
        let mut block = manual_block();
        let probe = StatusProbe::attach(&mut block);
        block.internal = [1, 2, 3, 4];
        assert_eq!(
            XTaskQueueTerminate(block.queue, true, std::ptr::null_mut(), None),
            S_OK
        );
        assert!(matches!(
            pending_status(&mut block, std::ptr::null()),
            Err(E_ABORT)
        ));
        assert!(call(&mut block).is_none());
        assert_eq!(block.internal, [1, 2, 3, 4]);
        assert!(lock(&probe.completions).is_empty());
        XTaskQueueCloseHandle(block.queue);
        assert!(probe.queue.upgrade().is_none());
    }

    fn reuse_before_work(delay: u32, terminate: bool) {
        let mut block = manual_block();
        let first = WorkCounts::default();
        let second = WorkCounts::default();
        first.begin(&mut block);
        assert_eq!(XAsyncSchedule(&mut block, delay), S_OK);
        XAsyncCancel(&mut block);
        assert_eq!(XAsyncGetStatus(&mut block, false), E_ABORT);

        second.begin(&mut block);
        if terminate {
            assert_eq!(
                XTaskQueueTerminate(block.queue, true, std::ptr::null_mut(), None),
                S_OK
            );
        } else {
            assert!(XTaskQueueDispatch(block.queue, WORK, 2_000));
        }
        first.check(0, 1);
        second.check(0, 0);
        assert_eq!(XAsyncGetStatus(&mut block, false), E_PENDING);
        XAsyncComplete(&mut block, S_OK, 0);
        assert_eq!(XAsyncGetStatus(&mut block, false), S_OK);
        second.check(0, 1);
        XTaskQueueCloseHandle(block.queue);
    }

    #[test]
    fn scheduled_work_skips_reused_block_on_delayed_dispatch() {
        reuse_before_work(1, false);
    }

    #[test]
    fn scheduled_work_skips_reused_block_on_termination() {
        reuse_before_work(0, true);
        reuse_before_work(5_000, true);
    }

    #[test]
    fn scheduled_work_runs_once_and_releases_its_call_on_refusal() {
        let mut block = manual_block();
        let counts = WorkCounts::default();
        counts.begin(&mut block);
        assert_eq!(XAsyncSchedule(&mut block, 0), S_OK);
        assert!(XTaskQueueDispatch(block.queue, WORK, 0));
        assert_eq!(XAsyncGetStatus(&mut block, false), S_OK);
        counts.check(1, 1);

        assert_eq!(
            XTaskQueueTerminate(block.queue, true, std::ptr::null_mut(), None),
            S_OK
        );
        counts.begin(&mut block);
        let weak = Arc::downgrade(&call(&mut block).unwrap());
        assert_eq!(XAsyncSchedule(&mut block, 0), E_ABORT);
        assert_eq!(XAsyncGetStatus(&mut block, false), E_PENDING);
        XAsyncCancel(&mut block);
        assert!(weak.upgrade().is_none());
        counts.check(1, 2);
        XTaskQueueCloseHandle(block.queue);
    }

    #[test]
    fn scheduled_work_skips_a_call_with_an_unread_result() {
        let mut block = manual_block();
        let counts = WorkCounts::default();
        counts.begin(&mut block);
        assert_eq!(XAsyncSchedule(&mut block, 0), S_OK);
        XAsyncComplete(&mut block, S_OK, 1);
        assert!(XTaskQueueDispatch(block.queue, WORK, 0));
        counts.check(0, 0);
        let mut byte = 0u8;
        assert_eq!(result(&mut block, std::ptr::null(), &mut byte), S_OK);
        counts.check(0, 1);
        XTaskQueueCloseHandle(block.queue);
    }

    #[test]
    fn refused_begin_schedule_still_runs_the_completion_routine_once() {
        extern "system" fn work(_: *mut AsyncBlock) -> HRESULT {
            S_OK
        }
        extern "system" fn completed(block: *mut AsyncBlock) {
            // SAFETY: the counter lives until the synchronous fallback returns.
            let count = unsafe { &*(*block).context.cast::<AtomicUsize>() };
            count.fetch_add(1, Ordering::Relaxed);
        }
        let mut block = manual_block();
        let count = AtomicUsize::new(0);
        block.context = std::ptr::from_ref(&count).cast_mut().cast();
        block.callback = Some(completed);
        assert_eq!(
            XTaskQueueTerminate(block.queue, true, std::ptr::null_mut(), None),
            S_OK
        );
        assert_eq!(XAsyncRun(&mut block, Some(work)), S_OK);
        assert_eq!(XAsyncGetStatus(&mut block, false), E_ABORT);
        assert_eq!(count.load(Ordering::Relaxed), 1);
        XTaskQueueCloseHandle(block.queue);
    }

    #[test]
    fn inline_completion_keeps_the_queue_alive_through_cleanup() {
        struct Probe {
            queue: std::sync::Weak<Queue>,
            alive: AtomicUsize,
        }
        extern "system" fn provider(op: u32, data: *const ProviderData) -> HRESULT {
            if op == OP_CLEANUP {
                // SAFETY: the caller owns the manual queue handle until this cleanup.
                XTaskQueueCloseHandle(unsafe { (*(*data).block).queue });
            }
            S_OK
        }
        extern "system" fn completed(block: *mut AsyncBlock) {
            // SAFETY: the probe outlives this synchronous completion.
            let probe = unsafe { &*(*block).context.cast::<Probe>() };
            if probe.queue.upgrade().is_some() {
                probe.alive.fetch_add(1, Ordering::Relaxed);
            }
        }
        let mut block = manual_block();
        let probe = Probe {
            queue: Arc::downgrade(&queue(block.queue).unwrap()),
            alive: AtomicUsize::new(0),
        };
        block.context = std::ptr::from_ref(&probe).cast_mut().cast();
        block.callback = Some(completed);
        let null = std::ptr::null();
        assert_eq!(XTaskQueueTerminate(block.queue, true, std::ptr::null_mut(), None), S_OK);
        assert_eq!(XAsyncBegin(&mut block, std::ptr::null_mut(), null, null.cast(), Some(provider)), S_OK);
        XAsyncComplete(&mut block, S_OK, 0);
        assert_eq!(probe.alive.load(Ordering::Relaxed), 1);
        assert!(probe.queue.upgrade().is_none());
    }

    #[test]
    fn scheduled_work_releases_canceled_call_when_manual_queue_is_dropped() {
        let mut block = manual_block();
        let counts = WorkCounts::default();
        counts.begin(&mut block);
        let weak = Arc::downgrade(&call(&mut block).unwrap());
        assert_eq!(XAsyncSchedule(&mut block, 0), S_OK);
        XAsyncCancel(&mut block);
        assert!(weak.upgrade().is_some());
        XTaskQueueCloseHandle(block.queue);
        assert!(weak.upgrade().is_none());
        counts.check(0, 1);
    }

    #[test]
    fn terminate_wait_true_cancels_long_delayed_callback_before_termination_callback() {
        struct Ctx {
            events: Mutex<Vec<&'static str>>,
        }
        extern "system" fn delayed_cb(ctx: *mut c_void, canceled: bool) {
            // SAFETY: `Ctx` outlives `XTaskQueueTerminate(wait=true)`.
            let ctx = unsafe { &*ctx.cast::<Ctx>() };
            lock(&ctx.events).push(if canceled { "delayed_canceled" } else { "delayed_ran" });
        }
        extern "system" fn term_cb(ctx: *mut c_void) {
            // SAFETY: `Ctx` outlives `XTaskQueueTerminate(wait=true)`.
            let ctx = unsafe { &*ctx.cast::<Ctx>() };
            lock(&ctx.events).push("terminated");
        }

        let q = manual_queue();
        let ctx = Box::new(Ctx {
            events: Mutex::new(Vec::new()),
        });
        let raw_ctx = (&*ctx as *const Ctx).cast_mut().cast();

        // A multi-second delay must be woken promptly on termination rather than
        // blocking for the full delay duration.
        assert_eq!(
            XTaskQueueSubmitDelayedCallback(q, WORK, 5_000, raw_ctx, Some(delayed_cb)),
            S_OK
        );
        let started = Instant::now();
        assert_eq!(XTaskQueueTerminate(q, true, raw_ctx, Some(term_cb)), S_OK);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "termination should wake delayed submissions promptly, took {:?}",
            started.elapsed()
        );
        assert_eq!(*lock(&ctx.events), vec!["delayed_canceled", "terminated"]);
        assert_eq!(
            XTaskQueueSubmitDelayedCallback(q, WORK, 0, raw_ctx, Some(delayed_cb)),
            E_ABORT
        );
        XTaskQueueCloseHandle(q);
    }

    #[test]
    fn get_status_wait_never_returns_e_pending_during_cleanup_window_and_allows_reuse() {
        struct CleanupGate {
            in_cleanup_tx: Mutex<Option<std::sync::mpsc::Sender<()>>>,
            release_rx: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
            saw_status_in_cleanup: AtomicUsize,
        }
        extern "system" fn gated_provider(op: u32, data: *const ProviderData) -> HRESULT {
            // SAFETY: valid provider data; context points to `CleanupGate` kept alive for the test.
            let data = unsafe { &*data };
            if op == OP_CLEANUP {
                let gate = unsafe { &*data.context.cast::<CleanupGate>() };
                // Re-entrantly querying status and attempting completion inside OP_CLEANUP
                // must neither deadlock nor observe a prematurely published terminal status.
                let st = XAsyncGetStatus(data.block, false);
                gate.saw_status_in_cleanup.store(st as u32 as usize, Ordering::Release);
                XAsyncComplete(data.block, E_INVALIDARG, 0);
                if let Some(tx) = lock(&gate.in_cleanup_tx).take() {
                    let _ = tx.send(());
                }
                if let Some(rx) = lock(&gate.release_rx).take() {
                    let _ = rx.recv();
                }
            }
            S_OK
        }
        extern "system" fn noop_provider(_op: u32, _data: *const ProviderData) -> HRESULT {
            S_OK
        }

        let q = manual_queue();
        // Exercise both zero-size success (`S_OK`, 0) and failure (`E_ABORT`, 0) paths.
        for terminal in [S_OK, E_ABORT] {
            let mut block = Box::new(AsyncBlock {
                queue: q,
                context: std::ptr::null_mut(),
                callback: None,
                internal: [0; 4],
            });
            let (in_cleanup_tx, in_cleanup_rx) = std::sync::mpsc::channel();
            let (release_tx, release_rx) = std::sync::mpsc::channel();
            let gate = Box::new(CleanupGate {
                in_cleanup_tx: Mutex::new(Some(in_cleanup_tx)),
                release_rx: Mutex::new(Some(release_rx)),
                saw_status_in_cleanup: AtomicUsize::new(0),
            });
            let raw_gate = (&*gate as *const CleanupGate).cast_mut().cast();

            assert_eq!(
                XAsyncBegin(&mut *block, raw_gate, std::ptr::null(), std::ptr::null(), Some(gated_provider)),
                S_OK
            );

            let block_addr = (&mut *block as *mut AsyncBlock) as usize;
            let completer = std::thread::spawn(move || {
                XAsyncComplete(block_addr as *mut AsyncBlock, terminal, 0);
            });
            in_cleanup_rx.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(
                gate.saw_status_in_cleanup.load(Ordering::Acquire) as u32 as i32,
                E_PENDING,
                "status must stay E_PENDING while OP_CLEANUP runs"
            );
            assert_eq!(XAsyncGetStatus(&mut *block, false), E_PENDING);

            let (waiter_tx, waiter_rx) = std::sync::mpsc::channel();
            let waiter = std::thread::spawn(move || {
                let hr = XAsyncGetStatus(block_addr as *mut AsyncBlock, true);
                let _ = waiter_tx.send(hr);
            });
            assert!(
                waiter_rx.recv_timeout(Duration::from_millis(50)).is_err(),
                "XAsyncGetStatus(wait=true) must block during OP_CLEANUP instead of returning E_PENDING"
            );

            release_tx.send(()).unwrap();
            let got = waiter_rx.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(got, terminal, "wait=true must observe exact terminal status");
            waiter.join().unwrap();
            completer.join().unwrap();

            // Immediately reusing the same AsyncBlock address after wait=true returns must succeed.
            assert_eq!(
                XAsyncBegin(&mut *block, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), Some(noop_provider)),
                S_OK
            );
            XAsyncComplete(&mut *block, S_OK, 0);
            assert_eq!(XAsyncGetStatus(&mut *block, true), S_OK);
        }
        XTaskQueueCloseHandle(q);
    }

    #[test]
    fn get_status_wait_concurrent_stress_never_returns_e_pending() {
        extern "system" fn noop_provider(_op: u32, _data: *const ProviderData) -> HRESULT {
            S_OK
        }

        let q = manual_queue();
        for round in 0..128usize {
            let terminal = if round % 2 == 0 { S_OK } else { E_ABORT };
            let mut block = Box::new(AsyncBlock {
                queue: q,
                context: std::ptr::null_mut(),
                callback: None,
                internal: [0; 4],
            });
            assert_eq!(
                XAsyncBegin(&mut *block, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), Some(noop_provider)),
                S_OK
            );

            let block_addr = (&mut *block as *mut AsyncBlock) as usize;
            let barrier = Arc::new(Barrier::new(2));
            let b1 = Arc::clone(&barrier);
            let completer = std::thread::spawn(move || {
                b1.wait();
                XAsyncComplete(block_addr as *mut AsyncBlock, terminal, 0);
            });
            barrier.wait();
            let hr = XAsyncGetStatus(&mut *block, true);
            completer.join().unwrap();
            assert_eq!(hr, terminal, "round {round}: wait=true must never return E_PENDING");
        }
        XTaskQueueCloseHandle(q);
    }

    #[test]
    fn cancel_pending_with_keeps_worker_state_alive_and_does_not_complete_reused_block() {
        extern "system" fn noop_provider(_op: u32, _data: *const ProviderData) -> HRESULT {
            S_OK
        }

        let q = manual_queue();
        let mut block = Box::new(AsyncBlock {
            queue: q,
            context: std::ptr::null_mut(),
            callback: None,
            internal: [0; 4],
        });
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();

        assert_eq!(
            pending_with(&mut *block, std::ptr::null(), move || {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                let _ = done_tx.send(());
                Ok(vec![1, 2, 3, 4])
            }),
            S_OK
        );
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        // Cancel while the worker is still blocked, then immediately reuse the same block.
        XAsyncCancel(&mut *block);
        assert_eq!(XAsyncGetStatus(&mut *block, false), E_ABORT);
        assert_eq!(
            XAsyncBegin(&mut *block, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), Some(noop_provider)),
            S_OK
        );

        // Let the canceled worker finish writing its Ok(bytes) and calling complete_call.
        release_tx.send(()).unwrap();
        done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        std::thread::sleep(Duration::from_millis(20));

        // Reused block must still be pending, not completed by the canceled worker.
        assert_eq!(XAsyncGetStatus(&mut *block, false), E_PENDING);
        XAsyncComplete(&mut *block, S_OK, 0);
        assert_eq!(XAsyncGetStatus(&mut *block, false), S_OK);
        XTaskQueueCloseHandle(q);
    }

    #[test]
    fn cancel_waits_for_in_flight_do_work_before_running_cleanup() {
        struct Ctx {
            in_work_tx: Mutex<Option<std::sync::mpsc::Sender<()>>>,
            release_rx: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
            in_work: AtomicBool,
            cleanup_saw_in_work: AtomicBool,
            cleaned: AtomicBool,
        }
        extern "system" fn provider(op: u32, data: *const ProviderData) -> HRESULT {
            let ctx = unsafe { &*(*data).context.cast::<Ctx>() };
            match op {
                OP_DO_WORK => {
                    ctx.in_work.store(true, Ordering::Release);
                    if let Some(tx) = ctx.in_work_tx.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                    if let Some(rx) = ctx.release_rx.lock().unwrap().take() {
                        let _ = rx.recv();
                    }
                    ctx.in_work.store(false, Ordering::Release);
                    S_OK
                }
                OP_CLEANUP => {
                    if ctx.in_work.load(Ordering::Acquire) {
                        ctx.cleanup_saw_in_work.store(true, Ordering::Release);
                    }
                    ctx.cleaned.store(true, Ordering::Release);
                    S_OK
                }
                _ => S_OK,
            }
        }

        let mut q: *const Queue = std::ptr::null();
        assert_eq!(XTaskQueueCreate(Mode::ThreadPool as u32, Mode::Manual as u32, &mut q), S_OK);
        let (in_work_tx, in_work_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let ctx = Box::new(Ctx {
            in_work_tx: Mutex::new(Some(in_work_tx)),
            release_rx: Mutex::new(Some(release_rx)),
            in_work: AtomicBool::new(false),
            cleanup_saw_in_work: AtomicBool::new(false),
            cleaned: AtomicBool::new(false),
        });
        let mut block = Box::new(AsyncBlock {
            queue: q,
            context: std::ptr::null_mut(),
            callback: None,
            internal: [0; 4],
        });
        assert_eq!(
            XAsyncBegin(&mut *block, (&*ctx as *const Ctx).cast_mut().cast(), std::ptr::null(), std::ptr::null(), Some(provider)),
            S_OK
        );
        assert_eq!(XAsyncSchedule(&mut *block, 0), S_OK);
        in_work_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        let block_addr = (&mut *block as *mut AsyncBlock) as usize;
        let (cancel_done_tx, cancel_done_rx) = std::sync::mpsc::channel();
        let canceler = std::thread::spawn(move || {
            XAsyncCancel(block_addr as *mut AsyncBlock);
            let _ = cancel_done_tx.send(());
        });

        // Cancel must wait until OP_DO_WORK returns before calling OP_CLEANUP.
        assert!(
            cancel_done_rx.recv_timeout(Duration::from_millis(50)).is_err(),
            "XAsyncCancel must not finish cleanup while OP_DO_WORK is still active"
        );
        assert!(!ctx.cleaned.load(Ordering::Acquire));

        release_tx.send(()).unwrap();
        cancel_done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        canceler.join().unwrap();

        assert!(ctx.cleaned.load(Ordering::Acquire));
        assert!(!ctx.cleanup_saw_in_work.load(Ordering::Acquire));
        assert_eq!(XAsyncGetStatus(&mut *block, false), E_ABORT);
        XTaskQueueTerminate(q, true, std::ptr::null_mut(), None);
        XTaskQueueCloseHandle(q);
    }

    #[test]
    fn terminate_wait_true_waits_for_running_monitor_callback() {
        struct MonitorCtx {
            entered_tx: Mutex<Option<std::sync::mpsc::Sender<()>>>,
            release_rx: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
            finished: AtomicBool,
        }
        extern "system" fn monitor_cb(context: *mut c_void, _queue: *const Queue, _port: u32) {
            let ctx = unsafe { &*context.cast::<MonitorCtx>() };
            if let Some(tx) = ctx.entered_tx.lock().unwrap().take() {
                let _ = tx.send(());
            }
            if let Some(rx) = ctx.release_rx.lock().unwrap().take() {
                let _ = rx.recv();
            }
            ctx.finished.store(true, Ordering::Release);
        }
        extern "system" fn noop_task(_context: *mut c_void, _canceled: bool) {}

        // Mode::Immediate finishes `task.run` (dropping task's WorkGuard) before
        // `deliver` invokes monitors.
        let mut q: *const Queue = std::ptr::null();
        assert_eq!(XTaskQueueCreate(Mode::Immediate as u32, Mode::Immediate as u32, &mut q), S_OK);
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let ctx = Box::new(MonitorCtx {
            entered_tx: Mutex::new(Some(entered_tx)),
            release_rx: Mutex::new(Some(release_rx)),
            finished: AtomicBool::new(false),
        });
        let mut token = 0u64;
        assert_eq!(
            XTaskQueueRegisterMonitor(q, (&*ctx as *const MonitorCtx).cast_mut().cast(), Some(monitor_cb), &mut token),
            S_OK
        );

        let q_addr = q as usize;
        let submitter = std::thread::spawn(move || {
            assert_eq!(
                XTaskQueueSubmitDelayedCallback(q_addr as *const Queue, WORK, 0, std::ptr::null_mut(), Some(noop_task)),
                S_OK
            );
        });
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        let (term_done_tx, term_done_rx) = std::sync::mpsc::channel();
        let terminator = std::thread::spawn(move || {
            assert_eq!(XTaskQueueTerminate(q_addr as *const Queue, true, std::ptr::null_mut(), None), S_OK);
            let _ = term_done_tx.send(());
        });

        assert!(
            term_done_rx.recv_timeout(Duration::from_millis(50)).is_err(),
            "XTaskQueueTerminate(wait=true) returned while monitor callback was still running"
        );
        release_tx.send(()).unwrap();
        term_done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(ctx.finished.load(Ordering::Acquire));

        terminator.join().unwrap();
        submitter.join().unwrap();
        XTaskQueueUnregisterMonitor(q, token);
        XTaskQueueCloseHandle(q);
    }
}
