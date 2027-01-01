// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_fifo.h` and `.cc`: a FIFO of audio frames kept in
//! one `AudioBus` used as a ring buffer.
//!
//! The C++ trace events are not ported.

use media_base_s1::audio_bus::AudioBus;

/// Segment sizes for one copy into or out of the FIFO: `size` frames before
/// the end of the ring buffer, and `wrap_size` frames from its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FifoSegmentSizes {
    size: usize,
    wrap_size: usize,
}

/// Given the current position in the FIFO, the maximum number of frames in
/// the FIFO and the size of the input, returns the segment sizes for a copy.
/// Without wrapping, `size` is `in_size` and `wrap_size` is zero. If
/// `pos + in_size` passes the end of the FIFO, the copy wraps around to the
/// start, and `wrap_size` counts the frames after the wrap.
///
/// # Panics
///
/// Panics when `pos` is past `max_size`.
fn get_sizes(pos: usize, max_size: usize, in_size: usize) -> FifoSegmentSizes {
    let frames_before_end = max_size
        .checked_sub(pos)
        .unwrap_or_else(|| panic!("position is past the end of the FIFO"));
    if in_size > frames_before_end {
        // Wrapping is required, so derive the size of each segment.
        let size = max_size - pos;
        return FifoSegmentSizes {
            size,
            wrap_size: in_size - size,
        };
    }
    // Wrapping is not required.
    FifoSegmentSizes {
        size: in_size,
        wrap_size: 0,
    }
}

/// Updates a read or write position by `step` frames, modulo the maximum
/// number of frames in the FIFO, so that the position wraps around.
fn update_pos(pos: usize, step: usize, max_size: usize) -> usize {
    (pos + step) % max_size
}

/// First-in first-out container for `AudioBus` elements.
///
/// The maximum number of frames in the FIFO is set at construction, and can
/// not grow. The allocated memory is used as a ring buffer. This type is
/// thread-unsafe.
pub struct AudioFifo {
    audio_bus: AudioBus<'static>,
    // Maximum number of frames the FIFO can contain.
    max_frames: usize,
    // Number of frames in the FIFO.
    frames: usize,
    // Current read position.
    read_pos: usize,
    // Current write position.
    write_pos: usize,
}

impl AudioFifo {
    /// Creates a FIFO of `channels` channels, with room for `frames` frames.
    ///
    /// # Panics
    ///
    /// Panics when `frames` is negative, or as `AudioBus::create` does.
    pub fn new(channels: i32, frames: i32) -> Self {
        Self {
            audio_bus: AudioBus::create(channels, frames),
            max_frames: to_usize(frames),
            frames: 0,
            read_pos: 0,
            write_pos: 0,
        }
    }

    /// Pushes all frames of every channel of `source` into the FIFO.
    ///
    /// # Panics
    ///
    /// Panics when the FIFO has no room for the frames of `source`.
    pub fn push(&mut self, source: &AudioBus<'_>) {
        self.push_n(source, source.frames());
    }

    /// Pushes the first `source_size` frames of every channel of `source`.
    ///
    /// # Panics
    ///
    /// Panics when the FIFO has no room for `source_size` frames. Also when
    /// the wrapped part of the copy has a different length from the wrapped
    /// part of the source, which happens when `source_size` is not the number
    /// of frames of `source`, as the C++ span copy checks.
    pub fn push_n(&mut self, source: &AudioBus<'_>, source_size: i32) {
        debug_assert_eq!(source.channels(), self.audio_bus.channels());
        debug_assert!(source_size <= source.frames());
        // Ensure that there is space for the new data in the FIFO.
        let source_frames = to_usize(source_size);
        let remaining_frames = self
            .max_frames
            .checked_sub(self.frames)
            .unwrap_or_else(|| panic!("the FIFO holds more frames than its maximum"));
        assert!(source_frames <= remaining_frames);

        // Figure out if wrapping is needed, and the segment sizes for the copy.
        let FifoSegmentSizes {
            size: append_size,
            wrap_size,
        } = get_sizes(self.write_pos, self.max_frames, source_frames);
        // Copy all channels from the source to the FIFO. Wrap around if needed.
        for ch in 0..self.audio_bus.channels() {
            let data_src = source.channel(ch);
            let (append_data, wrap_data) = data_src.split_at(append_size);
            let write_pos = self.write_pos;
            let fifo_dest = self.audio_bus.channel_mut(ch);
            // Append part of (or the complete) source to the FIFO.
            copy_from(
                &mut fifo_dest[write_pos..write_pos + append_size],
                append_data,
            );
            if wrap_size > 0 {
                // Wrapping is needed: copy the remaining part of the source to
                // the start of the FIFO.
                copy_from(&mut fifo_dest[..wrap_size], wrap_data);
            }
        }
        self.frames += source_frames;
        debug_assert!(self.frames <= self.max_frames);
        self.write_pos = update_pos(self.write_pos, source_frames, self.max_frames);
    }

    /// Consumes `frames_to_consume` frames from the FIFO, and copies them to
    /// `destination`, starting at frame `start_frame`.
    ///
    /// # Panics
    ///
    /// Panics when the FIFO holds fewer than `frames_to_consume` frames, when
    /// `destination` has no room for them from `start_frame`, or when the
    /// channel counts differ.
    pub fn consume(
        &mut self,
        destination: &mut AudioBus<'_>,
        start_frame: i32,
        frames_to_consume: i32,
    ) {
        debug_assert_eq!(destination.channels(), self.audio_bus.channels());
        let dest_offset = to_usize(start_frame);
        let frame_count = to_usize(frames_to_consume);
        // It is not possible to ask for more data than the FIFO holds.
        assert!(frame_count <= self.frames);
        // The copy is made only if `destination` has room for it.
        let free_frames_in_dest = to_usize(destination.frames())
            .checked_sub(dest_offset)
            .unwrap_or_else(|| panic!("destination has no room from the start frame"));
        assert!(frame_count <= free_frames_in_dest);

        // Figure out if wrapping is needed, and the segment sizes for the copy.
        let FifoSegmentSizes {
            size: consume_size,
            wrap_size,
        } = get_sizes(self.read_pos, self.max_frames, frame_count);
        // For all channels, copy the requested frames from the FIFO to the
        // destination. Wrap around if needed.
        let read_pos = self.read_pos;
        for ch in 0..self.audio_bus.channels() {
            let fifo_src = self.audio_bus.channel(ch);
            let dest_channel = destination.channel_mut(ch);
            let dest_part = &mut dest_channel[dest_offset..dest_offset + frame_count];
            let (consume_data, wrap_data) = dest_part.split_at_mut(consume_size);
            // Copy the selected part of the FIFO to the destination.
            copy_from(consume_data, &fifo_src[read_pos..read_pos + consume_size]);
            if wrap_size > 0 {
                // Wrapping is needed: copy the remaining part to the destination.
                copy_from(wrap_data, &fifo_src[..wrap_size]);
            }
        }
        self.frames -= frame_count;
        self.read_pos = update_pos(self.read_pos, frame_count, self.max_frames);
    }

    /// Empties the FIFO without deallocating any memory.
    pub fn clear(&mut self) {
        self.frames = 0;
        self.read_pos = 0;
        self.write_pos = 0;
    }

    /// Number of frames in the FIFO.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Maximum number of frames in the FIFO.
    pub fn max_frames(&self) -> usize {
        self.max_frames
    }
}

/// `span::copy_from_nonoverlapping`: copies `source` into `dest`. The two must
/// have the same length, as the C++ span copy checks.
///
/// # Panics
///
/// Panics when the lengths differ.
fn copy_from(dest: &mut [f32], source: &[f32]) {
    assert_eq!(dest.len(), source.len());
    dest.copy_from_slice(source);
}

fn to_usize(value: i32) -> usize {
    usize::try_from(value).unwrap_or_else(|_| panic!("frame count is negative"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_value(data: &[f32], value: f32) {
        for (i, &sample) in data.iter().enumerate() {
            assert_eq!(value, sample, "i={i}");
        }
    }

    fn fill_channels(bus: &mut AudioBus<'_>, value: f32) {
        for ch in 0..bus.channels() {
            bus.channel_mut(ch).fill(value);
        }
    }

    fn to_i32(value: usize) -> i32 {
        i32::try_from(value).unwrap_or_else(|_| panic!("too big"))
    }

    #[test]
    fn get_sizes_without_and_with_wrap() {
        assert_eq!(
            get_sizes(0, 10, 4),
            FifoSegmentSizes {
                size: 4,
                wrap_size: 0
            }
        );
        assert_eq!(
            get_sizes(8, 10, 5),
            FifoSegmentSizes {
                size: 2,
                wrap_size: 3
            }
        );
    }

    #[test]
    fn construct() {
        const CHANNELS: i32 = 6;
        const MAX_FRAME_COUNT: i32 = 128;
        let fifo = AudioFifo::new(CHANNELS, MAX_FRAME_COUNT);
        assert_eq!(fifo.frames(), 0);
    }

    #[test]
    fn push() {
        const CHANNELS: i32 = 2;
        const MAX_FRAME_COUNT: i32 = 128;
        let mut fifo = AudioFifo::new(CHANNELS, MAX_FRAME_COUNT);
        {
            // Push 50%.
            const HALF_FRAME_COUNT: i32 = MAX_FRAME_COUNT / 2;
            let bus = AudioBus::create(CHANNELS, HALF_FRAME_COUNT);
            assert_eq!(fifo.frames(), 0);
            fifo.push(&bus);
            assert_eq!(fifo.frames(), to_usize(HALF_FRAME_COUNT));
            fifo.clear();
        }
        {
            // Push 100%.
            let bus = AudioBus::create(CHANNELS, MAX_FRAME_COUNT);
            assert_eq!(fifo.frames(), 0);
            fifo.push(&bus);
            assert_eq!(fifo.frames(), to_usize(bus.frames()));
            fifo.clear();
        }
    }

    #[test]
    fn consume() {
        const CHANNELS: i32 = 2;
        const MAX_FRAME_COUNT: i32 = 128;
        let mut fifo = AudioFifo::new(CHANNELS, MAX_FRAME_COUNT);
        {
            let bus = AudioBus::create(CHANNELS, MAX_FRAME_COUNT);
            fifo.push(&bus);
            assert_eq!(fifo.frames(), to_usize(MAX_FRAME_COUNT));
        }
        {
            // Consume 50%.
            const HALF_FRAME_COUNT: i32 = MAX_FRAME_COUNT / 2;
            let mut bus = AudioBus::create(CHANNELS, HALF_FRAME_COUNT);
            let frames = bus.frames();
            fifo.consume(&mut bus, 0, frames);
            assert_eq!(fifo.frames(), to_usize(HALF_FRAME_COUNT));
            fifo.push(&bus);
            assert_eq!(fifo.frames(), to_usize(MAX_FRAME_COUNT));
        }
        {
            // Consume 100%.
            let mut bus = AudioBus::create(CHANNELS, MAX_FRAME_COUNT);
            let frames = bus.frames();
            fifo.consume(&mut bus, 0, frames);
            assert_eq!(fifo.frames(), 0);
            fifo.push(&bus);
            assert_eq!(fifo.frames(), to_usize(MAX_FRAME_COUNT));
        }
    }

    #[test]
    fn consume_with_start_frame() {
        const CHANNELS: i32 = 2;
        const MAX_FRAME_COUNT: i32 = 128;
        let mut fifo = AudioFifo::new(CHANNELS, MAX_FRAME_COUNT);
        let mut bus = AudioBus::create(CHANNELS, MAX_FRAME_COUNT);
        // Fill the FIFO with `TEST_VALUE`.
        const TEST_VALUE: f32 = 0.5;
        fill_channels(&mut bus, TEST_VALUE);
        fifo.push(&bus);
        const OFFSET: i32 = 10;
        const COUNT: i32 = 5;
        // Fill `bus` from the offset.
        bus.zero();
        fifo.consume(&mut bus, OFFSET, COUNT);
        // `TEST_VALUE` is only present at `OFFSET`, for `COUNT` values.
        let (offset, count) = (to_usize(OFFSET), to_usize(COUNT));
        for ch in 0..CHANNELS {
            let channel = bus.channel(ch);
            verify_value(&channel[..offset], 0.0);
            verify_value(&channel[offset..offset + count], TEST_VALUE);
            verify_value(&channel[offset + count..], 0.0);
        }
    }

    #[test]
    fn frames_in_fifo() {
        const CHANNELS: i32 = 2;
        const MAX_FRAME_COUNT: usize = 64;
        let mut fifo = AudioFifo::new(CHANNELS, 64);
        // Fill the FIFO, checking that its size grows by one frame each time.
        let mut bus = AudioBus::create(CHANNELS, 1);
        let mut n: usize = 0;
        while fifo.frames() < MAX_FRAME_COUNT {
            fifo.push(&bus);
            n += 1;
            assert_eq!(fifo.frames(), n);
        }
        assert_eq!(fifo.frames(), MAX_FRAME_COUNT);
        // Empty the FIFO, checking that its size shrinks by one frame each time.
        while fifo.frames() > 0 {
            let frames = bus.frames();
            fifo.consume(&mut bus, 0, frames);
            n -= 1;
            assert_eq!(fifo.frames(), n);
        }
        assert_eq!(fifo.frames(), 0);
        // The steady-state size is kept during Push and Consume calls that
        // wrap. A buffer size that leaves a remainder of one keeps the wrap
        // going.
        let mut bus2 = AudioBus::create(CHANNELS, to_i32(MAX_FRAME_COUNT / 4) - 1);
        let frames_in_fifo = to_usize(bus2.frames());
        fifo.push(&bus2);
        assert_eq!(fifo.frames(), frames_in_fifo);
        for _ in 0..MAX_FRAME_COUNT {
            fifo.push(&bus2);
            fifo.consume(&mut bus2, 0, to_i32(frames_in_fifo));
            assert_eq!(fifo.frames(), frames_in_fifo);
        }
    }

    #[test]
    fn verify_data_values() {
        const CHANNELS: i32 = 2;
        const FRAME_COUNT: i32 = 2;
        const FIFO_FRAME_COUNT: usize = 5 * 2;
        let mut fifo = AudioFifo::new(CHANNELS, 10);
        let mut bus = AudioBus::create(CHANNELS, FRAME_COUNT);
        // Fill the FIFO with audio frames. The first frame is all 1's, the
        // second all 2's, and so on. All channels hold the same value.
        let mut value: i32 = 1;
        while fifo.frames() < FIFO_FRAME_COUNT {
            fill_channels(&mut bus, value as f32);
            fifo.push(&bus);
            assert_eq!(fifo.frames(), to_usize(bus.frames() * value));
            value += 1;
        }
        // The FIFO is full now.
        assert_eq!(fifo.frames(), FIFO_FRAME_COUNT);
        // Consume all frames and check the values. We read out 1, 1, 2, 2, 3, 3,
        // and so on, because the number of frames consumed is half the bus size.
        value = 1;
        let mut n: i32 = 1;
        let frames_to_consume = bus.frames() / 2;
        while fifo.frames() > 0 {
            fifo.consume(&mut bus, 0, frames_to_consume);
            for ch in 0..CHANNELS {
                verify_value(
                    &bus.channel(ch)[..to_usize(frames_to_consume)],
                    value as f32,
                );
            }
            if n % 2 == 0 {
                value += 1;
            }
            n += 1;
        }
        // The FIFO is empty now.
        assert_eq!(fifo.frames(), 0);
        // Push one bus into the FIFO, filled with 1's.
        value = 1;
        fill_channels(&mut bus, value as f32);
        fifo.push(&bus);
        assert_eq!(fifo.frames(), to_usize(bus.frames()));
        // Consume and push in rounds, checking the values. The number of frames
        // stays fixed during this phase.
        for _ in 0..5 * FIFO_FRAME_COUNT {
            let frames = bus.frames();
            fifo.consume(&mut bus, 0, frames);
            for ch in 0..CHANNELS {
                verify_value(bus.channel(ch), value as f32);
            }
            fill_channels(&mut bus, (value + 1) as f32);
            fifo.push(&bus);
            assert_eq!(fifo.frames(), to_usize(bus.frames()));
            value += 1;
        }
    }
}
