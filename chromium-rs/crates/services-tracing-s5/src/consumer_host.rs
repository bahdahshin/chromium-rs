// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/perfetto/consumer_host.{h,cc}`: the Mojo
//! interface `ConsumerHost`, which lets a client act as a Perfetto consumer,
//! and the `TracingSession` that it makes for each tracing session.
//!
//! The Perfetto SDK is not in the tree. What the class calls on it is a set of
//! small traits in this module: [`ConsumerEndpoint`] (the consumer side of the
//! service), [`PerfettoConsumerServices`] (which connects the consumer and makes
//! the trace processor), and [`TraceProcessor`]. The callbacks that the service
//! makes into the consumer are the trait [`Consumer`]. The Perfetto service
//! itself is `services_on_device_model_s2::perfetto_service::PerfettoService`.
//!
//! Everything runs on the thread of the [`TaskQueue`] that the host is given.
//! The C++ sequence checks are left out. The C++ callbacks that run on another
//! sequence are posted to that queue, and the `SequenceBound` stream writer is
//! a plain object of this thread.
//!
//! Differences from the C++:
//! - The data pipe has no wait for writable space. A write that does not fit
//!   is retried by a task that runs 1 ms later, and the writer keeps the
//!   bytes that are left until they are all written.
//! - The logging of the enable-tracing timeout and of the failed `CHECK`s of the
//!   trace processor is left out. `DCHECK`s are `debug_assert!`s.
//! - A `TraceConfig` that does not convert from its mojom form drops the whole
//!   call. The C++ closes the pipe instead.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::{
    DataPipeError, DataPipeProducer, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::mojo::public::mojom::base::file::File as MojomFile;
use chromium_mojom::mojo::public::mojom::base::token::Token as MojomToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojomUnguessableToken;
use chromium_mojom::services::tracing::public::mojom::perfetto_service as mojom;
use services_device_s2::perfetto_session::{get_trace_buffer_usage, has_lost_data, TraceStats};
use services_network_s5::tracing::public::cpp::perfetto::trace_packet_tokenizer::TracePacket;
use services_on_device_model_s2::perfetto_service::{
    PerfettoService, TracingSession as ServiceTracingSession,
};
use services_tracing_s1::custom_event_recorder::ProcessId;
use services_tracing_s1::privacy_filtering_check::PrivacyFilteringCheck;
use services_tracing_s4::perfetto::TraceConfig;

/// `kEnableTracingTimeoutSeconds`.
const ENABLE_TRACING_TIMEOUT: TimeDelta = TimeDelta::from_secs(10);
/// The data source whose `producer_name_filter` decides which producers the
/// session waits for: the local `kDataSourceName` of the C++ constructor.
const TRACK_EVENT_DATA_SOURCE_NAME: &str = "track_event";
/// `JsonStringOutputWriter::kBufferLimitInBytes`.
const JSON_BUFFER_LIMIT_IN_BYTES: usize = 100 * 1024;
/// `JsonStringOutputWriter::kBufferReserveCapacity`: the limit, plus a quarter.
const JSON_BUFFER_RESERVE_CAPACITY: usize = JSON_BUFFER_LIMIT_IN_BYTES * 5 / 4;
/// The tag of a trace packet in `perfetto.protos.Trace`: field 1, length
/// delimited.
const PACKET_TAG: u8 = (1 << 3) | 2;
/// The delay before a stream write that did not fit is tried again.
const STREAM_RETRY_DELAY: TimeDelta = TimeDelta::from_millis(1);

/// `perfetto::ObservableEvents`, as far as the host reads it: the state changes
/// of the data source instances.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObservableEvents {
    pub instance_state_changes: Vec<DataSourceInstanceStateChange>,
}

/// One `ObservableEvents::DataSourceInstanceStateChange`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataSourceInstanceStateChange {
    pub producer_name: String,
    pub data_source_name: String,
    /// `DATA_SOURCE_INSTANCE_STATE_STARTED`, or stopped when false.
    pub started: bool,
}

/// `perfetto::Consumer::OnSessionClonedArgs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnSessionClonedArgs {
    pub success: bool,
    pub error: String,
    /// The most and the least significant halves of the session UUID.
    pub uuid_msb: u64,
    pub uuid_lsb: u64,
}

/// `perfetto::Consumer`: the calls that the tracing service makes into a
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
    /// `OnDetach(success)`. Unused in Chrome, so it does nothing.
    fn on_detach(&self, _success: bool) {}
    /// `OnAttach(success, config)`. Unused in Chrome, so it does nothing.
    fn on_attach(&self, _success: bool, _config: &TraceConfig) {}
}

/// `perfetto::ConsumerEndpoint`: the client side of a consumer connection.
pub trait ConsumerEndpoint {
    /// `EnableTracing(config, file)`.
    fn enable_tracing(&self, config: TraceConfig, output_file: Option<std::fs::File>);
    /// `ChangeTraceConfig(config)`.
    fn change_trace_config(&self, config: TraceConfig);
    /// `DisableTracing()`.
    fn disable_tracing(&self);
    /// `ReadBuffers()`.
    fn read_buffers(&self);
    /// `FreeBuffers()`.
    fn free_buffers(&self);
    /// `GetTraceStats()`.
    fn get_trace_stats(&self);
    /// `Flush(timeout_ms, callback, flags)`. The callback is dropped without
    /// being run if the service drops it.
    fn flush(&self, timeout_ms: u32, callback: Box<dyn FnOnce(bool)>);
    /// `CloneSession(args)`, with the unique session name.
    fn clone_session(&self, unique_session_name: &str);
    /// `QueryServiceState(args, callback)`. The state is passed as its
    /// serialized bytes, which the endpoint makes (`SerializeAsString()`).
    fn query_service_state(&self, callback: Box<dyn FnOnce(bool, Vec<u8>)>);
    /// `ObserveEvents(TYPE_DATA_SOURCES_INSTANCES)`.
    fn observe_data_source_instances(&self);
}

/// `perfetto::trace_processor::TraceProcessorStorage`, as far as the JSON
/// export uses it.
pub trait TraceProcessor {
    /// `Parse(blob)`. Returns false if the status is not ok.
    fn parse(&self, data: &[u8]) -> bool;
    /// `NotifyEndOfFile()`. Returns false if the status is not ok.
    fn notify_end_of_file(&self) -> bool;
    /// `json::ExportJson(...)`: the JSON is written in pieces to `output`, and
    /// only the events of the agent named by `label_filter` when it is set.
    /// Returns false if the status is not ok.
    fn export_json(&self, label_filter: Option<&str>, output: &mut dyn FnMut(&str)) -> bool;
}

/// What the consumer host needs from the Perfetto library: the connection of a
/// consumer to the tracing service, and the trace processor.
pub trait PerfettoConsumerServices {
    /// `TracingService::ConnectConsumer(consumer, uid)`.
    fn connect_consumer(&self, consumer: Rc<dyn Consumer>, uid: u32) -> Box<dyn ConsumerEndpoint>;
    /// `trace_processor::TraceProcessorStorage::CreateInstance(config)`, with
    /// the default config.
    fn create_trace_processor(&self) -> Box<dyn TraceProcessor>;
}

/// Converts the output file of a mojom message to a file of this process. The
/// handle of a `base::File` is the platform's, so the conversion is supplied.
pub trait MojomFileConverter {
    /// Returns `None` for an invalid file.
    fn file_from_mojom(&self, file: MojomFile) -> Option<std::fs::File>;
}

/// `ConsumerHost::TracingSession::DataSourceHandle`: the producer name and the
/// data source name of one instance.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DataSourceHandle {
    producer_name: String,
    data_source_name: String,
}

impl DataSourceHandle {
    pub fn new(producer_name: String, data_source_name: String) -> Self {
        Self {
            producer_name,
            data_source_name,
        }
    }

    pub fn producer_name(&self) -> &str {
        &self.producer_name
    }

    pub fn data_source_name(&self) -> &str {
        &self.data_source_name
    }
}

/// The reply of a flush: `success`.
type FlushCallback = Box<dyn FnOnce(bool)>;
/// The reply of a buffer usage request: `success`, `percent_full`, `data_loss`.
type RequestBufferUsageCallback = Box<dyn FnOnce(bool, f32, bool)>;
/// The reply of a session clone: `success`, `error`, `uuid`.
type CloneSessionCallback = Box<dyn FnOnce(bool, String, MojomToken)>;

/// The endpoint of the consumer. The host and its sessions share it, so that
/// a session can reach it while the host is being destroyed.
pub type ConsumerEndpointSlot = RefCell<Option<Box<dyn ConsumerEndpoint>>>;

/// `WrapCallbackWithDefaultInvokeIfNotRun(callback, false)`: the callback runs
/// with `false` if it is dropped without a reply.
struct DefaultInvokeOnDrop(RefCell<Option<FlushCallback>>);

impl DefaultInvokeOnDrop {
    fn run(&self, success: bool) {
        let callback = self.0.borrow_mut().take();
        if let Some(callback) = callback {
            callback(success);
        }
    }
}

impl Drop for DefaultInvokeOnDrop {
    fn drop(&mut self) {
        if let Some(callback) = self.0.get_mut().take() {
            callback(false);
        }
    }
}

/// The 5-byte preamble of a trace packet: its tag, then its length as a
/// four-byte varint. This is the form that the port writes for every packet.
/// The C++ `GetProtoPreamble()` is in the Perfetto SDK, which is not in the
/// tree, so the form was not compared with it. Sizes of 2^28 bytes or more do
/// not fit, and their high bits are dropped.
fn packet_preamble(size: usize) -> [u8; 5] {
    let size = size as u64;
    [
        PACKET_TAG,
        ((size & 0x7f) as u8) | 0x80,
        (((size >> 7) & 0x7f) as u8) | 0x80,
        (((size >> 14) & 0x7f) as u8) | 0x80,
        ((size >> 21) & 0x7f) as u8,
    ]
}

/// `JsonStringOutputWriter`: collects the JSON in buffers of about 100 KiB.
struct JsonStringOutputWriter {
    buffer: String,
}

impl JsonStringOutputWriter {
    fn new() -> Self {
        Self {
            buffer: String::with_capacity(JSON_BUFFER_RESERVE_CAPACITY),
        }
    }

    /// `AppendString`: a buffer that is over the limit is passed on, with
    /// `has_more` set.
    fn append_string(&mut self, string: &str, flush: &dyn Fn(String, bool)) {
        self.buffer.push_str(string);
        if self.buffer.len() > JSON_BUFFER_LIMIT_IN_BYTES {
            let buffer = std::mem::replace(
                &mut self.buffer,
                String::with_capacity(JSON_BUFFER_RESERVE_CAPACITY),
            );
            flush(buffer, true);
        }
    }

    /// The destructor of the C++ writer: the rest is passed on, with `has_more`
    /// cleared.
    fn finish(self, flush: &dyn Fn(String, bool)) {
        flush(self.buffer, false);
    }
}

/// The `ConsumerHost::StreamWriter`. The C++ runs it on a sequence of the
/// thread pool, and its callbacks are posted back. Here the writes run on the
/// queue, and the callbacks are posted to it.
struct StreamWriter {
    queue: TaskQueue,
    stream: DataPipeProducer,
    read_buffers_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    disconnect_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    pending: RefCell<VecDeque<u8>>,
    has_more: Cell<bool>,
}

impl StreamWriter {
    /// `CreateTaskRunner()`: the writer runs on the queue of the host, so no
    /// sequence is made for it.
    fn create_task_runner(queue: &TaskQueue) -> TaskQueue {
        queue.clone()
    }

    fn new(
        queue: TaskQueue,
        stream: DataPipeProducer,
        read_buffers_callback: Option<Box<dyn FnOnce()>>,
        disconnect_callback: Option<Box<dyn FnOnce()>>,
    ) -> Rc<Self> {
        Rc::new(Self {
            queue,
            stream,
            read_buffers_callback: RefCell::new(read_buffers_callback),
            disconnect_callback: RefCell::new(disconnect_callback),
            pending: RefCell::new(VecDeque::new()),
            has_more: Cell::new(false),
        })
    }

    /// `WriteToStream(slice, has_more)`.
    fn write_to_stream(self: &Rc<Self>, slice: Vec<u8>, has_more: bool) {
        self.pending.borrow_mut().extend(slice);
        self.has_more.set(has_more);
        self.write_pending();
    }

    /// Writes what is pending. The read callback runs once the last of it is
    /// written and no more data follows.
    fn write_pending(self: &Rc<Self>) {
        loop {
            if self.pending.borrow().is_empty() {
                break;
            }
            let written = {
                let mut pending = self.pending.borrow_mut();
                let bytes = pending.make_contiguous();
                self.stream.write(bytes)
            };
            match written {
                Ok(written) if written > 0 => {
                    self.pending.borrow_mut().drain(..written);
                }
                Ok(_) | Err(DataPipeError::ShouldWait) => {
                    self.schedule_retry();
                    return;
                }
                Err(_) => {
                    let callback = self.disconnect_callback.borrow_mut().take();
                    if let Some(callback) = callback {
                        self.queue.post(callback);
                    }
                    return;
                }
            }
        }
        if !self.has_more.get() {
            let callback = self.read_buffers_callback.borrow_mut().take();
            if let Some(callback) = callback {
                self.queue.post(callback);
            }
        }
    }

    /// Retries the rest of the write later. The task keeps the writer alive,
    /// as the C++ `SequenceBound` does until its pending calls have run.
    fn schedule_retry(self: &Rc<Self>) {
        let writer = self.clone();
        self.queue.post_delayed(STREAM_RETRY_DELAY, move || {
            writer.write_pending();
        });
    }
}

/// The `ConsumerHost`: the consumer of the Perfetto service of this process.
pub struct ConsumerHost {
    weak_self: Weak<ConsumerHost>,
    service: Rc<PerfettoService>,
    services: Rc<dyn PerfettoConsumerServices>,
    queue: TaskQueue,
    tracing_session: RefCell<Option<Rc<TracingSession>>>,
    /// `consumer_endpoint_`. The C++ member is the last one, so that the
    /// callbacks of the endpoint never come in mid-destruction.
    consumer_endpoint: Rc<ConsumerEndpointSlot>,
}

impl ConsumerHost {
    /// `ConsumerHost(PerfettoService*)`: connects the consumer, and asks for
    /// the instances of the data sources.
    pub fn new(
        service: Rc<PerfettoService>,
        services: Rc<dyn PerfettoConsumerServices>,
        queue: TaskQueue,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| {
            let consumer: Rc<dyn Consumer> = Rc::new(ConsumerHostCallbacks { host: weak.clone() });
            let endpoint = services.connect_consumer(consumer, 0);
            endpoint.observe_data_source_instances();
            ConsumerHost {
                weak_self: weak.clone(),
                service,
                services,
                queue,
                tracing_session: RefCell::new(None),
                consumer_endpoint: Rc::new(RefCell::new(Some(endpoint))),
            }
        })
    }

    /// `service()`.
    pub fn service(&self) -> &Rc<PerfettoService> {
        &self.service
    }

    /// `consumer_endpoint()`: the endpoint, which is empty only while the host
    /// is being destroyed.
    pub fn consumer_endpoint(&self) -> Rc<ConsumerEndpointSlot> {
        self.consumer_endpoint.clone()
    }

    /// `tracing_session_for_testing()`.
    pub fn tracing_session_for_testing(&self) -> Option<Rc<TracingSession>> {
        self.tracing_session.borrow().clone()
    }

    /// `ConsumerHost::EnableTracing`.
    pub fn enable_tracing(
        &self,
        tracing_session_host: PendingReceiver<dyn mojom::TracingSessionHost>,
        tracing_session_client: PendingRemote<dyn mojom::TracingSessionClient>,
        config: TraceConfig,
        output_file: Option<std::fs::File>,
    ) {
        let Some(host) = self.weak_self.upgrade() else {
            return;
        };
        debug_assert!(self.tracing_session.borrow().is_none());
        let session =
            TracingSession::new(&host, tracing_session_host, tracing_session_client, false);
        session.start_enable(config, output_file);
        *self.tracing_session.borrow_mut() = Some(session);
    }

    /// `ConsumerHost::CloneSession`.
    pub fn clone_session(
        &self,
        tracing_session_host: PendingReceiver<dyn mojom::TracingSessionHost>,
        tracing_session_client: PendingRemote<dyn mojom::TracingSessionClient>,
        uuid: UnguessableToken,
        callback: Box<dyn FnOnce(bool, String, MojomToken)>,
    ) {
        let Some(host) = self.weak_self.upgrade() else {
            return;
        };
        debug_assert!(self.tracing_session.borrow().is_none());
        let privacy_filtering_enabled = self
            .service
            .get_session_privacy_filtering_enabled(&uuid.to_string());
        let session = TracingSession::new(
            &host,
            tracing_session_host,
            tracing_session_client,
            privacy_filtering_enabled,
        );
        *self.tracing_session.borrow_mut() = Some(session.clone());
        session.clone_session(uuid, callback);
    }

    /// `ConsumerHost::QueryServiceState`: waits for the pending producers, then
    /// asks the service.
    pub fn query_service_state(&self, callback: Box<dyn FnOnce(bool, Vec<u8>)>) {
        let weak = self.weak_self.clone();
        self.service.wait_for_pending_producers(Box::new(move || {
            if let Some(host) = weak.upgrade() {
                host.query_service_state_now(callback);
            }
        }));
    }

    /// `ConsumerHost::QueryServiceStateNow`.
    fn query_service_state_now(&self, callback: Box<dyn FnOnce(bool, Vec<u8>)>) {
        let endpoint = self.consumer_endpoint.clone();
        let guard = endpoint.borrow();
        match guard.as_ref() {
            None => callback(false, Vec::new()),
            Some(endpoint) => endpoint.query_service_state(Box::new(move |success, state| {
                callback(success, if success { state } else { Vec::new() });
            })),
        }
    }

    /// `ConsumerHost::DestructTracingSession`.
    pub fn destruct_tracing_session(&self) {
        let session = self.tracing_session.borrow_mut().take();
        if let Some(session) = session {
            session.close();
        }
    }
}

impl Drop for ConsumerHost {
    /// `~ConsumerHost`: the session goes first, as it keeps the host's endpoint.
    fn drop(&mut self) {
        self.destruct_tracing_session();
    }
}

/// The consumer callbacks of a host. The endpoint holds this instead of the
/// host, so that there is no `Rc` cycle.
struct ConsumerHostCallbacks {
    host: Weak<ConsumerHost>,
}

impl ConsumerHostCallbacks {
    fn session(&self) -> Option<Rc<TracingSession>> {
        let host = self.host.upgrade()?;
        let session = host.tracing_session.borrow().clone();
        session
    }
}

impl Consumer for ConsumerHostCallbacks {
    fn on_connect(&self) {}

    fn on_disconnect(&self) {}

    fn on_tracing_disabled(&self, error: &str) {
        if let Some(session) = self.session() {
            session.on_tracing_disabled(error);
        }
    }

    fn on_trace_data(&self, packets: Vec<TracePacket>, has_more: bool) {
        if let Some(session) = self.session() {
            session.on_trace_data(packets, has_more);
        }
    }

    fn on_observable_events(&self, events: &ObservableEvents) {
        if let Some(session) = self.session() {
            session.on_perfetto_events(events);
        }
    }

    fn on_trace_stats(&self, success: bool, stats: &TraceStats) {
        if let Some(session) = self.session() {
            session.on_trace_stats(success, stats);
        }
    }

    fn on_session_cloned(&self, args: &OnSessionClonedArgs) {
        if let Some(session) = self.session() {
            session.on_session_cloned(args);
        }
    }
}

/// `ConsumerHost::TracingSession`: one tracing session, from enabling to
/// reading or disabling it.
pub struct TracingSession {
    weak_self: Weak<TracingSession>,
    /// `host_`. Only used to reach the host from callbacks.
    host: Weak<ConsumerHost>,
    service: Rc<PerfettoService>,
    services: Rc<dyn PerfettoConsumerServices>,
    queue: TaskQueue,
    endpoint: Rc<ConsumerEndpointSlot>,
    tracing_session_client: Remote<dyn mojom::TracingSessionClient>,
    receiver: RefCell<Option<Receiver<dyn mojom::TracingSessionHost>>>,
    unique_session_name: RefCell<String>,
    privacy_filtering_enabled: Cell<bool>,
    convert_to_legacy_json: Cell<bool>,
    read_buffers_stream_writer: RefCell<Option<Rc<StreamWriter>>>,
    request_buffer_usage_callback: RefCell<Option<RequestBufferUsageCallback>>,
    on_session_cloned_callback: RefCell<Option<CloneSessionCallback>>,
    trace_processor: RefCell<Option<Box<dyn TraceProcessor>>>,
    json_agent_label_filter: RefCell<String>,
    filtered_pids: RefCell<BTreeSet<ProcessId>>,
    tracing_enabled: Cell<bool>,
    /// Set if the enable-tracing ack is still due. An empty set means that no
    /// more processes are pending.
    pending_enable_tracing_ack_pids: RefCell<Option<BTreeSet<ProcessId>>>,
    enable_tracing_ack_timer: RefCell<Option<TaskId>>,
    /// `data_source_states_`, keyed by the producer and data source names.
    data_source_states: RefCell<BTreeMap<DataSourceHandle, bool>>,
}

impl TracingSession {
    /// The constructor that takes the mojo ends: registers the session with the
    /// service, and reports the loss of either end to the host. The C++ has
    /// two constructors, which share this part.
    fn new(
        host: &Rc<ConsumerHost>,
        tracing_session_host: PendingReceiver<dyn mojom::TracingSessionHost>,
        tracing_session_client: PendingRemote<dyn mojom::TracingSessionClient>,
        privacy_filtering_enabled: bool,
    ) -> Rc<Self> {
        let session = Rc::new_cyclic(|weak| {
            let target: Rc<dyn mojom::TracingSessionHost> = Rc::new(SessionHostTarget {
                session: weak.clone(),
            });
            TracingSession {
                weak_self: weak.clone(),
                host: Rc::downgrade(host),
                service: host.service.clone(),
                services: host.services.clone(),
                queue: host.queue.clone(),
                endpoint: host.consumer_endpoint.clone(),
                tracing_session_client: tracing_session_client.bind(),
                receiver: RefCell::new(Some(tracing_session_host.bind(target))),
                unique_session_name: RefCell::new(String::new()),
                privacy_filtering_enabled: Cell::new(privacy_filtering_enabled),
                convert_to_legacy_json: Cell::new(false),
                read_buffers_stream_writer: RefCell::new(None),
                request_buffer_usage_callback: RefCell::new(None),
                on_session_cloned_callback: RefCell::new(None),
                trace_processor: RefCell::new(None),
                json_agent_label_filter: RefCell::new(String::new()),
                filtered_pids: RefCell::new(BTreeSet::new()),
                tracing_enabled: Cell::new(true),
                pending_enable_tracing_ack_pids: RefCell::new(None),
                enable_tracing_ack_timer: RefCell::new(None),
                data_source_states: RefCell::new(BTreeMap::new()),
            }
        });
        let service_session: Rc<dyn ServiceTracingSession> = session.clone();
        host.service.register_tracing_session(&service_session);

        let weak_host = Rc::downgrade(host);
        let client_host = weak_host.clone();
        session
            .tracing_session_client
            .set_disconnect_handler(move || {
                if let Some(host) = client_host.upgrade() {
                    host.destruct_tracing_session();
                }
            });
        if let Some(receiver) = session.receiver.borrow().as_ref() {
            receiver.set_disconnect_handler(move || {
                if let Some(host) = weak_host.upgrade() {
                    host.destruct_tracing_session();
                }
            });
        }
        session
    }

    /// The body of the first constructor: the endpoint enables tracing, and
    /// the session waits for the processes that the service expects.
    fn start_enable(&self, config: TraceConfig, output_file: Option<std::fs::File>) {
        *self.unique_session_name.borrow_mut() =
            config.unique_session_name.clone().unwrap_or_default();

        let mut privacy_filtering_enabled = false;
        let mut convert_to_legacy_json = false;
        for data_source in &config.data_sources {
            if data_source.config.chrome_config.privacy_filtering_enabled {
                privacy_filtering_enabled = true;
            }
            if data_source.config.chrome_config.convert_to_legacy_json {
                convert_to_legacy_json = true;
            }
        }
        self.privacy_filtering_enabled
            .set(privacy_filtering_enabled);
        self.convert_to_legacy_json.set(convert_to_legacy_json);
        debug_assert!(
            !privacy_filtering_enabled
                || config
                    .data_sources
                    .iter()
                    .all(|ds| ds.config.chrome_config.privacy_filtering_enabled)
        );

        let mut filtered_pids = BTreeSet::new();
        if let Some(data_source) = config
            .data_sources
            .iter()
            .find(|ds| ds.config.name == TRACK_EVENT_DATA_SOURCE_NAME)
        {
            for filter in &data_source.producer_name_filter {
                let mut pid: ProcessId = 0;
                if PerfettoService::parse_pid_from_producer_name(filter, &mut pid) {
                    filtered_pids.insert(pid);
                }
            }
        }
        *self.filtered_pids.borrow_mut() = filtered_pids;

        let pending: BTreeSet<ProcessId> = self
            .service
            .active_service_pids()
            .into_iter()
            .filter(|pid| self.is_expected_pid(*pid))
            .collect();
        *self.pending_enable_tracing_ack_pids.borrow_mut() = Some(pending);

        self.with_endpoint(|endpoint| endpoint.enable_tracing(config, output_file));
        self.maybe_send_enable_tracing_ack();

        if self.pending_enable_tracing_ack_pids.borrow().is_some() {
            // The processes may never connect, or never ack, so the wait ends
            // after a timeout.
            let weak = self.weak_self.clone();
            let id = self.queue.post_delayed(ENABLE_TRACING_TIMEOUT, move || {
                if let Some(session) = weak.upgrade() {
                    session.on_enable_tracing_timeout();
                }
            });
            *self.enable_tracing_ack_timer.borrow_mut() = Some(id);
        }
    }

    /// `~TracingSession`, called by the host: closes the pipe first, then
    /// unregisters from the service and frees the buffers. The C++ destructor
    /// runs right after this.
    fn close(self: &Rc<Self>) {
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
        let service_session: Rc<dyn ServiceTracingSession> = self.clone();
        self.service.unregister_tracing_session(&service_session);
        self.with_endpoint(|endpoint| endpoint.free_buffers());
    }

    /// Runs `call` on the endpoint, if there is one. The endpoint is kept alive
    /// while the call runs, even if the host is destroyed by the call.
    fn with_endpoint(&self, call: impl FnOnce(&dyn ConsumerEndpoint)) {
        let endpoint = self.endpoint.clone();
        let guard = endpoint.borrow();
        if let Some(endpoint) = guard.as_ref() {
            call(endpoint.as_ref());
        }
    }

    fn is_expected_pid(&self, pid: ProcessId) -> bool {
        let filtered = self.filtered_pids.borrow();
        filtered.is_empty() || filtered.contains(&pid)
    }

    /// `OnPerfettoEvents`.
    pub fn on_perfetto_events(&self, events: &ObservableEvents) {
        if self.pending_enable_tracing_ack_pids.borrow().is_none()
            || events.instance_state_changes.is_empty()
        {
            return;
        }
        {
            let mut states = self.data_source_states.borrow_mut();
            for change in &events.instance_state_changes {
                let handle = DataSourceHandle::new(
                    change.producer_name.clone(),
                    change.data_source_name.clone(),
                );
                states.insert(handle, change.started);
            }
        }
        // The data sources are reported as stopped before they start, so once
        // all the known ones have started, tracing has begun.
        let all_data_sources_started = self
            .data_source_states
            .borrow()
            .values()
            .all(|started| *started);
        if !all_data_sources_started {
            return;
        }
        let producer_names: Vec<String> = self
            .data_source_states
            .borrow()
            .keys()
            .map(|handle| handle.producer_name().to_string())
            .collect();
        for producer_name in producer_names {
            let mut pid: ProcessId = 0;
            if !PerfettoService::parse_pid_from_producer_name(&producer_name, &mut pid) {
                continue;
            }
            if let Some(pending) = self.pending_enable_tracing_ack_pids.borrow_mut().as_mut() {
                pending.remove(&pid);
            }
        }
        self.maybe_send_enable_tracing_ack();
    }

    fn on_enable_tracing_timeout(&self) {
        if self.pending_enable_tracing_ack_pids.borrow().is_none() {
            return;
        }
        self.tracing_session_client
            .call(|client| client.on_tracing_enabled());
        *self.pending_enable_tracing_ack_pids.borrow_mut() = None;
    }

    fn maybe_send_enable_tracing_ack(&self) {
        let ready = self
            .pending_enable_tracing_ack_pids
            .borrow()
            .as_ref()
            .is_some_and(|pending| pending.is_empty())
            && self.service.active_service_pids_initialized();
        if !ready {
            return;
        }
        self.tracing_session_client
            .call(|client| client.on_tracing_enabled());
        *self.pending_enable_tracing_ack_pids.borrow_mut() = None;
        self.stop_enable_tracing_timer();
    }

    fn stop_enable_tracing_timer(&self) {
        let id = self.enable_tracing_ack_timer.borrow_mut().take();
        if let Some(id) = id {
            let _ = self.queue.cancel(id);
        }
    }

    fn enable_tracing_timer_is_running(&self) -> bool {
        self.enable_tracing_ack_timer
            .borrow()
            .as_ref()
            .is_some_and(|id| self.queue.is_pending(*id))
    }

    /// `tracing_enabled()`: false once tracing has been disabled.
    pub fn tracing_enabled(&self) -> bool {
        self.tracing_enabled.get()
    }

    /// `host()`: the host of the session, while it lives.
    pub fn host(&self) -> Option<Rc<ConsumerHost>> {
        self.host.upgrade()
    }

    /// `ChangeTraceConfig`.
    pub fn change_trace_config(&self, config: TraceConfig) {
        self.with_endpoint(|endpoint| endpoint.change_trace_config(config));
    }

    /// `DisableTracing`.
    pub fn disable_tracing(&self) {
        self.with_endpoint(|endpoint| endpoint.disable_tracing());
    }

    /// `CloneSession`. Only one clone may be in progress at a time.
    pub fn clone_session(
        &self,
        uuid: UnguessableToken,
        callback: Box<dyn FnOnce(bool, String, MojomToken)>,
    ) {
        debug_assert!(self.on_session_cloned_callback.borrow().is_none());
        *self.on_session_cloned_callback.borrow_mut() = Some(callback);
        let name = uuid.to_string();
        self.with_endpoint(|endpoint| endpoint.clone_session(&name));
    }

    /// `OnTracingDisabled`.
    pub fn on_tracing_disabled(&self, error: &str) {
        let succeeded = error.is_empty();
        if self.enable_tracing_timer_is_running() {
            self.stop_enable_tracing_timer();
            self.on_enable_tracing_timeout();
        }
        debug_assert!(self.pending_enable_tracing_ack_pids.borrow().is_none());
        self.tracing_session_client
            .call(move |client| client.on_tracing_disabled(succeeded));
        if self.trace_processor.borrow().is_some() {
            self.with_endpoint(|endpoint| endpoint.read_buffers());
        }
        self.tracing_enabled.set(false);
    }

    /// `OnConsumerClientDisconnected`: the session is destroyed.
    fn on_consumer_client_disconnected(&self) {
        if let Some(host) = self.host.upgrade() {
            host.destruct_tracing_session();
        }
    }

    /// `ReadBuffers(stream, callback)`.
    pub fn read_buffers(&self, stream: DataPipeProducer, callback: Box<dyn FnOnce()>) {
        debug_assert!(!self.convert_to_legacy_json.get());
        let writer = self.new_stream_writer(stream, Some(callback));
        *self.read_buffers_stream_writer.borrow_mut() = Some(writer);
        self.with_endpoint(|endpoint| endpoint.read_buffers());
    }

    /// `RequestBufferUsage(callback)`. A second request while one is pending
    /// fails at once.
    pub fn request_buffer_usage(&self, callback: Box<dyn FnOnce(bool, f32, bool)>) {
        if self.request_buffer_usage_callback.borrow().is_some() {
            callback(false, 0.0, false);
            return;
        }
        *self.request_buffer_usage_callback.borrow_mut() = Some(callback);
        self.with_endpoint(|endpoint| endpoint.get_trace_stats());
    }

    /// `DisableTracingAndEmitJson(agent_label_filter, stream, callback)`.
    pub fn disable_tracing_and_emit_json(
        &self,
        agent_label_filter: String,
        stream: DataPipeProducer,
        callback: Box<dyn FnOnce()>,
    ) {
        debug_assert!(self.read_buffers_stream_writer.borrow().is_none());
        let writer = self.new_stream_writer(stream, Some(callback));
        *self.read_buffers_stream_writer.borrow_mut() = Some(writer);
        *self.json_agent_label_filter.borrow_mut() = agent_label_filter;
        *self.trace_processor.borrow_mut() = Some(self.services.create_trace_processor());
        if self.tracing_enabled.get() {
            self.disable_tracing();
        } else {
            self.with_endpoint(|endpoint| endpoint.read_buffers());
        }
    }

    /// `Flush(timeout, callback)`. The timeout is saturated to `u32`
    /// milliseconds, and a zero or negative one uses the default timeout of the
    /// session. The callback gets `false` if the service never replies.
    pub fn flush(&self, timeout: TimeDelta, callback: Box<dyn FnOnce(bool)>) {
        let reply = Rc::new(DefaultInvokeOnDrop(RefCell::new(Some(callback))));
        let timeout_ms = timeout.in_millis().clamp(0, i64::from(u32::MAX)) as u32;
        self.with_endpoint(move |endpoint| {
            endpoint.flush(timeout_ms, Box::new(move |success| reply.run(success)));
        });
    }

    /// `ExportJson`.
    fn export_json(&self) {
        let label_filter = {
            let filter = self.json_agent_label_filter.borrow();
            (!filter.is_empty()).then(|| filter.clone())
        };
        let processor = self.trace_processor.borrow();
        let Some(processor) = processor.as_ref() else {
            return;
        };
        let flush = |json: String, has_more: bool| self.on_json_trace_data(json, has_more);
        let mut writer = JsonStringOutputWriter::new();
        let ok = processor.export_json(label_filter.as_deref(), &mut |chunk: &str| {
            writer.append_string(chunk, &flush);
        });
        debug_assert!(ok);
        writer.finish(&flush);
    }

    /// `OnJSONTraceData`.
    fn on_json_trace_data(&self, json: String, has_more: bool) {
        let writer = self.read_buffers_stream_writer.borrow().clone();
        if let Some(writer) = writer {
            writer.write_to_stream(json.into_bytes(), has_more);
        }
        if !has_more {
            let writer = self.read_buffers_stream_writer.borrow_mut().take();
            drop(writer);
        }
    }

    /// `OnTraceData(packets, has_more)`.
    pub fn on_trace_data(&self, packets: Vec<TracePacket>, has_more: bool) {
        let mut chunk = Vec::new();
        for packet in &packets {
            let body = packet.raw_bytes_for_testing();
            chunk.extend_from_slice(&packet_preamble(body.len()));
            chunk.extend_from_slice(&body);
        }

        if self.privacy_filtering_enabled.get() {
            let _ = PrivacyFilteringCheck::remove_blocked_fields(&mut chunk);
        }

        // With a trace processor, the trace is exported as JSON.
        let has_processor = self.trace_processor.borrow().is_some();
        if has_processor {
            {
                let processor = self.trace_processor.borrow();
                if let Some(processor) = processor.as_ref() {
                    let parsed = processor.parse(&chunk);
                    debug_assert!(parsed);
                }
            }
            if !has_more {
                {
                    let processor = self.trace_processor.borrow();
                    if let Some(processor) = processor.as_ref() {
                        let notified = processor.notify_end_of_file();
                        debug_assert!(notified);
                    }
                }
                self.export_json();
                let processor = self.trace_processor.borrow_mut().take();
                drop(processor);
            }
            return;
        }

        let writer = self.read_buffers_stream_writer.borrow().clone();
        if let Some(writer) = writer {
            writer.write_to_stream(chunk, has_more);
        }
        if !has_more {
            let writer = self.read_buffers_stream_writer.borrow_mut().take();
            drop(writer);
        }
    }

    /// `OnTraceStats(success, stats)`.
    pub fn on_trace_stats(&self, success: bool, stats: &TraceStats) {
        let callback = self.request_buffer_usage_callback.borrow_mut().take();
        let Some(callback) = callback else {
            return;
        };
        if !(success && !stats.buffer_stats.is_empty()) {
            callback(false, 0.0, false);
            return;
        }
        let percent_full = get_trace_buffer_usage(stats);
        let data_loss = has_lost_data(stats);
        callback(true, percent_full as f32, data_loss);
    }

    /// `OnSessionCloned(args)`. The token is made with the halves swapped, as
    /// the C++ `base::Token(args.uuid.lsb(), args.uuid.msb())` does.
    pub fn on_session_cloned(&self, args: &OnSessionClonedArgs) {
        let callback = self.on_session_cloned_callback.borrow_mut().take();
        let Some(callback) = callback else {
            return;
        };
        callback(
            args.success,
            args.error.clone(),
            MojomToken {
                high: args.uuid_lsb,
                low: args.uuid_msb,
            },
        );
    }

    fn new_stream_writer(
        &self,
        stream: DataPipeProducer,
        read_buffers_callback: Option<Box<dyn FnOnce()>>,
    ) -> Rc<StreamWriter> {
        let weak = self.weak_self.clone();
        let disconnect: Box<dyn FnOnce()> = Box::new(move || {
            if let Some(session) = weak.upgrade() {
                session.on_consumer_client_disconnected();
            }
        });
        StreamWriter::new(
            StreamWriter::create_task_runner(&self.queue),
            stream,
            read_buffers_callback,
            Some(disconnect),
        )
    }
}

impl ServiceTracingSession for TracingSession {
    fn unique_session_name(&self) -> String {
        self.unique_session_name.borrow().clone()
    }

    fn privacy_filtering_enabled(&self) -> bool {
        self.privacy_filtering_enabled.get()
    }

    fn on_active_service_pid_added(&self, pid: ProcessId) {
        if self.pending_enable_tracing_ack_pids.borrow().is_some() && self.is_expected_pid(pid) {
            if let Some(pending) = self.pending_enable_tracing_ack_pids.borrow_mut().as_mut() {
                pending.insert(pid);
            }
        }
    }

    fn on_active_service_pid_removed(&self, pid: ProcessId) {
        let removed = {
            let mut pending = self.pending_enable_tracing_ack_pids.borrow_mut();
            match pending.as_mut() {
                Some(pending) => {
                    pending.remove(&pid);
                    true
                }
                None => false,
            }
        };
        if removed {
            self.maybe_send_enable_tracing_ack();
        }
    }

    fn on_active_service_pids_initialized(&self) {
        self.maybe_send_enable_tracing_ack();
    }
}

/// The `mojom::TracingSessionHost` of a session. It holds the session weakly, so
/// that the receiver of the session does not keep the session alive.
struct SessionHostTarget {
    session: Weak<TracingSession>,
}

impl mojom::TracingSessionHost for SessionHostTarget {
    fn change_trace_config(&self, config: mojom::TraceConfig) {
        let Some(session) = self.session.upgrade() else {
            return;
        };
        if let Some(config) = TraceConfig::from_mojom(config) {
            session.change_trace_config(config);
        }
    }

    fn disable_tracing(&self) {
        if let Some(session) = self.session.upgrade() {
            session.disable_tracing();
        }
    }

    fn read_buffers(&self, stream: DataPipeProducer, callback: Box<dyn FnOnce()>) {
        if let Some(session) = self.session.upgrade() {
            session.read_buffers(stream, callback);
        }
    }

    fn request_buffer_usage(&self, callback: Box<dyn FnOnce(bool, f32, bool)>) {
        if let Some(session) = self.session.upgrade() {
            session.request_buffer_usage(callback);
        }
    }

    fn disable_tracing_and_emit_json(
        &self,
        agent_label_filter: String,
        stream: DataPipeProducer,
        callback: Box<dyn FnOnce()>,
    ) {
        if let Some(session) = self.session.upgrade() {
            session.disable_tracing_and_emit_json(agent_label_filter, stream, callback);
        }
    }

    fn flush(&self, timeout: TimeDelta, callback: Box<dyn FnOnce(bool)>) {
        if let Some(session) = self.session.upgrade() {
            session.flush(timeout, callback);
        }
    }
}

/// The `mojom::ConsumerHost` of a self-owned receiver: it owns the host.
struct ConsumerHostTarget {
    host: Rc<ConsumerHost>,
    files: Rc<dyn MojomFileConverter>,
}

impl mojom::ConsumerHost for ConsumerHostTarget {
    fn enable_tracing(
        &self,
        tracing_session_host: PendingReceiver<dyn mojom::TracingSessionHost>,
        tracing_session_client: PendingRemote<dyn mojom::TracingSessionClient>,
        config: mojom::TraceConfig,
        output_file: Option<MojomFile>,
    ) {
        let Some(config) = TraceConfig::from_mojom(config) else {
            return;
        };
        let output_file = output_file.and_then(|file| self.files.file_from_mojom(file));
        self.host.enable_tracing(
            tracing_session_host,
            tracing_session_client,
            config,
            output_file,
        );
    }

    fn clone_session(
        &self,
        tracing_session_host: PendingReceiver<dyn mojom::TracingSessionHost>,
        tracing_session_client: PendingRemote<dyn mojom::TracingSessionClient>,
        unguessable_name: MojomUnguessableToken,
        callback: Box<dyn FnOnce(bool, String, MojomToken)>,
    ) {
        let Some(uuid) = UnguessableToken::deserialize(unguessable_name.high, unguessable_name.low)
        else {
            return;
        };
        self.host
            .clone_session(tracing_session_host, tracing_session_client, uuid, callback);
    }

    fn query_service_state(&self, callback: Box<dyn FnOnce(bool, Vec<u8>)>) {
        self.host.query_service_state(callback);
    }
}

thread_local! {
    /// The self-owned receivers of the hosts, by their ID. An entry is removed
    /// when its pipe closes, and that drops the host.
    static CONSUMER_RECEIVERS: RefCell<BTreeMap<u64, Receiver<dyn mojom::ConsumerHost>>> =
        const { RefCell::new(BTreeMap::new()) };
    /// The ID of the next self-owned receiver.
    static NEXT_CONSUMER_RECEIVER_ID: Cell<u64> = const { Cell::new(0) };
}

/// `ConsumerHost::BindConsumerReceiver`: makes a host that lives as long as its
/// pipe.
pub fn bind_consumer_receiver(
    service: Rc<PerfettoService>,
    services: Rc<dyn PerfettoConsumerServices>,
    queue: TaskQueue,
    files: Rc<dyn MojomFileConverter>,
    receiver: PendingReceiver<dyn mojom::ConsumerHost>,
) {
    let host = ConsumerHost::new(service, services, queue);
    let id = NEXT_CONSUMER_RECEIVER_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    let target: Rc<dyn mojom::ConsumerHost> = Rc::new(ConsumerHostTarget { host, files });
    let bound = receiver.bind(target);
    bound.set_disconnect_handler(move || {
        let removed = CONSUMER_RECEIVERS.with(|receivers| receivers.borrow_mut().remove(&id));
        drop(removed);
    });
    CONSUMER_RECEIVERS.with(|receivers| {
        receivers.borrow_mut().insert(id, bound);
    });
}
