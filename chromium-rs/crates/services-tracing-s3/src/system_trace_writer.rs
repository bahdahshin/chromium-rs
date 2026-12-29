// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::SystemTraceWriter` (`services/tracing/public/cpp/perfetto/
//! system_trace_writer.h`).
//!
//! Writes system trace data (ftrace or JSON events) into the Perfetto shared
//! memory. The data is split into small batches, so that a large burst does not
//! exhaust the shared memory, which would lose data.
//!
//! The C++ class is a template over the string type and over the data source
//! that writes the packets. In Rust the string type needs `AsRef<[u8]>` (the C++
//! `std::string` and `RefCountedString`), and the data source is a
//! [`TraceDataSource`]. The C++ `DataSourceType = void` default cannot be used,
//! since `DataSourceType::Trace` is called.
//!
//! The writer calls back into itself from the flush callback, so it is kept in
//! an `Rc<RefCell<_>>`, and the functions take that `Rc`.
//!
//! `TRACE_TIME_TICKS_NOW()` is [`TraceContext::trace_time_ticks_now_ns`]: the
//! context supplies the time, since the trace macros are not ported.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::marker::PhantomData;
use std::rc::Rc;

use chromium_base::task::TaskQueue;

use services_tracing_s2::perfetto_model::TRACE_CLOCK_ID;

/// `SystemTraceWriter::kMaxBatchSizeBytes`: 1 MB.
pub const MAX_BATCH_SIZE_BYTES: usize = 1024 * 1024;

/// `SystemTraceWriter::TraceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceType {
    FTrace,
    Json,
}

/// `internal::GetString`: the bytes of a string. The C++ has one overload for
/// `std::string` and one for `RefCountedString`, and both are `AsRef<[u8]>`.
pub fn get_string<StringType: AsRef<[u8]>>(string: &StringType) -> &[u8] {
    string.as_ref()
}

/// The chrome events of one packet: `ChromeEventBundle`'s `legacy_ftrace_output`
/// or `legacy_json_trace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeEvent<'a> {
    /// `add_legacy_ftrace_output(data, size)`.
    LegacyFtraceOutput(&'a [u8]),
    /// `add_legacy_json_trace()` with `type` `USER_TRACE` and the data.
    LegacyJsonUserTrace(&'a [u8]),
}

/// One trace packet that the writer fills: the timestamp, the clock, and the
/// chrome events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TracePacketFields<'a> {
    /// `set_timestamp(...)`, in nanoseconds.
    pub timestamp_ns: i64,
    /// `set_timestamp_clock_id(kTraceClockId)`.
    pub timestamp_clock_id: i32,
    pub chrome_events: ChromeEvent<'a>,
}

/// The `TraceContext` of a data source: the trace writer of Perfetto.
pub trait TraceContext {
    /// `TRACE_TIME_TICKS_NOW().since_origin().InNanoseconds()`.
    fn trace_time_ticks_now_ns(&self) -> i64;
    /// `ctx.NewTracePacket()`, with the fields written into it.
    fn write_trace_packet(&mut self, packet: TracePacketFields<'_>);
    /// `ctx.Flush(callback)`. The callback is run when the trace data has been
    /// committed.
    fn flush(&mut self, callback: Rc<dyn Fn()>);
}

/// A data source's static `Trace` function: it calls the closure with a
/// context.
pub trait TraceDataSource {
    /// `DataSourceType::Trace(f)`.
    fn trace(f: &mut dyn FnMut(&mut dyn TraceContext));
}

/// `tracing::SystemTraceWriter`.
pub struct SystemTraceWriter<StringType, DataSourceType>
where
    StringType: AsRef<[u8]> + Clone + 'static,
    DataSourceType: TraceDataSource + 'static,
{
    trace_type: TraceType,
    task_queue: Rc<TaskQueue>,
    buffered_data: VecDeque<StringType>,
    current_data_pos: usize,
    current_batch_size: usize,
    waiting_for_ack: bool,
    on_flush_complete_callback: Option<Box<dyn FnOnce()>>,
    weak_self: std::rc::Weak<RefCell<Self>>,
    data_source: PhantomData<DataSourceType>,
}

impl<StringType, DataSourceType> SystemTraceWriter<StringType, DataSourceType>
where
    StringType: AsRef<[u8]> + Clone + 'static,
    DataSourceType: TraceDataSource + 'static,
{
    /// `SystemTraceWriter(target_buffer, trace_type)`. The target buffer is not
    /// used, as in the C++ code. The writer runs on `task_queue`, which is the
    /// current default sequence of the C++ code.
    pub fn new(
        _target_buffer: u32,
        trace_type: TraceType,
        task_queue: Rc<TaskQueue>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                trace_type,
                task_queue,
                buffered_data: VecDeque::new(),
                current_data_pos: 0,
                current_batch_size: 0,
                waiting_for_ack: false,
                on_flush_complete_callback: None,
                weak_self: weak.clone(),
                data_source: PhantomData,
            })
        })
    }

    /// `WriteData(data)`: the data is queued, and written unless a batch is
    /// waiting for its acknowledgement.
    pub fn write_data(this: &Rc<RefCell<Self>>, data: &StringType) {
        let waiting = {
            let mut writer = this.borrow_mut();
            writer.buffered_data.push_back(data.clone());
            writer.waiting_for_ack
        };
        if !waiting {
            Self::write_next_batch(this);
        }
    }

    /// `Flush(on_flush_complete_callback)`: runs the callback once the batch in
    /// flight is acknowledged, or at once (on the queue) if none is.
    pub fn flush(this: &Rc<RefCell<Self>>, on_flush_complete_callback: Box<dyn FnOnce()>) {
        let mut writer = this.borrow_mut();
        if !writer.waiting_for_ack {
            let task_queue = writer.task_queue.clone();
            drop(writer);
            let _ = task_queue.post(on_flush_complete_callback);
            return;
        }
        writer.on_flush_complete_callback = Some(on_flush_complete_callback);
    }

    /// `WriteNextBatch()`.
    fn write_next_batch(this: &Rc<RefCell<Self>>) {
        let mut writer = this.borrow_mut();
        writer.waiting_for_ack = false;
        if writer.buffered_data.is_empty() {
            let callback = writer.on_flush_complete_callback.take();
            drop(writer);
            if let Some(callback) = callback {
                callback();
            }
            return;
        }

        let trace_type = writer.trace_type;
        while writer.current_batch_size < MAX_BATCH_SIZE_BYTES && !writer.buffered_data.is_empty() {
            let (start, data_size) = {
                let Some(front) = writer.buffered_data.front() else {
                    break;
                };
                let front_len = get_string(front).len();
                let data_size = std::cmp::min(
                    MAX_BATCH_SIZE_BYTES - writer.current_batch_size,
                    front_len - writer.current_data_pos,
                );
                (writer.current_data_pos, data_size)
            };
            let data: Vec<u8> = match writer.buffered_data.front() {
                Some(front) => get_string(front)[start..start + data_size].to_vec(),
                None => break,
            };
            DataSourceType::trace(&mut |ctx: &mut dyn TraceContext| {
                let chrome_events = match trace_type {
                    TraceType::FTrace => ChromeEvent::LegacyFtraceOutput(&data),
                    TraceType::Json => ChromeEvent::LegacyJsonUserTrace(&data),
                };
                ctx.write_trace_packet(TracePacketFields {
                    timestamp_ns: ctx.trace_time_ticks_now_ns(),
                    timestamp_clock_id: TRACE_CLOCK_ID.0,
                    chrome_events,
                });
            });
            writer.current_batch_size += data_size;
            writer.current_data_pos += data_size;
            let front_len = writer
                .buffered_data
                .front()
                .map_or(0, |front| get_string(front).len());
            if writer.current_data_pos >= front_len {
                writer.buffered_data.pop_front();
                writer.current_data_pos = 0;
            }
        }

        if writer.current_batch_size >= MAX_BATCH_SIZE_BYTES || writer.buffered_data.is_empty() {
            writer.waiting_for_ack = true;
            writer.current_batch_size = 0;
            let weak = writer.weak_self.clone();
            let task_queue = writer.task_queue.clone();
            // The flush callback posts the next batch to the queue, once the
            // service has acknowledged the batch.
            let flush_callback: Rc<dyn Fn()> = Rc::new(move || {
                let weak = weak.clone();
                let _ = task_queue.post(move || {
                    if let Some(writer) = weak.upgrade() {
                        Self::write_next_batch(&writer);
                    }
                });
            });
            drop(writer);
            DataSourceType::trace(&mut |ctx: &mut dyn TraceContext| {
                ctx.flush(flush_callback.clone());
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static PACKET_LENGTHS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
        static FLUSH_CALLBACKS: RefCell<Vec<Rc<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
    }

    /// A data source that records the packets and the flush requests.
    struct RecordingSource;

    struct RecordingContext;

    impl TraceContext for RecordingContext {
        fn trace_time_ticks_now_ns(&self) -> i64 {
            42
        }
        fn write_trace_packet(&mut self, packet: TracePacketFields<'_>) {
            assert_eq!(packet.timestamp_ns, 42);
            assert_eq!(packet.timestamp_clock_id, TRACE_CLOCK_ID.0);
            let length = match packet.chrome_events {
                ChromeEvent::LegacyJsonUserTrace(data) => data.len(),
                ChromeEvent::LegacyFtraceOutput(_) => panic!("the writer is a JSON writer"),
            };
            PACKET_LENGTHS.with(|lengths| lengths.borrow_mut().push(length));
        }
        fn flush(&mut self, callback: Rc<dyn Fn()>) {
            FLUSH_CALLBACKS.with(|callbacks| callbacks.borrow_mut().push(callback));
        }
    }

    impl TraceDataSource for RecordingSource {
        fn trace(f: &mut dyn FnMut(&mut dyn TraceContext)) {
            f(&mut RecordingContext);
        }
    }

    /// Data larger than one batch is written in 1 MB batches. Each batch waits
    /// for its flush acknowledgement before the next one is written.
    #[test]
    fn large_data_is_written_in_batches_after_acknowledgements() {
        PACKET_LENGTHS.with(|lengths| lengths.borrow_mut().clear());
        FLUSH_CALLBACKS.with(|callbacks| callbacks.borrow_mut().clear());
        let queue = Rc::new(TaskQueue::default());
        let writer: Rc<RefCell<SystemTraceWriter<Vec<u8>, RecordingSource>>> =
            SystemTraceWriter::new(1, TraceType::Json, queue.clone());

        SystemTraceWriter::write_data(&writer, &vec![7_u8; 1_500_000]);
        assert_eq!(
            PACKET_LENGTHS.with(|l| l.borrow().clone()),
            vec![MAX_BATCH_SIZE_BYTES]
        );
        assert_eq!(FLUSH_CALLBACKS.with(|c| c.borrow().len()), 1);

        // The service acknowledges the first batch: the rest is written.
        let ack = FLUSH_CALLBACKS.with(|c| c.borrow()[0].clone());
        ack();
        queue.run_until_idle();
        assert_eq!(
            PACKET_LENGTHS.with(|l| l.borrow().clone()),
            vec![MAX_BATCH_SIZE_BYTES, 1_500_000 - MAX_BATCH_SIZE_BYTES]
        );
        assert_eq!(FLUSH_CALLBACKS.with(|c| c.borrow().len()), 2);
    }

    /// A flush with nothing in flight runs its callback on the queue.
    #[test]
    fn flush_without_data_runs_callback_on_queue() {
        let queue = Rc::new(TaskQueue::default());
        let writer: Rc<RefCell<SystemTraceWriter<Vec<u8>, RecordingSource>>> =
            SystemTraceWriter::new(1, TraceType::FTrace, queue.clone());
        let ran = Rc::new(std::cell::Cell::new(false));
        let flag = ran.clone();
        SystemTraceWriter::flush(&writer, Box::new(move || flag.set(true)));
        assert!(!ran.get());
        queue.run_until_idle();
        assert!(ran.get());
    }
}
