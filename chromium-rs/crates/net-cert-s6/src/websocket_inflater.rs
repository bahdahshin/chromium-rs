// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_inflater.{h,cc}`: a decompressor for the
//! DEFLATE data of permessage-deflate WebSocket messages (RFC 7692).
//!
//! The zlib stream is in no crate, so it is taken through [`ZlibBackend`] and
//! [`ZlibStream`]. Everything around it is ported here: the output ring buffer,
//! the input queue that holds data while the output is full ("choked" input),
//! the error bookkeeping and the tail block that ends a message.
//!
//! The C++ `IOBufferWithSize` of [`WebSocketInflater::get_output`] is returned
//! as an owned [`IOBufferWithSize`], since nothing shares it here.

use std::collections::VecDeque;
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use net_base_s3::features::RUST_ZLIB_IN_WEB_SOCKETS;
use net_base_s4::io_buffer::IOBufferWithSize;

/// zlib's `Z_OK`.
pub const Z_OK: i32 = 0;
/// zlib's `Z_STREAM_END`.
pub const Z_STREAM_END: i32 = 1;
/// zlib's `Z_STREAM_ERROR`. Returned here when [`WebSocketInflater::initialize`]
/// has not succeeded.
pub const Z_STREAM_ERROR: i32 = -2;
/// zlib's `Z_BUF_ERROR`.
pub const Z_BUF_ERROR: i32 = -5;
/// zlib's `Z_VERSION_ERROR`.
pub const Z_VERSION_ERROR: i32 = -6;
/// zlib's `Z_NO_FLUSH`.
pub const Z_NO_FLUSH: i32 = 0;
/// zlib's `Z_SYNC_FLUSH`.
pub const Z_SYNC_FLUSH: i32 = 2;

/// The tail block that ends a DEFLATE message, RFC 7692 section 7.2.1.
const DEFLATE_TAIL: [u8; 4] = [0x00, 0x00, 0xff, 0xff];

/// The result of one call of `inflate()`: the return code, and the bytes that
/// were read from the input and written to the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InflateStep {
    pub result: i32,
    pub consumed: usize,
    pub written: usize,
}

/// One zlib inflate stream, `z_stream` with `inflate()`. Dropping the stream must
/// end it, as the C++ destructor does with `inflateEnd` or `Cr_z_rs_inflateEnd`.
pub trait ZlibStream {
    /// `inflate(stream, flush)` with `next_in` and `avail_in` set from `input` and
    /// `next_out` and `avail_out` from `output`.
    fn inflate(&mut self, input: &[u8], output: &mut [u8], flush: i32) -> InflateStep;

    /// `inflateReset`, or `Cr_z_rs_inflateReset` for the Rust zlib. Returns zlib's
    /// return code.
    fn reset(&mut self) -> i32;
}

/// Creates zlib inflate streams, `inflateInit2` for the C++ zlib, and
/// `Cr_z_rs_inflateInit2_` for the Rust zlib when `use_rust_zlib` is true.
pub trait ZlibBackend {
    /// Returns the new stream, or zlib's error code. `window_bits` is passed as
    /// zlib takes it: negative for raw DEFLATE data.
    fn inflate_init2(
        &self,
        use_rust_zlib: bool,
        window_bits: i32,
    ) -> Result<Box<dyn ZlibStream>, i32>;
}

/// `WebSocketInflater::OutputBuffer`: a ring buffer of decompressed bytes with a
/// fixed capacity. The buffer holds one more byte than the capacity, as a
/// sentinel that tells a full buffer from an empty one.
#[derive(Debug)]
struct OutputBuffer {
    capacity: usize,
    buffer: Vec<u8>,
    head: usize,
    tail: usize,
}

impl OutputBuffer {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            // 1 for the sentinel.
            buffer: vec![0; capacity + 1],
            head: 0,
            tail: 0,
        }
    }

    /// `Size`: the number of bytes that are waiting to be read.
    fn size(&self) -> usize {
        (self.tail + self.buffer.len() - self.head) % self.buffer.len()
    }

    /// `GetTail`: the writable area after the tail. A user writes into it and then
    /// calls [`OutputBuffer::advance_tail`]. The area may be shorter than the free
    /// space, when it reaches the end of the buffer.
    fn get_tail(&mut self) -> &mut [u8] {
        let len = self.buffer.len();
        let length = (self.capacity - self.size()).min(len - self.tail);
        let start = self.tail;
        self.buffer
            .get_mut(start..start + length)
            .unwrap_or_default()
    }

    /// `Read`: copies `dest.len()` bytes from the head and drops them from the
    /// buffer. The caller ensures `dest.len() <= size()`.
    fn read(&mut self, dest: &mut [u8]) {
        debug_assert!(dest.len() <= self.size());

        let mut dest = dest;
        if self.tail < self.head {
            let count = dest.len().min(self.buffer.len() - self.head);
            let (first, rest) = dest.split_at_mut(count);
            let start = self.head;
            first.copy_from_slice(self.buffer.get(start..start + count).unwrap_or_default());
            self.advance_head(count);
            dest = rest;
        }

        if dest.is_empty() {
            return;
        }
        debug_assert!(self.head <= self.tail);
        let start = self.head;
        let count = dest.len();
        dest.copy_from_slice(self.buffer.get(start..start + count).unwrap_or_default());
        self.advance_head(count);
    }

    /// `AdvanceHead`.
    fn advance_head(&mut self, advance: usize) {
        debug_assert!(advance <= self.size());
        self.head = (self.head + advance) % self.buffer.len();
    }

    /// `AdvanceTail`: the bytes written to [`OutputBuffer::get_tail`].
    fn advance_tail(&mut self, advance: usize) {
        debug_assert!(advance + self.size() <= self.capacity);
        self.tail = (self.tail + advance) % self.buffer.len();
    }
}

/// `WebSocketInflater::InputQueue`: the compressed input that has not been
/// inflated yet. It is a queue of blocks of `capacity` bytes each. The queue
/// itself can grow without limit.
#[derive(Debug)]
struct InputQueue {
    capacity: usize,
    head_of_first_buffer: usize,
    tail_of_last_buffer: usize,
    buffers: VecDeque<Vec<u8>>,
}

impl InputQueue {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            head_of_first_buffer: 0,
            tail_of_last_buffer: 0,
            buffers: VecDeque::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.buffers.is_empty()
    }

    /// `Top`: the first unconsumed bytes. The C++ returns a view. This port copies
    /// them, so that the caller can inflate them while it holds the queue.
    ///
    /// The queue must not be empty (`DCHECK`).
    fn top(&self) -> Vec<u8> {
        debug_assert!(!self.is_empty());
        let Some(first) = self.buffers.front() else {
            return Vec::new();
        };
        let end = if self.buffers.len() == 1 {
            self.tail_of_last_buffer
        } else {
            self.capacity
        };
        first
            .get(self.head_of_first_buffer..end)
            .map(<[u8]>::to_vec)
            .unwrap_or_default()
    }

    /// `Push`: appends `data` to the queue.
    fn push(&mut self, data: &[u8]) {
        // With no capacity no byte can be stored (`DCHECK_GT`).
        debug_assert!(self.capacity > 0);
        if self.capacity == 0 {
            return;
        }
        let mut data = data;
        while !data.is_empty() {
            if self.is_empty() || self.tail_of_last_buffer == self.capacity {
                self.buffers.push_back(vec![0; self.capacity]);
                self.tail_of_last_buffer = 0;
            }
            self.take_and_push_to_last_buffer(&mut data);
        }
    }

    /// `Consume`: drops the first `size` bytes. `size` must not be more than the
    /// first block holds (`DCHECK`).
    fn consume(&mut self, size: usize) {
        debug_assert!(!self.is_empty());
        debug_assert!(size + self.head_of_first_buffer <= self.capacity);

        self.head_of_first_buffer += size;
        if self.head_of_first_buffer == self.capacity {
            self.buffers.pop_front();
            self.head_of_first_buffer = 0;
        }
        if self.buffers.len() == 1 && self.head_of_first_buffer == self.tail_of_last_buffer {
            self.buffers.pop_front();
            self.head_of_first_buffer = 0;
            self.tail_of_last_buffer = 0;
        }
    }

    /// `TakeAndPushToLastBuffer`: copies as much of `data` as fits in the last
    /// block, and moves `data` past the copied bytes.
    fn take_and_push_to_last_buffer(&mut self, data: &mut &[u8]) {
        debug_assert!(!self.is_empty());
        let count = data.len().min(self.capacity - self.tail_of_last_buffer);
        if count == 0 {
            return;
        }
        let (taken, rest) = data.split_at(count);
        let start = self.tail_of_last_buffer;
        if let Some(buffer) = self.buffers.back_mut() {
            if let Some(dest) = buffer.get_mut(start..start + count) {
                dest.copy_from_slice(taken);
            }
        }
        self.tail_of_last_buffer += count;
        *data = rest;
    }
}

/// `WebSocketInflater`: inflates the DEFLATE data of WebSocket messages.
///
/// Call [`WebSocketInflater::initialize`] once before the other functions. The
/// output is read with [`WebSocketInflater::get_output`]. When the output buffer
/// is full, the rest of the input waits in the input queue, and is inflated when
/// the output is read.
pub struct WebSocketInflater {
    stream: Option<Box<dyn ZlibStream>>,
    input_queue: InputQueue,
    output_buffer: OutputBuffer,

    zlib_error: Option<i32>,
    decompression_time: TimeDelta,
    decompressed_bytes: u64,
}

impl WebSocketInflater {
    /// `kDefaultBufferCapacity`: the output buffer size of [`WebSocketInflater::new`].
    pub const DEFAULT_BUFFER_CAPACITY: usize = 512;
    /// `kDefaultInputIOBufferCapacity`: the input block size of [`WebSocketInflater::new`].
    pub const DEFAULT_INPUT_IO_BUFFER_CAPACITY: usize = 512;

    /// `WebSocketInflater()`: with the default capacities.
    pub fn new() -> Self {
        Self::with_capacities(
            Self::DEFAULT_INPUT_IO_BUFFER_CAPACITY,
            Self::DEFAULT_BUFFER_CAPACITY,
        )
    }

    /// `WebSocketInflater(input_queue_capacity, output_buffer_capacity)`. Both
    /// capacities must be positive (`DCHECK_GT`).
    pub fn with_capacities(input_queue_capacity: usize, output_buffer_capacity: usize) -> Self {
        debug_assert!(input_queue_capacity > 0);
        debug_assert!(output_buffer_capacity > 0);
        Self {
            stream: None,
            input_queue: InputQueue::new(input_queue_capacity),
            output_buffer: OutputBuffer::new(output_buffer_capacity),
            zlib_error: None,
            decompression_time: TimeDelta::default(),
            decompressed_bytes: 0,
        }
    }

    /// `Initialize(window_bits)`. Returns true if there is no error. `window_bits`
    /// must be between 8 and 15, both inclusive. This must be called exactly once,
    /// before the other functions. The feature in `features` chooses the Rust zlib.
    pub fn initialize(
        &mut self,
        window_bits: i32,
        features: &FeatureList,
        backend: &dyn ZlibBackend,
    ) -> bool {
        debug_assert!((8..=15).contains(&window_bits));
        let use_rust_zlib = features.is_enabled(&RUST_ZLIB_IN_WEB_SOCKETS);
        match backend.inflate_init2(use_rust_zlib, -window_bits) {
            Ok(stream) => {
                self.stream = Some(stream);
                true
            }
            Err(code) => {
                // CHECK_NE(Z_VERSION_ERROR, result).
                assert_ne!(code, Z_VERSION_ERROR, "zlib version mismatch");
                false
            }
        }
    }

    /// `AddBytes(data)`. Adds `data` to the decompressor. Returns true if there is
    /// no error. If the output buffer is full, the rest of the input is stored in
    /// the input queue, still compressed.
    pub fn add_bytes(&mut self, data: &[u8]) -> bool {
        if data.is_empty() {
            return true;
        }

        if !self.input_queue.is_empty() {
            // Choked: keep the data in the queue.
            self.input_queue.push(data);
            return true;
        }

        let mut input = data;
        let result = self.inflate_with_flush(&mut input);
        if !input.is_empty() {
            self.input_queue.push(input);
        }

        self.check_result(result)
    }

    /// `Finish()`. Ends a message by adding the DEFLATE tail block, which RFC 7692
    /// section 7.2.1 removes. Flushes the decompressed output of the stream. Returns
    /// true if there is no error.
    pub fn finish(&mut self) -> bool {
        self.add_bytes(&DEFLATE_TAIL)
    }

    /// `GetOutput(size)`. Returns up to `size` bytes of decompressed output. The
    /// returned bytes are removed from the output and are not returned again. If
    /// input is choked, this may start the inflation again. Returns `None` if there
    /// is an inflation error.
    ///
    /// Even after `finish()` and a call with `size` equal to
    /// [`WebSocketInflater::current_output_size`], the inflater may hold more data.
    /// Check that `current_output_size()` is zero to know that it is empty.
    pub fn get_output(&mut self, size: usize) -> Option<IOBufferWithSize> {
        // The output grows with the data that is produced, not with `size`.
        let mut output = Vec::new();
        while output.len() < size && self.output_buffer.size() > 0 {
            let count = self.output_buffer.size().min(size - output.len());
            let mut chunk = vec![0; count];
            self.output_buffer.read(&mut chunk);
            output.extend_from_slice(&chunk);
            let result = self.inflate_choked_input();
            if !self.check_result(result) {
                return None;
            }
        }

        let mut buffer = IOBufferWithSize::new(output.len());
        buffer.span_mut().copy_from_slice(&output);
        Some(buffer)
    }

    /// `CurrentOutputSize()`: the size of the decompressed output that waits to be
    /// read.
    pub fn current_output_size(&self) -> usize {
        self.output_buffer.size()
    }

    /// `zlib_error()`: the return code of the `inflate()` call that made the
    /// decompression fail, if it failed.
    pub fn zlib_error(&self) -> Option<i32> {
        self.zlib_error
    }

    /// `decompression_time()`: the total time spent in the decompressor.
    pub fn decompression_time(&self) -> TimeDelta {
        self.decompression_time
    }

    /// `decompressed_bytes()`: the total size of the decompressed data.
    pub fn decompressed_bytes(&self) -> u64 {
        self.decompressed_bytes
    }

    /// `InflateWithFlush(input)`. Inflates `input` with `Z_NO_FLUSH`, and with
    /// `Z_SYNC_FLUSH` if there is no output yet. `input` is moved past the consumed
    /// bytes.
    fn inflate_with_flush(&mut self, input: &mut &[u8]) -> i32 {
        let result = self.inflate(input, Z_NO_FLUSH);
        if result != Z_OK && result != Z_BUF_ERROR {
            return result;
        }

        if self.current_output_size() > 0 {
            return result;
        }
        // No output, so Z_SYNC_FLUSH makes sure that all the input is flushed.
        self.inflate(input, Z_SYNC_FLUSH)
    }

    /// `Inflate(input, flush)`. Inflates `input` into the output buffer until the
    /// buffer is full or the decompressor makes no progress. `input` is moved past
    /// the consumed bytes. At the end of a DEFLATE stream the decompressor is reset.
    fn inflate(&mut self, input: &mut &[u8], flush: i32) -> i32 {
        let mut result = Z_BUF_ERROR;
        loop {
            if self.output_buffer.get_tail().is_empty() {
                break;
            }

            let step = self.decompress(input, flush);
            let Some(step) = step else {
                return Z_STREAM_ERROR;
            };
            self.output_buffer.advance_tail(step.written);
            result = step.result;
            if result == Z_STREAM_END {
                // A block with BFINAL set. Reset the decompression state.
                result = match self.stream.as_mut() {
                    Some(stream) => stream.reset(),
                    None => Z_STREAM_ERROR,
                };
            } else if step.written == 0 {
                break;
            }

            if result != Z_OK && result != Z_BUF_ERROR {
                break;
            }
        }
        result
    }

    /// `InflateChokedInput()`. Inflates the input queue, from its first block.
    fn inflate_choked_input(&mut self) -> i32 {
        if self.input_queue.is_empty() {
            let mut no_input: &[u8] = &[];
            return self.inflate_with_flush(&mut no_input);
        }

        let mut result = Z_BUF_ERROR;
        while !self.input_queue.is_empty() {
            let top = self.input_queue.top();
            let mut input: &[u8] = &top;
            result = self.inflate_with_flush(&mut input);
            self.input_queue.consume(top.len() - input.len());

            if result != Z_OK && result != Z_BUF_ERROR {
                return result;
            }

            if !input.is_empty() {
                // Some input is not consumed yet.
                break;
            }
        }
        result
    }

    /// `Decompress(input, output, flush)`: one `inflate()` call, into the writable
    /// area of the output buffer. `input` is moved past the consumed bytes. Returns
    /// `None` if there is no stream.
    fn decompress(&mut self, input: &mut &[u8], flush: i32) -> Option<InflateStep> {
        debug_assert!(flush == Z_NO_FLUSH || flush == Z_SYNC_FLUSH);
        let stream = self.stream.as_mut()?;
        let started = Instant::now();
        let output = self.output_buffer.get_tail();
        let step = stream.inflate(input, output, flush);
        self.decompression_time += TimeDelta::from_micros(
            i64::try_from(started.elapsed().as_micros()).unwrap_or(i64::MAX),
        );
        self.decompressed_bytes += step.written as u64;
        *input = input.get(step.consumed..).unwrap_or_default();
        Some(step)
    }

    /// `CheckResult(result)`: returns whether `result` is not an error. Keeps the
    /// first error in `zlib_error`.
    fn check_result(&mut self, result: i32) -> bool {
        if result == Z_OK || result == Z_BUF_ERROR {
            return true;
        }
        if self.zlib_error.is_none() {
            self.zlib_error = Some(result);
        }
        false
    }
}

impl Default for WebSocketInflater {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_buffer_wraps_and_keeps_the_sentinel() {
        let mut buffer = OutputBuffer::new(4);
        assert_eq!(buffer.size(), 0);
        let tail = buffer.get_tail();
        assert_eq!(tail.len(), 4);
        tail[..3].copy_from_slice(&[1, 2, 3]);
        buffer.advance_tail(3);
        assert_eq!(buffer.size(), 3);

        let mut first = [0u8; 2];
        buffer.read(&mut first);
        assert_eq!(first, [1, 2]);
        // Three bytes are free, but the tail is at index 3 and the buffer ends at 5, so
        // the writable area stops there.
        assert_eq!(buffer.get_tail().len(), 2);
    }

    #[test]
    fn input_queue_keeps_blocks_in_order() {
        let mut queue = InputQueue::new(4);
        queue.push(&[1, 2, 3, 4, 5, 6]);
        assert_eq!(queue.top(), vec![1, 2, 3, 4]);
        queue.consume(4);
        assert_eq!(queue.top(), vec![5, 6]);
        queue.consume(2);
        assert!(queue.is_empty());
    }
}
