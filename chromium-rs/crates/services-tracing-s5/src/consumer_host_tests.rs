// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the 16 `TEST_F` cases of
//! `services/tracing/perfetto/consumer_host_unittest.cc`.
//!
//! The C++ cases run a real Perfetto service, a producer connected through
//! mojo and a consumer on another thread. Perfetto is not in the tree, so the
//! fake of this module stands in for the parts of it that the cases look at:
//! the data sources and their instances, the trace buffer, the flushes, the
//! state changes that the service reports, and the service state. The
//! producer is held by the fake service, not connected through mojo.
//!
//! Differences from the C++ cases:
//! - The Perfetto protobufs are not in the tree. A test packet is its test
//!   string, `d00df00d`, as its whole payload, and a packet is counted by
//!   reading the framing of the data that the consumer host writes. The
//!   `for_testing` field is not read.
//! - `TracingServiceState` and `TrackEventDescriptor` are not protobufs here.
//!   The fake writes the data sources and their descriptors in a format of its
//!   own, and the case reads it back.
//! - `base::trace_event::TraceConfig` is not in the tree. An argument filter is
//!   read from the `"enable_argument_filter":true` entry of the trace config
//!   string, and the empty string has none, as in the C++ default.
//! - The C++ helper `MockProducer::WritePackets` writes ten packets, whatever
//!   count it is given. The port does the same.
//! - The test pipe has room for the largest write, so no write has to wait.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{self, DataPipeConsumer, Receiver, Remote};
use chromium_mojom::mojo::public::mojom::base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_mojom::services::tracing::public::mojom::perfetto_service as mojom;
use services_device_s2::perfetto_session::{BufferStats, TraceStats};
use services_network_s5::tracing::public::cpp::perfetto::trace_packet_tokenizer::TracePacket;
use services_on_device_model_s2::perfetto_service::{
    BadMessageReporter, Dependencies, PerfettoService, ProducerHostFactory,
    ProducerInitializationResult, TracingService, TracingServiceFactory,
};
use services_tracing_s1::custom_event_recorder::ProcessId;
use services_tracing_s1::perfetto_data_source_names::PERFETTO_PRODUCER_NAME_PREFIX;
use services_tracing_s4::perfetto::trace_config::{BufferConfig, DataSource};
use services_tracing_s4::perfetto::{DataSourceConfig, TraceConfig};

use crate::consumer_host::{
    Consumer, ConsumerEndpoint, ConsumerHost, DataSourceInstanceStateChange, ObservableEvents,
    OnSessionClonedArgs, PerfettoConsumerServices, TraceProcessor, TracingSession,
};

/// `kPerfettoTestString`.
const PERFETTO_TEST_STRING: &[u8] = b"d00df00d";
/// `kLargeMessageSize`.
const LARGE_MESSAGE_SIZE: usize = 1024 * 1024;
/// `kDataSourceName`.
const DATA_SOURCE_NAME: &str = "track_event";
/// `kProducerPid`.
const PRODUCER_PID: ProcessId = 1234;
/// The most buffers that the fake accepts in a trace config. The case with
/// too many buffers uses 129, the default buffer and 128 more.
const MAX_BUFFERS: usize = 128;
/// The capacity of the test pipe, larger than any write of the cases.
const PIPE_CAPACITY: usize = 4 * 1024 * 1024;
/// The packet tag of the framing that the consumer host writes.
const PACKET_TAG: u8 = 0x0a;

/// The packets that one writer has not committed yet.
type WriterPackets = Rc<RefCell<Vec<Vec<u8>>>>;
/// The reply of a flush: `success`.
type FlushCallback = Box<dyn FnOnce(bool)>;

/// The state of the fake service that a session has enabled.
struct FakeSession {
    config: TraceConfig,
    enabled: bool,
}

/// One data source that a producer has registered.
struct FakeDataSource {
    name: String,
    descriptor: Vec<u8>,
    started: bool,
    /// The config that the instance got when it started.
    config: Option<DataSourceConfig>,
}

/// The producer of the fake: it is held by the service.
struct FakeProducer {
    name: String,
    data_sources: RefCell<Vec<FakeDataSource>>,
    /// Runs in place of the commit of the writers, on `OnFlush`.
    on_flush: RefCell<Option<Rc<dyn Fn()>>>,
}

/// The state of the fake tracing service.
struct FakeState {
    queue: TaskQueue,
    consumer: RefCell<Option<Rc<dyn Consumer>>>,
    session: RefCell<Option<FakeSession>>,
    producers: RefCell<Vec<Rc<FakeProducer>>>,
    /// The packets that each writer has not committed yet.
    unflushed: RefCell<Vec<WriterPackets>>,
    /// The committed packets, in the trace buffer.
    buffer: RefCell<Vec<Vec<u8>>>,
    /// Flush requests that wait for their reply.
    pending_flushes: RefCell<Vec<FlushCallback>>,
}

impl FakeState {
    fn new(queue: TaskQueue) -> Rc<Self> {
        Rc::new(Self {
            queue,
            consumer: RefCell::new(None),
            session: RefCell::new(None),
            producers: RefCell::new(Vec::new()),
            unflushed: RefCell::new(Vec::new()),
            buffer: RefCell::new(Vec::new()),
            pending_flushes: RefCell::new(Vec::new()),
        })
    }

    /// Runs `call` on the consumer, as a task of the queue.
    fn post_to_consumer(&self, call: impl FnOnce(&dyn Consumer) + 'static) {
        let consumer = self.consumer.borrow().clone();
        self.queue.post(move || {
            if let Some(consumer) = consumer {
                call(consumer.as_ref());
            }
        });
    }

    fn post_state_changes(&self, changes: Vec<DataSourceInstanceStateChange>) {
        self.post_to_consumer(move |consumer| {
            consumer.on_observable_events(&ObservableEvents {
                instance_state_changes: changes,
            });
        });
    }

    /// Starts the data source of `producer` at `index`, if the enabled session
    /// has a data source of that name that the producer passes. The state is
    /// reported as stopped, then as started.
    fn start_data_source(&self, producer: &FakeProducer, index: usize) {
        let name = {
            let sources = producer.data_sources.borrow();
            let Some(source) = sources.get(index) else {
                return;
            };
            source.name.clone()
        };
        let config = {
            let session = self.session.borrow();
            let Some(session) = session.as_ref().filter(|session| session.enabled) else {
                return;
            };
            session
                .config
                .data_sources
                .iter()
                .find(|data_source| {
                    data_source.config.name == name
                        && (data_source.producer_name_filter.is_empty()
                            || data_source.producer_name_filter.contains(&producer.name))
                })
                .map(|data_source| data_source.config.clone())
        };
        let Some(config) = config else {
            return;
        };
        {
            let mut sources = producer.data_sources.borrow_mut();
            if let Some(source) = sources.get_mut(index) {
                source.started = true;
                source.config = Some(config);
            }
        }
        let change = |started| DataSourceInstanceStateChange {
            producer_name: producer.name.clone(),
            data_source_name: name.clone(),
            started,
        };
        self.post_state_changes(vec![change(false)]);
        self.post_state_changes(vec![change(true)]);
    }

    /// Starts every data source of every producer that the session matches.
    fn start_all(&self) {
        let producers = self.producers.borrow().clone();
        for producer in producers {
            let count = producer.data_sources.borrow().len();
            for index in 0..count {
                self.start_data_source(&producer, index);
            }
        }
    }

    /// Stops every started data source. Returns the state changes.
    fn stop_all(&self) -> Vec<DataSourceInstanceStateChange> {
        let mut changes = Vec::new();
        let producers = self.producers.borrow().clone();
        for producer in producers {
            for source in producer.data_sources.borrow_mut().iter_mut() {
                if source.started {
                    source.started = false;
                    source.config = None;
                    changes.push(DataSourceInstanceStateChange {
                        producer_name: producer.name.clone(),
                        data_source_name: source.name.clone(),
                        started: false,
                    });
                }
            }
        }
        changes
    }

    /// Commits the packets of every writer to the trace buffer.
    fn commit_all(&self) {
        let writers = self.unflushed.borrow().clone();
        for writer in writers {
            let packets: Vec<Vec<u8>> = writer.borrow_mut().drain(..).collect();
            self.buffer.borrow_mut().extend(packets);
        }
    }

    /// `OnFlush` of every producer. Runs the hooks without a borrow held, since
    /// a hook may destroy the consumer.
    fn run_flush_hooks(&self) {
        let producers = self.producers.borrow().clone();
        for producer in producers {
            let hook = producer.on_flush.borrow().clone();
            match hook {
                Some(hook) => hook(),
                None => self.commit_all(),
            }
        }
    }
}

/// The consumer side of the fake service.
struct FakeEndpoint {
    state: Rc<FakeState>,
}

impl Drop for FakeEndpoint {
    /// The service drops the pending flushes when the endpoint goes. Their
    /// callbacks then run with `false`.
    fn drop(&mut self) {
        let pending = std::mem::take(&mut *self.state.pending_flushes.borrow_mut());
        drop(pending);
    }
}

impl ConsumerEndpoint for FakeEndpoint {
    fn enable_tracing(&self, config: TraceConfig, _output_file: Option<std::fs::File>) {
        if config.buffers.len() > MAX_BUFFERS {
            // The service rejects the config, so there is no session.
            return;
        }
        *self.state.session.borrow_mut() = Some(FakeSession {
            config,
            enabled: true,
        });
        self.state.start_all();
    }

    fn change_trace_config(&self, config: TraceConfig) {
        if let Some(session) = self.state.session.borrow_mut().as_mut() {
            session.config = config;
        }
    }

    fn disable_tracing(&self) {
        self.state.commit_all();
        let changes = self.state.stop_all();
        if let Some(session) = self.state.session.borrow_mut().as_mut() {
            session.enabled = false;
        }
        if !changes.is_empty() {
            self.state.post_state_changes(changes);
        }
        self.state
            .post_to_consumer(|consumer| consumer.on_tracing_disabled(""));
    }

    fn read_buffers(&self) {
        let bodies = std::mem::take(&mut *self.state.buffer.borrow_mut());
        let packets: Vec<TracePacket> = bodies
            .into_iter()
            .map(|body| {
                let mut packet = TracePacket::default();
                packet.add_slice(&body);
                packet
            })
            .collect();
        self.state
            .post_to_consumer(move |consumer| consumer.on_trace_data(packets, false));
    }

    fn free_buffers(&self) {
        self.state.buffer.borrow_mut().clear();
    }

    fn get_trace_stats(&self) {
        let stats = TraceStats {
            buffer_stats: vec![BufferStats {
                buffer_size: 1,
                ..BufferStats::default()
            }],
        };
        self.state
            .post_to_consumer(move |consumer| consumer.on_trace_stats(true, &stats));
    }

    /// The service drops the callback without running it when no session is
    /// active. Otherwise the producers flush, and the reply comes in a task.
    fn flush(&self, _timeout_ms: u32, callback: Box<dyn FnOnce(bool)>) {
        let active = self
            .state
            .session
            .borrow()
            .as_ref()
            .is_some_and(|session| session.enabled);
        if !active {
            drop(callback);
            return;
        }
        self.state.run_flush_hooks();
        self.state.pending_flushes.borrow_mut().push(callback);
        let state = self.state.clone();
        self.state.queue.post(move || {
            let callbacks = std::mem::take(&mut *state.pending_flushes.borrow_mut());
            for callback in callbacks {
                callback(true);
            }
        });
    }

    /// The fake does not clone sessions.
    fn clone_session(&self, _unique_session_name: &str) {
        self.state.post_to_consumer(|consumer| {
            consumer.on_session_cloned(&OnSessionClonedArgs::default())
        });
    }

    fn query_service_state(&self, callback: Box<dyn FnOnce(bool, Vec<u8>)>) {
        let state = encode_service_state(&self.state.producers.borrow());
        self.state.queue.post(move || callback(true, state));
    }

    fn observe_data_source_instances(&self) {}
}

/// The fake connection of the consumers to the service.
struct FakeServices {
    state: Rc<FakeState>,
}

impl PerfettoConsumerServices for FakeServices {
    fn connect_consumer(&self, consumer: Rc<dyn Consumer>, _uid: u32) -> Box<dyn ConsumerEndpoint> {
        *self.state.consumer.borrow_mut() = Some(consumer);
        Box::new(FakeEndpoint {
            state: self.state.clone(),
        })
    }

    /// No case of this module exports JSON, so the processor takes the data and
    /// writes nothing.
    fn create_trace_processor(&self) -> Box<dyn TraceProcessor> {
        Box::new(EmptyTraceProcessor)
    }
}

struct EmptyTraceProcessor;

impl TraceProcessor for EmptyTraceProcessor {
    fn parse(&self, _data: &[u8]) -> bool {
        true
    }

    fn notify_end_of_file(&self) -> bool {
        true
    }

    fn export_json(&self, _label_filter: Option<&str>, _output: &mut dyn FnMut(&str)) -> bool {
        true
    }
}

/// The writer of one producer: it commits its packets on a flush.
struct FakeTraceWriter {
    unflushed: WriterPackets,
}

impl FakeTraceWriter {
    fn new(state: &FakeState) -> Self {
        let unflushed = Rc::new(RefCell::new(Vec::new()));
        state.unflushed.borrow_mut().push(unflushed.clone());
        Self { unflushed }
    }

    fn write_packet(&self, body: Vec<u8>) {
        self.unflushed.borrow_mut().push(body);
    }
}

/// `ProducerHostFactory` of the fake: no producer is connected through mojo.
struct NoProducerHostFactory;

impl ProducerHostFactory for NoProducerHostFactory {
    fn create_and_initialize(
        &self,
        _on_initial_data_sources_registered: Box<dyn FnOnce()>,
        _producer_client: bindings::PendingRemote<dyn mojom::ProducerClient>,
        _service: &dyn TracingService,
        _name: String,
        _shared_memory: UnsafeSharedMemoryRegion,
        _shared_memory_buffer_page_size_bytes: u64,
    ) -> (ProducerInitializationResult, Rc<dyn mojom::ProducerHost>) {
        (
            ProducerInitializationResult::ProducerEndpointConstructionFailed,
            Rc::new(NoProducerHost),
        )
    }
}

struct NoProducerHost;

impl mojom::ProducerHost for NoProducerHost {
    fn commit_data(&self, _data_request: mojom::CommitDataRequest, _callback: Box<dyn FnOnce()>) {}

    fn register_data_source(&self, _registration_info: mojom::DataSourceRegistration) {}

    fn on_initial_data_sources_registered(&self) {}

    fn update_data_source(&self, _registration_info: mojom::DataSourceRegistration) {}

    fn register_trace_writer(&self, _writer_id: u32, _target_buffer: u32) {}

    fn unregister_trace_writer(&self, _writer_id: u32) {}
}

struct NoTracingServiceFactory;

impl TracingServiceFactory for NoTracingServiceFactory {
    fn create_instance(&self, _task_queue: TaskQueue) -> Box<dyn TracingService> {
        Box::new(NoTracingService)
    }
}

struct NoTracingService;

impl TracingService for NoTracingService {
    fn set_smb_scraping_enabled(&self, _enabled: bool) {}
}

struct NoBadMessageReporter;

impl BadMessageReporter for NoBadMessageReporter {
    fn report_bad_message(&self, _reason: &str) {}
}

/// The client that the session reports to.
#[derive(Default)]
struct TestClient {
    enabled: Cell<bool>,
    disabled: Cell<Option<bool>>,
}

impl mojom::TracingSessionClient for TestClient {
    fn on_tracing_enabled(&self) {
        assert!(!self.enabled.get());
        self.enabled.set(true);
    }

    fn on_tracing_disabled(&self, tracing_succeeded: bool) {
        self.disabled.set(Some(tracing_succeeded));
    }
}

/// The state of the test: the service, the consumer, and the session's ends.
struct Fixture {
    queue: TaskQueue,
    state: Rc<FakeState>,
    perfetto: Rc<PerfettoService>,
    consumer: Rc<RefCell<Option<Rc<ConsumerHost>>>>,
    producer: Option<Rc<FakeProducer>>,
    host: Option<Remote<dyn mojom::TracingSessionHost>>,
    client: Rc<TestClient>,
    client_receiver: Option<Receiver<dyn mojom::TracingSessionClient>>,
    drain: Option<DataPipeConsumer>,
    received: Vec<u8>,
    total_bytes_received: usize,
    data_complete: bool,
    expected_packet: Vec<u8>,
    matching_packets: usize,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let state = FakeState::new(queue.clone());
        let dependencies = Dependencies {
            tracing_service_factory: Rc::new(NoTracingServiceFactory),
            producer_host_factory: Rc::new(NoProducerHostFactory),
            bad_message_reporter: Rc::new(NoBadMessageReporter),
        };
        let perfetto = PerfettoService::new(Some(queue.clone()), dependencies);
        let services: Rc<dyn PerfettoConsumerServices> = Rc::new(FakeServices {
            state: state.clone(),
        });
        let host = ConsumerHost::new(perfetto.clone(), services, queue.clone());
        Self {
            queue,
            state,
            perfetto,
            consumer: Rc::new(RefCell::new(Some(host))),
            producer: None,
            host: None,
            client: Rc::new(TestClient::default()),
            client_receiver: None,
            drain: None,
            received: Vec::new(),
            total_bytes_received: 0,
            data_complete: false,
            expected_packet: Vec::new(),
            matching_packets: 0,
        }
    }

    fn consumer(&self) -> Rc<ConsumerHost> {
        match self.consumer.borrow().as_ref() {
            Some(host) => host.clone(),
            None => panic!("the consumer was destroyed"),
        }
    }

    fn session(&self) -> Rc<TracingSession> {
        match self.consumer().tracing_session_for_testing() {
            Some(session) => session,
            None => panic!("no tracing session"),
        }
    }

    fn producer(&self) -> Rc<FakeProducer> {
        match self.producer.as_ref() {
            Some(producer) => producer.clone(),
            None => panic!("no producer"),
        }
    }

    /// Runs the tasks that are due, then reads what the data pipe holds.
    fn run(&mut self) {
        self.queue.run_until_idle();
        self.pump();
    }

    /// Reads the data pipe. Once its producer is gone and it is empty, the
    /// drainer is done, and the packets of the data are counted.
    fn pump(&mut self) {
        let Some(drain) = self.drain.as_ref() else {
            return;
        };
        loop {
            match drain.read(usize::MAX) {
                Ok(bytes) => {
                    self.total_bytes_received += bytes.len();
                    self.received.extend(bytes);
                }
                Err(_) => {
                    if drain.peer_closed() && !self.data_complete {
                        self.data_complete = true;
                        self.matching_packets =
                            count_matching_packets(&self.received, &self.expected_packet);
                    }
                    break;
                }
            }
        }
    }

    /// Runs until the data of the pipe is complete.
    fn run_until_data_complete(&mut self) {
        self.run();
        assert!(self.data_complete, "the data pipe was not closed");
    }

    /// `EnableTracingWithConfig`: the session gets a pipe to its client and one
    /// to its host.
    fn enable_tracing_with_config(&mut self, config: TraceConfig) {
        let (client_remote, client_receiver) =
            bindings::pipe::<dyn mojom::TracingSessionClient>(&self.queue);
        let client: Rc<dyn mojom::TracingSessionClient> = self.client.clone();
        self.client_receiver = Some(client_receiver.bind(client));
        let (host_remote, host_receiver) =
            bindings::pipe::<dyn mojom::TracingSessionHost>(&self.queue);
        self.host = Some(host_remote.bind());
        self.consumer()
            .enable_tracing(host_receiver, client_remote, config, None);
    }

    fn enable_tracing_with_data_source_name(
        &mut self,
        data_source_name: &str,
        enable_privacy_filtering: bool,
        convert_to_legacy_json: bool,
    ) {
        let mut config = default_trace_config(data_source_name);
        for source in &mut config.data_sources {
            if enable_privacy_filtering {
                source.config.chrome_config.privacy_filtering_enabled = true;
            }
            if convert_to_legacy_json {
                source.config.chrome_config.convert_to_legacy_json = true;
            }
        }
        self.enable_tracing_with_config(config);
    }

    fn is_tracing_enabled(&mut self) -> bool {
        self.run();
        self.client.enabled.get()
    }

    /// `CreateProducer`: the producer of `kProducerPid`.
    fn create_producer(&mut self) {
        let producer = Rc::new(FakeProducer {
            name: format!("{PERFETTO_PRODUCER_NAME_PREFIX}{PRODUCER_PID}"),
            data_sources: RefCell::new(Vec::new()),
            on_flush: RefCell::new(None),
        });
        self.state.producers.borrow_mut().push(producer.clone());
        self.producer = Some(producer);
    }

    /// Registers a data source of the producer. Returns the config of its
    /// instance, if the instance started.
    fn register_data_source(&self, name: &str, descriptor: Vec<u8>) -> Option<DataSourceConfig> {
        let producer = self.producer();
        let index = {
            let mut sources = producer.data_sources.borrow_mut();
            sources.push(FakeDataSource {
                name: name.to_string(),
                descriptor,
                started: false,
                config: None,
            });
            sources.len() - 1
        };
        self.state.start_data_source(&producer, index);
        let sources = producer.data_sources.borrow();
        sources.get(index).and_then(|source| source.config.clone())
    }

    /// `RegisterDataSource(name)`.
    fn register_data_source_by_name(&self, name: &str) {
        self.register_data_source(name, Vec::new());
    }

    /// `CreateTraceWriter(name)`: registers the data source, then makes a writer.
    fn create_trace_writer(&self, name: &str) -> FakeTraceWriter {
        self.register_data_source_by_name(name);
        FakeTraceWriter::new(&self.state)
    }

    /// `GetDataSourceConfig(name)`: the config that the producer gets.
    fn get_data_source_config(&self, name: &str) -> DataSourceConfig {
        match self.register_data_source(name, Vec::new()) {
            Some(config) => config,
            None => panic!("the data source did not start"),
        }
    }

    /// `ReadBuffers` of the session, with a new data pipe.
    fn read_buffers(&mut self) {
        let (producer, consumer) = bindings::data_pipe(PIPE_CAPACITY);
        self.session().read_buffers(producer, Box::new(|| {}));
        self.drain = Some(consumer);
    }

    fn expect_packets(&mut self, testing_str: &[u8]) {
        self.expected_packet = testing_str.to_vec();
        self.matching_packets = 0;
        self.data_complete = false;
    }

    fn matching_packet_count(&self) -> usize {
        self.matching_packets
    }

    fn total_bytes_received(&self) -> usize {
        self.total_bytes_received
    }

    fn add_active_service_pid(&self, pid: ProcessId) {
        self.perfetto.add_active_service_pid(pid);
    }

    fn set_pids_initialized(&self) {
        self.perfetto.set_active_service_pids_initialized();
    }

    /// `ClearConsumer`.
    fn clear_consumer(&mut self) {
        let host = self.consumer.borrow_mut().take();
        drop(host);
    }
}

/// `GetDefaultTraceConfig`: one buffer of 32 MiB, and one data source.
fn default_trace_config(data_source_name: &str) -> TraceConfig {
    let mut config = TraceConfig::default();
    config.buffers.push(BufferConfig {
        size_kb: 32 * 1024,
        ..BufferConfig::default()
    });
    let mut source = DataSource::default();
    source.config.name = data_source_name.to_string();
    source.config.target_buffer = 0;
    config.data_sources.push(source);
    config
}

/// `MockProducer::WritePackets`: writes ten test packets.
fn write_packets(writer: &FakeTraceWriter, _num_packets: usize) {
    for _ in 0..10 {
        writer.write_packet(PERFETTO_TEST_STRING.to_vec());
    }
}

/// `MockProducer::WritePacketBigly`: one packet of `LARGE_MESSAGE_SIZE` bytes.
fn write_packet_bigly(writer: &FakeTraceWriter) {
    let mut payload = vec![b'.'; LARGE_MESSAGE_SIZE];
    if let Some(last) = payload.last_mut() {
        *last = 0;
    }
    writer.write_packet(payload);
}

/// Counts the packets of the consumer's output whose body is `expected`. Each
/// packet is a tag, then a four-byte varint length, then the body.
fn count_matching_packets(data: &[u8], expected: &[u8]) -> usize {
    let mut count = 0;
    let mut rest = data;
    while rest.len() >= 5 {
        if rest[0] != PACKET_TAG {
            break;
        }
        let size = usize::from(rest[1] & 0x7f)
            | (usize::from(rest[2] & 0x7f) << 7)
            | (usize::from(rest[3] & 0x7f) << 14)
            | (usize::from(rest[4] & 0x7f) << 21);
        let end = 5 + size;
        if rest.len() < end {
            break;
        }
        if &rest[5..end] == expected {
            count += 1;
        }
        rest = &rest[end..];
    }
    count
}

/// The stand-in for `base::trace_event::TraceConfig::IsArgumentFilterEnabled`.
fn argument_filter_enabled(trace_config: &str) -> bool {
    trace_config.contains("\"enable_argument_filter\":true")
}

fn push_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn read_bytes(data: &[u8], cursor: &mut usize) -> Option<Vec<u8>> {
    let len_end = cursor.checked_add(4)?;
    let len_bytes: [u8; 4] = data.get(*cursor..len_end)?.try_into().ok()?;
    let len = u32::from_le_bytes(len_bytes) as usize;
    let end = len_end.checked_add(len)?;
    let bytes = data.get(len_end..end)?.to_vec();
    *cursor = end;
    Some(bytes)
}

/// The stand-in for a `TrackEventDescriptor`: the names of the categories.
fn encode_categories(names: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for name in names {
        push_bytes(&mut out, name.as_bytes());
    }
    out
}

fn decode_categories(data: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut cursor = 0;
    while let Some(name) = read_bytes(data, &mut cursor) {
        names.push(String::from_utf8_lossy(&name).into_owned());
    }
    names
}

/// The stand-in for `TracingServiceState`: each data source's name and its
/// descriptor.
fn encode_service_state(producers: &[Rc<FakeProducer>]) -> Vec<u8> {
    let mut out = Vec::new();
    for producer in producers {
        for source in producer.data_sources.borrow().iter() {
            push_bytes(&mut out, source.name.as_bytes());
            push_bytes(&mut out, &source.descriptor);
        }
    }
    out
}

fn decode_service_state(data: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut sources = Vec::new();
    let mut cursor = 0;
    while let Some(name) = read_bytes(data, &mut cursor) {
        let Some(descriptor) = read_bytes(data, &mut cursor) else {
            break;
        };
        sources.push((String::from_utf8_lossy(&name).into_owned(), descriptor));
    }
    sources
}

#[test]
fn enable_and_disable_tracing() {
    let mut f = Fixture::new();
    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);

    f.expect_packets(PERFETTO_TEST_STRING);

    f.disable_tracing_for_test();
    f.read_buffers();

    f.run_until_data_complete();
    assert_eq!(0, f.matching_packet_count());
}

#[test]
fn receive_test_packets() {
    let mut f = Fixture::new();
    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);

    f.create_producer();
    let writer = f.create_trace_writer(DATA_SOURCE_NAME);
    write_packets(&writer, 10);

    f.expect_packets(PERFETTO_TEST_STRING);

    f.disable_tracing_for_test();
    f.read_buffers();

    f.run_until_data_complete();
    assert_eq!(10, f.matching_packet_count());
}

#[test]
fn delete_consumer_when_receiving() {
    let mut f = Fixture::new();
    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);

    f.create_producer();
    let writer = f.create_trace_writer(DATA_SOURCE_NAME);
    write_packets(&writer, 100);

    f.expect_packets(PERFETTO_TEST_STRING);

    f.disable_tracing_for_test();
    f.read_buffers();

    f.clear_consumer();
    f.run_until_data_complete();
}

#[test]
fn flush_producers() {
    let mut f = Fixture::new();
    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);

    f.create_producer();
    let writer = f.create_trace_writer(DATA_SOURCE_NAME);

    f.expect_packets(PERFETTO_TEST_STRING);

    write_packets(&writer, 10);

    let flushed = Rc::new(Cell::new(None));
    let result = flushed.clone();
    f.session().flush(
        TimeDelta::from_secs(10),
        Box::new(move |success| result.set(Some(success))),
    );
    f.run();
    assert_eq!(Some(true), flushed.get());

    f.read_buffers();
    f.run_until_data_complete();
    assert_eq!(10, f.matching_packet_count());
}

#[test]
fn concurrent_flushes() {
    let mut f = Fixture::new();
    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);

    f.create_producer();
    let _writer = f.create_trace_writer(DATA_SOURCE_NAME);

    // Both flushes reach the producer, including the one requested while the
    // other is pending.
    let first = Rc::new(Cell::new(None));
    let second = Rc::new(Cell::new(None));
    let first_result = first.clone();
    let second_result = second.clone();
    let session = f.session();
    session.flush(
        TimeDelta::from_secs(10),
        Box::new(move |success| first_result.set(Some(success))),
    );
    session.flush(
        TimeDelta::from_secs(10),
        Box::new(move |success| second_result.set(Some(success))),
    );
    f.run();

    assert_eq!(Some(true), first.get());
    assert_eq!(Some(true), second.get());
}

#[test]
fn flush_without_active_perfetto_session() {
    let mut f = Fixture::new();
    // The service rejects a config with too many buffers, so the tracing
    // session has no active Perfetto session.
    let mut config = default_trace_config(DATA_SOURCE_NAME);
    for _ in 0..128 {
        config.buffers.push(BufferConfig {
            size_kb: 4,
            ..BufferConfig::default()
        });
    }
    f.enable_tracing_with_config(config);

    // The service drops the flush callback without running it; the flush still
    // fails instead of never replying.
    let flushed = Rc::new(Cell::new(None));
    let result = flushed.clone();
    f.session().flush(
        TimeDelta::ZERO,
        Box::new(move |success| result.set(Some(success))),
    );
    f.run();
    assert_eq!(Some(false), flushed.get());
}

#[test]
fn destroy_consumer_with_pending_flush() {
    let mut f = Fixture::new();
    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);

    f.create_producer();
    let _writer = f.create_trace_writer(DATA_SOURCE_NAME);

    // Destroying the session while the reply to a flush is pending must not
    // lose the reply callback while its pipe is still open.
    let destroyed = Rc::new(Cell::new(false));
    let consumer_slot = f.consumer.clone();
    let destroyed_flag = destroyed.clone();
    let hook: Rc<dyn Fn()> = Rc::new(move || {
        let host = consumer_slot.borrow_mut().take();
        drop(host);
        destroyed_flag.set(true);
    });
    *f.producer().on_flush.borrow_mut() = Some(hook);

    let Some(host) = f.host.as_ref() else {
        panic!("no session host");
    };
    host.call(|session| session.flush(TimeDelta::ZERO, Box::new(|_| {})));
    f.run();
    assert!(destroyed.get());
}

#[test]
fn large_data_size() {
    let mut f = Fixture::new();
    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);

    f.create_producer();
    let writer = f.create_trace_writer(DATA_SOURCE_NAME);
    write_packet_bigly(&writer);

    f.expect_packets(PERFETTO_TEST_STRING);

    f.disable_tracing_for_test();
    f.read_buffers();

    f.run_until_data_complete();
    assert!(f.total_bytes_received() >= LARGE_MESSAGE_SIZE);
}

#[test]
fn notifies_on_tracing_enabled() {
    let mut f = Fixture::new();
    f.set_pids_initialized();

    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);
    assert!(f.is_tracing_enabled());
}

#[test]
fn notifies_on_tracing_enabled_waits_for_producer() {
    let mut f = Fixture::new();
    f.add_active_service_pid(PRODUCER_PID);
    f.set_pids_initialized();

    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);

    // Tracing is only marked as enabled once the expected producer has acked
    // that its data source has started.
    assert!(!f.is_tracing_enabled());

    f.create_producer();
    f.register_data_source_by_name(DATA_SOURCE_NAME);

    assert!(f.is_tracing_enabled());
}

#[test]
fn notifies_on_tracing_enabled_waits_for_filtered_producer() {
    let mut f = Fixture::new();
    f.add_active_service_pid(PRODUCER_PID);
    f.set_pids_initialized();

    // Filter for the expected producer.
    let mut config = default_trace_config(DATA_SOURCE_NAME);
    let filter = format!("{PERFETTO_PRODUCER_NAME_PREFIX}{PRODUCER_PID}");
    config.data_sources[0].producer_name_filter.push(filter);
    f.enable_tracing_with_config(config);

    // Tracing is only marked as enabled once the expected producer has acked
    // that its data source has started.
    assert!(!f.is_tracing_enabled());

    f.create_producer();
    f.register_data_source_by_name(DATA_SOURCE_NAME);

    assert!(f.is_tracing_enabled());
}

#[test]
fn notifies_on_tracing_enabled_does_not_wait_for_unfiltered_producer() {
    let mut f = Fixture::new();
    f.add_active_service_pid(PRODUCER_PID);
    f.set_pids_initialized();

    // Filter for an unexpected producer whose PID is not active.
    let mut config = default_trace_config(DATA_SOURCE_NAME);
    let filter = format!("{PERFETTO_PRODUCER_NAME_PREFIX}{}", PRODUCER_PID + 1);
    config.data_sources[0].producer_name_filter.push(filter);
    f.enable_tracing_with_config(config);

    // Tracing is already enabled: the host does not wait for the producer,
    // since its PID is not in the producer_name_filter.
    assert!(f.is_tracing_enabled());
}

#[test]
fn notifies_on_tracing_enabled_waits_for_producer_and_initialized_pids() {
    let mut f = Fixture::new();
    f.add_active_service_pid(PRODUCER_PID);

    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, false);

    // Tracing is only marked as enabled once the expected producer has acked
    // that its data source has started and once the PIDs are initialized.
    assert!(!f.is_tracing_enabled());

    f.create_producer();
    f.register_data_source_by_name(DATA_SOURCE_NAME);

    assert!(!f.is_tracing_enabled());

    f.set_pids_initialized();
    assert!(f.is_tracing_enabled());
}

#[test]
fn privacy_filter_config() {
    let mut f = Fixture::new();
    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, true, false);

    f.create_producer();

    let config = f.get_data_source_config(DATA_SOURCE_NAME);
    assert!(config.chrome_config.privacy_filtering_enabled);
    assert!(!argument_filter_enabled(&config.chrome_config.trace_config));
}

#[test]
fn no_privacy_filter_with_json_conversion() {
    let mut f = Fixture::new();
    f.enable_tracing_with_data_source_name(DATA_SOURCE_NAME, false, true);

    f.create_producer();

    let config = f.get_data_source_config(DATA_SOURCE_NAME);
    assert!(!config.chrome_config.privacy_filtering_enabled);
    assert!(!argument_filter_enabled(&config.chrome_config.trace_config));
}

#[test]
fn query_service_state() {
    let mut f = Fixture::new();
    f.create_producer();

    let descriptor = encode_categories(&["my_test_category"]);
    f.register_data_source(DATA_SOURCE_NAME, descriptor);

    let answer = Rc::new(RefCell::new(None));
    let answer_slot = answer.clone();
    f.consumer()
        .query_service_state(Box::new(move |success, data| {
            *answer_slot.borrow_mut() = Some((success, data));
        }));
    f.run();

    let Some((success, data)) = answer.borrow_mut().take() else {
        panic!("the service state was not reported");
    };
    assert!(success);
    let sources = decode_service_state(&data);
    let found = sources
        .iter()
        .find(|(name, _)| name == DATA_SOURCE_NAME)
        .map(|(_, descriptor)| {
            decode_categories(descriptor).contains(&"my_test_category".to_string())
        });
    assert_eq!(Some(true), found);
}

impl Fixture {
    /// `DisableTracing()` of the session.
    fn disable_tracing_for_test(&self) {
        self.session().disable_tracing();
    }
}
