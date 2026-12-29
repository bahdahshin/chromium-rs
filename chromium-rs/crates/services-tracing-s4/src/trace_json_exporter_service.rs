// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/trace_json_exporter_service.h` and `.cc`.
//!
//! The service reads a serialized trace from a data pipe, and writes it back
//! as JSON to another data pipe. The trace processing is Perfetto's, which is
//! not ported. It is the trait [`TraceProcessor`], which the caller supplies
//! through a [`TraceProcessorFactory`].
//!
//! Differences from the C++:
//!
//! - The export runs on the calling thread. The C++ runs it on a background
//!   sequence. Its data pipes are single-threaded, so they cannot move there.
//!   The callback of [`TraceJsonExporter::export_json`] is not run before the
//!   call returns: it is posted to the [`TaskQueue`] that the service is given,
//!   as the C++ posts it to the current sequence.
//! - A data pipe cannot be waited on here. When the proto pipe is empty but
//!   still open, or the JSON pipe is full, the export fails. The C++ waits.
//! - A write that reports zero bytes written, without an error, also fails the
//!   export, as a full pipe does. The C++ would write again at once.
//! - A second `ExportJson` during an export is ignored, and its callback is not
//!   run. The C++ reports a bad message to close the pipe, and this port has no
//!   pipe to close.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{
    DataPipeConsumer, DataPipeError, DataPipeProducer, PendingReceiver, ReceiverSet,
};
use chromium_mojom::services::tracing::public::mojom::trace_json_exporter::TraceJsonExporter;

/// The most bytes that are read from the proto pipe at a time.
const DRAIN_CHUNK_BYTES: usize = 64 * 1024;

/// The JSON is written to the pipe once this many bytes are buffered.
const BUFFER_LIMIT_IN_BYTES: usize = 100 * 1024;

/// A predicate on the label of an agent. The label may be missing.
pub type LabelFilter<'a> = &'a dyn Fn(Option<&str>) -> bool;

/// `perfetto::trace_processor::TraceProcessorStorage` and the JSON export that
/// it runs. The errors are the messages of the Perfetto statuses.
pub trait TraceProcessor {
    /// `Parse(TraceBlobView)`: adds one chunk of the serialized trace.
    fn parse(&mut self, data: &[u8]) -> Result<(), String>;

    /// `NotifyEndOfFile()`.
    fn notify_end_of_file(&mut self) -> Result<(), String>;

    /// `json::ExportJson`. Each piece of JSON is passed to `output` in order. A
    /// `label_filter` that is `Some` is called with the label of each agent, and
    /// only the agents for which it returns true are exported. A label may be
    /// `None`. An error from `output` stops the export.
    fn export_json(
        &mut self,
        output: &mut dyn FnMut(&str) -> Result<(), String>,
        label_filter: Option<LabelFilter<'_>>,
    ) -> Result<(), String>;
}

/// Makes the trace processor of one export. The C++ creates it with
/// `TraceProcessorStorage::CreateInstance(Config())`.
pub trait TraceProcessorFactory {
    /// The processor that this factory makes.
    type Processor: TraceProcessor;

    /// Creates a new processor.
    fn create_instance(&self) -> Self::Processor;
}

/// The part of a data pipe producer that the JSON writer uses.
pub trait JsonStream {
    /// `WriteData`. Writes as much as fits, and returns how much that is.
    fn write_some(&mut self, data: &[u8]) -> Result<usize, DataPipeError>;

    /// `mojo::Wait(WRITABLE)`. Returns false when the pipe cannot be waited on
    /// here, so that the write fails.
    fn wait_writable(&mut self) -> bool;
}

impl JsonStream for DataPipeProducer {
    fn write_some(&mut self, data: &[u8]) -> Result<usize, DataPipeError> {
        self.write(data)
    }

    fn wait_writable(&mut self) -> bool {
        false
    }
}

/// `JsonPipeOutputWriter`: buffers the JSON, and writes it to the pipe in
/// blocks of about 100 KiB.
struct JsonPipeOutputWriter<S: JsonStream> {
    stream: Option<S>,
    buffer: String,
}

impl<S: JsonStream> JsonPipeOutputWriter<S> {
    fn new(stream: S) -> Self {
        Self {
            stream: Some(stream),
            // Each string is written before the limit is checked, so the buffer
            // goes a little over the limit. The extra room avoids most reallocs.
            buffer: String::with_capacity(BUFFER_LIMIT_IN_BYTES * 5 / 4),
        }
    }

    /// `AppendString`.
    fn append_string(&mut self, string: &str) -> Result<(), String> {
        if self.stream.is_none() {
            return Err("JSON output stream is closed".to_string());
        }
        self.buffer.push_str(string);
        if self.buffer.len() > BUFFER_LIMIT_IN_BYTES {
            return self.write_buffer();
        }
        Ok(())
    }

    /// `Flush`: writes what is left, then closes the stream.
    fn flush(&mut self) -> bool {
        let Some(_) = self.stream else {
            return false;
        };
        let ok = self.buffer.is_empty() || self.write_buffer().is_ok();
        self.stream = None;
        ok
    }

    /// `WriteBuffer`. On failure the stream is closed and the buffer dropped.
    fn write_buffer(&mut self) -> Result<(), String> {
        let disconnected = |this: &mut Self| {
            this.stream = None;
            this.buffer.clear();
            Err("JSON output stream disconnected".to_string())
        };
        let Some(stream) = self.stream.as_mut() else {
            return disconnected(self);
        };
        let mut bytes: &[u8] = self.buffer.as_bytes();
        while !bytes.is_empty() {
            match stream.write_some(bytes) {
                Ok(written) if written > 0 => bytes = bytes.get(written..).unwrap_or(&[]),
                Ok(_) | Err(DataPipeError::ShouldWait) => {
                    if !stream.wait_writable() {
                        return disconnected(self);
                    }
                }
                Err(DataPipeError::Closed) => return disconnected(self),
            }
        }
        self.buffer.clear();
        Ok(())
    }
}

/// `Worker::RunExport`: the end of the trace, then the JSON export.
fn run_export<P: TraceProcessor, S: JsonStream>(
    processor: &mut P,
    agent_label_filter: &str,
    json_stream: S,
) -> bool {
    if processor.notify_end_of_file().is_err() {
        return false;
    }

    let filter = |label: Option<&str>| label.is_some_and(|label| label == agent_label_filter);
    let label_filter: Option<LabelFilter<'_>> = if agent_label_filter.is_empty() {
        None
    } else {
        Some(&filter)
    };

    let mut output_writer = JsonPipeOutputWriter::new(json_stream);
    if processor
        .export_json(&mut |text| output_writer.append_string(text), label_filter)
        .is_err()
    {
        return false;
    }
    output_writer.flush()
}

/// `Worker`: drains the proto pipe into the processor, then exports.
fn run_worker<P: TraceProcessor, S: JsonStream>(
    mut processor: P,
    agent_label_filter: &str,
    proto_stream: &DataPipeConsumer,
    json_stream: S,
) -> bool {
    let mut json_stream = Some(json_stream);
    loop {
        match proto_stream.read(DRAIN_CHUNK_BYTES) {
            Ok(data) => {
                if data.is_empty() {
                    continue;
                }
                if processor.parse(&data).is_err() {
                    // The C++ logs the message here, then finishes with failure.
                    return false;
                }
            }
            Err(DataPipeError::Closed) => {
                // `OnDataComplete`. The stream is taken once, as the C++ moves it.
                let Some(stream) = json_stream.take() else {
                    return false;
                };
                return run_export(&mut processor, agent_label_filter, stream);
            }
            Err(DataPipeError::ShouldWait) => return false,
        }
    }
}

/// `tracing::TraceJsonExporterService`.
pub struct TraceJsonExporterService<F: TraceProcessorFactory> {
    factory: F,
    worker_running: Cell<bool>,
    /// The current sequence, where the callbacks of `ExportJson` are posted.
    task_queue: TaskQueue,
}

impl<F: TraceProcessorFactory + 'static> TraceJsonExporterService<F> {
    /// The constructor. The service is bound to `receivers` by [`Self::bind`].
    /// The callbacks of `ExportJson` are posted to `task_queue`, as
    /// `BindPostTaskToCurrentDefault` posts them in C++.
    pub fn new(factory: F, task_queue: TaskQueue) -> Self {
        Self {
            factory,
            worker_running: Cell::new(false),
            task_queue,
        }
    }

    /// Binds `receiver` to this service. The receiver set keeps the service
    /// alive while the receiver is connected. Returns the receiver's ID.
    pub fn bind(
        self: &Rc<Self>,
        receivers: &ReceiverSet<dyn TraceJsonExporter>,
        receiver: PendingReceiver<dyn TraceJsonExporter>,
    ) -> u64 {
        let target: Rc<dyn TraceJsonExporter> = self.clone();
        receivers.add(target, receiver)
    }
}

impl<F: TraceProcessorFactory + 'static> TraceJsonExporter for TraceJsonExporterService<F> {
    /// `ExportJson`. The callback gets whether the export succeeded.
    fn export_json(
        &self,
        agent_label_filter: String,
        proto_stream: DataPipeConsumer,
        json_stream: DataPipeProducer,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        if self.worker_running.get() {
            // The C++ reports a bad message here, which closes the pipe.
            return;
        }
        self.worker_running.set(true);
        let processor = self.factory.create_instance();
        let success = run_worker(processor, &agent_label_filter, &proto_stream, json_stream);
        self.worker_running.set(false);
        self.task_queue.post(move || callback(success));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::data_pipe;
    use std::cell::RefCell;

    /// A processor for the tests. Each line of the trace, `label:value`, is one
    /// event, and the export writes one JSON event per line with its label. Data
    /// that contains `BAD` fails to parse.
    #[derive(Default)]
    struct FakeProcessor {
        trace: Vec<u8>,
        end_of_file_fails: bool,
        /// A byte that makes `parse` fail when it is in the data. The choice of
        /// byte is the fake's, since Perfetto's parser is not ported.
        reject_byte: Option<u8>,
    }

    impl TraceProcessor for FakeProcessor {
        fn parse(&mut self, data: &[u8]) -> Result<(), String> {
            if data.windows(3).any(|window| window == b"BAD") {
                return Err("malformed".to_string());
            }
            if self.reject_byte.is_some_and(|byte| data.contains(&byte)) {
                return Err("malformed".to_string());
            }
            self.trace.extend_from_slice(data);
            Ok(())
        }

        fn notify_end_of_file(&mut self) -> Result<(), String> {
            if self.end_of_file_fails {
                Err("truncated".to_string())
            } else {
                Ok(())
            }
        }

        fn export_json(
            &mut self,
            output: &mut dyn FnMut(&str) -> Result<(), String>,
            label_filter: Option<LabelFilter<'_>>,
        ) -> Result<(), String> {
            output("{\"traceEvents\":[")?;
            let mut first = true;
            let trace = String::from_utf8_lossy(&self.trace).into_owned();
            for line in trace.lines() {
                let label = line.split(':').next().unwrap_or("").to_string();
                if let Some(filter) = label_filter {
                    if !filter(Some(&label)) {
                        continue;
                    }
                }
                if !first {
                    output(",")?;
                }
                first = false;
                output(&format!("{{\"label\":\"{label}\"}}"))?;
            }
            output("]}")
        }
    }

    struct FakeFactory;

    impl TraceProcessorFactory for FakeFactory {
        type Processor = FakeProcessor;
        fn create_instance(&self) -> FakeProcessor {
            FakeProcessor::default()
        }
    }

    /// Runs one export of `chunks` through the trait method. Returns the
    /// callback result and the bytes that the JSON pipe received.
    fn run_export(chunks: &[&[u8]], label: &str, json_capacity: usize) -> (bool, String) {
        let queue = TaskQueue::default();
        let service = TraceJsonExporterService::new(FakeFactory, queue.clone());
        let (proto_producer, proto_consumer) = data_pipe(1 << 20);
        let (json_producer, json_consumer) = data_pipe(json_capacity);
        for chunk in chunks {
            let written = proto_producer.write(chunk);
            assert_eq!(Ok(chunk.len()), written);
        }
        drop(proto_producer);

        let result: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        TraceJsonExporter::export_json(
            &service,
            label.to_string(),
            proto_consumer,
            json_producer,
            Box::new(move |success| *sink.borrow_mut() = Some(success)),
        );
        queue.run_until_idle();
        let success = result.borrow().unwrap_or(false);
        let bytes = json_consumer.read(usize::MAX).unwrap_or_default();
        (success, String::from_utf8_lossy(&bytes).into_owned())
    }

    #[test]
    fn export_writes_the_json_and_reports_success() {
        let (success, json) = run_export(&[b"a:1\n", b"b:2\n"], "", 1 << 16);
        assert!(success);
        assert_eq!(
            "{\"traceEvents\":[{\"label\":\"a\"},{\"label\":\"b\"}]}",
            json
        );
    }

    #[test]
    fn agent_label_filter_keeps_only_matching_agents() {
        let (success, json) = run_export(&[b"a:1\n", b"b:2\n", b"a:3\n"], "a", 1 << 16);
        assert!(success);
        assert_eq!(
            "{\"traceEvents\":[{\"label\":\"a\"},{\"label\":\"a\"}]}",
            json
        );
    }

    #[test]
    fn malformed_trace_fails_without_export() {
        let (success, json) = run_export(&[b"a:1\n", b"BAD\n"], "", 1 << 16);
        assert!(!success);
        assert!(json.is_empty());
    }

    #[test]
    fn export_valid_trace_to_json() {
        // As ExportValidTraceToJson. The fake reads `label:value` lines instead
        // of protos, so the event is the line, and its label is the name. The
        // JSON is the fake's, not Perfetto's: only the event is checked.
        let (success, json) = run_export(&[b"MyTestEvent:test_cat\n"], "", 1 << 16);
        assert!(success);
        assert_eq!("{\"traceEvents\":[{\"label\":\"MyTestEvent\"}]}", json);
    }

    #[test]
    fn export_with_agent_label_filter() {
        // As ExportWithAgentLabelFilter, with the label `traceEvents`. The
        // filter keeps the events of that label and drops the others. The fake
        // always writes the top-level wrapper, which is Perfetto's choice in the
        // C++ and is not checked here.
        let (success, json) = run_export(
            &[b"traceEvents:FilteredEvent\n", b"other:Dropped\n"],
            "traceEvents",
            1 << 16,
        );
        assert!(success);
        assert!(json.contains("{\"label\":\"traceEvents\"}"), "{json}");
        assert!(!json.contains("\"other\""), "filtered label kept in {json}");
    }

    #[test]
    fn export_malformed_trace_does_not_crash() {
        // As ExportMalformedTraceDoesNotCrash: 128 bytes of 0xff fail to parse,
        // so the export fails and writes no JSON. The fake rejects 0xff bytes.
        // Which bytes Perfetto's parser rejects is not checked here.
        let processor = FakeProcessor {
            reject_byte: Some(0xff),
            ..Default::default()
        };
        let (proto_producer, proto_consumer) = data_pipe(1 << 16);
        assert_eq!(Ok(128), proto_producer.write(&[0xffu8; 128]));
        drop(proto_producer);
        let (json_producer, json_consumer) = data_pipe(1 << 16);
        assert!(!run_worker(processor, "", &proto_consumer, json_producer));
        let bytes = json_consumer.read(usize::MAX).unwrap_or_default();
        assert!(bytes.is_empty());
    }

    #[test]
    fn end_of_file_error_fails_the_export() {
        // A processor that fails at the end of the file. The worker is run
        // directly, because the factory makes processors that succeed.
        let processor = FakeProcessor {
            end_of_file_fails: true,
            ..Default::default()
        };
        let (proto_producer, proto_consumer) = data_pipe(1 << 16);
        drop(proto_producer);
        let (json_producer, _json_consumer) = data_pipe(1 << 16);
        assert!(!run_worker(processor, "", &proto_consumer, json_producer));
    }

    #[test]
    fn closed_json_consumer_fails_small_export() {
        // The JSON is written in Flush(), which fails on a closed pipe.
        let (proto_producer, proto_consumer) = data_pipe(1 << 16);
        assert_eq!(Ok(4), proto_producer.write(b"a:1\n"));
        drop(proto_producer);
        let (json_producer, json_consumer) = data_pipe(1 << 16);
        drop(json_consumer);
        assert!(!run_worker(
            FakeProcessor::default(),
            "",
            &proto_consumer,
            json_producer
        ));
    }

    #[test]
    fn json_is_written_in_blocks_past_the_buffer_limit() {
        // Each event is about 4 KiB, so more than 100 KiB of JSON is written
        // during the export, not only at the flush.
        let label = "x".repeat(4000);
        let chunks: Vec<Vec<u8>> = (0..40)
            .map(|_| format!("{label}:1\n").into_bytes())
            .collect();
        let refs: Vec<&[u8]> = chunks.iter().map(Vec::as_slice).collect();
        let (success, json) = run_export(&refs, "", 1 << 20);
        assert!(success);
        // The prefix is 16 bytes, each event is its label in a 12-byte object,
        // the events are joined by 39 commas, and the suffix is 2 bytes.
        let expected = 16 + 40 * (4000 + 12) + 39 + 2;
        assert_eq!(expected, json.len());
        assert!(json.starts_with("{\"traceEvents\":[{\"label\":\"xxx"));
    }

    #[test]
    fn export_handles_json_consumer_disconnect() {
        // As ExportHandlesJsonConsumerDisconnect, through the service. Each line
        // is one event of the fake processor, and the labels are long enough
        // for the JSON of the second run to go over 100 KiB. Both runs fail.
        for event_count in [1usize, 2000] {
            let queue = TaskQueue::default();
            let service = TraceJsonExporterService::new(FakeFactory, queue.clone());
            let (proto_producer, proto_consumer) = data_pipe(1 << 20);
            let (json_producer, json_consumer) = data_pipe(1 << 16);
            drop(json_consumer);
            let label = "D".repeat(100);
            for _ in 0..event_count {
                let line = format!("{label}:1\n").into_bytes();
                assert_eq!(Ok(line.len()), proto_producer.write(&line));
            }
            drop(proto_producer);
            let result: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
            let sink = result.clone();
            TraceJsonExporter::export_json(
                &service,
                String::new(),
                proto_consumer,
                json_producer,
                Box::new(move |success| *sink.borrow_mut() = Some(success)),
            );
            queue.run_until_idle();
            assert_eq!(Some(false), *result.borrow());
        }
    }

    #[test]
    fn closed_json_consumer_fails_large_export() {
        let label = "y".repeat(4000);
        let chunks: Vec<Vec<u8>> = (0..40)
            .map(|_| format!("{label}:1\n").into_bytes())
            .collect();
        let (proto_producer, proto_consumer) = data_pipe(1 << 20);
        for chunk in &chunks {
            assert_eq!(Ok(chunk.len()), proto_producer.write(chunk));
        }
        drop(proto_producer);
        let (json_producer, json_consumer) = data_pipe(1 << 16);
        drop(json_consumer);
        assert!(!run_worker(
            FakeProcessor::default(),
            "",
            &proto_consumer,
            json_producer
        ));
    }

    #[test]
    fn callback_is_posted_and_runs_after_export_json_returns() {
        let queue = TaskQueue::default();
        let service = TraceJsonExporterService::new(FakeFactory, queue.clone());
        let (proto_producer, proto_consumer) = data_pipe(1 << 16);
        assert_eq!(Ok(4), proto_producer.write(b"a:1\n"));
        drop(proto_producer);
        let (json_producer, json_consumer) = data_pipe(1 << 16);
        let result: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        TraceJsonExporter::export_json(
            &service,
            String::new(),
            proto_consumer,
            json_producer,
            Box::new(move |success| *sink.borrow_mut() = Some(success)),
        );
        // The export has run, but the callback is only posted.
        assert_eq!(None, *result.borrow());
        assert_eq!(1, queue.pending_count());
        queue.run_until_idle();
        assert_eq!(Some(true), *result.borrow());
        let bytes = json_consumer.read(usize::MAX).unwrap_or_default();
        assert!(!bytes.is_empty());
    }
}
