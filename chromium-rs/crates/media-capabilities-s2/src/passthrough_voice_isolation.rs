// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/webrtc/voice_isolation/passthrough_voice_isolation.{h,cc}`.

use chromium_base::time::TimeDelta;
use media_base_s14::voice_isolation_component::VoiceIsolationComponent;

/// `media::PassthroughVoiceIsolation`: a voice isolation component that copies
/// its input to its output and removes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassthroughVoiceIsolation {
    frame_size: usize,
    frames_per_second: usize,
}

impl PassthroughVoiceIsolation {
    /// `PassthroughVoiceIsolation::PassthroughVoiceIsolation`.
    pub fn new(frame_size: usize, frames_per_second: usize) -> Self {
        Self {
            frame_size,
            frames_per_second,
        }
    }
}

impl VoiceIsolationComponent for PassthroughVoiceIsolation {
    /// `PassthroughVoiceIsolation::ProcessAudio`. The input and the output must
    /// both have the frame size. Panics otherwise, as the C++ `CHECK_EQ`s do.
    /// Safe Rust cannot pass the same buffer as input and output, so callers
    /// that process in place in C++ pass a copy here.
    ///
    /// Returns `Some(0.0)`: passthrough adds no noise power.
    fn process_audio(&mut self, input: &[f32], output: &mut [f32]) -> Option<f64> {
        assert_eq!(input.len(), self.frame_size);
        assert_eq!(output.len(), self.frame_size);
        output.copy_from_slice(input);
        const ZERO_NOISE_POWER: f64 = 0.0;
        Some(ZERO_NOISE_POWER)
    }

    fn frame_size(&self) -> usize {
        self.frame_size
    }

    fn frames_per_second(&self) -> usize {
        self.frames_per_second
    }

    fn clear_buffers(&mut self) {}

    fn algorithmic_delay(&self) -> TimeDelta {
        TimeDelta::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correct_frame_size_and_delay() {
        let passthrough = PassthroughVoiceIsolation::new(480, 480);
        assert_eq!(passthrough.frame_size(), 480);
        assert_eq!(passthrough.frames_per_second(), 480);
        assert_eq!(passthrough.algorithmic_delay(), TimeDelta::ZERO);
    }

    #[test]
    fn process_audio_passthrough() {
        let mut passthrough = PassthroughVoiceIsolation::new(10, 160);
        let input = vec![1.0f32; 10];
        let mut output = vec![0.0f32; 10];
        const ZERO_NOISE_POWER: f64 = 0.0;
        assert_eq!(
            passthrough.process_audio(&input, &mut output),
            Some(ZERO_NOISE_POWER)
        );
        assert_eq!(output, input);
    }

    #[test]
    #[should_panic]
    fn process_audio_rejects_wrong_input_size() {
        let mut passthrough = PassthroughVoiceIsolation::new(10, 160);
        let input = vec![1.0f32; 9];
        let mut output = vec![0.0f32; 10];
        let _ = passthrough.process_audio(&input, &mut output);
    }
}
