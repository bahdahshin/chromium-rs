// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_processing.h` and `.cc`.
//!
//! The `voice_isolation` field is part of the struct in every build, as the
//! struct is a plain value. It is compared and printed only when the build flag
//! `CHROME_WIDE_ECHO_CANCELLATION` is on, as in the C++ code. That flag is off
//! on Linux, and the value is taken from `media-base-s2`.

use media_base_s2::media_switches::BUILD_CHROME_WIDE_ECHO_CANCELLATION;

/// `AudioProcessingSettings`: the software audio effects that are applied to
/// the microphone capture. A system or hardware effect that replaces one of
/// them turns the corresponding field off.
#[derive(Clone, Copy, Debug)]
pub struct AudioProcessingSettings {
    pub echo_cancellation: bool,
    pub noise_suppression: bool,
    pub automatic_gain_control: bool,
    /// Whether the processing keeps multi-channel input audio.
    pub multi_channel_capture_processing: bool,
    /// Whether a system loopback stream is the echo cancellation reference.
    pub use_loopback_aec_reference: bool,
    /// Whether voice isolation is applied. Only meaningful when the
    /// `CHROME_WIDE_ECHO_CANCELLATION` build flag is on.
    pub voice_isolation: bool,
}

impl Default for AudioProcessingSettings {
    /// The C++ member initializers.
    fn default() -> Self {
        Self {
            echo_cancellation: true,
            noise_suppression: true,
            automatic_gain_control: true,
            multi_channel_capture_processing: true,
            use_loopback_aec_reference: false,
            voice_isolation: false,
        }
    }
}

impl PartialEq for AudioProcessingSettings {
    /// `operator==`. The voice isolation is compared only with the build flag.
    fn eq(&self, b: &Self) -> bool {
        let mut equal = self.echo_cancellation == b.echo_cancellation
            && self.noise_suppression == b.noise_suppression
            && self.automatic_gain_control == b.automatic_gain_control
            && self.multi_channel_capture_processing == b.multi_channel_capture_processing
            && self.use_loopback_aec_reference == b.use_loopback_aec_reference;
        if BUILD_CHROME_WIDE_ECHO_CANCELLATION {
            equal = equal && self.voice_isolation == b.voice_isolation;
        }
        equal
    }
}

impl Eq for AudioProcessingSettings {}

impl AudioProcessingSettings {
    /// `NeedWebrtcAudioProcessing`. This is the branch of the build that is not
    /// iOS, which is the one this port covers.
    pub fn need_webrtc_audio_processing(&self) -> bool {
        if self.echo_cancellation || self.automatic_gain_control {
            return true;
        }
        if BUILD_CHROME_WIDE_ECHO_CANCELLATION && self.voice_isolation {
            return true;
        }
        self.noise_suppression
    }

    /// `ToString`: the settings for logging, such as
    /// `aec: yes, ns: yes, gain control: yes, ...`.
    pub fn to_string_for_log(&self) -> String {
        let yes_no = |b: bool| if b { "yes" } else { "no" };
        let mut text = format!(
            "aec: {}, ns: {}, gain control: {}, multichannel capture processing: {}, loopback aec: {}",
            yes_no(self.echo_cancellation),
            yes_no(self.noise_suppression),
            yes_no(self.automatic_gain_control),
            yes_no(self.multi_channel_capture_processing),
            yes_no(self.use_loopback_aec_reference),
        );
        if BUILD_CHROME_WIDE_ECHO_CANCELLATION {
            text.push_str(", voice isolation: ");
            text.push_str(yes_no(self.voice_isolation));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_initializers() {
        let settings = AudioProcessingSettings::default();
        assert!(settings.echo_cancellation);
        assert!(settings.noise_suppression);
        assert!(settings.automatic_gain_control);
        assert!(settings.multi_channel_capture_processing);
        assert!(!settings.use_loopback_aec_reference);
        assert!(!settings.voice_isolation);
    }

    #[test]
    fn equality_compares_each_effect() {
        let base = AudioProcessingSettings::default();
        assert_eq!(base, AudioProcessingSettings::default());
        let mut other = base;
        other.echo_cancellation = false;
        assert_ne!(base, other);
        let mut other = base;
        other.noise_suppression = false;
        assert_ne!(base, other);
        let mut other = base;
        other.automatic_gain_control = false;
        assert_ne!(base, other);
        let mut other = base;
        other.multi_channel_capture_processing = false;
        assert_ne!(base, other);
        let mut other = base;
        other.use_loopback_aec_reference = true;
        assert_ne!(base, other);
    }

    #[test]
    fn need_webrtc_audio_processing_follows_the_cpp_rules() {
        let mut settings = AudioProcessingSettings::default();
        assert!(settings.need_webrtc_audio_processing());

        settings.echo_cancellation = false;
        settings.automatic_gain_control = false;
        // Only noise suppression is left.
        assert!(settings.need_webrtc_audio_processing());

        settings.noise_suppression = false;
        assert!(!settings.need_webrtc_audio_processing());
    }

    #[test]
    fn to_string_lists_each_setting() {
        let settings = AudioProcessingSettings::default();
        let text = settings.to_string_for_log();
        assert!(text.starts_with(
            "aec: yes, ns: yes, gain control: yes, multichannel capture processing: yes, loopback aec: no"
        ));
        assert_eq!(
            text.contains("voice isolation"),
            BUILD_CHROME_WIDE_ECHO_CANCELLATION
        );
    }
}
