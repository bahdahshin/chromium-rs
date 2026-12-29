// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/video_cadence_estimator.{h,cc}`.
//!
//! The histogram `Media.VideoRenderer.CadenceChanges` is recorded in the
//! [`Histograms`] of the estimator. Each estimator has its own, which
//! [`VideoCadenceEstimator::histograms`] returns. The C++ uses the global UMA
//! state.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

use crate::time_util::{div_f64, mul_f32, mul_f64, ratio};

/// `kMinimumCadenceDurationMs`.
pub const MINIMUM_CADENCE_DURATION_MS: i64 = 100;
/// `kVariableFPSFactor`.
pub const VARIABLE_FPS_FACTOR: f64 = 0.55;
/// `kConstantFPSFactor`.
pub const CONSTANT_FPS_FACTOR: f64 = 0.45;

/// The name of the histogram of cadence changes.
const CADENCE_CHANGES_HISTOGRAM: &str = "Media.VideoRenderer.CadenceChanges";

/// `HistogramCadenceChangeCount`: `UMA_HISTOGRAM_CUSTOM_COUNTS` with 1 to 10.
fn histogram_cadence_change_count(histograms: &Histograms, cadence_changes: i32) {
    histograms.record(CADENCE_CHANGES_HISTOGRAM, i64::from(cadence_changes));
}

/// `ConstructCadence(int k, int n)`: spreads `k` frames over `n` render
/// intervals, so that the cadence has `n` values.
///
/// Crashes when `n` is zero. The C++ divides by it.
pub fn construct_cadence(k: i32, n: i32) -> Vec<i32> {
    assert!(n > 0, "construct_cadence needs n > 0");
    let quotient = k / n;
    let mut output = Vec::with_capacity(n as usize);
    let mut target_accumulate: i32 = 0;
    let mut actual_accumulate: i32 = 0;
    for i in 0..n {
        target_accumulate = target_accumulate.wrapping_add(k);
        let target_current = target_accumulate.wrapping_sub(actual_accumulate);
        let value = if (i == 0 && k < n)
            || target_current.wrapping_mul(2)
                >= n.wrapping_mul(quotient.wrapping_mul(2).wrapping_add(1))
        {
            quotient.wrapping_add(1)
        } else {
            quotient
        };
        output.push(value);
        actual_accumulate = actual_accumulate.wrapping_add(value.wrapping_mul(n));
    }
    output
}

/// `ConstructSimpleCadence`: a cadence of one value, for a frame rate that is
/// close to a whole number of render intervals. Writes how long the cadence
/// stays within `max_acceptable_drift` to `time_until_max_drift`.
pub fn construct_simple_cadence(
    perfect_cadence: f64,
    max_acceptable_drift: TimeDelta,
    time_until_max_drift: &mut TimeDelta,
) -> Vec<i32> {
    // C++ `int cadence_value = round(perfect_cadence)`. Out-of-range values
    // saturate here.
    let mut cadence_value = perfect_cadence.round() as i32;
    if cadence_value < 0 {
        return Vec::new();
    }
    if cadence_value == 0 {
        cadence_value = 1;
    }

    let result = construct_cadence(cadence_value, 1);
    let error = (1.0 - perfect_cadence / f64::from(cadence_value)).abs();
    *time_until_max_drift = div_f64(max_acceptable_drift, error);
    result
}

/// `VideoCadenceEstimator`.
pub struct VideoCadenceEstimator {
    /// `cadence_`.
    cadence: Vec<i32>,
    /// `pending_cadence_`.
    pending_cadence: Vec<i32>,
    /// `render_intervals_cadence_held_`.
    render_intervals_cadence_held: i32,
    /// `cadence_hysteresis_threshold_`.
    cadence_hysteresis_threshold: TimeDelta,
    /// `first_update_call_`.
    first_update_call: bool,
    /// `cadence_changes_`.
    cadence_changes: i32,
    /// `minimum_time_until_max_drift_`.
    minimum_time_until_max_drift: TimeDelta,
    /// `is_variable_frame_rate_`.
    is_variable_frame_rate: bool,
    /// `last_render_interval_`.
    last_render_interval: TimeDelta,
    /// The histograms that this estimator records into.
    histograms: Histograms,
}

impl VideoCadenceEstimator {
    /// `VideoCadenceEstimator(base::TimeDelta minimum_time_until_max_drift)`.
    pub fn new(minimum_time_until_max_drift: TimeDelta) -> Self {
        let mut estimator = Self {
            cadence: Vec::new(),
            pending_cadence: Vec::new(),
            render_intervals_cadence_held: 0,
            cadence_hysteresis_threshold: TimeDelta::from_millis(MINIMUM_CADENCE_DURATION_MS),
            first_update_call: true,
            cadence_changes: 0,
            minimum_time_until_max_drift,
            is_variable_frame_rate: false,
            last_render_interval: TimeDelta::ZERO,
            histograms: Histograms::default(),
        };
        estimator.reset();
        estimator
    }

    /// The histograms that this estimator records into.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// `Reset`. Keeps the render interval and the threshold.
    pub fn reset(&mut self) {
        self.cadence.clear();
        self.pending_cadence.clear();
        self.cadence_changes = 0;
        self.render_intervals_cadence_held = 0;
        self.first_update_call = true;
    }

    /// `UpdateCadenceEstimate`: returns whether the cadence changed.
    pub fn update_cadence_estimate(
        &mut self,
        render_interval: TimeDelta,
        frame_duration: TimeDelta,
        frame_duration_deviation: TimeDelta,
        max_acceptable_drift: TimeDelta,
    ) -> bool {
        debug_assert!(render_interval > TimeDelta::ZERO);
        debug_assert!(frame_duration > TimeDelta::ZERO);

        let mut render_interval_changed = false;
        const RENDER_INTERVAL_CHANGE_THRESHOLD: f32 = 0.1;
        if self.last_render_interval > TimeDelta::ZERO
            && magnitude(self.last_render_interval - render_interval)
                > mul_f32(self.last_render_interval, RENDER_INTERVAL_CHANGE_THRESHOLD)
        {
            render_interval_changed = true;
        }
        self.last_render_interval = render_interval;

        if frame_duration_deviation > mul_f64(render_interval, VARIABLE_FPS_FACTOR) {
            self.is_variable_frame_rate = true;
        } else if frame_duration_deviation < mul_f64(render_interval, CONSTANT_FPS_FACTOR) {
            self.is_variable_frame_rate = false;
        }

        if self.is_variable_frame_rate || frame_duration > TimeDelta::from_millis(100) {
            self.render_intervals_cadence_held = 0;
            if !self.cadence.is_empty() {
                self.cadence.clear();
                return true;
            }
            return false;
        }

        let mut time_until_max_drift = TimeDelta::ZERO;
        let new_cadence = self.calculate_cadence(
            render_interval,
            frame_duration,
            max_acceptable_drift,
            &mut time_until_max_drift,
        );

        if self.first_update_call {
            debug_assert_eq!(self.cadence_changes, 0);
            self.first_update_call = false;
            histogram_cadence_change_count(&self.histograms, 0);
        }

        if render_interval_changed && new_cadence != self.cadence {
            self.update_cadence_internal(new_cadence);
            return true;
        }

        if new_cadence == self.cadence {
            self.render_intervals_cadence_held = 0;
            return false;
        }

        let mut update_pending_cadence = true;
        if new_cadence == self.pending_cadence
            || self.cadence_hysteresis_threshold <= render_interval
        {
            self.render_intervals_cadence_held = self.render_intervals_cadence_held.wrapping_add(1);
            if render_interval.mul(i64::from(self.render_intervals_cadence_held))
                >= self.cadence_hysteresis_threshold
            {
                self.update_cadence_internal(new_cadence);
                return true;
            }
            update_pending_cadence = false;
        }

        // The C++ logs the hysteresis here (DVLOG).
        if update_pending_cadence {
            self.pending_cadence = new_cadence;
            self.render_intervals_cadence_held = 1;
        }
        false
    }

    /// `UpdateCadenceInternal`: makes `new_cadence` the cadence.
    fn update_cadence_internal(&mut self, new_cadence: Vec<i32>) {
        // The C++ logs the switch here (DVLOG), with the time until the drift.
        self.cadence = new_cadence;
        self.cadence_changes = self.cadence_changes.wrapping_add(1);
        histogram_cadence_change_count(&self.histograms, self.cadence_changes);
    }

    /// `has_cadence`.
    pub fn has_cadence(&self) -> bool {
        !self.cadence.is_empty()
    }

    /// `GetCadenceForFrame`: the number of display intervals that frame
    /// `frame_number` is shown for. The cadence must not be empty. Returns 0 if
    /// it is.
    pub fn get_cadence_for_frame(&self, frame_number: u64) -> i32 {
        debug_assert!(self.has_cadence());
        let len = self.cadence.len() as u64;
        match frame_number.checked_rem(len) {
            Some(index) => self.cadence.get(index as usize).copied().unwrap_or(0),
            None => 0,
        }
    }

    /// `set_cadence_hysteresis_threshold_for_testing`.
    pub fn set_cadence_hysteresis_threshold_for_testing(&mut self, threshold: TimeDelta) {
        self.cadence_hysteresis_threshold = threshold;
    }

    /// `avg_cadence_for_testing`: the mean of the cadence, or 0 when it is
    /// empty.
    pub fn avg_cadence_for_testing(&self) -> f64 {
        if !self.has_cadence() {
            return 0.0;
        }
        let sum = self
            .cadence
            .iter()
            .fold(0_i32, |sum, &value| sum.wrapping_add(value));
        f64::from(sum) / self.cadence.len() as f64
    }

    /// `cadence_size_for_testing`.
    pub fn cadence_size_for_testing(&self) -> usize {
        self.cadence.len()
    }

    /// `GetCadenceForTesting`: the cadence as text, such as `[3:2]`.
    pub fn get_cadence_for_testing(&self) -> String {
        cadence_to_string(&self.cadence)
    }

    /// `HasSimpleCadence(render_interval, frame_duration)`, with the default
    /// minimum of 8 seconds.
    pub fn has_simple_cadence(render_interval: TimeDelta, frame_duration: TimeDelta) -> bool {
        Self::has_simple_cadence_with_minimum(
            render_interval,
            frame_duration,
            TimeDelta::from_secs(8),
        )
    }

    /// `HasSimpleCadence` with `minimum_time_until_max_drift`.
    pub fn has_simple_cadence_with_minimum(
        render_interval: TimeDelta,
        frame_duration: TimeDelta,
        minimum_time_until_max_drift: TimeDelta,
    ) -> bool {
        if render_interval == TimeDelta::ZERO {
            return false;
        }

        let perfect_cadence = ratio(frame_duration, render_interval);
        let mut time_until_max_drift = TimeDelta::ZERO;
        let cadence =
            construct_simple_cadence(perfect_cadence, render_interval, &mut time_until_max_drift);
        !cadence.is_empty() && time_until_max_drift >= minimum_time_until_max_drift
    }

    /// `CalculateCadence`: the cadence that the frames of `frame_duration` fit
    /// into `render_interval` with, within `max_acceptable_drift`. Writes the
    /// time until the drift is too large to `time_until_max_drift`.
    fn calculate_cadence(
        &self,
        render_interval: TimeDelta,
        frame_duration: TimeDelta,
        max_acceptable_drift: TimeDelta,
        time_until_max_drift: &mut TimeDelta,
    ) -> Vec<i32> {
        let perfect_cadence = ratio(frame_duration, render_interval);

        if max_acceptable_drift >= self.minimum_time_until_max_drift {
            return construct_simple_cadence(
                perfect_cadence,
                max_acceptable_drift,
                time_until_max_drift,
            );
        }

        let drift_ratio = ratio(max_acceptable_drift, self.minimum_time_until_max_drift);
        let minimum_acceptable_cadence = perfect_cadence / (1.0 + drift_ratio);
        let maximum_acceptable_cadence = perfect_cadence / (1.0 - drift_ratio);

        const MAX_CADENCE_SIZE: i32 = 5;
        let mut best_error = 0.0_f64;
        let mut best_n: i32 = 0;
        let mut best_k: i32 = 0;
        for n in 1..=MAX_CADENCE_SIZE {
            let n_f = f64::from(n);
            if (minimum_acceptable_cadence * n_f).floor()
                < (maximum_acceptable_cadence * n_f).floor()
            {
                // C++ `int k = round(perfect_cadence * n)`.
                let k = (perfect_cadence * n_f).round() as i32;
                let error = (1.0 - perfect_cadence * n_f / f64::from(k)).abs();
                if best_n == 0 || error < best_error * 0.99 {
                    best_error = error;
                    best_k = k;
                    best_n = n;
                }
            }
        }

        if best_n == 0 {
            let cadence = construct_simple_cadence(
                perfect_cadence,
                max_acceptable_drift,
                time_until_max_drift,
            );
            if !cadence.is_empty() && *time_until_max_drift >= self.minimum_time_until_max_drift {
                return cadence;
            }
            return Vec::new();
        }

        let best_result = construct_cadence(best_k, best_n);
        *time_until_max_drift = div_f64(max_acceptable_drift, best_error);
        best_result
    }
}

/// `TimeDelta::magnitude`: the absolute value.
fn magnitude(delta: TimeDelta) -> TimeDelta {
    if delta < TimeDelta::ZERO {
        -delta
    } else {
        delta
    }
}

/// `CadenceToString`: `[]` for an empty cadence, else the values joined by `:`.
pub fn cadence_to_string(cadence: &[i32]) -> String {
    match cadence.split_last() {
        None => String::from("[]"),
        Some((last, rest)) => {
            let mut text = String::from("[");
            for value in rest {
                text.push_str(&value.to_string());
                text.push(':');
            }
            text.push_str(&last.to_string());
            text.push(']');
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time_util::{div_f64, mul_f64};

    /// `kMinimumAcceptableTimeBetweenGlitches`.
    fn minimum_acceptable_time_between_glitches() -> TimeDelta {
        TimeDelta::from_secs(8)
    }

    fn ntsc(fps: f64) -> f64 {
        fps / 1.001
    }

    /// `Interval(hertz)`: `base::Seconds(1.0 / hertz)`.
    fn interval(hertz: f64) -> TimeDelta {
        TimeDelta::from_secs_f64(1.0 / hertz)
    }

    /// `CreateCadenceFromString`: `[3:2]` gives `[3, 2]`, and `[]` gives an
    /// empty vector.
    fn create_cadence_from_string(cadence: &str) -> Vec<i32> {
        assert!(cadence.starts_with('['));
        assert!(cadence.ends_with(']'));
        let inner = cadence.get(1..cadence.len() - 1).unwrap_or("");
        if inner.is_empty() {
            return Vec::new();
        }
        inner
            .split(':')
            .map(|token| {
                let value = token.trim().parse::<i32>();
                assert!(value.is_ok(), "{token}");
                value.unwrap_or(0)
            })
            .collect()
    }

    fn verify_cadence_vector_with_custom_deviation_and_drift(
        estimator: &mut VideoCadenceEstimator,
        frame_hertz: f64,
        render_hertz: f64,
        deviation: TimeDelta,
        acceptable_drift: TimeDelta,
        expected_cadence: &str,
    ) {
        let expected_cadence_vector = create_cadence_from_string(expected_cadence);
        estimator.reset();
        let cadence_changed = estimator.update_cadence_estimate(
            interval(render_hertz),
            interval(frame_hertz),
            deviation,
            acceptable_drift,
        );
        assert_eq!(cadence_changed, estimator.has_cadence());
        assert_eq!(expected_cadence_vector.is_empty(), !estimator.has_cadence());
        if expected_cadence_vector.is_empty() || !estimator.has_cadence() {
            return;
        }
        assert_eq!(
            expected_cadence_vector.len(),
            estimator.cadence_size_for_testing()
        );
        for i in 0..expected_cadence_vector.len() * 2 {
            let expected = expected_cadence_vector[i % expected_cadence_vector.len()];
            assert_eq!(expected, estimator.get_cadence_for_frame(i as u64));
        }
    }

    fn verify_cadence_vector_with_custom_drift(
        estimator: &mut VideoCadenceEstimator,
        frame_hertz: f64,
        render_hertz: f64,
        acceptable_drift: TimeDelta,
        expected_cadence: &str,
    ) {
        verify_cadence_vector_with_custom_deviation_and_drift(
            estimator,
            frame_hertz,
            render_hertz,
            TimeDelta::ZERO,
            acceptable_drift,
            expected_cadence,
        );
    }

    fn verify_cadence_vector_with_custom_deviation(
        estimator: &mut VideoCadenceEstimator,
        frame_hertz: f64,
        render_hertz: f64,
        deviation: TimeDelta,
        expected_cadence: &str,
    ) {
        let acceptable_drift =
            std::cmp::max(div_f64(interval(frame_hertz), 2.0), interval(render_hertz));
        verify_cadence_vector_with_custom_deviation_and_drift(
            estimator,
            frame_hertz,
            render_hertz,
            deviation,
            acceptable_drift,
            expected_cadence,
        );
    }

    fn verify_cadence_vector(
        estimator: &mut VideoCadenceEstimator,
        frame_hertz: f64,
        render_hertz: f64,
        expected_cadence: &str,
    ) {
        let acceptable_drift =
            std::cmp::max(div_f64(interval(frame_hertz), 2.0), interval(render_hertz));
        verify_cadence_vector_with_custom_deviation_and_drift(
            estimator,
            frame_hertz,
            render_hertz,
            TimeDelta::ZERO,
            acceptable_drift,
            expected_cadence,
        );
    }

    #[test]
    fn cadence_calculations() {
        let mut estimator = VideoCadenceEstimator::new(minimum_acceptable_time_between_glitches());
        estimator.set_cadence_hysteresis_threshold_for_testing(TimeDelta::ZERO);
        let empty_cadence = "[]";
        verify_cadence_vector(&mut estimator, 1.0, ntsc(60.0), empty_cadence);
        verify_cadence_vector(&mut estimator, 24.0, 60.0, "[3:2]");
        verify_cadence_vector(&mut estimator, ntsc(24.0), 60.0, "[3:2]");
        verify_cadence_vector(&mut estimator, 24.0, ntsc(60.0), "[3:2]");
        verify_cadence_vector(&mut estimator, 25.0, 60.0, "[2:3:2:3:2]");
        verify_cadence_vector(&mut estimator, ntsc(25.0), 60.0, "[2:3:2:3:2]");
        verify_cadence_vector(&mut estimator, 25.0, ntsc(60.0), "[2:3:2:3:2]");
        verify_cadence_vector(&mut estimator, 30.0, 60.0, "[2]");
        verify_cadence_vector(&mut estimator, ntsc(30.0), 60.0, "[2]");
        verify_cadence_vector(&mut estimator, 29.5, 60.0, empty_cadence);
        verify_cadence_vector(&mut estimator, 50.0, 60.0, "[1:1:2:1:1]");
        verify_cadence_vector(&mut estimator, ntsc(50.0), 60.0, "[1:1:2:1:1]");
        verify_cadence_vector(&mut estimator, 50.0, ntsc(60.0), "[1:1:2:1:1]");
        verify_cadence_vector(&mut estimator, ntsc(60.0), 60.0, "[1]");
        verify_cadence_vector(&mut estimator, 60.0, ntsc(60.0), "[1]");
        verify_cadence_vector(&mut estimator, 120.0, 60.0, "[1:0]");
        verify_cadence_vector(&mut estimator, ntsc(120.0), 60.0, "[1:0]");
        verify_cadence_vector(&mut estimator, 120.0, ntsc(60.0), "[1:0]");
        verify_cadence_vector(&mut estimator, 120.0, 24.0, "[1:0:0:0:0]");
        verify_cadence_vector(&mut estimator, 120.0, 48.0, "[1:0:0:1:0]");
        verify_cadence_vector(&mut estimator, 120.0, 72.0, "[1:0:1:0:1]");
        verify_cadence_vector(&mut estimator, 90.0, 60.0, "[1:0:1]");
        verify_cadence_vector(&mut estimator, ntsc(24.0), 50.0, empty_cadence);
        verify_cadence_vector(&mut estimator, 24.0, 50.0, empty_cadence);
        verify_cadence_vector(&mut estimator, ntsc(25.0), 50.0, "[2]");
        verify_cadence_vector(&mut estimator, 25.0, 50.0, "[2]");
        verify_cadence_vector(&mut estimator, ntsc(30.0), 50.0, "[2:1:2]");
        verify_cadence_vector(&mut estimator, 30.0, 50.0, "[2:1:2]");
        verify_cadence_vector(&mut estimator, ntsc(60.0), 50.0, empty_cadence);
        verify_cadence_vector(&mut estimator, 60.0, 50.0, empty_cadence);
    }

    #[test]
    fn cadence_calculation_with_large_drift() {
        let mut estimator = VideoCadenceEstimator::new(minimum_acceptable_time_between_glitches());
        estimator.set_cadence_hysteresis_threshold_for_testing(TimeDelta::ZERO);
        let drift = TimeDelta::from_hours(1);
        verify_cadence_vector_with_custom_drift(&mut estimator, 1.0, ntsc(60.0), drift, "[]");
        verify_cadence_vector_with_custom_drift(&mut estimator, 30.0, 60.0, drift, "[2]");
        verify_cadence_vector_with_custom_drift(&mut estimator, ntsc(30.0), 60.0, drift, "[2]");
        verify_cadence_vector_with_custom_drift(&mut estimator, 30.0, ntsc(60.0), drift, "[2]");
        verify_cadence_vector_with_custom_drift(&mut estimator, 25.0, 60.0, drift, "[2]");
        verify_cadence_vector_with_custom_drift(&mut estimator, ntsc(25.0), 60.0, drift, "[2]");
        verify_cadence_vector_with_custom_drift(&mut estimator, 25.0, ntsc(60.0), drift, "[2]");
        verify_cadence_vector_with_custom_drift(&mut estimator, 120.0, 24.0, drift, "[1]");
        verify_cadence_vector_with_custom_drift(&mut estimator, 120.0, 48.0, drift, "[1]");
        verify_cadence_vector_with_custom_drift(&mut estimator, 120.0, 72.0, drift, "[1]");
        verify_cadence_vector_with_custom_drift(&mut estimator, 90.0, 60.0, drift, "[1]");
    }

    #[test]
    fn simple_cadence_test() {
        let simple_cadence = VideoCadenceEstimator::has_simple_cadence_with_minimum(
            interval(60.0),
            interval(30.0),
            minimum_acceptable_time_between_glitches(),
        );
        assert!(simple_cadence);
        let simple_cadence = VideoCadenceEstimator::has_simple_cadence_with_minimum(
            interval(60.0),
            interval(24.0),
            minimum_acceptable_time_between_glitches(),
        );
        assert!(!simple_cadence);
    }

    #[test]
    fn cadence_calculation_with_large_deviation() {
        let mut estimator = VideoCadenceEstimator::new(minimum_acceptable_time_between_glitches());
        estimator.set_cadence_hysteresis_threshold_for_testing(TimeDelta::ZERO);
        let deviation = TimeDelta::from_millis(30);
        verify_cadence_vector_with_custom_deviation(&mut estimator, 1.0, 60.0, deviation, "[]");
        verify_cadence_vector_with_custom_deviation(&mut estimator, 30.0, 60.0, deviation, "[]");
        verify_cadence_vector_with_custom_deviation(&mut estimator, 25.0, 60.0, deviation, "[]");
        verify_cadence_vector_with_custom_deviation(
            &mut estimator,
            60.0,
            12.0,
            deviation,
            "[1:0:0:0:0]",
        );
    }

    #[test]
    fn cadence_varies_with_acceptable_drift() {
        let mut estimator = VideoCadenceEstimator::new(minimum_acceptable_time_between_glitches());
        estimator.set_cadence_hysteresis_threshold_for_testing(TimeDelta::ZERO);
        let render_interval = interval(ntsc(60.0));
        let frame_interval = interval(120.0);
        let mut acceptable_drift = div_f64(frame_interval, 2.0);
        assert!(!estimator.update_cadence_estimate(
            render_interval,
            frame_interval,
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(!estimator.has_cadence());
        acceptable_drift = render_interval;
        assert!(estimator.update_cadence_estimate(
            render_interval,
            frame_interval,
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(estimator.has_cadence());
        assert_eq!("[1:0]", estimator.get_cadence_for_testing());
    }

    #[test]
    fn cadence_varies_with_acceptable_glitch_time() {
        let mut estimator = VideoCadenceEstimator::new(minimum_acceptable_time_between_glitches());
        estimator.set_cadence_hysteresis_threshold_for_testing(TimeDelta::ZERO);
        let render_interval = interval(ntsc(60.0));
        let frame_interval = interval(120.0);
        let acceptable_drift = div_f64(frame_interval, 2.0);
        assert!(!estimator.update_cadence_estimate(
            render_interval,
            frame_interval,
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(!estimator.has_cadence());

        let mut permissive_estimator =
            VideoCadenceEstimator::new(div_f64(minimum_acceptable_time_between_glitches(), 2.0));
        permissive_estimator.set_cadence_hysteresis_threshold_for_testing(TimeDelta::ZERO);
        assert!(permissive_estimator.update_cadence_estimate(
            render_interval,
            frame_interval,
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(permissive_estimator.has_cadence());
        assert_eq!("[1:0]", permissive_estimator.get_cadence_for_testing());
    }

    #[test]
    fn cadence_hysteresis_prevents_oscillation() {
        let mut estimator = VideoCadenceEstimator::new(minimum_acceptable_time_between_glitches());
        let render_interval = interval(30.0);
        let frame_interval = interval(60.0);
        let acceptable_drift = div_f64(frame_interval, 2.0);
        estimator.set_cadence_hysteresis_threshold_for_testing(render_interval.mul(2));
        assert!(!estimator.update_cadence_estimate(
            render_interval,
            frame_interval,
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(!estimator.has_cadence());
        assert!(estimator.update_cadence_estimate(
            render_interval,
            frame_interval,
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(estimator.has_cadence());
        assert!(!estimator.update_cadence_estimate(
            render_interval,
            mul_f64(frame_interval, 0.75),
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(estimator.has_cadence());
        assert!(!estimator.update_cadence_estimate(
            render_interval,
            frame_interval,
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(estimator.has_cadence());
        assert!(!estimator.update_cadence_estimate(
            render_interval,
            mul_f64(frame_interval, 0.75),
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(estimator.has_cadence());
        assert!(estimator.update_cadence_estimate(
            render_interval,
            mul_f64(frame_interval, 0.75),
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(!estimator.has_cadence());
    }

    #[test]
    fn render_interval_changing_skips_hystersis() {
        let mut estimator = VideoCadenceEstimator::new(minimum_acceptable_time_between_glitches());
        let render_interval = interval(60.0);
        let frame_interval = interval(30.0);
        let acceptable_drift = div_f64(frame_interval, 2.0);
        estimator.set_cadence_hysteresis_threshold_for_testing(render_interval.mul(4));
        let mut it_count = 0;
        while !estimator.has_cadence() {
            estimator.update_cadence_estimate(
                render_interval,
                frame_interval,
                TimeDelta::ZERO,
                acceptable_drift,
            );
            it_count += 1;
            assert!(it_count <= 4);
        }
        assert!(estimator.update_cadence_estimate(
            render_interval.mul(2),
            frame_interval,
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(estimator.has_cadence());
        assert!(!estimator.update_cadence_estimate(
            mul_f64(render_interval.mul(2), 0.91),
            frame_interval,
            TimeDelta::ZERO,
            acceptable_drift
        ));
        assert!(estimator.has_cadence());
    }
}
