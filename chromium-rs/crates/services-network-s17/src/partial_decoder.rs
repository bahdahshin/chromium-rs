// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/partial_decoder.{h,cc}`.
//!
//! `PartialDecoder` decodes the first bytes of a response body, and keeps the
//! raw (encoded) bytes that it read, so that both can be used later. It wraps
//! the raw reads in a [`RecordingStream`], then wraps that in the decoding
//! stream of `net::FilterSourceStream`.
//!
//! Differences from the C++:
//! - The C++ shares the buffers with raw pointers and callbacks that reach back
//!   into the decoder. Here the state that those callbacks touch is in
//!   `Rc<RefCell<..>>`. The completion callbacks of the decoded and raw reads
//!   run after their borrows end, so they may call the decoder again. The raw
//!   read callback runs while the recording state is borrowed, so it must not
//!   complete a raw read itself: it returns the result, or `ERR_IO_PENDING`
//!   and completes later through [`RawReadCompleter`].
//! - A read fills a fresh [`FillOnceIOBuffer`], because a `SourceStream` can
//!   write into a shared buffer only once. The bytes that were read are copied
//!   into the decoded buffer when the read completes.
//! - The decoding stream is made with a [`DecodingSourceStreamFactory`]. The
//!   brotli, gzip and zstd decoders are in no slice. If the decoding
//!   stream cannot be made, [`PartialDecoder::new`] returns `None`.
//! - A raw read callback is a `FnMut` that fills its buffer with
//!   [`IOBuffer::fill`], and returns the count.

use std::cell::{Ref, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use net_base_s2::net_error_list::{Error, ERR_IO_PENDING};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{
    DrainableIOBuffer, FillOnceIOBuffer, GrowableIOBuffer, IOBuffer, IOBufferWithSize,
};
use net_dns_s2::filter::filter_source_stream::{
    create_decoding_source_stream, DecodingSourceStreamFactory,
};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::{default_description, SourceStream, SourceStreamBase};

/// The callback that reads raw data from the underlying source. It is the C++
/// `base::RepeatingCallback<int(net::IOBuffer*, int)>`. It fills the buffer it
/// is given and returns the number of bytes read, or a net error, or
/// `ERR_IO_PENDING`. It must not call back into the decoder.
pub type ReadRawDataCallback = Box<dyn FnMut(Rc<dyn IOBuffer>, i32) -> i32>;

/// The raw data that a [`RecordingStream`] has recorded, and the state of the
/// underlying reads.
struct RecordingState {
    read_callback: ReadRawDataCallback,
    /// `raw_buffers_`: the raw bytes read so far, in order.
    raw_buffers: VecDeque<Rc<IOBufferWithSize>>,
    /// `pending_dest_buffer_` and `pending_callback_`: set while a read
    /// returned `ERR_IO_PENDING`.
    pending: Option<(Rc<dyn IOBuffer>, CompletionOnceCallback)>,
    /// `completion_status_`: set after a result of 0 or less.
    completion_status: Option<Error>,
}

type Recording = Rc<RefCell<RecordingState>>;

/// Records the result of one raw read: its bytes if it is positive, else the
/// completion status.
fn record_read_result(recording: &Recording, result: Error, dest: &dyn IOBuffer) {
    assert!(result != ERR_IO_PENDING, "CHECK_NE(result, ERR_IO_PENDING)");
    let mut state = recording.borrow_mut();
    if result > 0 {
        let size = usize::try_from(result).unwrap_or(0);
        let mut buffer = IOBufferWithSize::new(size);
        for (out, byte) in buffer.span_mut().iter_mut().zip(dest.first(size)) {
            *out = *byte;
        }
        state.raw_buffers.push_back(Rc::new(buffer));
    } else {
        state.completion_status = Some(result);
    }
}

/// `RecordingStream::TakeRawBuffers`: moves out the raw buffers that were recorded.
fn take_raw_buffers(recording: &Recording) -> VecDeque<Rc<IOBufferWithSize>> {
    std::mem::take(&mut recording.borrow_mut().raw_buffers)
}

/// `OnReadCompleted`: the raw read that was pending completes with `result`.
fn complete_raw_read(recording: &Recording, result: Error) {
    let pending = recording.borrow_mut().pending.take();
    let Some((dest, callback)) = pending else {
        panic!("CHECK(pending_dest_buffer_) failed: no raw read is pending");
    };
    record_read_result(recording, result, dest.as_ref());
    // The borrow ends first, since the callback reads again.
    callback(result);
}

/// `PartialDecoder::RecordingStream`: a source stream that records the raw
/// data that its `read` returns, for the decoding stream above it.
struct RecordingStream {
    base: SourceStreamBase,
    recording: Recording,
}

impl SourceStream for RecordingStream {
    fn stream_type(&self) -> SourceStreamType {
        self.base.stream_type()
    }

    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let result = (self.recording.borrow_mut().read_callback)(dest_buffer.clone(), buffer_size);
        if result == ERR_IO_PENDING {
            self.recording.borrow_mut().pending = Some((dest_buffer, callback));
            return result;
        }
        record_read_result(&self.recording, result, dest_buffer.as_ref());
        result
    }

    fn description(&self) -> String {
        default_description()
    }

    /// The stream does not know whether more bytes come, so it says yes.
    fn may_have_more_bytes(&self) -> bool {
        true
    }
}

/// `PartialDecoderResult`: the raw data that was read, and the completion
/// status of the reads. Owned by the caller.
pub struct PartialDecoderResult {
    /// `raw_buffers_`: each buffer is a view that is consumed from the front.
    raw_buffers: VecDeque<DrainableIOBuffer>,
    completion_status: Option<Error>,
}

impl PartialDecoderResult {
    /// Takes the raw buffers that were recorded.
    ///
    /// # Panics
    ///
    /// Panics if a buffer is empty, as the C++ `CHECK_NE(buffer->size(), 0)`
    /// does. A recorder never makes one.
    pub fn new(
        raw_buffers: VecDeque<Rc<IOBufferWithSize>>,
        completion_status: Option<Error>,
    ) -> Self {
        let raw_buffers = raw_buffers
            .into_iter()
            .map(|buffer| {
                let size = buffer.span().len();
                assert!(size != 0, "CHECK_NE(buffer->size(), 0) failed");
                DrainableIOBuffer::new(buffer, size)
            })
            .collect();
        Self {
            raw_buffers,
            completion_status,
        }
    }

    /// Returns true if there is raw (encoded) data available to consume.
    pub fn has_raw_data(&self) -> bool {
        !self.raw_buffers.is_empty()
    }

    /// Copies raw data into `out`, and returns the number of bytes copied. It
    /// can be called many times to take the data in chunks.
    pub fn consume_raw_data(&mut self, out: &mut [u8]) -> usize {
        let mut written = 0usize;
        while written < out.len() {
            let Some(front) = self.raw_buffers.front_mut() else {
                break;
            };
            let available = usize::try_from(front.bytes_remaining()).unwrap_or(0);
            let count = available.min(out.len() - written);
            let Some(destination) = out.get_mut(written..written + count) else {
                break;
            };
            for (out_byte, byte) in destination.iter_mut().zip(front.first(count)) {
                *out_byte = *byte;
            }
            front.did_consume(i32::try_from(count).unwrap_or(0));
            written += count;
            if front.bytes_remaining() == 0 {
                self.raw_buffers.pop_front();
            }
        }
        written
    }

    /// The completion status of the reads. It is set only after a result of 0
    /// or less (other than `ERR_IO_PENDING`) from the underlying source.
    pub fn completion_status(&self) -> Option<Error> {
        self.completion_status
    }
}

/// Appends `data` at the offset of the decoded buffer, and moves the offset past it.
fn append_decoded(state: &mut DecodedState, data: &[u8]) {
    let offset = usize::try_from(state.buffer.offset()).unwrap_or(0);
    if let Some(destination) = state.buffer.everything_mut().get_mut(offset..) {
        for (out, byte) in destination.iter_mut().zip(data) {
            *out = *byte;
        }
    }
    state
        .buffer
        .did_consume(i32::try_from(data.len()).unwrap_or(i32::MAX));
}

/// The decoded data, and the callback of a read that is in progress.
struct DecodedState {
    /// `decoded_buffer_`: the capacity is the size given to the constructor.
    buffer: GrowableIOBuffer,
    /// `pending_read_decoded_data_more_callback_`. Set while a read is in progress.
    pending_callback: Option<CompletionOnceCallback>,
}

type Decoded = Rc<RefCell<DecodedState>>;

/// `OnReadDecodedDataAsyncComplete`: an asynchronous read of decoded data
/// completes with `result`. `dest` is the buffer that the read filled.
fn complete_decoded_read(decoded: &Decoded, dest: &dyn IOBuffer, result: i32) {
    let callback = {
        let mut state = decoded.borrow_mut();
        if result > 0 {
            let size = usize::try_from(result).unwrap_or(0);
            append_decoded(&mut state, dest.first(size));
        }
        state.pending_callback.take()
    };
    let Some(callback) = callback else {
        panic!("CHECK(pending_read_decoded_data_more_callback_) failed");
    };
    callback(result);
}

/// Forwards the completion of a raw read to the recording, without the decoder
/// itself. Copies of it can be given to the code that reads the raw data.
#[derive(Clone)]
pub struct RawReadCompleter {
    recording: Recording,
    decoded: Decoded,
}

impl RawReadCompleter {
    /// `OnReadRawDataCompleted`: the pending raw read completed with `result`,
    /// the number of bytes read or a net error.
    ///
    /// # Panics
    ///
    /// Panics if no decoded read is in progress, as the C++ `CHECK` does.
    pub fn complete(&self, result: Error) {
        assert!(
            self.decoded.borrow().pending_callback.is_some(),
            "CHECK(read_in_progress()) failed"
        );
        complete_raw_read(&self.recording, result);
    }
}

/// `PartialDecoder`: decodes the first bytes of a response body, and records
/// the raw bytes read.
pub struct PartialDecoder {
    /// `decoding_stream_`: the decoders, over the recording stream.
    decoding_stream: Box<dyn SourceStream>,
    recording: Recording,
    decoded: Decoded,
}

impl PartialDecoder {
    /// Constructs a decoder. `types` lists the decoders to apply, first one
    /// outermost. An empty list decodes nothing. `decoded_buffer_size` is the
    /// most decoded bytes that are kept.
    ///
    /// Returns `None` if the decoding stream cannot be made, or if
    /// `decoded_buffer_size` does not fit in an `i32`.
    pub fn new(
        read_raw_data_callback: ReadRawDataCallback,
        types: &[SourceStreamType],
        decoded_buffer_size: usize,
        factory: &dyn DecodingSourceStreamFactory,
    ) -> Option<Self> {
        let capacity = i32::try_from(decoded_buffer_size).ok()?;
        let mut buffer = GrowableIOBuffer::new();
        buffer.set_capacity(capacity);
        let recording: Recording = Rc::new(RefCell::new(RecordingState {
            read_callback: read_raw_data_callback,
            raw_buffers: VecDeque::new(),
            pending: None,
            completion_status: None,
        }));
        let stream = RecordingStream {
            base: SourceStreamBase::new(SourceStreamType::None),
            recording: recording.clone(),
        };
        let decoding_stream = create_decoding_source_stream(Box::new(stream), types, factory)?;
        Some(Self {
            decoding_stream,
            recording,
            decoded: Rc::new(RefCell::new(DecodedState {
                buffer,
                pending_callback: None,
            })),
        })
    }

    /// Reads more decoded data into the buffer. Returns the number of bytes
    /// read or a net error if the read finished synchronously. Otherwise
    /// returns `ERR_IO_PENDING`, and `callback` gets the result later.
    ///
    /// # Panics
    ///
    /// Panics if there is no room left, as the C++ `CHECK` does.
    pub fn read_decoded_data_more(&mut self, callback: CompletionOnceCallback) -> i32 {
        assert!(self.has_remaining_buffer(), "CHECK(HasRemainingBuffer())");
        let remaining = self.decoded.borrow().buffer.remaining_capacity();
        let dest: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(
            usize::try_from(remaining).unwrap_or(0),
        ));
        let decoded = self.decoded.clone();
        let completed_dest = dest.clone();
        let result = self.decoding_stream.read(
            dest.clone(),
            remaining,
            Box::new(move |result| {
                complete_decoded_read(&decoded, completed_dest.as_ref(), result)
            }),
        );
        if result == ERR_IO_PENDING {
            self.decoded.borrow_mut().pending_callback = Some(callback);
        } else if result > 0 {
            let size = usize::try_from(result).unwrap_or(0);
            let mut state = self.decoded.borrow_mut();
            append_decoded(&mut state, dest.first(size));
        }
        result
    }

    /// Returns a handle that completes a pending raw read. The code that reads
    /// the raw data calls it, when the read finishes later.
    pub fn raw_read_completer(&self) -> RawReadCompleter {
        RawReadCompleter {
            recording: self.recording.clone(),
            decoded: self.decoded.clone(),
        }
    }

    /// `OnReadRawDataCompleted`: a raw read that returned `ERR_IO_PENDING`
    /// completes with `bytes_read`, the number of bytes read or a net error.
    ///
    /// # Panics
    ///
    /// Panics if no decoded read is in progress, as the C++ `CHECK` does.
    pub fn on_read_raw_data_completed(&self, bytes_read: Error) {
        self.raw_read_completer().complete(bytes_read);
    }

    /// Returns true if an asynchronous read of decoded data is in progress.
    pub fn read_in_progress(&self) -> bool {
        self.decoded.borrow().pending_callback.is_some()
    }

    /// Returns true if there is room left in the buffer for more decoded data.
    pub fn has_remaining_buffer(&self) -> bool {
        self.decoded.borrow().buffer.remaining_capacity() > 0
    }

    /// The decoded data that has been buffered so far.
    pub fn decoded_data(&self) -> Ref<'_, [u8]> {
        Ref::map(self.decoded.borrow(), |state| {
            state.buffer.span_before_offset()
        })
    }

    /// Takes the recorded raw data and the completion status. Call it once
    /// the decoded data that is needed has been read.
    pub fn take_result(self) -> PartialDecoderResult {
        let raw_buffers = take_raw_buffers(&self.recording);
        let completion_status = self.recording.borrow().completion_status;
        PartialDecoderResult::new(raw_buffers, completion_status)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::TaskQueue;
    use net_base_s2::net_error_list::{ERR_CONTENT_DECODING_FAILED, ERR_FAILED, OK};

    use super::*;

    const TEST_BODY: &[u8] = b"hello world";
    /// `net::kMaxBytesToSniff`, from `net/base/mime_sniffer.h`.
    const MAX_BYTES_TO_SNIFF: usize = 1024;
    /// The read size of the fake gzip decoder.
    const CHUNK: usize = 64;
    const KEY: u8 = 0x5a;

    /// Stands in for `net::CompressGzip`. No gzip codec is in any slice. The
    /// fake is a 4-byte big-endian length, then the body with each byte XORed.
    /// It keeps the tests about the data path of `PartialDecoder`.
    fn compress_gzip(body: &[u8]) -> Vec<u8> {
        let length = u32::try_from(body.len()).unwrap_or(u32::MAX);
        let mut out = length.to_be_bytes().to_vec();
        out.extend(body.iter().map(|byte| byte ^ KEY));
        out
    }

    /// The output of the fake decoder, once all its input is there.
    fn decode_if_complete(raw: &[u8]) -> Option<Vec<u8>> {
        let length_bytes: [u8; 4] = raw.get(..4)?.try_into().ok()?;
        let length = usize::try_from(u32::from_be_bytes(length_bytes)).ok()?;
        let payload = raw.get(4..4 + length)?;
        Some(payload.iter().map(|byte| byte ^ KEY).collect())
    }

    /// The state of the fake gzip decoder, shared with the reads it makes.
    struct FakeCtx {
        upstream: RefCell<Box<dyn SourceStream>>,
        state: RefCell<FakeState>,
    }

    #[derive(Default)]
    struct FakeState {
        raw: Vec<u8>,
        output: Option<Vec<u8>>,
        delivered: usize,
        /// The read that the caller made: its buffer, its size, and its callback.
        user: Option<(Rc<dyn IOBuffer>, i32, CompletionOnceCallback)>,
    }

    enum Step {
        Done(i32),
        Pending,
    }

    /// Delivers decoded output into the caller's buffer, if all input is there.
    fn try_deliver(ctx: &FakeCtx) -> Option<i32> {
        let mut guard = ctx.state.borrow_mut();
        let state = &mut *guard;
        let output = state.output.as_ref()?;
        let (dest, size, _) = state.user.as_ref()?;
        let remaining = output.get(state.delivered..).unwrap_or(&[]);
        let count = remaining.len().min(usize::try_from(*size).unwrap_or(0));
        let chunk = remaining.get(..count).unwrap_or(&[]);
        assert!(dest.fill(chunk), "the caller's buffer is too small");
        state.delivered += count;
        i32::try_from(count).ok()
    }

    /// Adds the bytes of one upstream read. Returns the error of a failed read.
    fn absorb(ctx: &FakeCtx, chunk: &dyn IOBuffer, result: i32) -> Result<(), i32> {
        if result < 0 {
            return Err(result);
        }
        if result == 0 {
            return Err(ERR_CONTENT_DECODING_FAILED);
        }
        let count = usize::try_from(result).unwrap_or(0);
        let bytes = chunk.first(count).to_vec();
        let mut state = ctx.state.borrow_mut();
        state.raw.extend_from_slice(&bytes);
        let decoded = decode_if_complete(&state.raw);
        if state.output.is_none() {
            state.output = decoded;
        }
        Ok(())
    }

    /// Reads upstream until the caller's read can be answered.
    fn advance(ctx: &Rc<FakeCtx>) -> Step {
        loop {
            if let Some(count) = try_deliver(ctx) {
                return Step::Done(count);
            }
            let chunk: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(CHUNK));
            let next = ctx.clone();
            let next_chunk = chunk.clone();
            let result = ctx.upstream.borrow_mut().read(
                chunk.clone(),
                i32::try_from(CHUNK).unwrap_or(i32::MAX),
                Box::new(move |result| on_chunk(&next, next_chunk.as_ref(), result)),
            );
            if result == ERR_IO_PENDING {
                return Step::Pending;
            }
            if let Err(error) = absorb(ctx, chunk.as_ref(), result) {
                return Step::Done(error);
            }
        }
    }

    /// An upstream read completes later. Its result finishes the caller's read,
    /// or starts the next upstream read.
    fn on_chunk(ctx: &Rc<FakeCtx>, chunk: &dyn IOBuffer, result: i32) {
        let outcome = match absorb(ctx, chunk, result) {
            Err(error) => Step::Done(error),
            Ok(()) => advance(ctx),
        };
        if let Step::Done(count) = outcome {
            let user = ctx.state.borrow_mut().user.take();
            if let Some((_, _, callback)) = user {
                callback(count);
            }
        }
    }

    /// The fake gzip decoder. It stands in for `GzipSourceStream`.
    struct FakeGzip {
        ctx: Rc<FakeCtx>,
    }

    impl SourceStream for FakeGzip {
        fn stream_type(&self) -> SourceStreamType {
            SourceStreamType::Gzip
        }

        fn read(
            &mut self,
            dest_buffer: Rc<dyn IOBuffer>,
            buffer_size: i32,
            callback: CompletionOnceCallback,
        ) -> i32 {
            self.ctx.state.borrow_mut().user = Some((dest_buffer, buffer_size, callback));
            match advance(&self.ctx) {
                Step::Done(count) => {
                    self.ctx.state.borrow_mut().user = None;
                    count
                }
                Step::Pending => ERR_IO_PENDING,
            }
        }

        fn description(&self) -> String {
            default_description()
        }

        fn may_have_more_bytes(&self) -> bool {
            true
        }
    }

    /// Makes the fake gzip decoder, and nothing else.
    struct FakeDecoders;

    impl DecodingSourceStreamFactory for FakeDecoders {
        fn create_brotli_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }

        fn create_gzip_source_stream(
            &self,
            upstream: Box<dyn SourceStream>,
            _stream_type: SourceStreamType,
        ) -> Option<Box<dyn SourceStream>> {
            let ctx = Rc::new(FakeCtx {
                upstream: RefCell::new(upstream),
                state: RefCell::new(FakeState::default()),
            });
            Some(Box::new(FakeGzip { ctx }))
        }

        fn create_zstd_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
    }

    /// One raw read of a script: it fills the buffer, and returns a result.
    type RawStep = Box<dyn FnMut(Rc<dyn IOBuffer>, i32) -> i32>;

    /// Plays the steps in order. A read after the last step fails the test.
    fn scripted(steps: Vec<RawStep>) -> ReadRawDataCallback {
        let mut steps: VecDeque<RawStep> = steps.into();
        Box::new(move |dest, size| match steps.pop_front() {
            Some(mut step) => step(dest, size),
            None => panic!("unexpected raw read"),
        })
    }

    /// A read that fills `data` and returns its length.
    fn fill_step(data: Vec<u8>) -> RawStep {
        Box::new(move |dest: Rc<dyn IOBuffer>, size: i32| {
            assert!(usize::try_from(size).unwrap_or(0) >= data.len());
            assert!(dest.fill(&data));
            i32::try_from(data.len()).unwrap_or(i32::MAX)
        })
    }

    /// A read that fills `data`, and completes later through `slot`.
    fn async_fill_step(
        data: Vec<u8>,
        queue: TaskQueue,
        slot: Rc<RefCell<Option<RawReadCompleter>>>,
    ) -> RawStep {
        Box::new(move |dest: Rc<dyn IOBuffer>, size: i32| {
            assert!(usize::try_from(size).unwrap_or(0) >= data.len());
            assert!(dest.fill(&data));
            let count = i32::try_from(data.len()).unwrap_or(i32::MAX);
            post_completion(&queue, &slot, count);
            ERR_IO_PENDING
        })
    }

    /// A read that returns `ERR_IO_PENDING`, and completes later with `result`.
    fn async_result_step(
        result: i32,
        queue: TaskQueue,
        slot: Rc<RefCell<Option<RawReadCompleter>>>,
    ) -> RawStep {
        Box::new(move |_dest: Rc<dyn IOBuffer>, _size: i32| {
            post_completion(&queue, &slot, result);
            ERR_IO_PENDING
        })
    }

    /// `CallOnReadRawDataCompletedAsync`: completes the pending raw read later.
    fn post_completion(
        queue: &TaskQueue,
        slot: &Rc<RefCell<Option<RawReadCompleter>>>,
        result: i32,
    ) {
        let completer = slot
            .borrow()
            .clone()
            .expect("the completer is set before the read");
        let _ = queue.post(move || completer.complete(result));
    }

    /// Checks the decoded data, the raw data, and the completion status.
    fn check_result(
        partial: PartialDecoder,
        expected_decoded: &[u8],
        expected_raw: &[u8],
        expected_status: Option<Error>,
    ) {
        assert_eq!(&*partial.decoded_data(), expected_decoded);
        let mut result = partial.take_result();
        assert_eq!(result.has_raw_data(), !expected_decoded.is_empty());
        let mut raw_out = vec![0u8; expected_raw.len()];
        assert_eq!(result.consume_raw_data(&mut raw_out), expected_raw.len());
        assert_eq!(raw_out, expected_raw);
        assert_eq!(result.completion_status(), expected_status);
    }

    fn gzip_types() -> Vec<SourceStreamType> {
        vec![SourceStreamType::Gzip]
    }

    fn new_decoder(
        read: ReadRawDataCallback,
        types: &[SourceStreamType],
        size: usize,
    ) -> PartialDecoder {
        PartialDecoder::new(read, types, size, &FakeDecoders).expect("the decoder can be made")
    }

    #[test]
    fn gzip_simple_sync_read() {
        let compressed = compress_gzip(TEST_BODY);
        let reader = scripted(vec![fill_step(compressed.clone())]);
        let mut partial = new_decoder(reader, &gzip_types(), MAX_BYTES_TO_SNIFF);
        assert_eq!(
            partial.read_decoded_data_more(Box::new(|_| panic!("callback not expected"))),
            i32::try_from(TEST_BODY.len()).unwrap_or(0)
        );
        assert!(!partial.read_in_progress());
        check_result(partial, TEST_BODY, &compressed, None);
    }

    #[test]
    fn gzip_simple_async_read() {
        let compressed = compress_gzip(TEST_BODY);
        let queue = TaskQueue::default();
        let slot = Rc::new(RefCell::new(None));
        let reader = scripted(vec![async_fill_step(
            compressed.clone(),
            queue.clone(),
            slot.clone(),
        )]);
        let mut partial = new_decoder(reader, &gzip_types(), MAX_BYTES_TO_SNIFF);
        *slot.borrow_mut() = Some(partial.raw_read_completer());
        let done = Rc::new(Cell::new(None));
        let done_for_callback = done.clone();
        assert_eq!(
            partial.read_decoded_data_more(Box::new(
                move |result| done_for_callback.set(Some(result))
            )),
            ERR_IO_PENDING
        );
        assert!(partial.read_in_progress());
        queue.run_until_idle();
        assert_eq!(
            done.get(),
            Some(i32::try_from(TEST_BODY.len()).unwrap_or(0))
        );
        check_result(partial, TEST_BODY, &compressed, None);
    }

    #[test]
    fn gzip_sync_two_reads() {
        let compressed = compress_gzip(TEST_BODY);
        let (first_chunk, second_chunk) = compressed.split_at(compressed.len() / 2);
        let reader = scripted(vec![
            fill_step(first_chunk.to_vec()),
            fill_step(second_chunk.to_vec()),
        ]);
        let mut partial = new_decoder(reader, &gzip_types(), MAX_BYTES_TO_SNIFF);
        assert_eq!(
            partial.read_decoded_data_more(Box::new(|_| panic!("callback not expected"))),
            i32::try_from(TEST_BODY.len()).unwrap_or(0)
        );
        assert!(!partial.read_in_progress());
        check_result(partial, TEST_BODY, &compressed, None);
    }

    #[test]
    fn gzip_async_two_reads() {
        let compressed = compress_gzip(TEST_BODY);
        let (first_chunk, second_chunk) = compressed.split_at(compressed.len() / 2);
        let queue = TaskQueue::default();
        let slot = Rc::new(RefCell::new(None));
        let reader = scripted(vec![
            async_fill_step(first_chunk.to_vec(), queue.clone(), slot.clone()),
            async_fill_step(second_chunk.to_vec(), queue.clone(), slot.clone()),
        ]);
        let mut partial = new_decoder(reader, &gzip_types(), MAX_BYTES_TO_SNIFF);
        *slot.borrow_mut() = Some(partial.raw_read_completer());
        let done = Rc::new(Cell::new(None));
        let done_for_callback = done.clone();
        assert_eq!(
            partial.read_decoded_data_more(Box::new(
                move |result| done_for_callback.set(Some(result))
            )),
            ERR_IO_PENDING
        );
        assert!(partial.read_in_progress());
        queue.run_until_idle();
        assert_eq!(
            done.get(),
            Some(i32::try_from(TEST_BODY.len()).unwrap_or(0))
        );
        check_result(partial, TEST_BODY, &compressed, None);
    }

    #[test]
    fn sync_error() {
        let reader = scripted(vec![Box::new(|_dest: Rc<dyn IOBuffer>, _size: i32| {
            ERR_FAILED
        })]);
        let mut partial = new_decoder(reader, &gzip_types(), MAX_BYTES_TO_SNIFF);
        assert_eq!(
            partial.read_decoded_data_more(Box::new(|_| panic!("callback not expected"))),
            ERR_FAILED
        );
        assert!(!partial.read_in_progress());
        check_result(partial, b"", b"", Some(ERR_FAILED));
    }

    #[test]
    fn async_error() {
        let queue = TaskQueue::default();
        let slot = Rc::new(RefCell::new(None));
        let reader = scripted(vec![async_result_step(
            ERR_FAILED,
            queue.clone(),
            slot.clone(),
        )]);
        let mut partial = new_decoder(reader, &gzip_types(), MAX_BYTES_TO_SNIFF);
        *slot.borrow_mut() = Some(partial.raw_read_completer());
        let done = Rc::new(Cell::new(None));
        let done_for_callback = done.clone();
        assert_eq!(
            partial.read_decoded_data_more(Box::new(
                move |result| done_for_callback.set(Some(result))
            )),
            ERR_IO_PENDING
        );
        assert!(partial.read_in_progress());
        queue.run_until_idle();
        assert_eq!(done.get(), Some(ERR_FAILED));
        assert!(!partial.read_in_progress());
        check_result(partial, b"", b"", Some(ERR_FAILED));
    }

    #[test]
    fn no_decoding() {
        let reader = scripted(vec![
            fill_step(TEST_BODY.to_vec()),
            Box::new(|_dest: Rc<dyn IOBuffer>, _size: i32| OK),
        ]);
        let mut partial = new_decoder(reader, &[], MAX_BYTES_TO_SNIFF);
        assert_eq!(
            partial.read_decoded_data_more(Box::new(|_| panic!("callback not expected"))),
            i32::try_from(TEST_BODY.len()).unwrap_or(0)
        );
        assert!(!partial.read_in_progress());

        // Read more.
        assert_eq!(
            partial.read_decoded_data_more(Box::new(|_| panic!("callback not expected"))),
            OK
        );
        check_result(partial, TEST_BODY, TEST_BODY, Some(OK));
    }

    #[test]
    fn gzip_partial_read() {
        let compressed = compress_gzip(TEST_BODY);
        // Only read half of the decoded data.
        let read_size = TEST_BODY.len() / 2;
        let reader = scripted(vec![fill_step(compressed.clone())]);
        let mut partial = new_decoder(reader, &gzip_types(), read_size);
        assert_eq!(
            partial.read_decoded_data_more(Box::new(|_| panic!("callback not expected"))),
            i32::try_from(read_size).unwrap_or(0)
        );
        assert!(!partial.read_in_progress());
        check_result(partial, &TEST_BODY[..read_size], &compressed, None);
    }

    #[test]
    fn no_decoding_partial_read() {
        // Use a small decoded buffer size to force partial reading.
        let decoded_buffer_size = 5usize;
        assert!(
            decoded_buffer_size < TEST_BODY.len(),
            "decoded buffer size should be smaller than test body size"
        );
        let reader: ReadRawDataCallback =
            scripted(vec![Box::new(move |dest: Rc<dyn IOBuffer>, size: i32| {
                assert_eq!(usize::try_from(size).unwrap_or(0), decoded_buffer_size);
                assert!(dest.fill(&TEST_BODY[..decoded_buffer_size]));
                i32::try_from(decoded_buffer_size).unwrap_or(0)
            })]);
        let mut partial = new_decoder(reader, &[], decoded_buffer_size);
        assert_eq!(
            partial.read_decoded_data_more(Box::new(|_| panic!("callback not expected"))),
            i32::try_from(decoded_buffer_size).unwrap_or(0)
        );
        assert!(!partial.read_in_progress());
        check_result(
            partial,
            &TEST_BODY[..decoded_buffer_size],
            &TEST_BODY[..decoded_buffer_size],
            None,
        );
    }

    #[test]
    fn consume_raw_data_in_chunks() {
        let compressed = compress_gzip(TEST_BODY);
        let (first_chunk, second_chunk) = compressed.split_at(compressed.len() / 2);
        let reader = scripted(vec![
            fill_step(first_chunk.to_vec()),
            fill_step(second_chunk.to_vec()),
        ]);
        let mut partial = new_decoder(reader, &gzip_types(), MAX_BYTES_TO_SNIFF);
        assert_eq!(
            partial.read_decoded_data_more(Box::new(|_| panic!("callback not expected"))),
            i32::try_from(TEST_BODY.len()).unwrap_or(0)
        );
        let mut raw_data = partial.take_result();
        assert!(raw_data.has_raw_data());

        // Consume raw data in chunks.
        let chunk_size = 4usize;
        let mut raw_bytes_out = Vec::new();
        let mut total_consumed = 0usize;
        while total_consumed < compressed.len() {
            let mut chunk = vec![0u8; chunk_size];
            let consumed = raw_data.consume_raw_data(&mut chunk);
            assert!(consumed > 0);
            raw_bytes_out.extend_from_slice(&chunk[..consumed]);
            total_consumed += consumed;
        }

        assert_eq!(total_consumed, compressed.len());
        assert_eq!(raw_bytes_out, compressed);

        // Verify that there is no more raw data.
        assert!(!raw_data.has_raw_data());
        let mut chunk = vec![0u8; chunk_size];
        assert_eq!(raw_data.consume_raw_data(&mut chunk), 0);
    }
}
