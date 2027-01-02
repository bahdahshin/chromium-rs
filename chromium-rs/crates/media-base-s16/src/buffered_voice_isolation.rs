// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/webrtc/voice_isolation/buffered_voice_isolation.h` and `.cc`.
//!
//! `BufferedVoiceIsolation` wraps two consecutive external calls into one call
//! to an internal `VoiceIsolationComponent`, by buffering the input between
//! calls. Compared to the internal component, `frame_size()` is halved and
//! `frames_per_second()` is doubled.
//!
//! The output of call k corresponds to the input of call k-1, and the first
//! call after construction or `clear_buffers()` outputs silence.
//!
//! The C++ `ProcessAudio` accepts the same buffer as input and output. That is
//! `process_audio_in_place` here, since Rust does not alias `&[f32]` and
//! `&mut [f32]`.

use chromium_base::time::TimeDelta;
use media_base_s14::voice_isolation_component::VoiceIsolationComponent;

/// Number of external frames combined into one internal frame.
pub const NUM_BUFFERED_FRAMES: usize = 2;

/// Which half of the internal frame the next external call fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HalfFrame {
    First,
    Second,
}

/// Wraps two consecutive external calls into a single call to the internal
/// `VoiceIsolationComponent`.
pub struct BufferedVoiceIsolation {
    internal_voice_isolation: Box<dyn VoiceIsolationComponent>,
    internal_input: Vec<f32>,
    internal_output: Vec<f32>,
    frame_size: usize,
    frames_per_second: usize,
    next_half: HalfFrame,
    last_noise_power: Option<f64>,
}

impl BufferedVoiceIsolation {
    /// Wraps `internal_voice_isolation`. The internal frame size must be
    /// positive and a multiple of [`NUM_BUFFERED_FRAMES`], and its rate must be
    /// positive.
    ///
    /// # Panics
    ///
    /// Panics when `internal_voice_isolation` is `None`, or when its frame size
    /// or frame rate is not valid, as the C++ CHECKs do.
    pub fn new(internal_voice_isolation: Option<Box<dyn VoiceIsolationComponent>>) -> Self {
        let internal_voice_isolation =
            internal_voice_isolation.expect("BufferedVoiceIsolation needs an internal component");
        let internal_frame_size = internal_voice_isolation.frame_size();
        assert!(internal_frame_size > 0);
        assert_eq!(internal_frame_size % NUM_BUFFERED_FRAMES, 0);
        assert!(internal_voice_isolation.frames_per_second() > 0);
        let frames_per_second = internal_voice_isolation.frames_per_second() * NUM_BUFFERED_FRAMES;
        Self {
            internal_voice_isolation,
            internal_input: vec![0.0; internal_frame_size],
            internal_output: vec![0.0; internal_frame_size],
            frame_size: internal_frame_size / NUM_BUFFERED_FRAMES,
            frames_per_second,
            next_half: HalfFrame::First,
            last_noise_power: None,
        }
    }

    /// Stores `input` in its half of the internal frame. Once both halves are
    /// buffered, runs the internal component on the full frame. Returns whether
    /// `input` was the first half.
    fn push_input(&mut self, input: &[f32]) -> bool {
        let is_first_half = self.next_half == HalfFrame::First;
        let frame_size = self.frame_size;

        // Store the new input in its half of the internal frame.
        let input_offset = if is_first_half { 0 } else { frame_size };
        self.internal_input[input_offset..input_offset + frame_size].copy_from_slice(input);

        // Once both halves are buffered, run the internal component on the full
        // frame. `last_noise_power` is updated on every second call, held across
        // the following first-half call, and starts as `None` after construction
        // or `clear_buffers`.
        if !is_first_half {
            self.last_noise_power = self
                .internal_voice_isolation
                .process_audio(&self.internal_input, &mut self.internal_output);
        }
        is_first_half
    }

    /// Writes the half of the internal output that is one external frame behind
    /// the input to `output`, and moves to the other half. Returns the noise
    /// power of the last internal call.
    fn pop_output(&mut self, is_first_half: bool, output: &mut [f32]) -> Option<f64> {
        let frame_size = self.frame_size;
        // The second half of the previous internal output, or the first half of
        // the new one.
        let output_offset = if is_first_half { frame_size } else { 0 };
        output.copy_from_slice(&self.internal_output[output_offset..output_offset + frame_size]);
        self.next_half = if is_first_half {
            HalfFrame::Second
        } else {
            HalfFrame::First
        };
        self.last_noise_power
    }

    /// `ProcessAudio` with the same buffer as input and output. The input is
    /// read before the output is written.
    ///
    /// # Panics
    ///
    /// Panics when `samples` does not hold [`VoiceIsolationComponent::frame_size`]
    /// samples, as the C++ CHECK does.
    pub fn process_audio_in_place(&mut self, samples: &mut [f32]) -> Option<f64> {
        assert_eq!(samples.len(), self.frame_size);
        let is_first_half = self.push_input(samples);
        self.pop_output(is_first_half, samples)
    }
}

impl VoiceIsolationComponent for BufferedVoiceIsolation {
    fn process_audio(&mut self, input: &[f32], output: &mut [f32]) -> Option<f64> {
        assert_eq!(input.len(), self.frame_size);
        assert_eq!(output.len(), self.frame_size);
        let is_first_half = self.push_input(input);
        self.pop_output(is_first_half, output)
    }

    fn frame_size(&self) -> usize {
        self.frame_size
    }

    fn frames_per_second(&self) -> usize {
        self.frames_per_second
    }

    fn clear_buffers(&mut self) {
        // Restart at the first half and drop the buffered audio.
        self.next_half = HalfFrame::First;
        self.last_noise_power = None;
        self.internal_input.fill(0.0);
        self.internal_output.fill(0.0);
        self.internal_voice_isolation.clear_buffers();
    }

    fn algorithmic_delay(&self) -> TimeDelta {
        // The output of each call is the input of the previous call, so the
        // buffering adds one external frame on top of the internal delay.
        let frame_duration = TimeDelta::from_micros(1_000_000 / self.frames_per_second as i64);
        self.internal_voice_isolation.algorithmic_delay() + frame_duration
    }
}

#[cfg(test)]
#[path = "buffered_voice_isolation_tests.rs"]
mod tests;
