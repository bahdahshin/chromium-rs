// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::PerfettoTracingBackend` (`services/tracing/public/cpp/perfetto/
//! perfetto_tracing_backend.{h,cc}`).
//!
//! The backend mediates between the Perfetto client library and the mojo
//! tracing service. It has three parts:
//! - [`ProducerEndpoint`] is the client side of a producer connection. It
//!   forwards the producer messages to the service, and the messages of the
//!   service to the producer.
//! - [`ConsumerEndpoint`] is the client side of a consumer connection. It
//!   starts and reads tracing sessions.
//! - [`PerfettoTracingBackend`] makes the endpoints, and connects the producer
//!   once the service is known.
//!
//! The C++ class has its own sequence checks, and the C++ runs some calls on
//! other threads and posts them back. The port runs everything on one thread,
//! so those calls are direct calls or posts to the same task queue. The
//! `DCHECK_CALLED_ON_VALID_SEQUENCE` and `DETACH_FROM_SEQUENCE` checks are left
//! out.
//!
//! The endpoints are owned by the Perfetto muxer, which holds them as trait
//! objects. Everything they refer to back is a weak reference: the mojo
//! receivers hold a small target that holds a `Weak`, so no `Rc` cycle is made.
//! The C++ `base::WeakPtr` is [`WeakPtr`], and its `InvalidateWeakPtrs` is
//! [`WeakPtrFactory::invalidate`].

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::token::{Token, UnguessableToken};
use chromium_mojom::bindings::{
    self, DataPipeConsumer, DataPipeProducer, PendingRemote, Receiver, Remote,
};
use chromium_mojom::mojo::public::mojom::base::file::File as MojomFile;
use chromium_mojom::mojo::public::mojom::base::shared_memory::UnsafeSharedMemoryRegion as MojomUnsafeSharedMemoryRegion;
use chromium_mojom::mojo::public::mojom::base::token::Token as MojomToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojomUnguessableToken;
use chromium_mojom::services::tracing::public::mojom::perfetto_service as mojom;
use chromium_mojom::services::tracing::public::mojom::tracing_service as tracing_service_mojom;
use services_network_s5::tracing::public::cpp::perfetto::trace_packet_tokenizer::{
    TracePacket, TracePacketTokenizer,
};
use services_tracing_s1::shared_memory::{ChromeBaseSharedMemory, SharedMemoryMapper};
use services_tracing_s4::perfetto::{DataSourceConfig, DataSourceDescriptor, TraceConfig};

use crate::commit_data_request_mojom_traits::CommitDataRequest;
use crate::perfetto_api::{
    BufferExhaustedPolicy, BufferId, BufferStats, Consumer,
    ConsumerEndpoint as PerfettoConsumerEndpoint, DataSourceInstanceId, DataSourceInstanceState,
    FlushRequestId, ObservableEvents, OnSessionClonedArgs, Producer,
    ProducerEndpoint as PerfettoProducerEndpoint, SharedMemory, SharedMemoryArbiter,
    SharedMemoryArbiterFactory, ShmemMode, TraceStats, TraceWriter, TracingServiceState,
    TracingServiceStateParser,
};

/// `kErrorTracingFailed`.
const ERROR_TRACING_FAILED: &str = "Tracing failed";

/// The bits of `perfetto::ObservableEvents::Type`. The Perfetto headers are not
/// in the source tree, so the values come from the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObservableEventTypes {
    pub data_sources_instances: u32,
    pub all_data_sources_started: u32,
}

/// `mojo::CreateDataPipe` and `mojo::DataPipeDrainer`. The drainer reads the
/// consumer end of a data pipe, and calls its client with the data, as the
/// C++ `DataPipeDrainer` does.
pub trait MojoDataPipes {
    /// `mojo::CreateDataPipe(nullptr, producer, consumer)`. `None` if the pipe
    /// cannot be created. Mojo's default for null options is a 64 KiB pipe of
    /// 1-byte elements (`mojo/core/core_ipcz.cc`); the caller's implementation
    /// chooses the capacity.
    fn create_data_pipe(&self) -> Option<(DataPipeProducer, DataPipeConsumer)>;
    /// `std::make_unique<mojo::DataPipeDrainer>(client, consumer)`. The returned
    /// drainer stops when it is dropped.
    fn drain(
        &self,
        consumer: DataPipeConsumer,
        client: Rc<dyn DataPipeDrainerClient>,
    ) -> Box<dyn DataPipeDrainer>;
}

/// `mojo::DataPipeDrainer::Client`.
pub trait DataPipeDrainerClient {
    /// `OnDataAvailable(data)`.
    fn on_data_available(&self, data: &[u8]);
    /// `OnDataComplete()`.
    fn on_data_complete(&self);
}

/// `mojo::DataPipeDrainer`. Dropping it stops the drainer.
pub trait DataPipeDrainer {}

/// What the backend needs from its surroundings.
pub trait BackendDependencies {
    /// The `SharedMemoryArbiter::CreateInstance` and `CreateUnboundInstance`
    /// functions of Perfetto.
    fn arbiter_factory(&self) -> Rc<dyn SharedMemoryArbiterFactory>;
    /// The mojo data pipes.
    fn data_pipes(&self) -> Rc<dyn MojoDataPipes>;
    /// `TracingServiceState::ParseFromString`.
    fn service_state_parser(&self) -> Rc<dyn TracingServiceStateParser>;
    /// `features::kPerfettoSharedMemorySizeBytes.Get()`.
    fn shared_memory_size_bytes(&self) -> i32;
    /// `features::kPerfettoSMBPageSizeBytes.Get()`.
    fn smb_page_size_bytes(&self) -> i32;
    /// The shared memory that the startup config passes in, if it is valid:
    /// `TraceStartupConfig::GetInstance().GetTraceBufferHandle()` converted with
    /// `UnsafeSharedMemoryRegionFrom`.
    fn trace_buffer_region(&self) -> Option<UnsafeSharedMemoryRegion>;
    /// The `ObservableEvents::Type` bits.
    fn observable_event_types(&self) -> ObservableEventTypes;
    /// The shared memory region as the mojo region, which moves the handle.
    fn shared_memory_region_to_mojom(
        &self,
        region: UnsafeSharedMemoryRegion,
    ) -> MojomUnsafeSharedMemoryRegion;
    /// The `base::File` of the output, as the mojo `File` that moves the handle.
    fn output_file_to_mojom(&self, file: std::fs::File) -> MojomFile;
    /// `mojo::ReportBadMessage`: the message that is being handled is invalid,
    /// and its sender is disconnected.
    fn report_bad_message(&self, reason: &str);
    /// The `TraceConfig::deferred_start()` of a config.
    fn deferred_start(&self, config: &TraceConfig) -> bool;
}

/// `base::WeakPtr` of a `base::WeakPtrFactory`. The factory's `invalidate`
/// makes the pointers it gave out stop working, as `InvalidateWeakPtrs` does.
pub struct WeakPtr<T> {
    target: Weak<T>,
    flag: Rc<Cell<bool>>,
}

impl<T> Clone for WeakPtr<T> {
    fn clone(&self) -> Self {
        Self {
            target: self.target.clone(),
            flag: self.flag.clone(),
        }
    }
}

impl<T> WeakPtr<T> {
    /// The object, if it is alive and the pointer is still valid.
    pub fn upgrade(&self) -> Option<Rc<T>> {
        if self.flag.get() {
            self.target.upgrade()
        } else {
            None
        }
    }
}

/// `base::WeakPtrFactory`.
pub struct WeakPtrFactory<T> {
    target: Weak<T>,
    flag: RefCell<Rc<Cell<bool>>>,
}

impl<T> WeakPtrFactory<T> {
    /// `WeakPtrFactory(this)`.
    pub fn new(target: Weak<T>) -> Self {
        Self {
            target,
            flag: RefCell::new(Rc::new(Cell::new(true))),
        }
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> WeakPtr<T> {
        WeakPtr {
            target: self.target.clone(),
            flag: self.flag.borrow().clone(),
        }
    }

    /// `InvalidateWeakPtrs()`: the pointers that were given out stop working.
    pub fn invalidate(&self) {
        let mut flag = self.flag.borrow_mut();
        flag.set(false);
        *flag = Rc::new(Cell::new(true));
    }
}

/// The receiver target of a `ProducerClient`: it holds only a weak reference,
/// so that the receiver does not keep the endpoint alive.
struct ProducerClientTarget<M: SharedMemoryMapper + 'static>(Weak<ProducerEndpoint<M>>)
where
    M::Mapping: 'static;

/// The `mojom::ProducerClient` messages, which go to the endpoint while it is
/// alive.
impl<M: SharedMemoryMapper + 'static> mojom::ProducerClient for ProducerClientTarget<M>
where
    M::Mapping: 'static,
{
    fn on_tracing_start(&self) {
        if let Some(endpoint) = self.0.upgrade() {
            endpoint.handle_on_tracing_start();
        }
    }
    fn setup_data_source(&self, id: u64, data_source_config: mojom::DataSourceConfig) {
        if let Some(endpoint) = self.0.upgrade() {
            match DataSourceConfig::from_mojom(data_source_config) {
                Some(config) => endpoint.handle_setup_data_source(id, config),
                // A config that cannot be read rejects the message.
                None => endpoint.report_bad_message("Invalid SetupDataSource config"),
            }
        }
    }
    fn start_data_source(&self, id: u64, callback: Box<dyn FnOnce()>) {
        if let Some(endpoint) = self.0.upgrade() {
            endpoint.handle_start_data_source(id, callback);
        }
    }
    fn stop_data_source(&self, id: u64, callback: Box<dyn FnOnce()>) {
        if let Some(endpoint) = self.0.upgrade() {
            endpoint.handle_stop_data_source(id, callback);
        }
    }
    fn flush(&self, flush_request_id: u64, data_source_ids: Vec<u64>) {
        if let Some(endpoint) = self.0.upgrade() {
            endpoint.handle_flush(flush_request_id, &data_source_ids);
        }
    }
    fn clear_incremental_state(&self) {
        if let Some(endpoint) = self.0.upgrade() {
            endpoint.handle_clear_incremental_state();
        }
    }
}

/// `ProducerEndpoint`: the endpoint of one producer connection. The C++ class
/// implements Perfetto's `ProducerEndpoint` and the `mojom::ProducerClient`.
/// The state is in this struct, and the trait is implemented on the `Rc`
/// handle that the muxer owns (see [`ProducerEndpointHandle`]).
pub struct ProducerEndpoint<M: SharedMemoryMapper + 'static>
where
    M::Mapping: 'static,
{
    weak_self: Weak<ProducerEndpoint<M>>,
    deps: Rc<dyn BackendDependencies>,
    arbiter_factory: Rc<dyn SharedMemoryArbiterFactory>,
    producer: RefCell<Option<Weak<dyn Producer>>>,
    ds_start_callbacks: RefCell<BTreeMap<DataSourceInstanceId, Box<dyn FnOnce()>>>,
    ds_stop_callbacks: RefCell<BTreeMap<DataSourceInstanceId, Box<dyn FnOnce()>>>,
    ds_configs: RefCell<BTreeMap<DataSourceInstanceId, DataSourceConfig>>,
    ds_instances: RefCell<BTreeSet<DataSourceInstanceId>>,
    tracing_started: Cell<bool>,
    receiver: RefCell<Option<Receiver<dyn mojom::ProducerClient>>>,
    producer_host: RefCell<Option<Remote<dyn mojom::ProducerHost>>>,
    shmem_page_size_bytes: usize,
    shmem_size_bytes: usize,
    /// Accessed on arbitrary threads after setup in the C++ code.
    shared_memory: RefCell<Option<Rc<ChromeBaseSharedMemory<M>>>>,
    shared_memory_arbiter: RefCell<Option<Rc<dyn SharedMemoryArbiter>>>,
    weak_factory: WeakPtrFactory<ProducerEndpoint<M>>,
}

impl<M: SharedMemoryMapper + 'static> ProducerEndpoint<M>
where
    M::Mapping: 'static,
{
    /// `ProducerEndpoint(name, producer, task_runner, page_size, size, shm,
    /// arbiter)`. The producer name is not kept, as in the C++ code.
    fn new(
        deps: Rc<dyn BackendDependencies>,
        arbiter_factory: Rc<dyn SharedMemoryArbiterFactory>,
        producer: Weak<dyn Producer>,
        shmem_page_size_bytes: usize,
        shmem_size_bytes: usize,
        shm: Option<Rc<ChromeBaseSharedMemory<M>>>,
        shm_arbiter: Option<Rc<dyn SharedMemoryArbiter>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            deps,
            arbiter_factory,
            producer: RefCell::new(Some(producer)),
            ds_start_callbacks: RefCell::new(BTreeMap::new()),
            ds_stop_callbacks: RefCell::new(BTreeMap::new()),
            ds_configs: RefCell::new(BTreeMap::new()),
            ds_instances: RefCell::new(BTreeSet::new()),
            tracing_started: Cell::new(false),
            receiver: RefCell::new(None),
            producer_host: RefCell::new(None),
            shmem_page_size_bytes,
            shmem_size_bytes,
            shared_memory: RefCell::new(shm),
            shared_memory_arbiter: RefCell::new(shm_arbiter),
            weak_factory: WeakPtrFactory::new(weak.clone()),
        })
    }

    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> WeakPtr<ProducerEndpoint<M>> {
        self.weak_factory.get_weak_ptr()
    }

    /// `DetachFromSequence()`. The C++ resets the sequence checker of the
    /// endpoint, which this port does not have: everything runs on one thread.
    pub fn detach_from_sequence(&self) {}

    /// `is_connected()`: whether the producer host is still bound.
    fn is_connected(&self) -> bool {
        self.producer_host
            .borrow()
            .as_ref()
            .is_some_and(|host| host.is_connected())
    }

    /// Sends a message to the producer host, if it is bound.
    fn with_producer_host(
        &self,
        send: impl FnOnce(&(dyn mojom::ProducerHost + 'static)) + 'static,
    ) {
        if let Some(host) = self.producer_host.borrow().as_ref() {
            host.call(send);
        }
    }

    /// The producer, if it is alive.
    fn producer(&self) -> Option<Rc<dyn Producer>> {
        self.producer.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `BindConnection(producer_task_runner, perfetto_service)`.
    fn bind_connection(
        self: &Rc<Self>,
        task_queue: Rc<TaskQueue>,
        perfetto_service: PendingRemote<dyn mojom::PerfettoService>,
    ) {
        debug_assert!(
            self.shared_memory.borrow().is_some() == self.shared_memory_arbiter.borrow().is_some()
        );
        if self.shared_memory.borrow().is_none() {
            *self.shared_memory.borrow_mut() = Some(Rc::new(ChromeBaseSharedMemory::<M>::new(
                self.shmem_size_bytes,
            )));
        }
        let shm = self.shared_memory.borrow().clone();
        let Some(shm) = shm else {
            return;
        };

        let (client_remote, client_receiver) =
            bindings::pipe::<dyn mojom::ProducerClient>(&task_queue);
        let (host_remote, host_receiver) = bindings::pipe::<dyn mojom::ProducerHost>(&task_queue);
        let perfetto_service: Remote<dyn mojom::PerfettoService> = perfetto_service.bind();
        let region = self.deps.shared_memory_region_to_mojom(shm.clone_region());
        let page_size = self.shmem_page_size_bytes as u64;
        perfetto_service.call(move |service| {
            service.connect_to_producer_host(client_remote, host_receiver, region, page_size);
        });
        *self.producer_host.borrow_mut() = Some(host_remote.bind());
        let weak = self.weak_factory.get_weak_ptr();
        if let Some(host) = self.producer_host.borrow().as_ref() {
            host.set_disconnect_handler(move || {
                if let Some(endpoint) = weak.upgrade() {
                    endpoint.on_mojo_disconnect();
                }
            });
        }

        let target: Rc<dyn mojom::ProducerClient> =
            Rc::new(ProducerClientTarget(self.weak_self.clone()));
        let receiver = client_receiver.bind(target);
        let weak = self.weak_factory.get_weak_ptr();
        receiver.set_disconnect_handler(move || {
            if let Some(endpoint) = weak.upgrade() {
                endpoint.on_mojo_disconnect();
            }
        });
        *self.receiver.borrow_mut() = Some(receiver);

        // The shared memory arbiter can call producer host methods if it has
        // uncommitted requests at this moment. So bind it to the producer only
        // after it has been connected to the host.
        let existing_arbiter = self.shared_memory_arbiter.borrow().clone();
        let endpoint_weak: Weak<dyn PerfettoProducerEndpoint> = self.weak_self.clone();
        let arbiter = match existing_arbiter {
            Some(arbiter) => {
                arbiter.bind_to_producer_endpoint(endpoint_weak, task_queue);
                arbiter
            }
            None => {
                let arbiter = self.arbiter_factory.create_instance(
                    shm.clone(),
                    self.shmem_page_size_bytes,
                    ShmemMode::Default,
                    endpoint_weak,
                    task_queue,
                );
                *self.shared_memory_arbiter.borrow_mut() = Some(arbiter.clone());
                arbiter
            }
        };
        // This backend connects to the custom mojo-based tracing service, which
        // always supports direct SMB patching.
        arbiter.set_direct_smb_patching_supported_by_service();

        if let Some(producer) = self.producer() {
            producer.on_connect();
        }
        self.with_producer_host(|host| host.on_initial_data_sources_registered());
    }

    /// `OnMojoDisconnect()`: drops the connection and the state of the sources.
    /// It may be called while the producer is in a call, so the producer is
    /// called last.
    fn on_mojo_disconnect(&self) {
        *self.receiver.borrow_mut() = None;
        *self.producer_host.borrow_mut() = None;
        self.ds_start_callbacks.borrow_mut().clear();
        self.ds_stop_callbacks.borrow_mut().clear();
        self.ds_configs.borrow_mut().clear();
        self.ds_instances.borrow_mut().clear();
        self.weak_factory.invalidate();
        let producer = self
            .producer
            .borrow_mut()
            .take()
            .and_then(|weak| weak.upgrade());
        if let Some(producer) = producer {
            producer.on_disconnect();
        }
    }

    /// `ReportBadMessage(error)` for a `ProducerClient` message, then the
    /// disconnect. The disconnect may drop the endpoint, so the caller returns.
    fn report_bad_message(&self, error: &str) {
        self.deps.report_bad_message(error);
        self.on_mojo_disconnect();
    }

    fn handle_on_tracing_start(&self) {
        if self.tracing_started.get() {
            self.report_bad_message("Unexpected OnTracingStart");
            return;
        }
        self.tracing_started.set(true);
        if let Some(producer) = self.producer() {
            producer.on_tracing_setup();
        }
    }

    fn handle_setup_data_source(&self, id: u64, data_source_config: DataSourceConfig) {
        if !self.tracing_started.get() {
            self.report_bad_message("Unexpected SetupDataSource");
            return;
        }
        if id == 0
            || self.ds_configs.borrow().contains_key(&id)
            || self.ds_stop_callbacks.borrow().contains_key(&id)
        {
            self.report_bad_message("Invalid SetupDataSource id");
            return;
        }
        // `target_buffer` is truncated to a perfetto::BufferID (uint16_t) when
        // creating trace writers, which CHECK that it's non-zero.
        let target_buffer = data_source_config.target_buffer;
        if target_buffer == 0 || target_buffer > u32::from(BufferId::MAX) {
            self.report_bad_message("Invalid SetupDataSource target_buffer");
            return;
        }
        self.ds_configs
            .borrow_mut()
            .insert(id, data_source_config.clone());
        if let Some(producer) = self.producer() {
            producer.setup_data_source(id, &data_source_config);
        }
    }

    fn handle_start_data_source(&self, id: u64, callback: Box<dyn FnOnce()>) {
        if !self.tracing_started.get() {
            self.report_bad_message("Unexpected StartDataSource");
            return;
        }
        let config = self.ds_configs.borrow().get(&id).cloned();
        let Some(config) = config else {
            self.report_bad_message("Invalid StartDataSource id");
            return;
        };
        if self.ds_instances.borrow().contains(&id)
            || self.ds_start_callbacks.borrow().contains_key(&id)
        {
            self.report_bad_message("Invalid StartDataSource id");
            return;
        }
        self.ds_start_callbacks.borrow_mut().insert(id, callback);
        self.ds_instances.borrow_mut().insert(id);
        if let Some(producer) = self.producer() {
            producer.start_data_source(id, &config);
        }
    }

    fn handle_stop_data_source(&self, id: u64, callback: Box<dyn FnOnce()>) {
        if !self.tracing_started.get() {
            self.report_bad_message("Unexpected StopDataSource");
            return;
        }
        if !self.ds_configs.borrow().contains_key(&id)
            || self.ds_stop_callbacks.borrow().contains_key(&id)
        {
            self.report_bad_message("Invalid StopDataSource id");
            return;
        }
        self.ds_stop_callbacks.borrow_mut().insert(id, callback);
        self.ds_instances.borrow_mut().remove(&id);
        self.ds_configs.borrow_mut().remove(&id);
        if let Some(producer) = self.producer() {
            producer.stop_data_source(id);
        }
    }

    fn handle_flush(&self, flush_request_id: u64, data_source_ids: &[u64]) {
        if !self.tracing_started.get() {
            self.report_bad_message("Unexpected Flush");
            return;
        }
        if let Some(producer) = self.producer() {
            producer.flush(flush_request_id, data_source_ids);
        }
    }

    fn handle_clear_incremental_state(&self) {
        if !self.tracing_started.get() {
            self.report_bad_message("Unexpected ClearIncrementalState");
            return;
        }
        let ds_instances: Vec<DataSourceInstanceId> =
            self.ds_instances.borrow().iter().copied().collect();
        if let Some(producer) = self.producer() {
            producer.clear_incremental_state(&ds_instances);
        }
    }
}

impl<M: SharedMemoryMapper + 'static> Drop for ProducerEndpoint<M>
where
    M::Mapping: 'static,
{
    /// The destructor. The arbiter must shut down, because the shared memory is
    /// unmapped with the endpoint, and live trace writers would be left with it.
    fn drop(&mut self) {
        let arbiter = self.shared_memory_arbiter.get_mut().take();
        if let Some(arbiter) = arbiter {
            assert!(
                arbiter.try_shutdown(),
                "The shared memory arbiter still has trace writers"
            );
        }
    }
}

/// The handle that the muxer owns for one producer endpoint. The muxer's
/// `std::unique_ptr<perfetto::ProducerEndpoint>` is this. It dereferences to the
/// endpoint, and all the other references are weak.
pub struct ProducerEndpointHandle<M: SharedMemoryMapper + 'static>(Rc<ProducerEndpoint<M>>)
where
    M::Mapping: 'static;

impl<M: SharedMemoryMapper + 'static> PerfettoProducerEndpoint for ProducerEndpoint<M>
where
    M::Mapping: 'static,
{
    fn disconnect(&self) {
        self.on_mojo_disconnect();
    }

    fn register_data_source(&self, descriptor: &DataSourceDescriptor) {
        let descriptor = descriptor.to_mojom();
        self.with_producer_host(move |host| host.register_data_source(descriptor));
    }

    fn update_data_source(&self, descriptor: &DataSourceDescriptor) {
        let descriptor = descriptor.to_mojom();
        self.with_producer_host(move |host| host.update_data_source(descriptor));
    }

    /// The service does not implement the unregistering of data sources yet, and
    /// the tracing service is torn down at the same time.
    fn unregister_data_source(&self, _name: &str) {}

    fn register_trace_writer(&self, writer_id: u32, target_buffer: u32) {
        self.with_producer_host(move |host| host.register_trace_writer(writer_id, target_buffer));
    }

    fn unregister_trace_writer(&self, writer_id: u32) {
        self.with_producer_host(move |host| host.unregister_trace_writer(writer_id));
    }

    fn commit_data(&self, commit: &CommitDataRequest, callback: Option<Box<dyn FnOnce()>>) {
        if !self.is_connected() {
            if let Some(callback) = callback {
                callback();
            }
            return;
        }
        let commit = commit.to_mojom();
        let callback: Box<dyn FnOnce()> = callback.unwrap_or_else(|| Box::new(|| {}));
        self.with_producer_host(move |host| host.commit_data(commit, callback));
    }

    fn shared_memory(&self) -> Option<Rc<dyn SharedMemory>> {
        self.shared_memory
            .borrow()
            .clone()
            .map(|shm| shm as Rc<dyn SharedMemory>)
    }

    fn shared_buffer_page_size_kb(&self) -> usize {
        self.shmem_page_size_bytes / 1024
    }

    /// Chromium uses `kDrop` so that a stalled mojo thread cannot block the
    /// commits. The policy of the caller is not used, as in the C++ code.
    fn create_trace_writer(
        &self,
        target_buffer: BufferId,
        _policy: BufferExhaustedPolicy,
    ) -> Option<Box<dyn TraceWriter>> {
        let arbiter = self.shared_memory_arbiter.borrow().clone();
        arbiter
            .map(|arbiter| arbiter.create_trace_writer(target_buffer, BufferExhaustedPolicy::Drop))
    }

    fn maybe_shared_memory_arbiter(&self) -> Option<Rc<dyn SharedMemoryArbiter>> {
        self.shared_memory_arbiter.borrow().clone()
    }

    fn is_shmem_provided_by_producer(&self) -> bool {
        true
    }

    fn notify_flush_complete(&self, flush_request_id: FlushRequestId) {
        let commit = CommitDataRequest {
            flush_request_id,
            ..Default::default()
        }
        .to_mojom();
        self.with_producer_host(move |host| host.commit_data(commit, Box::new(|| {})));
    }

    fn notify_data_source_started(&self, instance_id: DataSourceInstanceId) {
        let callback = self.ds_start_callbacks.borrow_mut().remove(&instance_id);
        if let Some(callback) = callback {
            callback();
        }
    }

    fn notify_data_source_stopped(&self, instance_id: DataSourceInstanceId) {
        let callback = self.ds_stop_callbacks.borrow_mut().remove(&instance_id);
        if let Some(callback) = callback {
            callback();
        }
    }

    fn activate_triggers(&self, _names: &[String]) {
        panic!("ActivateTriggers is not implemented");
    }

    fn sync(&self, _callback: Box<dyn FnOnce()>) {
        panic!("Sync is not implemented");
    }
}

impl<M: SharedMemoryMapper + 'static> PerfettoProducerEndpoint for ProducerEndpointHandle<M>
where
    M::Mapping: 'static,
{
    fn disconnect(&self) {
        self.0.disconnect()
    }
    fn register_data_source(&self, descriptor: &DataSourceDescriptor) {
        self.0.register_data_source(descriptor)
    }
    fn update_data_source(&self, descriptor: &DataSourceDescriptor) {
        self.0.update_data_source(descriptor)
    }
    fn unregister_data_source(&self, name: &str) {
        self.0.unregister_data_source(name)
    }
    fn register_trace_writer(&self, writer_id: u32, target_buffer: u32) {
        self.0.register_trace_writer(writer_id, target_buffer)
    }
    fn unregister_trace_writer(&self, writer_id: u32) {
        self.0.unregister_trace_writer(writer_id)
    }
    fn commit_data(&self, commit: &CommitDataRequest, callback: Option<Box<dyn FnOnce()>>) {
        self.0.commit_data(commit, callback)
    }
    fn shared_memory(&self) -> Option<Rc<dyn SharedMemory>> {
        self.0.shared_memory()
    }
    fn shared_buffer_page_size_kb(&self) -> usize {
        self.0.shared_buffer_page_size_kb()
    }
    fn create_trace_writer(
        &self,
        target_buffer: BufferId,
        policy: BufferExhaustedPolicy,
    ) -> Option<Box<dyn TraceWriter>> {
        self.0.create_trace_writer(target_buffer, policy)
    }
    fn maybe_shared_memory_arbiter(&self) -> Option<Rc<dyn SharedMemoryArbiter>> {
        self.0.maybe_shared_memory_arbiter()
    }
    fn is_shmem_provided_by_producer(&self) -> bool {
        self.0.is_shmem_provided_by_producer()
    }
    fn notify_flush_complete(&self, flush_request_id: FlushRequestId) {
        self.0.notify_flush_complete(flush_request_id)
    }
    fn notify_data_source_started(&self, instance_id: DataSourceInstanceId) {
        self.0.notify_data_source_started(instance_id)
    }
    fn notify_data_source_stopped(&self, instance_id: DataSourceInstanceId) {
        self.0.notify_data_source_stopped(instance_id)
    }
    fn activate_triggers(&self, names: &[String]) {
        self.0.activate_triggers(names)
    }
    fn sync(&self, callback: Box<dyn FnOnce()>) {
        self.0.sync(callback)
    }
}

/// The receiver target of a `TracingSessionClient`. Like [`ProducerClientTarget`],
/// it holds only a weak reference.
struct SessionClientTarget(Weak<ConsumerEndpoint>);

impl mojom::TracingSessionClient for SessionClientTarget {
    fn on_tracing_enabled(&self) {
        if let Some(endpoint) = self.0.upgrade() {
            endpoint.handle_on_tracing_enabled();
        }
    }
    fn on_tracing_disabled(&self, tracing_succeeded: bool) {
        if let Some(endpoint) = self.0.upgrade() {
            endpoint.handle_on_tracing_disabled(tracing_succeeded);
        }
    }
}

/// The receiver target of a `DataPipeDrainer::Client`.
struct DrainerClientTarget(Weak<ConsumerEndpoint>);

impl DataPipeDrainerClient for DrainerClientTarget {
    fn on_data_available(&self, data: &[u8]) {
        if let Some(endpoint) = self.0.upgrade() {
            endpoint.handle_on_data_available(data);
        }
    }
    fn on_data_complete(&self) {
        if let Some(endpoint) = self.0.upgrade() {
            endpoint.handle_on_data_complete();
        }
    }
}

/// A callback that runs with `default` if it is dropped without running:
/// `mojo::WrapCallbackWithDefaultInvokeIfNotRun`.
struct DefaultInvokeIfNotRun<T: Copy + 'static> {
    callback: Option<Box<dyn FnOnce(T)>>,
    default: T,
}

impl<T: Copy + 'static> Drop for DefaultInvokeIfNotRun<T> {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            callback(self.default);
        }
    }
}

fn wrap_with_default_invoke_if_not_run<T: Copy + 'static>(
    callback: Box<dyn FnOnce(T)>,
    default: T,
) -> Box<dyn FnOnce(T)> {
    let mut guard = DefaultInvokeIfNotRun {
        callback: Some(callback),
        default,
    };
    Box::new(move |value| {
        if let Some(callback) = guard.callback.take() {
            callback(value);
        }
    })
}

/// The buffer size that `GetTraceStats` synthesizes: `size_kb() * 1024`. In the
/// C++ the product is a `uint32_t` (`size_kb` is one), so it wraps at 32 bits
/// before it is widened to the 64-bit size.
fn synthesized_buffer_size_bytes(size_kb: u32) -> u64 {
    u64::from(size_kb.wrapping_mul(1024))
}

/// `ConsumerEndpoint`: the endpoint of one consumer connection. The C++ class
/// implements Perfetto's `ConsumerEndpoint`, the `TracingSessionClient` and the
/// `DataPipeDrainer::Client`. The trait is implemented on the handle the muxer
/// owns, see [`ConsumerEndpointHandle`].
pub struct ConsumerEndpoint {
    weak_self: Weak<ConsumerEndpoint>,
    deps: Rc<dyn BackendDependencies>,
    task_queue: Rc<TaskQueue>,
    consumer: RefCell<Option<Rc<dyn Consumer>>>,
    consumer_host: RefCell<Option<Remote<dyn mojom::ConsumerHost>>>,
    tracing_session_host: RefCell<Option<Remote<dyn mojom::TracingSessionHost>>>,
    tracing_session_client: RefCell<Option<Receiver<dyn mojom::TracingSessionClient>>>,
    drainer: RefCell<Option<Box<dyn DataPipeDrainer>>>,
    trace_config: RefCell<TraceConfig>,
    output_file: RefCell<Option<std::fs::File>>,
    tokenizer: RefCell<Option<TracePacketTokenizer>>,
    tracing_failed: Cell<bool>,
    read_buffers_complete: Cell<bool>,
    trace_data_complete: Cell<bool>,
    observed_events_mask: Cell<u32>,
    weak_factory: WeakPtrFactory<ConsumerEndpoint>,
}

impl ConsumerEndpoint {
    /// `ConsumerEndpoint(consumer, task_runner)`.
    fn new(
        deps: Rc<dyn BackendDependencies>,
        consumer: Rc<dyn Consumer>,
        task_queue: Rc<TaskQueue>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            deps,
            task_queue,
            consumer: RefCell::new(Some(consumer)),
            consumer_host: RefCell::new(None),
            tracing_session_host: RefCell::new(None),
            tracing_session_client: RefCell::new(None),
            drainer: RefCell::new(None),
            trace_config: RefCell::new(TraceConfig::default()),
            output_file: RefCell::new(None),
            tokenizer: RefCell::new(None),
            tracing_failed: Cell::new(false),
            read_buffers_complete: Cell::new(false),
            trace_data_complete: Cell::new(false),
            observed_events_mask: Cell::new(0),
            weak_factory: WeakPtrFactory::new(weak.clone()),
        })
    }

    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> WeakPtr<ConsumerEndpoint> {
        self.weak_factory.get_weak_ptr()
    }

    /// The consumer, if it is set.
    fn consumer(&self) -> Option<Rc<dyn Consumer>> {
        self.consumer.borrow().clone()
    }

    /// A weak reference to this endpoint, for the callbacks of the mojo calls.
    fn weak(&self) -> WeakPtr<ConsumerEndpoint> {
        self.get_weak_ptr()
    }

    /// `StartTracing()`.
    fn start_tracing(&self) {
        self.tracing_failed.set(false);
        // An unbound consumer host drops the messages, as the unbound
        // `mojo::Remote` of the C++ code does. The pipes are still made.
        let (host_remote, host_receiver) =
            bindings::pipe::<dyn mojom::TracingSessionHost>(&self.task_queue);
        let (client_remote, client_receiver) =
            bindings::pipe::<dyn mojom::TracingSessionClient>(&self.task_queue);
        let target: Rc<dyn mojom::TracingSessionClient> =
            Rc::new(SessionClientTarget(self.weak_self.clone()));
        *self.tracing_session_host.borrow_mut() = Some(host_remote.bind());
        *self.tracing_session_client.borrow_mut() = Some(client_receiver.bind(target));
        let config = self.trace_config.borrow().to_mojom();
        let output_file = self
            .output_file
            .borrow_mut()
            .take()
            .map(|file| self.deps.output_file_to_mojom(file));
        if let Some(consumer_host) = self.consumer_host.borrow().as_ref() {
            consumer_host.call(move |host| {
                host.enable_tracing(host_receiver, client_remote, config, output_file);
            });
        }
        self.set_session_disconnect_handlers();
    }

    /// `set_disconnect_handler(OnTracingFailed)` on both the session host and the
    /// session client.
    fn set_session_disconnect_handlers(&self) {
        let weak = self.weak();
        if let Some(host) = self.tracing_session_host.borrow().as_ref() {
            host.set_disconnect_handler(move || {
                if let Some(endpoint) = weak.upgrade() {
                    endpoint.on_tracing_failed();
                }
            });
        }
        let weak = self.weak();
        if let Some(client) = self.tracing_session_client.borrow().as_ref() {
            client.set_disconnect_handler(move || {
                if let Some(endpoint) = weak.upgrade() {
                    endpoint.on_tracing_failed();
                }
            });
        }
    }

    /// Sends a message to the session host, if it is bound.
    fn with_session_host(
        &self,
        send: impl FnOnce(&(dyn mojom::TracingSessionHost + 'static)) + 'static,
    ) {
        if let Some(host) = self.tracing_session_host.borrow().as_ref() {
            host.call(send);
        }
    }

    /// `OnTracingFailed()`: drops the session and reports the failure to the
    /// consumer, which may drop the endpoint.
    fn on_tracing_failed(&self) {
        self.tracing_failed.set(true);
        *self.tracing_session_host.borrow_mut() = None;
        *self.tracing_session_client.borrow_mut() = None;
        *self.drainer.borrow_mut() = None;
        *self.tokenizer.borrow_mut() = None;
        let consumer = self.consumer.borrow_mut().take();
        if let Some(consumer) = consumer {
            consumer.on_disconnect();
        }
    }

    /// `OnReadBuffersComplete()`.
    fn on_read_buffers_complete(&self) {
        self.read_buffers_complete.set(true);
        self.maybe_finish_trace_data();
    }

    /// `MaybeFinishTraceData()`: the last (empty) trace data goes to the consumer
    /// once both the buffers and the data are read.
    fn maybe_finish_trace_data(&self) {
        if !self.read_buffers_complete.get() || !self.trace_data_complete.get() {
            return;
        }
        if let Some(consumer) = self.consumer() {
            consumer.on_trace_data(Vec::new(), false);
        }
    }

    fn handle_on_tracing_enabled(&self) {
        let types = self.deps.observable_event_types();
        let mask = self.observed_events_mask.get();
        // The C++ does not wire up the full data source state yet. For now Perfetto only
        // needs to know that all data sources have started.
        if mask & (types.all_data_sources_started | types.data_sources_instances) != 0 {
            let events = ObservableEvents {
                instance_state_changes: vec![DataSourceInstanceState::Started],
                all_data_sources_started: Some(true),
            };
            if let Some(consumer) = self.consumer() {
                consumer.on_observable_events(&events);
            }
        }
    }

    fn handle_on_tracing_disabled(&self, tracing_succeeded: bool) {
        let types = self.deps.observable_event_types();
        // The C++ does not wire up the full data source state yet. For now Perfetto only
        // needs to know that all data sources have stopped.
        if self.observed_events_mask.get() & types.data_sources_instances != 0 {
            let events = ObservableEvents {
                instance_state_changes: vec![DataSourceInstanceState::Stopped],
                all_data_sources_started: None,
            };
            if let Some(consumer) = self.consumer() {
                consumer.on_observable_events(&events);
            }
        }
        if let Some(consumer) = self.consumer() {
            let error = if tracing_succeeded && !self.tracing_failed.get() {
                ""
            } else {
                ERROR_TRACING_FAILED
            };
            consumer.on_tracing_disabled(error);
        }
    }

    /// `OnDataAvailable(data)`.
    fn handle_on_data_available(&self, data: &[u8]) {
        let packets = {
            let mut tokenizer = self.tokenizer.borrow_mut();
            // Protobuf-format data when there is a tokenizer.
            tokenizer.as_mut().map(|tokenizer| tokenizer.parse(data))
        };
        match packets {
            Some(packets) => {
                if !packets.is_empty() {
                    if let Some(consumer) = self.consumer() {
                        consumer.on_trace_data(packets, true);
                    }
                }
            }
            None => {
                // Legacy JSON-format data.
                let mut packet = TracePacket::default();
                packet.add_slice(data);
                if let Some(consumer) = self.consumer() {
                    consumer.on_trace_data(vec![packet], true);
                }
            }
        }
    }

    /// `OnDataComplete()`.
    fn handle_on_data_complete(&self) {
        {
            let mut tokenizer = self.tokenizer.borrow_mut();
            if let Some(tokenizer) = tokenizer.as_ref() {
                debug_assert!(!tokenizer.has_more());
            }
            *tokenizer = None;
        }
        self.trace_data_complete.set(true);
        self.maybe_finish_trace_data();
    }

    /// `BindConnection(consumer_host_remote)`.
    fn bind_connection(&self, consumer_host_remote: PendingRemote<dyn mojom::ConsumerHost>) {
        let consumer_host = consumer_host_remote.bind();
        // `consumer_host_.reset_on_disconnect()`: when the service goes away the
        // host is unbound, so the calls that check it answer at once.
        let weak = self.weak();
        consumer_host.set_disconnect_handler(move || {
            if let Some(endpoint) = weak.upgrade() {
                let host = endpoint.consumer_host.borrow_mut().take();
                drop(host);
            }
        });
        *self.consumer_host.borrow_mut() = Some(consumer_host);
        if let Some(consumer) = self.consumer() {
            consumer.on_connect();
        }
    }
}

/// The handle that the muxer owns for one consumer endpoint. Dropping it is the
/// C++ destructor: the consumer is told that it is disconnected.
pub struct ConsumerEndpointHandle(Rc<ConsumerEndpoint>);

impl Drop for ConsumerEndpointHandle {
    /// `~ConsumerEndpoint()`.
    fn drop(&mut self) {
        let consumer = self.0.consumer.borrow_mut().take();
        if let Some(consumer) = consumer {
            consumer.on_disconnect();
        }
    }
}

impl PerfettoConsumerEndpoint for ConsumerEndpointHandle {
    fn enable_tracing(&self, trace_config: TraceConfig, file: Option<std::fs::File>) {
        let endpoint = &self.0;
        let deferred = endpoint.deps.deferred_start(&trace_config);
        *endpoint.trace_config.borrow_mut() = trace_config;
        *endpoint.output_file.borrow_mut() = file;
        if !deferred {
            endpoint.start_tracing();
        }
    }

    fn change_trace_config(&self, trace_config: TraceConfig) {
        *self.0.trace_config.borrow_mut() = trace_config.clone();
        let config = trace_config.to_mojom();
        self.0
            .with_session_host(move |host| host.change_trace_config(config));
    }

    fn start_tracing(&self) {
        self.0.start_tracing();
    }

    fn disable_tracing(&self) {
        self.0.with_session_host(|host| host.disable_tracing());
    }

    fn flush(&self, timeout_ms: u32, callback: Box<dyn FnOnce(bool)>) {
        // If the session host disconnects (or is reset) before replying, the
        // response is dropped; report the flush as failed in that case.
        if self.0.tracing_session_host.borrow().is_none() {
            callback(false);
            return;
        }
        let timeout = TimeDelta::from_millis(i64::from(timeout_ms));
        let callback = wrap_with_default_invoke_if_not_run(callback, false);
        self.0
            .with_session_host(move |host| host.flush(timeout, callback));
    }

    fn read_buffers(&self) {
        let endpoint = &self.0;
        if endpoint.tracing_session_host.borrow().is_none()
            || endpoint.tracing_session_client.borrow().is_none()
        {
            endpoint.on_tracing_failed();
            return;
        }
        let Some((producer_handle, consumer_handle)) =
            endpoint.deps.data_pipes().create_data_pipe()
        else {
            endpoint.on_tracing_failed();
            return;
        };
        let target: Rc<dyn DataPipeDrainerClient> =
            Rc::new(DrainerClientTarget(endpoint.weak_self.clone()));
        let drainer = endpoint.deps.data_pipes().drain(consumer_handle, target);
        *endpoint.drainer.borrow_mut() = Some(drainer);
        endpoint.trace_data_complete.set(false);
        endpoint.read_buffers_complete.set(false);

        // Convert to legacy JSON if needed.
        // The `json_agent_label_filter` of the Chrome config is not in the stand-in
        // of `services_tracing_s4`, so the filter sent is the proto default, "".
        let convert_to_legacy_json = endpoint
            .trace_config
            .borrow()
            .data_sources
            .iter()
            .any(|data_source| data_source.config.chrome_config.convert_to_legacy_json);
        if convert_to_legacy_json {
            let label_filter = String::new();
            let weak = endpoint.weak();
            endpoint.with_session_host(move |host| {
                host.disable_tracing_and_emit_json(
                    label_filter,
                    producer_handle,
                    Box::new(move || {
                        if let Some(endpoint) = weak.upgrade() {
                            endpoint.on_read_buffers_complete();
                        }
                    }),
                );
            });
            return;
        }

        *endpoint.tokenizer.borrow_mut() = Some(TracePacketTokenizer::new());
        let weak = endpoint.weak();
        endpoint.with_session_host(move |host| {
            host.read_buffers(
                producer_handle,
                Box::new(move || {
                    if let Some(endpoint) = weak.upgrade() {
                        endpoint.on_read_buffers_complete();
                    }
                }),
            );
        });
    }

    fn free_buffers(&self) {
        let endpoint = &self.0;
        *endpoint.tracing_session_host.borrow_mut() = None;
        *endpoint.tracing_session_client.borrow_mut() = None;
        *endpoint.drainer.borrow_mut() = None;
        *endpoint.tokenizer.borrow_mut() = None;
    }

    /// `NOTREACHED() << "Detaching session not supported"`.
    fn detach(&self, _key: &str) {
        panic!("Detaching session not supported");
    }

    /// `NOTREACHED() << "Attaching session not supported"`.
    fn attach(&self, _key: &str) {
        panic!("Attaching session not supported");
    }

    fn get_trace_stats(&self) {
        let weak = self.0.weak();
        self.0.with_session_host(move |host| {
            host.request_buffer_usage(Box::new(move |success, percent_full, data_loss| {
                let Some(endpoint) = weak.upgrade() else {
                    return;
                };
                // Since we only get a few basic stats from the service, synthesize
                // just enough trace statistics to be able to show a buffer usage
                // indicator.
                let buffer_size = endpoint
                    .trace_config
                    .borrow()
                    .buffers
                    .first()
                    .map_or(0, |buffer| synthesized_buffer_size_bytes(buffer.size_kb));
                let mut stats = TraceStats::default();
                if success && buffer_size != 0 {
                    // The C++ converts the 64-bit size to float for the product.
                    let bytes_written = (percent_full * (buffer_size as f32)) as u64;
                    stats.buffer_stats.push(BufferStats {
                        buffer_size,
                        bytes_written,
                        trace_writer_packet_loss: data_loss.then_some(1),
                    });
                }
                if let Some(consumer) = endpoint.consumer() {
                    consumer.on_trace_stats(success, &stats);
                }
            }));
        });
    }

    fn observe_events(&self, events_mask: u32) {
        let types = self.0.deps.observable_event_types();
        debug_assert!(
            events_mask & !(types.data_sources_instances | types.all_data_sources_started) == 0
        );
        self.0.observed_events_mask.set(events_mask);
    }

    fn query_service_state(&self, callback: Box<dyn FnOnce(bool, TracingServiceState)>) {
        if self.0.consumer_host.borrow().is_none() {
            callback(false, TracingServiceState::default());
            return;
        }
        let parser = self.0.deps.service_state_parser();
        if let Some(consumer_host) = self.0.consumer_host.borrow().as_ref() {
            consumer_host.call(move |host| {
                host.query_service_state(Box::new(move |success, service_state_data: Vec<u8>| {
                    let parsed = if success {
                        parser.parse(&service_state_data)
                    } else {
                        None
                    };
                    let success = parsed.is_some();
                    callback(success, parsed.unwrap_or_default());
                }));
            });
        }
    }

    /// `NOTREACHED()`: capabilities are not implemented.
    fn query_capabilities(&self) {
        panic!("QueryCapabilities is not implemented");
    }

    /// `NOTREACHED()`: saving a trace for a bug report is not implemented.
    fn save_trace_for_bugreport(&self) {
        panic!("SaveTraceForBugreport is not implemented");
    }

    fn clone_session(&self, unique_session_name: &str) {
        let endpoint = &self.0;
        let parsed = Token::from_string(unique_session_name)
            .and_then(|token| UnguessableToken::deserialize(token.high, token.low).map(|_| token));
        let Some(uuid) = parsed else {
            if let Some(consumer) = endpoint.consumer() {
                consumer.on_session_cloned(&OnSessionClonedArgs {
                    success: false,
                    error: "Session name is not an UnguessableToken".to_string(),
                    uuid: (0, 0),
                });
            }
            return;
        };
        let (host_remote, host_receiver) =
            bindings::pipe::<dyn mojom::TracingSessionHost>(&endpoint.task_queue);
        let (client_remote, client_receiver) =
            bindings::pipe::<dyn mojom::TracingSessionClient>(&endpoint.task_queue);
        let target: Rc<dyn mojom::TracingSessionClient> =
            Rc::new(SessionClientTarget(endpoint.weak_self.clone()));
        *endpoint.tracing_session_host.borrow_mut() = Some(host_remote.bind());
        *endpoint.tracing_session_client.borrow_mut() = Some(client_receiver.bind(target));
        let weak = endpoint.weak();
        if let Some(consumer_host) = endpoint.consumer_host.borrow().as_ref() {
            consumer_host.call(move |host| {
                host.clone_session(
                    host_receiver,
                    client_remote,
                    MojomUnguessableToken {
                        high: uuid.high,
                        low: uuid.low,
                    },
                    Box::new(move |success, error, token: MojomToken| {
                        let Some(endpoint) = weak.upgrade() else {
                            return;
                        };
                        if let Some(consumer) = endpoint.consumer() {
                            consumer.on_session_cloned(&OnSessionClonedArgs {
                                success,
                                error,
                                uuid: (token.high, token.low),
                            });
                        }
                    }),
                );
            });
        }
        self.0.set_session_disconnect_handlers();
    }
}

/// `ConnectConsumerArgs` and `ConnectProducerArgs`.
pub struct ConnectConsumerArgs {
    pub consumer: Rc<dyn Consumer>,
    pub task_queue: Rc<TaskQueue>,
}

/// `ConnectProducerArgs`.
pub struct ConnectProducerArgs {
    pub producer_name: String,
    pub producer: Weak<dyn Producer>,
    pub task_queue: Rc<TaskQueue>,
    pub shmem_size_hint_bytes: u32,
    pub shmem_page_size_hint_bytes: u32,
    pub use_producer_provided_smb: bool,
}

/// `PerfettoTracingBackend`.
pub struct PerfettoTracingBackend<M: SharedMemoryMapper + 'static>
where
    M::Mapping: 'static,
{
    weak_self: Weak<PerfettoTracingBackend<M>>,
    deps: Rc<dyn BackendDependencies>,
    muxer_task_queue: RefCell<Option<Rc<TaskQueue>>>,
    perfetto_service: RefCell<Option<PendingRemote<dyn mojom::PerfettoService>>>,
    consumer_connection_task_queue: RefCell<Option<Rc<TaskQueue>>>,
    consumer_connection_factory: Cell<Option<ConsumerConnectionFactory>>,
    pending_consumer_endpoint: RefCell<Option<WeakPtr<ConsumerEndpoint>>>,
    producer_endpoint: RefCell<Option<WeakPtr<ProducerEndpoint<M>>>>,
}

/// `PerfettoTracingBackend::ConsumerConnectionFactory`: the tracing service
/// that a consumer connects to.
pub type ConsumerConnectionFactory = fn() -> Rc<dyn tracing_service_mojom::TracingService>;

impl<M: SharedMemoryMapper + 'static> PerfettoTracingBackend<M>
where
    M::Mapping: 'static,
{
    /// `PerfettoTracingBackend()`.
    pub fn new(deps: Rc<dyn BackendDependencies>) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            deps,
            muxer_task_queue: RefCell::new(None),
            perfetto_service: RefCell::new(None),
            consumer_connection_task_queue: RefCell::new(None),
            consumer_connection_factory: Cell::new(None),
            pending_consumer_endpoint: RefCell::new(None),
            producer_endpoint: RefCell::new(None),
        })
    }

    /// `OnProducerConnected(perfetto_service)`. Can be called from any thread in
    /// C++; here it is called on the muxer's thread.
    pub fn on_producer_connected(
        &self,
        perfetto_service: PendingRemote<dyn mojom::PerfettoService>,
    ) {
        let task_queue = self.muxer_task_queue.borrow().clone();
        *self.perfetto_service.borrow_mut() = Some(perfetto_service);
        if let Some(task_queue) = task_queue {
            let weak = self.weak_self.clone();
            task_queue.post(move || {
                if let Some(backend) = weak.upgrade() {
                    backend.bind_producer_connection_if_necessary();
                }
            });
        }
    }

    /// `SetConsumerConnectionFactory(factory, task_runner)`.
    pub fn set_consumer_connection_factory(
        &self,
        factory: ConsumerConnectionFactory,
        task_queue: Rc<TaskQueue>,
    ) {
        self.consumer_connection_factory.set(Some(factory));
        *self.consumer_connection_task_queue.borrow_mut() = Some(task_queue.clone());
        let pending = self.pending_consumer_endpoint.borrow_mut().take();
        if let Some(pending) = pending {
            let weak = self.weak_self.clone();
            task_queue.post(move || {
                if let Some(backend) = weak.upgrade() {
                    backend.create_consumer_connection(pending);
                }
            });
        }
    }

    /// `DetachFromMuxerSequence()`. The C++ only resets the sequence checks, and
    /// those are left out here.
    pub fn detach_from_muxer_sequence(&self) {}

    /// `ConnectConsumer(args)`.
    pub fn connect_consumer(&self, args: ConnectConsumerArgs) -> Box<dyn PerfettoConsumerEndpoint> {
        let endpoint =
            ConsumerEndpoint::new(self.deps.clone(), args.consumer, args.task_queue.clone());
        let weak = endpoint.get_weak_ptr();
        let task_queue = {
            let mut muxer = self.muxer_task_queue.borrow_mut();
            debug_assert!(muxer
                .as_ref()
                .is_none_or(|queue| Rc::ptr_eq(queue, &args.task_queue)));
            *muxer = Some(args.task_queue.clone());
            let consumer_queue = self.consumer_connection_task_queue.borrow().clone();
            if consumer_queue.is_none() {
                assert!(self.pending_consumer_endpoint.borrow().is_none());
                *self.pending_consumer_endpoint.borrow_mut() = Some(weak.clone());
            }
            consumer_queue
        };
        if let Some(task_queue) = task_queue {
            let weak_backend = self.weak_self.clone();
            task_queue.post(move || {
                if let Some(backend) = weak_backend.upgrade() {
                    backend.create_consumer_connection(weak);
                }
            });
        }
        Box::new(ConsumerEndpointHandle(endpoint))
    }

    /// `ConnectProducer(args)`.
    pub fn connect_producer(&self, args: ConnectProducerArgs) -> Box<dyn PerfettoProducerEndpoint> {
        let deps = self.deps.clone();
        let arbiter_factory = deps.arbiter_factory();
        let mut shmem_size_hint = args.shmem_size_hint_bytes;
        let mut shmem_page_size_hint = args.shmem_page_size_hint_bytes;
        if shmem_size_hint == 0 {
            shmem_size_hint = deps.shared_memory_size_bytes() as u32;
        }
        if shmem_page_size_hint == 0 {
            shmem_page_size_hint = deps.smb_page_size_bytes() as u32;
        }

        let mut shm: Option<Rc<ChromeBaseSharedMemory<M>>> = None;
        let mut arbiter: Option<Rc<dyn SharedMemoryArbiter>> = None;
        if args.use_producer_provided_smb {
            let mut unsafe_shm: Option<UnsafeSharedMemoryRegion> = None;
            if let Some(region) = deps.trace_buffer_region() {
                if region.is_valid() {
                    debug_assert_eq!(shmem_size_hint as usize, region.size());
                    unsafe_shm = Some(region);
                }
            }
            let unsafe_shm = match unsafe_shm {
                Some(region) => region,
                None => M::create_region(shmem_size_hint as usize),
            };
            let memory = Rc::new(ChromeBaseSharedMemory::<M>::from_region(unsafe_shm));
            let memory_dyn: Rc<dyn SharedMemory> = memory.clone();
            arbiter = Some(arbiter_factory.create_unbound_instance(
                memory_dyn,
                shmem_page_size_hint as usize,
                ShmemMode::Default,
            ));
            shm = Some(memory);
        }

        let endpoint = ProducerEndpoint::<M>::new(
            deps,
            arbiter_factory,
            args.producer,
            shmem_page_size_hint as usize,
            shmem_size_hint as usize,
            shm,
            arbiter,
        );
        {
            let mut muxer = self.muxer_task_queue.borrow_mut();
            debug_assert!(muxer
                .as_ref()
                .is_none_or(|queue| Rc::ptr_eq(queue, &args.task_queue)));
            *muxer = Some(args.task_queue.clone());
        }
        *self.producer_endpoint.borrow_mut() = Some(endpoint.get_weak_ptr());

        // Return the ProducerEndpoint to the tracing muxer, and then call
        // BindProducerConnectionIfNecessary().
        let weak = self.weak_self.clone();
        args.task_queue.post(move || {
            if let Some(backend) = weak.upgrade() {
                backend.bind_producer_connection_if_necessary();
            }
        });
        Box::new(ProducerEndpointHandle(endpoint))
    }

    /// `BindProducerConnectionIfNecessary()`.
    fn bind_producer_connection_if_necessary(&self) {
        // Check service existence first, so that the endpoint is not bound before
        // the service is known.
        if self.perfetto_service.borrow().is_none() {
            return;
        }
        let Some(endpoint) = self
            .producer_endpoint
            .borrow()
            .as_ref()
            .and_then(WeakPtr::upgrade)
        else {
            return;
        };
        if endpoint.is_connected() {
            endpoint.on_mojo_disconnect();
            // The disconnect invalidates the pointers, so the endpoint may be gone.
            let still_there = self
                .producer_endpoint
                .borrow()
                .as_ref()
                .and_then(WeakPtr::upgrade);
            if still_there.is_none() {
                return;
            }
        }
        let task_queue = self.muxer_task_queue.borrow().clone();
        let perfetto_service = self.perfetto_service.borrow_mut().take();
        if let (Some(task_queue), Some(perfetto_service)) = (task_queue, perfetto_service) {
            endpoint.bind_connection(task_queue, perfetto_service);
        }
    }

    /// `CreateConsumerConnection(consumer_endpoint)`: asks the factory's service
    /// for a consumer host, and binds it to the endpoint on the muxer's queue.
    fn create_consumer_connection(&self, consumer_endpoint: WeakPtr<ConsumerEndpoint>) {
        let factory = self.consumer_connection_factory.get();
        let consumer_queue = self.consumer_connection_task_queue.borrow().clone();
        let muxer_queue = self.muxer_task_queue.borrow().clone();
        let (Some(factory), Some(consumer_queue), Some(muxer_queue)) =
            (factory, consumer_queue, muxer_queue)
        else {
            return;
        };
        let (consumer_host_remote, consumer_host_receiver) =
            bindings::pipe::<dyn mojom::ConsumerHost>(&consumer_queue);
        let tracing_service = factory();
        tracing_service.bind_consumer_host(consumer_host_receiver);
        muxer_queue.post(move || {
            if let Some(endpoint) = consumer_endpoint.upgrade() {
                endpoint.bind_connection(consumer_host_remote);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `InvalidateWeakPtrs()`: the pointers given out before it stop working, and
    /// a pointer made after it works.
    #[test]
    fn invalidate_stops_old_weak_pointers_only() {
        let target = Rc::new(5_u32);
        let factory = WeakPtrFactory::new(Rc::downgrade(&target));
        let before = factory.get_weak_ptr();
        assert_eq!(before.upgrade().as_deref(), Some(&5));
        factory.invalidate();
        assert!(before.upgrade().is_none());
        let after = factory.get_weak_ptr();
        assert_eq!(after.upgrade().as_deref(), Some(&5));
        drop(target);
        assert!(after.upgrade().is_none());
    }

    /// The synthesized buffer size is computed in 32 bits, as in the C++.
    #[test]
    fn buffer_size_wraps_at_32_bits_like_the_cpp() {
        assert_eq!(synthesized_buffer_size_bytes(0), 0);
        assert_eq!(synthesized_buffer_size_bytes(4), 4096);
        // 2^22 KB is 2^32 bytes: the 32-bit product wraps to zero.
        assert_eq!(synthesized_buffer_size_bytes(1 << 22), 0);
        assert_eq!(synthesized_buffer_size_bytes((1 << 22) + 1), 1024);
        assert_eq!(synthesized_buffer_size_bytes(u32::MAX), 4_294_966_272);
    }

    /// Only the dependencies that the backend calls get a value. The tests
    /// below do not call the others.
    struct NoDeps;

    impl BackendDependencies for NoDeps {
        fn arbiter_factory(&self) -> Rc<dyn SharedMemoryArbiterFactory> {
            unreachable!("not used by this test")
        }
        fn data_pipes(&self) -> Rc<dyn MojoDataPipes> {
            unreachable!("not used by this test")
        }
        fn service_state_parser(&self) -> Rc<dyn TracingServiceStateParser> {
            unreachable!("not used by this test")
        }
        fn shared_memory_size_bytes(&self) -> i32 {
            unreachable!("not used by this test")
        }
        fn smb_page_size_bytes(&self) -> i32 {
            unreachable!("not used by this test")
        }
        fn trace_buffer_region(&self) -> Option<UnsafeSharedMemoryRegion> {
            unreachable!("not used by this test")
        }
        fn observable_event_types(&self) -> ObservableEventTypes {
            unreachable!("not used by this test")
        }
        fn shared_memory_region_to_mojom(
            &self,
            _region: UnsafeSharedMemoryRegion,
        ) -> MojomUnsafeSharedMemoryRegion {
            unreachable!("not used by this test")
        }
        fn output_file_to_mojom(&self, _file: std::fs::File) -> MojomFile {
            unreachable!("not used by this test")
        }
        fn report_bad_message(&self, _reason: &str) {
            unreachable!("not used by this test")
        }
        fn deferred_start(&self, _config: &TraceConfig) -> bool {
            unreachable!("not used by this test")
        }
    }

    /// A consumer that counts the connection and the disconnection.
    #[derive(Default)]
    struct CountingConsumer {
        connects: Cell<u32>,
        disconnects: Cell<u32>,
    }

    impl Consumer for CountingConsumer {
        fn on_connect(&self) {
            self.connects.set(self.connects.get() + 1);
        }
        fn on_disconnect(&self) {
            self.disconnects.set(self.disconnects.get() + 1);
        }
        fn on_tracing_disabled(&self, _error: &str) {
            unreachable!("not used by this test")
        }
        fn on_trace_data(&self, _packets: Vec<TracePacket>, _has_more: bool) {
            unreachable!("not used by this test")
        }
        fn on_observable_events(&self, _events: &ObservableEvents) {
            unreachable!("not used by this test")
        }
        fn on_trace_stats(&self, _success: bool, _stats: &TraceStats) {
            unreachable!("not used by this test")
        }
        fn on_session_cloned(&self, _args: &OnSessionClonedArgs) {
            unreachable!("not used by this test")
        }
    }

    /// Once the service has dropped the consumer host, `QueryServiceState`
    /// answers at once with failure, as the C++ does after `reset_on_disconnect`.
    #[test]
    fn query_service_state_fails_at_once_after_the_consumer_host_is_gone() {
        let queue = Rc::new(TaskQueue::default());
        let consumer = Rc::new(CountingConsumer::default());
        let deps: Rc<dyn BackendDependencies> = Rc::new(NoDeps);
        let endpoint = ConsumerEndpoint::new(deps, consumer.clone(), queue.clone());
        let (remote, receiver) = bindings::pipe::<dyn mojom::ConsumerHost>(&queue);
        endpoint.bind_connection(remote);
        assert_eq!(consumer.connects.get(), 1);

        // The service goes away.
        drop(receiver);
        queue.run_until_idle();

        let answer = Rc::new(RefCell::new(None));
        let sink = answer.clone();
        let handle = ConsumerEndpointHandle(endpoint);
        handle.query_service_state(Box::new(move |success, _state| {
            *sink.borrow_mut() = Some(success);
        }));
        assert_eq!(*answer.borrow(), Some(false));
        assert_eq!(consumer.disconnects.get(), 0);
    }
}
