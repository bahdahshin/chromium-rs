// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_discard_helper.h` and `.cc`: timestamps and
//! discard events around audio decoding.

use std::collections::VecDeque;

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decoder_buffer_side_data::DiscardPadding;

use crate::time_util::{
    clamp_round_to_usize, div, frames_to_i32, is_inf, is_positive, is_zero, magnitude, microseconds,
};

/// `AudioDiscardHelper::TimeInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TimeInfo {
    /// Presentation time of the frame.
    pub timestamp: TimeDelta,
    /// Presentation duration of the frame.
    pub duration: TimeDelta,
    /// Duration of (audio) samples from the beginning and end of this frame
    /// which should be discarded after decoding. A value of
    /// `INFINITE_DURATION` for the first value indicates the entire frame
    /// should be discarded; the second value must be zero in this case.
    pub discard_padding: Option<DiscardPadding>,
}

impl TimeInfo {
    /// `TimeInfo::FromBuffer`.
    pub fn from_buffer(buffer: &DecoderBuffer) -> Self {
        Self {
            timestamp: buffer.timestamp(),
            duration: buffer.duration(),
            discard_padding: buffer.discard_padding(),
        }
    }
}

/// `AudioDiscardHelper::TimeInfoQueue`: queued non-EOS input `TimeInfo`
/// entries, matched to decoded outputs.
#[derive(Debug, Default)]
pub struct TimeInfoQueue {
    entries: VecDeque<TimeInfo>,
    last_consumed_pts: Option<TimeDelta>,
}

impl TimeInfoQueue {
    /// The most entries that are kept. The oldest is dropped beyond this.
    pub const MAX_SIZE: usize = 256;

    /// `TimeInfoQueue::TimeInfoQueue`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `TimeInfoQueue::Push`: appends `time_info`, dropping the oldest entry
    /// if the queue is at `MAX_SIZE`.
    pub fn push(&mut self, time_info: TimeInfo) {
        if self.entries.len() >= Self::MAX_SIZE {
            self.entries.pop_front();
        }
        self.entries.push_back(time_info);
    }

    /// `TimeInfoQueue::Take`: pops and returns the queued `TimeInfo` that
    /// corresponds to `output_pts`, handling dropped preroll buffers, split
    /// outputs, and rewritten or missing output timestamps.
    pub fn take(&mut self, output_pts: TimeDelta, output_duration: TimeDelta) -> TimeInfo {
        if self.entries.is_empty() {
            return TimeInfo {
                timestamp: output_pts,
                duration: output_duration,
                discard_padding: None,
            };
        }

        if !is_inf(output_pts) {
            // First try a presentation timestamp match across queued inputs
            // (handling dropped preroll buffers, non-monotonic timestamp
            // resets, and 1us rounding differences between rounded input
            // timestamps and truncated durations).
            let tolerance = microseconds(1);
            let matched = self.entries.iter().position(|entry| {
                !is_inf(entry.timestamp) && magnitude(entry.timestamp - output_pts) <= tolerance
            });
            if let Some(index) = matched {
                self.entries.drain(..index);
                let Some(info) = self.entries.pop_front() else {
                    // The index came from the queue, so this cannot happen.
                    return TimeInfo::default();
                };
                self.last_consumed_pts = Some(info.timestamp);
                return info;
            }

            // If the decoder split the previously consumed input packet into
            // multiple outputs whose midpoint still falls before the next
            // queued input, avoid consuming the next packet's discard
            // metadata. Checking the midpoint prevents slightly early
            // next-packet timestamps (e.g. 1ms-quantized WebM) from being
            // misclassified as split outputs.
            if let (Some(last), Some(front)) = (self.last_consumed_pts, self.entries.front()) {
                if !is_inf(output_duration)
                    && output_pts + tolerance >= last
                    && output_pts + div(output_duration, 2) < front.timestamp
                {
                    return TimeInfo {
                        timestamp: output_pts,
                        duration: output_duration,
                        discard_padding: None,
                    };
                }
            }
        }

        // Fall back to FIFO order for decoders that omit or rewrite output
        // timestamps.
        let Some(info) = self.entries.pop_front() else {
            return TimeInfo::default();
        };
        self.last_consumed_pts = if is_inf(info.timestamp) {
            None
        } else {
            Some(info.timestamp)
        };
        info
    }

    /// `TimeInfoQueue::Clear`.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.last_consumed_pts = None;
    }

    /// `TimeInfoQueue::empty`.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `TimeInfoQueue::size`.
    pub fn size(&self) -> usize {
        self.entries.len()
    }

    /// `TimeInfoQueue::front`.
    ///
    /// # Panics
    ///
    /// Panics when the queue is empty, as the C++ does.
    pub fn front(&self) -> &TimeInfo {
        self.entries
            .front()
            .expect("front() called on an empty TimeInfoQueue")
    }
}

/// The C++ `WarnOnNonMonotonicTimestamps`. It returns the amount by which the
/// timestamp went backwards, when the C++ would log a warning. The log line
/// itself is not ported.
fn warn_on_non_monotonic_timestamps(
    last_timestamp: TimeDelta,
    current_timestamp: TimeDelta,
) -> Option<TimeDelta> {
    if last_timestamp == NO_TIMESTAMP || last_timestamp <= current_timestamp {
        return None;
    }
    Some(current_timestamp - last_timestamp)
}

/// `AudioDiscardHelper`: manages timestamps and discard events around
/// decoding.
#[derive(Debug)]
pub struct AudioDiscardHelper {
    /// The sample rate of the decoded audio samples. Used by
    /// `time_delta_to_frames()` and the timestamp helper.
    sample_rate: i32,
    /// Some codecs output extra samples during the first decode. In order to
    /// trim DiscardPadding correctly the helper must know the offset into the
    /// decoded buffers at which real samples start.
    decoder_delay: usize,
    /// Used to regenerate sample accurate timestamps for decoded buffers. The
    /// timestamp of the first encoded buffer seen by `process_buffers()` is
    /// used as the base timestamp.
    timestamp_helper: AudioTimestampHelper,
    /// The number of frames to discard from the front of the next buffer. Can
    /// be set by `reset()` and added to by a front DiscardPadding larger than
    /// its associated buffer.
    discard_frames: usize,
    /// The last encoded buffer timestamp seen by `process_buffers()` or
    /// `NO_TIMESTAMP` if no buffers have been seen thus far.
    last_input_timestamp: TimeDelta,
    /// Certain codecs require two encoded buffers before they'll output the
    /// first decoded buffer. In this case DiscardPadding must be carried over
    /// from the previous encoded buffer. Set during construction.
    delayed_discard: bool,
    delayed_discard_padding: DiscardPadding,
    /// When `decoder_delay` > 0, the number of frames which should be
    /// discarded from the next buffer. The index at which to start discarding
    /// is calculated by subtracting this from `decoder_delay`.
    delayed_end_discard: usize,
}

impl AudioDiscardHelper {
    /// `AudioDiscardHelper::AudioDiscardHelper`.
    ///
    /// `sample_rate` is the sample rate of decoded data which will be handed
    /// into the `process_buffers()` call.
    ///
    /// `decoder_delay` is the number of frames a decoder will output before
    /// data corresponding to the first encoded buffer is output. Callers only
    /// need to specify this if the decoder inserts frames which have no
    /// corresponding encoded buffer.
    ///
    /// `delayed_discard` indicates that the codec requires two encoded buffers
    /// before the first decoded output buffer. Used only for vorbis currently.
    ///
    /// For example, most MP3 decoders will output 529 junk frames before the
    /// data corresponding to the first encoded buffer is output.
    pub fn new(sample_rate: i32, decoder_delay: usize, delayed_discard: bool) -> Self {
        debug_assert!(sample_rate > 0);
        Self {
            sample_rate,
            decoder_delay,
            timestamp_helper: AudioTimestampHelper::new(sample_rate),
            discard_frames: 0,
            last_input_timestamp: NO_TIMESTAMP,
            delayed_discard,
            delayed_discard_padding: (TimeDelta::ZERO, TimeDelta::ZERO),
            delayed_end_discard: 0,
        }
    }

    /// `AudioDiscardHelper::TimeDeltaToFrames`: converts a duration to a frame
    /// count at the sample rate of this helper. `duration` must not be
    /// negative. Infinity gives `usize::MAX`.
    pub fn time_delta_to_frames(&self, duration: TimeDelta) -> usize {
        debug_assert!(duration >= TimeDelta::ZERO);
        clamp_round_to_usize(duration.in_secs_f64() * f64::from(self.sample_rate))
    }

    /// `AudioDiscardHelper::Reset`: resets the internal state and indicates
    /// that `initial_discard` of the upcoming frames should be discarded.
    pub fn reset(&mut self, initial_discard: usize) {
        self.discard_frames = initial_discard;
        self.last_input_timestamp = NO_TIMESTAMP;
        self.timestamp_helper.reset();
        self.delayed_discard_padding = (TimeDelta::ZERO, TimeDelta::ZERO);
        self.delayed_end_discard = 0;
    }

    /// `AudioDiscardHelper::ProcessBuffers`: applies the discard padding from
    /// `time_info` along with any initial discards. `decoded_buffer` may be
    /// `None`. If so, the timestamp and duration are not set. Returns true if
    /// `decoded_buffer` exists after processing discard events. Returns false
    /// if `decoded_buffer` was `None`, is completely discarded, or a processing
    /// error occurs.
    ///
    /// If the helper is not `initialized()` the timestamp of the first
    /// `time_info` that yields decoded output will be used as the basis for all
    /// future timestamps set on decoded buffers. Negative timestamps are
    /// preserved; discarded frames (e.g. initial discard or front discard
    /// padding) will advance negative timestamps towards zero. If an initial
    /// buffer with a negative timestamp produces no decoded output, the
    /// timestamp helper is reset so that the dropped preroll buffer does not
    /// incorrectly anchor future timestamps.
    pub fn process_buffers(
        &mut self,
        time_info: &TimeInfo,
        decoded_buffer: Option<&mut AudioBuffer>,
    ) -> bool {
        debug_assert!(time_info.timestamp != NO_TIMESTAMP);

        // The C++ logs a debug warning for non-monotonic timestamps. Only a
        // warning, to allow chained OGG playback. The log is not ported.
        let _non_monotonic_by =
            warn_on_non_monotonic_timestamps(self.last_input_timestamp, time_info.timestamp);
        self.last_input_timestamp = time_info.timestamp;

        // If this is the first buffer seen, setup the timestamp helper.
        if !self.initialized() {
            self.timestamp_helper
                .set_base_timestamp(time_info.timestamp);
        }
        debug_assert!(self.initialized());

        let Some(decoded) = decoded_buffer else {
            // If there's a one buffer delay for decoding, we need to save it so
            // it can be processed with the next decoder buffer.
            if self.delayed_discard {
                self.delayed_discard_padding = time_info.discard_padding.unwrap_or_default();
            }

            // When we have a negative timestamp and a fully discarded buffer,
            // we reset the timestamp helper to avoid incorrectly pinning future
            // buffers. The first timestamp should be based on the first buffer
            // with actual output.
            if self.timestamp_helper.get_timestamp() < TimeDelta::ZERO {
                self.timestamp_helper.reset();
            }
            return false;
        };

        let original_frame_count = frames_of(decoded);

        // If there's a one buffer delay for decoding, pick up the last encoded
        // buffer's discard padding for processing with the current decoded
        // buffer.
        let mut current_discard_padding = time_info.discard_padding.unwrap_or_default();
        if self.delayed_discard {
            // For simplicity disallow cases where decoder delay is present
            // with delayed discard (no codecs at present). Doing so allows us
            // to avoid complexity around endpoint tracking when handling
            // complete buffer discards.
            debug_assert_eq!(self.decoder_delay, 0);
            std::mem::swap(
                &mut current_discard_padding,
                &mut self.delayed_discard_padding,
            );
        }

        if self.discard_frames > 0 {
            let decoded_frames = frames_of(decoded);
            let frames_to_discard = self.discard_frames.min(decoded_frames);
            self.discard_frames -= frames_to_discard;

            // In cases where our timestamp is negative, we need to adjust
            // forwards for the frames we end up discarding.
            if self.timestamp_helper.get_timestamp() < TimeDelta::ZERO {
                self.timestamp_helper
                    .add_frames(frames_to_i32(frames_to_discard));
            }

            // If everything would be discarded, indicate a new buffer is
            // required.
            if frames_to_discard == decoded_frames {
                // For simplicity, we just drop any discard padding if
                // `discard_frames` consumes the entire buffer.
                self.delayed_end_discard = 0;
                return false;
            }

            decoded.trim_start(frames_to_i32(frames_to_discard));
        }

        // Process any delayed end discard from the previous buffer.
        if self.delayed_end_discard > 0 {
            debug_assert!(self.decoder_delay > 0);
            debug_assert!(self.timestamp_helper.get_timestamp() >= TimeDelta::ZERO);
            debug_assert!(self.delayed_end_discard < self.decoder_delay);

            let decoded_frames = frames_of(decoded);
            let frames_discarded = original_frame_count.saturating_sub(decoded_frames);

            // Intersect the delayed end discard range with the remaining frames
            // in original (pre-trimmed) buffer coordinates:
            //
            //   0             frames_discarded                   original_frame_count
            //   |-- trimmed --|======== remaining frames ========|
            //           [------- delayed end discard -------)
            //           ^                                   ^
            //   decoder_delay - delayed_end_discard       decoder_delay
            //                 [------- intersection --------)
            //                 orig_start                    orig_end
            let orig_start = (self.decoder_delay - self.delayed_end_discard).max(frames_discarded);
            let orig_end = self.decoder_delay.min(original_frame_count);
            self.delayed_end_discard = 0;

            if orig_start < orig_end {
                let discard_start = orig_start - frames_discarded;
                let discard_end = orig_end - frames_discarded;
                let frames_to_discard = discard_end - discard_start;

                // If everything would be discarded, indicate a new buffer is
                // required.
                if frames_to_discard == decoded_frames {
                    return false;
                }

                decoded.trim_range(frames_to_i32(discard_start), frames_to_i32(discard_end));
            }
        }

        // Handle front discard padding.
        if is_positive(current_discard_padding.0) {
            let decoded_frames = frames_of(decoded);

            // If a complete buffer discard is requested and there's no decoder
            // delay, just discard all remaining frames from this buffer. With
            // decoder delay we have to estimate the correct number of frames to
            // discard based on the duration of the encoded buffer.
            let start_frames_to_discard = if current_discard_padding.0 == INFINITE_DURATION {
                if self.decoder_delay > 0
                    && is_positive(time_info.duration)
                    && !is_inf(time_info.duration)
                {
                    self.time_delta_to_frames(time_info.duration)
                } else {
                    decoded_frames
                }
            } else {
                self.time_delta_to_frames(current_discard_padding.0)
            };

            // Regardless of the timestamp on the encoded buffer, the
            // corresponding decoded output will appear `decoder_delay` frames
            // later.
            let mut discard_start = self.decoder_delay;
            if self.decoder_delay > 0 {
                // If we have a `decoder_delay` and have already discarded
                // frames from this buffer, the `discard_start` must be adjusted
                // by the number of frames already discarded.
                //
                // A carried over discard can be larger than `decoder_delay`
                // (e.g. a front discard larger than its buffer), in which case
                // the discard starts at the front of what's left.
                let frames_discarded_so_far =
                    original_frame_count.saturating_sub(frames_of(decoded));
                discard_start -= frames_discarded_so_far.min(self.decoder_delay);
            }

            // For simplicity require the start of the discard to be within the
            // current buffer. Doing so allows us avoid complexity around
            // tracking discards across buffers.
            if discard_start >= decoded_frames {
                // The C++ logs an error here: unsupported discard padding and
                // decoder delay mix.
                return false;
            }

            let frames_to_discard = start_frames_to_discard.min(decoded_frames - discard_start);

            // Carry over any frames which need to be discarded from the front
            // of the next buffer.
            debug_assert_eq!(self.discard_frames, 0);
            self.discard_frames = start_frames_to_discard - frames_to_discard;

            // In cases where our timestamp is negative, we need to adjust
            // forwards for the frames we end up discarding.
            if self.timestamp_helper.get_timestamp() < TimeDelta::ZERO {
                self.timestamp_helper
                    .add_frames(frames_to_i32(frames_to_discard));
            }

            // If everything would be discarded, indicate a new buffer is
            // required.
            if frames_to_discard == decoded_frames {
                // The buffer should not have been marked with end discard if
                // the front discard removes everything, though incorrect or
                // imprecise duration metadata, combined with various trimming
                // operations, might still have end discard marked here. For
                // simplicity, we do not carry over any such end discard for
                // handling later.
                return false;
            }

            decoded.trim_range(
                frames_to_i32(discard_start),
                frames_to_i32(discard_start + frames_to_discard),
            );
        } else {
            debug_assert!(is_zero(current_discard_padding.0));
        }

        // Handle end discard padding.
        if is_positive(current_discard_padding.1) {
            let decoded_frames = frames_of(decoded);
            let mut end_frames_to_discard = self.time_delta_to_frames(current_discard_padding.1);

            if self.decoder_delay > 0 {
                // Delayed end discard only works if the decoder delay is less
                // than a single buffer.
                if self.decoder_delay >= original_frame_count {
                    // The C++ logs an error here: invalid discard padding.
                    return false;
                }

                // If the discard is >= the decoder delay, trim everything we
                // can off the end of this buffer and the rest from the start of
                // the next. The front discard above may already have scheduled
                // a carry over into the next buffer; both refer to the same
                // leading frames, so keep the larger.
                if end_frames_to_discard >= self.decoder_delay {
                    self.discard_frames = self.discard_frames.max(self.decoder_delay);
                    end_frames_to_discard -= self.decoder_delay;
                } else {
                    debug_assert_eq!(self.delayed_end_discard, 0);
                    std::mem::swap(&mut self.delayed_end_discard, &mut end_frames_to_discard);
                }
            }

            if end_frames_to_discard > decoded_frames {
                // The C++ logs an error here: invalid discard padding.
                return false;
            }

            if end_frames_to_discard > 0 {
                // If everything would be discarded, indicate a new buffer is
                // required.
                if end_frames_to_discard == decoded_frames {
                    return false;
                }

                decoded.trim_end(frames_to_i32(end_frames_to_discard));
            }
        } else {
            debug_assert!(is_zero(current_discard_padding.1));
        }

        // Assign timestamp to the buffer.
        decoded.set_timestamp(self.timestamp_helper.get_timestamp());
        self.timestamp_helper
            .add_frames(frames_to_i32(frames_of(decoded)));
        true
    }

    /// `AudioDiscardHelper::initialized`: whether any buffers have been
    /// processed.
    pub fn initialized(&self) -> bool {
        self.timestamp_helper.base_timestamp().is_some()
    }

    /// `AudioDiscardHelper::decoder_delay`.
    pub fn decoder_delay(&self) -> usize {
        self.decoder_delay
    }
}

/// The frame count of a buffer as the `size_t` that the C++ uses. A decoded
/// buffer has a positive count.
fn frames_of(buffer: &AudioBuffer) -> usize {
    usize::try_from(buffer.frame_count()).unwrap_or(0)
}

#[cfg(test)]
#[path = "audio_discard_helper_tests.rs"]
mod tests;
