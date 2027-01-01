// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/speech/endpointer/energy_endpointer.{h,cc}`.
//!
//! The endpointer decides, frame by frame, whether speech is present, from the
//! energy of 16-bit audio samples and an adaptive threshold.

use crate::energy_endpointer_params::EnergyEndpointerParams;

/// `EpStatus`: the state of the endpointer. The values are the C++ values.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EpStatus {
    PreSpeech = 10,
    PossibleOnset = 11,
    SpeechPresent = 12,
    PossibleOffset = 13,
    PostSpeech = 14,
}

/// `RMS`: the square root of the mean square minus the square of the mean.
/// This is the standard deviation of the samples, as the C++ computes it. An
/// empty slice gives NaN, as it does in C++.
fn rms(samples: &[i16]) -> f32 {
    let mut ssq_int64: i64 = 0;
    let mut sum_int64: i64 = 0;
    for &sample in samples {
        sum_int64 += i64::from(sample);
        ssq_int64 += i64::from(sample) * i64::from(sample);
    }
    // Convert to floats.
    let len = samples.len() as f64;
    let sum = sum_int64 as f64 / len;
    let ssq = ssq_int64 as f64;
    ((ssq / len) - (sum * sum)).sqrt() as f32
}

/// `Secs2Usecs`: rounds seconds to whole microseconds.
fn secs2usecs(seconds: f32) -> i64 {
    (0.5 + (1.0e6 * f64::from(seconds))) as i64
}

/// `GetDecibel`: 20 times the base-10 logarithm of `value`, or -2000 for
/// values that are not above 1e-100.
fn get_decibel(value: f32) -> f32 {
    if f64::from(value) > 1.0e-100 {
        return 20.0 * value.log10();
    }
    -2000.0
}

/// `EnergyEndpointer::HistoryRing`: the decisions of the most recent frames.
#[derive(Debug, Default)]
struct HistoryRing {
    decision_points: Vec<DecisionPoint>,
    /// Index at which the next item gets added.
    insertion_index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DecisionPoint {
    time_us: i64,
    decision: bool,
}

impl HistoryRing {
    fn new() -> Self {
        Self::default()
    }

    /// `SetRing`: resets the ring to `size` elements, each with
    /// `initial_state`. A negative size gives an empty ring.
    fn set_ring(&mut self, size: i32, initial_state: bool) {
        self.insertion_index = 0;
        self.decision_points.clear();
        let len = usize::try_from(size).unwrap_or(0);
        self.decision_points.resize(
            len,
            DecisionPoint {
                time_us: -1,
                decision: initial_state,
            },
        );
    }

    /// `Insert`: adds an entry and drops the oldest one. On an empty ring
    /// nothing is added.
    fn insert(&mut self, time_us: i64, decision: bool) {
        let len = self.decision_points.len();
        if len == 0 {
            return;
        }
        if let Some(point) = self.decision_points.get_mut(self.insertion_index) {
            point.time_us = time_us;
            point.decision = decision;
        }
        self.insertion_index = (self.insertion_index + 1) % len;
    }

    /// Index of the most recently added entry.
    fn last_index(&self) -> usize {
        let len = self.decision_points.len();
        if self.insertion_index == 0 {
            len.saturating_sub(1)
        } else {
            self.insertion_index - 1
        }
    }

    fn point(&self, index: usize) -> DecisionPoint {
        self.decision_points
            .get(index)
            .copied()
            .unwrap_or(DecisionPoint {
                time_us: 0,
                decision: false,
            })
    }

    /// `EndTime`: the time in microseconds of the most recently added entry.
    /// An empty ring gives zero.
    fn end_time(&self) -> i64 {
        if self.decision_points.is_empty() {
            return 0;
        }
        self.point(self.last_index()).time_us
    }

    /// `RingSum`: the total time, in seconds, in which the decision was true,
    /// within the last `duration_sec` seconds.
    fn ring_sum(&self, duration_sec: f32) -> f32 {
        let len = self.decision_points.len();
        if len == 0 {
            return 0.0;
        }
        let mut sum_us: i64 = 0;
        let mut ind = self.last_index();
        let mut end_us = self.point(ind).time_us;
        let mut is_on = self.point(ind).decision;
        let mut start_us = end_us.wrapping_sub((0.5 + (1.0e6 * f64::from(duration_sec))) as i64);
        if start_us < 0 {
            start_us = 0;
        }
        // n points give n-1 intervals.
        let mut n_summed: usize = 1;
        while self.point(ind).time_us > start_us && n_summed < len {
            ind = if ind == 0 { len - 1 } else { ind - 1 };
            let point = self.point(ind);
            if is_on {
                sum_us = sum_us.wrapping_add(end_us.wrapping_sub(point.time_us));
            }
            is_on = point.decision;
            end_us = point.time_us;
            n_summed += 1;
        }
        // Total time that was above the threshold.
        1.0e-6 * (sum_us as f32)
    }
}

/// `EnergyEndpointer`: detects the start and the end of speech.
///
/// Call [`EnergyEndpointer::init`] before any other method.
#[derive(Debug)]
pub struct EnergyEndpointer {
    /// The current state of this instance.
    status: EpStatus,
    /// Maximum on time allowed to confirm POST_SPEECH.
    offset_confirm_dur_sec: f32,
    /// Time of the most recently received audio frame.
    endpointer_time_us: i64,
    /// Number of frames for initial level adaptation.
    fast_update_frames: i64,
    /// Number of frames seen. Used for initial adaptation.
    frame_counter: i64,
    /// Largest search window size, in seconds.
    max_window_dur: f32,
    /// Sampling rate.
    sample_rate: f32,
    /// Speech activity history.
    history: HistoryRing,
    /// Configuration parameters.
    params: EnergyEndpointerParams,
    /// RMS which must be exceeded to conclude that a frame is speech.
    decision_threshold: f32,
    /// True while audio is used to estimate the environment, before the user
    /// input starts.
    estimating_environment: bool,
    /// Estimate of the background noise level, used for UI feedback.
    noise_level: f32,
    /// An adaptive threshold used to update `decision_threshold` when
    /// appropriate.
    rms_adapt: f32,
    /// Start lag, which corresponds to the highest fundamental frequency.
    start_lag: i32,
    /// End lag, which corresponds to the lowest fundamental frequency.
    end_lag: i32,
    /// Time when the mode switched from environment estimation to user input.
    /// Used to time the forced rejection of audio feedback contamination.
    user_input_start_time_us: i64,
}

impl EnergyEndpointer {
    /// `EnergyEndpointer()`: creates an endpointer. Call [`Self::init`]
    /// before any other use.
    pub fn new() -> Self {
        Self {
            status: EpStatus::PreSpeech,
            offset_confirm_dur_sec: 0.0,
            endpointer_time_us: 0,
            fast_update_frames: 0,
            frame_counter: 0,
            max_window_dur: 4.0,
            sample_rate: 0.0,
            history: HistoryRing::new(),
            params: EnergyEndpointerParams::new(),
            decision_threshold: 0.0,
            estimating_environment: false,
            noise_level: 0.0,
            rms_adapt: 0.0,
            start_lag: 0,
            end_lag: 0,
            user_input_start_time_us: 0,
        }
    }

    /// `TimeToFrame`: the number of frames in `time` seconds, rounded.
    fn time_to_frame(&self, time: f32) -> i32 {
        (0.5 + f64::from(time / self.params.frame_period)) as i32
    }

    /// `Restart`: resets the state. With `reset_environment`, the adaptive
    /// threshold and the level estimates go back to their defaults, and the
    /// history is cleared.
    fn restart(&mut self, reset_environment: bool) {
        self.status = EpStatus::PreSpeech;
        self.user_input_start_time_us = 0;
        if reset_environment {
            self.decision_threshold = self.params.decision_threshold;
            self.rms_adapt = self.decision_threshold;
            self.noise_level = self.params.decision_threshold / 2.0;
            // Used for rapid initial update of levels.
            self.frame_counter = 0;
        }
        // Set up the memories to hold the history windows.
        let size = self.time_to_frame(self.max_window_dur);
        self.history.set_ring(size, false);
        // The user has not yet started input, so the current input is not
        // used for estimating the environment.
        self.estimating_environment = false;
    }

    /// `Init`: sets the parameters and resets the endpointer.
    pub fn init(&mut self, params: &EnergyEndpointerParams) {
        self.params = params.clone();

        // Find the longest history interval, and make the ring large enough to
        // hold that number of frames.
        self.max_window_dur = self.params.onset_window;
        if self.params.speech_on_window > self.max_window_dur {
            self.max_window_dur = self.params.speech_on_window;
        }
        if self.params.offset_window > self.max_window_dur {
            self.max_window_dur = self.params.offset_window;
        }

        self.restart(true);

        self.offset_confirm_dur_sec = self.params.offset_window - self.params.offset_confirm_dur;
        if self.offset_confirm_dur_sec < 0.0 {
            self.offset_confirm_dur_sec = 0.0;
        }

        self.user_input_start_time_us = 0;
        self.estimating_environment = false;

        // The initial value of the noise and speech levels is inconsequential.
        // The level of the first frame overwrites these values.
        self.noise_level = self.params.decision_threshold / 2.0;
        self.fast_update_frames = (self.params.fast_update_dur / self.params.frame_period) as i64;
        // Used for rapid initial update of levels.
        self.frame_counter = 0;
        self.sample_rate = self.params.sample_rate;
        self.start_lag = (self.sample_rate / self.params.max_fundamental_frequency) as i32;
        self.end_lag = (self.sample_rate / self.params.min_fundamental_frequency) as i32;
    }

    /// `StartSession`: starts the endpointer at the beginning of a session.
    /// With `reset_environment` false, a new utterance in the same session
    /// keeps the learned acoustic environment.
    pub fn start_session(&mut self, reset_environment: bool) {
        self.restart(reset_environment);
    }

    /// `EndSession`: stops the endpointer.
    pub fn end_session(&mut self) {
        self.status = EpStatus::PostSpeech;
    }

    /// `SetEnvironmentEstimationMode`: audio is used to estimate the
    /// environment, such as the noise level, until user input starts.
    pub fn set_environment_estimation_mode(&mut self) {
        self.restart(true);
        self.estimating_environment = true;
    }

    /// `SetUserInputMode`: called when the user starts input, for example by
    /// pressing a button.
    pub fn set_user_input_mode(&mut self) {
        self.estimating_environment = false;
        self.user_input_start_time_us = self.endpointer_time_us;
    }

    /// `ProcessAudioFrame`: processes the next frame of samples, and updates
    /// the state. If `rms_out` is given, it receives the level of the frame in
    /// decibels.
    pub fn process_audio_frame(
        &mut self,
        time_us: i64,
        samples: &[i16],
        rms_out: Option<&mut f32>,
    ) {
        self.endpointer_time_us = time_us;
        let rms = rms(samples);

        // Input audio starts when the user indicates the start of input.
        // Audio received before that is used to update the noise and speech
        // level estimates.
        if !self.estimating_environment {
            let decision = if self
                .endpointer_time_us
                .wrapping_sub(self.user_input_start_time_us)
                < secs2usecs(self.params.contamination_rejection_period)
            {
                false
            } else {
                rms > self.decision_threshold
            };
            self.history.insert(self.endpointer_time_us, decision);

            match self.status {
                EpStatus::PreSpeech => {
                    if self.history.ring_sum(self.params.onset_window)
                        > self.params.onset_detect_dur
                    {
                        self.status = EpStatus::PossibleOnset;
                    }
                }
                EpStatus::PossibleOnset => {
                    let tsum = self.history.ring_sum(self.params.onset_window);
                    if tsum > self.params.onset_confirm_dur {
                        self.status = EpStatus::SpeechPresent;
                    } else if tsum <= self.params.onset_detect_dur {
                        // The signal was not maintained, so drop back to
                        // pre-speech.
                        self.status = EpStatus::PreSpeech;
                    }
                }
                EpStatus::SpeechPresent => {
                    // Hysteresis: the on time required to stay in this state is
                    // smaller than the time required to enter it.
                    let on_time = self.history.ring_sum(self.params.speech_on_window);
                    if on_time < self.params.on_maintain_dur {
                        self.status = EpStatus::PossibleOffset;
                    }
                }
                EpStatus::PossibleOffset => {
                    if self.history.ring_sum(self.params.offset_window)
                        <= self.offset_confirm_dur_sec
                    {
                        // The offset time may be beyond the end of the input
                        // buffer in a real-time system. The session decides
                        // what to do with that.
                        // Automatically reset for the next utterance.
                        self.status = EpStatus::PreSpeech;
                    } else if self.history.ring_sum(self.params.speech_on_window)
                        >= self.params.on_maintain_dur
                    {
                        // If speech picks up again, return to SPEECH_PRESENT.
                        self.status = EpStatus::SpeechPresent;
                    }
                }
                // POST_SPEECH: nothing changes. The C++ logs a warning here.
                EpStatus::PostSpeech => {}
            }

            // In a quiet, non-speech region, slowly adapt the detection
            // threshold to about 6 dB above the average RMS.
            if !decision && self.status == EpStatus::PreSpeech {
                self.decision_threshold = (0.98 * self.decision_threshold) + (0.02 * 2.0 * rms);
                self.rms_adapt = self.decision_threshold;
            } else if self.status == EpStatus::SpeechPresent && decision {
                // In a speech region, adapt the threshold to about 10 dB below
                // the average RMS. If the noise level is high, the threshold is
                // pushed up. Adapting up is 5 times faster than decaying down.
                if self.rms_adapt > rms {
                    self.rms_adapt = (0.99 * self.rms_adapt) + (0.01 * rms);
                } else {
                    self.rms_adapt = (0.95 * self.rms_adapt) + (0.05 * rms);
                }
                let target_threshold = (0.3 * self.rms_adapt) + self.noise_level;
                self.decision_threshold =
                    (0.90 * self.decision_threshold) + (0.10 * target_threshold);
            }

            // Set a floor.
            if self.decision_threshold < self.params.min_decision_threshold {
                self.decision_threshold = self.params.min_decision_threshold;
            }
        }

        // Update the speech and noise levels.
        self.update_levels(rms);
        self.frame_counter = self.frame_counter.wrapping_add(1);
        if let Some(out) = rms_out {
            *out = get_decibel(rms);
        }
    }

    /// `GetNoiseLevelDb`: the estimated noise level in decibels.
    pub fn get_noise_level_db(&self) -> f32 {
        get_decibel(self.noise_level)
    }

    /// `UpdateLevels`: updates the noise level, and the threshold while the
    /// environment is estimated.
    fn update_levels(&mut self, rms: f32) {
        // Update quickly at first. This assumes that the input is noise, and
        // that speech is 6 dB above the noise.
        if self.frame_counter < self.fast_update_frames {
            // Alpha increases from 0 to (k-1)/k, where k is the number of time
            // steps in the initial adaptation period.
            let alpha = self.frame_counter as f32 / self.fast_update_frames as f32;
            self.noise_level = (alpha * self.noise_level) + ((1.0 - alpha) * rms);
        } else if self.noise_level < rms {
            // The noise level adapts quickly downward, but slowly upward. It is
            // used for UI feedback and not for threshold adaptation.
            self.noise_level = (0.999 * self.noise_level) + (0.001 * rms);
        } else {
            self.noise_level = (0.95 * self.noise_level) + (0.05 * rms);
        }

        if self.estimating_environment || self.frame_counter < self.fast_update_frames {
            // 6 dB above the noise level.
            self.decision_threshold = self.noise_level * 2.0;
            // Set a floor.
            if self.decision_threshold < self.params.min_decision_threshold {
                self.decision_threshold = self.params.min_decision_threshold;
            }
        }
    }

    /// `Status`: the current state, and the time of the most recently computed
    /// frame, in microseconds.
    pub fn status(&self) -> (EpStatus, i64) {
        (self.status, self.history.end_time())
    }

    /// `estimating_environment()`: true while the environment is estimated.
    pub fn estimating_environment(&self) -> bool {
        self.estimating_environment
    }
}

impl Default for EnergyEndpointer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rms_is_the_standard_deviation_of_the_samples() {
        // The mean is 3.5, the mean square is 12.5, so the variance is 0.25.
        assert_eq!(rms(&[3, 4]), 0.5);
        assert_eq!(rms(&[7, 7, 7]), 0.0);
        assert!(rms(&[]).is_nan());
    }

    #[test]
    fn rms_handles_extreme_samples() {
        // Squares of -32768 fit in the 64-bit accumulator.
        assert_eq!(rms(&[i16::MIN, i16::MAX]), 32767.5);
    }

    #[test]
    fn secs2usecs_rounds() {
        assert_eq!(secs2usecs(0.0), 0);
        assert_eq!(secs2usecs(0.25), 250_000);
        assert_eq!(secs2usecs(1.0), 1_000_000);
    }

    #[test]
    fn get_decibel_values() {
        assert_eq!(get_decibel(1.0), 0.0);
        assert!((get_decibel(10.0) - 20.0).abs() < 1e-4);
        assert_eq!(get_decibel(0.0), -2000.0);
        assert_eq!(get_decibel(1.0e-101), -2000.0);
    }

    #[test]
    fn history_ring_sums_intervals_above_threshold() {
        let mut ring = HistoryRing::new();
        ring.set_ring(4, false);
        // set_ring gives every entry the time -1.
        assert_eq!(ring.end_time(), -1);
        ring.insert(1_000_000, true);
        ring.insert(2_000_000, true);
        assert_eq!(ring.end_time(), 2_000_000);
        // The 2.5 s window reaches back past time 0. The two unused entries
        // still hold time -1, so the interval from -1 to 1 s is counted too:
        // 1 s + 1 s + 1 us.
        assert!((ring.ring_sum(2.5) - 2.000_001).abs() < 1e-5);
        ring.insert(3_000_000, false);
        ring.insert(4_000_000, false);
        // The ring is full and holds 1 s, 2 s, 3 s and 4 s. Only the interval
        // from 1 s to 2 s is on, since the decision at 1 s is true.
        assert_eq!(ring.ring_sum(10.0), 1.0);
    }

    #[test]
    fn empty_history_ring_is_inert() {
        let mut ring = HistoryRing::new();
        ring.insert(5, true);
        assert_eq!(ring.end_time(), 0);
        assert_eq!(ring.ring_sum(1.0), 0.0);
    }

    #[test]
    fn init_sets_the_starting_state() {
        let mut endpointer = EnergyEndpointer::new();
        endpointer.init(&EnergyEndpointerParams::new());
        // The history holds the time -1 until the first frame.
        assert_eq!(endpointer.status(), (EpStatus::PreSpeech, -1));
        assert!(!endpointer.estimating_environment());
        assert_eq!(endpointer.time_to_frame(0.4), 40);
        assert_eq!(endpointer.start_lag, 20);
        // 8000 / 57.143 is just below 140, and the lag is truncated.
        assert_eq!(endpointer.end_lag, 139);
    }

    #[test]
    fn end_session_stays_post_speech() {
        let mut endpointer = EnergyEndpointer::new();
        endpointer.init(&EnergyEndpointerParams::new());
        endpointer.end_session();
        assert_eq!(endpointer.status().0, EpStatus::PostSpeech);
        let mut rms_out = 0.0_f32;
        endpointer.process_audio_frame(10_000, &[100; 80], Some(&mut rms_out));
        assert_eq!(endpointer.status().0, EpStatus::PostSpeech);
        assert_eq!(rms_out, -2000.0);
    }

    #[test]
    fn user_input_mode_clears_estimation() {
        let mut endpointer = EnergyEndpointer::new();
        endpointer.init(&EnergyEndpointerParams::new());
        endpointer.set_environment_estimation_mode();
        assert!(endpointer.estimating_environment());
        endpointer.set_user_input_mode();
        assert!(!endpointer.estimating_environment());
    }
}
