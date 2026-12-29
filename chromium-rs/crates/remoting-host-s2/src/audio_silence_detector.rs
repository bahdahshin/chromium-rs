// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/audio_silence_detector.{h,cc}`.

/// Silence period threshold in seconds. Silence intervals shorter than this
/// value are still encoded and sent to the client, so that playback is not
/// disrupted by dropping them.
const SILENCE_PERIOD_THRESHOLD_SECONDS: i32 = 1;

/// Helper used in audio capturers to detect and drop silent audio packets.
#[derive(Debug)]
pub struct AudioSilenceDetector {
    /// Maximum absolute sample value that should still be considered silence.
    threshold: i32,
    /// Silence period threshold in samples.
    silence_length_max: i32,
    /// Lengths of the current silence period in samples.
    silence_length: i32,
    /// The count of channels.
    channels: i32,
}

impl AudioSilenceDetector {
    /// `threshold` is the maximum absolute sample value that should still be
    /// considered silence.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `threshold` is negative (`DCHECK_GE`).
    pub fn new(threshold: i32) -> Self {
        debug_assert!(threshold >= 0);
        Self {
            threshold,
            silence_length_max: 0,
            silence_length: 0,
            channels: 0,
        }
    }

    /// Sets the sampling rate and the number of channels.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `sampling_rate` or `channels` is not positive
    /// (`DCHECK_GT`).
    pub fn reset(&mut self, sampling_rate: i32, channels: i32) {
        debug_assert!(sampling_rate > 0);
        debug_assert!(channels > 0);
        self.silence_length = 0;
        self.silence_length_max = sampling_rate
            .wrapping_mul(channels)
            .wrapping_mul(SILENCE_PERIOD_THRESHOLD_SECONDS);
        self.channels = channels;
    }

    /// Must be called for each new chunk of data. `samples` holds
    /// `frames * channels` total samples as native-endian 16-bit values. Returns
    /// true if the given packet is considered silence and should be dropped.
    ///
    /// # Panics
    ///
    /// Panics if the length of `samples` is not a multiple of two bytes
    /// (`CHECK_EQ`).
    pub fn is_silence(&mut self, samples: &[u8]) -> bool {
        assert_eq!(samples.len() % std::mem::size_of::<i16>(), 0);
        let silent_packet = samples
            .chunks_exact(std::mem::size_of::<i16>())
            .map(|bytes| i16::from_ne_bytes([bytes[0], bytes[1]]))
            .all(|sample| i32::from(sample).abs() <= self.threshold);

        if !silent_packet {
            self.silence_length = 0;
            return false;
        }

        // The C++ adds a size_t to an int and stores the result in the int, so
        // the sum wraps to 32 bits.
        self.silence_length = self.silence_length.wrapping_add(samples.len() as i32);
        self.silence_length > self.silence_length_max
    }

    /// The count of channels received from the last `reset()`.
    pub fn channels(&self) -> i32 {
        self.channels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLING_RATE: usize = 1000;

    fn test_silence_detector(
        target: &mut AudioSilenceDetector,
        samples: &[i16],
        silence_expected: bool,
    ) {
        target.reset(SAMPLING_RATE as i32, 1);
        let mut silence_started = false;
        let mut threshold_length = 0usize;
        let samples_bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_ne_bytes()).collect();
        for i in 0..3 * SAMPLING_RATE / samples.len() {
            let result = target.is_silence(&samples_bytes);
            if silence_started {
                assert!(result);
            } else if result {
                silence_started = true;
                threshold_length = i * samples.len();
            }
        }

        // Check that the silence was detected if it was expected.
        assert_eq!(silence_started, silence_expected);

        if silence_expected {
            // Check that silence threshold is between 0.5 and 2 seconds.
            assert!(threshold_length >= SAMPLING_RATE / 2);
            assert!(threshold_length <= SAMPLING_RATE * 2);
        }
    }

    #[test]
    fn silence() {
        let samples: [i16; 10] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

        let mut target = AudioSilenceDetector::new(0);
        test_silence_detector(&mut target, &samples, true);
    }

    #[test]
    fn sound() {
        let samples: [i16; 10] = [65, 73, 83, 89, 92, -1, 5, 9, 123, 0];

        let mut target = AudioSilenceDetector::new(0);
        test_silence_detector(&mut target, &samples, false);
    }

    #[test]
    fn threshold() {
        let samples: [i16; 10] = [0, 0, 0, 0, 1, 0, 0, -1, 0, 0];

        let mut target1 = AudioSilenceDetector::new(0);
        test_silence_detector(&mut target1, &samples, false);

        let mut target2 = AudioSilenceDetector::new(1);
        test_silence_detector(&mut target2, &samples, true);
    }
}
