// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/cache_body_compressor.h` and `net/http/cache_body_compressor.cc`.
//!
//! The zstd streaming API is the [`ZstdCompressionContext`] trait. This crate
//! has no zstd library, so the caller supplies a [`ZstdCompressionContextFactory`].
//! The factory also gives `ZSTD_compressBound`, so no zstd constant is written
//! here.
//!
//! The output buffer of C++ is an `IOBuffer`. Here it is a `Vec<u8>` owned by
//! the compressor, and [`CacheBodyCompressor::output_buffer`] returns its bytes.

use std::rc::Rc;

use net_base_s2::net_error_list::ERR_CACHE_COMPRESSION_FAILURE;

/// `ZSTD_EndDirective`: `ZSTD_e_continue` or `ZSTD_e_end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZstdEndDirective {
    /// `ZSTD_e_continue`.
    Continue,
    /// `ZSTD_e_end`: ends the frame.
    End,
}

/// A zstd error: `ZSTD_isError` is true for the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZstdError;

/// The streaming part of `ZSTD_CCtx`.
pub trait ZstdCompressionContext {
    /// `ZSTD_CCtx_setParameter(cctx, ZSTD_c_compressionLevel, level)`. Returns
    /// false if zstd reports an error.
    fn set_compression_level(&mut self, level: i32) -> bool;

    /// `ZSTD_compressStream2`: reads from `input` at `input_pos` and writes to
    /// `output` at `output_pos`, and moves both positions. Returns the number
    /// of bytes zstd still has to flush, or `Err(ZstdError)` when zstd reports
    /// an error.
    fn compress_stream2(
        &mut self,
        output: &mut [u8],
        output_pos: &mut usize,
        input: &[u8],
        input_pos: &mut usize,
        end_directive: ZstdEndDirective,
    ) -> Result<usize, ZstdError>;

    /// `ZSTD_CCtx_reset(cctx, ZSTD_reset_session_only)`.
    fn reset_session_only(&mut self);
}

/// Creates compression contexts, and gives `ZSTD_compressBound`.
pub trait ZstdCompressionContextFactory {
    /// `ZSTD_createCCtx()`. `None` if creation fails.
    fn create(&self) -> Option<Box<dyn ZstdCompressionContext>>;

    /// `ZSTD_compressBound(src_size)`: the output size that is enough for a
    /// single-shot compression of `src_size` bytes.
    fn compress_bound(&self, src_size: usize) -> usize;
}

/// `kDefaultCompressInputSize`: 32 KB, the default read buffer size of
/// `HttpCache::Transaction`.
pub const DEFAULT_COMPRESS_INPUT_SIZE: usize = 32 * 1024;

/// The zstd compression level of `Init()`.
pub const COMPRESSION_LEVEL: i32 = 1;

/// `CacheBodyCompressor`: zstd streaming compression for writing cache entry
/// bodies. It owns the compression state and the output buffer.
pub struct CacheBodyCompressor {
    factory: Rc<dyn ZstdCompressionContextFactory>,
    cctx: Option<Box<dyn ZstdCompressionContext>>,
    output_buffer: Option<Vec<u8>>,
    output_length: usize,
    total_input_bytes: i64,
    max_uncompressed_size_for_testing: Option<i64>,
}

impl CacheBodyCompressor {
    /// `CacheBodyCompressor()`.
    pub fn new(factory: Rc<dyn ZstdCompressionContextFactory>) -> Self {
        Self {
            factory,
            cctx: None,
            output_buffer: None,
            output_length: 0,
            total_input_bytes: 0,
            max_uncompressed_size_for_testing: None,
        }
    }

    /// `Init()`: creates the context with level 1, and the output buffer.
    /// Returns false if the context cannot be created or the level cannot be
    /// set. Keeps an existing context.
    pub fn init(&mut self) -> bool {
        if self.cctx.is_none() {
            let Some(mut cctx) = self.factory.create() else {
                return false;
            };
            // Level 1 minimizes CPU overhead on the network IO path.
            if !cctx.set_compression_level(COMPRESSION_LEVEL) {
                return false;
            }
            self.cctx = Some(cctx);
        }
        // Pre-allocate the output buffer. It is the bound for a single-shot
        // compression of one default input; the loop in `compress` grows it.
        let size = self.factory.compress_bound(DEFAULT_COMPRESS_INPUT_SIZE);
        self.output_buffer = Some(vec![0u8; size]);
        self.output_length = 0;
        self.total_input_bytes = 0;
        true
    }

    /// `Compress(input, is_last_chunk)`. Compresses `input` into the output
    /// buffer. With `is_last_chunk` the frame is also ended.
    ///
    /// Returns the number of compressed bytes in the output buffer when it is
    /// above 0, 0 when zstd buffered the input, or `ERR_CACHE_COMPRESSION_FAILURE`.
    ///
    /// # Panics
    ///
    /// Panics if [`CacheBodyCompressor::init`] did not succeed (`CHECK(cctx_)`).
    pub fn compress(&mut self, input: &[u8], is_last_chunk: bool) -> i32 {
        assert!(
            self.cctx.is_some(),
            "CHECK(cctx_) failed: Init() was not called"
        );
        if let Some(limit) = self.max_uncompressed_size_for_testing {
            let input_len = i64::try_from(input.len()).unwrap_or(i64::MAX);
            if self.total_input_bytes.saturating_add(input_len) > limit {
                self.output_length = 0;
                return ERR_CACHE_COMPRESSION_FAILURE;
            }
        }
        let mode = if is_last_chunk {
            ZstdEndDirective::End
        } else {
            ZstdEndDirective::Continue
        };
        let mut input_pos = 0usize;
        let mut output_pos = 0usize;
        let mut output = self.output_buffer.take().unwrap_or_default();
        let result = loop {
            let Some(cctx) = self.cctx.as_mut() else {
                break Err(ERR_CACHE_COMPRESSION_FAILURE);
            };
            let remaining = match cctx.compress_stream2(
                &mut output,
                &mut output_pos,
                input,
                &mut input_pos,
                mode,
            ) {
                Ok(remaining) => remaining,
                Err(ZstdError) => break Err(ERR_CACHE_COMPRESSION_FAILURE),
            };
            let input_done = input_pos == input.len();
            let frame_done = !is_last_chunk || remaining == 0;
            if input_done && frame_done {
                break Ok(());
            }
            // The output buffer was too small: grow it and retry.
            output = self.grow_output_buffer(output, remaining, output_pos);
        };
        self.output_buffer = Some(output);
        match result {
            Err(error) => {
                self.output_length = 0;
                error
            }
            Ok(()) => {
                self.total_input_bytes += i64::try_from(input.len()).unwrap_or(i64::MAX);
                self.output_length = output_pos;
                to_i32(output_pos)
            }
        }
    }

    /// `Finalize()`: ends the zstd frame. Call again while the result is above
    /// 0, after writing the output buffer. Returns the number of bytes that zstd
    /// still has to flush (0 when done), or `ERR_CACHE_COMPRESSION_FAILURE`.
    ///
    /// # Panics
    ///
    /// Panics if [`CacheBodyCompressor::init`] did not succeed (`CHECK`).
    pub fn finalize(&mut self) -> i32 {
        assert!(
            self.cctx.is_some(),
            "CHECK(cctx_) failed: Init() was not called"
        );
        assert!(self.output_buffer.is_some(), "CHECK(output_buffer_) failed");
        let mut output = self.output_buffer.take().unwrap_or_default();
        let mut output_pos = 0usize;
        let mut input_pos = 0usize;
        let remaining = match self.cctx.as_mut() {
            Some(cctx) => cctx.compress_stream2(
                &mut output,
                &mut output_pos,
                &[],
                &mut input_pos,
                ZstdEndDirective::End,
            ),
            None => Err(ZstdError),
        };
        self.output_buffer = Some(output);
        match remaining {
            Err(ZstdError) => {
                self.output_length = 0;
                ERR_CACHE_COMPRESSION_FAILURE
            }
            Ok(remaining) => {
                self.output_length = output_pos;
                // A remaining count above 0 means the caller must write the
                // output buffer and call Finalize() again.
                to_i32(remaining)
            }
        }
    }

    /// `output_buffer()`: the whole output buffer. The first
    /// [`CacheBodyCompressor::output_length`] bytes are the output of the most
    /// recent `compress` or `finalize` call. Empty before `init` or after
    /// `reset`. The data is valid until the next call to `compress`, `finalize`
    /// or `reset`.
    pub fn output_buffer(&self) -> &[u8] {
        self.output_buffer.as_deref().unwrap_or(&[])
    }

    /// `output_length()`: the number of compressed bytes from the most recent
    /// `compress` or `finalize` call.
    pub fn output_length(&self) -> usize {
        self.output_length
    }

    /// `total_input_bytes()`: the uncompressed input bytes of all `compress`
    /// calls since the last `init` or `reset`.
    pub fn total_input_bytes(&self) -> i64 {
        self.total_input_bytes
    }

    /// `Reset()`: resets the per-stream state. The context is reset, not freed.
    /// Safe to call before `init`.
    pub fn reset(&mut self) {
        if let Some(cctx) = self.cctx.as_mut() {
            cctx.reset_session_only();
        }
        self.output_buffer = None;
        self.output_length = 0;
        self.total_input_bytes = 0;
    }

    /// `set_max_uncompressed_size_for_testing`: `compress` fails once the total
    /// input would exceed `max_size`.
    pub fn set_max_uncompressed_size_for_testing(&mut self, max_size: i64) {
        self.max_uncompressed_size_for_testing = Some(max_size);
    }

    /// `GrowOutputBufferSizeByAtLeast(needed, bytes_already_written)`. The new
    /// buffer is at least `old_size / 16` larger, and at least `needed`. The
    /// first `bytes_already_written` bytes are kept.
    ///
    /// # Panics
    ///
    /// Panics if the old buffer is smaller than 16 bytes (`CHECK_GE`).
    fn grow_output_buffer(
        &self,
        old: Vec<u8>,
        needed: usize,
        bytes_already_written: usize,
    ) -> Vec<u8> {
        let old_size = old.len();
        assert!(old_size >= 16, "CHECK_GE(old_size, 16u) failed");
        let min_growth = needed.max(old_size / 16);
        let new_size = old_size + min_growth.max(1);
        let mut new_buffer = vec![0u8; new_size];
        let keep = bytes_already_written.min(old_size);
        new_buffer[..keep].copy_from_slice(&old[..keep]);
        new_buffer
    }
}

impl Drop for CacheBodyCompressor {
    /// The C++ destructor calls `Reset()`.
    fn drop(&mut self) {
        self.reset();
    }
}

/// `base::checked_cast<int>`.
///
/// # Panics
///
/// Panics if `value` does not fit in an `i32`.
fn to_i32(value: usize) -> i32 {
    match i32::try_from(value) {
        Ok(value) => value,
        Err(_) => panic!("checked_cast<int> failed"),
    }
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;
