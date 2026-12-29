// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/data_pipe_to_source_stream.h` and
//! `services/network/public/cpp/data_pipe_to_source_stream.cc`.
//!
//! The stream reads the body of a response from a data pipe, and the mojo
//! parts of that are traits here: the consumer end, with two-phase reads
//! (`BeginReadData` and `EndReadData`), and the watcher (`mojo::SimpleWatcher`).
//! The output buffer is a [`WritableIOBuffer`]: the `IOBuffer` of the net
//! stack is read-only in this port.
//!
//! Two differences from the C++ follow from that:
//!
//! - The watcher calls back into the stream through
//!   [`DataPipeToSourceStream::on_readable`]. The owner of the stream calls it
//!   when the watcher is ready, and never from within
//!   [`DataPipeToSourceStream::read`], since the C++ has a `DCHECK` for that.
//! - The stream is not a `net::SourceStream` trait object here, since the
//!   `read` of that trait takes a read-only `IOBuffer`. Its methods are inherent.

use std::rc::Rc;

use net_base_s2::net_error_list::{ERR_INVALID_ARGUMENT, ERR_IO_PENDING};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_http_s1::source_stream_type::SourceStreamType;

/// `MojoResult`, of the reads of a data pipe and of the watcher callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojoResult {
    /// `MOJO_RESULT_OK`.
    Ok,
    /// `MOJO_RESULT_SHOULD_WAIT`: no data yet.
    ShouldWait,
    /// `MOJO_RESULT_FAILED_PRECONDITION`: the producer is gone, and no data
    /// is left.
    FailedPrecondition,
}

/// The consumer end of a data pipe, which has two-phase reads.
pub trait DataPipeConsumerHandle {
    /// `BeginReadData(MOJO_READ_DATA_FLAG_NONE)`. Returns the bytes that can be
    /// read. They stay in the pipe until `end_read_data`. Otherwise it returns
    /// `ShouldWait` or `FailedPrecondition`.
    fn begin_read_data(&mut self) -> Result<&[u8], MojoResult>;

    /// `EndReadData(num_bytes_consumed)`: the first `num_bytes_consumed` bytes
    /// of the last `begin_read_data` are taken out of the pipe.
    fn end_read_data(&mut self, num_bytes_consumed: usize);
}

/// `mojo::SimpleWatcher` with `ArmingPolicy::MANUAL`. The watcher watches the
/// consumer end, for readable and for peer closed. Its callback is the
/// [`DataPipeToSourceStream::on_readable`] of the stream.
pub trait SimpleWatcher {
    /// `ArmOrNotify()`. The callback runs once the pipe is readable, or it is
    /// notified at once. Either way the callback is not run from within this call.
    fn arm_or_notify(&mut self);

    /// `Cancel()`. The callback does not run again until the watcher is armed.
    fn cancel(&mut self);
}

/// A buffer that the stream writes into. It is the `IOBuffer` that the C++
/// `Read` writes through `span()`.
pub trait WritableIOBuffer {
    /// The size of the buffer, which the caller of `read` gives as `buf_size`.
    fn size(&self) -> i32;

    /// `span().copy_prefix_from(src)`: copies `src` to the start of the buffer.
    /// The C++ `CHECK`s that it fits, and the caller of `read` keeps `buf_size`
    /// within the buffer.
    fn copy_prefix_from(&self, src: &[u8]);
}

/// `network::DataPipeToSourceStream`: a source stream that reads the bytes of a
/// data pipe.
pub struct DataPipeToSourceStream {
    /// `body_`. Reset once the pipe is finished.
    body: Option<Box<dyn DataPipeConsumerHandle>>,
    /// `handle_watcher_`.
    handle_watcher: Box<dyn SimpleWatcher>,
    /// `inside_read_`: true while `read` runs.
    inside_read: bool,
    /// `complete_`: the pipe is finished.
    complete: bool,
    /// `output_buf_`: the buffer of the read that is pending.
    output_buf: Option<Rc<dyn WritableIOBuffer>>,
    /// `output_buf_size_`.
    output_buf_size: i32,
    /// `pending_callback_`.
    pending_callback: Option<CompletionOnceCallback>,
}

impl DataPipeToSourceStream {
    /// The constructor. `handle_watcher` must already watch `body`, as the C++
    /// constructor calls `Watch` on it. The C++ task runner of the watcher is
    /// the one that the caller gives the watcher.
    pub fn new(
        body: Box<dyn DataPipeConsumerHandle>,
        handle_watcher: Box<dyn SimpleWatcher>,
    ) -> Self {
        Self {
            body: Some(body),
            handle_watcher,
            inside_read: false,
            complete: false,
            output_buf: None,
            output_buf_size: 0,
            pending_callback: None,
        }
    }

    /// `SourceStream::type()`: the stream is not a filter, so it is `kNone`.
    pub fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    /// `SourceStream::Description()`.
    pub fn description(&self) -> String {
        "DataPipe".to_string()
    }

    /// `SourceStream::MayHaveMoreBytes()`.
    pub fn may_have_more_bytes(&self) -> bool {
        !self.complete
    }

    /// `Read`. Reads at most `buf_size` bytes into `buf`.
    ///
    /// Returns the number of bytes read, where 0 is the end. If the data is not
    /// there yet, it returns `ERR_IO_PENDING`, and `callback` runs once with
    /// the result, when the watcher calls [`Self::on_readable`]. A negative
    /// `buf_size` is an error, where the C++ `CHECK`s.
    pub fn read(
        &mut self,
        buf: Rc<dyn WritableIOBuffer>,
        buf_size: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.inside_read = true;
        let result = self.read_inside(buf, buf_size, callback);
        self.inside_read = false;
        result
    }

    /// The body of `Read`, which runs with `inside_read_` set.
    fn read_inside(
        &mut self,
        buf: Rc<dyn WritableIOBuffer>,
        buf_size: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let Some(body) = self.body.as_mut() else {
            // The pipe was read to the end.
            return 0;
        };
        match body.begin_read_data() {
            Ok(buffer) => {
                let Ok(max) = usize::try_from(buf_size) else {
                    return ERR_INVALID_ARGUMENT;
                };
                let consume = max.min(buffer.len());
                buf.copy_prefix_from(buffer.get(..consume).unwrap_or(buffer));
                body.end_read_data(consume);
                // `consume` is at most `buf_size`, which is an `int`.
                i32::try_from(consume).unwrap_or(i32::MAX)
            }
            Err(MojoResult::FailedPrecondition) => {
                // Finished reading.
                self.finish_reading();
                0
            }
            Err(_) => {
                // Data is not available yet.
                self.pending_callback = Some(callback);
                self.output_buf = Some(buf);
                self.output_buf_size = buf_size;
                self.handle_watcher.arm_or_notify();
                ERR_IO_PENDING
            }
        }
    }

    /// `OnReadable`: the watcher is ready. It completes the pending read.
    pub fn on_readable(&mut self, _result: MojoResult) {
        debug_assert!(
            !self.inside_read,
            "OnReadable is not called from within Read"
        );
        let Some(body) = self.body.as_mut() else {
            return;
        };
        match body.begin_read_data() {
            Ok(buffer) => {
                let (Some(buf), Some(callback)) =
                    (self.output_buf.clone(), self.pending_callback.take())
                else {
                    return;
                };
                let Ok(max) = usize::try_from(self.output_buf_size) else {
                    self.output_buf = None;
                    callback(ERR_INVALID_ARGUMENT);
                    return;
                };
                let consume = max.min(buffer.len());
                buf.copy_prefix_from(buffer.get(..consume).unwrap_or(buffer));
                body.end_read_data(consume);
                self.output_buf = None;
                callback(i32::try_from(consume).unwrap_or(i32::MAX));
            }
            Err(MojoResult::FailedPrecondition) => {
                self.finish_reading();
                self.output_buf = None;
                if let Some(callback) = self.pending_callback.take() {
                    callback(0);
                }
            }
            Err(_) => {
                self.handle_watcher.arm_or_notify();
            }
        }
    }

    /// `FinishReading`: the pipe is at its end. The watcher is cancelled, and
    /// the consumer end is closed.
    fn finish_reading(&mut self) {
        self.complete = true;
        self.handle_watcher.cancel();
        self.body = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::{data_pipe, DataPipeConsumer, DataPipeError, DataPipeProducer};
    use net_base_s2::net_error_list::OK;
    use std::cell::{Cell, RefCell};

    /// The largest read of the pipe into the staging buffer of the test.
    const READ_CHUNK: usize = 4096;

    /// The consumer end of the test pipe. The mojom pipe has no two-phase
    /// reads, so the bytes that `begin_read_data` gives are read into a staging
    /// buffer, and `end_read_data` takes them out of it. The pipe is then
    /// freed earlier than in C++, which the test does not see.
    struct PipeConsumer {
        consumer: DataPipeConsumer,
        staged: Vec<u8>,
    }

    impl DataPipeConsumerHandle for PipeConsumer {
        fn begin_read_data(&mut self) -> Result<&[u8], MojoResult> {
            if self.staged.is_empty() {
                match self.consumer.read(READ_CHUNK) {
                    Ok(bytes) => self.staged = bytes,
                    Err(DataPipeError::ShouldWait) => return Err(MojoResult::ShouldWait),
                    Err(DataPipeError::Closed) => return Err(MojoResult::FailedPrecondition),
                }
            }
            Ok(&self.staged)
        }

        fn end_read_data(&mut self, num_bytes_consumed: usize) {
            self.staged.drain(..num_bytes_consumed);
        }
    }

    /// The watcher of the test. Its state is shared with the test driver.
    struct FakeWatcher {
        armed: Rc<Cell<bool>>,
    }

    impl SimpleWatcher for FakeWatcher {
        fn arm_or_notify(&mut self) {
            self.armed.set(true);
        }

        fn cancel(&mut self) {
            self.armed.set(false);
        }
    }

    /// The output buffer of the test, which holds `size` zero bytes.
    struct TestBuffer {
        storage: RefCell<Vec<u8>>,
    }

    impl TestBuffer {
        fn new(size: usize) -> Rc<Self> {
            Rc::new(Self {
                storage: RefCell::new(vec![0; size]),
            })
        }

        /// The first `count` bytes of the buffer, as the test reads them.
        fn first(&self, count: usize) -> Vec<u8> {
            self.storage.borrow()[..count].to_vec()
        }
    }

    impl WritableIOBuffer for TestBuffer {
        fn size(&self) -> i32 {
            i32::try_from(self.storage.borrow().len()).unwrap_or(i32::MAX)
        }

        fn copy_prefix_from(&self, src: &[u8]) {
            self.storage.borrow_mut()[..src.len()].copy_from_slice(src);
        }
    }

    const BIG_BUFFER_SIZE: i32 = 4096;
    const SMALL_BUFFER_SIZE: i32 = 1;
    const BIG_PIPE_CAPACITY: usize = 4096;
    const SMALL_PIPE_CAPACITY: usize = 1;

    #[derive(Clone, Copy, Debug)]
    enum WriteMode {
        /// `WriteToPipe` tries to write as many bytes as possible.
        EverythingAtOnce,
        /// `WriteToPipe` writes at most one byte at a time.
        OneByteAtATime,
    }

    #[derive(Clone, Copy, Debug)]
    struct Param {
        pipe_capacity: usize,
        buffer_size: i32,
        write_mode: WriteMode,
    }

    /// The eight parameter sets of `INSTANTIATE_TEST_SUITE_P`.
    fn params() -> Vec<Param> {
        let mut all = Vec::new();
        for write_mode in [WriteMode::EverythingAtOnce, WriteMode::OneByteAtATime] {
            for (pipe_capacity, buffer_size) in [
                (BIG_PIPE_CAPACITY, BIG_BUFFER_SIZE),
                (SMALL_PIPE_CAPACITY, BIG_BUFFER_SIZE),
                (BIG_PIPE_CAPACITY, SMALL_BUFFER_SIZE),
                (SMALL_PIPE_CAPACITY, SMALL_BUFFER_SIZE),
            ] {
                all.push(Param {
                    pipe_capacity,
                    buffer_size,
                    write_mode,
                });
            }
        }
        all
    }

    /// `DataPipeToSourceStreamTest`: the stream, its pipe, and the driver that
    /// plays the watcher and the producer.
    struct Harness {
        param: Param,
        output_buffer: Rc<TestBuffer>,
        /// `adapter_`.
        adapter: Option<DataPipeToSourceStream>,
        /// `producer_end_`.
        producer_end: Option<DataPipeProducer>,
        /// The bytes of the message that are not written yet.
        message: Vec<u8>,
        /// Whether the watcher is armed.
        armed: Rc<Cell<bool>>,
        /// Whether the producer has written, or closed, since the last
        /// callback of the watcher.
        ready: bool,
    }

    impl Harness {
        fn new(param: Param) -> Self {
            Self {
                param,
                output_buffer: TestBuffer::new(usize::try_from(param.buffer_size).unwrap_or(0)),
                adapter: None,
                producer_end: None,
                message: Vec::new(),
                armed: Rc::new(Cell::new(false)),
                ready: false,
            }
        }

        fn init(&mut self, message: &[u8]) {
            self.message = message.to_vec();
            let (producer, consumer) = data_pipe(self.param.pipe_capacity);
            self.producer_end = Some(producer);
            self.adapter = Some(DataPipeToSourceStream::new(
                Box::new(PipeConsumer {
                    consumer,
                    staged: Vec::new(),
                }),
                Box::new(FakeWatcher {
                    armed: Rc::clone(&self.armed),
                }),
            ));
        }

        fn close_producer(&mut self) {
            self.producer_end = None;
            self.ready = true;
        }

        /// `WriteToPipe`: writes the message, and closes the producer once all
        /// of it is written.
        fn write_to_pipe(&mut self) {
            if self.message.is_empty() {
                if self.producer_end.is_some() {
                    self.close_producer();
                }
                return;
            }
            let limit = match self.param.write_mode {
                WriteMode::OneByteAtATime => 1,
                WriteMode::EverythingAtOnce => self.message.len(),
            };
            let end = limit.min(self.message.len());
            let Some(producer) = self.producer_end.as_ref() else {
                return;
            };
            match producer.write(&self.message[..end]) {
                Ok(written) => {
                    self.message.drain(..written);
                    self.ready = true;
                    if self.message.is_empty() {
                        self.close_producer();
                    }
                }
                Err(error) => assert_eq!(error, DataPipeError::ShouldWait),
            }
        }

        /// The watcher runs when it is armed and the producer has written.
        /// Returns the result of the callback, which runs once the read is done.
        fn wait_for_result(&mut self, slot: &Cell<Option<i32>>) -> i32 {
            loop {
                if let Some(result) = slot.get() {
                    return result;
                }
                assert!(
                    self.armed.get() && self.ready,
                    "the read would wait forever"
                );
                self.armed.set(false);
                self.ready = false;
                let Some(adapter) = self.adapter.as_mut() else {
                    panic!("the stream is gone");
                };
                adapter.on_readable(MojoResult::Ok);
            }
        }

        /// `ReadLoop`: reads until an error or the end. Returns the error code,
        /// or 0 at the end, and appends the data to `output`.
        fn read_loop(&mut self, output: &mut Vec<u8>) -> i32 {
            loop {
                let slot = Rc::new(Cell::new(None));
                let callback_slot = Rc::clone(&slot);
                let mut rv = {
                    let Some(adapter) = self.adapter.as_mut() else {
                        panic!("the stream is gone");
                    };
                    let target: Rc<dyn WritableIOBuffer> = self.output_buffer.clone();
                    adapter.read(
                        target,
                        self.output_buffer.size(),
                        Box::new(move |result| callback_slot.set(Some(result))),
                    )
                };
                if rv == ERR_IO_PENDING {
                    self.write_to_pipe();
                    rv = self.wait_for_result(&slot);
                }
                let may_have_more = |harness: &Self| {
                    harness
                        .adapter
                        .as_ref()
                        .is_some_and(DataPipeToSourceStream::may_have_more_bytes)
                };
                if rv == OK {
                    assert!(!may_have_more(self));
                    break;
                }
                if rv < OK {
                    assert!(!may_have_more(self));
                    return rv;
                }
                assert!(rv > OK);
                let count = usize::try_from(rv).unwrap_or(0);
                output.extend(self.output_buffer.first(count));
                assert!(may_have_more(self));
            }
            assert!(!self
                .adapter
                .as_ref()
                .is_some_and(DataPipeToSourceStream::may_have_more_bytes));
            0
        }
    }

    #[test]
    fn empty_stream() {
        for param in params() {
            let mut harness = Harness::new(param);
            harness.init(b"");
            let mut output = Vec::new();
            assert_eq!(harness.read_loop(&mut output), OK, "{param:?}");
            assert!(output.is_empty(), "{param:?}");
        }
    }

    #[test]
    fn simple() {
        for param in params() {
            let mut harness = Harness::new(param);
            let message = b"Hello, world!";
            harness.init(message);
            let mut output = Vec::new();
            assert_eq!(harness.read_loop(&mut output), OK, "{param:?}");
            assert_eq!(output, message, "{param:?}");
        }
    }

    #[test]
    fn destructor_closes_consumer_end() {
        for param in params() {
            let mut harness = Harness::new(param);
            let message = b"Hello, world!";
            harness.init(message);
            // Dropping the stream drops the consumer end of the pipe.
            harness.adapter = None;
            let Some(producer) = harness.producer_end.as_ref() else {
                panic!("the producer is still there");
            };
            assert_eq!(
                producer.write(message),
                Err(DataPipeError::Closed),
                "{param:?}"
            );
        }
    }

    #[test]
    fn a_read_after_the_end_gives_zero() {
        let mut harness = Harness::new(params()[0]);
        harness.init(b"");
        let mut output = Vec::new();
        assert_eq!(harness.read_loop(&mut output), OK);
        // The pipe is finished, so a read gives zero at once, without waiting.
        let slot = Rc::new(Cell::new(None));
        let callback_slot = Rc::clone(&slot);
        let Some(adapter) = harness.adapter.as_mut() else {
            panic!("the stream is gone");
        };
        let target: Rc<dyn WritableIOBuffer> = harness.output_buffer.clone();
        let rv = adapter.read(
            target,
            BIG_BUFFER_SIZE,
            Box::new(move |result| callback_slot.set(Some(result))),
        );
        assert_eq!(rv, 0);
        assert_eq!(slot.get(), None);
        assert!(!harness.armed.get());
    }

    #[test]
    fn description_and_type() {
        let harness = Harness::new(params()[0]);
        assert_eq!(harness.output_buffer.size(), BIG_BUFFER_SIZE);
        let mut stream = DataPipeToSourceStream::new(
            Box::new(PipeConsumer {
                consumer: data_pipe(1).1,
                staged: Vec::new(),
            }),
            Box::new(FakeWatcher {
                armed: Rc::new(Cell::new(false)),
            }),
        );
        assert_eq!(stream.description(), "DataPipe");
        assert_eq!(stream.stream_type(), SourceStreamType::None);
        assert!(stream.may_have_more_bytes());
        stream.finish_reading();
        assert!(!stream.may_have_more_bytes());
    }

    #[test]
    fn negative_buffer_size_is_an_error() {
        let mut harness = Harness::new(params()[0]);
        harness.init(b"x");
        // The pipe has data, so the read does not wait, and the size is checked.
        let Some(producer) = harness.producer_end.as_ref() else {
            panic!("the producer is still there");
        };
        assert_eq!(producer.write(b"x"), Ok(1));
        let Some(adapter) = harness.adapter.as_mut() else {
            panic!("the stream is gone");
        };
        let target: Rc<dyn WritableIOBuffer> = harness.output_buffer.clone();
        assert_eq!(
            adapter.read(target, -1, Box::new(|_| {})),
            ERR_INVALID_ARGUMENT
        );
    }
}
