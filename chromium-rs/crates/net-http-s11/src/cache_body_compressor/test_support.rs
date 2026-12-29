// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers for the cache body compressor: a zstd streaming context that
//! writes real zstd frames with raw blocks, and a decoder for such frames.
//!
//! The context does not compress. It buffers the input, writes a block of up to
//! 128 KiB when it has that much, and keeps the output that does not fit in the
//! caller's buffer for the next call, as zstd does. The tests therefore check
//! the compressor's buffering, growth and framing, not zstd's ratio.

use std::collections::VecDeque;

use super::{ZstdCompressionContext, ZstdCompressionContextFactory, ZstdEndDirective, ZstdError};

/// `ZSTD_MAGICNUMBER`, `0xFD2FB528`, little endian.
const MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];

/// The window descriptor of a level 1 frame: `windowLog` 19 (512 KiB), written
/// as `(windowLog - 10) << 3`.
const WINDOW_DESCRIPTOR: u8 = (19 - 10) << 3;

/// `ZSTD_BLOCKSIZE_MAX`: 128 KiB.
const BLOCK_SIZE_MAX: usize = 128 * 1024;

/// A streaming zstd context that writes raw blocks.
#[derive(Default)]
pub struct TestZstdCctx {
    /// Input that is not in a block yet.
    pending: Vec<u8>,
    /// Encoded bytes that are not in the caller's buffer yet.
    queue: VecDeque<u8>,
    /// Whether the frame header has been queued.
    frame_started: bool,
    /// Whether the last block of the frame has been queued.
    frame_ended: bool,
}

impl TestZstdCctx {
    /// Queues a raw block of the first `size` pending bytes. The block is the
    /// last one of the frame if `last`. The frame header is queued first.
    fn emit_block(&mut self, size: usize, last: bool) {
        if !self.frame_started {
            self.queue.extend(MAGIC);
            // The frame descriptor: no content size, no checksum, no dictionary.
            self.queue.push_back(0x00);
            self.queue.push_back(WINDOW_DESCRIPTOR);
            self.frame_started = true;
        }
        let payload: Vec<u8> = self.pending.drain(..size).collect();
        let size_bits = u32::try_from(size).unwrap_or(u32::MAX) << 3;
        // Block type 0 is raw. The last-block flag is the lowest bit.
        let header = size_bits | u32::from(last);
        self.queue.extend(header.to_le_bytes().into_iter().take(3));
        self.queue.extend(payload);
    }
}

impl ZstdCompressionContext for TestZstdCctx {
    fn set_compression_level(&mut self, level: i32) -> bool {
        (1..=22).contains(&level)
    }

    fn compress_stream2(
        &mut self,
        output: &mut [u8],
        output_pos: &mut usize,
        input: &[u8],
        input_pos: &mut usize,
        end_directive: ZstdEndDirective,
    ) -> Result<usize, ZstdError> {
        // After the last block of a frame, new input starts a new frame. The
        // output of the last one must go out first.
        if self.frame_ended && self.queue.is_empty() && !input.is_empty() {
            self.frame_ended = false;
            self.frame_started = false;
        }
        let rest = input.get(*input_pos..).ok_or(ZstdError)?;
        self.pending.extend_from_slice(rest);
        *input_pos = input.len();

        while self.pending.len() >= BLOCK_SIZE_MAX {
            self.emit_block(BLOCK_SIZE_MAX, false);
        }
        if end_directive == ZstdEndDirective::End && !self.frame_ended {
            let size = self.pending.len();
            self.emit_block(size, true);
            self.frame_ended = true;
        }

        let room = output.len().saturating_sub(*output_pos);
        let count = room.min(self.queue.len());
        let destination = output
            .get_mut(*output_pos..*output_pos + count)
            .ok_or(ZstdError)?;
        for (slot, byte) in destination.iter_mut().zip(self.queue.drain(..count)) {
            *slot = byte;
        }
        *output_pos += count;
        Ok(self.queue.len())
    }

    fn reset_session_only(&mut self) {
        *self = Self::default();
    }
}

/// The factory of [`TestZstdCctx`] contexts, with `ZSTD_compressBound` from
/// `zstd.h`.
pub struct TestZstdFactory;

impl ZstdCompressionContextFactory for TestZstdFactory {
    fn create(&self) -> Option<Box<dyn ZstdCompressionContext>> {
        Some(Box::new(TestZstdCctx::default()))
    }

    fn compress_bound(&self, src_size: usize) -> usize {
        let margin = if src_size < BLOCK_SIZE_MAX {
            (BLOCK_SIZE_MAX - src_size) >> 11
        } else {
            0
        };
        src_size + (src_size >> 8) + margin
    }
}

/// Decodes a frame of raw blocks, as written by [`TestZstdCctx`]. Frames with
/// other header fields, or with compressed or RLE blocks, are errors, since
/// this decoder does not read them.
pub fn decompress_zstd_frame(data: &[u8]) -> Result<Vec<u8>, &'static str> {
    if data.get(..4) != Some(&MAGIC[..]) {
        return Err("the magic number is wrong");
    }
    if data.get(4) != Some(&0x00) {
        return Err("the frame header is not one that this decoder reads");
    }
    let mut pos = 6;
    if data.len() < pos {
        return Err("the frame header is truncated");
    }
    let mut output = Vec::new();
    loop {
        let header_bytes = data
            .get(pos..pos + 3)
            .ok_or("a block header is truncated")?;
        let header = u32::from(header_bytes[0])
            | (u32::from(header_bytes[1]) << 8)
            | (u32::from(header_bytes[2]) << 16);
        pos += 3;
        let last = header & 1 == 1;
        let block_type = (header >> 1) & 3;
        let size = usize::try_from(header >> 3).unwrap_or(usize::MAX);
        if block_type != 0 {
            return Err("only raw blocks are read");
        }
        let payload = data
            .get(pos..pos.saturating_add(size))
            .ok_or("a raw block is truncated")?;
        output.extend_from_slice(payload);
        pos += size;
        if last {
            break;
        }
    }
    if pos != data.len() {
        return Err("there are bytes after the last block");
    }
    Ok(output)
}
