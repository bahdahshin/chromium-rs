// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_block_fifo.h` and `.cc`: a FIFO of whole
//! `AudioBus` blocks that accepts interleaved input.
//!
//! The C++ trace events are not ported.

use crate::sample_types::{Float32, SignedInt16, SignedInt32, UnsignedInt8};
use media_base_s1::audio_bus::AudioBus;
use media_base_s1::sample_format::{sample_format_to_bytes_per_channel, SampleFormat};

/// First-in first-out container for `AudioBus` elements.
///
/// The FIFO is made of blocks of `AudioBus` elements. It accepts interleaved
/// data as input, deinterleaves it into the FIFO, and allows consuming only a
/// whole block at a time. This type is thread-unsafe.
pub struct AudioBlockFifo {
    audio_blocks: Vec<AudioBus<'static>>,
    channels: i32,
    // Maximum number of frames of data one block can contain.
    block_frames: i32,
    // The block that is written next.
    write_block: usize,
    // The block that is consumed next.
    read_block: usize,
    // Number of full blocks that are ready to be consumed.
    available_blocks: usize,
    // Current write position in the block that is written.
    write_pos: i32,
}

impl AudioBlockFifo {
    /// Creates a FIFO with `blocks` blocks, each of `channels` channels of
    /// `frames` frames.
    ///
    /// # Panics
    ///
    /// Panics when `blocks` is not positive, as [`Self::increase_capacity`].
    pub fn new(channels: i32, frames: i32, blocks: i32) -> Self {
        let mut fifo = Self {
            audio_blocks: Vec::new(),
            channels,
            block_frames: frames,
            write_block: 0,
            read_block: 0,
            available_blocks: 0,
            write_pos: 0,
        };
        fifo.increase_capacity(blocks);
        fifo
    }

    /// Pushes interleaved audio data from `source` into the FIFO. The data is
    /// deinterleaved into the blocks. `source` holds `frames` frames of
    /// `sample_format` samples.
    ///
    /// # Panics
    ///
    /// Panics when `source` is empty, or when the FIFO has no room for
    /// `frames`, or when `source` does not hold the bytes of `frames` frames.
    /// Panics also for a sample format that is not one of `U8`, `S16`, `S32`
    /// and `F32`.
    pub fn push(&mut self, source: &[u8], frames: i32, sample_format: SampleFormat) {
        assert!(!source.is_empty());
        self.push_internal(source, frames, sample_format);
    }

    /// Pushes `frames` frames of zeroed audio into the FIFO.
    ///
    /// # Panics
    ///
    /// Panics when the FIFO has no room for `frames`.
    pub fn push_silence(&mut self, frames: i32) {
        self.push_internal(&[], frames, SampleFormat::Unknown);
    }

    /// Consumes one block of audio from the FIFO, and returns the block. The
    /// block is not copied.
    ///
    /// # Panics
    ///
    /// Panics when the FIFO holds no whole block.
    pub fn consume(&mut self) -> &AudioBus<'static> {
        assert!(self.available_blocks > 0);
        let index = self.read_block;
        self.read_block = (self.read_block + 1) % self.audio_blocks.len();
        self.available_blocks -= 1;
        // `available_blocks > 0` implies that the FIFO has blocks.
        &self.audio_blocks[index]
    }

    /// Empties the FIFO without deallocating any memory.
    pub fn clear(&mut self) {
        self.write_pos = 0;
        self.write_block = 0;
        self.read_block = 0;
        self.available_blocks = 0;
    }

    /// Number of blocks that are ready to be consumed.
    pub fn available_blocks(&self) -> i32 {
        to_i32(self.available_blocks)
    }

    /// Number of frames of data that are ready to be consumed in the FIFO.
    pub fn get_available_frames(&self) -> i32 {
        to_i32(self.available_blocks) * self.block_frames + self.write_pos
    }

    /// Number of frames that are not filled in the whole FIFO.
    ///
    /// # Panics
    ///
    /// Panics when the count would be negative, as the C++ `CHECK` does.
    pub fn get_unfilled_frames(&self) -> i32 {
        let free_blocks = self.audio_blocks.len() - self.available_blocks;
        let unfilled_frames = to_i32(free_blocks) * self.block_frames - self.write_pos;
        assert!(unfilled_frames >= 0);
        unfilled_frames
    }

    /// Dynamically increases the FIFO capacity by `blocks` blocks. The new
    /// blocks are zeroed. This allocates memory, so it must not be called on a
    /// real-time audio thread.
    ///
    /// # Panics
    ///
    /// Panics when `blocks` is not positive.
    pub fn increase_capacity(&mut self, blocks: i32) {
        assert!(blocks > 0);
        let blocks = usize::try_from(blocks).unwrap_or(0);
        let original_size = self.audio_blocks.len();
        self.audio_blocks.reserve(blocks);
        for _ in 0..blocks {
            let mut audio_bus = AudioBus::create(self.channels, self.block_frames);
            audio_bus.zero();
            self.audio_blocks.push(audio_bus);
        }
        if original_size == 0 {
            return;
        }
        // Move the new blocks in front of the read block, so that the blocks
        // in the FIFO stay in order.
        self.audio_blocks[self.read_block..].rotate_left(original_size - self.read_block);
        // Update `write_block` if the block it pointed to was shifted. If the
        // FIFO was full, `write_block` keeps pointing to the new empty blocks.
        let write_block_moved = self.write_block >= self.read_block;
        let fifo_was_full = self.available_blocks == original_size;
        if write_block_moved && !fifo_was_full {
            self.write_block += blocks;
        }
        // Update the read position in the same way.
        self.read_block += blocks;
        assert!(self.read_block < self.audio_blocks.len());
        assert!(self.write_block < self.audio_blocks.len());
    }

    fn push_internal(&mut self, source: &[u8], frames: i32, sample_format: SampleFormat) {
        // `source` is empty only to push silence.
        let push_silence = source.is_empty();
        assert_eq!(push_silence, sample_format == SampleFormat::Unknown);
        let bytes_per_sample = sample_format_to_bytes_per_channel(sample_format);
        debug_assert!(frames > 0);
        debug_assert!(self.available_blocks < self.audio_blocks.len());
        assert!(frames <= self.get_unfilled_frames());

        let mut frames_to_push = frames;
        let mut source = source;
        let bytes_per_frame = to_usize(self.channels) * to_usize(bytes_per_sample);
        while frames_to_push > 0 {
            let write_pos = self.write_pos;
            let block_frames = self.block_frames;
            let write_block = self.write_block;
            let current_block = &mut self.audio_blocks[write_block];
            // The segment of the new content that fits into the current block.
            let push_frames = (block_frames - write_pos).min(frames_to_push);
            if push_silence {
                current_block.zero_frames_partial(write_pos, push_frames);
            } else {
                assert!(bytes_per_frame > 0);
                let byte_count = bytes_per_frame * to_usize(push_frames);
                let (data_for_current_block, rest) = source
                    .split_at_checked(byte_count)
                    .unwrap_or_else(|| panic!("source holds fewer bytes than frames"));
                source = rest;
                let offset = to_usize(write_pos);
                match sample_format {
                    SampleFormat::U8 => current_block
                        .from_interleaved_bytes_partial::<UnsignedInt8>(
                            data_for_current_block,
                            offset,
                        ),
                    SampleFormat::S16 => current_block
                        .from_interleaved_bytes_partial::<SignedInt16>(
                            data_for_current_block,
                            offset,
                        ),
                    SampleFormat::S32 => current_block
                        .from_interleaved_bytes_partial::<SignedInt32>(
                            data_for_current_block,
                            offset,
                        ),
                    SampleFormat::F32 => current_block
                        .from_interleaved_bytes_partial::<Float32>(data_for_current_block, offset),
                    other => panic!("Unsupported sample format encountered: {other:?}"),
                }
            }
            self.write_pos = (write_pos + push_frames) % block_frames;
            if self.write_pos == 0 {
                // The current block is completely filled, so move on to the next one.
                self.write_block = (write_block + 1) % self.audio_blocks.len();
                self.available_blocks += 1;
            }
            frames_to_push -= push_frames;
            debug_assert!(frames_to_push >= 0);
        }
        assert!(source.is_empty());
    }
}

fn to_i32(value: usize) -> i32 {
    i32::try_from(value).unwrap_or_else(|_| panic!("count does not fit in i32"))
}

fn to_usize(value: i32) -> usize {
    usize::try_from(value).unwrap_or_else(|_| panic!("count is negative"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNELS: i32 = 2;

    fn push_bytes(fifo: &mut AudioBlockFifo, frames_to_push: i32, channels: i32) {
        push(fifo, frames_to_push, channels, SampleFormat::S16, 1);
    }

    fn push(
        fifo: &mut AudioBlockFifo,
        frames_to_push: i32,
        channels: i32,
        format: SampleFormat,
        fill_value: u8,
    ) {
        assert!(frames_to_push <= fifo.get_unfilled_frames());
        let data_byte_size = to_usize(sample_format_to_bytes_per_channel(format))
            * to_usize(channels)
            * to_usize(frames_to_push);
        let data = vec![fill_value; data_byte_size];
        fifo.push(&data, frames_to_push, format);
    }

    fn push_and_verify(
        fifo: &mut AudioBlockFifo,
        frames_to_push: i32,
        block_frames: i32,
        max_frames: i32,
        format: SampleFormat,
    ) {
        let mut filled_frames = max_frames - fifo.get_unfilled_frames();
        while filled_frames + frames_to_push <= max_frames {
            push(fifo, frames_to_push, CHANNELS, format, 1);
            filled_frames += frames_to_push;
            assert_eq!(max_frames - filled_frames, fifo.get_unfilled_frames());
            assert_eq!(filled_frames / block_frames, fifo.available_blocks());
        }
    }

    fn consume_and_verify(
        fifo: &mut AudioBlockFifo,
        expected_unfilled_frames: i32,
        expected_available_blocks: i32,
    ) {
        let bus = fifo.consume();
        let bus_frames = bus.frames();
        let channel_data: Vec<(f32, f32)> = bus
            .all_channels()
            .iter()
            .map(|channel| (channel[0], channel[bus_frames as usize - 1]))
            .collect();
        assert_eq!(fifo.get_unfilled_frames(), expected_unfilled_frames);
        assert_eq!(fifo.available_blocks(), expected_available_blocks);
        // The audio data is not 0.
        for (first, last) in channel_data {
            assert!(first > 0.0);
            assert!(last > 0.0);
        }
    }

    fn all_allocated_blocks_zeroed(fifo: &AudioBlockFifo) -> bool {
        fifo.audio_blocks
            .iter()
            .all(|block| block.are_frames_zero())
    }

    #[test]
    fn construct() {
        let frames = 128;
        let blocks = 4;
        let fifo = AudioBlockFifo::new(CHANNELS, frames, blocks);
        assert_eq!(0, fifo.available_blocks());
        assert_eq!(frames * blocks, fifo.get_unfilled_frames());
    }

    #[test]
    fn push_test() {
        let frames = 128;
        let blocks = 2;
        let mut fifo = AudioBlockFifo::new(CHANNELS, frames, blocks);
        // Push frames / 2 of data until the FIFO is full.
        push_and_verify(
            &mut fifo,
            frames / 2,
            frames,
            frames * blocks,
            SampleFormat::S16,
        );
        fifo.clear();
        // Push frames of data until the FIFO is full.
        push_and_verify(
            &mut fifo,
            frames,
            frames,
            frames * blocks,
            SampleFormat::S16,
        );
        fifo.clear();
        // Push 1.5 * frames of data.
        push_and_verify(
            &mut fifo,
            frames * 3 / 2,
            frames,
            frames * blocks,
            SampleFormat::S16,
        );
        fifo.clear();
    }

    #[test]
    fn sample_format_push() {
        const FRAMES: i32 = 128;
        const BLOCKS: i32 = 2;
        const MAX_FRAMES: i32 = FRAMES * BLOCKS;
        let mut fifo = AudioBlockFifo::new(CHANNELS, FRAMES, BLOCKS);
        let formats = [
            SampleFormat::F32,
            SampleFormat::S32,
            SampleFormat::S16,
            SampleFormat::U8,
        ];
        for format in formats {
            // Push frames / 2 of data until the FIFO is full.
            push_and_verify(&mut fifo, FRAMES / 2, FRAMES, MAX_FRAMES, format);
            fifo.clear();
            // Push frames of data until the FIFO is full.
            push_and_verify(&mut fifo, FRAMES, FRAMES, MAX_FRAMES, format);
            fifo.clear();
            // Push 1.5 * frames of data.
            push_and_verify(&mut fifo, FRAMES * 3 / 2, FRAMES, MAX_FRAMES, format);
            fifo.clear();
        }
    }

    #[test]
    fn push_and_consume() {
        let frames = 441;
        let blocks = 4;
        let mut fifo = AudioBlockFifo::new(CHANNELS, frames, blocks);
        push_and_verify(
            &mut fifo,
            frames,
            frames,
            frames * blocks,
            SampleFormat::S16,
        );
        assert!(fifo.get_unfilled_frames() == 0);
        assert!(fifo.available_blocks() == blocks);
        // Consume one block of data.
        let bus = fifo.consume();
        assert!(CHANNELS == bus.channels());
        assert!(frames == bus.frames());
        assert!(fifo.available_blocks() == blocks - 1);
        assert!(fifo.get_unfilled_frames() == frames);
        // Fill it up again.
        push_and_verify(
            &mut fifo,
            frames,
            frames,
            frames * blocks,
            SampleFormat::S16,
        );
        assert!(fifo.get_unfilled_frames() == 0);
        assert!(fifo.available_blocks() == blocks);
        // Consume all blocks of data.
        for i in 1..=blocks {
            let bus = fifo.consume();
            assert!(CHANNELS == bus.channels());
            assert!(frames == bus.frames());
            assert!(fifo.get_unfilled_frames() == frames * i);
            assert!(fifo.available_blocks() == blocks - i);
        }
        assert!(fifo.get_unfilled_frames() == frames * blocks);
        assert!(fifo.available_blocks() == 0);
        fifo.clear();
        let mut new_push_frames = 128;
        // Change the input frame count and try to fill up the FIFO.
        push_and_verify(
            &mut fifo,
            new_push_frames,
            frames,
            frames * blocks,
            SampleFormat::S16,
        );
        assert!(fifo.get_unfilled_frames() != 0);
        assert!(fifo.available_blocks() == blocks - 1);
        // Consume all the existing filled blocks of data.
        while fifo.available_blocks() > 0 {
            let bus = fifo.consume();
            assert!(CHANNELS == bus.channels());
            assert!(frames == bus.frames());
        }
        // Since one block of the FIFO has not been completely filled up, there
        // should be remaining frames.
        let number_of_push = frames * blocks / new_push_frames;
        let remain_frames = frames * blocks - fifo.get_unfilled_frames();
        assert_eq!(
            number_of_push * new_push_frames - frames * (blocks - 1),
            remain_frames
        );
        // Completely fill up the buffer again.
        new_push_frames = frames * blocks - remain_frames;
        push_and_verify(
            &mut fifo,
            new_push_frames,
            frames,
            frames * blocks,
            SampleFormat::S16,
        );
        assert!(fifo.get_unfilled_frames() == 0);
        assert!(fifo.available_blocks() == blocks);
    }

    #[test]
    fn push_and_consume_one_block_fifo() {
        const FRAMES: i32 = 441;
        const BLOCKS: i32 = 1;
        let mut fifo = AudioBlockFifo::new(CHANNELS, FRAMES, BLOCKS);
        push_and_verify(
            &mut fifo,
            FRAMES,
            FRAMES,
            FRAMES * BLOCKS,
            SampleFormat::S16,
        );
        assert!(fifo.get_unfilled_frames() == 0);
        assert!(fifo.available_blocks() == BLOCKS);
        // Consume one block of data.
        let bus = fifo.consume();
        assert!(CHANNELS == bus.channels());
        assert!(FRAMES == bus.frames());
        assert!(fifo.available_blocks() == 0);
        assert!(fifo.get_unfilled_frames() == FRAMES);
    }

    #[test]
    fn push_and_consume_silence() {
        const FRAMES: i32 = 441;
        const BLOCKS: i32 = 2;
        let mut fifo = AudioBlockFifo::new(CHANNELS, FRAMES, BLOCKS);
        // First push non-zero data.
        push_bytes(&mut fifo, FRAMES, CHANNELS);
        // Then push silence.
        fifo.push_silence(FRAMES);
        assert!(fifo.get_unfilled_frames() == 0);
        assert!(fifo.available_blocks() == BLOCKS);
        // Consume two blocks of data. The first is not zero, and the second is.
        assert!(!fifo.consume().are_frames_zero());
        assert!(fifo.consume().are_frames_zero());
    }

    #[test]
    fn dynamically_increase_capacity() {
        // Create a FIFO with the default number of blocks.
        let frames = 441;
        let default_blocks = 2;
        let mut fifo = AudioBlockFifo::new(CHANNELS, frames, default_blocks);
        push_bytes(&mut fifo, frames, CHANNELS);
        let mut expected_unfilled_frames = frames;
        let mut expected_available_blocks = 1;
        assert_eq!(expected_unfilled_frames, fifo.get_unfilled_frames());
        assert_eq!(expected_available_blocks, fifo.available_blocks());
        // Increase the capacity dynamically for the first time.
        let new_blocks_1 = 3;
        fifo.increase_capacity(new_blocks_1);
        expected_unfilled_frames += new_blocks_1 * frames;
        assert_eq!(fifo.get_unfilled_frames(), expected_unfilled_frames);
        assert_eq!(fifo.available_blocks(), expected_available_blocks);
        // The previous block is not affected by the increase.
        expected_unfilled_frames += frames;
        expected_available_blocks -= 1;
        consume_and_verify(
            &mut fifo,
            expected_unfilled_frames,
            expected_available_blocks,
        );
        // Fill another `new_blocks_1 + 0.5` blocks of data into the FIFO.
        let frames_to_push = (new_blocks_1 * 2 + 1) * frames / 2;
        let mut max_frames = frames * (default_blocks + new_blocks_1);
        push_bytes(&mut fifo, frames_to_push, CHANNELS);
        expected_unfilled_frames = max_frames - frames_to_push;
        expected_available_blocks = new_blocks_1;
        assert_eq!(fifo.get_unfilled_frames(), expected_unfilled_frames);
        assert_eq!(fifo.available_blocks(), expected_available_blocks);
        // Increase the capacity dynamically for the second time.
        let new_blocks_2 = 2;
        fifo.increase_capacity(new_blocks_2);
        max_frames += new_blocks_2 * frames;
        expected_unfilled_frames += new_blocks_2 * frames;
        assert_eq!(fifo.get_unfilled_frames(), expected_unfilled_frames);
        assert_eq!(fifo.available_blocks(), expected_available_blocks);
        // The previous blocks are not affected by the increase.
        while fifo.available_blocks() > 0 {
            expected_unfilled_frames += frames;
            expected_available_blocks -= 1;
            consume_and_verify(
                &mut fifo,
                expected_unfilled_frames,
                expected_available_blocks,
            );
        }
        // Fill up one block and consume it, then the FIFO is empty.
        let available_frames = max_frames - expected_unfilled_frames;
        push_bytes(&mut fifo, frames - available_frames, CHANNELS);
        consume_and_verify(&mut fifo, max_frames, 0);
    }

    #[test]
    fn increase_capacity_when_full() {
        const FRAMES: i32 = 4;
        const ORIGINAL_BLOCKS: i32 = 2;
        let mut fifo = AudioBlockFifo::new(CHANNELS, FRAMES, ORIGINAL_BLOCKS);
        // The U8 format gives exact float values:
        // - U8 value 64 maps to -0.5f.
        // - U8 value 96 maps to -0.25f.
        const ORIGINAL_VALUE: f32 = -0.5;
        const ADDITIONAL_VALUE: f32 = -0.25;
        // Fill the FIFO.
        push(&mut fifo, FRAMES, CHANNELS, SampleFormat::U8, 64);
        push(&mut fifo, FRAMES, CHANNELS, SampleFormat::U8, 64);
        assert_eq!(0, fifo.get_unfilled_frames());
        assert_eq!(ORIGINAL_BLOCKS, fifo.available_blocks());
        // Increase the capacity.
        fifo.increase_capacity(1);
        assert_eq!(FRAMES, fifo.get_unfilled_frames());
        assert_eq!(ORIGINAL_BLOCKS, fifo.available_blocks());
        // Push another block.
        push(&mut fifo, FRAMES, CHANNELS, SampleFormat::U8, 96);
        assert_eq!(0, fifo.get_unfilled_frames());
        assert_eq!(ORIGINAL_BLOCKS + 1, fifo.available_blocks());
        let verify_bus = |bus: &AudioBus<'static>, expected_value: f32| {
            for channel in bus.all_channels() {
                for &sample in channel {
                    assert!((sample - expected_value).abs() < 0.0001);
                }
            }
        };
        // Consume and verify.
        verify_bus(fifo.consume(), ORIGINAL_VALUE);
        verify_bus(fifo.consume(), ORIGINAL_VALUE);
        verify_bus(fifo.consume(), ADDITIONAL_VALUE);
    }

    #[test]
    fn blocks_are_zero_initialized() {
        const FRAMES: i32 = 128;
        const BLOCKS: i32 = 4;
        // The C++ test first fills the allocator cache with non-zero buses. A
        // Rust `AudioBus` has no such cache, so only the zeroed blocks are
        // checked.
        let mut fifo = AudioBlockFifo::new(CHANNELS, FRAMES, BLOCKS);
        assert!(all_allocated_blocks_zeroed(&fifo));
        fifo.increase_capacity(2);
        assert!(all_allocated_blocks_zeroed(&fifo));
    }

    #[test]
    #[should_panic]
    fn consume_without_a_block_crashes() {
        let mut fifo = AudioBlockFifo::new(CHANNELS, 128, 2);
        fifo.consume();
    }

    #[test]
    #[should_panic]
    fn increase_capacity_by_zero_crashes() {
        let mut fifo = AudioBlockFifo::new(CHANNELS, 128, 2);
        fifo.increase_capacity(0);
    }
}
