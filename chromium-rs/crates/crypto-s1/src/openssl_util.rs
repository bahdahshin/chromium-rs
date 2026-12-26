// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the BoringSSL error queue and for output buffers.

use crate::primitives::Primitives;

/// A buffer for a library call that writes at least `MIN_SIZE` bytes.
///
/// The call writes into a `MIN_SIZE` array. When the output is shorter, the
/// first bytes of that array are copied to the output, so the caller gets only
/// what fits.
pub struct ScopedOpenSSLSafeSizeBuffer<'a, const MIN_SIZE: usize> {
    output: &'a mut [u8],
    min_sized_buffer: [u8; MIN_SIZE],
}

impl<'a, const MIN_SIZE: usize> ScopedOpenSSLSafeSizeBuffer<'a, MIN_SIZE> {
    pub fn new(output: &'a mut [u8]) -> Self {
        Self {
            output,
            min_sized_buffer: [0; MIN_SIZE],
        }
    }

    /// The buffer that the library call writes into.
    pub fn safe_buffer(&mut self) -> &mut [u8] {
        if self.output.len() < MIN_SIZE {
            &mut self.min_sized_buffer
        } else {
            self.output
        }
    }
}

impl<const MIN_SIZE: usize> Drop for ScopedOpenSSLSafeSizeBuffer<'_, MIN_SIZE> {
    fn drop(&mut self) {
        if self.output.len() < MIN_SIZE {
            for (out, value) in self.output.iter_mut().zip(self.min_sized_buffer.iter()) {
                *out = *value;
            }
        }
    }
}

/// `crypto::ClearOpenSSLERRStack`. The location is only for logging, which is
/// left out.
pub fn clear_openssl_err_stack(primitives: &dyn Primitives) {
    primitives.clear_errors();
}

/// The callback that `ERR_print_errors_cb` calls for each entry of the error
/// queue. It logs the entry at `DVLOG(1)` in C++, which is left out here, and
/// returns 1 so that the queue is read to the end.
#[must_use]
pub fn openssl_error_callback(_text: &[u8]) -> i32 {
    1
}

/// `crypto::OpenSSLErrStackTracer`: clears the error queue when it ends.
pub struct OpenSSLErrStackTracer<'a> {
    primitives: &'a dyn Primitives,
}

impl<'a> OpenSSLErrStackTracer<'a> {
    pub fn new(primitives: &'a dyn Primitives) -> Self {
        Self { primitives }
    }
}

impl Drop for OpenSSLErrStackTracer<'_> {
    fn drop(&mut self) {
        clear_openssl_err_stack(self.primitives);
    }
}

/// A byte buffer from BoringSSL, such as `CBB` or `CRYPTO_BUFFER`.
pub trait BoringBuffer {
    fn bytes(&self) -> &[u8];
}

/// `crypto::CbbAsSpan`.
#[must_use]
pub fn cbb_as_span(cbb: &dyn BoringBuffer) -> &[u8] {
    cbb.bytes()
}

/// `crypto::CryptoBufferAsSpan`.
#[must_use]
pub fn crypto_buffer_as_span(buffer: &dyn BoringBuffer) -> &[u8] {
    buffer.bytes()
}
