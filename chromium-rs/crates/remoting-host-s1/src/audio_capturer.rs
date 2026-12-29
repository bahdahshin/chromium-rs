// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Captures the audio of the desktop. Ports `remoting/host/audio_capturer.{h,cc}`.

use chromium_proto::remoting::proto::audio::AudioPacket_SamplingRate;
use remoting_base_s2::protocol::audio_source::AudioSource;

use crate::base::desktop_environment_options::AudioPlaybackMode;

/// `AudioCapturer`.
pub trait AudioCapturer: AudioSource {
    /// For platforms that support it (currently ChromeOS), sets where audio is
    /// played during the session. The default does nothing, as the C++ does
    /// after `NOTIMPLEMENTED()`.
    fn set_audio_playback_mode(&mut self, _mode: AudioPlaybackMode) {}
}

impl dyn AudioCapturer {
    /// `AudioCapturer::IsValidSampleRate`: 44100 and 48000 Hz are valid.
    pub fn is_valid_sample_rate(sample_rate: i32) -> bool {
        sample_rate == AudioPacket_SamplingRate::SAMPLING_RATE_44100.0
            || sample_rate == AudioPacket_SamplingRate::SAMPLING_RATE_48000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_sample_rates() {
        assert!(<dyn AudioCapturer>::is_valid_sample_rate(44100));
        assert!(<dyn AudioCapturer>::is_valid_sample_rate(48000));
        assert!(!<dyn AudioCapturer>::is_valid_sample_rate(0));
        assert!(!<dyn AudioCapturer>::is_valid_sample_rate(22050));
    }
}
