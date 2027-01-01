// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/byte_stream.{h,cc}`.
//!
//! A byte stream is a pipe that carries bytes from a writer to a reader. The
//! writer and the reader each run on their own task queue, and the data moves
//! from one to the other by posted tasks. In C++ the two sides may run on
//! different threads. [`chromium_base::task::TaskQueue`] is single threaded in
//! Rust, so both sides run on the thread that drives their queues, and the
//! posted tasks that carry the data are `TaskQueue::post` calls.
//!
//! The C++ `base::RefCountedThreadSafe` lifetime flag is kept as a `Cell` in an
//! `Rc`, shared by a side and by the tasks that refer to it.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use net_base_s4::io_buffer::IOBuffer;

/// One piece of data in a stream, with its length in bytes.
type ContentEntry = (Rc<dyn IOBuffer>, usize);

/// `ContentVector`: the pieces of data that are queued.
type ContentVector = VecDeque<ContentEntry>;

/// `ByteStreamWriter::kFractionBufferBeforeSending`. The writer sends the
/// buffered data once it holds more than a third of the stream buffer.
pub const FRACTION_BUFFER_BEFORE_SENDING: usize = 3;

/// `ByteStreamReader::kFractionReadBeforeWindowUpdate`. The reader reports the
/// consumed bytes once they are more than a third of the stream buffer.
pub const FRACTION_READ_BEFORE_WINDOW_UPDATE: usize = 3;

/// `ByteStreamReader::StreamState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum StreamState {
    /// There is no data, and `close` has not been called.
    STREAM_EMPTY,
    /// There is data, which `read` returned.
    STREAM_HAS_DATA,
    /// There is no data, and `close` has been called.
    STREAM_COMPLETE,
}

/// `ByteStreamWriter`: adds bytes to a byte stream.
pub trait ByteStreamWriter {
    /// Always adds the data to the stream. Returns true if more data may be
    /// added without exceeding the limit of the stream. Takes the buffer.
    fn write(&self, buffer: Rc<dyn IOBuffer>, byte_count: usize) -> bool;

    /// Sends the buffered contents to the reader, whatever the buffering
    /// rate. Does nothing if nothing is buffered.
    fn flush(&self);

    /// Signals that all the data has been sent, with a status.
    fn close(&self, status: i32);

    /// Registers the callback that runs when the stream goes from full to
    /// having space available. Only runs after a `write` returned false.
    fn register_callback(&self, source_callback: Box<dyn Fn()>);

    /// The number of bytes sent to the reader that it has not reported as read.
    fn get_total_buffered_bytes(&self) -> usize;
}

/// `ByteStreamReader`: takes bytes out of a byte stream.
pub trait ByteStreamReader {
    /// Returns `STREAM_EMPTY` if there is no data and `close` has not been
    /// called, and `STREAM_COMPLETE` if there is no data and `close` has been
    /// called. If there is data, returns `STREAM_HAS_DATA`, and sets `data` to
    /// the buffer and `length` to its length.
    fn read(&self, data: &mut Option<Rc<dyn IOBuffer>>, length: &mut usize) -> StreamState;

    /// The status that the writer closed with. Only valid after `read` returned
    /// `STREAM_COMPLETE`.
    ///
    /// # Panics
    ///
    /// Panics if the writer has not closed the stream, as the C++ `CHECK` does.
    fn get_status(&self) -> i32;

    /// Registers the callback that runs when data is added or the source
    /// completes.
    fn register_callback(&self, sink_callback: Box<dyn Fn()>);
}

/// The lifetime flag of one side of a stream: `is_alive` is false once that
/// side is destroyed.
#[derive(Debug)]
struct LifetimeFlag {
    is_alive: Cell<bool>,
}

impl LifetimeFlag {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            is_alive: Cell::new(true),
        })
    }
}

/// The state of the writer that the reader can see.
struct WriterState {
    space_available_callback: Option<Rc<dyn Fn()>>,
    input_contents: ContentVector,
    input_contents_size: usize,
    /// Only valid to use on the peer task queue.
    output_size_used: usize,
}

/// The writer side. It owns its state, and the reader refers to it weakly.
struct ByteStreamWriterCore {
    total_buffer_size: usize,
    my_lifetime_flag: Rc<LifetimeFlag>,
    state: RefCell<WriterState>,
    peer_task_runner: RefCell<Option<TaskQueue>>,
    peer_lifetime_flag: RefCell<Option<Rc<LifetimeFlag>>>,
    peer: RefCell<Weak<ByteStreamReaderCore>>,
}

/// The reader side. It owns its state, and the writer refers to it weakly.
struct ByteStreamReaderCore {
    total_buffer_size: usize,
    my_lifetime_flag: Rc<LifetimeFlag>,
    state: RefCell<ReaderState>,
    peer_task_runner: RefCell<Option<TaskQueue>>,
    peer_lifetime_flag: RefCell<Option<Rc<LifetimeFlag>>>,
    peer: RefCell<Weak<ByteStreamWriterCore>>,
}

/// The state of the reader.
struct ReaderState {
    available_contents: ContentVector,
    received_status: bool,
    status: i32,
    data_available_callback: Option<Rc<dyn Fn()>>,
    /// How much has been removed from this side that the writer has not been
    /// told about yet.
    unreported_consumed_bytes: usize,
}

impl ByteStreamWriterCore {
    /// `ByteStreamWriterImpl::Write`.
    fn write(self: &Rc<Self>, buffer: Rc<dyn IOBuffer>, byte_count: usize) -> bool {
        // Check overflow. The data is refused if the total would not fit.
        let space_limit = usize::MAX - self.get_total_buffered_bytes();
        if byte_count > space_limit {
            // Ignore the input.
            return false;
        }

        let over_threshold = {
            let mut state = self.state.borrow_mut();
            state.input_contents.push_back((buffer, byte_count));
            state.input_contents_size += byte_count;
            // The data is buffered to a third of the total size before it is
            // sent.
            state.input_contents_size > self.total_buffer_size / FRACTION_BUFFER_BEFORE_SENDING
        };
        if over_threshold {
            self.post_to_peer(false, 0);
        }

        self.get_total_buffered_bytes() <= self.total_buffer_size
    }

    /// `ByteStreamWriterImpl::Flush`.
    fn flush(self: &Rc<Self>) {
        let has_input = self.state.borrow().input_contents_size > 0;
        if has_input {
            self.post_to_peer(false, 0);
        }
    }

    /// `ByteStreamWriterImpl::Close`.
    fn close(self: &Rc<Self>, status: i32) {
        self.post_to_peer(true, status);
    }

    /// `ByteStreamWriterImpl::RegisterCallback`.
    fn register_callback(&self, source_callback: Box<dyn Fn()>) {
        self.state.borrow_mut().space_available_callback = Some(Rc::from(source_callback));
    }

    /// `ByteStreamWriterImpl::GetTotalBufferedBytes`. The sum does not
    /// overflow, since `write` refuses data that would overflow it.
    fn get_total_buffered_bytes(&self) -> usize {
        let state = self.state.borrow();
        state.input_contents_size + state.output_size_used
    }

    /// `ByteStreamWriterImpl::UpdateWindow`, the static target of the post from
    /// the reader. It does nothing if the writer is no longer alive.
    fn update_window(lifetime_flag: &LifetimeFlag, target: &Weak<Self>, bytes_consumed: usize) {
        // If the target object is no longer alive, nothing is done.
        if !lifetime_flag.is_alive.get() {
            return;
        }
        if let Some(target) = target.upgrade() {
            target.update_window_internal(bytes_consumed);
        }
    }

    /// `ByteStreamWriterImpl::UpdateWindowInternal`.
    fn update_window_internal(&self, bytes_consumed: usize) {
        let (was_above_limit, no_longer_above_limit, callback) = {
            let mut state = self.state.borrow_mut();
            let was_above_limit =
                state.input_contents_size + state.output_size_used > self.total_buffer_size;

            assert!(
                state.output_size_used >= bytes_consumed,
                "the reader consumed more than was sent"
            );
            state.output_size_used -= bytes_consumed;

            // The callback runs if the stream was above the limit, and is not now.
            let no_longer_above_limit =
                state.input_contents_size + state.output_size_used <= self.total_buffer_size;
            (
                was_above_limit,
                no_longer_above_limit,
                state.space_available_callback.clone(),
            )
        };

        if no_longer_above_limit && was_above_limit {
            if let Some(callback) = callback {
                callback();
            }
        }
    }

    /// `ByteStreamWriterImpl::PostToPeer`: sends the buffered data, and the
    /// close if `complete` is set, to the reader's task queue.
    fn post_to_peer(self: &Rc<Self>, complete: bool, status: i32) {
        // Valid contexts in which to call: a close, or buffered data.
        let (transfer_buffer, buffer_size, peer_task_runner, peer_lifetime_flag, peer) = {
            let mut state = self.state.borrow_mut();
            assert!(complete || state.input_contents_size != 0);

            let mut transfer_buffer = None;
            let mut buffer_size = 0;
            if state.input_contents_size != 0 {
                transfer_buffer = Some(std::mem::take(&mut state.input_contents));
                buffer_size = state.input_contents_size;
                state.output_size_used += state.input_contents_size;
                state.input_contents_size = 0;
            }
            let peer_task_runner = self.peer_task_runner.borrow().clone();
            let peer_lifetime_flag = self.peer_lifetime_flag.borrow().clone();
            let peer = self.peer.borrow().clone();
            (
                transfer_buffer,
                buffer_size,
                peer_task_runner,
                peer_lifetime_flag,
                peer,
            )
        };
        let (Some(peer_task_runner), Some(peer_lifetime_flag)) =
            (peer_task_runner, peer_lifetime_flag)
        else {
            panic!("the peer of the writer is set before any operation");
        };
        peer_task_runner.post(move || {
            ByteStreamReaderCore::transfer_data(
                &peer_lifetime_flag,
                &peer,
                transfer_buffer,
                buffer_size,
                complete,
                status,
            );
        });
    }
}

impl ByteStreamReaderCore {
    /// `ByteStreamReaderImpl::Read`.
    fn read(
        self: &Rc<Self>,
        data: &mut Option<Rc<dyn IOBuffer>>,
        length: &mut usize,
    ) -> StreamState {
        let taken = {
            let mut state = self.state.borrow_mut();
            match state.available_contents.pop_front() {
                Some((buffer, len)) => {
                    state.unreported_consumed_bytes += len;
                    Some((buffer, len))
                }
                None => None,
            }
        };
        if let Some((buffer, len)) = taken {
            *data = Some(buffer);
            *length = len;
            self.maybe_update_input();
            return StreamState::STREAM_HAS_DATA;
        }
        if self.state.borrow().received_status {
            return StreamState::STREAM_COMPLETE;
        }
        StreamState::STREAM_EMPTY
    }

    /// `ByteStreamReaderImpl::GetStatus`.
    fn get_status(&self) -> i32 {
        let state = self.state.borrow();
        assert!(state.received_status, "the status is read after the close");
        state.status
    }

    /// `ByteStreamReaderImpl::RegisterCallback`.
    fn register_callback(&self, sink_callback: Box<dyn Fn()>) {
        self.state.borrow_mut().data_available_callback = Some(Rc::from(sink_callback));
    }

    /// `ByteStreamReaderImpl::TransferData`, the static target of the post from
    /// the writer. It does nothing if the reader is no longer alive.
    fn transfer_data(
        object_lifetime_flag: &LifetimeFlag,
        target: &Weak<Self>,
        transfer_buffer: Option<ContentVector>,
        buffer_size: usize,
        source_complete: bool,
        status: i32,
    ) {
        // If the target is no longer alive, nothing is done.
        if !object_lifetime_flag.is_alive.get() {
            return;
        }
        if let Some(target) = target.upgrade() {
            target.transfer_data_internal(transfer_buffer, buffer_size, source_complete, status);
        }
    }

    /// `ByteStreamReaderImpl::TransferDataInternal`. `buffer_size` is not used,
    /// as in C++.
    fn transfer_data_internal(
        &self,
        transfer_buffer: Option<ContentVector>,
        _buffer_size: usize,
        source_complete: bool,
        status: i32,
    ) {
        let (callback, run_callback) = {
            let mut state = self.state.borrow_mut();
            let was_empty = state.available_contents.is_empty();

            if let Some(transfer_buffer) = transfer_buffer {
                state.available_contents.extend(transfer_buffer);
            }

            if source_complete {
                state.received_status = true;
                state.status = status;
            }

            // The callback runs on the transition from empty to non-empty, or
            // when the source completes.
            let run_callback =
                (was_empty && !state.available_contents.is_empty()) || source_complete;
            (state.data_available_callback.clone(), run_callback)
        };
        if run_callback {
            if let Some(callback) = callback {
                callback();
            }
        }
    }

    /// `ByteStreamReaderImpl::MaybeUpdateInput`. Reports the consumed bytes to
    /// the writer, once they are more than a third of the stream buffer.
    fn maybe_update_input(self: &Rc<Self>) {
        let (consumed, peer_task_runner, peer_lifetime_flag, peer) = {
            let mut state = self.state.borrow_mut();
            if state.unreported_consumed_bytes
                <= self.total_buffer_size / FRACTION_READ_BEFORE_WINDOW_UPDATE
            {
                return;
            }
            let consumed = state.unreported_consumed_bytes;
            state.unreported_consumed_bytes = 0;
            (
                consumed,
                self.peer_task_runner.borrow().clone(),
                self.peer_lifetime_flag.borrow().clone(),
                self.peer.borrow().clone(),
            )
        };
        let (Some(peer_task_runner), Some(peer_lifetime_flag)) =
            (peer_task_runner, peer_lifetime_flag)
        else {
            panic!("the peer of the reader is set before any operation");
        };
        peer_task_runner.post(move || {
            ByteStreamWriterCore::update_window(&peer_lifetime_flag, &peer, consumed);
        });
    }
}

/// `ByteStreamWriterImpl`, the writer that `CreateByteStream` returns. Dropping
/// it clears its lifetime flag, which the `~ByteStreamWriterImpl` of C++ does.
pub struct ByteStreamWriterImpl {
    core: Rc<ByteStreamWriterCore>,
}

impl Drop for ByteStreamWriterImpl {
    fn drop(&mut self) {
        self.core.my_lifetime_flag.is_alive.set(false);
    }
}

impl ByteStreamWriter for ByteStreamWriterImpl {
    fn write(&self, buffer: Rc<dyn IOBuffer>, byte_count: usize) -> bool {
        self.core.write(buffer, byte_count)
    }

    fn flush(&self) {
        self.core.flush();
    }

    fn close(&self, status: i32) {
        self.core.close(status);
    }

    fn register_callback(&self, source_callback: Box<dyn Fn()>) {
        self.core.register_callback(source_callback);
    }

    fn get_total_buffered_bytes(&self) -> usize {
        self.core.get_total_buffered_bytes()
    }
}

/// `ByteStreamReaderImpl`, the reader that `CreateByteStream` returns. Dropping
/// it clears its lifetime flag, which the `~ByteStreamReaderImpl` of C++ does.
pub struct ByteStreamReaderImpl {
    core: Rc<ByteStreamReaderCore>,
}

impl Drop for ByteStreamReaderImpl {
    fn drop(&mut self) {
        self.core.my_lifetime_flag.is_alive.set(false);
    }
}

impl ByteStreamReader for ByteStreamReaderImpl {
    fn read(&self, data: &mut Option<Rc<dyn IOBuffer>>, length: &mut usize) -> StreamState {
        self.core.read(data, length)
    }

    fn get_status(&self) -> i32 {
        self.core.get_status()
    }

    fn register_callback(&self, sink_callback: Box<dyn Fn()>) {
        self.core.register_callback(sink_callback);
    }
}

/// `CreateByteStream`: creates a connected writer and reader. The writer
/// posts to `output_task_runner`'s peer side, the reader to `input_task_runner`,
/// each on the queue of the side that it is given.
///
/// `buffer_size` is the size of the stream buffer, in bytes.
pub fn create_byte_stream(
    input_task_runner: TaskQueue,
    output_task_runner: TaskQueue,
    buffer_size: usize,
) -> (Box<dyn ByteStreamWriter>, Box<dyn ByteStreamReader>) {
    let input_flag = LifetimeFlag::new();
    let output_flag = LifetimeFlag::new();

    let in_core = Rc::new(ByteStreamWriterCore {
        total_buffer_size: buffer_size,
        my_lifetime_flag: Rc::clone(&input_flag),
        state: RefCell::new(WriterState {
            space_available_callback: None,
            input_contents: VecDeque::new(),
            input_contents_size: 0,
            output_size_used: 0,
        }),
        peer_task_runner: RefCell::new(None),
        peer_lifetime_flag: RefCell::new(None),
        peer: RefCell::new(Weak::new()),
    });
    let out_core = Rc::new(ByteStreamReaderCore {
        total_buffer_size: buffer_size,
        my_lifetime_flag: Rc::clone(&output_flag),
        state: RefCell::new(ReaderState {
            available_contents: VecDeque::new(),
            received_status: false,
            status: 0,
            data_available_callback: None,
            unreported_consumed_bytes: 0,
        }),
        peer_task_runner: RefCell::new(None),
        peer_lifetime_flag: RefCell::new(None),
        peer: RefCell::new(Weak::new()),
    });

    // SetPeer on both sides: each side knows the other side's queue, flag and
    // weak reference.
    *in_core.peer.borrow_mut() = Rc::downgrade(&out_core);
    *in_core.peer_task_runner.borrow_mut() = Some(output_task_runner);
    *in_core.peer_lifetime_flag.borrow_mut() = Some(Rc::clone(&output_flag));
    *out_core.peer.borrow_mut() = Rc::downgrade(&in_core);
    *out_core.peer_task_runner.borrow_mut() = Some(input_task_runner);
    *out_core.peer_lifetime_flag.borrow_mut() = Some(input_flag);

    (
        Box::new(ByteStreamWriterImpl { core: in_core }),
        Box::new(ByteStreamReaderImpl { core: out_core }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::Cell;

    use net_base_s4::io_buffer::VectorIOBuffer;

    /// `ByteStreamTest`. The buffers that `write` adds are kept in order, so
    /// that `validate_io_buffer` can check what `read` returns. The contents
    /// are a running count, as in the C++ test, so each byte is checked.
    #[derive(Default)]
    struct Fixture {
        seed: u8,
        data_queue: VecDeque<Vec<u8>>,
    }

    impl Fixture {
        /// `NewIOBuffer`.
        fn new_io_buffer(&mut self, size: usize) -> Rc<dyn IOBuffer> {
            let mut data = Vec::with_capacity(size);
            for _ in 0..size {
                self.seed = self.seed.wrapping_add(1);
                data.push(self.seed);
            }
            self.data_queue.push_back(data.clone());
            Rc::new(VectorIOBuffer::new(data))
        }

        /// `Write`: adds a new buffer of `size` bytes to the writer.
        fn write(&mut self, writer: &dyn ByteStreamWriter, size: usize) -> bool {
            let buffer = self.new_io_buffer(size);
            writer.write(buffer, size)
        }

        /// `ValidateIOBuffer`: the buffer must be the next one that was made.
        fn validate_io_buffer(&mut self, buffer: &Rc<dyn IOBuffer>) -> bool {
            let expected = self
                .data_queue
                .pop_front()
                .expect("a buffer was made for every read");
            let ok = buffer.span() == expected.as_slice();
            assert!(ok, "the buffer read is not the one written");
            ok
        }

        /// One `Read` call, then the buffer it returned must be the next one.
        fn read_and_validate(&mut self, reader: &dyn ByteStreamReader) -> StreamState {
            let mut data = None;
            let mut length = 0;
            let state = reader.read(&mut data, &mut length);
            if state == StreamState::STREAM_HAS_DATA {
                let buffer = data.expect("a read with data returns the buffer");
                assert!(self.validate_io_buffer(&buffer));
            }
            state
        }
    }

    /// `CountCallbacks`: a callback that counts its calls.
    fn counting_callback() -> (Rc<Cell<usize>>, Box<dyn Fn()>) {
        let count = Rc::new(Cell::new(0));
        let for_callback = Rc::clone(&count);
        (
            count,
            Box::new(move || for_callback.set(for_callback.get() + 1)),
        )
    }

    /// `Read` of the reader, for a test that does not check the buffer.
    fn read_state(reader: &dyn ByteStreamReader) -> StreamState {
        let mut data = None;
        let mut length = 0;
        reader.read(&mut data, &mut length)
    }

    // Confirm that filling and emptying the stream works properly, and that
    // we get full triggers when we expect.
    #[test]
    fn byte_stream_push_back() {
        let mut fixture = Fixture::default();
        let queue = TaskQueue::default();
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), 3 * 1024);

        // Push a series of IO buffers on; test pushback happening and
        // that it's advisory.
        assert!(fixture.write(&*input, 1024));
        assert!(fixture.write(&*input, 1024));
        assert!(fixture.write(&*input, 1024));
        assert!(!fixture.write(&*input, 1));
        assert!(!fixture.write(&*input, 1024));
        // Flush
        input.close(0);
        assert_eq!(input.get_total_buffered_bytes(), 4 * 1024 + 1);
        queue.run_until_idle();
        // Data already sent to reader is also counted in.
        assert_eq!(input.get_total_buffered_bytes(), 4 * 1024 + 1);

        // Pull the IO buffers out; do we get the same buffers and do they
        // have the same contents?
        for _ in 0..5 {
            assert_eq!(
                fixture.read_and_validate(&*output),
                StreamState::STREAM_HAS_DATA
            );
        }
        assert_eq!(read_state(&*output), StreamState::STREAM_COMPLETE);

        queue.run_until_idle();
        // Reader now knows that all data is read out.
        assert_eq!(input.get_total_buffered_bytes(), 1024);
    }

    // Confirm that Flush() method makes the writer to send written contents to
    // the reader.
    #[test]
    fn byte_stream_flush() {
        let mut fixture = Fixture::default();
        let queue = TaskQueue::default();
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), 1024);

        assert!(fixture.write(&*input, 1));
        queue.run_until_idle();

        // Check that data is not sent to the reader yet.
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);

        input.flush();
        queue.run_until_idle();

        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );

        // Check that it's ok to Flush() an empty writer.
        input.flush();
        queue.run_until_idle();

        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);

        input.close(0);
        queue.run_until_idle();

        assert_eq!(read_state(&*output), StreamState::STREAM_COMPLETE);
    }

    // Same as above, only use knowledge of the internals to confirm
    // that we're getting pushback even when data's split across the two
    // objects
    #[test]
    fn byte_stream_push_back_split() {
        let mut fixture = Fixture::default();
        let queue = TaskQueue::default();
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), 9 * 1024);

        // Push a series of IO buffers on; test pushback happening and
        // that it's advisory.
        assert!(fixture.write(&*input, 1024));
        queue.run_until_idle();
        assert!(fixture.write(&*input, 1024));
        queue.run_until_idle();
        assert!(fixture.write(&*input, 1024));
        queue.run_until_idle();
        assert!(fixture.write(&*input, 1024));
        queue.run_until_idle();
        assert!(!fixture.write(&*input, 6 * 1024));
        queue.run_until_idle();

        // Pull the IO buffers out; do we get the same buffers and do they
        // have the same contents?
        for _ in 0..5 {
            assert_eq!(
                fixture.read_and_validate(&*output),
                StreamState::STREAM_HAS_DATA
            );
        }

        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
    }

    // Confirm that a Close() notification transmits in-order
    // with data on the stream.
    #[test]
    fn byte_stream_complete_transmits() {
        let mut fixture = Fixture::default();
        let queue = TaskQueue::default();

        // Empty stream, non-error case.
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), 3 * 1024);
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
        input.close(0);
        queue.run_until_idle();
        assert_eq!(read_state(&*output), StreamState::STREAM_COMPLETE);
        assert_eq!(output.get_status(), 0);

        // Non-empty stream, non-error case.
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), 3 * 1024);
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
        assert!(fixture.write(&*input, 1024));
        input.close(0);
        queue.run_until_idle();
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );
        assert_eq!(read_state(&*output), StreamState::STREAM_COMPLETE);
        assert_eq!(output.get_status(), 0);

        const FAKE_ERROR_CODE: i32 = 22;

        // Empty stream, error case.
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), 3 * 1024);
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
        input.close(FAKE_ERROR_CODE);
        queue.run_until_idle();
        assert_eq!(read_state(&*output), StreamState::STREAM_COMPLETE);
        assert_eq!(output.get_status(), FAKE_ERROR_CODE);

        // Non-empty stream, error case.
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), 3 * 1024);
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
        assert!(fixture.write(&*input, 1024));
        input.close(FAKE_ERROR_CODE);
        queue.run_until_idle();
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );
        assert_eq!(read_state(&*output), StreamState::STREAM_COMPLETE);
        assert_eq!(output.get_status(), FAKE_ERROR_CODE);
    }

    // Confirm that callbacks on the sink side are triggered when they should be.
    #[test]
    fn byte_stream_sink_callback() {
        let mut fixture = Fixture::default();
        let main = TaskQueue::default();
        let other = TaskQueue::default();
        let (input, output) = create_byte_stream(main.clone(), other.clone(), 10000);

        // Note that the specifics of when the callbacks are called with regard
        // to how much data is pushed onto the stream is not (currently) part
        // of the interface contract. If it becomes part of the contract, the
        // tests below should get much more precise.

        // Confirm callback called when you add more than 33% of the buffer.

        // Setup callback
        let (num_callbacks, callback) = counting_callback();
        output.register_callback(callback);

        assert!(fixture.write(&*input, 4000));
        main.run_until_idle();

        assert_eq!(num_callbacks.get(), 0);
        other.run_until_idle();
        assert_eq!(num_callbacks.get(), 1);

        // Check data and stream state.
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);

        // Confirm callback *isn't* called at less than 33% (by lack of
        // unexpected call on task runner).
        assert!(fixture.write(&*input, 3000));
        main.run_until_idle();

        // This reflects an implementation artifact that data goes with callbacks,
        // which should not be considered part of the interface guarantee.
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
    }

    // Confirm that callbacks on the source side are triggered when they should
    // be.
    #[test]
    fn byte_stream_source_callback() {
        let mut fixture = Fixture::default();
        let main = TaskQueue::default();
        let other = TaskQueue::default();
        let (input, output) = create_byte_stream(other.clone(), main.clone(), 10000);

        // Note that the specifics of when the callbacks are called with regard
        // to how much data is pulled from the stream is not (currently) part
        // of the interface contract. If it becomes part of the contract, the
        // tests below should get much more precise.

        // Confirm callback called when about 33% space available, and not
        // at other transitions.

        // Add data.
        let (num_callbacks, callback) = counting_callback();
        input.register_callback(callback);
        assert!(fixture.write(&*input, 2000));
        assert!(fixture.write(&*input, 2001));
        assert!(!fixture.write(&*input, 6000));

        // Allow bytes to transition (needed for message passing implementation),
        // and get and validate the data.
        main.run_until_idle();
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );

        // Grab data, triggering callback. Recorded on dispatch, but doesn't
        // happen because it's caught by the mock.
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );

        // Confirm that the callback passed to the mock does what we expect.
        assert_eq!(num_callbacks.get(), 0);
        other.run_until_idle();
        assert_eq!(num_callbacks.get(), 1);

        // Same drill with final buffer.
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
        assert_eq!(num_callbacks.get(), 1);
        other.run_until_idle();
        // Should have updated the internal structures but not called the
        // callback.
        assert_eq!(num_callbacks.get(), 1);
    }

    // Confirm that racing a change to a sink callback with a post results
    // in the new callback being called.
    #[test]
    fn byte_stream_sink_interrupt() {
        let mut fixture = Fixture::default();
        let main = TaskQueue::default();
        let other = TaskQueue::default();
        let (input, output) = create_byte_stream(main.clone(), other.clone(), 10000);

        // Record initial state.
        let (num_callbacks, callback) = counting_callback();
        output.register_callback(callback);

        // Add data, and pass it across.
        assert!(fixture.write(&*input, 4000));
        main.run_until_idle();

        // The task runner should have been hit, but the callback count
        // isn't changed until we actually run the callback.
        assert_eq!(num_callbacks.get(), 0);

        // If we change the callback now, the new one should be run
        // (simulates race with post task).
        let (num_alt_callbacks, alt_callback) = counting_callback();
        output.register_callback(alt_callback);
        other.run_until_idle();
        assert_eq!(num_callbacks.get(), 0);
        assert_eq!(num_alt_callbacks.get(), 1);

        // Final cleanup.
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
    }

    // Confirm that racing a change to a source callback with a post results
    // in the new callback being called.
    #[test]
    fn byte_stream_source_interrupt() {
        let mut fixture = Fixture::default();
        let main = TaskQueue::default();
        let other = TaskQueue::default();
        let (input, output) = create_byte_stream(other.clone(), main.clone(), 10000);

        // Setup state for test.
        let (num_callbacks, callback) = counting_callback();
        input.register_callback(callback);
        assert!(fixture.write(&*input, 2000));
        assert!(fixture.write(&*input, 2001));
        assert!(!fixture.write(&*input, 6000));
        main.run_until_idle();

        // Initial get should not trigger callback.
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );
        main.run_until_idle();

        // Second get *should* trigger callback.
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );

        // Which should do the right thing when it's run.
        let (num_alt_callbacks, alt_callback) = counting_callback();
        input.register_callback(alt_callback);
        other.run_until_idle();
        assert_eq!(num_callbacks.get(), 0);
        assert_eq!(num_alt_callbacks.get(), 1);

        // Third get should also trigger callback.
        assert_eq!(
            fixture.read_and_validate(&*output),
            StreamState::STREAM_HAS_DATA
        );
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
    }

    // Confirm that callback is called on zero data transfer but source
    // complete.
    #[test]
    fn byte_stream_zero_callback() {
        let main = TaskQueue::default();
        let other = TaskQueue::default();
        let (input, output) = create_byte_stream(main.clone(), other.clone(), 10000);

        // Record initial state.
        let (num_callbacks, callback) = counting_callback();
        output.register_callback(callback);

        // Immediately close the stream.
        input.close(0);
        other.run_until_idle();
        assert_eq!(num_callbacks.get(), 1);
    }

    #[test]
    fn byte_stream_close_without_any_write() {
        let queue = TaskQueue::default();
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), 3 * 1024);

        input.close(0);
        queue.run_until_idle();

        assert_eq!(read_state(&*output), StreamState::STREAM_COMPLETE);
    }

    #[test]
    fn byte_stream_flush_without_any_write() {
        let queue = TaskQueue::default();
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), 3 * 1024);

        input.flush();
        queue.run_until_idle();

        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);

        input.close(0);
        queue.run_until_idle();

        assert_eq!(read_state(&*output), StreamState::STREAM_COMPLETE);
    }

    #[test]
    fn byte_stream_write_overflow() {
        let mut fixture = Fixture::default();
        let queue = TaskQueue::default();
        let (input, output) = create_byte_stream(queue.clone(), queue.clone(), usize::MAX);

        assert!(fixture.write(&*input, 1));
        // 1 + size_t max -> Overflow. The buffer is not used, since the write
        // is refused before it is read.
        let empty_io_buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(Vec::new()));
        assert!(!input.write(empty_io_buffer, usize::MAX));
        queue.run_until_idle();

        // The first write is below PostToPeer threshold. We shouldn't get anything
        // from the output.
        assert_eq!(read_state(&*output), StreamState::STREAM_EMPTY);
    }
}
