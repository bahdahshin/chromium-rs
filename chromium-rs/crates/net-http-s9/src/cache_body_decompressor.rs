// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/cache_body_decompressor.{h,cc}`.
//!
//! `CacheBodyDecompressor` does the zstd streaming decompression of cache entry
//! bodies. It keeps the state that the C++ class keeps: the input buffer, the
//! unconsumed "leftover" bytes, the zero-output counter, the output total and
//! the frame-complete flag.
//!
//! The zstd library itself is not ported. The caller supplies it through
//! [`ZstdDecompressorFactory`] and [`ZstdDCtx`]. Creating the context with
//! [`ZstdDecompressorFactory::create_with_window_log_max`] corresponds to the
//! `ZSTD_createDCtx_advanced` call, followed by the `ZSTD_d_windowLogMax`
//! parameter, which is 23 here. A factory that returns `None` is the build
//! without zstd (`NET_DISABLE_ZSTD`), and then `init` returns false.
//!
//! Thread-safety: not thread-safe. Use it on a single sequence.

use std::rc::Rc;

use net_base_s2::net_errors::ERR_CACHE_READ_FAILURE;
use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize};

/// What one call to zstd's stream decompression reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZstdProgress {
    /// Compressed input bytes that zstd consumed.
    pub input_consumed: usize,
    /// Decompressed output bytes that zstd wrote.
    pub output_produced: usize,
    /// True when zstd returned 0, which means the frame is fully decoded. Any
    /// other return value is a hint that more input is expected.
    pub frame_complete: bool,
}

/// A zstd decompression context, the `ZSTD_DCtx` of the C++ code.
pub trait ZstdDCtx {
    /// `ZSTD_decompressStream` over `input` and `output`. Returns `None` when zstd
    /// reports an error.
    fn decompress_stream(&mut self, input: &[u8], output: &mut [u8]) -> Option<ZstdProgress>;
}

/// Makes zstd decompression contexts.
pub trait ZstdDecompressorFactory {
    /// Creates a context and sets its maximum window log to `window_log_max`.
    /// Returns `None` if the context cannot be created or the parameter cannot
    /// be set, and always returns `None` in a build without zstd.
    fn create_with_window_log_max(&self, window_log_max: u32) -> Option<Box<dyn ZstdDCtx>>;
}

/// The window log that `init` sets. 23 is log2(8 MB). It is a security boundary,
/// so a context that cannot be given this limit is not used.
const ZSTD_WINDOW_LOG_MAX: u32 = 23;

/// Upper bound on consecutive zero-output decompression calls before the stream
/// is declared corrupt.
pub const MAX_CONSECUTIVE_ZERO_OUTPUT_COUNT: i32 = 20;

/// Hard cap on decompressed output, applied even when Content-Length is missing
/// or lies.
pub const MAX_DECOMPRESSED_BODY_SIZE: i64 = 2 * 1024 * 1024 * 1024;

/// Encapsulates zstd streaming decompression for reading compressed cache entry
/// bodies.
///
/// Usage, as in the C++ `HttpCache::Transaction`:
///  - `init` once. It returns false if zstd is not available.
///  - before each disk read, if `has_leftover()` is false, call
///    `ensure_input_buffer` and read into `input_buffer()`.
///  - after the read, call `decompress` with the bytes read, or
///    `decompress_leftover` when `has_leftover()` is true. Advance the disk
///    offset by the bytes consumed.
///  - at end of file, check `frame_complete()`.
///
/// # Panics
///
/// `init` panics if it is called twice without a `reset` in between.
/// `ensure_input_buffer` panics if leftover bytes are still held.
/// `set_expected_content_length` panics on a negative length.
/// `decompress` panics if no input buffer exists, or `bytes_read` is zero.
/// `decompress_leftover` panics if no input buffer exists, or there are no
/// leftover bytes. These are the C++ `CHECK`s on the caller's sequence of calls.
#[derive(Default)]
pub struct CacheBodyDecompressor {
    dctx: Option<Box<dyn ZstdDCtx>>,
    input_buffer: Option<Rc<IOBufferWithSize>>,
    // Leftover tracking: unconsumed compressed bytes from the previous disk read.
    leftover_offset: usize,
    leftover_len: usize,
    consecutive_zero_output_count: i32,
    total_output_bytes: i64,
    expected_content_length: Option<i64>,
    frame_complete: bool,
}

impl CacheBodyDecompressor {
    /// The C++ default constructor. Call `init` before decompressing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initializes the zstd decompression context. Returns true on success, and
    /// false if the context cannot be created or its window limit cannot be set.
    ///
    /// # Panics
    ///
    /// Panics if a context already exists (the C++ `CHECK(!dctx_)`).
    pub fn init(&mut self, zstd: &dyn ZstdDecompressorFactory) -> bool {
        assert!(self.dctx.is_none(), "init called twice");
        // A context that could not be given the window limit is dropped, and
        // the decompressor is left unusable.
        self.dctx = zstd.create_with_window_log_max(ZSTD_WINDOW_LOG_MAX);
        self.dctx.is_some()
    }

    /// The buffer that callers read compressed data into. It is allocated by
    /// `ensure_input_buffer` and reused across calls.
    pub fn input_buffer(&self) -> Option<Rc<dyn IOBuffer>> {
        self.input_buffer
            .as_ref()
            .map(|buffer| Rc::clone(buffer) as Rc<dyn IOBuffer>)
    }

    /// Makes sure the input buffer holds at least `min_size` bytes, allocating or
    /// growing it as needed.
    ///
    /// Precondition: `has_leftover()` is false. Reallocating a buffer that still
    /// holds unconsumed bytes would silently drop them.
    ///
    /// # Panics
    ///
    /// Panics if `has_leftover()` is true.
    pub fn ensure_input_buffer(&mut self, min_size: usize) {
        // Reallocating would silently drop any leftover bytes still held in the
        // buffer. Callers must drain leftovers before requesting a new disk read.
        assert_eq!(self.leftover_len, 0, "leftover bytes would be dropped");
        let too_small = self
            .input_buffer
            .as_ref()
            .is_none_or(|buffer| buffer.span().len() < min_size);
        if too_small {
            self.input_buffer = Some(Rc::new(IOBufferWithSize::new(min_size)));
        }
    }

    /// True if there are unconsumed compressed bytes from a previous `decompress`
    /// or `decompress_leftover`. The caller then calls `decompress_leftover`
    /// without reading from disk.
    pub fn has_leftover(&self) -> bool {
        self.leftover_len > 0
    }

    /// The number of unconsumed compressed bytes in the input buffer.
    pub fn leftover_len(&self) -> usize {
        self.leftover_len
    }

    /// Decompresses the first `bytes_read` bytes of the input buffer into
    /// `output_buf`, which holds `output_buf.len()` bytes. Intended to be called
    /// after a fresh disk read filled the input buffer with `bytes_read` bytes.
    ///
    /// Returns:
    ///  - more than 0: the number of decompressed bytes written to `output_buf`.
    ///  - 0: zstd consumed input but produced no output, for example while it
    ///    parses a frame header. Read more compressed data and call again. The
    ///    limit on consecutive zero-output calls is enforced here.
    ///  - less than 0: `ERR_CACHE_READ_FAILURE`. This covers zstd errors, a call
    ///    where zstd consumed no input and produced no output, a run of zero
    ///    output calls past the limit, a body larger than
    ///    `MAX_DECOMPRESSED_BODY_SIZE`, and output past the expected content
    ///    length.
    ///
    /// `bytes_consumed_out` is set to the compressed input bytes that zstd
    /// consumed, so the caller can advance its disk read offset. The rest is
    /// kept as leftover bytes for the next `decompress_leftover`.
    ///
    /// # Panics
    ///
    /// Panics if there is no input buffer, `bytes_read` is zero, or `bytes_read`
    /// is past the end of the input buffer.
    pub fn decompress(
        &mut self,
        bytes_read: usize,
        output_buf: &mut [u8],
        bytes_consumed_out: &mut usize,
    ) -> i32 {
        assert!(self.input_buffer.is_some(), "no input buffer");
        assert!(bytes_read > 0, "bytes_read must be positive");
        let Some(buffer) = self.input_buffer.clone() else {
            return ERR_CACHE_READ_FAILURE;
        };
        let span = buffer.span();
        // The C++ `span().first(bytes_read)` CHECKs that the range is in bounds.
        assert!(
            bytes_read <= span.len(),
            "bytes_read is past the input buffer"
        );
        let input = span.get(..bytes_read).unwrap_or(&[]);
        self.do_decompress(input, 0, output_buf, bytes_consumed_out)
    }

    /// Decompresses the leftover bytes from a previous call into `output_buf`.
    /// Returns the same values as `decompress`. `bytes_consumed_out` is the
    /// number of leftover bytes consumed by this call.
    ///
    /// Precondition: `has_leftover()` is true.
    ///
    /// # Panics
    ///
    /// Panics if there is no input buffer, there are no leftover bytes, or the
    /// leftover bytes are past the end of the input buffer.
    pub fn decompress_leftover(
        &mut self,
        output_buf: &mut [u8],
        bytes_consumed_out: &mut usize,
    ) -> i32 {
        assert!(self.input_buffer.is_some(), "no input buffer");
        assert!(self.leftover_len > 0, "no leftover bytes");
        let Some(buffer) = self.input_buffer.clone() else {
            return ERR_CACHE_READ_FAILURE;
        };
        let offset = self.leftover_offset;
        let span = buffer.span();
        // The C++ `subspan` CHECKs that the leftover bytes are in bounds.
        assert!(
            offset
                .checked_add(self.leftover_len)
                .is_some_and(|end| end <= span.len()),
            "leftover bytes are past the input buffer"
        );
        let input = span.get(offset..offset + self.leftover_len).unwrap_or(&[]);
        self.do_decompress(input, offset, output_buf, bytes_consumed_out)
    }

    /// The number of consecutive `decompress` or `decompress_leftover` calls that
    /// produced no output bytes. The limit is enforced internally, so callers do
    /// not need to check this.
    pub fn consecutive_zero_output_count(&self) -> i32 {
        self.consecutive_zero_output_count
    }

    /// True if zstd signaled that the compressed frame has been fully decoded. At
    /// end of file, if the disk read returns 0 but the frame is not complete, the
    /// cache entry is truncated.
    pub fn frame_complete(&self) -> bool {
        self.frame_complete
    }

    /// Sets an upper bound on decompressed output. Call after `init` and before
    /// the first decompress. Output past it fails the call as soon as it is
    /// produced.
    ///
    /// # Panics
    ///
    /// Panics if `len` is negative. A negative bound would reject every byte.
    pub fn set_expected_content_length(&mut self, len: i64) {
        assert!(len >= 0, "content length must not be negative");
        self.expected_content_length = Some(len);
    }

    /// Total decompressed output bytes produced across all calls.
    pub fn total_output_bytes(&self) -> i64 {
        self.total_output_bytes
    }

    /// Resets all state, including the zstd context. Safe to call even if `init`
    /// was never called.
    pub fn reset(&mut self) {
        self.dctx = None;
        self.input_buffer = None;
        self.leftover_offset = 0;
        self.leftover_len = 0;
        self.consecutive_zero_output_count = 0;
        self.total_output_bytes = 0;
        self.expected_content_length = None;
        self.frame_complete = false;
    }

    /// The core decompression logic, shared by `decompress` and
    /// `decompress_leftover`. `input_offset` is the offset in the input buffer
    /// where `input` starts, used to compute the leftover offset.
    fn do_decompress(
        &mut self,
        input: &[u8],
        input_offset: usize,
        output_buf: &mut [u8],
        bytes_consumed_out: &mut usize,
    ) -> i32 {
        // Without a context there is no zstd, and the call fails as in a build
        // without zstd.
        let Some(dctx) = self.dctx.as_mut() else {
            *bytes_consumed_out = 0;
            return ERR_CACHE_READ_FAILURE;
        };
        let Some(progress) = dctx.decompress_stream(input, output_buf) else {
            *bytes_consumed_out = 0;
            return ERR_CACHE_READ_FAILURE;
        };

        let consumed = progress.input_consumed;
        *bytes_consumed_out = consumed;
        let remaining = input.len().saturating_sub(consumed);
        if remaining > 0 {
            self.leftover_offset = input_offset.saturating_add(consumed);
            self.leftover_len = remaining;
        } else {
            self.leftover_offset = 0;
            self.leftover_len = 0;
        }

        let decompressed_bytes = progress.output_produced;
        // Track whether the frame has been fully decoded. A return value of 0 from
        // ZSTD_decompressStream means the frame is complete. Any other value means
        // more input is expected.
        self.frame_complete = progress.frame_complete;

        if decompressed_bytes == 0 {
            // No output produced. This is legal only if zstd consumed input (for
            // example, while parsing frame headers). Otherwise the same bytes would
            // be fed back forever.
            if consumed == 0 {
                return ERR_CACHE_READ_FAILURE;
            }
            // Frame headers and skippable blocks can legitimately produce no output
            // for a call or two, but a sustained run indicates a malformed stream
            // or an infinite loop.
            self.consecutive_zero_output_count =
                self.consecutive_zero_output_count.saturating_add(1);
            if self.consecutive_zero_output_count > MAX_CONSECUTIVE_ZERO_OUTPUT_COUNT {
                return ERR_CACHE_READ_FAILURE;
            }
            return 0;
        }

        // Reset on successful output production.
        self.consecutive_zero_output_count = 0;
        self.total_output_bytes = self
            .total_output_bytes
            .saturating_add(i64::try_from(decompressed_bytes).unwrap_or(i64::MAX));

        // Absolute size cap. It catches zstd-bomb entries with no or lying
        // Content-Length before unbounded output reaches the consumer.
        if self.total_output_bytes > MAX_DECOMPRESSED_BODY_SIZE {
            return ERR_CACHE_READ_FAILURE;
        }

        // Streaming over-decompression guard. If the caller set an expected content
        // length and output has passed it, the compressed data is corrupt or
        // tampered with. Fail now, not at end of file.
        if let Some(expected) = self.expected_content_length {
            if self.total_output_bytes > expected {
                return ERR_CACHE_READ_FAILURE;
            }
        }

        // The C++ `checked_cast<int>` CHECKs this. Here an overflow is an error.
        i32::try_from(decompressed_bytes).unwrap_or(ERR_CACHE_READ_FAILURE)
    }
}

impl Drop for CacheBodyDecompressor {
    /// The C++ destructor calls `Reset()`. Dropping the fields does the same.
    fn drop(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zstd context that consumes all of its input and writes no output.
    struct ConsumeNothingDCtx;

    impl ZstdDCtx for ConsumeNothingDCtx {
        fn decompress_stream(&mut self, input: &[u8], _output: &mut [u8]) -> Option<ZstdProgress> {
            Some(ZstdProgress {
                input_consumed: input.len(),
                output_produced: 0,
                frame_complete: false,
            })
        }
    }

    struct FakeFactory;

    impl ZstdDecompressorFactory for FakeFactory {
        fn create_with_window_log_max(&self, _window_log_max: u32) -> Option<Box<dyn ZstdDCtx>> {
            Some(Box::new(ConsumeNothingDCtx))
        }
    }

    #[test]
    fn decompress_within_input_buffer_reports_consumed_bytes() {
        let mut decompressor = CacheBodyDecompressor::new();
        assert!(decompressor.init(&FakeFactory));
        decompressor.ensure_input_buffer(8);
        let mut consumed = 0;
        let mut out = [0u8; 4];
        // One zero-output call is allowed, and all 8 bytes are consumed.
        assert_eq!(decompressor.decompress(8, &mut out, &mut consumed), 0);
        assert_eq!(consumed, 8);
        assert!(!decompressor.has_leftover());
    }

    #[test]
    #[should_panic(expected = "past the input buffer")]
    fn decompress_past_input_buffer_panics() {
        let mut decompressor = CacheBodyDecompressor::new();
        assert!(decompressor.init(&FakeFactory));
        decompressor.ensure_input_buffer(8);
        let mut consumed = 0;
        let mut out = [0u8; 4];
        // The C++ `span().first()` CHECKs that 9 bytes fit in an 8 byte buffer.
        decompressor.decompress(9, &mut out, &mut consumed);
    }
}
