// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::PerfettoService` (`services/tracing/perfetto/perfetto_service.{h,cc}`).
//! It wraps the system-wide tracing service, and it is the Mojo interface that
//! connects each process's producer client to its producer host. It also keeps
//! track of the processes that have active services, and it waits for the
//! initial data sources of the processes that exist at startup.
//!
//! The classes that this file uses but that no crate has are traits:
//! - `perfetto::TracingService` is [`TracingService`], and its factory
//!   `TracingService::CreateInstance` is [`TracingServiceFactory`].
//! - `ProducerHost`, the class that the Mojo receiver of each producer owns, is
//!   made by [`ProducerHostFactory`]. Its `InitializationResult` is
//!   [`ProducerInitializationResult`].
//! - `ConsumerHost::TracingSession` is [`TracingSession`].
//! - `mojo::ReportBadMessage` is [`BadMessageReporter`].
//!
//! The per-process Mojo receivers are `ReceiverSet`s. A receiver's process ID
//! (`receivers_.current_context()`) is kept in a map from the receiver's ID.
//!
//! Differences from the C++:
//! - `GetInstance` returns `None` unless the dependencies were set on this
//!   thread with [`set_dependencies`]. The C++ singleton always exists.
//! - The singleton is per thread, and so is the task queue it uses when no
//!   queue is given: the queue of the thread (the C++ `GetCurrentDefault`).
//! - The tracing sessions are kept in the order they were registered, and the
//!   callbacks run on a copy of that list. The C++ `std::set` is ordered by
//!   pointer, and its iteration can be invalidated by a callback that removes a
//!   session.
//! - `ParsePidFromProducerName` and `ParseProcessId` write the process ID only
//!   on success. The C++ code uses the value only on success too.
//! - The `LOG(DFATAL)` and `VLOG` messages are left out. `DFATAL` does not
//!   abort here, so the function returns false in every build.
//! - `DCHECK` conditions are `debug_assert!`s. `DCHECK(shared_memory.IsValid())`
//!   is left out, since the Mojo type has no validity check.
//! - `base::ProcessId` is `i32`, as `services_tracing_s1::custom_event_recorder`
//!   has it. The Mojo context is a `u32`, which is converted to the same bits.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};
use std::sync::{Mutex, MutexGuard, PoisonError};

use chromium_base::strings::string_to_int;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet};
use chromium_mojom::mojo::public::mojom::base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_mojom::services::tracing::public::mojom::perfetto_service as mojom;
use services_tracing_s1::custom_event_recorder::{CustomEventRecorder, ProcessId};
use services_tracing_s1::perfetto_data_source_names::PERFETTO_PRODUCER_NAME_PREFIX;

/// `perfetto::TracingService`, as far as the service uses it.
pub trait TracingService {
    /// `SetSMBScrapingEnabled`.
    fn set_smb_scraping_enabled(&self, enabled: bool);
}

/// `perfetto::TracingService::CreateInstance`, with the shared memory factory
/// of the C++ code.
pub trait TracingServiceFactory {
    /// Creates the service, which runs its tasks on `task_queue`.
    fn create_instance(&self, task_queue: TaskQueue) -> Box<dyn TracingService>;
}

/// `ProducerHost::InitializationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProducerInitializationResult {
    Success,
    SmbMappingFailed,
    SmbNotAdopted,
    ProducerEndpointConstructionFailed,
}

/// Makes the `ProducerHost` of one producer. The C++ code does
/// `std::make_unique<ProducerHost>(callback)` and then `Initialize(...)`.
pub trait ProducerHostFactory {
    /// Creates the producer host, and initializes it with the producer client
    /// and the shared memory. `on_initial_data_sources_registered` runs when the
    /// producer has registered its initial data sources. The host is returned
    /// with the result, and the caller drops it on failure.
    fn create_and_initialize(
        &self,
        on_initial_data_sources_registered: Box<dyn FnOnce()>,
        producer_client: PendingRemote<dyn mojom::ProducerClient>,
        service: &dyn TracingService,
        name: String,
        shared_memory: UnsafeSharedMemoryRegion,
        shared_memory_buffer_page_size_bytes: u64,
    ) -> (ProducerInitializationResult, Rc<dyn mojom::ProducerHost>);
}

/// `ConsumerHost::TracingSession`, as far as the service uses it.
pub trait TracingSession {
    /// `unique_session_name()`.
    fn unique_session_name(&self) -> String;
    /// `privacy_filtering_enabled()`.
    fn privacy_filtering_enabled(&self) -> bool;
    /// `OnActiveServicePidAdded`.
    fn on_active_service_pid_added(&self, pid: ProcessId);
    /// `OnActiveServicePidRemoved`.
    fn on_active_service_pid_removed(&self, pid: ProcessId);
    /// `OnActiveServicePidsInitialized`.
    fn on_active_service_pids_initialized(&self);
}

/// `mojo::ReportBadMessage`: the sender of the message is disconnected.
pub trait BadMessageReporter {
    /// Reports that the message of the current receiver is invalid.
    fn report_bad_message(&self, reason: &str);
}

/// The objects that the service needs from outside.
#[derive(Clone)]
pub struct Dependencies {
    pub tracing_service_factory: Rc<dyn TracingServiceFactory>,
    pub producer_host_factory: Rc<dyn ProducerHostFactory>,
    pub bad_message_reporter: Rc<dyn BadMessageReporter>,
}

thread_local! {
    /// The dependencies that `get_instance` uses on this thread.
    static DEPENDENCIES: RefCell<Option<Dependencies>> = const { RefCell::new(None) };
    /// The singleton of this thread.
    static INSTANCE: RefCell<Option<Rc<PerfettoService>>> = const { RefCell::new(None) };
    /// The task queue of this thread, which is used when no queue is given.
    static DEFAULT_QUEUE: TaskQueue = TaskQueue::default();
}

/// Sets the dependencies of the singleton of this thread. `None` removes them.
/// The singleton, once created, keeps the dependencies it was made with.
pub fn set_dependencies(dependencies: Option<Dependencies>) {
    DEPENDENCIES.with(|slot| *slot.borrow_mut() = dependencies);
}

/// `PerfettoService::ParseProcessId`, on Linux: a 32-bit decimal number, which
/// `base::StringToUint` parses. A leading `+` is accepted; a leading `-`,
/// whitespace, and overflow are not. The C++ `uint32_t` is stored in the
/// `pid_t`, with the same bits.
fn parse_process_id(pid_as_string: &str) -> Option<ProcessId> {
    string_to_int::<u32>(pid_as_string).map(|pid| pid as ProcessId)
}

/// The Mojo receiver of one process. It is the `mojom::PerfettoService` that
/// the C++ `PerfettoService` implements, with the process ID of the receiver as
/// its context.
struct PerfettoServiceReceiver {
    service: Weak<PerfettoService>,
    pid: u32,
}

impl mojom::PerfettoService for PerfettoServiceReceiver {
    fn connect_to_producer_host(
        &self,
        producer_client: PendingRemote<dyn mojom::ProducerClient>,
        producer_host_receiver: PendingReceiver<dyn mojom::ProducerHost>,
        shared_memory: UnsafeSharedMemoryRegion,
        shared_memory_buffer_page_size_bytes: u64,
    ) {
        if let Some(service) = self.service.upgrade() {
            service.connect_to_producer_host(
                self.pid,
                producer_client,
                producer_host_receiver,
                shared_memory,
                shared_memory_buffer_page_size_bytes,
            );
        }
    }
}

/// `tracing::PerfettoService`.
pub struct PerfettoService {
    weak_self: Weak<Self>,
    /// `perfetto_task_runner_`: the queue the service runs on.
    perfetto_task_runner: TaskQueue,
    service: Box<dyn TracingService>,
    dependencies: Dependencies,

    /// `receivers_`, with the process ID of each receiver in
    /// `receiver_pids`.
    receivers: ReceiverSet<dyn mojom::PerfettoService>,
    receiver_pids: RefCell<BTreeMap<u64, u32>>,
    /// `producer_receivers_`, with the process ID of each one in
    /// `producer_receiver_pids`.
    producer_receivers: ReceiverSet<dyn mojom::ProducerHost>,
    producer_receiver_pids: RefCell<BTreeMap<u64, u32>>,

    /// `tracing_sessions_`: not owned, and only the live ones are used.
    tracing_sessions: RefCell<Vec<Weak<dyn TracingSession>>>,

    /// `active_service_pids_`, under its lock: the timer of `CustomEventRecorder`
    /// reads it from the callback.
    active_service_pids: Mutex<BTreeSet<ProcessId>>,
    /// `num_active_connections_`.
    num_active_connections: RefCell<BTreeMap<ProcessId, i32>>,
    active_service_pids_initialized: Cell<bool>,
    /// PIDs present when `SetActiveServicePidsInitialized` was called whose
    /// producer has not yet registered its initial data sources.
    pending_producer_registration_pids: RefCell<BTreeSet<ProcessId>>,
    pending_producers_ready_callbacks: RefCell<Vec<Box<dyn FnOnce()>>>,
    /// `producer_registration_timer_`: the posted timeout, if it is running.
    producer_registration_timer: RefCell<Option<TaskId>>,
}

impl PerfettoService {
    /// `kProducerRegistrationTimeout`: the longest time that
    /// `WaitForPendingProducers` waits for initial data sources.
    pub const PRODUCER_REGISTRATION_TIMEOUT: TimeDelta = TimeDelta::from_secs(5);

    /// `PerfettoService::PerfettoService`. `task_runner_for_testing` replaces
    /// the queue of this thread.
    pub fn new(task_runner_for_testing: Option<TaskQueue>, dependencies: Dependencies) -> Rc<Self> {
        let perfetto_task_runner =
            task_runner_for_testing.unwrap_or_else(|| DEFAULT_QUEUE.with(|queue| queue.clone()));
        let service = dependencies
            .tracing_service_factory
            .create_instance(perfetto_task_runner.clone());
        // Chromium uses scraping of the shared memory chunks to ensure that data
        // from threads without a MessageLoop doesn't get lost.
        service.set_smb_scraping_enabled(true);

        let this = Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            perfetto_task_runner,
            service,
            dependencies,
            receivers: ReceiverSet::default(),
            receiver_pids: RefCell::new(BTreeMap::new()),
            producer_receivers: ReceiverSet::default(),
            producer_receiver_pids: RefCell::new(BTreeMap::new()),
            tracing_sessions: RefCell::new(Vec::new()),
            active_service_pids: Mutex::new(BTreeSet::new()),
            num_active_connections: RefCell::new(BTreeMap::new()),
            active_service_pids_initialized: Cell::new(false),
            pending_producer_registration_pids: RefCell::new(BTreeSet::new()),
            pending_producers_ready_callbacks: RefCell::new(Vec::new()),
            producer_registration_timer: RefCell::new(None),
        });

        let weak = Rc::downgrade(&this);
        this.receivers.set_disconnect_handler({
            let weak = weak.clone();
            move |id| {
                if let Some(service) = weak.upgrade() {
                    service.on_service_disconnect(id);
                }
            }
        });
        this.producer_receivers.set_disconnect_handler({
            let weak = weak.clone();
            move |id| {
                if let Some(service) = weak.upgrade() {
                    service.on_producer_host_disconnect(id);
                }
            }
        });

        CustomEventRecorder::get_instance().set_active_processes_callback(Some(Rc::new(
            move || {
                weak.upgrade()
                    .map(|service| service.active_service_pids())
                    .unwrap_or_default()
            },
        )));
        this
    }

    /// `PerfettoService::GetInstance`: the singleton of this thread. It is
    /// created on first use, with the dependencies of [`set_dependencies`].
    /// Returns `None` if no dependencies were set on this thread.
    pub fn get_instance() -> Option<Rc<Self>> {
        if let Some(existing) = INSTANCE.with(|slot| slot.borrow().clone()) {
            return Some(existing);
        }
        let dependencies = DEPENDENCIES.with(|slot| slot.borrow().clone())?;
        let created = Self::new(None, dependencies);
        INSTANCE.with(|slot| *slot.borrow_mut() = Some(created.clone()));
        Some(created)
    }

    /// `PerfettoService::ParsePidFromProducerName`: the producer name is the
    /// prefix followed by the decimal process ID. Writes `pid` only on success.
    pub fn parse_pid_from_producer_name(producer_name: &str, pid: &mut ProcessId) -> bool {
        let Some(id_text) = producer_name.strip_prefix(PERFETTO_PRODUCER_NAME_PREFIX) else {
            // LOG(DFATAL) is left out.
            return false;
        };
        match parse_process_id(id_text) {
            Some(parsed) => {
                *pid = parsed;
                true
            }
            // LOG(DFATAL) is left out.
            None => false,
        }
    }

    /// `PerfettoService::GetService`: the tracing service.
    pub fn get_service(&self) -> &dyn TracingService {
        self.service.as_ref()
    }

    /// `PerfettoService::GetSessionPrivacyFilteringEnabled`: whether the
    /// session with this name filters its privacy-sensitive fields.
    pub fn get_session_privacy_filtering_enabled(&self, session_name: &str) -> bool {
        for session in self.live_tracing_sessions() {
            if session.unique_session_name() == session_name {
                return session.privacy_filtering_enabled();
            }
        }
        false
    }

    /// `PerfettoService::BindReceiver`: binds a receiver of the process `pid`.
    pub fn bind_receiver(&self, receiver: PendingReceiver<dyn mojom::PerfettoService>, pid: u32) {
        *self
            .num_active_connections
            .borrow_mut()
            .entry(pid as ProcessId)
            .or_insert(0) += 1;
        let target: Rc<dyn mojom::PerfettoService> = Rc::new(PerfettoServiceReceiver {
            service: self.weak_self.clone(),
            pid,
        });
        let id = self.receivers.add(target, receiver);
        self.receiver_pids.borrow_mut().insert(id, pid);
    }

    /// `PerfettoService::ConnectToProducerHost`, for the process `producer_pid`
    /// (the receiver's context, which the C++ code reads with
    /// `receivers_.current_context()`). It is the `mojom::PerfettoService` method
    /// of [`PerfettoServiceReceiver`].
    pub fn connect_to_producer_host(
        &self,
        producer_pid: u32,
        producer_client: PendingRemote<dyn mojom::ProducerClient>,
        producer_host_receiver: PendingReceiver<dyn mojom::ProducerHost>,
        shared_memory: UnsafeSharedMemoryRegion,
        shared_memory_buffer_page_size_bytes: u64,
    ) {
        let weak = self.weak_self.clone();
        let on_initial_data_sources_registered: Box<dyn FnOnce()> = Box::new(move || {
            if let Some(service) = weak.upgrade() {
                service.on_producer_initial_data_sources_registered(producer_pid as ProcessId);
            }
        });
        let name = format!("{PERFETTO_PRODUCER_NAME_PREFIX}{producer_pid}");
        let (result, new_producer) = self
            .dependencies
            .producer_host_factory
            .create_and_initialize(
                on_initial_data_sources_registered,
                producer_client,
                self.service.as_ref(),
                name,
                shared_memory,
                shared_memory_buffer_page_size_bytes,
            );

        // There used to be a histogram that recorded failures, but as of 2022
        // failures were extremely rare, so we removed it.
        match result {
            ProducerInitializationResult::SmbNotAdopted => {
                // When everything else succeeds, but the SMB was not accepted, the
                // producer must be misbehaving. SMBs are not accepted only if they
                // are incorrectly sized, but SMB/page sizes are constants in
                // Chromium.
                self.dependencies
                    .bad_message_reporter
                    .report_bad_message("Producer connection request with invalid SMB");
                return;
            }
            ProducerInitializationResult::Success => {}
            // In other failure scenarios, the tracing service may have encountered an
            // internal error not caused by a misbehaving producer, so the producer
            // connection is cancelled by dropping `new_producer`.
            ProducerInitializationResult::SmbMappingFailed
            | ProducerInitializationResult::ProducerEndpointConstructionFailed => return,
        }

        *self
            .num_active_connections
            .borrow_mut()
            .entry(producer_pid as ProcessId)
            .or_insert(0) += 1;
        let id = self
            .producer_receivers
            .add(new_producer, producer_host_receiver);
        self.producer_receiver_pids
            .borrow_mut()
            .insert(id, producer_pid);
    }

    /// `PerfettoService::active_service_pids()`: a copy of the set, under its
    /// lock.
    pub fn active_service_pids(&self) -> BTreeSet<ProcessId> {
        self.lock_active_service_pids().clone()
    }

    /// `active_service_pids_initialized()`.
    pub fn active_service_pids_initialized(&self) -> bool {
        self.active_service_pids_initialized.get()
    }

    /// `PerfettoService::AddActiveServicePid`.
    pub fn add_active_service_pid(&self, pid: ProcessId) {
        self.lock_active_service_pids().insert(pid);
        for session in self.live_tracing_sessions() {
            session.on_active_service_pid_added(pid);
        }
    }

    /// `PerfettoService::RemoveActiveServicePid`.
    pub fn remove_active_service_pid(&self, pid: ProcessId) {
        self.lock_active_service_pids().remove(&pid);
        self.num_active_connections.borrow_mut().remove(&pid);
        self.pending_producer_registration_pids
            .borrow_mut()
            .remove(&pid);
        self.maybe_notify_producers_ready();
        for session in self.live_tracing_sessions() {
            session.on_active_service_pid_removed(pid);
        }
    }

    /// `PerfettoService::RemoveActiveServicePidIfNoActiveConnections`.
    pub fn remove_active_service_pid_if_no_active_connections(&self, pid: ProcessId) {
        let has_no_connections = match self.num_active_connections.borrow().get(&pid) {
            None => true,
            Some(connections) => *connections == 0,
        };
        if has_no_connections {
            self.remove_active_service_pid(pid);
        }
    }

    /// `PerfettoService::SetActiveServicePidsInitialized`.
    pub fn set_active_service_pids_initialized(&self) {
        self.active_service_pids_initialized.set(true);
        // Processes that exist when the service starts race with the first
        // QueryServiceState(); wait for their initial data source registrations.
        // Processes added later via AddClient() join a warm service.
        let snapshot = self.lock_active_service_pids().clone();
        *self.pending_producer_registration_pids.borrow_mut() = snapshot;
        for session in self.live_tracing_sessions() {
            session.on_active_service_pids_initialized();
        }
    }

    /// `PerfettoService::RegisterTracingSession`. A session is registered once.
    pub fn register_tracing_session(&self, tracing_session: &Rc<dyn TracingSession>) {
        let weak = Rc::downgrade(tracing_session);
        let mut sessions = self.tracing_sessions.borrow_mut();
        if !sessions.iter().any(|known| known.ptr_eq(&weak)) {
            sessions.push(weak);
        }
    }

    /// `PerfettoService::UnregisterTracingSession`.
    pub fn unregister_tracing_session(&self, tracing_session: &Rc<dyn TracingSession>) {
        let weak = Rc::downgrade(tracing_session);
        self.tracing_sessions
            .borrow_mut()
            .retain(|known| !known.ptr_eq(&weak));
    }

    /// `PerfettoService::OnServiceDisconnect`: a process closed a receiver.
    fn on_service_disconnect(&self, id: u64) {
        let pid = self.receiver_pids.borrow_mut().remove(&id);
        if let Some(pid) = pid {
            self.on_disconnect_from_process(pid);
        }
    }

    /// `PerfettoService::OnProducerHostDisconnect`: a producer host closed its
    /// receiver.
    fn on_producer_host_disconnect(&self, id: u64) {
        let pid = self.producer_receiver_pids.borrow_mut().remove(&id);
        if let Some(pid) = pid {
            self.on_disconnect_from_process(pid);
        }
    }

    /// `PerfettoService::OnDisconnectFromProcess`: one connection of `pid` is
    /// gone. The process is removed when it has no connections left.
    fn on_disconnect_from_process(&self, pid: u32) {
        let pid = pid as ProcessId;
        let no_connections_left = {
            let mut connections = self.num_active_connections.borrow_mut();
            let entry = connections.entry(pid).or_insert(0);
            debug_assert!(*entry > 0);
            *entry = entry.wrapping_sub(1);
            *entry == 0
        };
        if no_connections_left {
            self.remove_active_service_pid(pid);
        }
    }

    /// `PerfettoService::WaitForPendingProducers`: runs `callback` once the
    /// initial data sources of the pending producers are registered, or after
    /// [`Self::PRODUCER_REGISTRATION_TIMEOUT`]. Runs it at once if none are
    /// pending.
    pub fn wait_for_pending_producers(&self, callback: Box<dyn FnOnce()>) {
        if self.pending_producer_registration_pids.borrow().is_empty() {
            callback();
            return;
        }
        self.pending_producers_ready_callbacks
            .borrow_mut()
            .push(callback);
        if !self.producer_registration_timer_is_running() {
            let weak = self.weak_self.clone();
            let id = self.perfetto_task_runner.post_delayed(
                Self::PRODUCER_REGISTRATION_TIMEOUT,
                move || {
                    if let Some(service) = weak.upgrade() {
                        service.on_producer_registration_timeout();
                    }
                },
            );
            *self.producer_registration_timer.borrow_mut() = Some(id);
        }
    }

    /// `PerfettoService::OnProducerInitialDataSourcesRegistered`.
    fn on_producer_initial_data_sources_registered(&self, pid: ProcessId) {
        self.pending_producer_registration_pids
            .borrow_mut()
            .remove(&pid);
        self.maybe_notify_producers_ready();
    }

    /// `PerfettoService::MaybeNotifyProducersReady`: runs the waiting callbacks
    /// once no producer is pending. The callbacks run after the borrows end.
    fn maybe_notify_producers_ready(&self) {
        if !self.pending_producer_registration_pids.borrow().is_empty()
            || self.pending_producers_ready_callbacks.borrow().is_empty()
        {
            return;
        }
        self.stop_producer_registration_timer();
        let callbacks = std::mem::take(&mut *self.pending_producers_ready_callbacks.borrow_mut());
        for callback in callbacks {
            callback();
        }
    }

    /// `PerfettoService::OnProducerRegistrationTimeout`.
    fn on_producer_registration_timeout(&self) {
        // The timer has fired, so it is no longer running.
        self.producer_registration_timer.borrow_mut().take();
        if self.pending_producer_registration_pids.borrow().is_empty() {
            return;
        }
        // VLOG(1) is left out.
        self.pending_producer_registration_pids.borrow_mut().clear();
        self.maybe_notify_producers_ready();
    }

    /// `OneShotTimer::IsRunning()`.
    fn producer_registration_timer_is_running(&self) -> bool {
        let id = *self.producer_registration_timer.borrow();
        id.is_some_and(|id| self.perfetto_task_runner.is_pending(id))
    }

    /// `OneShotTimer::Stop()`.
    fn stop_producer_registration_timer(&self) {
        let id = self.producer_registration_timer.borrow_mut().take();
        if let Some(id) = id {
            self.perfetto_task_runner.cancel(id);
        }
    }

    /// The live tracing sessions, in the order they were registered. The list
    /// is copied, so that a callback may register or unregister a session.
    fn live_tracing_sessions(&self) -> Vec<Rc<dyn TracingSession>> {
        let mut sessions = self.tracing_sessions.borrow_mut();
        sessions.retain(|session| session.strong_count() > 0);
        sessions.iter().filter_map(Weak::upgrade).collect()
    }

    fn lock_active_service_pids(&self) -> MutexGuard<'_, BTreeSet<ProcessId>> {
        self.active_service_pids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// `PerfettoService::DisconnectAllProducersForTesting`: drops all the
    /// receivers without running their disconnect handlers.
    pub fn disconnect_all_producers_for_testing(&self) {
        self.producer_receivers.clear();
        self.producer_receiver_pids.borrow_mut().clear();
        self.receivers.clear();
        self.receiver_pids.borrow_mut().clear();
    }
}

impl Drop for PerfettoService {
    /// `~PerfettoService`: the recorder no longer asks for the active processes.
    fn drop(&mut self) {
        CustomEventRecorder::get_instance().set_active_processes_callback(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use chromium_mojom::bindings::{self, Handle};
    use chromium_mojom::mojo::public::mojom::base::shared_memory::UnsafeSharedMemoryRegion;
    use std::cell::{Cell, RefCell};

    struct FakeTracingService;

    impl TracingService for FakeTracingService {
        fn set_smb_scraping_enabled(&self, enabled: bool) {
            assert!(enabled, "Chromium always enables scraping");
        }
    }

    struct FakeTracingServiceFactory;

    impl TracingServiceFactory for FakeTracingServiceFactory {
        fn create_instance(&self, _task_queue: TaskQueue) -> Box<dyn TracingService> {
            Box::new(FakeTracingService)
        }
    }

    struct FakeProducerHost;

    impl mojom::ProducerHost for FakeProducerHost {
        fn commit_data(
            &self,
            _data_request: mojom::CommitDataRequest,
            _callback: Box<dyn FnOnce()>,
        ) {
        }
        fn register_data_source(&self, _registration_info: mojom::DataSourceRegistration) {}
        fn on_initial_data_sources_registered(&self) {}
        fn update_data_source(&self, _registration_info: mojom::DataSourceRegistration) {}
        fn register_trace_writer(&self, _writer_id: u32, _target_buffer: u32) {}
        fn unregister_trace_writer(&self, _writer_id: u32) {}
    }

    /// Answers with a fixed result, and keeps the callback for the initial data
    /// sources, so that a test can run it.
    struct FakeProducerHostFactory {
        result: ProducerInitializationResult,
        names: RefCell<Vec<String>>,
        on_registered: RefCell<Option<Box<dyn FnOnce()>>>,
    }

    impl ProducerHostFactory for FakeProducerHostFactory {
        fn create_and_initialize(
            &self,
            on_initial_data_sources_registered: Box<dyn FnOnce()>,
            _producer_client: PendingRemote<dyn mojom::ProducerClient>,
            _service: &dyn TracingService,
            name: String,
            _shared_memory: UnsafeSharedMemoryRegion,
            _shared_memory_buffer_page_size_bytes: u64,
        ) -> (ProducerInitializationResult, Rc<dyn mojom::ProducerHost>) {
            self.names.borrow_mut().push(name);
            *self.on_registered.borrow_mut() = Some(on_initial_data_sources_registered);
            (self.result, Rc::new(FakeProducerHost))
        }
    }

    #[derive(Default)]
    struct FakeBadMessages {
        reports: RefCell<Vec<String>>,
    }

    impl BadMessageReporter for FakeBadMessages {
        fn report_bad_message(&self, reason: &str) {
            self.reports.borrow_mut().push(reason.to_owned());
        }
    }

    #[derive(Default)]
    struct FakeSession {
        name: String,
        privacy: bool,
        added: RefCell<Vec<ProcessId>>,
        removed: RefCell<Vec<ProcessId>>,
        initialized: Cell<u32>,
    }

    impl TracingSession for FakeSession {
        fn unique_session_name(&self) -> String {
            self.name.clone()
        }
        fn privacy_filtering_enabled(&self) -> bool {
            self.privacy
        }
        fn on_active_service_pid_added(&self, pid: ProcessId) {
            self.added.borrow_mut().push(pid);
        }
        fn on_active_service_pid_removed(&self, pid: ProcessId) {
            self.removed.borrow_mut().push(pid);
        }
        fn on_active_service_pids_initialized(&self) {
            self.initialized.set(self.initialized.get() + 1);
        }
    }

    struct Fixture {
        service: Rc<PerfettoService>,
        queue: TaskQueue,
        producers: Rc<FakeProducerHostFactory>,
        bad_messages: Rc<FakeBadMessages>,
    }

    fn fixture(result: ProducerInitializationResult) -> Fixture {
        let queue = TaskQueue::default();
        let producers = Rc::new(FakeProducerHostFactory {
            result,
            names: RefCell::new(Vec::new()),
            on_registered: RefCell::new(None),
        });
        let bad_messages = Rc::new(FakeBadMessages::default());
        let dependencies = Dependencies {
            tracing_service_factory: Rc::new(FakeTracingServiceFactory),
            producer_host_factory: producers.clone(),
            bad_message_reporter: bad_messages.clone(),
        };
        let service = PerfettoService::new(Some(queue.clone()), dependencies);
        Fixture {
            service,
            queue,
            producers,
            bad_messages,
        }
    }

    fn shared_memory() -> UnsafeSharedMemoryRegion {
        UnsafeSharedMemoryRegion { buffer: Handle(1) }
    }

    fn session(name: &str, privacy: bool) -> Rc<FakeSession> {
        Rc::new(FakeSession {
            name: name.to_owned(),
            privacy,
            ..FakeSession::default()
        })
    }

    fn as_dyn(session: &Rc<FakeSession>) -> Rc<dyn TracingSession> {
        session.clone()
    }

    #[test]
    fn producer_name_prefix_and_decimal_pid_are_parsed() {
        let mut pid = 99;
        assert!(PerfettoService::parse_pid_from_producer_name(
            "org.chromium-123",
            &mut pid
        ));
        assert_eq!(pid, 123);
        assert!(PerfettoService::parse_pid_from_producer_name(
            "org.chromium-+7",
            &mut pid
        ));
        assert_eq!(pid, 7);
        // 4294967295 is a valid uint32_t, which is -1 as a pid_t.
        assert!(PerfettoService::parse_pid_from_producer_name(
            "org.chromium-4294967295",
            &mut pid
        ));
        assert_eq!(pid, -1);
    }

    #[test]
    fn bad_producer_names_fail_and_keep_the_pid() {
        let mut pid = 99;
        for name in [
            "other-1",
            "org.chromium-",
            "org.chromium--1",
            "org.chromium- 1",
            "org.chromium-1x",
            "org.chromium-4294967296",
            "org.chromium",
        ] {
            assert!(
                !PerfettoService::parse_pid_from_producer_name(name, &mut pid),
                "{name}"
            );
            assert_eq!(pid, 99, "{name}");
        }
    }

    #[test]
    fn get_instance_needs_dependencies_on_this_thread() {
        assert!(PerfettoService::get_instance().is_none());
    }

    #[test]
    fn active_service_pids_are_reported_to_the_sessions() {
        let f = fixture(ProducerInitializationResult::Success);
        let s = session("s", false);
        f.service.register_tracing_session(&as_dyn(&s));
        f.service.add_active_service_pid(10);
        f.service.add_active_service_pid(20);
        assert_eq!(*s.added.borrow(), vec![10, 20]);
        assert_eq!(f.service.active_service_pids(), BTreeSet::from([10, 20]));

        f.service.remove_active_service_pid(10);
        assert_eq!(*s.removed.borrow(), vec![10]);
        assert_eq!(f.service.active_service_pids(), BTreeSet::from([20]));

        // No connection was counted for 20, so it has none left.
        f.service
            .remove_active_service_pid_if_no_active_connections(20);
        assert!(f.service.active_service_pids().is_empty());
    }

    #[test]
    fn a_session_is_registered_once_and_can_be_unregistered() {
        let f = fixture(ProducerInitializationResult::Success);
        let s = session("s", true);
        let dynamic = as_dyn(&s);
        f.service.register_tracing_session(&dynamic);
        f.service.register_tracing_session(&dynamic);
        f.service.add_active_service_pid(5);
        assert_eq!(*s.added.borrow(), vec![5]);

        f.service.unregister_tracing_session(&dynamic);
        f.service.add_active_service_pid(6);
        assert_eq!(*s.added.borrow(), vec![5]);
    }

    #[test]
    fn privacy_filtering_is_found_by_session_name() {
        let f = fixture(ProducerInitializationResult::Success);
        let private = session("private", true);
        let public = session("public", false);
        f.service.register_tracing_session(&as_dyn(&private));
        f.service.register_tracing_session(&as_dyn(&public));
        assert!(f.service.get_session_privacy_filtering_enabled("private"));
        assert!(!f.service.get_session_privacy_filtering_enabled("public"));
        assert!(!f.service.get_session_privacy_filtering_enabled("missing"));
    }

    #[test]
    fn sessions_are_told_when_the_initial_pids_are_known() {
        let f = fixture(ProducerInitializationResult::Success);
        let s = session("s", false);
        f.service.register_tracing_session(&as_dyn(&s));
        f.service.add_active_service_pid(1);
        f.service.set_active_service_pids_initialized();
        assert!(f.service.active_service_pids_initialized());
        assert_eq!(s.initialized.get(), 1);
    }

    #[test]
    fn disconnects_count_the_connections_of_a_process() {
        let f = fixture(ProducerInitializationResult::Success);
        let s = session("s", false);
        f.service.register_tracing_session(&as_dyn(&s));
        f.service.add_active_service_pid(30);

        let (_remote_a, receiver_a) = bindings::pipe::<dyn mojom::PerfettoService>(&f.queue);
        let (_remote_b, receiver_b) = bindings::pipe::<dyn mojom::PerfettoService>(&f.queue);
        f.service.bind_receiver(receiver_a, 30);
        f.service.bind_receiver(receiver_b, 30);
        let ids: Vec<u64> = f.service.receiver_pids.borrow().keys().copied().collect();
        assert_eq!(ids.len(), 2);

        // One connection left: the process stays active.
        f.service.on_service_disconnect(ids[0]);
        assert_eq!(f.service.active_service_pids(), BTreeSet::from([30]));
        assert!(s.removed.borrow().is_empty());

        // No connection left: the process is removed.
        f.service.on_service_disconnect(ids[1]);
        assert!(f.service.active_service_pids().is_empty());
        assert_eq!(*s.removed.borrow(), vec![30]);
    }

    #[test]
    fn a_producer_connection_is_counted_and_its_registration_is_awaited() {
        let f = fixture(ProducerInitializationResult::Success);
        let (producer_client, _client_receiver) =
            bindings::pipe::<dyn mojom::ProducerClient>(&f.queue);
        let (_host_remote, host_receiver) = bindings::pipe::<dyn mojom::ProducerHost>(&f.queue);
        f.service.connect_to_producer_host(
            50,
            producer_client,
            host_receiver,
            shared_memory(),
            4096,
        );

        assert_eq!(
            *f.producers.names.borrow(),
            vec!["org.chromium-50".to_owned()]
        );
        assert_eq!(f.service.producer_receivers.len(), 1);
        assert_eq!(f.service.num_active_connections.borrow().get(&50), Some(&1));
        assert!(f.bad_messages.reports.borrow().is_empty());
    }

    #[test]
    fn a_producer_with_an_unaccepted_smb_is_a_bad_message() {
        let f = fixture(ProducerInitializationResult::SmbNotAdopted);
        let (producer_client, _client_receiver) =
            bindings::pipe::<dyn mojom::ProducerClient>(&f.queue);
        let (_host_remote, host_receiver) = bindings::pipe::<dyn mojom::ProducerHost>(&f.queue);
        f.service.connect_to_producer_host(
            51,
            producer_client,
            host_receiver,
            shared_memory(),
            4096,
        );

        assert_eq!(
            *f.bad_messages.reports.borrow(),
            vec!["Producer connection request with invalid SMB".to_owned()]
        );
        assert!(f.service.producer_receivers.is_empty());
        assert!(f.service.num_active_connections.borrow().is_empty());
    }

    #[test]
    fn other_producer_failures_are_ignored_without_a_bad_message() {
        let f = fixture(ProducerInitializationResult::SmbMappingFailed);
        let (producer_client, _client_receiver) =
            bindings::pipe::<dyn mojom::ProducerClient>(&f.queue);
        let (_host_remote, host_receiver) = bindings::pipe::<dyn mojom::ProducerHost>(&f.queue);
        f.service.connect_to_producer_host(
            52,
            producer_client,
            host_receiver,
            shared_memory(),
            4096,
        );
        assert!(f.bad_messages.reports.borrow().is_empty());
        assert!(f.service.producer_receivers.is_empty());
        assert!(f.service.num_active_connections.borrow().is_empty());
    }

    #[test]
    fn wait_for_pending_producers_runs_when_the_producer_registers() {
        let f = fixture(ProducerInitializationResult::Success);
        f.service.add_active_service_pid(40);
        f.service.set_active_service_pids_initialized();

        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        f.service
            .wait_for_pending_producers(Box::new(move || flag.set(true)));
        assert!(!ran.get());
        assert!(f.service.producer_registration_timer_is_running());

        f.service.on_producer_initial_data_sources_registered(40);
        assert!(ran.get());
        assert!(!f.service.producer_registration_timer_is_running());
    }

    #[test]
    fn wait_for_pending_producers_gives_up_after_the_timeout() {
        let f = fixture(ProducerInitializationResult::Success);
        f.service.add_active_service_pid(41);
        f.service.set_active_service_pids_initialized();

        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        f.service
            .wait_for_pending_producers(Box::new(move || flag.set(true)));

        let just_before =
            PerfettoService::PRODUCER_REGISTRATION_TIMEOUT - TimeDelta::from_micros(1);
        f.queue.fast_forward_by(just_before);
        assert!(!ran.get());

        f.queue.fast_forward_by(TimeDelta::from_micros(1));
        assert!(ran.get());
    }

    #[test]
    fn wait_for_pending_producers_runs_at_once_when_none_is_pending() {
        let f = fixture(ProducerInitializationResult::Success);
        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        f.service
            .wait_for_pending_producers(Box::new(move || flag.set(true)));
        assert!(ran.get());
        assert!(!f.service.producer_registration_timer_is_running());
    }

    #[test]
    fn the_producer_callback_registers_the_initial_data_sources() {
        let f = fixture(ProducerInitializationResult::Success);
        let (producer_client, _client_receiver) =
            bindings::pipe::<dyn mojom::ProducerClient>(&f.queue);
        let (_host_remote, host_receiver) = bindings::pipe::<dyn mojom::ProducerHost>(&f.queue);
        f.service.add_active_service_pid(60);
        f.service.set_active_service_pids_initialized();
        f.service.connect_to_producer_host(
            60,
            producer_client,
            host_receiver,
            shared_memory(),
            4096,
        );

        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        f.service
            .wait_for_pending_producers(Box::new(move || flag.set(true)));
        assert!(!ran.get());
        let on_registered = f
            .producers
            .on_registered
            .borrow_mut()
            .take()
            .expect("callback kept");
        on_registered();
        assert!(ran.get());
    }

    #[test]
    fn disconnect_all_producers_drops_every_receiver() {
        let f = fixture(ProducerInitializationResult::Success);
        let (_remote, receiver) = bindings::pipe::<dyn mojom::PerfettoService>(&f.queue);
        f.service.bind_receiver(receiver, 70);
        f.service.disconnect_all_producers_for_testing();
        assert!(f.service.receivers.is_empty());
        assert!(f.service.receiver_pids.borrow().is_empty());
    }
}
