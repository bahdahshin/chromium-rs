// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/multi_threaded_proxy_resolver.{h,cc}`.
//!
//! The factory runs synchronous resolvers on worker threads. The worker threads
//! run a [`SyncProxyResolver`], which returns its result at once. The results,
//! the callbacks and the net log stay on the thread of the [`TaskQueue`] that the
//! factory was given, and the workers reply to it with a [`RemotePoster`].
//!
//! The ProxyResolver trait of `net-proxy-resolution-s1` cannot be used for this
//! class: its `get_proxy_for_url` writes the result into a `&mut ProxyInfo` that
//! only lives for the call, and its net log is a `ProxyListNetLog`, which cannot
//! write the thread events. So the class has inherent methods, with a callback
//! that the C++ `CompletionOnceCallback` stands for, and the caller's
//! `ProxyInfo` in an `Rc<RefCell<_>>`.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use chromium_base::task::{RemotePoster, TaskQueue};
use net_base_s2::net_error_list::{ERR_IO_PENDING, ERR_PAC_SCRIPT_FAILED, ERR_UNEXPECTED, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::load_states::LoadState;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_proxy_resolution_s1::pac_file_data::PacFileData;
use net_proxy_resolution_s1::proxy_info::ProxyInfo;
use net_proxy_resolution_s1::proxy_resolver::ProxyResolverRequest;
use url_s2::gurl::GURL;

use crate::proxy_resolver_factory::{ProxyResolverFactoryBase, ProxyResolverFactoryRequest};

/// A synchronous resolver, which runs on one worker thread. It is created on
/// that thread and kept there, and so it must be `Send`.
pub trait SyncProxyResolver: Send {
    /// `GetProxyForURL` of a synchronous resolver. It writes the proxies into
    /// `results`, and returns the result code. It never returns
    /// `ERR_IO_PENDING`. Its net log events are written to `net_log`, which the
    /// job replays on the origin thread.
    fn get_proxy_for_url(
        &mut self,
        url: &GURL,
        network_anonymization_key: &NetworkAnonymizationKey,
        results: &mut ProxyInfo,
        net_log: &mut WorkerNetLog,
    ) -> i32;
}

/// The factory of synchronous resolvers. It is called from several worker
/// threads at once, so it is `Sync`.
pub trait SyncProxyResolverFactory: Send + Sync {
    /// `CreateProxyResolver` of a synchronous factory. If the result is OK,
    /// `resolver` holds the resolver.
    fn create_proxy_resolver(
        &self,
        pac_script: &Arc<PacFileData>,
        resolver: &mut Option<Box<dyn SyncProxyResolver>>,
    ) -> i32;
}

/// The net log events that a synchronous resolver writes on its worker thread.
/// They are recorded there and replayed on the origin thread when the job
/// completes, in the order they were written.
#[derive(Debug, Default)]
pub struct WorkerNetLog {
    events: Vec<WorkerNetLogEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkerNetLogEvent {
    Begin(NetLogEventType),
    End(NetLogEventType),
    Add(NetLogEventType),
}

impl WorkerNetLog {
    /// `BeginEvent(type)`.
    pub fn begin_event(&mut self, event_type: NetLogEventType) {
        self.events.push(WorkerNetLogEvent::Begin(event_type));
    }

    /// `EndEvent(type)`.
    pub fn end_event(&mut self, event_type: NetLogEventType) {
        self.events.push(WorkerNetLogEvent::End(event_type));
    }

    /// `AddEvent(type)`.
    pub fn add_event(&mut self, event_type: NetLogEventType) {
        self.events.push(WorkerNetLogEvent::Add(event_type));
    }

    /// Writes the recorded events to `net_log`, in order.
    fn replay(&self, net_log: &NetLogWithSource<'static>) {
        for event in &self.events {
            match *event {
                WorkerNetLogEvent::Begin(event_type) => net_log.begin_event(event_type),
                WorkerNetLogEvent::End(event_type) => net_log.end_event(event_type),
                WorkerNetLogEvent::Add(event_type) => net_log.add_event(event_type),
            }
        }
    }
}

/// What a worker thread sends back to the origin thread.
enum WorkerReply {
    /// The result of `CreateProxyResolver`. The resolver is set on the executor
    /// whatever the result, as in C++.
    Created {
        resolver: Option<Box<dyn SyncProxyResolver>>,
    },
    /// The result of `GetProxyForURL`, with its proxies. Its net log events are
    /// in the log slot of the job.
    Queried { rv: i32, results: ProxyInfo },
}

/// The net log events that a worker writes for one job. The worker writes them
/// into the slot while it runs; the origin thread takes them out when the job
/// completes, or when the executor is destroyed after the worker has finished.
type LogSlot = Arc<Mutex<WorkerNetLog>>;

/// Runs on the origin thread when the reply of a job arrives.
type ReplyHandler = Box<dyn FnOnce(WorkerReply)>;

/// A task of a worker thread.
type WorkerTask = Box<dyn FnOnce() + Send>;

/// Called on the origin thread when an executor is ready for a new job.
type ReadyCallback = Rc<dyn Fn(&Rc<Executor>)>;

static NEXT_REPLY_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// The handlers of the jobs that wait for a reply on this thread. A worker
    /// task cannot hold the handler, because the handler is not `Send`; it
    /// refers to the handler by its id instead. Removing an entry cancels the
    /// reply.
    static REPLY_HANDLERS: RefCell<HashMap<u64, ReplyHandler>> = RefCell::new(HashMap::new());
}

fn register_reply(handler: ReplyHandler) -> u64 {
    let id = NEXT_REPLY_ID.fetch_add(1, Ordering::Relaxed);
    let replaced = REPLY_HANDLERS.with(|handlers| handlers.borrow_mut().insert(id, handler));
    drop(replaced);
    id
}

fn unregister_reply(id: u64) {
    let handler = REPLY_HANDLERS.with(|handlers| handlers.borrow_mut().remove(&id));
    drop(handler);
}

fn deliver_reply(id: u64, reply: WorkerReply) {
    let handler = REPLY_HANDLERS.with(|handlers| handlers.borrow_mut().remove(&id));
    if let Some(handler) = handler {
        handler(reply);
    }
}

/// The origin-side state that a job and its executor share.
#[derive(Default)]
struct JobBase {
    /// `Job::Cancel()`.
    cancelled: Cell<bool>,
    /// The executor that runs the job. Empty before the job starts, and after
    /// the executor is destroyed.
    executor: RefCell<Weak<Executor>>,
}

/// The slot where the resolver of an executor is kept. The worker thread reads
/// it, and the origin thread sets it.
type ResolverSlot = Arc<Mutex<Option<Box<dyn SyncProxyResolver>>>>;

/// The job that an executor runs. It is set while the job waits for its reply.
struct Outstanding {
    job: Rc<JobBase>,
    reply_id: u64,
    /// Puts the worker's net log events of the job into the net log, for a job
    /// that is cancelled by `destroy` after its worker has finished. `None` for
    /// a job that writes no events.
    salvage: Option<Box<dyn FnOnce()>>,
}

#[derive(Default)]
struct ExecutorState {
    sender: Option<Sender<WorkerTask>>,
    thread: Option<JoinHandle<()>>,
    outstanding: Option<Outstanding>,
    on_ready: Option<ReadyCallback>,
}

/// An "executor" is a job runner for PAC requests: a worker thread and the
/// synchronous resolver that it runs.
struct Executor {
    thread_number: i32,
    resolver: ResolverSlot,
    state: RefCell<ExecutorState>,
}

impl Executor {
    /// `Executor(coordinator, thread_number)`. It starts the worker thread, and
    /// calls `on_ready` when a job of the executor completes.
    ///
    /// # Panics
    ///
    /// If the operating system does not start the thread. The C++ code CHECKs
    /// this.
    fn new(thread_number: i32, on_ready: ReadyCallback) -> Rc<Executor> {
        let (sender, receiver) = mpsc::channel::<WorkerTask>();
        let thread = std::thread::Builder::new()
            .name(format!("PAC thread #{thread_number}"))
            .spawn(move || {
                for task in receiver {
                    task();
                }
            });
        let thread = match thread {
            Ok(thread) => thread,
            Err(error) => panic!("cannot start the PAC thread: {error}"),
        };
        Rc::new(Executor {
            thread_number,
            resolver: Arc::new(Mutex::new(None)),
            state: RefCell::new(ExecutorState {
                sender: Some(sender),
                thread: Some(thread),
                outstanding: None,
                on_ready: Some(on_ready),
            }),
        })
    }

    fn thread_number(&self) -> i32 {
        self.thread_number
    }

    /// `outstanding_job() == nullptr`.
    fn is_idle(&self) -> bool {
        self.state.borrow().outstanding.is_none()
    }

    /// `resolver() != nullptr`.
    fn has_resolver(&self) -> bool {
        self.resolver
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// `set_resolver`.
    fn set_resolver(&self, resolver: Option<Box<dyn SyncProxyResolver>>) {
        let replaced = {
            let mut slot = self.resolver.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *slot, resolver)
        };
        drop(replaced);
    }

    /// `set_coordinator`: the callback that a completed job calls.
    fn set_on_ready(&self, on_ready: ReadyCallback) {
        self.state.borrow_mut().on_ready = Some(on_ready);
    }

    /// Sends a job to the worker thread. `make_task` builds the task, given the
    /// poster that replies to the origin thread, the id of the reply, and the
    /// resolver slot. The caller has already set the executor of the job.
    fn submit(
        &self,
        job: Rc<JobBase>,
        reply_handler: ReplyHandler,
        salvage: Option<Box<dyn FnOnce()>>,
        make_task: impl FnOnce(RemotePoster, u64, ResolverSlot) -> WorkerTask,
        poster: RemotePoster,
    ) {
        let reply_id = register_reply(reply_handler);
        let task = make_task(poster, reply_id, self.resolver.clone());
        let mut state = self.state.borrow_mut();
        debug_assert!(state.outstanding.is_none());
        state.outstanding = Some(Outstanding {
            job,
            reply_id,
            salvage,
        });
        if let Some(sender) = &state.sender {
            // The worker is gone only if its thread panicked.
            let _ = sender.send(task);
        }
    }

    /// `OnJobCompleted`: the executor is free, and its callback runs.
    fn on_job_completed(self: &Rc<Self>) {
        let on_ready = {
            let mut state = self.state.borrow_mut();
            state.outstanding = None;
            state.on_ready.clone()
        };
        if let Some(on_ready) = on_ready {
            on_ready(self);
        }
    }

    /// `Destroy`. Waits for the worker thread to finish, cancels the outstanding
    /// job, and frees the resolver. Later replies are dropped.
    fn destroy(&self) {
        let (sender, thread, outstanding) = {
            let mut state = self.state.borrow_mut();
            state.on_ready = None;
            (
                state.sender.take(),
                state.thread.take(),
                state.outstanding.take(),
            )
        };
        drop(sender);
        if let Some(thread) = thread {
            // A worker that panicked has nothing left to wait for.
            let _ = thread.join();
        }
        if let Some(outstanding) = outstanding {
            unregister_reply(outstanding.reply_id);
            // The worker has finished, so its events are all written. The C++
            // worker writes them into the net log directly, so they are kept.
            if let Some(salvage) = outstanding.salvage {
                salvage();
            }
            outstanding.job.cancelled.set(true);
            outstanding.job.executor.replace(Weak::new());
        }
        let resolver = {
            let mut slot = self.resolver.lock().unwrap_or_else(PoisonError::into_inner);
            slot.take()
        };
        drop(resolver);
    }
}

impl Drop for Executor {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// A `GetProxyForURL` job. The job is queued until an executor is free.
struct QueryJob {
    base: Rc<JobBase>,
    url: GURL,
    network_anonymization_key: NetworkAnonymizationKey,
    /// The caller's results. They are written only when the job completes
    /// with OK and is not cancelled.
    results: Rc<RefCell<ProxyInfo>>,
    callback: RefCell<Option<CompletionOnceCallback>>,
    net_log: NetLogWithSource<'static>,
    was_waiting_for_thread: Cell<bool>,
}

impl QueryJob {
    /// `WaitingForThread()`: the job is queued because no executor is ready.
    fn waiting_for_thread(&self) {
        self.was_waiting_for_thread.set(true);
        self.net_log
            .begin_event(NetLogEventType::WaitingForProxyResolverThread);
    }
}

/// `CreateResolverJob`: runs `CreateProxyResolver` on the worker thread.
fn start_create_job(
    executor: &Rc<Executor>,
    base: Rc<JobBase>,
    poster: RemotePoster,
    factory: Arc<dyn SyncProxyResolverFactory>,
    script: Arc<PacFileData>,
) {
    base.executor.replace(Rc::downgrade(executor));
    let reply_handler = create_reply_handler(base.clone(), Rc::downgrade(executor));
    executor.submit(
        base,
        reply_handler,
        None,
        move |poster, id, _slot| {
            Box::new(move || {
                let mut resolver = None;
                // The result code is not used: as in C++, the resolver is set
                // whatever it is.
                let _ = factory.create_proxy_resolver(&script, &mut resolver);
                let _ = poster.post(move || deliver_reply(id, WorkerReply::Created { resolver }));
            })
        },
        poster,
    );
}

/// `CreateResolverJob::RequestComplete`.
fn create_reply_handler(base: Rc<JobBase>, executor: Weak<Executor>) -> ReplyHandler {
    Box::new(move |reply| {
        let WorkerReply::Created { resolver } = reply else {
            return;
        };
        let Some(executor) = executor.upgrade() else {
            return;
        };
        if !base.cancelled.get() {
            executor.set_resolver(resolver);
        }
        executor.on_job_completed();
    })
}

/// `GetProxyForURLJob::Run` and `QueryComplete`: starts a query on `executor`.
fn start_query_job(executor: &Rc<Executor>, poster: RemotePoster, job: Rc<QueryJob>) {
    job.base.executor.replace(Rc::downgrade(executor));
    // FinishedWaitingForThread(), then the job is posted.
    if job.was_waiting_for_thread.get() {
        job.net_log
            .end_event(NetLogEventType::WaitingForProxyResolverThread);
    }
    job.net_log.add_event_with_int_params(
        NetLogEventType::SubmittedToResolverThread,
        "thread_number",
        executor.thread_number(),
    );
    let url = job.url.clone();
    let network_anonymization_key = job.network_anonymization_key.clone();
    let log_slot: LogSlot = Arc::new(Mutex::new(WorkerNetLog::default()));
    let reply_handler = query_reply_handler(job.clone(), Rc::downgrade(executor), log_slot.clone());
    let salvage: Box<dyn FnOnce()> = {
        let job = job.clone();
        let log_slot = log_slot.clone();
        Box::new(move || take_worker_log(&log_slot).replay(&job.net_log))
    };
    executor.submit(
        job.base.clone(),
        reply_handler,
        Some(salvage),
        move |poster, id, slot| {
            Box::new(move || {
                let mut results = ProxyInfo::new();
                let rv = {
                    let mut resolver = slot.lock().unwrap_or_else(PoisonError::into_inner);
                    let mut log = log_slot.lock().unwrap_or_else(PoisonError::into_inner);
                    match resolver.as_mut() {
                        Some(resolver) => resolver.get_proxy_for_url(
                            &url,
                            &network_anonymization_key,
                            &mut results,
                            &mut log,
                        ),
                        None => ERR_UNEXPECTED,
                    }
                };
                let _ =
                    poster.post(move || deliver_reply(id, WorkerReply::Queried { rv, results }));
            })
        },
        poster,
    );
}

/// Takes the worker's net log events out of their slot.
fn take_worker_log(slot: &LogSlot) -> WorkerNetLog {
    let mut log = slot.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut *log)
}

/// `GetProxyForURLJob::QueryComplete`. The net log events of the worker are
/// written first, as the C++ worker writes them before it posts the reply. The
/// callback runs before the executor is freed, as in C++.
fn query_reply_handler(
    job: Rc<QueryJob>,
    executor: Weak<Executor>,
    log_slot: LogSlot,
) -> ReplyHandler {
    Box::new(move |reply| {
        let WorkerReply::Queried { rv, results } = reply else {
            return;
        };
        take_worker_log(&log_slot).replay(&job.net_log);
        if !job.base.cancelled.get() {
            if rv >= OK {
                job.results.borrow_mut().use_info(&results);
            }
            let callback = job.callback.borrow_mut().take();
            if let Some(callback) = callback {
                callback(rv);
            }
        }
        if let Some(executor) = executor.upgrade() {
            executor.on_job_completed();
        }
    })
}

/// `MultiThreadedProxyResolver::RequestImpl`. Dropping it cancels the job.
struct RequestImpl {
    job: Rc<QueryJob>,
}

impl ProxyResolverRequest for RequestImpl {
    fn get_load_state(&mut self) -> LoadState {
        LoadState::ResolvingProxyForUrl
    }
}

impl Drop for RequestImpl {
    fn drop(&mut self) {
        self.job.base.cancelled.set(true);
    }
}

/// The state that one `MultiThreadedProxyResolver` and its executors share.
struct PoolState {
    queue: TaskQueue,
    resolver_factory: Arc<dyn SyncProxyResolverFactory>,
    max_num_threads: usize,
    script_data: Arc<PacFileData>,
    /// FIFO queue of jobs waiting to be started.
    pending_jobs: VecDeque<Rc<QueryJob>>,
    executors: Vec<Rc<Executor>>,
}

type Pool = Rc<RefCell<PoolState>>;

/// `MultiThreadedProxyResolver::OnExecutorReady`: starts the next pending job
/// on `executor`, if any.
fn pool_executor_ready(pool: &Pool, executor: &Rc<Executor>) {
    loop {
        let (job, poster) = {
            let mut state = pool.borrow_mut();
            (state.pending_jobs.pop_front(), state.queue.remote_poster())
        };
        let Some(job) = job else {
            return;
        };
        if !job.base.cancelled.get() {
            start_query_job(executor, poster, job);
            return;
        }
    }
}

/// The callback of an executor that belongs to `pool`. Once the pool is
/// gone, nothing is started.
fn pool_ready_callback(pool: Weak<RefCell<PoolState>>) -> ReadyCallback {
    Rc::new(move |executor: &Rc<Executor>| {
        if let Some(pool) = pool.upgrade() {
            pool_executor_ready(&pool, executor);
        }
    })
}

/// `MultiThreadedProxyResolver::AddNewExecutor`.
fn add_new_executor(pool: &Pool) {
    let (thread_number, poster, factory, script) = {
        let state = pool.borrow();
        debug_assert!(state.executors.len() < state.max_num_threads);
        (
            i32::try_from(state.executors.len()).unwrap_or(i32::MAX),
            state.queue.remote_poster(),
            state.resolver_factory.clone(),
            state.script_data.clone(),
        )
    };
    let executor = Executor::new(thread_number, pool_ready_callback(Rc::downgrade(pool)));
    start_create_job(
        &executor,
        Rc::new(JobBase::default()),
        poster,
        factory,
        script,
    );
    pool.borrow_mut().executors.push(executor);
}

/// `MultiThreadedProxyResolver`: a proxy resolver that runs synchronous
/// resolvers on up to `max_num_threads` worker threads.
pub struct MultiThreadedProxyResolver {
    pool: Pool,
}

impl MultiThreadedProxyResolver {
    /// `MultiThreadedProxyResolver(resolver_factory, max_num_threads,
    /// script_data, executor)`. The executor already has its resolver.
    fn new(
        resolver_factory: Arc<dyn SyncProxyResolverFactory>,
        max_num_threads: usize,
        script_data: Arc<PacFileData>,
        executor: Rc<Executor>,
        queue: TaskQueue,
    ) -> MultiThreadedProxyResolver {
        let pool: Pool = Rc::new(RefCell::new(PoolState {
            queue,
            resolver_factory,
            max_num_threads,
            script_data,
            pending_jobs: VecDeque::new(),
            executors: Vec::new(),
        }));
        executor.set_on_ready(pool_ready_callback(Rc::downgrade(&pool)));
        pool.borrow_mut().executors.push(executor);
        MultiThreadedProxyResolver { pool }
    }

    /// `GetProxyForURL`. It returns `ERR_IO_PENDING`, and `callback` runs with
    /// the result on the origin thread. If the result is OK, `results` holds the
    /// proxies when `callback` runs. `request`, if given, receives the request,
    /// and dropping the request cancels it. The net log must live for the whole
    /// process, as [`NetLog::get`](net_log_s1::net_log::NetLog::get) does.
    pub fn get_proxy_for_url(
        &mut self,
        url: &GURL,
        network_anonymization_key: &NetworkAnonymizationKey,
        results: Rc<RefCell<ProxyInfo>>,
        callback: CompletionOnceCallback,
        request: Option<&mut Option<Box<dyn ProxyResolverRequest>>>,
        net_log: NetLogWithSource<'static>,
    ) -> i32 {
        let job = Rc::new(QueryJob {
            base: Rc::new(JobBase::default()),
            url: url.clone(),
            network_anonymization_key: network_anonymization_key.clone(),
            results,
            callback: RefCell::new(Some(callback)),
            net_log,
            was_waiting_for_thread: Cell::new(false),
        });
        // Completion is notified through `callback`, unless the caller cancels
        // the request.
        if let Some(request) = request {
            *request = Some(Box::new(RequestImpl { job: job.clone() }));
        }

        // If there is an executor that is ready to run this request, submit it.
        let (idle, poster) = {
            let state = self.pool.borrow();
            (
                state
                    .executors
                    .iter()
                    .find(|executor| executor.is_idle())
                    .cloned(),
                state.queue.remote_poster(),
            )
        };
        if let Some(executor) = idle {
            debug_assert!(self.pool.borrow().pending_jobs.is_empty());
            start_query_job(&executor, poster, job);
            return ERR_IO_PENDING;
        }

        // Otherwise queue the request. It starts when an executor is ready.
        job.waiting_for_thread();
        self.pool.borrow_mut().pending_jobs.push_back(job);

        // If the thread limit is not reached, start a new thread to drain the
        // queue more quickly.
        let can_add = {
            let state = self.pool.borrow();
            state.executors.len() < state.max_num_threads
        };
        if can_add {
            add_new_executor(&self.pool);
        }
        ERR_IO_PENDING
    }
}

impl Drop for MultiThreadedProxyResolver {
    /// Cancels the pending requests and destroys the executors. The callbacks of
    /// the pending requests never run.
    fn drop(&mut self) {
        let (pending, executors) = {
            let mut state = self.pool.borrow_mut();
            (
                std::mem::take(&mut state.pending_jobs),
                std::mem::take(&mut state.executors),
            )
        };
        drop(pending);
        for executor in executors {
            executor.destroy();
        }
    }
}

/// The job of `MultiThreadedProxyResolverFactory::CreateProxyResolver`. It
/// creates the first executor, and then the resolver.
/// The factory's list of the jobs that are not finished.
type JobRegistry = Rc<RefCell<Vec<Weak<RefCell<FactoryJob>>>>>;

struct FactoryJob {
    /// The factory's list of jobs. Empty once the job has finished, or the
    /// factory is destroyed.
    registry: Option<JobRegistry>,
    /// Where the resolver is put when it is created.
    resolver_out: Option<Rc<RefCell<Option<MultiThreadedProxyResolver>>>>,
    resolver_factory: Arc<dyn SyncProxyResolverFactory>,
    queue: TaskQueue,
    max_num_threads: usize,
    script_data: Arc<PacFileData>,
    executor: Option<Rc<Executor>>,
    callback: Option<CompletionOnceCallback>,
}

impl FactoryJob {
    /// `MultiThreadedProxyResolverFactory::Job::FactoryDestroyed`.
    fn factory_destroyed(&mut self) {
        if let Some(executor) = self.executor.take() {
            executor.destroy();
        }
        self.registry = None;
        self.resolver_out = None;
    }
}

/// The request of a `CreateProxyResolver` call that has not finished. Dropping
/// it cancels the call.
struct FactoryRequest {
    job: Rc<RefCell<FactoryJob>>,
}

impl ProxyResolverFactoryRequest for FactoryRequest {}

impl Drop for FactoryRequest {
    /// `~Job()`: the request owns the job. If the factory has not finished the
    /// job, the job destroys its executor and leaves the factory's list.
    fn drop(&mut self) {
        let (registry, executor) = {
            let mut job = self.job.borrow_mut();
            (job.registry.take(), job.executor.take())
        };
        if let Some(registry) = registry {
            if let Some(executor) = executor {
                executor.destroy();
            }
            // The job's own handle still counts as alive here, so the entry is
            // found by its address.
            let this = Rc::downgrade(&self.job);
            registry
                .borrow_mut()
                .retain(|other| other.strong_count() > 0 && !Weak::ptr_eq(other, &this));
        }
    }
}

/// `Job::OnExecutorReady` of the factory: the first executor has created its
/// resolver, or has failed.
fn factory_job_executor_ready(job: &Rc<RefCell<FactoryJob>>, executor: &Rc<Executor>) {
    let (registry, resolver_out, callback, resolver_factory, script_data, queue, max_num_threads) = {
        let mut state = job.borrow_mut();
        (
            state.registry.take(),
            state.resolver_out.take(),
            state.callback.take(),
            state.resolver_factory.clone(),
            state.script_data.clone(),
            state.queue.clone(),
            state.max_num_threads,
        )
    };
    let error = if executor.has_resolver() {
        let resolver = MultiThreadedProxyResolver::new(
            resolver_factory,
            max_num_threads,
            script_data,
            executor.clone(),
            queue,
        );
        if let Some(resolver_out) = resolver_out {
            *resolver_out.borrow_mut() = Some(resolver);
        }
        OK
    } else {
        executor.destroy();
        ERR_PAC_SCRIPT_FAILED
    };
    if let Some(registry) = registry {
        let this = Rc::downgrade(job);
        registry
            .borrow_mut()
            .retain(|other| other.strong_count() > 0 && !Weak::ptr_eq(other, &this));
    }
    if let Some(callback) = callback {
        callback(error);
    }
}

/// The callback of the first executor of a factory job.
fn factory_job_ready_callback(job: Weak<RefCell<FactoryJob>>) -> ReadyCallback {
    Rc::new(move |executor: &Rc<Executor>| {
        if let Some(job) = job.upgrade() {
            factory_job_executor_ready(&job, executor);
        }
    })
}

/// `MultiThreadedProxyResolverFactory`: creates `MultiThreadedProxyResolver`s.
/// The C++ class has a pure virtual `CreateProxyResolverFactory`, which a
/// subclass overrides. Here the constructor takes that function, and calls it
/// once for each `CreateProxyResolver`.
///
/// This class does not implement the `ProxyResolverFactory` trait of
/// `net-proxy-resolution-s2`: that trait writes the resolver into a `&mut
/// Option` that only lives for the call, and this class writes it later.
pub struct MultiThreadedProxyResolverFactory {
    base: ProxyResolverFactoryBase,
    max_num_threads: usize,
    queue: TaskQueue,
    create_resolver_factory: Box<dyn FnMut() -> Box<dyn SyncProxyResolverFactory>>,
    jobs: Rc<RefCell<Vec<Weak<RefCell<FactoryJob>>>>>,
}

impl MultiThreadedProxyResolverFactory {
    /// `MultiThreadedProxyResolverFactory(max_num_threads,
    /// factory_expects_bytes)`. The origin thread is the thread of `queue`.
    /// `create_resolver_factory` is the C++ `CreateProxyResolverFactory`.
    pub fn new(
        max_num_threads: usize,
        factory_expects_bytes: bool,
        queue: TaskQueue,
        create_resolver_factory: Box<dyn FnMut() -> Box<dyn SyncProxyResolverFactory>>,
    ) -> MultiThreadedProxyResolverFactory {
        debug_assert!(max_num_threads >= 1);
        MultiThreadedProxyResolverFactory {
            base: ProxyResolverFactoryBase::new(factory_expects_bytes),
            max_num_threads,
            queue,
            create_resolver_factory,
            jobs: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// `expects_pac_bytes()`.
    pub fn expects_pac_bytes(&self) -> bool {
        self.base.expects_pac_bytes()
    }

    /// `CreateProxyResolver`. The C++ result is `ERR_IO_PENDING`, and this
    /// method returns the request in its place: the resolver is written to
    /// `resolver` and `callback` runs with the result on the origin thread. The
    /// returned request cancels the call when it is dropped.
    pub fn create_proxy_resolver(
        &mut self,
        pac_script: &Arc<PacFileData>,
        resolver: Rc<RefCell<Option<MultiThreadedProxyResolver>>>,
        callback: CompletionOnceCallback,
    ) -> Box<dyn ProxyResolverFactoryRequest> {
        let resolver_factory: Arc<dyn SyncProxyResolverFactory> =
            Arc::from((self.create_resolver_factory)());
        let poster = self.queue.remote_poster();
        let registry = self.jobs.clone();
        let queue = self.queue.clone();
        let max_num_threads = self.max_num_threads;
        let script = pac_script.clone();
        let job = Rc::new_cyclic(|weak: &Weak<RefCell<FactoryJob>>| {
            let executor = Executor::new(0, factory_job_ready_callback(weak.clone()));
            start_create_job(
                &executor,
                Rc::new(JobBase::default()),
                poster,
                resolver_factory.clone(),
                script.clone(),
            );
            RefCell::new(FactoryJob {
                registry: Some(registry.clone()),
                resolver_out: Some(resolver),
                resolver_factory,
                queue,
                max_num_threads,
                script_data: script,
                executor: Some(executor),
                callback: Some(callback),
            })
        });
        self.jobs.borrow_mut().push(Rc::downgrade(&job));
        Box::new(FactoryRequest { job })
    }
}

impl Drop for MultiThreadedProxyResolverFactory {
    /// `~MultiThreadedProxyResolverFactory`: the jobs that are left stop
    /// waiting for the factory, and their executors are destroyed.
    fn drop(&mut self) {
        let jobs = std::mem::take(&mut *self.jobs.borrow_mut());
        for job in jobs {
            if let Some(job) = job.upgrade() {
                job.borrow_mut().factory_destroyed();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefMut;
    use std::sync::{Condvar, MutexGuard};
    use std::thread::ThreadId;
    use std::time::{Duration, Instant};

    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s1::schemeful_site::SchemefulSite;
    use net_base_s2::host_port_pair::HostPortPair;
    use net_base_s2::net_error_list::ERR_PAC_SCRIPT_FAILED as PAC_FAILED;
    use net_base_s2::proxy_chain::ProxyChain;
    use net_base_s2::proxy_server::Scheme;
    use net_log_s1::net_log::{NetLog, SharedObserver, ThreadSafeObserver};
    use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
    use net_log_s1::net_log_entry::NetLogEntry;
    use net_log_s1::net_log_event_type::NetLogEventPhase;
    use net_log_s1::net_log_source::NetLogSource;
    use net_log_s1::net_log_source_type::NetLogSourceType;
    use url_parse_s1::{gurl, Url};

    use super::*;

    /// The blocking state of a resolver, as the C++ `BlockableProxyResolver::State`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    enum BlockState {
        #[default]
        None,
        Blocked,
        WillBlock,
    }

    #[derive(Default)]
    struct ResolverState {
        block: BlockState,
        request_count: i32,
        resolve_latency: Duration,
        last_query_url: GURL,
        last_network_anonymization_key: NetworkAnonymizationKey,
        /// The thread that first used the resolver. It must always be the same.
        worker_thread: Option<ThreadId>,
    }

    /// The state that a test and the worker thread of one resolver share.
    #[derive(Default)]
    struct ResolverShared {
        state: Mutex<ResolverState>,
        condition: Condvar,
    }

    impl ResolverShared {
        fn lock(&self) -> MutexGuard<'_, ResolverState> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// `Block()`: the next call into `GetProxyForURL` blocks.
        fn block(&self) {
            let mut state = self.lock();
            assert_eq!(state.block, BlockState::None);
            state.block = BlockState::WillBlock;
            self.condition.notify_all();
        }

        /// `Unblock()`: the resolver must be blocked.
        fn unblock(&self) {
            let mut state = self.lock();
            assert_eq!(state.block, BlockState::Blocked);
            state.block = BlockState::None;
            self.condition.notify_all();
        }

        /// `WaitUntilBlocked()`.
        fn wait_until_blocked(&self) {
            let mut state = self.lock();
            while state.block != BlockState::Blocked {
                state = self
                    .condition
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }

        fn set_resolve_latency(&self, latency: Duration) {
            self.lock().resolve_latency = latency;
        }

        fn request_count(&self) -> i32 {
            self.lock().request_count
        }

        fn last_query_url(&self) -> GURL {
            self.lock().last_query_url.clone()
        }

        fn last_network_anonymization_key(&self) -> NetworkAnonymizationKey {
            self.lock().last_network_anonymization_key.clone()
        }
    }

    /// The `MockProxyResolver` of the tests, which is also the blockable one.
    /// Each query returns a single proxy with the host of the URL, and the
    /// return value is the number of the query on this resolver.
    struct BlockableProxyResolver {
        shared: Arc<ResolverShared>,
    }

    impl Drop for BlockableProxyResolver {
        /// The resolver must not be destroyed while it is blocked.
        fn drop(&mut self) {
            let state = self.shared.lock();
            assert_ne!(state.block, BlockState::Blocked);
        }
    }

    impl SyncProxyResolver for BlockableProxyResolver {
        fn get_proxy_for_url(
            &mut self,
            query_url: &GURL,
            network_anonymization_key: &NetworkAnonymizationKey,
            results: &mut ProxyInfo,
            net_log: &mut WorkerNetLog,
        ) -> i32 {
            // BlockableProxyResolver: blocks if asked to, until unblocked.
            {
                let mut state = self.shared.lock();
                assert_ne!(state.block, BlockState::Blocked);
                if state.block == BlockState::WillBlock {
                    state.block = BlockState::Blocked;
                    self.shared.condition.notify_all();
                    while state.block == BlockState::Blocked {
                        state = self
                            .shared
                            .condition
                            .wait(state)
                            .unwrap_or_else(PoisonError::into_inner);
                    }
                }
            }

            // MockProxyResolver.
            let latency = {
                let mut state = self.shared.lock();
                state.last_query_url = query_url.clone();
                state.last_network_anonymization_key = network_anonymization_key.clone();
                state.resolve_latency
            };
            if !latency.is_zero() {
                std::thread::sleep(latency);
            }
            let current = std::thread::current().id();
            let rv = {
                let mut state = self.shared.lock();
                assert_eq!(*state.worker_thread.get_or_insert(current), current);
                let rv = state.request_count;
                state.request_count += 1;
                rv
            };

            // Writes something into the log. It has no meaning here.
            net_log.begin_event(NetLogEventType::PacJavascriptAlert);
            let host = std::str::from_utf8(query_url.host()).unwrap_or_default();
            results.use_proxy_chain(ProxyChain::from_scheme_and_host(
                Scheme::Http,
                HostPortPair::new(host, 80),
            ));
            // Returns a success code that shows the order of the request.
            rv
        }
    }

    /// `BlockableProxyResolverFactory`: returns new resolvers, and records them.
    #[derive(Default)]
    struct FactoryState {
        resolvers: Vec<Arc<ResolverShared>>,
        script_data: Vec<Arc<PacFileData>>,
    }

    #[derive(Clone, Default)]
    struct BlockableFactory {
        state: Arc<Mutex<FactoryState>>,
    }

    impl BlockableFactory {
        fn lock(&self) -> MutexGuard<'_, FactoryState> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn resolvers(&self) -> Vec<Arc<ResolverShared>> {
            self.lock().resolvers.clone()
        }

        fn script_data(&self) -> Vec<Arc<PacFileData>> {
            self.lock().script_data.clone()
        }
    }

    impl SyncProxyResolverFactory for BlockableFactory {
        fn create_proxy_resolver(
            &self,
            pac_script: &Arc<PacFileData>,
            resolver: &mut Option<Box<dyn SyncProxyResolver>>,
        ) -> i32 {
            let shared = Arc::new(ResolverShared::default());
            *resolver = Some(Box::new(BlockableProxyResolver {
                shared: Arc::clone(&shared),
            }));
            let mut state = self.lock();
            state.resolvers.push(shared);
            state.script_data.push(Arc::clone(pac_script));
            OK
        }
    }

    /// `FailingProxyResolverFactory`.
    struct FailingFactory;

    impl SyncProxyResolverFactory for FailingFactory {
        fn create_proxy_resolver(
            &self,
            _pac_script: &Arc<PacFileData>,
            _resolver: &mut Option<Box<dyn SyncProxyResolver>>,
        ) -> i32 {
            PAC_FAILED
        }
    }

    /// `SingleShotMultiThreadedProxyResolverFactory`: the factory can be taken
    /// once.
    fn single_shot(
        factory: Box<dyn SyncProxyResolverFactory>,
    ) -> Box<dyn FnMut() -> Box<dyn SyncProxyResolverFactory>> {
        let mut once = Some(factory);
        Box::new(move || once.take().expect("the factory is taken once"))
    }

    /// `TestCompletionCallback`.
    #[derive(Default)]
    struct TestCompletion {
        result: Rc<Cell<Option<i32>>>,
    }

    impl TestCompletion {
        fn callback(&self) -> CompletionOnceCallback {
            let result = Rc::clone(&self.result);
            Box::new(move |rv| result.set(Some(rv)))
        }

        fn have_result(&self) -> bool {
            self.result.get().is_some()
        }

        /// Runs the queue until the result is there.
        fn wait_for_result(&self, queue: &TaskQueue) -> i32 {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                if let Some(rv) = self.result.get() {
                    return rv;
                }
                assert!(Instant::now() < deadline, "the callback did not run");
                queue.run_until_remote_task(Duration::from_millis(20));
            }
        }
    }

    /// A callback that must not run.
    fn fail_callback() -> CompletionOnceCallback {
        Box::new(|error| panic!("Unexpected callback with error {error}"))
    }

    /// `RecordingNetLogObserver`: keeps the entries of a NetLog.
    #[derive(Default)]
    struct RecordingObserver {
        entries: Vec<NetLogEntry>,
    }

    impl ThreadSafeObserver for RecordingObserver {
        fn on_add_entry(&mut self, entry: &NetLogEntry) {
            self.entries.push(entry.clone());
        }
    }

    /// A NetLog for one test, with its observer. The NetLog is leaked so that
    /// the requests can refer to it for the whole test.
    fn new_net_log() -> (&'static NetLog, Arc<Mutex<RecordingObserver>>) {
        let log: &'static NetLog = Box::leak(Box::new(NetLog::new()));
        let observer: Arc<Mutex<RecordingObserver>> = Arc::default();
        let shared: SharedObserver = observer.clone();
        log.add_observer(shared, NetLogCaptureMode::Default);
        (log, observer)
    }

    fn entries_of(observer: &Arc<Mutex<RecordingObserver>>) -> Vec<NetLogEntry> {
        observer
            .lock()
            .map(|observer| observer.entries.clone())
            .unwrap_or_default()
    }

    fn entries_for_source(entries: &[NetLogEntry], source: &NetLogSource) -> Vec<NetLogEntry> {
        entries
            .iter()
            .filter(|entry| entry.source == *source)
            .cloned()
            .collect()
    }

    /// Whether the entry at `offset` (negative counts from the end) has this type
    /// and phase. `LogContainsEvent` of `test_net_log_util`.
    fn log_contains_event(
        entries: &[NetLogEntry],
        offset: i32,
        expected: NetLogEventType,
        phase: NetLogEventPhase,
    ) -> bool {
        let index = if offset >= 0 {
            usize::try_from(offset).ok()
        } else {
            entries
                .len()
                .checked_sub(usize::try_from(offset.unsigned_abs()).unwrap_or(usize::MAX))
        };
        index
            .and_then(|index| entries.get(index))
            .is_some_and(|entry| entry.r#type == expected && entry.phase == phase)
    }

    fn log_contains_begin_event(
        entries: &[NetLogEntry],
        offset: i32,
        expected: NetLogEventType,
    ) -> bool {
        log_contains_event(entries, offset, expected, NetLogEventPhase::Begin)
    }

    fn log_contains_end_event(
        entries: &[NetLogEntry],
        offset: i32,
        expected: NetLogEventType,
    ) -> bool {
        log_contains_event(entries, offset, expected, NetLogEventPhase::End)
    }

    fn new_results() -> Rc<RefCell<ProxyInfo>> {
        Rc::new(RefCell::new(ProxyInfo::new()))
    }

    fn debug_string(results: &Rc<RefCell<ProxyInfo>>) -> Option<String> {
        results.borrow().to_debug_string()
    }

    fn new_slot() -> Rc<RefCell<Option<MultiThreadedProxyResolver>>> {
        Rc::new(RefCell::new(None))
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// The test fixture, `MultiThreadedProxyResolverTest`.
    struct Fixture {
        queue: TaskQueue,
        factory: BlockableFactory,
        resolver_factory: Option<MultiThreadedProxyResolverFactory>,
        resolver: Rc<RefCell<Option<MultiThreadedProxyResolver>>>,
        net_log: &'static NetLog,
        observer: Arc<Mutex<RecordingObserver>>,
    }

    impl Fixture {
        fn new() -> Fixture {
            let (net_log, observer) = new_net_log();
            Fixture {
                queue: TaskQueue::default(),
                factory: BlockableFactory::default(),
                resolver_factory: None,
                resolver: new_slot(),
                net_log,
                observer,
            }
        }

        /// `Init(num_threads)`: creates the resolver, and checks that the script
        /// reaches the synchronous factory.
        fn init(&mut self, num_threads: usize) {
            let factory = BlockableFactory::default();
            self.factory = factory.clone();
            self.resolver_factory = Some(MultiThreadedProxyResolverFactory::new(
                num_threads,
                false,
                self.queue.clone(),
                single_shot(Box::new(factory)),
            ));
            let ready = TestCompletion::default();
            let resolver = Rc::clone(&self.resolver);
            let request = self.resolver_factory_mut().create_proxy_resolver(
                &PacFileData::from_utf8("pac script bytes"),
                resolver,
                ready.callback(),
            );
            assert_eq!(ready.wait_for_result(&self.queue), OK);
            drop(request);

            // The script data reaches the synchronous resolver factory.
            assert_eq!(self.factory.script_data().len(), 1);
            assert_eq!(
                self.factory.script_data()[0].utf16(),
                Some(utf16("pac script bytes").as_slice())
            );
        }

        fn resolver_factory_mut(&mut self) -> &mut MultiThreadedProxyResolverFactory {
            self.resolver_factory
                .as_mut()
                .expect("the factory is created by init")
        }

        fn resolver(&self) -> RefMut<'_, MultiThreadedProxyResolver> {
            RefMut::map(self.resolver.borrow_mut(), |resolver| {
                resolver.as_mut().expect("the resolver is created by init")
            })
        }

        fn clear_resolver(&self) {
            let resolver = self.resolver.borrow_mut().take();
            drop(resolver);
        }

        /// A NetLogWithSource of a new source on the test's NetLog.
        fn bound_log(&self) -> NetLogWithSource<'static> {
            NetLogWithSource::make(Some(self.net_log), NetLogSourceType::None)
        }

        fn entries(&self) -> Vec<NetLogEntry> {
            entries_of(&self.observer)
        }
    }

    fn query(
        f: &Fixture,
        url: &str,
        results: &Rc<RefCell<ProxyInfo>>,
        callback: CompletionOnceCallback,
        request: Option<&mut Option<Box<dyn ProxyResolverRequest>>>,
        net_log: NetLogWithSource<'static>,
    ) -> i32 {
        f.resolver().get_proxy_for_url(
            &gurl(url),
            &NetworkAnonymizationKey::new(),
            Rc::clone(results),
            callback,
            request,
            net_log,
        )
    }

    #[test]
    fn single_thread_basic() {
        let mut f = Fixture::new();
        f.init(1);

        // Start request 0.
        let callback0 = TestCompletion::default();
        let results0 = new_results();
        let rv = query(
            &f,
            "http://request0",
            &results0,
            callback0.callback(),
            None,
            f.bound_log(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        // Wait for request 0 to finish.
        assert_eq!(callback0.wait_for_result(&f.queue), 0);
        assert_eq!(
            debug_string(&results0).as_deref(),
            Some("PROXY request0:80")
        );

        // The mock resolver wrote 1 log entry, and the MultiThreadedProxyResolver
        // wrote 1 entry of its own.
        let entries0 = f.entries();
        assert_eq!(entries0.len(), 2);
        assert_eq!(
            entries0[0].r#type,
            NetLogEventType::SubmittedToResolverThread
        );

        // Start 3 more requests (request1 to request3).
        let callback1 = TestCompletion::default();
        let results1 = new_results();
        let rv = query(
            &f,
            "http://request1",
            &results1,
            callback1.callback(),
            None,
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        let callback2 = TestCompletion::default();
        let results2 = new_results();
        let rv = query(
            &f,
            "http://request2",
            &results2,
            callback2.callback(),
            None,
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        let callback3 = TestCompletion::default();
        let results3 = new_results();
        let rv = query(
            &f,
            "http://request3",
            &results3,
            callback3.callback(),
            None,
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        // The requests finish in the order they were started, which their return
        // values show.
        assert_eq!(callback1.wait_for_result(&f.queue), 1);
        assert_eq!(
            debug_string(&results1).as_deref(),
            Some("PROXY request1:80")
        );

        assert_eq!(callback2.wait_for_result(&f.queue), 2);
        assert_eq!(
            debug_string(&results2).as_deref(),
            Some("PROXY request2:80")
        );

        assert_eq!(callback3.wait_for_result(&f.queue), 3);
        assert_eq!(
            debug_string(&results3).as_deref(),
            Some("PROXY request3:80")
        );
    }

    /// The NetLog is updated with the time that the request waited to be
    /// scheduled on a thread.
    #[test]
    fn single_thread_updates_net_log_with_thread_wait() {
        let mut f = Fixture::new();
        f.init(1);

        // Block the resolver, so that no request can complete.
        let shared = f.factory.resolvers()[0].clone();
        shared.block();

        // Start request 0.
        let mut request0: Option<Box<dyn ProxyResolverRequest>> = None;
        let callback0 = TestCompletion::default();
        let results0 = new_results();
        let log0 = f.bound_log();
        let rv = query(
            &f,
            "http://request0",
            &results0,
            callback0.callback(),
            Some(&mut request0),
            log0,
        );
        assert_eq!(rv, ERR_IO_PENDING);

        // Start 2 more requests (request1 and request2).
        let callback1 = TestCompletion::default();
        let results1 = new_results();
        let log1 = f.bound_log();
        let rv = query(
            &f,
            "http://request1",
            &results1,
            callback1.callback(),
            None,
            log1,
        );
        assert_eq!(rv, ERR_IO_PENDING);

        let mut request2: Option<Box<dyn ProxyResolverRequest>> = None;
        let callback2 = TestCompletion::default();
        let results2 = new_results();
        let log2 = f.bound_log();
        let rv = query(
            &f,
            "http://request2",
            &results2,
            callback2.callback(),
            Some(&mut request2),
            log2,
        );
        assert_eq!(rv, ERR_IO_PENDING);

        // Unblock the worker thread so that the requests can run.
        shared.wait_until_blocked();
        shared.unblock();

        // Request 0 has 1 entry from the MultiThreadedProxyResolver, and 1 from
        // the mock resolver.
        assert_eq!(callback0.wait_for_result(&f.queue), 0);
        assert_eq!(
            debug_string(&results0).as_deref(),
            Some("PROXY request0:80")
        );

        let entries = f.entries();
        let entries0 = entries_for_source(&entries, log0.source());
        assert_eq!(entries0.len(), 2);
        assert_eq!(
            entries0[0].r#type,
            NetLogEventType::SubmittedToResolverThread
        );

        // Request 1 waited for the thread.
        assert_eq!(callback1.wait_for_result(&f.queue), 1);
        assert_eq!(
            debug_string(&results1).as_deref(),
            Some("PROXY request1:80")
        );

        let entries = f.entries();
        let entries1 = entries_for_source(&entries, log1.source());
        assert_eq!(entries1.len(), 4);
        assert!(log_contains_begin_event(
            &entries1,
            0,
            NetLogEventType::WaitingForProxyResolverThread
        ));
        assert!(log_contains_end_event(
            &entries1,
            1,
            NetLogEventType::WaitingForProxyResolverThread
        ));

        // Request 2 waited for the thread, too.
        assert_eq!(callback2.wait_for_result(&f.queue), 2);
        assert_eq!(
            debug_string(&results2).as_deref(),
            Some("PROXY request2:80")
        );

        let entries = f.entries();
        let entries2 = entries_for_source(&entries, log2.source());
        assert_eq!(entries2.len(), 4);
        assert!(log_contains_begin_event(
            &entries2,
            0,
            NetLogEventType::WaitingForProxyResolverThread
        ));
        assert!(log_contains_end_event(
            &entries2,
            1,
            NetLogEventType::WaitingForProxyResolverThread
        ));
    }

    /// Cancels a request that is in progress, and then a request that is
    /// pending.
    #[test]
    fn single_thread_cancel_request() {
        let mut f = Fixture::new();
        f.init(1);

        // Block the resolver, so that no request can complete.
        let shared = f.factory.resolvers()[0].clone();
        shared.block();

        // Start request 0.
        let mut request0: Option<Box<dyn ProxyResolverRequest>> = None;
        let callback0 = TestCompletion::default();
        let results0 = new_results();
        let rv = query(
            &f,
            "http://request0",
            &results0,
            callback0.callback(),
            Some(&mut request0),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        // Wait until request 0 reaches the worker thread.
        shared.wait_until_blocked();

        // Start 3 more requests (request1 to request3).
        let callback1 = TestCompletion::default();
        let results1 = new_results();
        let rv = query(
            &f,
            "http://request1",
            &results1,
            callback1.callback(),
            None,
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        let mut request2: Option<Box<dyn ProxyResolverRequest>> = None;
        let callback2 = TestCompletion::default();
        let results2 = new_results();
        let rv = query(
            &f,
            "http://request2",
            &results2,
            callback2.callback(),
            Some(&mut request2),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        let callback3 = TestCompletion::default();
        let results3 = new_results();
        let rv = query(
            &f,
            "http://request3",
            &results3,
            callback3.callback(),
            None,
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        // Cancel request 0 (in progress) and request 2 (pending).
        drop(request0);
        drop(request2);

        // Unblock the worker thread so that the requests can run.
        shared.unblock();

        // Requests 1 and 3 finish.
        assert_eq!(callback1.wait_for_result(&f.queue), 1);
        assert_eq!(
            debug_string(&results1).as_deref(),
            Some("PROXY request1:80")
        );

        // Request 2 was cancelled before it reached the resolver, so the count
        // is 2, not 3.
        assert_eq!(callback3.wait_for_result(&f.queue), 2);
        assert_eq!(
            debug_string(&results3).as_deref(),
            Some("PROXY request3:80")
        );

        // Requests 0 and 2 were cancelled, so their callbacks never ran.
        assert!(!callback0.have_result());
        assert!(!callback2.have_result());
    }

    /// The NetworkAnonymizationKey reaches the resolver.
    #[test]
    fn single_thread_with_network_anonymization_key() {
        let site = SchemefulSite::from_url(
            &Url::default(),
            &RuleList::new(&["com", "org", "test", "net", "co.uk"], &[]),
            &gurl("https://origin.test/"),
        );
        let network_anonymization_key = NetworkAnonymizationKey::create_same_site(site);
        let url = gurl("https://url.test/");

        let mut f = Fixture::new();
        f.init(1);

        // Block the resolver, so that no request can complete.
        let shared = f.factory.resolvers()[0].clone();
        shared.block();

        // Start the request.
        let mut request: Option<Box<dyn ProxyResolverRequest>> = None;
        let callback = TestCompletion::default();
        let results = new_results();
        let rv = f.resolver().get_proxy_for_url(
            &url,
            &network_anonymization_key,
            Rc::clone(&results),
            callback.callback(),
            Some(&mut request),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        // Wait until the request reaches the worker thread.
        shared.wait_until_blocked();

        shared.unblock();
        assert_eq!(callback.wait_for_result(&f.queue), 0);

        assert_eq!(shared.last_query_url(), url);
        assert_eq!(
            shared.last_network_anonymization_key(),
            network_anonymization_key
        );
    }

    /// Deleting the MultiThreadedProxyResolver while requests are outstanding
    /// cancels them.
    #[test]
    fn single_thread_cancel_request_by_deleting() {
        let mut f = Fixture::new();
        f.init(1);

        assert_eq!(f.factory.resolvers().len(), 1);

        // Block the resolver, so that no request can complete.
        let shared = f.factory.resolvers()[0].clone();
        shared.block();

        // Start 3 requests.
        let callback0 = TestCompletion::default();
        let results0 = new_results();
        let rv = query(
            &f,
            "http://request0",
            &results0,
            callback0.callback(),
            None,
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        let callback1 = TestCompletion::default();
        let results1 = new_results();
        let rv = query(
            &f,
            "http://request1",
            &results1,
            callback1.callback(),
            None,
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        let callback2 = TestCompletion::default();
        let results2 = new_results();
        let rv = query(
            &f,
            "http://request2",
            &results2,
            callback2.callback(),
            None,
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        // Wait until request 0 reaches the worker thread.
        shared.wait_until_blocked();

        // The latency makes it likely that the worker is still running when the
        // resolver is deleted below.
        shared.set_resolve_latency(Duration::from_millis(100));

        // Unblock the worker thread, and delete the resolver at once.
        shared.unblock();
        f.clear_resolver();

        // Posted tasks have a chance to run.
        f.queue.run_until_idle();

        // None of the outstanding requests completed.
        assert!(!callback0.have_result());
        assert!(!callback1.have_result());
        assert!(!callback2.have_result());
    }

    /// Deleting the resolver while a query runs keeps the net log events that
    /// the worker wrote. The C++ worker writes them into the NetLog itself.
    #[test]
    fn delete_resolver_during_query_keeps_the_worker_net_log() {
        let mut f = Fixture::new();
        f.init(1);

        let shared = f.factory.resolvers()[0].clone();
        shared.block();

        let callback = TestCompletion::default();
        let results = new_results();
        let log = f.bound_log();
        let rv = query(
            &f,
            "http://request0",
            &results,
            callback.callback(),
            None,
            log,
        );
        assert_eq!(rv, ERR_IO_PENDING);
        shared.wait_until_blocked();

        // The worker writes its event after the unblock, and the deletion
        // joins the worker before it returns.
        shared.unblock();
        f.clear_resolver();

        let entries = entries_for_source(&f.entries(), log.source());
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0].r#type,
            NetLogEventType::SubmittedToResolverThread
        );
        assert!(log_contains_begin_event(
            &entries,
            1,
            NetLogEventType::PacJavascriptAlert
        ));
        assert!(!callback.have_result());
    }

    /// Sets the PAC script once, creates threads lazily, and cancels requests.
    #[test]
    fn three_threads_basic() {
        let mut f = Fixture::new();
        f.init(3);

        // Only one thread has been made so far, so one resolver exists.
        assert_eq!(f.factory.resolvers().len(), 1);

        let callback: [TestCompletion; 8] = std::array::from_fn(|_| TestCompletion::default());
        let results: [Rc<RefCell<ProxyInfo>>; 8] = std::array::from_fn(|_| new_results());
        let mut request: [Option<Box<dyn ProxyResolverRequest>>; 8] = std::array::from_fn(|_| None);

        // Request 0 runs on thread 0, as nothing else is going on.
        let rv = query(
            &f,
            "http://request0",
            &results[0],
            callback[0].callback(),
            Some(&mut request[0]),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);

        // Wait for request 0 to finish.
        assert_eq!(callback[0].wait_for_result(&f.queue), 0);
        assert_eq!(
            debug_string(&results[0]).as_deref(),
            Some("PROXY request0:80")
        );
        assert_eq!(f.factory.resolvers().len(), 1);
        assert_eq!(f.factory.resolvers()[0].request_count(), 1);

        f.queue.run_until_idle();

        // Block the first resolver, so that a request goes to the second thread.
        let resolver0 = f.factory.resolvers()[0].clone();
        resolver0.block();
        let rv = query(
            &f,
            "http://request1",
            &results[1],
            callback[1].callback(),
            Some(&mut request[1]),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);
        resolver0.wait_until_blocked();

        let rv = query(
            &f,
            "http://request2",
            &results[2],
            callback[2].callback(),
            Some(&mut request[2]),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);
        assert_eq!(callback[2].wait_for_result(&f.queue), 0);
        assert_eq!(f.factory.resolvers().len(), 2);

        // Block the second resolver as well, so that a request goes to the third
        // thread.
        let resolver1 = f.factory.resolvers()[1].clone();
        resolver1.block();
        let rv = query(
            &f,
            "http://request3",
            &results[3],
            callback[3].callback(),
            Some(&mut request[3]),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);
        resolver1.wait_until_blocked();

        let rv = query(
            &f,
            "http://request4",
            &results[4],
            callback[4].callback(),
            Some(&mut request[4]),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);
        assert_eq!(callback[4].wait_for_result(&f.queue), 0);

        // Three threads now, each with its own resolver, all created with the
        // same script.
        assert_eq!(f.factory.resolvers().len(), 3);
        assert_eq!(f.factory.script_data().len(), 3);
        for i in 0..3 {
            assert_eq!(
                f.factory.script_data()[i].utf16(),
                Some(utf16("pac script bytes").as_slice()),
                "i={i}"
            );
        }

        // Start and cancel two requests. The first two threads are still blocked,
        // so the third thread serves both. The first request reaches the resolver,
        // and the second is still queued when it is cancelled. A third request
        // shows that the first one completed.
        let rv = query(
            &f,
            "http://request5",
            &results[5],
            callback[5].callback(),
            Some(&mut request[5]),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);
        let rv = query(
            &f,
            "http://request6",
            &results[6],
            callback[6].callback(),
            Some(&mut request[6]),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);
        let rv = query(
            &f,
            "http://request7",
            &results[7],
            callback[7].callback(),
            Some(&mut request[7]),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);
        drop(request[5].take());
        drop(request[6].take());

        assert_eq!(callback[7].wait_for_result(&f.queue), 2);

        // The cancelled requests never ran their callbacks.
        assert!(!callback[5].have_result());
        assert!(!callback[6].have_result());

        // Unblock the first two threads, and wait for their requests.
        resolver0.unblock();
        resolver1.unblock();
        assert_eq!(callback[1].wait_for_result(&f.queue), 1);
        assert_eq!(callback[3].wait_for_result(&f.queue), 1);

        assert_eq!(f.factory.resolvers()[0].request_count(), 2);
        assert_eq!(f.factory.resolvers()[1].request_count(), 2);
        assert_eq!(f.factory.resolvers()[2].request_count(), 3);
    }

    /// One thread is blocked by its first request. Other requests complete on
    /// the second thread while the first one stays stalled.
    #[test]
    fn one_thread_blocked() {
        let mut f = Fixture::new();
        f.init(2);

        // One thread has been made so far.
        assert_eq!(f.factory.resolvers().len(), 1);
        assert_eq!(
            f.factory.script_data()[0].utf16(),
            Some(utf16("pac script bytes").as_slice())
        );

        let callback: [TestCompletion; 4] = std::array::from_fn(|_| TestCompletion::default());
        let results: [Rc<RefCell<ProxyInfo>>; 4] = std::array::from_fn(|_| new_results());
        let mut request: [Option<Box<dyn ProxyResolverRequest>>; 4] = std::array::from_fn(|_| None);

        // A request blocks the first thread.
        let resolver0 = f.factory.resolvers()[0].clone();
        resolver0.block();
        let rv = query(
            &f,
            "http://request0",
            &results[0],
            callback[0].callback(),
            Some(&mut request[0]),
            NetLogWithSource::default(),
        );
        assert_eq!(rv, ERR_IO_PENDING);
        resolver0.wait_until_blocked();

        // Three more requests are served by the second thread, as the first one
        // is blocked.
        for i in 1..4 {
            let rv = query(
                &f,
                &format!("http://request{i}"),
                &results[i],
                callback[i].callback(),
                Some(&mut request[i]),
                NetLogWithSource::default(),
            );
            assert_eq!(rv, ERR_IO_PENDING);
        }

        // They complete in FIFO order.
        for (i, callback) in callback.iter().enumerate().skip(1).take(3) {
            let expected = i32::try_from(i - 1).unwrap_or(i32::MAX);
            assert_eq!(callback.wait_for_result(&f.queue), expected);
        }

        // Unblock the first thread.
        resolver0.unblock();
        assert_eq!(callback[0].wait_for_result(&f.queue), 0);

        // The first thread saw one request, the second three.
        assert_eq!(f.factory.resolvers().len(), 2);
        assert_eq!(f.factory.resolvers()[0].request_count(), 1);
        assert_eq!(f.factory.resolvers()[1].request_count(), 3);
    }

    /// An error while the synchronous resolver is created fails the create
    /// request with that error.
    #[test]
    fn proxy_resolver_factory_error() {
        let queue = TaskQueue::default();
        let mut resolver_factory = MultiThreadedProxyResolverFactory::new(
            1,
            false,
            queue.clone(),
            single_shot(Box::new(FailingFactory)),
        );
        let resolver = new_slot();
        let ready = TestCompletion::default();
        let request = resolver_factory.create_proxy_resolver(
            &PacFileData::from_utf8("pac script bytes"),
            Rc::clone(&resolver),
            ready.callback(),
        );
        assert_eq!(ready.wait_for_result(&queue), PAC_FAILED);
        assert!(resolver.borrow().is_none());
        drop(request);
    }

    /// Cancelling a create request that is in progress works.
    #[test]
    fn cancel_create() {
        let queue = TaskQueue::default();
        {
            let mut resolver_factory = MultiThreadedProxyResolverFactory::new(
                1,
                false,
                queue.clone(),
                single_shot(Box::new(BlockableFactory::default())),
            );
            let request = resolver_factory.create_proxy_resolver(
                &PacFileData::from_utf8("pac script bytes"),
                new_slot(),
                fail_callback(),
            );
            drop(request);
        }
        // The factory waits for its worker thread. Posted tasks may be pending,
        // and they must run without effect.
        queue.run_until_idle();
    }

    /// Deleting the request during the factory callback works.
    #[test]
    fn delete_request_in_factory_callback() {
        let queue = TaskQueue::default();
        let mut resolver_factory = MultiThreadedProxyResolverFactory::new(
            1,
            false,
            queue.clone(),
            single_shot(Box::new(BlockableFactory::default())),
        );
        let holder: Rc<RefCell<Option<Box<dyn ProxyResolverFactoryRequest>>>> =
            Rc::new(RefCell::new(None));
        let test_callback = TestCompletion::default();
        let callback: CompletionOnceCallback = {
            let inner = test_callback.callback();
            let holder = Rc::clone(&holder);
            Box::new(move |rv| {
                // The callback runs first, then the request is deleted.
                inner(rv);
                let request = holder.borrow_mut().take();
                drop(request);
            })
        };
        let request = resolver_factory.create_proxy_resolver(
            &PacFileData::from_utf8("pac script bytes"),
            new_slot(),
            callback,
        );
        *holder.borrow_mut() = Some(request);
        assert!(holder.borrow().is_some());
        assert_eq!(test_callback.wait_for_result(&queue), OK);
    }

    /// Deleting the factory with a create request in progress works.
    #[test]
    fn destroy_factory_with_requests_in_progress() {
        let queue = TaskQueue::default();
        let request: Box<dyn ProxyResolverFactoryRequest>;
        {
            let mut resolver_factory = MultiThreadedProxyResolverFactory::new(
                1,
                false,
                queue.clone(),
                single_shot(Box::new(BlockableFactory::default())),
            );
            request = resolver_factory.create_proxy_resolver(
                &PacFileData::from_utf8("pac script bytes"),
                new_slot(),
                fail_callback(),
            );
        }
        // The factory waited for its worker thread, and its posted tasks must
        // run without effect.
        queue.run_until_idle();
        drop(request);
    }
}
