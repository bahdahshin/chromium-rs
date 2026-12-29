// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of the Perfetto library that the code of this crate calls.
//!
//! Perfetto is a third-party library, and it is not in the source tree. Its
//! classes are traits here, and the types that the code only passes on are
//! plain structs. Each trait names the C++ class it stands for.
//!
//! Everything runs on one thread: the thread of the [`TaskQueue`] of the
//! muxer. The C++ thread checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`) are left
//! out for that reason.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use services_network_s5::tracing::public::cpp::perfetto::trace_packet_tokenizer::TracePacket;
use services_tracing_s4::perfetto::{DataSourceConfig, DataSourceDescriptor, TraceConfig};

use crate::commit_data_request_mojom_traits::CommitDataRequest;

/// `perfetto::DataSourceInstanceID`.
pub type DataSourceInstanceId = u64;
/// `perfetto::FlushRequestID`.
pub type FlushRequestId = u64;
/// `perfetto::BufferID`, a `uint16_t`.
pub type BufferId = u16;

/// `perfetto::SharedMemory`, as far as the producer uses it.
pub trait SharedMemory {
    /// `start()`: the mapped memory. Empty when it is not mapped.
    fn start(&self) -> &[u8];
    /// `size()`.
    fn size(&self) -> usize;
}

/// `perfetto::BufferExhaustedPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferExhaustedPolicy {
    /// `kStall`.
    Stall,
    /// `kDrop`.
    Drop,
}

/// `perfetto::SharedMemoryArbiter::ShmemMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShmemMode {
    /// `kDefault`.
    Default,
}

/// `perfetto::TraceWriter`, as far as the producer uses it.
pub trait TraceWriter {
    /// Ends the current packet and writes it. The packet is written by
    /// the caller through the trace writer's own API, which is not ported.
    fn flush(&self);
}

/// `perfetto::SharedMemoryArbiter`, as far as the producer uses it.
pub trait SharedMemoryArbiter {
    /// `TryShutdown()`: true if the arbiter has no live trace writers.
    fn try_shutdown(&self) -> bool;
    /// `BindToProducerEndpoint(endpoint, task_runner)`. The endpoint is the
    /// producer endpoint, which is held weakly.
    fn bind_to_producer_endpoint(
        &self,
        endpoint: Weak<dyn ProducerEndpoint>,
        task_queue: Rc<TaskQueue>,
    );
    /// `SetDirectSMBPatchingSupportedByService()`.
    fn set_direct_smb_patching_supported_by_service(&self);
    /// `CreateTraceWriter(target_buffer, policy)`.
    fn create_trace_writer(
        &self,
        target_buffer: BufferId,
        policy: BufferExhaustedPolicy,
    ) -> Box<dyn TraceWriter>;
}

/// `perfetto::SharedMemoryArbiter::CreateInstance` and
/// `CreateUnboundInstance`.
pub trait SharedMemoryArbiterFactory {
    /// `CreateInstance(shm, page_size, mode, producer, task_runner)`: an arbiter
    /// that is bound to the producer endpoint from the start.
    fn create_instance(
        &self,
        shm: Rc<dyn SharedMemory>,
        page_size_bytes: usize,
        mode: ShmemMode,
        producer: Weak<dyn ProducerEndpoint>,
        task_queue: Rc<TaskQueue>,
    ) -> Rc<dyn SharedMemoryArbiter>;
    /// `CreateUnboundInstance(shm, page_size, mode)`: an arbiter that is bound
    /// later with [`SharedMemoryArbiter::bind_to_producer_endpoint`].
    fn create_unbound_instance(
        &self,
        shm: Rc<dyn SharedMemory>,
        page_size_bytes: usize,
        mode: ShmemMode,
    ) -> Rc<dyn SharedMemoryArbiter>;
}

/// `perfetto::Producer`: the callbacks that the tracing service makes into a
/// producer.
pub trait Producer {
    /// `OnConnect()`.
    fn on_connect(&self);
    /// `OnDisconnect()`.
    fn on_disconnect(&self);
    /// `SetupDataSource(id, config)`.
    fn setup_data_source(&self, id: DataSourceInstanceId, config: &DataSourceConfig);
    /// `StartDataSource(id, config)`.
    fn start_data_source(&self, id: DataSourceInstanceId, config: &DataSourceConfig);
    /// `StopDataSource(id)`.
    fn stop_data_source(&self, id: DataSourceInstanceId);
    /// `OnTracingSetup()`.
    fn on_tracing_setup(&self);
    /// `Flush(id, data_source_ids, n, flags)`.
    fn flush(&self, id: FlushRequestId, data_source_ids: &[DataSourceInstanceId]);
    /// `ClearIncrementalState(data_source_ids, n)`.
    fn clear_incremental_state(&self, data_source_ids: &[DataSourceInstanceId]);
}

/// `perfetto::ProducerEndpoint`: the client side of a producer connection,
/// which the tracing muxer uses.
pub trait ProducerEndpoint {
    /// `Disconnect()`.
    fn disconnect(&self);
    /// `RegisterDataSource(descriptor)`.
    fn register_data_source(&self, descriptor: &DataSourceDescriptor);
    /// `UpdateDataSource(descriptor)`.
    fn update_data_source(&self, descriptor: &DataSourceDescriptor);
    /// `UnregisterDataSource(name)`.
    fn unregister_data_source(&self, name: &str);
    /// `RegisterTraceWriter(writer_id, target_buffer)`.
    fn register_trace_writer(&self, writer_id: u32, target_buffer: u32);
    /// `UnregisterTraceWriter(writer_id)`.
    fn unregister_trace_writer(&self, writer_id: u32);
    /// `CommitData(commit, callback)`. The callback may be absent.
    fn commit_data(&self, commit: &CommitDataRequest, callback: Option<Box<dyn FnOnce()>>);
    /// `shared_memory()`: the shared memory of the endpoint, if any.
    fn shared_memory(&self) -> Option<Rc<dyn SharedMemory>>;
    /// `shared_buffer_page_size_kb()`.
    fn shared_buffer_page_size_kb(&self) -> usize;
    /// `CreateTraceWriter(target_buffer, policy)`.
    fn create_trace_writer(
        &self,
        target_buffer: BufferId,
        policy: BufferExhaustedPolicy,
    ) -> Option<Box<dyn TraceWriter>>;
    /// `MaybeSharedMemoryArbiter()`.
    fn maybe_shared_memory_arbiter(&self) -> Option<Rc<dyn SharedMemoryArbiter>>;
    /// `IsShmemProvidedByProducer()`.
    fn is_shmem_provided_by_producer(&self) -> bool;
    /// `NotifyFlushComplete(flush_request_id)`.
    fn notify_flush_complete(&self, flush_request_id: FlushRequestId);
    /// `NotifyDataSourceStarted(instance_id)`.
    fn notify_data_source_started(&self, instance_id: DataSourceInstanceId);
    /// `NotifyDataSourceStopped(instance_id)`.
    fn notify_data_source_stopped(&self, instance_id: DataSourceInstanceId);
    /// `ActivateTriggers(names)`.
    fn activate_triggers(&self, names: &[String]);
    /// `Sync(callback)`.
    fn sync(&self, callback: Box<dyn FnOnce()>);
}

/// `perfetto::TracingService::ProducerEndpoint`: the service side of a
/// producer connection, which the producer host forwards to.
pub trait ServiceProducerEndpoint {
    /// `shared_memory()` is the memory that was passed to `connect_producer`:
    /// the service adopted it.
    fn shared_memory_adopted(&self) -> bool;
    /// `CommitData(commit, callback)`.
    fn commit_data(&self, commit: &CommitDataRequest, callback: Option<Box<dyn FnOnce()>>);
    /// `NotifyDataSourceStarted(id)`.
    fn notify_data_source_started(&self, id: DataSourceInstanceId);
    /// `NotifyDataSourceStopped(id)`.
    fn notify_data_source_stopped(&self, id: DataSourceInstanceId);
    /// `RegisterDataSource(descriptor)`.
    fn register_data_source(&self, descriptor: &DataSourceDescriptor);
    /// `UpdateDataSource(descriptor)`.
    fn update_data_source(&self, descriptor: &DataSourceDescriptor);
    /// `RegisterTraceWriter(writer_id, target_buffer)`.
    fn register_trace_writer(&self, writer_id: u32, target_buffer: u32);
    /// `UnregisterTraceWriter(writer_id)`.
    fn unregister_trace_writer(&self, writer_id: u32);
}

/// `perfetto::TracingService`, as far as the producer host uses it.
pub trait TracingService {
    /// `ConnectProducer(producer, identity, name, shm_size, in_process, mode,
    /// page_size, shm)`. The identity is uid 0 and no pid, and the producer is
    /// not in the process of the service, with the default scraping mode: the
    /// same as the C++ producer host passes.
    ///
    /// Returns `None` when the service denies the connection.
    fn connect_producer(
        &self,
        producer: Weak<dyn Producer>,
        name: &str,
        shm_size: usize,
        page_size_bytes: usize,
        shm: Rc<dyn SharedMemory>,
    ) -> Option<Box<dyn ServiceProducerEndpoint>>;
}

/// `perfetto::ObservableEvents::DataSourceInstanceState`, for the states that
/// the consumer endpoint sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataSourceInstanceState {
    /// `DATA_SOURCE_INSTANCE_STATE_STARTED`.
    Started,
    /// `DATA_SOURCE_INSTANCE_STATE_STOPPED`.
    Stopped,
}

/// `perfetto::ObservableEvents`, as far as the consumer endpoint sets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObservableEvents {
    /// `add_instance_state_changes()->set_state(...)`, one per entry.
    pub instance_state_changes: Vec<DataSourceInstanceState>,
    /// `set_all_data_sources_started(true)`, when set.
    pub all_data_sources_started: Option<bool>,
}

/// `perfetto::BufferStats`, as far as the consumer endpoint sets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BufferStats {
    pub buffer_size: u64,
    pub bytes_written: u64,
    /// `set_trace_writer_packet_loss(1)` when set.
    pub trace_writer_packet_loss: Option<u64>,
}

/// `perfetto::TraceStats`, as far as the consumer endpoint sets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraceStats {
    pub buffer_stats: Vec<BufferStats>,
}

/// `perfetto::TracingServiceState`. The C++ is a protobuf message, and the
/// contents of a state are not read here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TracingServiceState(pub Vec<u8>);

/// `TracingServiceState::ParseFromString`, which the protobuf library does.
pub trait TracingServiceStateParser {
    /// Returns the parsed state, or `None` if the bytes are not a valid
    /// message.
    fn parse(&self, data: &[u8]) -> Option<TracingServiceState>;
}

/// `perfetto::Consumer::OnSessionClonedArgs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnSessionClonedArgs {
    pub success: bool,
    pub error: String,
    /// `perfetto::base::Uuid`, as its high and low halves.
    pub uuid: (u64, u64),
}

/// `perfetto::Consumer`: the callbacks that the tracing service makes into a
/// consumer.
pub trait Consumer {
    /// `OnConnect()`.
    fn on_connect(&self);
    /// `OnDisconnect()`.
    fn on_disconnect(&self);
    /// `OnTracingDisabled(error)`. The error is empty on success.
    fn on_tracing_disabled(&self, error: &str);
    /// `OnTraceData(packets, has_more)`.
    fn on_trace_data(&self, packets: Vec<TracePacket>, has_more: bool);
    /// `OnObservableEvents(events)`.
    fn on_observable_events(&self, events: &ObservableEvents);
    /// `OnTraceStats(success, stats)`.
    fn on_trace_stats(&self, success: bool, stats: &TraceStats);
    /// `OnSessionCloned(args)`.
    fn on_session_cloned(&self, args: &OnSessionClonedArgs);
}

/// `perfetto::ConsumerEndpoint`: the client side of a consumer connection.
pub trait ConsumerEndpoint {
    /// `EnableTracing(config, file)`.
    fn enable_tracing(&self, trace_config: TraceConfig, file: Option<std::fs::File>);
    /// `ChangeTraceConfig(config)`.
    fn change_trace_config(&self, trace_config: TraceConfig);
    /// `StartTracing()`.
    fn start_tracing(&self);
    /// `DisableTracing()`.
    fn disable_tracing(&self);
    /// `Flush(timeout_ms, callback, flags)`.
    fn flush(&self, timeout_ms: u32, callback: Box<dyn FnOnce(bool)>);
    /// `ReadBuffers()`.
    fn read_buffers(&self);
    /// `FreeBuffers()`.
    fn free_buffers(&self);
    /// `Detach(key)`: not supported.
    fn detach(&self, key: &str);
    /// `Attach(key)`: not supported.
    fn attach(&self, key: &str);
    /// `GetTraceStats()`.
    fn get_trace_stats(&self);
    /// `ObserveEvents(events_mask)`.
    fn observe_events(&self, events_mask: u32);
    /// `QueryServiceState(args, callback)`.
    fn query_service_state(&self, callback: Box<dyn FnOnce(bool, TracingServiceState)>);
    /// `QueryCapabilities(callback)`: not supported.
    fn query_capabilities(&self);
    /// `SaveTraceForBugreport(callback)`: not supported.
    fn save_trace_for_bugreport(&self);
    /// `CloneSession(args)`.
    fn clone_session(&self, unique_session_name: &str);
}
