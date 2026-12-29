// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_deflater.h` and `.cc`.
//!
//! The compression is zlib's raw deflate stream. zlib is not in any crate, so
//! the caller supplies it as a [`RawDeflate`]. The `libz-rs-sys` variant
//! (`features::kRustZlibInWebSockets`) is not ported: a caller that wants it
//! supplies its own [`RawDeflate`].

use std::collections::VecDeque;
use std::time::Instant;

use chromium_base::time::TimeDelta;

/// `Z_NO_FLUSH`.
pub const Z_NO_FLUSH: i32 = 0;
/// `Z_SYNC_FLUSH`.
pub const Z_SYNC_FLUSH: i32 = 2;
/// `Z_OK`.
pub const Z_OK: i32 = 0;
/// `Z_BUF_ERROR`: the compressor made no progress.
pub const Z_BUF_ERROR: i32 = -5;
/// `Z_VERSION_ERROR`.
pub const Z_VERSION_ERROR: i32 = -6;

/// The size of the buffer that each `deflate()` call writes to.
const FIXED_BUFFER_SIZE: usize = 4096;

/// What one `deflate()` call did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeflateStep {
    /// The zlib return code.
    pub result: i32,
    /// The bytes of the input that were consumed.
    pub consumed: usize,
    /// The bytes of the output that were written.
    pub written: usize,
}

/// The zlib calls that the deflater makes. The caller implements them, on a
/// raw deflate stream with the same settings as the C++ code.
pub trait RawDeflate {
    /// `deflateInit2` with `Z_DEFAULT_COMPRESSION`, `Z_DEFLATED`, the given
    /// `window_bits` (negative for a raw stream), memory level 8 and
    /// `Z_DEFAULT_STRATEGY`. Returns the zlib return code.
    fn init(&mut self, window_bits: i32) -> i32;

    /// `deflate` with the input and output buffers, and `flush`.
    fn deflate(&mut self, input: &[u8], output: &mut [u8], flush: i32) -> DeflateStep;

    /// `deflateReset`.
    fn reset(&mut self);

    /// `deflateEnd`.
    fn end(&mut self);
}

/// `WebSocketDeflater::ContextTakeOverMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextTakeOverMode {
    DoNotTakeOverContext = 0,
    TakeOverContext = 1,
}

impl ContextTakeOverMode {
    /// `NUM_CONTEXT_TAKEOVER_MODE_TYPES`: the number of modes.
    pub const NUM_CONTEXT_TAKEOVER_MODE_TYPES: usize = 2;
}

/// `WebSocketDeflater`.
pub struct WebSocketDeflater {
    stream: Box<dyn RawDeflate>,
    /// True once `Initialize` has succeeded, which is when `stream_` is set in
    /// the C++ code.
    initialized: bool,
    mode: ContextTakeOverMode,
    buffer: VecDeque<u8>,
    fixed_buffer: Vec<u8>,
    /// True if bytes were added after the last `Finish`.
    are_bytes_added: bool,
    zlib_error: Option<i32>,
    compression_time: TimeDelta,
    uncompressed_bytes: u64,
    compressed_bytes: u64,
}

impl WebSocketDeflater {
    /// `WebSocketDeflater(ContextTakeOverMode mode)`. `stream` is a raw stream
    /// that is not yet initialized.
    pub fn new(mode: ContextTakeOverMode, stream: Box<dyn RawDeflate>) -> Self {
        Self {
            stream,
            initialized: false,
            mode,
            buffer: VecDeque::new(),
            fixed_buffer: Vec::new(),
            are_bytes_added: false,
            zlib_error: None,
            compression_time: TimeDelta::default(),
            uncompressed_bytes: 0,
            compressed_bytes: 0,
        }
    }

    /// `Initialize`: starts the stream. `window_bits` must be from 8 to 15.
    /// Returns false if the stream could not be set up. It must be called once,
    /// before the other methods.
    ///
    /// # Panics
    ///
    /// Panics if the stream is initialized twice, or if `window_bits` is out
    /// of range, in debug builds: those are C++ `DCHECK`s. Panics always if
    /// zlib reports a version error, as the C++ `CHECK` does.
    pub fn initialize(&mut self, window_bits: i32) -> bool {
        debug_assert!(!self.initialized);
        debug_assert!((8..=15).contains(&window_bits));

        // zlib cannot compress with a window of 8 bits, so 9 is used. Such a
        // stream can still be decompressed with 8 bits. See https://crbug.com/691074
        let window_bits = window_bits.max(9);

        let result = self.stream.init(-window_bits);
        assert_ne!(Z_VERSION_ERROR, result);
        if result != Z_OK {
            self.stream.end();
            return false;
        }
        self.fixed_buffer = vec![0; FIXED_BUFFER_SIZE];
        self.initialized = true;
        true
    }

    /// `AddBytes`: compresses `data`. Returns false on an error.
    pub fn add_bytes(&mut self, data: &[u8]) -> bool {
        if data.is_empty() {
            return true;
        }
        self.are_bytes_added = true;
        let result = self.deflate(data, Z_NO_FLUSH);
        self.check_result(result)
    }

    /// `Finish`: flushes the compressed data. Returns false on an error.
    pub fn finish(&mut self) -> bool {
        if !self.are_bytes_added {
            // Consecutive `deflate` calls with `Z_SYNC_FLUSH` and no input fail.
            // The output for empty input is written here instead.
            self.buffer.push_back(0);
            self.reset_context();
            return true;
        }

        let result = self.deflate(&[], Z_SYNC_FLUSH);
        // `Z_BUF_ERROR` means the flush is done, and the compressor waits for
        // input.
        if !self.check_result(result) {
            self.reset_context();
            return false;
        }
        // The specification requires the four trailing octets to be removed.
        if self.current_output_size() < 4 {
            self.reset_context();
            return false;
        }
        let new_len = self.buffer.len() - 4;
        self.buffer.truncate(new_len);
        self.reset_context();
        true
    }

    /// `PushSyncMark`: appends `00 00 FF FF`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if bytes were added since the last `Finish`, as
    /// the C++ `DCHECK` does.
    pub fn push_sync_mark(&mut self) {
        debug_assert!(!self.are_bytes_added);
        self.buffer.extend([0x00, 0x00, 0xFF, 0xFF]);
    }

    /// `GetOutput`: removes the first `size` bytes of the compressed output,
    /// or all of it if it is shorter, and returns them.
    pub fn get_output(&mut self, size: usize) -> Vec<u8> {
        let length_to_copy = size.min(self.buffer.len());
        let out: Vec<u8> = self.buffer.drain(..length_to_copy).collect();
        self.compressed_bytes += length_to_copy as u64;
        out
    }

    /// `CurrentOutputSize`.
    pub fn current_output_size(&self) -> usize {
        self.buffer.len()
    }

    /// `zlib_error`: the return code of the `deflate` call that failed first.
    pub fn zlib_error(&self) -> Option<i32> {
        self.zlib_error
    }

    /// `compression_time`: the total time in the compressor.
    pub fn compression_time(&self) -> TimeDelta {
        self.compression_time
    }

    /// `uncompressed_bytes`: the total size of the input.
    pub fn uncompressed_bytes(&self) -> u64 {
        self.uncompressed_bytes
    }

    /// `compressed_bytes`: the total size of the output returned by
    /// [`WebSocketDeflater::get_output`].
    pub fn compressed_bytes(&self) -> u64 {
        self.compressed_bytes
    }

    /// `ResetContext`: starts the stream again, unless the context is taken over.
    fn reset_context(&mut self) {
        if self.mode == ContextTakeOverMode::DoNotTakeOverContext {
            self.stream.reset();
        }
        self.are_bytes_added = false;
    }

    /// `Deflate`: compresses `input` into the buffer, until the compressor
    /// makes no progress. Returns the last result.
    fn deflate(&mut self, input: &[u8], flush: i32) -> i32 {
        let mut input = input;
        loop {
            let (result, consumed, written) = self.compress(input, flush);
            input = input.get(consumed..).unwrap_or(&[]);
            let data = self.fixed_buffer.get(..written).unwrap_or(&[]);
            self.buffer.extend(data.iter().copied());
            if result != Z_OK {
                debug_assert!(result != Z_BUF_ERROR || input.is_empty());
                return result;
            }
        }
    }

    /// `Compress`: one `deflate` call, from the fixed buffer. Returns the
    /// result, the bytes consumed from `input`, and the bytes written.
    fn compress(&mut self, input: &[u8], flush: i32) -> (i32, usize, usize) {
        debug_assert!(flush == Z_NO_FLUSH || flush == Z_SYNC_FLUSH);
        let timer = Instant::now();
        let step = self.stream.deflate(input, &mut self.fixed_buffer, flush);
        self.compression_time +=
            TimeDelta::from_micros(i64::try_from(timer.elapsed().as_micros()).unwrap_or(i64::MAX));
        self.uncompressed_bytes += step.consumed as u64;
        (step.result, step.consumed, step.written)
    }

    /// `CheckResult`: true unless `result` is an error. The first error is kept.
    fn check_result(&mut self, result: i32) -> bool {
        if result == Z_BUF_ERROR {
            return true;
        }
        if self.zlib_error.is_none() {
            self.zlib_error = Some(result);
        }
        false
    }
}

impl Drop for WebSocketDeflater {
    fn drop(&mut self) {
        if self.initialized {
            self.stream.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A zlib stand-in for the tests that need no compression. It records the
    /// window bits of `init`. The tests here never call `deflate`, so it
    /// panics if it is called.
    struct NoDeflate {
        init_window_bits: Rc<Cell<Option<i32>>>,
    }

    impl RawDeflate for NoDeflate {
        fn init(&mut self, window_bits: i32) -> i32 {
            self.init_window_bits.set(Some(window_bits));
            Z_OK
        }

        fn deflate(&mut self, _input: &[u8], _output: &mut [u8], _flush: i32) -> DeflateStep {
            panic!("this test must not compress")
        }

        fn reset(&mut self) {}

        fn end(&mut self) {}
    }

    fn no_deflate(init_window_bits: &Rc<Cell<Option<i32>>>) -> Box<dyn RawDeflate> {
        Box::new(NoDeflate {
            init_window_bits: Rc::clone(init_window_bits),
        })
    }

    /// `Construct`: an empty stream gives one zero byte at `Finish`.
    #[test]
    fn construct() {
        let window_bits = Rc::new(Cell::new(None));
        let mut deflater = WebSocketDeflater::new(
            ContextTakeOverMode::TakeOverContext,
            no_deflate(&window_bits),
        );
        assert!(deflater.initialize(8));
        assert_eq!(0, deflater.current_output_size());
        assert!(deflater.finish());
        assert_eq!(
            vec![0u8],
            deflater.get_output(deflater.current_output_size())
        );
        assert_eq!(0, deflater.current_output_size());
    }

    /// A window of 8 bits is started with 9 bits, since zlib cannot use 8. The
    /// stream gets the negated size for a raw stream.
    #[test]
    fn initialize_starts_with_at_least_nine_bits() {
        let window_bits = Rc::new(Cell::new(None));
        let mut deflater = WebSocketDeflater::new(
            ContextTakeOverMode::DoNotTakeOverContext,
            no_deflate(&window_bits),
        );
        assert!(deflater.initialize(8));
        assert_eq!(Some(-9), window_bits.get());
        assert_eq!(0, deflater.current_output_size());
    }

    /// A window of 12 bits is passed on as it is, negated.
    #[test]
    fn initialize_keeps_larger_windows() {
        let window_bits = Rc::new(Cell::new(None));
        let mut deflater = WebSocketDeflater::new(
            ContextTakeOverMode::TakeOverContext,
            no_deflate(&window_bits),
        );
        assert!(deflater.initialize(12));
        assert_eq!(Some(-12), window_bits.get());
    }
}
