// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/sample_rates.h` and `.cc`.

/// `AudioSampleRate`: the sample rates, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AudioSampleRate {
    Hz8000 = 0,
    Hz16000 = 1,
    Hz32000 = 2,
    Hz48000 = 3,
    Hz96000 = 4,
    Hz11025 = 5,
    Hz22050 = 6,
    Hz44100 = 7,
    Hz88200 = 8,
    Hz176400 = 9,
    Hz192000 = 10,
    Hz24000 = 11,
    Hz384000 = 12,
    Hz768000 = 13,
}

/// `kAudioSampleRateMax`: the largest value ever reported.
pub const AUDIO_SAMPLE_RATE_MAX: AudioSampleRate = AudioSampleRate::Hz768000;

/// `ToAudioSampleRate`: converts a sample rate in Hz to its enum value. Returns
/// `None` for an unexpected rate. The C++ function writes the output only on
/// success, and here the `None` is returned instead.
pub fn to_audio_sample_rate(sample_rate: i32) -> Option<AudioSampleRate> {
    let rate = match sample_rate {
        8000 => AudioSampleRate::Hz8000,
        16000 => AudioSampleRate::Hz16000,
        24000 => AudioSampleRate::Hz24000,
        32000 => AudioSampleRate::Hz32000,
        48000 => AudioSampleRate::Hz48000,
        96000 => AudioSampleRate::Hz96000,
        11025 => AudioSampleRate::Hz11025,
        22050 => AudioSampleRate::Hz22050,
        44100 => AudioSampleRate::Hz44100,
        88200 => AudioSampleRate::Hz88200,
        176400 => AudioSampleRate::Hz176400,
        192000 => AudioSampleRate::Hz192000,
        384000 => AudioSampleRate::Hz384000,
        768000 => AudioSampleRate::Hz768000,
        _ => return None,
    };
    Some(rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_each_known_rate() {
        let rates = [
            (8000, AudioSampleRate::Hz8000),
            (16000, AudioSampleRate::Hz16000),
            (24000, AudioSampleRate::Hz24000),
            (32000, AudioSampleRate::Hz32000),
            (48000, AudioSampleRate::Hz48000),
            (96000, AudioSampleRate::Hz96000),
            (11025, AudioSampleRate::Hz11025),
            (22050, AudioSampleRate::Hz22050),
            (44100, AudioSampleRate::Hz44100),
            (88200, AudioSampleRate::Hz88200),
            (176400, AudioSampleRate::Hz176400),
            (192000, AudioSampleRate::Hz192000),
            (384000, AudioSampleRate::Hz384000),
            (768000, AudioSampleRate::Hz768000),
        ];
        for (rate, expected) in rates {
            assert_eq!(to_audio_sample_rate(rate), Some(expected));
        }
    }

    #[test]
    fn rejects_unexpected_rates() {
        assert_eq!(to_audio_sample_rate(0), None);
        assert_eq!(to_audio_sample_rate(-8000), None);
        assert_eq!(to_audio_sample_rate(8001), None);
        assert_eq!(to_audio_sample_rate(i32::MIN), None);
    }

    #[test]
    fn max_is_the_largest_value() {
        assert_eq!(AUDIO_SAMPLE_RATE_MAX as i32, 13);
        assert_eq!(to_audio_sample_rate(768000), Some(AUDIO_SAMPLE_RATE_MAX));
    }
}
