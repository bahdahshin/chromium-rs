// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/data_decoder/gzipper.h` and `.cc`.
//!
//! The compression itself is zlib, which no crate has. It is taken as the
//! [`ZlibBackend`] trait; the logic around it is ported here.

use chromium_mojom::services::data_decoder::public::mojom::gzipper::Gzipper as GzipperMojom;

/// The zlib calls that [`Gzipper`] makes. zlib is not ported; the caller
/// supplies an implementation.
///
/// Lengths read from the data (the gzip trailer, or the caller's size limit)
/// must not decide how much memory the implementation allocates up front. An
/// implementation should grow its output as it decompresses.
pub trait ZlibBackend {
    /// `zlib_internal::CompressHelper` with `ZRAW` (raw deflate, no header) and
    /// `Z_DEFAULT_COMPRESSION`. `None` if zlib fails.
    fn compress_raw(&self, data: &[u8]) -> Option<Vec<u8>>;

    /// `zlib_internal::UncompressHelper` with `ZRAW`. `None` if zlib fails,
    /// including when the output would be longer than `max_size`.
    fn uncompress_raw(&self, data: &[u8], max_size: usize) -> Option<Vec<u8>>;

    /// `compression::GzipCompress`. `None` if it fails.
    fn gzip_compress(&self, data: &[u8]) -> Option<Vec<u8>>;

    /// `compression::GetUncompressedSize`: the size that the gzip trailer of
    /// `data` declares. The value comes from the input, so it may be wrong.
    fn gzip_uncompressed_size(&self, data: &[u8]) -> usize;

    /// `compression::GzipUncompress` into an output of `expected_size` bytes.
    /// `None` if it fails or the output does not have exactly that size.
    fn gzip_uncompress(&self, data: &[u8], expected_size: usize) -> Option<Vec<u8>>;
}

/// `StringToBuffer`: copies a string's bytes into a buffer.
fn string_to_buffer(string: &[u8]) -> Vec<u8> {
    string.to_vec()
}

/// `data_decoder::Gzipper`: deflates, inflates, compresses and uncompresses
/// buffers on behalf of a client.
pub struct Gzipper<Z: ZlibBackend> {
    zlib: Z,
}

impl<Z: ZlibBackend> Gzipper<Z> {
    /// `Gzipper::Gzipper()`. The backend replaces the zlib library calls.
    pub fn new(zlib: Z) -> Self {
        Self { zlib }
    }
}

impl<Z: ZlibBackend> GzipperMojom for Gzipper<Z> {
    fn deflate(&self, data: Vec<u8>, callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        callback(self.zlib.compress_raw(&data));
    }

    fn inflate(
        &self,
        data: Vec<u8>,
        max_uncompressed_size: u64,
        callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
    ) {
        // A size that does not fit in `usize` cannot be allocated, so it is
        // refused, as zlib refuses an output buffer it cannot hold.
        let Ok(max_size) = usize::try_from(max_uncompressed_size) else {
            callback(None);
            return;
        };
        callback(self.zlib.uncompress_raw(&data, max_size));
    }

    fn compress(&self, data: Vec<u8>, callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        // BigBuffer cannot be resized, so the output is first built as bytes
        // and then copied into the buffer.
        match self.zlib.gzip_compress(&data) {
            None => callback(None),
            Some(output) => callback(Some(string_to_buffer(&output))),
        }
    }

    fn uncompress(&self, compressed_data: Vec<u8>, callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        let size = self.zlib.gzip_uncompressed_size(&compressed_data);
        callback(self.zlib.gzip_uncompress(&compressed_data, size));
    }
}
