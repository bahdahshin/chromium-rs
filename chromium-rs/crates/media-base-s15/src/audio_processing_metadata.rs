// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_processing_metadata.h` and `.cc`: per-buffer
//! metadata that audio processing writes into the capture shared memory.

use media_base_s1::audio_parameters::AudioInputBufferParameters;

/// Sentinel written to `AudioInputBufferParameters::voice_isolation_effort`
/// when no reading is present (`std::numeric_limits<double>::lowest()`).
const NO_VOICE_ISOLATION_EFFORT: f64 = f64::MIN;

/// Whether `effort` is in [0.0, 1.0]. NaN is not in range.
const fn is_voice_isolation_effort_in_range(effort: f64) -> bool {
    effort >= 0.0 && effort <= 1.0
}

/// Per-buffer metadata produced by audio processing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AudioProcessingMetadata {
    /// Normalized voice isolation effort in [0.0, 1.0], or `None` when voice
    /// isolation is inactive or no estimate is available.
    pub voice_isolation_effort: Option<f64>,
}

impl AudioProcessingMetadata {
    /// Reads the metadata from `params` in the capture shared memory. Values
    /// that are out of range, or not finite, are treated as absent.
    pub fn from_audio_input_buffer_parameters(params: &AudioInputBufferParameters) -> Self {
        // Read once from shared memory before validating.
        let voice_isolation_effort = params.voice_isolation_effort;
        Self {
            voice_isolation_effort: is_voice_isolation_effort_in_range(voice_isolation_effort)
                .then_some(voice_isolation_effort),
        }
    }

    /// Writes this metadata into `params` in the capture shared memory.
    ///
    /// # Panics
    ///
    /// Debug builds panic when the effort is out of range, as the C++ `DCHECK`
    /// does.
    pub fn write_to_audio_input_buffer_parameters(&self, params: &mut AudioInputBufferParameters) {
        debug_assert!(self
            .voice_isolation_effort
            .is_none_or(is_voice_isolation_effort_in_range));
        params.voice_isolation_effort = self
            .voice_isolation_effort
            .unwrap_or(NO_VOICE_ISOLATION_EFFORT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_input_buffer_parameters_round_trip() {
        const MIN_EFFORT: f64 = 0.0;
        const MID_EFFORT: f64 = 0.65;
        const MAX_EFFORT: f64 = 1.0;
        // Writing empty metadata overwrites any prior value in `params`, and it
        // reads back as empty metadata.
        let mut params = AudioInputBufferParameters {
            voice_isolation_effort: MID_EFFORT,
            ..AudioInputBufferParameters::default()
        };
        AudioProcessingMetadata::default().write_to_audio_input_buffer_parameters(&mut params);
        assert_eq!(
            AudioProcessingMetadata::from_audio_input_buffer_parameters(&params),
            AudioProcessingMetadata::default()
        );
        // Boundary values (0.0 and 1.0) and interior readings round-trip unchanged.
        for effort in [MIN_EFFORT, MID_EFFORT, MAX_EFFORT] {
            let metadata = AudioProcessingMetadata {
                voice_isolation_effort: Some(effort),
            };
            metadata.write_to_audio_input_buffer_parameters(&mut params);
            assert_eq!(params.voice_isolation_effort, effort);
            assert_eq!(
                AudioProcessingMetadata::from_audio_input_buffer_parameters(&params),
                metadata
            );
        }
    }

    #[test]
    fn from_audio_input_buffer_parameters_ignores_invalid_values() {
        const BELOW_MIN_EFFORT: f64 = -0.1;
        const ABOVE_MAX_EFFORT: f64 = 1.1;
        let invalid_efforts = [
            f64::MIN,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            BELOW_MIN_EFFORT,
            ABOVE_MAX_EFFORT,
        ];
        // Non-finite and out-of-range values from shared memory are treated as
        // absent.
        let mut params = AudioInputBufferParameters::default();
        for raw_effort in invalid_efforts {
            params.voice_isolation_effort = raw_effort;
            assert_eq!(
                AudioProcessingMetadata::from_audio_input_buffer_parameters(&params),
                AudioProcessingMetadata::default()
            );
        }
    }
}
