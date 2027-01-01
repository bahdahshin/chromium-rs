// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/speech/endpointer/endpointer.h and .cc.
//
// A simple interface to the energy endpointer. Callers provide audio as it is
// recorded and poll to find when the user has stopped speaking. All times are
// in microseconds of processed audio.

use components_speech_s1::audio_buffer::AudioChunk;
use components_speech_s1::energy_endpointer::{EnergyEndpointer, EpStatus};
use components_speech_s1::energy_endpointer_params::EnergyEndpointerParams;

const MICROSECONDS_PER_SECOND: i64 = 1_000_000;
/// One frame is 20 ms of audio.
const FRAME_RATE: i32 = 50;

/// The endpointer. See the module documentation.
#[derive(Debug)]
pub struct Endpointer {
    speech_input_minimum_length_us: i64,
    speech_input_possibly_complete_silence_length_us: i64,
    speech_input_complete_silence_length_us: i64,
    long_speech_input_complete_silence_length_us: i64,
    long_speech_length_us: i64,
    /// First speech onset time, used in determining the speech complete timeout.
    speech_start_time_us: i64,
    /// Most recent end time, used in determining the speech complete timeout.
    speech_end_time_us: i64,
    audio_frame_time_us: i64,
    old_ep_status: EpStatus,
    waiting_for_speech_possibly_complete_timeout: bool,
    waiting_for_speech_complete_timeout: bool,
    speech_previously_detected: bool,
    speech_input_complete: bool,
    energy_endpointer: EnergyEndpointer,
    sample_rate: i32,
    frame_size: i32,
}

impl Endpointer {
    /// Creates an endpointer for audio with `sample_rate` samples per second.
    pub fn new(sample_rate: i32) -> Self {
        let mut endpointer = Self {
            speech_input_minimum_length_us: 0,
            speech_input_possibly_complete_silence_length_us: -1,
            speech_input_complete_silence_length_us: -1,
            long_speech_input_complete_silence_length_us: -1,
            long_speech_length_us: -1,
            speech_start_time_us: -1,
            speech_end_time_us: -1,
            audio_frame_time_us: 0,
            old_ep_status: EpStatus::PreSpeech,
            waiting_for_speech_possibly_complete_timeout: false,
            waiting_for_speech_complete_timeout: false,
            speech_previously_detected: false,
            speech_input_complete: false,
            energy_endpointer: EnergyEndpointer::new(),
            sample_rate,
            frame_size: 0,
        };
        endpointer.reset();
        endpointer.frame_size = (sample_rate as f32 / FRAME_RATE as f32) as i32;
        endpointer.speech_input_minimum_length_us = (1.7 * MICROSECONDS_PER_SECOND as f64) as i64;
        endpointer.speech_input_complete_silence_length_us =
            (0.5 * MICROSECONDS_PER_SECOND as f64) as i64;
        endpointer.long_speech_input_complete_silence_length_us = -1;
        endpointer.long_speech_length_us = -1;
        endpointer.speech_input_possibly_complete_silence_length_us = MICROSECONDS_PER_SECOND;

        // The default configuration for push-to-talk mode.
        let mut ep_config = EnergyEndpointerParams::new();
        ep_config.frame_period = 1.0 / FRAME_RATE as f32;
        ep_config.frame_duration = 1.0 / FRAME_RATE as f32;
        ep_config.endpoint_margin = 0.2;
        ep_config.onset_window = 0.15;
        ep_config.speech_on_window = 0.4;
        ep_config.offset_window = 0.15;
        ep_config.onset_detect_dur = 0.09;
        ep_config.onset_confirm_dur = 0.075;
        ep_config.on_maintain_dur = 0.10;
        ep_config.offset_confirm_dur = 0.12;
        ep_config.decision_threshold = 1000.0;
        ep_config.min_decision_threshold = 50.0;
        ep_config.fast_update_dur = 0.2;
        ep_config.sample_rate = sample_rate as f32;
        ep_config.min_fundamental_frequency = 57.143;
        ep_config.max_fundamental_frequency = 400.0;
        ep_config.contamination_rejection_period = 0.25;
        endpointer.energy_endpointer.init(&ep_config);
        endpointer
    }

    /// Resets the per-utterance state.
    fn reset(&mut self) {
        self.old_ep_status = EpStatus::PreSpeech;
        self.waiting_for_speech_possibly_complete_timeout = false;
        self.waiting_for_speech_complete_timeout = false;
        self.speech_previously_detected = false;
        self.speech_input_complete = false;
        self.audio_frame_time_us = 0; // Reset time for packets sent to the endpointer.
        self.speech_end_time_us = -1;
        self.speech_start_time_us = -1;
    }

    /// Starts the endpointer. Call this at the beginning of a session.
    ///
    /// If `reset_environment` is true, the adaptive threshold and the learned
    /// noise and speech levels are reset. Pass false to start a new utterance
    /// in an ongoing session and keep the learned environment. Per-utterance
    /// state is always reset.
    pub fn start_session(&mut self, reset_environment: bool) {
        self.reset();
        self.energy_endpointer.start_session(reset_environment);
    }

    /// Stops the endpointer.
    pub fn end_session(&mut self) {
        self.energy_endpointer.end_session();
    }

    /// Starts environment estimation: audio is used to estimate the noise level.
    pub fn set_environment_estimation_mode(&mut self) {
        self.reset();
        self.energy_endpointer.set_environment_estimation_mode();
    }

    /// Starts user input, for example when the user presses a button.
    pub fn set_user_input_mode(&mut self) {
        self.energy_endpointer.set_user_input_mode();
    }

    /// Processes a chunk of 16-bit audio, which may hold more than one frame.
    /// Returns the status after the last frame.
    pub fn process_audio_chunk(
        &mut self,
        raw_audio: &AudioChunk,
        rms_out: Option<&mut f32>,
    ) -> EpStatus {
        self.process_audio(&raw_audio.samples_data16_as_span(), rms_out)
    }

    /// Processes 16-bit samples, which may hold more than one frame. Returns
    /// the status after the last frame.
    ///
    /// The samples are processed in blocks of one frame. A block size of zero,
    /// which happens only for a sample rate below 50 Hz, is not processed.
    pub fn process_audio(&mut self, audio_data: &[i16], mut rms_out: Option<&mut f32>) -> EpStatus {
        let mut ep_status = EpStatus::PreSpeech;
        let max_frame_size = usize::try_from(self.frame_size).unwrap_or(0);
        let mut rest = audio_data;
        while !rest.is_empty() {
            let frame_size = max_frame_size.min(rest.len());
            if frame_size == 0 {
                break;
            }
            let (frame, tail) = rest.split_at(frame_size);
            rest = tail;

            // Have the endpointer process the frame.
            self.energy_endpointer.process_audio_frame(
                self.audio_frame_time_us,
                frame,
                rms_out.as_deref_mut(),
            );
            let frame_time_us = (frame_size as u64)
                .checked_mul(MICROSECONDS_PER_SECOND as u64)
                .and_then(|scaled| scaled.checked_div(u64::try_from(self.sample_rate).unwrap_or(0)))
                .unwrap_or(0);
            self.audio_frame_time_us += frame_time_us as i64;

            // Get the status of the endpointer.
            let (status, ep_time) = self.energy_endpointer.status();
            ep_status = status;

            // Handle state changes.
            if ep_status == EpStatus::SpeechPresent && self.old_ep_status == EpStatus::PossibleOnset
            {
                self.speech_end_time_us = -1;
                self.waiting_for_speech_possibly_complete_timeout = false;
                self.waiting_for_speech_complete_timeout = false;
                // Trigger SpeechInputDidStart event on first detection.
                self.speech_previously_detected = true;
                if self.speech_start_time_us < 0 {
                    self.speech_start_time_us = ep_time;
                }
            }
            if ep_status == EpStatus::PreSpeech && self.old_ep_status == EpStatus::PossibleOffset {
                self.speech_end_time_us = ep_time;
                self.waiting_for_speech_possibly_complete_timeout = true;
                self.waiting_for_speech_complete_timeout = true;
            }

            if ep_time > self.speech_input_minimum_length_us {
                // Speech possibly complete timeout.
                if self.waiting_for_speech_possibly_complete_timeout
                    && ep_time.saturating_sub(self.speech_end_time_us)
                        > self.speech_input_possibly_complete_silence_length_us
                {
                    self.waiting_for_speech_possibly_complete_timeout = false;
                }

                if self.waiting_for_speech_complete_timeout {
                    // The silence timeout can be held constant, or it can change
                    // after a fixed amount of time from the beginning of speech.
                    let has_stepped_silence = self.long_speech_length_us > 0
                        && self.long_speech_input_complete_silence_length_us > 0;
                    let requested_silence_length = if has_stepped_silence
                        && self.speech_start_time_us >= 0
                        && ep_time.saturating_sub(self.speech_start_time_us)
                            > self.long_speech_length_us
                    {
                        self.long_speech_input_complete_silence_length_us
                    } else {
                        self.speech_input_complete_silence_length_us
                    };

                    // Speech complete timeout.
                    if ep_time.saturating_sub(self.speech_end_time_us) > requested_silence_length {
                        self.waiting_for_speech_complete_timeout = false;
                        self.speech_input_complete = true;
                    }
                }
            }
            self.old_ep_status = ep_status;
        }
        ep_status
    }

    /// Returns the status of the endpointer and the time of the latest frame,
    /// in microseconds.
    pub fn status(&self) -> (EpStatus, i64) {
        self.energy_endpointer.status()
    }

    /// Returns true if the endpointer detected audio above the background noise
    /// level that could be user speech.
    pub fn did_start_receiving_speech(&self) -> bool {
        self.speech_previously_detected
    }

    /// Returns true while the environment is being estimated.
    pub fn is_estimating_environment(&self) -> bool {
        self.energy_endpointer.estimating_environment()
    }

    pub fn set_speech_input_complete_silence_length(&mut self, time_us: i64) {
        self.speech_input_complete_silence_length_us = time_us;
    }

    pub fn set_long_speech_input_complete_silence_length(&mut self, time_us: i64) {
        self.long_speech_input_complete_silence_length_us = time_us;
    }

    pub fn set_speech_input_possibly_complete_silence_length(&mut self, time_us: i64) {
        self.speech_input_possibly_complete_silence_length_us = time_us;
    }

    pub fn set_long_speech_length(&mut self, time_us: i64) {
        self.long_speech_length_us = time_us;
    }

    /// Returns true once the speech input is complete.
    pub fn speech_input_complete(&self) -> bool {
        self.speech_input_complete
    }

    /// Returns the first speech onset since the last `reset_speech_start_time`,
    /// in microseconds, or -1 if unset.
    pub fn speech_start_time_us(&self) -> i64 {
        self.speech_start_time_us
    }

    /// Returns the latest speech offset in microseconds, or -1 if unset. It is
    /// cleared when speech resumes.
    pub fn speech_end_time_us(&self) -> i64 {
        self.speech_end_time_us
    }

    /// Returns the time of the audio processed so far, in microseconds.
    pub fn audio_frame_time_us(&self) -> i64 {
        self.audio_frame_time_us
    }

    pub fn reset_speech_start_time(&mut self) {
        self.speech_start_time_us = -1;
    }

    /// Returns the RMS background noise level in dB.
    pub fn noise_level_db(&self) -> f32 {
        self.energy_endpointer.get_noise_level_db()
    }
}

/// The deterministic generator used by the tests in place of
/// `base::test::InsecureRandomGenerator`, which is not in any crate.
#[cfg(test)]
mod tests {
    use super::*;

    /// An XorShift128+ generator, as `base::InsecureRandomGenerator`.
    struct InsecureRandomGenerator {
        a: u64,
        b: u64,
    }

    impl InsecureRandomGenerator {
        fn reseed_for_testing(seed: u64) -> Self {
            Self { a: seed, b: seed }
        }

        fn rand_uint64(&mut self) -> u64 {
            let mut t = self.a;
            let s = self.b;
            self.a = s;
            t ^= t << 23;
            t ^= t >> 17;
            t ^= s ^ (s >> 26);
            self.b = t;
            t.wrapping_add(s)
        }

        fn rand_double(&mut self) -> f64 {
            let x = self.rand_uint64();
            (x >> 11) as f64 * (-53f64).exp2()
        }
    }

    const FRAME_RATE_TEST: i32 = 50;

    /// Returns true if `a` and `b` are equal within 4 units in the last place,
    /// as `EXPECT_FLOAT_EQ` allows.
    fn float_eq(a: f32, b: f32) -> bool {
        if a == b {
            return true;
        }
        if a.is_nan() || b.is_nan() {
            return false;
        }
        let ordered = |x: f32| -> i64 {
            let bits = i64::from(x.to_bits() as i32);
            if bits < 0 {
                i64::from(i32::MIN) - bits
            } else {
                bits
            }
        };
        (ordered(a) - ordered(b)).abs() <= 4
    }

    /// Processes one frame of samples.
    trait FrameProcessor {
        fn process_frame(&mut self, time: i64, samples: &mut [i16]) -> EpStatus;
    }

    fn run_endpointer_events_test(processor: &mut dyn FrameProcessor, sample_rate: i32) {
        let frame_size = (sample_rate / FRAME_RATE_TEST) as usize;
        let mut samples = vec![0i16; frame_size];

        // A white noise signal of 150 frames. The frames from 50 to 100 have more
        // power, and the endpointer should fire on them.
        const NUM_FRAMES: i32 = 150;

        let mut rng = InsecureRandomGenerator::reseed_for_testing(1);
        let mut time: i64 = 0;
        for frame_count in 0..NUM_FRAMES {
            let gain: f32 = if (50..100).contains(&frame_count) {
                2000.0
            } else {
                1.0
            };
            for sample in samples.iter_mut() {
                let rand_num = (rng.rand_double() - 0.5) as f32;
                *sample = (gain * rand_num) as i16;
            }
            let ep_status = processor.process_frame(time, &mut samples);
            time += (frame_size as f64 * (1e6 / f64::from(sample_rate))) as i64;

            if frame_count == 20 {
                assert_eq!(EpStatus::PreSpeech, ep_status);
            }
            if frame_count == 70 {
                assert_eq!(EpStatus::SpeechPresent, ep_status);
            }
            if frame_count == 120 {
                assert_eq!(EpStatus::PreSpeech, ep_status);
            }
        }
    }

    fn samples_to_chunk(samples: &[i16]) -> AudioChunk {
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_ne_bytes()).collect();
        AudioChunk::from_span(&bytes, 2)
    }

    fn energy_endpointer_config(decision_threshold: f32) -> EnergyEndpointerParams {
        let mut ep_config = EnergyEndpointerParams::new();
        ep_config.frame_period = 1.0 / FRAME_RATE_TEST as f32;
        ep_config.frame_duration = 1.0 / FRAME_RATE_TEST as f32;
        ep_config.endpoint_margin = 0.2;
        ep_config.onset_window = 0.15;
        ep_config.speech_on_window = 0.4;
        ep_config.offset_window = 0.15;
        ep_config.onset_detect_dur = 0.09;
        ep_config.onset_confirm_dur = 0.075;
        ep_config.on_maintain_dur = 0.10;
        ep_config.offset_confirm_dur = 0.12;
        ep_config.decision_threshold = decision_threshold;
        ep_config
    }

    /// Drives the bare energy endpointer, with no RMS output.
    struct EnergyEndpointerFrameProcessor<'a> {
        endpointer: &'a mut EnergyEndpointer,
    }

    impl FrameProcessor for EnergyEndpointerFrameProcessor<'_> {
        fn process_frame(&mut self, time: i64, samples: &mut [i16]) -> EpStatus {
            self.endpointer.process_audio_frame(time, samples, None);
            self.endpointer.status().0
        }
    }

    /// Drives the endpointer wrapper through an `AudioChunk`.
    struct EndpointerFrameProcessor<'a> {
        endpointer: &'a mut Endpointer,
    }

    impl FrameProcessor for EndpointerFrameProcessor<'_> {
        fn process_frame(&mut self, _time: i64, samples: &mut [i16]) -> EpStatus {
            let frame = samples_to_chunk(samples);
            self.endpointer.process_audio_chunk(&frame, None);
            self.endpointer.status().0
        }
    }

    #[test]
    fn test_energy_endpointer_events() {
        let sample_rate = 8000;
        let mut endpointer = EnergyEndpointer::new();
        endpointer.init(&energy_endpointer_config(100.0));
        endpointer.start_session(true);
        run_endpointer_events_test(
            &mut EnergyEndpointerFrameProcessor {
                endpointer: &mut endpointer,
            },
            sample_rate,
        );
        endpointer.end_session();
    }

    #[test]
    fn test_embedded_endpointer_events() {
        let sample_rate = 8000;
        let mut endpointer = Endpointer::new(sample_rate);
        let milliseconds_to_microseconds: i64 = 1000;
        let short_timeout = 300 * milliseconds_to_microseconds;
        endpointer.set_speech_input_possibly_complete_silence_length(short_timeout);
        let long_timeout = 500 * milliseconds_to_microseconds;
        endpointer.set_speech_input_complete_silence_length(long_timeout);
        endpointer.start_session(true);
        run_endpointer_events_test(
            &mut EndpointerFrameProcessor {
                endpointer: &mut endpointer,
            },
            sample_rate,
        );
        endpointer.end_session();
    }

    #[test]
    fn high_sample_rate() {
        let sample_rate = 48000;
        let mut endpointer = Endpointer::new(sample_rate);
        let milliseconds_to_microseconds: i64 = 1000;
        let short_timeout = 300 * milliseconds_to_microseconds;
        endpointer.set_speech_input_possibly_complete_silence_length(short_timeout);
        let long_timeout = 500 * milliseconds_to_microseconds;
        endpointer.set_speech_input_complete_silence_length(long_timeout);
        endpointer.start_session(true);
        run_endpointer_events_test(
            &mut EndpointerFrameProcessor {
                endpointer: &mut endpointer,
            },
            sample_rate,
        );
        endpointer.end_session();
    }

    #[test]
    fn start_session_preserves_environment_when_requested() {
        let sample_rate = 8000;
        let mut endpointer = EnergyEndpointer::new();
        endpointer.init(&energy_endpointer_config(100.0));
        endpointer.start_session(true);

        // Drive enough audio to move the noise-level estimate away from its
        // initial post-reset value.
        run_endpointer_events_test(
            &mut EnergyEndpointerFrameProcessor {
                endpointer: &mut endpointer,
            },
            sample_rate,
        );
        let adapted_noise_db = endpointer.get_noise_level_db();

        // Restarting while preserving the environment keeps the learned level.
        endpointer.start_session(false);
        assert!(float_eq(adapted_noise_db, endpointer.get_noise_level_db()));

        // A default restart resets the environment.
        endpointer.start_session(true);
        assert_ne!(adapted_noise_db, endpointer.get_noise_level_db());
        endpointer.end_session();

        // The same through the Endpointer wrapper, which forwards the flag.
        let mut wrapper = Endpointer::new(sample_rate);
        wrapper.start_session(true);
        run_endpointer_events_test(
            &mut EndpointerFrameProcessor {
                endpointer: &mut wrapper,
            },
            sample_rate,
        );
        let wrapper_adapted_noise_db = wrapper.noise_level_db();
        wrapper.start_session(false);
        assert!(float_eq(wrapper_adapted_noise_db, wrapper.noise_level_db()));
        wrapper.start_session(true);
        assert_ne!(wrapper_adapted_noise_db, wrapper.noise_level_db());
        wrapper.end_session();
    }

    #[test]
    fn speech_timestamps_across_utterances() {
        let sample_rate = 16000;
        let frame_size = (sample_rate / FRAME_RATE_TEST) as usize;
        let mut samples = vec![0i16; frame_size];
        let mut endpointer = Endpointer::new(sample_rate);
        endpointer.start_session(true);
        endpointer.set_environment_estimation_mode();

        let mut process_frames = |endpointer: &mut Endpointer, num_frames: usize, speech: bool| {
            let mut rng = InsecureRandomGenerator::reseed_for_testing(1);
            let gain: f32 = if speech { 2000.0 } else { 1.0 };
            for _ in 0..num_frames {
                for sample in samples.iter_mut() {
                    let rand_num = (rng.rand_double() - 0.5) as f32;
                    *sample = (gain * rand_num) as i16;
                }
                let chunk = samples_to_chunk(&samples);
                endpointer.process_audio_chunk(&chunk, None);
            }
        };

        // Noise estimation and silence, then the first utterance, then silence.
        process_frames(&mut endpointer, 20, false);
        endpointer.set_user_input_mode();
        process_frames(&mut endpointer, 5, false);
        process_frames(&mut endpointer, 50, true);
        process_frames(&mut endpointer, 30, false);
        let utterance1_start = endpointer.speech_start_time_us();
        let utterance1_end = endpointer.speech_end_time_us();
        assert!(utterance1_start >= 500_000);
        assert!(utterance1_end > utterance1_start);

        // Reset onset tracking for the next utterance, then feed it and silence.
        endpointer.reset_speech_start_time();
        assert_eq!(-1, endpointer.speech_start_time_us());
        process_frames(&mut endpointer, 50, true);
        process_frames(&mut endpointer, 30, false);
        assert!(endpointer.speech_start_time_us() > utterance1_end);
        assert!(endpointer.speech_end_time_us() > endpointer.speech_start_time_us());
        endpointer.end_session();
    }
}
