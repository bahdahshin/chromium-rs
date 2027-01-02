// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_limiter.h` and `.cc`.
//!
//! `AudioLimiter` reduces the gain of its input so that the output stays in
//! the [-1.0, 1.0] range. It delays the output by its attack time, which is
//! the look-ahead that makes the gain changes smooth.
//!
//! The C++ writes into output memory that the caller owns. Here the caller
//! hands over one `Vec<u8>` per channel, holding native-endian `f32` samples,
//! and gets the channels back in the callback once they are full.

use std::collections::VecDeque;

use chromium_base::time::TimeDelta;
use media_base_s1::audio_bus::AudioBus;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;

use crate::moving_window::MovingMax;

/// Chosen to be responsive, while not introducing too much distortion.
const ATTACK_TIME: TimeDelta = TimeDelta::from_millis(5);
const RELEASE_TIME: TimeDelta = TimeDelta::from_millis(50);

/// Do not leave any headroom, only start limiting above 0dbfs.
const THRESHOLD: f64 = 1.0;

/// Bytes of one output sample.
const SAMPLE_SIZE: usize = std::mem::size_of::<f32>();

/// The output memory of one limiter call: one byte buffer per channel.
///
/// Every buffer holds `num_frames` native-endian `f32` samples.
pub type OutputChannels = Vec<Vec<u8>>;

/// Called with the output channels, once all of them are written.
pub type OutputFilledCb = Box<dyn FnOnce(OutputChannels)>;

/// Output memory that is waiting to be filled, with its callback.
struct PendingOutput {
    channels: OutputChannels,
    // Number of frames each channel must hold.
    frames_total: usize,
    // Number of frames already written to each channel.
    frames_written: usize,
    on_filled_callback: OutputFilledCb,
}

/// Simple limiter which reduces gain from an input in order to prevent the
/// output from exceeding the [-1.0, 1.0] range. This limiter uses a fixed
/// attack and release, a hard knee, and a "1 : infinity" gain reduction ratio.
/// It incurs a delay of 5ms, which is used to "look ahead" and to smooth gain
/// changes.
///
/// `flush` must be called for the last inputs to be written out. The limiter
/// cannot be used after that point.
///
/// The gain reduction is "linked" across channels. One very loud channel will
/// result in all channels being compressed equally.
///
/// All outputs are clamped to [-1.0, 1.0], post gain reduction.
pub struct AudioLimiter {
    channels: i32,
    // Number of frames over which the limiter ramps its gain reduction up: 5ms
    // of frames.
    attack_frames: usize,
    // Coefficients of the gain smoothing. After `attack_frames` (or
    // `release_frames`) frames, `smoothed_gain` is 90% of the way towards
    // `target_gain`.
    attack_constant: f64,
    release_constant: f64,
    // Absolute maximum of the last `attack_frames` frames.
    moving_max: MovingMax<f32>,
    // Interleaved input waiting to be written to output.
    delayed_interleaved_input: VecDeque<f32>,
    // Number of frames to run before starting to write to output.
    initial_output_delay_in_frames: usize,
    // Output memory waiting to be written to, oldest first.
    outputs: VecDeque<PendingOutput>,
    // The gain towards which `smoothed_gain` converges.
    target_gain: f64,
    // The gradually changing gain which is applied to the input.
    smoothed_gain: f64,
    was_flushed: bool,
}

impl AudioLimiter {
    /// Creates a limiter for `channels` channels at `sample_rate` Hz.
    ///
    /// # Panics
    ///
    /// Panics when `sample_rate` or `channels` is zero, or when `channels` is
    /// negative, or when `sample_rate` is so low that the attack time has no
    /// frame.
    pub fn new(sample_rate: i32, channels: i32) -> Self {
        assert!(sample_rate != 0, "AudioLimiter needs a sample rate");
        assert!(channels > 0, "AudioLimiter needs channels");
        let attack_frames = frames_of(ATTACK_TIME, sample_rate);
        let release_frames = frames_of(RELEASE_TIME, sample_rate);
        Self {
            channels,
            attack_frames,
            attack_constant: if attack_frames != 0 {
                0.1f64.powf(1.0 / attack_frames as f64)
            } else {
                0.0
            },
            release_constant: if release_frames != 0 {
                0.1f64.powf(1.0 / release_frames as f64)
            } else {
                0.0
            },
            moving_max: MovingMax::new(attack_frames),
            delayed_interleaved_input: VecDeque::new(),
            initial_output_delay_in_frames: attack_frames,
            outputs: VecDeque::new(),
            target_gain: 1.0,
            smoothed_gain: 1.0,
            was_flushed: false,
        }
    }

    /// Fills `output_channels` with the gain adjusted values from `input`,
    /// reducing gain when necessary so output samples fit into the [-1.0, 1.0]
    /// range. `on_output_filled_cb` is run with the channels during a future
    /// call to `limit_peaks` or `flush`, once `attack_frames` more frames have
    /// been processed and the channels are full.
    ///
    /// # Panics
    ///
    /// Panics after `flush`, or when the channel count or the size of the
    /// output does not match the input, as the C++ `CHECK`s do.
    pub fn limit_peaks(
        &mut self,
        input: &AudioBus<'_>,
        output_channels: OutputChannels,
        on_output_filled_cb: OutputFilledCb,
    ) {
        self.limit_peaks_partial(input, input.frames(), output_channels, on_output_filled_cb);
    }

    /// Same as [`AudioLimiter::limit_peaks`], but only pushes in the first
    /// `num_frames` frames from `input`. Each channel of `output_channels`
    /// must hold exactly `num_frames` frames.
    ///
    /// # Panics
    ///
    /// Panics after `flush`, or when `num_frames` is not in
    /// `1..=input.frames()`, or when the channels do not match, as the C++
    /// `CHECK`s do.
    pub fn limit_peaks_partial(
        &mut self,
        input: &AudioBus<'_>,
        num_frames: i32,
        output_channels: OutputChannels,
        on_output_filled_cb: OutputFilledCb,
    ) {
        assert!(!self.was_flushed, "AudioLimiter used after flush");
        assert!(num_frames > 0);
        assert!(num_frames <= input.frames());
        assert_eq!(input.channels(), self.channels);
        assert_eq!(output_channels.len(), input.channels() as usize);
        let num_frames_usize = num_frames as usize;
        for channel in &output_channels {
            assert_eq!(channel.len(), num_frames_usize * SAMPLE_SIZE);
        }

        self.outputs.push_back(PendingOutput {
            channels: output_channels,
            frames_total: num_frames_usize,
            frames_written: 0,
            on_filled_callback: on_output_filled_cb,
        });

        self.feed_input(input, num_frames);
    }

    /// Feeds in silence to force the remaining input data to be written out.
    /// Can only be called once, after which the limiter cannot be re-used.
    ///
    /// # Panics
    ///
    /// Panics when called twice.
    pub fn flush(&mut self) {
        assert!(!self.was_flushed, "AudioLimiter flushed twice");

        // Feed in silence to make sure every pending input is written out.
        let silence = vec![0.0f32; self.attack_frames * self.channels as usize];
        self.feed_interleaved(silence, self.attack_frames);

        // All outputs should have been filled.
        assert!(self.outputs.is_empty());

        self.was_flushed = true;
    }

    /// Interleaves the first `num_frames` frames of `input`, and feeds them in.
    fn feed_input(&mut self, input: &AudioBus<'_>, num_frames: i32) {
        assert_eq!(input.channels(), self.channels);

        let channels = self.channels as usize;
        let frames = num_frames as usize;
        let mut interleaved_input = vec![0.0f32; frames * channels];
        for ch in 0..channels {
            let samples = input.channel(ch as i32);
            for (frame, &sample) in samples[..frames].iter().enumerate() {
                interleaved_input[frame * channels + ch] = sample;
            }
        }

        self.feed_interleaved(interleaved_input, frames);
    }

    /// Feeds `num_frames` interleaved frames through the limiter.
    fn feed_interleaved(&mut self, mut interleaved_input: Vec<f32>, num_frames: usize) {
        let frame_size = self.channels as usize;
        assert_eq!(interleaved_input.len(), num_frames * frame_size);

        // Sanitize the input: NaN and infinite values become silence.
        for sample in &mut interleaved_input {
            if sample.is_nan() || sample.is_infinite() {
                *sample = 0.0;
            }
        }

        self.delayed_interleaved_input
            .extend(interleaved_input.iter().copied());

        for frame_data in interleaved_input.chunks_exact(frame_size) {
            // Use a floor of `THRESHOLD`. This limits churn in `moving_max` and
            // skips gain calculations for small samples.
            let mut max_sample_for_frame = THRESHOLD as f32;
            for &sample in frame_data {
                let magnitude = sample.abs();
                max_sample_for_frame = if magnitude < max_sample_for_frame {
                    max_sample_for_frame
                } else {
                    magnitude
                };
            }

            self.moving_max.add_sample(max_sample_for_frame);

            self.update_gain(self.moving_max.max());

            self.write_limited_frame_to_output();
        }

        // Never more than `attack_frames` frames are left. Extra frames have
        // been written to output.
        assert!(self.delayed_interleaved_input.len() <= frame_size * self.attack_frames);
    }

    /// Updates `target_gain` and `smoothed_gain`.
    fn update_gain(&mut self, current_maximum: f32) {
        let mut gain = 1.0f64;
        if f64::from(current_maximum) > THRESHOLD {
            gain = THRESHOLD / f64::from(current_maximum);
        }

        if gain < self.smoothed_gain {
            // The attack portion. The smoothing function and `attack_constant`
            // are chosen such that, after `attack_frames` frames, `smoothed_gain`
            // is 90% closer to `target_gain`. Solving for the target that makes
            // `smoothed_gain` equal to `gain` when a maximum needs to be written
            // out gives:
            //
            //     target_gain = 10/9 * (gain - 1/10 * smoothed_gain)
            const ONE_TENTH: f64 = 1.0 / 10.0;
            const TEN_NINTHS: f64 = 10.0 / 9.0;
            let target_gain = TEN_NINTHS * (gain - ONE_TENTH * self.smoothed_gain);
            // std::min(target_gain_, target_gain)
            self.target_gain = if target_gain < self.target_gain {
                target_gain
            } else {
                self.target_gain
            };
        } else {
            self.target_gain = gain;
        }

        // Gain smoothing.
        if self.target_gain < self.smoothed_gain {
            // Attack portion.
            self.smoothed_gain =
                self.attack_constant * (self.smoothed_gain - self.target_gain) + self.target_gain;

            // Don't overshoot gain reduction: std::max(smoothed_gain_, gain).
            if self.smoothed_gain < gain {
                self.smoothed_gain = gain;
            }
        } else {
            // Release portion.
            self.smoothed_gain =
                self.release_constant * (self.smoothed_gain - self.target_gain) + self.target_gain;
        }

        // A gain above 1.0 would be an expander, not a limiter.
        assert!(self.smoothed_gain <= 1.0);
    }

    /// Writes the first frame of `delayed_interleaved_input` to the front of
    /// `outputs`, after adjusting it by `smoothed_gain`.
    fn write_limited_frame_to_output(&mut self) {
        if self.initial_output_delay_in_frames > 0 {
            // Delay writing the first frames to output. This accumulates
            // `attack_frames` frames, and is the look-ahead of the limiter.
            self.initial_output_delay_in_frames -= 1;
            return;
        }

        assert!(!self.outputs.is_empty());

        // The input queue holds more than `attack_frames` frames. One extra
        // frame is written to output below.
        assert!(self.delayed_interleaved_input.len() > self.channels as usize * self.attack_frames);

        let channels = self.channels as usize;
        let smoothed_gain = self.smoothed_gain;
        let delayed = &mut self.delayed_interleaved_input;
        let Some(front) = self.outputs.front_mut() else {
            panic!("AudioLimiter: no pending output");
        };
        assert!(!front.channels.is_empty());
        assert!(!front.channels[0].is_empty());

        let byte_offset = front.frames_written * SAMPLE_SIZE;
        for channel in front.channels.iter_mut().take(channels) {
            let sample = delayed.pop_front().unwrap_or(0.0);
            let value = if smoothed_gain < 1.0 {
                // Apply gain reduction.
                (f64::from(sample) * smoothed_gain) as f32
            } else {
                // Passthrough.
                sample
            };
            channel[byte_offset..byte_offset + SAMPLE_SIZE].copy_from_slice(&value.to_ne_bytes());
        }
        front.frames_written += 1;

        // Notify the owner that this output is filled completely.
        if front.frames_written == front.frames_total {
            if let Some(done) = self.outputs.pop_front() {
                (done.on_filled_callback)(done.channels);
            }
        }
    }
}

/// The number of frames in `time` at `sample_rate`, as the C++ constructor
/// computes it with `AudioTimestampHelper::TimeToFrames`.
fn frames_of(time: TimeDelta, sample_rate: i32) -> usize {
    usize::try_from(AudioTimestampHelper::time_to_frames(
        time,
        f64::from(sample_rate),
    ))
    .unwrap_or(0)
}

#[cfg(test)]
#[path = "audio_limiter_tests.rs"]
mod tests;
