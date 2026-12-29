// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/audio_volume_filter.{h,cc}`: scales the samples of
//! a 16-bit audio packet by the volume of the audio source, and reports
//! whether the packet has sound in it.
//!
//! Differences from the C++:
//! - The C++ class is abstract, with the virtual `GetAudioLevel()`. Here
//!   [`AudioVolumeFilter`] is generic over the source, which implements
//!   [`AudioLevelSource`]. The source is the subclass.
//! - `Apply` takes the samples as `i16`. The silence detector checks their
//!   bytes, so a native-endian copy of the samples is made for it.
//! - The product of a sample and the level is computed with wrapping, and
//!   the result is truncated to 16 bits, as the C++ assignment is.

use remoting_host_s2::audio_silence_detector::AudioSilenceDetector;

/// `AudioVolumeFilter::GetAudioLevel`: a volume in [0, 1].
pub trait AudioLevelSource {
    /// Returns the volume level in [0, 1]. Sample values are multiplied by it
    /// to apply the volume.
    fn get_audio_level(&mut self) -> f32;
}

/// `remoting::AudioVolumeFilter`.
pub struct AudioVolumeFilter<S> {
    /// `silence_detector_`.
    silence_detector: AudioSilenceDetector,
    /// The source of the volume, which is the subclass of the C++ class.
    source: S,
}

impl<S: AudioLevelSource> AudioVolumeFilter<S> {
    /// `AudioVolumeFilter(int silence_threshold)`. See `AudioSilenceDetector`
    /// for the meaning of `silence_threshold`.
    pub fn new(silence_threshold: i32, source: S) -> Self {
        Self {
            silence_detector: AudioSilenceDetector::new(silence_threshold),
            source,
        }
    }

    /// The source of the volume.
    pub fn source(&self) -> &S {
        &self.source
    }

    /// The source of the volume, to change it.
    pub fn source_mut(&mut self) -> &mut S {
        &mut self.source
    }

    /// `AudioVolumeFilter::Apply`. Adjusts the samples in `data`, which holds
    /// `frames * channels` samples. Returns false, and leaves the samples as
    /// they are, if the samples are silent, if the level is 0, or if `data` is
    /// empty. A level of 1 returns true without changing the samples.
    pub fn apply(&mut self, data: &mut [i16]) -> bool {
        if data.is_empty() {
            return false;
        }

        let bytes: Vec<u8> = data
            .iter()
            .flat_map(|sample| sample.to_ne_bytes())
            .collect();
        if self.silence_detector.is_silence(&bytes) {
            return false;
        }

        let level = self.source.get_audio_level();
        if level == 0.0 {
            return false;
        }

        if level == 1.0 {
            return true;
        }

        let level_int = (level * 65536.0) as i32;
        for sample in data.iter_mut() {
            *sample = (i32::from(*sample).wrapping_mul(level_int) >> 16) as i16;
        }

        true
    }

    /// `AudioVolumeFilter::Initialize`. Sets the sampling rate and the channels.
    pub fn initialize(&mut self, sampling_rate: i32, channels: i32) {
        self.silence_detector.reset(sampling_rate, channels);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FakeAudioVolumeFilter`: a source with a fixed level.
    struct FakeLevel {
        level: f32,
    }

    impl AudioLevelSource for FakeLevel {
        fn get_audio_level(&mut self) -> f32 {
            self.level
        }
    }

    fn filter(level: f32) -> AudioVolumeFilter<FakeLevel> {
        AudioVolumeFilter::new(0, FakeLevel { level })
    }

    #[test]
    fn two_channels() {
        let mut samples: [i16; 20] = [1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10];
        let mut filter = filter(0.5);
        filter.initialize(9, 2);
        // After applying the volume, the samples still pass the silence
        // detector, so apply() returns true.
        assert!(filter.apply(&mut samples));
    }

    #[test]
    fn three_channels() {
        let mut samples: [i16; 21] = [
            1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11,
        ];
        let mut filter = filter(0.5);
        filter.initialize(6, 3);
        assert!(filter.apply(&mut samples));
    }

    #[test]
    fn silent_samples() {
        let mut samples = [0_i16; 20];
        let mut filter = filter(0.5);
        filter.initialize(9, 2);
        assert!(!filter.apply(&mut samples));
    }

    #[test]
    fn audio_level_0() {
        let mut samples: [i16; 20] = [1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10];
        let mut filter = filter(0.0);
        filter.initialize(9, 2);
        assert!(!filter.apply(&mut samples));
    }

    #[test]
    fn silent_after_applying() {
        let mut samples = [1_i16; 20];
        let mut filter = filter(0.9);
        filter.initialize(9, 2);
        assert!(filter.apply(&mut samples));
    }

    #[test]
    fn empty_data_is_not_applied() {
        let mut samples: [i16; 0] = [];
        let mut filter = filter(0.5);
        filter.initialize(9, 2);
        assert!(!filter.apply(&mut samples));
    }

    #[test]
    fn level_1_keeps_the_samples() {
        let mut samples = [100_i16, -200, 300, 400];
        let mut filter = filter(1.0);
        filter.initialize(8000, 1);
        assert!(filter.apply(&mut samples));
        assert_eq!(samples, [100, -200, 300, 400]);
    }

    #[test]
    fn scales_each_sample_by_the_level() {
        let mut samples = [1000_i16, -1000, 2000, -2000];
        let mut filter = filter(0.5);
        filter.initialize(8000, 1);
        assert!(filter.apply(&mut samples));
        assert_eq!(samples, [500, -500, 1000, -1000]);
    }
}
