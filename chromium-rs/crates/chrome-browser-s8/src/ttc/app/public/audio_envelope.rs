// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/app/public/audio_envelope.{h,cc}`.

use chromium_base::time::TimeDelta;

/// `kSilenceThreshold`.
const SILENCE_THRESHOLD: f32 = 0.035;
/// `kMinSyllableFrames`.
const MIN_SYLLABLE_FRAMES: usize = 5;
/// `kMaxSyllableFrames`.
const MAX_SYLLABLE_FRAMES: usize = 11;
/// `kLowBandZcrCutoff`.
const LOW_BAND_ZCR_CUTOFF: f32 = 0.12;
/// `kMidBandZcrCenter`.
const MID_BAND_ZCR_CENTER: f32 = 0.12;
/// `kMidBandZcrHalfWidth`.
const MID_BAND_ZCR_HALF_WIDTH: f32 = 0.08;
/// `kHighBandZcrFloor`.
const HIGH_BAND_ZCR_FLOOR: f32 = 0.10;
/// `kHighBandZcrSpan`.
const HIGH_BAND_ZCR_SPAN: f32 = 0.15;
/// `kSyllableOnsetFluxThreshold`.
const SYLLABLE_ONSET_FLUX_THRESHOLD: f32 = 0.15;

/// `AudioEnvelopeExtractor::kSampleRate`.
pub const SAMPLE_RATE: usize = 24000;
/// `AudioEnvelopeExtractor::kSliceDurationMs`.
pub const SLICE_DURATION_MS: usize = 20;
/// `AudioEnvelopeExtractor::kFramesPerSlice`: 480.
pub const FRAMES_PER_SLICE: usize = SAMPLE_RATE * SLICE_DURATION_MS / 1000;

/// `ttc::AudioEnvelopeSegment`. A syllable or pause segment extracted from
/// 20 ms analysis slices of 24 kHz 16-bit mono PCM audio output.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioEnvelopeSegment {
    /// Offset from the beginning of the current model turn.
    pub start_time: TimeDelta,
    /// Duration of this segment.
    pub duration: TimeDelta,
    /// Normalized RMS acoustic energy in [0.0, 1.0].
    pub energy_rms: f32,
    /// Normalized spectral flux (onset velocity) in [0.0, 1.0].
    pub spectral_flux: f32,
    /// Normalized peak sample amplitude in [0.0, 1.0].
    pub peak_amplitude: f32,
    /// Normalized zero-crossing rate in [0.0, 1.0].
    pub zero_crossing_rate: f32,
    /// 3-band formant energy distribution [low, mid, high], each in [0.0, 1.0].
    /// `band_energies[0]` is the vowel fundamental (O/U), `[1]` the open vowels
    /// (AH/EH), and `[2]` the sibilance and fricatives (EE/S/T).
    pub band_energies: [f32; 3],
}

/// `ttc::AudioEnvelope`. A summary of one audio chunk, with its lookahead
/// syllable segments.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioEnvelope {
    /// Summary metrics across the audio chunk (taken at peak energy slice).
    pub rms: f32,
    pub zero_crossing_rate: f32,
    pub peak_amplitude: f32,
    pub spectral_flux: f32,
    pub band_energies: [f32; 3],
    /// Aggregated syllable and pause lookahead segments.
    pub segments: Vec<AudioEnvelopeSegment>,
}

/// `ttc::AudioEnvelopeExtractor`. It keeps the sample count of the model turn
/// so that segment times continue across chunks.
#[derive(Debug, Default)]
pub struct AudioEnvelopeExtractor {
    total_audio_output_samples: usize,
}

/// The features of one 20 ms analysis slice (`SliceFeatures`).
#[derive(Clone, Copy, Debug, Default)]
struct SliceFeatures {
    start_sample: usize,
    sample_count: usize,
    rms: f32,
    zcr: f32,
    peak: f32,
    flux: f32,
    low: f32,
    mid: f32,
    high: f32,
    is_speech: bool,
}

impl AudioEnvelopeExtractor {
    /// `AudioEnvelopeExtractor()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Reset()`: resets the sample count at the start or end of a model turn.
    pub fn reset(&mut self) {
        self.total_audio_output_samples = 0;
    }

    /// `Extract(base::span<const int16_t>)`. It returns the envelope of
    /// `audio_data` and advances the turn sample offset. An empty input gives
    /// the default envelope and leaves the offset as it is.
    pub fn extract(&mut self, audio_data: &[i16]) -> AudioEnvelope {
        let mut envelope = AudioEnvelope::default();
        if audio_data.is_empty() {
            return envelope;
        }

        let mut slice_features: Vec<SliceFeatures> = Vec::new();
        let total_samples = audio_data.len();
        let mut prev_rms: f32 = 0.0;
        // The sample before the current one in `audio_data`, if any.
        let mut prev_sample: Option<i16> = None;
        for (slice_index, chunk) in audio_data.chunks(FRAMES_PER_SLICE).enumerate() {
            let offset = slice_index * FRAMES_PER_SLICE;
            let count = chunk.len();
            let mut sum_sq: f32 = 0.0;
            let mut peak: f32 = 0.0;
            let mut zcr_count: usize = 0;
            let mut zcr_pairs: usize = 0;
            for &sample in chunk {
                let s = f32::from(sample) / 32768.0;
                sum_sq += s * s;
                peak = peak.max(s.abs());
                if let Some(prev) = prev_sample {
                    zcr_pairs += 1;
                    if (sample >= 0) != (prev >= 0) {
                        zcr_count += 1;
                    }
                }
                prev_sample = Some(sample);
            }
            let rms = (sum_sq / count as f32).sqrt();
            let zcr = if zcr_pairs > 0 {
                zcr_count as f32 / zcr_pairs as f32
            } else {
                0.0
            };
            let flux = (rms - prev_rms).abs();
            prev_rms = rms;

            // Zero Crossing Rate formant mapping:
            // Low ZCR (<0.08) -> deep vowel resonance (O/U)
            // High ZCR (>0.15) -> sibilance / fricative consonants (EE/S/T)
            // Mid ZCR (~0.12) -> open vowels (AH/EH)
            let low_band = rms * (1.0 - zcr / LOW_BAND_ZCR_CUTOFF).clamp(0.0, 1.0);
            let high_band =
                rms * ((zcr - HIGH_BAND_ZCR_FLOOR) / HIGH_BAND_ZCR_SPAN).clamp(0.0, 1.0);
            let mid_band = rms
                * (1.0 - (zcr - MID_BAND_ZCR_CENTER).abs() / MID_BAND_ZCR_HALF_WIDTH)
                    .clamp(0.0, 1.0);

            slice_features.push(SliceFeatures {
                start_sample: offset,
                sample_count: count,
                rms,
                zcr,
                peak,
                flux,
                low: low_band,
                mid: mid_band,
                high: high_band,
                is_speech: rms >= SILENCE_THRESHOLD,
            });
        }

        // The slice with the highest RMS gives the summary. The first one wins
        // a tie.
        let mut overall_peak_idx: usize = 0;
        for (idx, slice) in slice_features.iter().enumerate().skip(1) {
            if let Some(best) = slice_features.get(overall_peak_idx) {
                if slice.rms > best.rms {
                    overall_peak_idx = idx;
                }
            }
        }
        if let Some(overall_peak) = slice_features.get(overall_peak_idx).copied() {
            envelope.rms = overall_peak.rms.clamp(0.0, 1.0);
            envelope.zero_crossing_rate = overall_peak.zcr.clamp(0.0, 1.0);
            envelope.peak_amplitude = overall_peak.peak.clamp(0.0, 1.0);
            envelope.spectral_flux = overall_peak.flux.clamp(0.0, 1.0);
            envelope.band_energies = [
                overall_peak.low.clamp(0.0, 1.0),
                overall_peak.mid.clamp(0.0, 1.0),
                overall_peak.high.clamp(0.0, 1.0),
            ];
        }

        // Aggregate 20 ms analysis slices into discrete syllable or pause segments.
        let mut i: usize = 0;
        while i < slice_features.len() {
            let is_speech = slice_features.get(i).is_some_and(|s| s.is_speech);
            let start_idx = i;
            let mut peak_rms = slice_features.get(i).map_or(0.0, |s| s.rms);
            let mut peak_flux = slice_features.get(i).map_or(0.0, |s| s.flux);
            let mut peak_idx = i;
            if !is_speech {
                while let Some(slice) = slice_features.get(i).filter(|s| !s.is_speech) {
                    if slice.rms > peak_rms {
                        peak_rms = slice.rms;
                        peak_idx = i;
                    }
                    i += 1;
                }
            } else {
                // Group contiguous speech into a single syllable event.
                // Minimum syllable duration ~100ms (5 slices); maximum ~220ms (11
                // slices).
                while let Some(slice) = slice_features.get(i).filter(|s| s.is_speech) {
                    let current_len = i - start_idx;
                    if slice.rms > peak_rms {
                        peak_rms = slice.rms;
                        peak_idx = i;
                    }
                    if slice.flux > peak_flux {
                        peak_flux = slice.flux;
                    }
                    if current_len >= MIN_SYLLABLE_FRAMES {
                        if current_len >= MAX_SYLLABLE_FRAMES {
                            break;
                        }
                        // Onset of a new syllable: sharp volume rise after peak.
                        let prev_rms_slice = i
                            .checked_sub(1)
                            .and_then(|p| slice_features.get(p))
                            .map_or(0.0, |s| s.rms);
                        if i > peak_idx
                            && slice.flux > SYLLABLE_ONSET_FLUX_THRESHOLD
                            && slice.rms > prev_rms_slice
                        {
                            break;
                        }
                    }
                    i += 1;
                }
            }

            let mut seg_samples: usize = 0;
            for slice in slice_features.iter().skip(start_idx).take(i - start_idx) {
                seg_samples = seg_samples.wrapping_add(slice.sample_count);
            }
            let start_sample = slice_features.get(start_idx).map_or(0, |s| s.start_sample);
            let seg_start_ms = (self.total_audio_output_samples.wrapping_add(start_sample) as i64)
                .wrapping_mul(1000)
                / SAMPLE_RATE as i64;
            let seg_duration_ms = (seg_samples as i64)
                .wrapping_mul(1000)
                .wrapping_add((SAMPLE_RATE / 2) as i64)
                / SAMPLE_RATE as i64;
            let peak_frame = slice_features.get(peak_idx).copied().unwrap_or_default();
            envelope.segments.push(AudioEnvelopeSegment {
                start_time: TimeDelta::from_millis(seg_start_ms),
                duration: TimeDelta::from_millis(seg_duration_ms),
                energy_rms: peak_frame.rms.clamp(0.0, 1.0),
                spectral_flux: peak_flux.clamp(0.0, 1.0),
                peak_amplitude: peak_frame.peak.clamp(0.0, 1.0),
                zero_crossing_rate: peak_frame.zcr.clamp(0.0, 1.0),
                band_energies: [
                    peak_frame.low.clamp(0.0, 1.0),
                    peak_frame.mid.clamp(0.0, 1.0),
                    peak_frame.high.clamp(0.0, 1.0),
                ],
            });
        }

        self.total_audio_output_samples =
            self.total_audio_output_samples.wrapping_add(total_samples);
        envelope
    }

    /// `total_audio_output_samples()`.
    pub fn total_audio_output_samples(&self) -> usize {
        self.total_audio_output_samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_cpp() {
        assert_eq!(SAMPLE_RATE, 24000);
        assert_eq!(SLICE_DURATION_MS, 20);
        assert_eq!(FRAMES_PER_SLICE, 480);
    }

    #[test]
    fn empty_input_gives_default_envelope_and_keeps_offset() {
        let mut extractor = AudioEnvelopeExtractor::new();
        let _ = extractor.extract(&[1000; 480]);
        let before = extractor.total_audio_output_samples();
        let envelope = extractor.extract(&[]);
        assert_eq!(envelope, AudioEnvelope::default());
        assert_eq!(extractor.total_audio_output_samples(), before);
    }

    #[test]
    fn reset_clears_the_sample_count() {
        let mut extractor = AudioEnvelopeExtractor::new();
        let _ = extractor.extract(&[0; 100]);
        assert_eq!(extractor.total_audio_output_samples(), 100);
        extractor.reset();
        assert_eq!(extractor.total_audio_output_samples(), 0);
    }

    #[test]
    fn silence_is_one_pause_segment_per_run() {
        let mut extractor = AudioEnvelopeExtractor::new();
        let envelope = extractor.extract(&[0; 480 * 3]);
        assert_eq!(envelope.segments.len(), 1);
        let segment = &envelope.segments[0];
        assert_eq!(segment.start_time, TimeDelta::from_millis(0));
        assert_eq!(segment.duration, TimeDelta::from_millis(60));
        assert_eq!(segment.energy_rms, 0.0);
        assert_eq!(envelope.rms, 0.0);
        assert_eq!(envelope.zero_crossing_rate, 0.0);
    }

    #[test]
    fn a_full_scale_tone_is_speech() {
        let mut extractor = AudioEnvelopeExtractor::new();
        // Alternating sign on every sample: zero-crossing rate 1.0.
        let samples: Vec<i16> = (0..480)
            .map(|i| if i % 2 == 0 { 16000 } else { -16000 })
            .collect();
        let envelope = extractor.extract(&samples);
        assert_eq!(envelope.segments.len(), 1);
        assert!((envelope.rms - 16000.0 / 32768.0).abs() < 1e-6);
        assert_eq!(envelope.zero_crossing_rate, 1.0);
        assert!((envelope.peak_amplitude - 16000.0 / 32768.0).abs() < 1e-6);
        // High band: zcr 1.0 gives the full RMS, the others none.
        assert!((envelope.band_energies[2] - envelope.rms).abs() < 1e-6);
        assert_eq!(envelope.band_energies[0], 0.0);
        assert_eq!(envelope.band_energies[1], 0.0);
        assert_eq!(envelope.segments[0].duration, TimeDelta::from_millis(20));
    }

    #[test]
    fn segment_times_continue_across_chunks() {
        let mut extractor = AudioEnvelopeExtractor::new();
        let _ = extractor.extract(&[0; 480]);
        let envelope = extractor.extract(&[0; 480]);
        assert_eq!(envelope.segments.len(), 1);
        assert_eq!(envelope.segments[0].start_time, TimeDelta::from_millis(20));
        assert_eq!(extractor.total_audio_output_samples(), 960);
    }

    #[test]
    fn zero_crossing_across_chunk_boundary_uses_previous_sample() {
        let mut extractor = AudioEnvelopeExtractor::new();
        // The first slice is silent and the second one is loud, so the second
        // slice is the overall peak. Its first sample crosses zero from the
        // last sample of the first slice, which is one crossing in 480 pairs.
        let mut samples = vec![0i16; 480];
        samples.extend(vec![-16000i16; 480]);
        let envelope = extractor.extract(&samples);
        assert_eq!(envelope.segments.len(), 2);
        assert!((envelope.zero_crossing_rate - 1.0 / 480.0).abs() < 1e-6);
    }
}
