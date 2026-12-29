// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/cache_body_compressor_unittest.cc`, except
//! `CompressibleInputShrinks`, which is named in lib.rs.
//!
//! The round trips use [`TestZstdFactory`], which writes real zstd frames of
//! raw blocks, and [`decompress_zstd_frame`] to read them back.

use std::rc::Rc;

use super::test_support::{decompress_zstd_frame, TestZstdFactory};
use super::CacheBodyCompressor;

/// A new compressor with the test zstd context.
fn new_compressor() -> CacheBodyCompressor {
    CacheBodyCompressor::new(Rc::new(TestZstdFactory))
}

/// A deterministic, compressible plaintext of `size` bytes: the pattern
/// repeated and cut to the size.
fn make_compressible_plaintext(size: usize) -> Vec<u8> {
    const PATTERN: &[u8] = b"The quick brown fox jumps over the lazy dog. ";
    PATTERN.iter().cycle().take(size).copied().collect()
}

/// `AppendToVec`: appends the first `length` bytes of the output buffer.
fn append_output(sink: &mut Vec<u8>, compressor: &CacheBodyCompressor, length: usize) {
    sink.extend_from_slice(&compressor.output_buffer()[..length]);
}

/// The result of `Compress` or `Finalize` as a length.
fn as_length(result: i32) -> usize {
    usize::try_from(result).expect("a non-negative result")
}

#[test]
fn init_succeeds() {
    let mut compressor = new_compressor();
    assert!(compressor.init());
    assert_eq!(0, compressor.output_length());
    assert_eq!(0, compressor.total_input_bytes());
}

/// A payload in one call with `is_last_chunk` gives a complete frame that
/// reads back to the original bytes.
#[test]
fn compress_single_shot_round_trip() {
    let mut compressor = new_compressor();
    assert!(compressor.init());

    let plaintext = make_compressible_plaintext(2048);
    let out = compressor.compress(&plaintext, true);
    assert!(out > 0);
    assert_eq!(out, i32::try_from(compressor.output_length()).unwrap_or(-1));
    assert_eq!(2048, compressor.total_input_bytes());

    let mut compressed = Vec::new();
    append_output(&mut compressed, &compressor, as_length(out));
    assert_eq!(Ok(plaintext), decompress_zstd_frame(&compressed));
}

/// The payload is split over several calls, with `is_last_chunk` on the last
/// one. The concatenated output reads back to the payload.
#[test]
fn compress_streaming_round_trip() {
    let mut compressor = new_compressor();
    assert!(compressor.init());

    let plaintext = make_compressible_plaintext(8192);
    const CHUNK: usize = 1500;

    let mut compressed = Vec::new();
    let mut remaining = &plaintext[..];
    while !remaining.is_empty() {
        let (chunk, rest) = remaining.split_at(remaining.len().min(CHUNK));
        remaining = rest;
        let out = compressor.compress(chunk, remaining.is_empty());
        assert!(out >= 0, "unexpected error mid-stream: {out}");
        if out > 0 {
            append_output(&mut compressed, &compressor, as_length(out));
        }
    }

    assert_eq!(8192, compressor.total_input_bytes());
    assert_eq!(Ok(plaintext), decompress_zstd_frame(&compressed));
}

/// Every `Compress` call uses `is_last_chunk` false, then `Finalize` flushes
/// the buffered data and the frame epilogue. It is called again while it
/// returns more than 0.
#[test]
fn compress_finalize_round_trip() {
    let mut compressor = new_compressor();
    assert!(compressor.init());

    let plaintext = make_compressible_plaintext(8192);
    const CHUNK: usize = 1500;

    let mut compressed = Vec::new();
    let mut remaining = &plaintext[..];
    while !remaining.is_empty() {
        let (chunk, rest) = remaining.split_at(remaining.len().min(CHUNK));
        remaining = rest;
        let out = compressor.compress(chunk, false);
        assert!(out >= 0, "unexpected error mid-stream: {out}");
        if out > 0 {
            append_output(&mut compressed, &compressor, as_length(out));
        }
    }

    loop {
        let fin_remaining = compressor.finalize();
        assert!(fin_remaining >= 0);
        if compressor.output_length() > 0 {
            let length = compressor.output_length();
            append_output(&mut compressed, &compressor, length);
        }
        if fin_remaining == 0 {
            break;
        }
    }

    assert_eq!(8192, compressor.total_input_bytes());
    assert_eq!(Ok(plaintext), decompress_zstd_frame(&compressed));
}

/// `Reset()` clears the per-stream state, and the same instance can be
/// initialized and used again.
#[test]
fn reset_allows_reuse() {
    let mut compressor = new_compressor();
    assert!(compressor.init());

    let first = make_compressible_plaintext(1024);
    let out1 = compressor.compress(&first, true);
    assert!(out1 > 0);
    assert_eq!(1024, compressor.total_input_bytes());

    compressor.reset();
    assert_eq!(0, compressor.output_length());
    assert_eq!(0, compressor.total_input_bytes());

    assert!(compressor.init());
    let second = make_compressible_plaintext(2048);
    let out2 = compressor.compress(&second, true);
    assert!(out2 > 0);
    assert_eq!(2048, compressor.total_input_bytes());

    let mut compressed = Vec::new();
    append_output(&mut compressed, &compressor, as_length(out2));
    assert_eq!(Ok(second), decompress_zstd_frame(&compressed));
}

/// `total_input_bytes()` accumulates over the calls of a streaming session.
#[test]
fn total_input_bytes_accumulates() {
    let mut compressor = new_compressor();
    assert!(compressor.init());

    let a = vec![b'a'; 1000];
    let b = vec![b'b'; 2000];
    let c = vec![b'c'; 500];

    assert!(compressor.compress(&a, false) >= 0);
    assert!(compressor.compress(&b, false) >= 0);
    assert!(compressor.compress(&c, true) >= 0);

    assert_eq!(3500, compressor.total_input_bytes());
}

/// An empty payload with `is_last_chunk` still gives a valid frame, which
/// reads back as empty.
#[test]
fn compress_empty_input_produces_valid_frame() {
    let mut compressor = new_compressor();
    assert!(compressor.init());

    let out = compressor.compress(&[], true);
    assert!(out > 0, "even an empty input must emit a frame epilogue");
    assert_eq!(0, compressor.total_input_bytes());

    let mut compressed = Vec::new();
    append_output(&mut compressed, &compressor, as_length(out));
    assert_eq!(Ok(Vec::new()), decompress_zstd_frame(&compressed));
}

/// Streaming 200 KiB of data that does not compress, in 10 KiB chunks, must
/// not fail when zstd flushes a full 128 KiB block. The output then needs a
/// buffer that grows in the retry loop.
#[test]
fn uncompressible_streaming_large_payload() {
    let mut compressor = new_compressor();
    assert!(compressor.init());

    // Deterministic pseudo-random data.
    let mut plaintext = vec![0u8; 200 * 1024];
    let mut seed: u32 = 42;
    for byte in plaintext.iter_mut() {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        *byte = u8::try_from((seed / 65536) % 256).unwrap_or(0);
    }

    const CHUNK: usize = 10 * 1024;
    let mut compressed = Vec::new();
    let mut remaining = &plaintext[..];
    while !remaining.is_empty() {
        let (chunk, rest) = remaining.split_at(remaining.len().min(CHUNK));
        remaining = rest;
        let out = compressor.compress(chunk, remaining.is_empty());
        assert!(out >= 0, "failed to compress a chunk: {out}");
        if out > 0 {
            append_output(&mut compressed, &compressor, as_length(out));
        }
    }

    let decompressed = decompress_zstd_frame(&compressed).expect("the frame reads back");
    assert_eq!(plaintext.len(), decompressed.len());
    assert_eq!(plaintext, decompressed);
}
