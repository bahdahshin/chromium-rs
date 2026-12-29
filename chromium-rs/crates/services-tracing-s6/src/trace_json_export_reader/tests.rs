// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/trace_json_export_reader_unittest.cc`.
//!
//! The C++ tests wait in real time for the pipes and the timers. These tests
//! run the [`TaskQueue`] in steps of mock time instead, which is deterministic.
//! The drainer is a polling one: every millisecond it reads the JSON stream and
//! reports what it read, as `mojo::DataPipeDrainer` does.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{
    DataPipeConsumer, DataPipeError, DataPipeProducer, PendingReceiver, Receiver,
};
use chromium_mojom::services::tracing::public::mojom::perfetto_service::{
    TraceConfig, TracingSessionHost,
};
use chromium_mojom::services::tracing::public::mojom::trace_json_exporter::TraceJsonExporter;
use services_network_s4::empty_url_loader_client::{
    DataPipeDrainer, DataPipeDrainerClient, DataPipeDrainerFactory,
};

use super::{ExporterBinder, Limits, OnCompleteCallback, ReaderContext, TraceJsonExportReader};

/// The interval of the polling drainer.
const POLL_INTERVAL: TimeDelta = TimeDelta::from_millis(1);

/// The most bytes that the polling drainer reads at once.
const DRAIN_CHUNK: usize = 64 * 1024;

/// The `TracingSessionHost` of the C++ tests: `ReadBuffers()` closes the stream.
struct FakeTracingSessionHost;

impl TracingSessionHost for FakeTracingSessionHost {
    fn change_trace_config(&self, _config: TraceConfig) {}

    fn disable_tracing(&self) {}

    fn read_buffers(&self, stream: DataPipeProducer, callback: Box<dyn FnOnce()>) {
        drop(stream);
        callback();
    }

    fn request_buffer_usage(&self, _callback: Box<dyn FnOnce(bool, f32, bool)>) {}

    fn disable_tracing_and_emit_json(
        &self,
        _agent_label_filter: String,
        _stream: DataPipeProducer,
        _callback: Box<dyn FnOnce()>,
    ) {
    }

    fn flush(&self, _timeout: TimeDelta, _callback: Box<dyn FnOnce(bool)>) {}
}

/// What a test does when `ExportJson()` arrives: it gets the exporter, the
/// proto stream, the JSON stream and the reply callback.
type ExportHandler = Box<
    dyn FnOnce(&FakeTraceJsonExporter, DataPipeConsumer, DataPipeProducer, Box<dyn FnOnce(bool)>),
>;

/// A configurable `TraceJsonExporter`, as in the C++ test. The receiver is kept
/// here, so that a test can drop it to simulate a crash.
struct FakeTraceJsonExporter {
    handler: RefCell<Option<ExportHandler>>,
    receiver: RefCell<Option<Receiver<dyn TraceJsonExporter>>>,
}

impl TraceJsonExporter for FakeTraceJsonExporter {
    fn export_json(
        &self,
        _agent_label_filter: String,
        proto_stream: DataPipeConsumer,
        json_stream: DataPipeProducer,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let handler = self.handler.take();
        if let Some(handler) = handler {
            handler(self, proto_stream, json_stream, callback);
        }
    }
}

fn fake_exporter(
    handler: impl FnOnce(&FakeTraceJsonExporter, DataPipeConsumer, DataPipeProducer, Box<dyn FnOnce(bool)>)
        + 'static,
) -> Rc<FakeTraceJsonExporter> {
    Rc::new(FakeTraceJsonExporter {
        handler: RefCell::new(Some(Box::new(handler))),
        receiver: RefCell::new(None),
    })
}

/// The binder of the C++ test: binds `exporter` to the receiver that the reader
/// asks for, and keeps the receiver. If `on_disconnect` is given, it is set on
/// the receiver here, as the C++ binder does, so it is in place before the
/// reader can reply.
fn binder_for(
    exporter: &Rc<FakeTraceJsonExporter>,
    on_disconnect: Option<Rc<Cell<bool>>>,
) -> ExporterBinder {
    let exporter = exporter.clone();
    Rc::new(move |receiver: PendingReceiver<dyn TraceJsonExporter>| {
        let target: Rc<dyn TraceJsonExporter> = exporter.clone();
        let bound = receiver.bind(target);
        if let Some(flag) = &on_disconnect {
            let flag = flag.clone();
            bound.set_disconnect_handler(move || flag.set(true));
        }
        *exporter.receiver.borrow_mut() = Some(bound);
    })
}

/// A reply callback of `ExportJson()`.
type Completion = Box<dyn FnOnce(bool)>;

/// The `mojo::DataPipeDrainer` of the tests. It polls the JSON stream on the
/// queue. It stops when the drainer is dropped.
struct PollingDrainers {
    queue: TaskQueue,
}

struct Drain {
    body: DataPipeConsumer,
    client: Rc<dyn DataPipeDrainerClient>,
    stopped: Cell<bool>,
}

struct PollingDrainer(Rc<Drain>);

impl Drop for PollingDrainer {
    fn drop(&mut self) {
        self.0.stopped.set(true);
    }
}

impl DataPipeDrainer for PollingDrainer {}

impl DataPipeDrainerFactory for PollingDrainers {
    fn start(
        &self,
        body: DataPipeConsumer,
        client: Rc<dyn DataPipeDrainerClient>,
    ) -> Box<dyn DataPipeDrainer> {
        let drain = Rc::new(Drain {
            body,
            client,
            stopped: Cell::new(false),
        });
        schedule(&self.queue, Rc::downgrade(&drain));
        Box::new(PollingDrainer(drain))
    }
}

fn schedule(queue: &TaskQueue, drain: Weak<Drain>) {
    let next = queue.clone();
    queue.post_delayed(POLL_INTERVAL, move || poll(&next, drain));
}

fn poll(queue: &TaskQueue, drain: Weak<Drain>) {
    let Some(drain) = drain.upgrade() else {
        return;
    };
    loop {
        if drain.stopped.get() {
            return;
        }
        match drain.body.read(DRAIN_CHUNK) {
            Ok(data) => drain.client.on_data_available(&data),
            Err(DataPipeError::ShouldWait) => break,
            Err(DataPipeError::Closed) => {
                drain.client.on_data_complete();
                return;
            }
        }
    }
    schedule(queue, Rc::downgrade(&drain));
}

fn context(queue: &TaskQueue) -> ReaderContext {
    ReaderContext {
        queue: queue.clone(),
        drainers: Rc::new(PollingDrainers {
            queue: queue.clone(),
        }),
    }
}

/// Runs the queue in steps of 1 ms of mock time until `done` holds.
fn run_until(queue: &TaskQueue, done: impl Fn() -> bool) -> bool {
    for _ in 0..10_000 {
        if done() {
            return true;
        }
        queue.fast_forward_by(POLL_INTERVAL);
    }
    done()
}

/// The `on_complete` of a test: records the status it gets.
fn record_completion(outcome: &Rc<RefCell<Option<bool>>>) -> OnCompleteCallback {
    let outcome = outcome.clone();
    Box::new(move |success| *outcome.borrow_mut() = Some(success))
}

#[test]
fn returns_null_when_no_binder_registered() {
    let queue = TaskQueue::default();
    let session_host = FakeTracingSessionHost;
    TraceJsonExportReader::set_exporter_binder(None);

    let reader = TraceJsonExportReader::start(
        &context(&queue),
        &session_host,
        "",
        Box::new(|_| {}),
        Box::new(|_| {}),
    );
    assert!(reader.is_none());
}

#[test]
fn succeeds_when_stream_eof_precedes_export_reply() {
    let queue = TaskQueue::default();
    let session_host = FakeTracingSessionHost;
    let held_callback: Rc<RefCell<Option<Completion>>> = Rc::default();

    let held = held_callback.clone();
    let exporter = fake_exporter(move |_, _proto_stream, json_stream, callback| {
        assert!(json_stream.write(b"{\"ok\":1}").is_ok());
        // Close `json_stream` before replying to `ExportJson()`.
        drop(json_stream);
        *held.borrow_mut() = Some(callback);
    });

    let received: Rc<RefCell<Vec<u8>>> = Rc::default();
    let sink = received.clone();
    let done: Rc<RefCell<Option<bool>>> = Rc::default();
    let reader = TraceJsonExportReader::start_for_testing(
        &context(&queue),
        &session_host,
        "",
        Some(binder_for(&exporter, None)),
        Box::new(move |data| sink.borrow_mut().extend_from_slice(data)),
        record_completion(&done),
        None,
    );
    assert!(reader.is_some());

    assert!(run_until(&queue, || {
        received.borrow().as_slice() == b"{\"ok\":1}" && held_callback.borrow().is_some()
    }));
    assert_eq!(*done.borrow(), None);

    let callback = held_callback.borrow_mut().take();
    if let Some(callback) = callback {
        callback(true);
    }
    assert!(run_until(&queue, || done.borrow().is_some()));
    assert_eq!(*done.borrow(), Some(true));
    assert_eq!(received.borrow().as_slice(), b"{\"ok\":1}");
}

#[test]
fn succeeds_when_export_reply_precedes_stream_eof() {
    let queue = TaskQueue::default();
    let session_host = FakeTracingSessionHost;
    let held_json_stream: Rc<RefCell<Option<DataPipeProducer>>> = Rc::default();

    let held = held_json_stream.clone();
    let exporter = fake_exporter(move |_, _proto_stream, json_stream, callback| {
        assert!(json_stream.write(b"{\"ok\":2}").is_ok());
        // Reply before closing `json_stream`.
        *held.borrow_mut() = Some(json_stream);
        callback(true);
    });

    let received: Rc<RefCell<Vec<u8>>> = Rc::default();
    let sink = received.clone();
    let done: Rc<RefCell<Option<bool>>> = Rc::default();
    // The reader releases the exporter as soon as `ExportJson(true)` arrives,
    // and waits for the end of `json_stream`.
    let disconnected = Rc::new(Cell::new(false));
    let reader = TraceJsonExportReader::start_for_testing(
        &context(&queue),
        &session_host,
        "",
        Some(binder_for(&exporter, Some(disconnected.clone()))),
        Box::new(move |data| sink.borrow_mut().extend_from_slice(data)),
        record_completion(&done),
        None,
    );
    assert!(reader.is_some());

    assert!(run_until(&queue, || disconnected.get()));
    assert_eq!(*done.borrow(), None);

    let json_stream = held_json_stream.borrow_mut().take();
    drop(json_stream);
    assert!(run_until(&queue, || done.borrow().is_some()));
    assert_eq!(*done.borrow(), Some(true));
    assert_eq!(received.borrow().as_slice(), b"{\"ok\":2}");
}

#[test]
fn aborts_on_exporter_disconnect() {
    let queue = TaskQueue::default();
    let session_host = FakeTracingSessionHost;
    let held_json_stream: Rc<RefCell<Option<DataPipeProducer>>> = Rc::default();

    let held = held_json_stream.clone();
    let exporter = fake_exporter(move |fake, _proto_stream, json_stream, _callback| {
        *held.borrow_mut() = Some(json_stream);
        // Simulate a utility process crash: drop the receiver without replying.
        let receiver = fake.receiver.borrow_mut().take();
        drop(receiver);
    });

    let done: Rc<RefCell<Option<bool>>> = Rc::default();
    let reader = TraceJsonExportReader::start_for_testing(
        &context(&queue),
        &session_host,
        "",
        Some(binder_for(&exporter, None)),
        Box::new(|_| {}),
        record_completion(&done),
        None,
    );
    assert!(reader.is_some());

    assert!(run_until(&queue, || done.borrow().is_some()));
    assert_eq!(*done.borrow(), Some(false));
}

#[test]
fn aborts_immediately_on_export_failure_before_stream_eof() {
    let queue = TaskQueue::default();
    let session_host = FakeTracingSessionHost;
    let held_json_stream: Rc<RefCell<Option<DataPipeProducer>>> = Rc::default();

    let held = held_json_stream.clone();
    let exporter = fake_exporter(move |_, _proto_stream, json_stream, callback| {
        // Report failure while keeping `json_stream` open.
        *held.borrow_mut() = Some(json_stream);
        callback(false);
    });

    let done: Rc<RefCell<Option<bool>>> = Rc::default();
    let reader = TraceJsonExportReader::start_for_testing(
        &context(&queue),
        &session_host,
        "",
        Some(binder_for(&exporter, None)),
        Box::new(|_| {}),
        record_completion(&done),
        None,
    );
    assert!(reader.is_some());

    assert!(run_until(&queue, || done.borrow().is_some()));
    assert_eq!(*done.borrow(), Some(false));
}

#[test]
fn enforces_max_output_bytes() {
    let queue = TaskQueue::default();
    let session_host = FakeTracingSessionHost;
    let held_json_stream: Rc<RefCell<Option<DataPipeProducer>>> = Rc::default();

    let held = held_json_stream.clone();
    let exporter = fake_exporter(move |_, _proto_stream, json_stream, callback| {
        let payload = vec![b'A'; 256];
        assert!(json_stream.write(&payload).is_ok());
        *held.borrow_mut() = Some(json_stream);
        callback(true);
    });

    let forwarded: Rc<Cell<usize>> = Rc::default();
    let sink = forwarded.clone();
    let done: Rc<RefCell<Option<bool>>> = Rc::default();
    let limits = Limits {
        max_output_bytes: 64,
        ..Limits::default()
    };
    let reader = TraceJsonExportReader::start_for_testing(
        &context(&queue),
        &session_host,
        "",
        Some(binder_for(&exporter, None)),
        Box::new(move |data| sink.set(sink.get() + data.len())),
        record_completion(&done),
        Some(limits),
    );
    assert!(reader.is_some());

    assert!(run_until(&queue, || done.borrow().is_some()));
    assert_eq!(*done.borrow(), Some(false));
    assert_eq!(forwarded.get(), 0);
}

#[test]
fn enforces_post_export_drain_timeout() {
    let queue = TaskQueue::default();
    let session_host = FakeTracingSessionHost;
    let held_json_stream: Rc<RefCell<Option<DataPipeProducer>>> = Rc::default();

    let held = held_json_stream.clone();
    let exporter = fake_exporter(move |_, _proto_stream, json_stream, callback| {
        // Reply success, then keep `json_stream` open.
        *held.borrow_mut() = Some(json_stream);
        callback(true);
    });

    let done: Rc<RefCell<Option<bool>>> = Rc::default();
    let limits = Limits {
        export_timeout: TimeDelta::from_secs(30),
        post_export_drain_timeout: TimeDelta::from_secs(2),
        ..Limits::default()
    };
    let reader = TraceJsonExportReader::start_for_testing(
        &context(&queue),
        &session_host,
        "",
        Some(binder_for(&exporter, None)),
        Box::new(|_| {}),
        record_completion(&done),
        Some(limits),
    );
    assert!(reader.is_some());

    queue.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(*done.borrow(), None);
    queue.fast_forward_by(TimeDelta::from_secs(2));
    assert_eq!(*done.borrow(), Some(false));
}

#[test]
fn enforces_export_timeout() {
    let queue = TaskQueue::default();
    let session_host = FakeTracingSessionHost;
    let held_json_stream: Rc<RefCell<Option<DataPipeProducer>>> = Rc::default();
    let held_callback: Rc<RefCell<Option<Completion>>> = Rc::default();

    let held = held_json_stream.clone();
    let held_cb = held_callback.clone();
    let exporter = fake_exporter(move |_, _proto_stream, json_stream, callback| {
        // Hang without replying or closing `json_stream`.
        *held.borrow_mut() = Some(json_stream);
        *held_cb.borrow_mut() = Some(callback);
    });

    let done: Rc<RefCell<Option<bool>>> = Rc::default();
    let limits = Limits {
        export_timeout: TimeDelta::from_secs(5),
        ..Limits::default()
    };
    let reader = TraceJsonExportReader::start_for_testing(
        &context(&queue),
        &session_host,
        "",
        Some(binder_for(&exporter, None)),
        Box::new(|_| {}),
        record_completion(&done),
        Some(limits),
    );
    assert!(reader.is_some());

    queue.fast_forward_by(TimeDelta::from_secs(4));
    assert_eq!(*done.borrow(), None);
    queue.fast_forward_by(TimeDelta::from_secs(2));
    assert_eq!(*done.borrow(), Some(false));
}
