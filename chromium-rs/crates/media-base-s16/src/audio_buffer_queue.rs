// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_buffer_queue.h` and `.cc`.
//!
//! `AudioBufferQueue` keeps a queue of decoded `AudioBuffer`s and reads them
//! out as frames into an `AudioBus`, converting the sample format on the way.
//! Bitstream buffers are read whole, one buffer at a time.

use std::collections::VecDeque;
use std::sync::Arc;

use chromium_base::time::TimeDelta;
use media_base_s1::audio_bus::AudioBus;
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;

/// A queue of audio buffers with a read position inside the first buffer.
#[derive(Default)]
pub struct AudioBufferQueue {
    buffers: VecDeque<Arc<AudioBuffer>>,
    // Offset into `buffers.front()`.
    front_buffer_offset: i32,
    // Number of frames available to be read in the buffer.
    frames: i32,
}

impl AudioBufferQueue {
    /// Creates an empty queue.
    pub fn new() -> Self {
        let mut queue = Self {
            buffers: VecDeque::new(),
            front_buffer_offset: 0,
            frames: 0,
        };
        queue.clear();
        queue
    }

    /// Clears the buffer queue.
    pub fn clear(&mut self) {
        self.buffers.clear();
        self.front_buffer_offset = 0;
        self.frames = 0;
    }

    /// Appends `buffer_in` to this queue.
    ///
    /// # Panics
    ///
    /// Panics when the number of buffered frames does not stay positive, as the
    /// C++ `CHECK_GT(frames_, 0)` fails.
    pub fn append(&mut self, buffer_in: Arc<AudioBuffer>) {
        // Update the `frames` counter since we have added frames. The sum wraps
        // like the C++ counter, and the check below catches the overflow.
        self.frames = self.frames.wrapping_add(buffer_in.frame_count());
        assert!(self.frames > 0, "AudioBufferQueue frame count overflowed");

        self.buffers.push_back(buffer_in);
    }

    /// Reads a maximum of `frames` frames into `dest` from the current position.
    /// Returns the number of frames read. The current position advances by the
    /// amount of frames read. `dest_frame_offset` specifies a starting offset
    /// into `dest`.
    pub fn read_frames(
        &mut self,
        frames: i32,
        dest_frame_offset: i32,
        dest: &mut AudioBus<'_>,
    ) -> i32 {
        debug_assert!(dest.frames() >= frames + dest_frame_offset);
        self.internal_read(frames, true, 0, dest_frame_offset, Some(dest))
    }

    /// Copies up to `frames` frames from the current position to `dest`.
    /// Returns the number of frames copied. Does not advance the current
    /// position. Starts at `source_frame_offset` from the current position.
    /// `dest_frame_offset` specifies a starting offset into `dest`.
    pub fn peek_frames(
        &self,
        frames: i32,
        source_frame_offset: i32,
        dest_frame_offset: i32,
        dest: &mut AudioBus<'_>,
    ) -> i32 {
        debug_assert!(dest.frames() >= frames);
        self.internal_read_shared(frames, source_frame_offset, dest_frame_offset, Some(dest))
    }

    /// Moves the current position forward by `frames` frames.
    ///
    /// # Panics
    ///
    /// Panics when `frames` exceeds the frames available, as the C++
    /// `CHECK_LE(frames, frames_)` fails.
    pub fn seek_frames(&mut self, frames: i32) {
        // Perform seek only if we have enough bytes in the queue.
        assert!(
            frames <= self.frames,
            "SeekFrames past the end of the queue"
        );
        let taken = self.internal_read(frames, true, 0, 0, None);
        debug_assert_eq!(taken, frames);
    }

    /// Returns the timestamp of the first frame in the queue, if any exists.
    pub fn front_timestamp(&self) -> Option<TimeDelta> {
        let front = self.buffers.front()?;
        Some(
            front.timestamp()
                + AudioTimestampHelper::frames_to_time(
                    i64::from(self.front_buffer_offset),
                    f64::from(front.sample_rate()),
                ),
        )
    }

    /// Returns the number of frames buffered beyond the current position.
    pub fn frames(&self) -> i32 {
        self.frames
    }

    // Reads without advancing the position, from a shared reference.
    fn internal_read_shared(
        &self,
        frames: i32,
        source_frame_offset: i32,
        dest_frame_offset: i32,
        dest: Option<&mut AudioBus<'_>>,
    ) -> i32 {
        if self.buffers.is_empty() {
            return 0;
        }
        if let Some(front) = self.buffers.front() {
            if front.is_bitstream_format() {
                return copy_bitstream(front, frames, source_frame_offset, dest_frame_offset, dest);
            }
        }

        let mut copy = ReadState::new(self.front_buffer_offset);
        self.read_loop(
            &mut copy,
            frames,
            source_frame_offset,
            dest_frame_offset,
            dest,
        )
    }

    // The C++ `InternalRead`. Reads up to `frames` frames into `dest` (when
    // given), from `source_frame_offset` past the current position. Moves the
    // position when `advance_position` is set.
    fn internal_read(
        &mut self,
        frames: i32,
        advance_position: bool,
        source_frame_offset: i32,
        dest_frame_offset: i32,
        dest: Option<&mut AudioBus<'_>>,
    ) -> i32 {
        if self.buffers.is_empty() {
            return 0;
        }

        if let Some(front) = self.buffers.front() {
            if front.is_bitstream_format() {
                let taken =
                    copy_bitstream(front, frames, source_frame_offset, dest_frame_offset, dest);

                if advance_position {
                    // Update the appropriate values since `taken` frames have
                    // been copied out.
                    self.frames -= taken;
                    debug_assert!(self.frames >= 0);

                    // Remove any buffers before the current buffer as there is
                    // no going backwards.
                    self.buffers.pop_front();
                }

                return taken;
            }
        }

        let mut state = ReadState::new(self.front_buffer_offset);
        let taken = self.read_loop(
            &mut state,
            frames,
            source_frame_offset,
            dest_frame_offset,
            dest,
        );

        if advance_position {
            // Update the appropriate values since `taken` frames have been
            // copied out.
            self.frames -= taken;
            debug_assert!(self.frames >= 0);

            // Remove any buffers before the current buffer as there is no going
            // backwards.
            self.buffers.drain(..state.buffer_index);
            self.front_buffer_offset = state.buffer_offset;
        }

        taken
    }

    // The copying loop of `InternalRead` for PCM buffers. Walks the queue from
    // `state`, and leaves `state` on the buffer and offset where it stopped.
    fn read_loop(
        &self,
        state: &mut ReadState,
        frames: i32,
        source_frame_offset: i32,
        dest_frame_offset: i32,
        mut dest: Option<&mut AudioBus<'_>>,
    ) -> i32 {
        // Counts how many frames are actually read from the buffer queue.
        let mut taken = 0;
        let mut frames_to_skip = source_frame_offset;
        while taken < frames {
            // `current_buffer` is valid since the first time this buffer is
            // appended with data. Make sure there is data to be processed.
            let Some(buffer) = self.buffers.get(state.buffer_index) else {
                break;
            };

            let remaining_frames_in_buffer = buffer.frame_count() - state.buffer_offset;

            if frames_to_skip > 0 {
                // If there are frames to skip, do it first. May need to skip
                // into subsequent buffers.
                let skipped = remaining_frames_in_buffer.min(frames_to_skip);
                state.buffer_offset += skipped;
                frames_to_skip -= skipped;
            } else {
                // Find the right amount to copy from the current buffer. We
                // shall copy no more than `frames` frames in total and each
                // single step copies no more than the current buffer size.
                let copied = (frames - taken).min(remaining_frames_in_buffer);

                // If `dest` is None, there's no need to copy.
                if let Some(dest) = dest.as_mut() {
                    buffer.read_frames(
                        copied,
                        state.buffer_offset,
                        dest_frame_offset + taken,
                        dest,
                    );
                }

                // Increase total number of frames copied, which regulates when
                // to end this loop.
                taken += copied;

                // We have read `copied` frames from the current buffer. Advance
                // the offset.
                state.buffer_offset += copied;
            }

            // Has the buffer been consumed?
            if state.buffer_offset == buffer.frame_count() {
                // If we are at the last buffer, no more data to be copied, so stop.
                if state.buffer_index + 1 >= self.buffers.len() {
                    break;
                }

                // Advances to the next buffer.
                state.buffer_index += 1;
                state.buffer_offset = 0;
            }
        }
        taken
    }
}

// The bitstream branch of `InternalRead`: copies the whole front buffer, and
// returns its frame count. For compressed bitstream formats, a partial
// compressed audio frame is less useful, since it can't generate any PCM frame
// out of it. Thus, only a complete AudioBuffer is transferred at a time.
fn copy_bitstream(
    buffer: &Arc<AudioBuffer>,
    frames: i32,
    source_frame_offset: i32,
    dest_frame_offset: i32,
    dest: Option<&mut AudioBus<'_>>,
) -> i32 {
    debug_assert_eq!(source_frame_offset, 0);
    let taken = buffer.frame_count();

    // If `dest` is None, there's no need to copy.
    if let Some(dest) = dest {
        debug_assert!(dest_frame_offset == 0 || dest_frame_offset == dest.get_bitstream_frames());
        // We always copy a whole bitstream buffer. Make sure we have space.
        assert!(frames >= taken, "bitstream buffer does not fit");
        buffer.read_frames(taken, 0, dest_frame_offset, dest);
    }
    taken
}

// The position of a read in the queue: the buffer index and the offset in it.
struct ReadState {
    buffer_index: usize,
    buffer_offset: i32,
}

impl ReadState {
    fn new(front_buffer_offset: i32) -> Self {
        Self {
            buffer_index: 0,
            buffer_offset: front_buffer_offset,
        }
    }
}

#[cfg(test)]
#[path = "audio_buffer_queue_tests.rs"]
mod tests;
