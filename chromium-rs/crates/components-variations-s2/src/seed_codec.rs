// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The compression calls of the seed code: zstd for seed files, and gzip for
//! seeds in Local State and for `compression::GzipCompress()` in general.
//!
//! zstd and zlib are third-party libraries that are not ported, so the caller
//! supplies them through [`SeedCodec`]. The seed code keeps all of its own
//! logic around the calls: the size limits, the order of the checks, and the
//! error each failure gives.

/// The compression calls that `seed_reader_writer.cc` makes.
pub trait SeedCodec {
    /// `ZSTD_compress()` at `ZSTD_compress` level 2. `None` on failure.
    fn zstd_compress(&self, data: &[u8]) -> Option<Vec<u8>>;

    /// `ZSTD_getFrameContentSize()`. `None` when it is an error or unknown.
    fn zstd_frame_content_size(&self, data: &[u8]) -> Option<u64>;

    /// `ZSTD_findFrameCompressedSize()`. `None` when it is an error.
    fn zstd_find_frame_compressed_size(&self, data: &[u8]) -> Option<usize>;

    /// `ZSTD_decompress()` into a buffer of `uncompressed_size` bytes. Returns
    /// the decompressed bytes, which are at most `uncompressed_size` long. `None`
    /// on failure.
    fn zstd_decompress(&self, compressed: &[u8], uncompressed_size: usize) -> Option<Vec<u8>>;

    /// `compression::GzipCompress()`. `None` on failure.
    fn gzip_compress(&self, data: &[u8]) -> Option<Vec<u8>>;

    /// `compression::GetUncompressedSize()`: the size that the gzip trailer
    /// gives, or 0 when there is none.
    fn gzip_uncompressed_size(&self, data: &[u8]) -> usize;

    /// `compression::GzipUncompress()`. `None` when the data is not valid gzip.
    fn gzip_uncompress(&self, data: &[u8]) -> Option<Vec<u8>>;
}
