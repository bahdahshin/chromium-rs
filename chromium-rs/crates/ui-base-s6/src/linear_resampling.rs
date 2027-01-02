// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::LinearResampling`: linear extrapolation and interpolation of input
//! events to a frame time. Port of `ui/base/prediction/linear_resampling.{h,cc}`.
//!
//! The C++ reads its features from the global `base::FeatureList`. Here the
//! predictor is given the feature list it reads, as a copy taken at
//! construction.

use std::cell::Cell;
use std::collections::VecDeque;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::time::{TimeDelta, TimeTicks};
use ui_base_s1::ui_base_features::{
    PREDICTION_TYPE_FRAMES_BASED, PREDICTOR_NAME_LINEAR_RESAMPLING, RESAMPLE_LATENCY_MODE_FIXED_MS,
    RESAMPLE_LATENCY_MODE_PARAM, RESAMPLE_LATENCY_VALUE_PARAM, RESAMPLE_SCROLL_EVENTS_LATENCY,
    RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION,
};
use ui_base_s5::input_predictor::{InputData, InputPredictor, MAX_TIME_DELTA, TIME_INTERVAL};
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::scale_vector2d_uniform;

/// The number of events that a prediction needs.
const NUM_EVENTS_FOR_RESAMPLING: usize = 2;

/// Minimum time difference between the last two consecutive events before
/// attempting to resample.
const RESAMPLE_MIN_DELTA: TimeDelta = TimeDelta::from_millis(2);

/// Maximum time to predict forward from the last event, to avoid predicting
/// too far into the future. This time is further bounded by 50% of the last
/// time delta.
const RESAMPLE_MAX_PREDICTION: TimeDelta = TimeDelta::from_millis(8);

/// This value is related to kResamplingScrollEventsExperimentalPrediction and
/// may be adjusted based on experimentation results. The latency calculation
/// relies on the field trial values, which do not exist when the code ships,
/// so this constant is used for the latency calculation.
const PREDICT_FRAME_AHEAD_BY: f64 = 0.375;

/// Aligns events to a few milliseconds before frame_time. This makes the
/// resampling either interpolate or extrapolate a closer future time, so that
/// the resampled result is more accurate and has less noise.
const RESAMPLE_LATENCY: TimeDelta = TimeDelta::from_millis(-5);

/// `base::Milliseconds(double)`: truncates the value to microseconds.
fn milliseconds_f64(ms: f64) -> TimeDelta {
    TimeDelta::from_micros((ms * 1000.0) as i64)
}

/// `TimeDelta * double`, truncated to microseconds.
fn mul_f64(delta: TimeDelta, factor: f64) -> TimeDelta {
    TimeDelta::from_micros((delta.in_micros() as f64 * factor) as i64)
}

/// `TimeDelta / TimeDelta` as a floating point ratio.
fn ratio(numerator: TimeDelta, denominator: TimeDelta) -> f64 {
    numerator.in_micros() as f64 / denominator.in_micros() as f64
}

/// Returns the position at `sample_time` by linearly interpolating or
/// extrapolating `a` and `b`.
fn lerp(a: &InputData, b: &InputData, sample_time: TimeTicks) -> PointF {
    let alpha = ratio(sample_time - a.time_stamp, a.time_stamp - b.time_stamp) as f32;
    a.pos + scale_vector2d_uniform(&(a.pos - b.pos), alpha)
}

/// Returns the latency for the `kResampleScrollEventsLatency` feature, which
/// its `mode` and `value` parameters control.
fn get_resample_scroll_event_latency(
    features: &FeatureList,
    frame_interval: TimeDelta,
) -> TimeDelta {
    let mode_param = RESAMPLE_LATENCY_MODE_PARAM;
    let mode = features
        .param(mode_param.feature, mode_param.name)
        .unwrap_or(mode_param.default);
    let value = RESAMPLE_LATENCY_VALUE_PARAM.get(features);
    if mode == RESAMPLE_LATENCY_MODE_FIXED_MS {
        milliseconds_f64(value)
    } else {
        // kFractional
        mul_f64(frame_interval, value)
    }
}

/// `ui::LinearResampling`.
#[derive(Debug)]
pub struct LinearResampling {
    features: FeatureList,
    /// The last events received, the newest first.
    events_queue: VecDeque<InputData>,
    /// The time between the last two events.
    events_dt: TimeDelta,
    /// Caches `resample_latency` and recalculates it only when the frame
    /// interval changes, as `LatencyCalculator` does.
    cached_frame_interval: Cell<TimeDelta>,
    cached_resample_latency: Cell<TimeDelta>,
}

impl LinearResampling {
    /// Creates a predictor that reads the features in `features`.
    pub fn new(features: FeatureList) -> Self {
        Self {
            features,
            events_queue: VecDeque::new(),
            events_dt: TimeDelta::default(),
            cached_frame_interval: Cell::new(TimeDelta::default()),
            cached_resample_latency: Cell::new(TimeDelta::default()),
        }
    }

    /// `LatencyCalculator::CalculateLatency`.
    fn calculate_latency(&self, frame_interval: TimeDelta) -> TimeDelta {
        // If kResampleScrollEventsLatency is enabled, it takes precedence over
        // kResamplingScrollEventsExperimentalPrediction for latency calculation.
        if self.features.is_enabled(&RESAMPLE_SCROLL_EVENTS_LATENCY) {
            return get_resample_scroll_event_latency(&self.features, frame_interval);
        }

        // Otherwise, use kResamplingScrollEventsExperimentalPrediction settings.
        let prediction_type = field_trial_param(
            &self.features,
            &RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION,
            "mode",
        );
        if prediction_type != PREDICTION_TYPE_FRAMES_BASED {
            let feature_enabled = self
                .features
                .is_enabled(&RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION);
            // If the feature is enabled and no field trial is active, the
            // default is kPredictFrameAheadBy. Tests that set up field trials
            // need not hit this path, since they test specific latency values.
            let ahead = if feature_enabled {
                mul_f64(frame_interval, PREDICT_FRAME_AHEAD_BY)
            } else {
                TimeDelta::default()
            };
            return RESAMPLE_LATENCY + ahead;
        }

        // `base::StringToDouble` fails on an empty string, on a value that
        // overflows to infinity and on a string with leading or trailing
        // characters, and then the latency is 0.5. Rust's parser also takes
        // "inf" and "NaN", which `base::StringToDouble` does not, so a
        // non-finite result is rejected here too.
        let latency = field_trial_param(
            &self.features,
            &RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION,
            "latency",
        )
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .unwrap_or(0.5);
        mul_f64(frame_interval, latency) + RESAMPLE_LATENCY
    }

    /// `LatencyCalculator::GetResampleLatencyInternal`.
    fn resample_latency_internal(&self, frame_interval: TimeDelta) -> TimeDelta {
        // Recalculate only when `frame_interval` changes.
        if frame_interval != self.cached_frame_interval.get()
            || self.cached_resample_latency.get().in_micros() == 0
        {
            self.cached_frame_interval.set(frame_interval);
            self.cached_resample_latency
                .set(self.calculate_latency(frame_interval));
        }
        self.cached_resample_latency.get()
    }
}

impl Default for LinearResampling {
    fn default() -> Self {
        Self::new(FeatureList::default())
    }
}

/// `GetFieldTrialParamValueByFeature`: the parameter, or "" if it is not set.
fn field_trial_param<'a>(features: &'a FeatureList, feature: &Feature, name: &str) -> &'a str {
    features.param(feature, name).unwrap_or("")
}

impl InputPredictor for LinearResampling {
    fn get_name(&self) -> &'static str {
        PREDICTOR_NAME_LINEAR_RESAMPLING
    }

    fn reset(&mut self) {
        self.events_queue.clear();
    }

    fn update(&mut self, new_input: &InputData) {
        // The last input received is at least kMaxDeltaTime away, so it is a
        // new trajectory.
        if let Some(front) = self.events_queue.front() {
            if new_input.time_stamp - front.time_stamp > MAX_TIME_DELTA {
                self.reset();
            }
        }

        // Queue the new event.
        self.events_queue.push_front(*new_input);
        if self.events_queue.len() > NUM_EVENTS_FOR_RESAMPLING {
            self.events_queue.pop_back();
        }
        assert!(self.events_queue.len() <= NUM_EVENTS_FOR_RESAMPLING);

        if let (Some(newest), Some(oldest)) = (
            self.events_queue.front(),
            self.events_queue.get(NUM_EVENTS_FOR_RESAMPLING - 1),
        ) {
            if self.events_queue.len() == NUM_EVENTS_FOR_RESAMPLING {
                self.events_dt = newest.time_stamp - oldest.time_stamp;
            }
        }
    }

    fn has_prediction(&self) -> bool {
        self.events_queue.len() == NUM_EVENTS_FOR_RESAMPLING && self.events_dt >= RESAMPLE_MIN_DELTA
    }

    fn generate_prediction(
        &mut self,
        frame_time: TimeTicks,
        frame_interval: TimeDelta,
    ) -> Option<InputData> {
        if !self.has_prediction() {
            return None;
        }
        let (Some(newest), Some(oldest)) = (
            self.events_queue.front().copied(),
            self.events_queue.get(1).copied(),
        ) else {
            return None;
        };

        let resample_latency = self.resample_latency(frame_interval);
        let mut sample_time = frame_time + resample_latency;

        // Clamping shouldn't affect prediction experiment, as we're predicting
        // further in the future.
        if !self
            .features
            .is_enabled(&RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION)
        {
            let half_delta = mul_f64(self.events_dt, 0.5);
            // std::min(kResampleMaxPrediction, events_dt_ / 2.0)
            let max_prediction = if half_delta < RESAMPLE_MAX_PREDICTION {
                half_delta
            } else {
                RESAMPLE_MAX_PREDICTION
            };
            // std::min(sample_time, events_queue_[0].time_stamp + max_prediction)
            let bound = newest.time_stamp + max_prediction;
            if bound < sample_time {
                sample_time = bound;
            }
        }

        Some(InputData::new(
            lerp(&newest, &oldest, sample_time),
            sample_time,
        ))
    }

    fn time_interval(&self) -> TimeDelta {
        if self.events_queue.len() == NUM_EVENTS_FOR_RESAMPLING {
            return self.events_dt;
        }
        TIME_INTERVAL
    }

    fn resample_latency(&self, frame_interval: TimeDelta) -> TimeDelta {
        self.resample_latency_internal(frame_interval)
    }

    fn applies_resample_latency_internally(&self) -> bool {
        // This internally calculates and applies the resample latency during
        // its own generate_prediction() call.
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `InputPredictorTest::FromMilliseconds`, from the time that
    /// `PredictionUnittestHelpers::GetStaticTimeStampForTests` returns.
    fn from_ms(ms: f64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_micros(123_000_000) + milliseconds_f64(ms))
    }

    const EPSILON: f64 = 0.1;

    fn input(x: f32, y: f32, ms: f64) -> InputData {
        InputData::new(PointF::new(x, y), from_ms(ms))
    }

    /// `InputPredictorTest::ValidatePredictor` with the events and the
    /// predictions at the given times.
    #[allow(clippy::too_many_arguments)]
    fn validate_predictor(
        predictor: &mut dyn InputPredictor,
        events_x: &[f64],
        events_y: &[f64],
        events_time_ms: &[f64],
        prediction_time_ms: &[f64],
        predicted_x: &[f64],
        predicted_y: &[f64],
        frame_interval: TimeDelta,
    ) {
        predictor.reset();
        let mut computed_x = Vec::new();
        let mut computed_y = Vec::new();
        let mut current_prediction_index = 0;
        for i in 0..events_time_ms.len() {
            let data = InputData::new(
                PointF::new(events_x[i] as f32, events_y[i] as f32),
                from_ms(events_time_ms[i]),
            );
            predictor.update(&data);
            if predictor.has_prediction() {
                let result = predictor.generate_prediction(
                    from_ms(prediction_time_ms[current_prediction_index]),
                    frame_interval,
                );
                let result = result.expect("a prediction");
                computed_x.push(result.pos.x() as f64);
                computed_y.push(result.pos.y() as f64);
                assert!(result.time_stamp > TimeTicks::default());
                current_prediction_index += 1;
            }
        }
        assert_eq!(computed_x.len(), predicted_x.len());
        if computed_x.len() == predicted_x.len() {
            for (((cx, cy), px), py) in computed_x
                .iter()
                .zip(&computed_y)
                .zip(predicted_x)
                .zip(predicted_y)
            {
                assert!((cx - px).abs() < EPSILON);
                assert!((cy - py).abs() < EPSILON);
            }
        }
    }

    /// The four-argument `ValidatePredictor`, which uses a frame interval of
    /// zero.
    fn validate(
        predictor: &mut dyn InputPredictor,
        x: &[f64],
        y: &[f64],
        ts: &[f64],
        pred_ts: &[f64],
        pred_x: &[f64],
        pred_y: &[f64],
    ) {
        validate_predictor(
            predictor,
            x,
            y,
            ts,
            pred_ts,
            pred_x,
            pred_y,
            TimeDelta::default(),
        );
    }

    fn features_with_experimental_prediction(
        enabled: bool,
        params: &[(&str, &str)],
    ) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION, enabled);
        for (name, value) in params {
            features.set_param(
                &RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION,
                name,
                value,
            );
        }
        features
    }

    #[test]
    fn get_name() {
        let predictor = LinearResampling::default();
        assert_eq!(predictor.get_name(), "linear_resampling");
    }

    #[test]
    fn should_have_prediction() {
        let mut predictor = LinearResampling::default();
        assert!(!predictor.has_prediction());
        // 1st event.
        predictor.update(&input(0.0, 0.0, 0.0));
        assert!(!predictor.has_prediction());
        // 2nd event.
        predictor.update(&input(0.0, 0.0, 8.0));
        assert!(predictor.has_prediction());
        predictor.reset();
        assert!(!predictor.has_prediction());
    }

    #[test]
    fn resample_min_delta() {
        let mut predictor = LinearResampling::default();
        assert!(!predictor.has_prediction());
        predictor.update(&input(0.0, 0.0, 0.0));
        predictor.update(&input(0.0, 0.0, 1.0));
        // No prediction when last_dt < kResampleMinDelta.
        assert!(!predictor.has_prediction());
        // Has prediction when last_dt >= kResampleMinDelta.
        predictor.update(&input(0.0, 0.0, 3.0));
        assert!(predictor.has_prediction());
        predictor.update(&input(0.0, 0.0, 15.0));
        assert!(predictor.has_prediction());
        // Predictor is reset when dt > kMaxTimeDelta.
        predictor.update(&input(0.0, 0.0, 36.0));
        assert!(!predictor.has_prediction());
    }

    #[test]
    fn resampling_value() {
        let x = [10.0, 20.0, 30.0];
        let y = [5.0, 25.0, 35.0];
        let t = [15.0, 24.0, 32.0];
        // Resample at frame_time = 33 ms, sample_time = 33-5 = 28ms.
        // Resample at frame_time = 41 ms, sample_time = 41-5 = 36ms.
        let mut predictor =
            LinearResampling::new(features_with_experimental_prediction(false, &[]));
        validate(
            &mut predictor,
            &x,
            &y,
            &t,
            &[33.0, 41.0],
            &[24.44, 35.0],
            &[33.89, 40.0],
        );
    }

    #[test]
    fn resampling_max_prediction() {
        let x = [10.0, 20.0];
        let y = [5.0, 10.0];
        let t = [10.0, 30.0];
        // Resample at frame_time = 45 ms, with max_prediction =
        // kResampleMaxPrediction, sample_time = 30 + 8ms = 38ms.
        let mut predictor =
            LinearResampling::new(features_with_experimental_prediction(false, &[]));
        validate(&mut predictor, &x, &y, &t, &[45.0], &[24.0], &[12.0]);
    }

    #[test]
    fn resampling_bound_last_delta() {
        let x = [10.0, 20.0];
        let y = [5.0, 10.0];
        let t = [10.0, 14.0];
        // Resample at frame_time = 20 ms, sample time is bounded by 50% of the
        // last time delta, result in 14 + 2ms = 16ms.
        let mut predictor =
            LinearResampling::new(features_with_experimental_prediction(false, &[]));
        validate(&mut predictor, &x, &y, &t, &[20.0], &[22.5], &[11.25]);
    }

    #[test]
    fn time_interval() {
        let mut predictor = LinearResampling::default();
        assert_eq!(predictor.time_interval(), TimeDelta::from_millis(8));
        let x = [10.0, 20.0];
        let y = [5.0, 25.0];
        let t = [17.0, 33.0];
        for i in 0..t.len() {
            predictor.update(&input(x[i] as f32, y[i] as f32, t[i]));
        }
        assert_eq!(predictor.time_interval(), milliseconds_f64(t[1] - t[0]));
    }

    #[test]
    fn resampling_value_with_experimental_latency_frame_based() {
        // Using 100Hz frequency => `frame_interval` = 10ms. The latency is
        // 0.5 * 10ms - 5ms = 0, so the sample times are the frame times 28ms and
        // 36ms.
        let mut predictor = LinearResampling::new(features_with_experimental_prediction(
            true,
            &[("mode", "frames")],
        ));
        let x = [10.0, 20.0, 30.0];
        let y = [5.0, 25.0, 35.0];
        let t = [15.0, 24.0, 32.0];
        validate_predictor(
            &mut predictor,
            &x,
            &y,
            &t,
            &[28.0, 36.0],
            &[24.44, 35.0],
            &[33.89, 40.0],
            TimeDelta::from_secs_f64(1.0 / 100.0),
        );
    }

    #[test]
    fn resampling_value_with_experimental_latency_frame_based_switch() {
        // Using 200Hz frequency => `frame_interval` = 5ms. The latency is
        // 1.0 * 5ms - 5ms = 0, so the sample times are the frame times 28ms and
        // 36ms.
        let mut predictor = LinearResampling::new(features_with_experimental_prediction(
            true,
            &[("mode", "frames"), ("latency", "1.0")],
        ));
        let x = [10.0, 20.0, 30.0];
        let y = [5.0, 25.0, 35.0];
        let t = [15.0, 24.0, 32.0];
        validate_predictor(
            &mut predictor,
            &x,
            &y,
            &t,
            &[28.0, 36.0],
            &[24.44, 35.0],
            &[33.89, 40.0],
            TimeDelta::from_secs_f64(1.0 / 200.0),
        );
    }

    #[test]
    fn get_resample_latency_default() {
        let mut features = FeatureList::default();
        features.set_enabled(&RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION, false);
        features.set_enabled(&RESAMPLE_SCROLL_EVENTS_LATENCY, false);
        let predictor = LinearResampling::new(features);
        let frame_interval = TimeDelta::from_millis(16);
        assert_eq!(
            predictor.resample_latency(frame_interval),
            TimeDelta::from_millis(-5)
        );
    }

    #[test]
    fn get_resample_latency_fixed() {
        let mut features = FeatureList::default();
        features.set_enabled(&RESAMPLE_SCROLL_EVENTS_LATENCY, true);
        features.set_param(&RESAMPLE_SCROLL_EVENTS_LATENCY, "mode", "fixed_ms");
        features.set_param(&RESAMPLE_SCROLL_EVENTS_LATENCY, "value", "-2.0");
        let predictor = LinearResampling::new(features);
        let frame_interval = TimeDelta::from_millis(16);
        assert_eq!(
            predictor.resample_latency(frame_interval),
            TimeDelta::from_millis(-2)
        );
    }

    #[test]
    fn get_resample_latency_fractional() {
        let mut features = FeatureList::default();
        features.set_enabled(&RESAMPLE_SCROLL_EVENTS_LATENCY, true);
        features.set_param(&RESAMPLE_SCROLL_EVENTS_LATENCY, "mode", "fractional");
        features.set_param(&RESAMPLE_SCROLL_EVENTS_LATENCY, "value", "-0.25");
        let predictor = LinearResampling::new(features);
        let frame_interval = TimeDelta::from_millis(16);
        assert_eq!(
            predictor.resample_latency(frame_interval),
            TimeDelta::from_millis(-4)
        );
    }

    #[test]
    fn get_resample_latency_override() {
        // kResampleScrollEventsLatency overrides
        // kResamplingScrollEventsExperimentalPrediction.
        let mut features = FeatureList::default();
        features.set_enabled(&RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION, true);
        features.set_param(
            &RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION,
            "mode",
            "frames",
        );
        // This would result in 16ms - 5ms = 11ms.
        features.set_param(
            &RESAMPLING_SCROLL_EVENTS_EXPERIMENTAL_PREDICTION,
            "latency",
            "1.0",
        );
        features.set_enabled(&RESAMPLE_SCROLL_EVENTS_LATENCY, true);
        features.set_param(&RESAMPLE_SCROLL_EVENTS_LATENCY, "mode", "fixed_ms");
        features.set_param(&RESAMPLE_SCROLL_EVENTS_LATENCY, "value", "-3.0");
        let predictor = LinearResampling::new(features);
        let frame_interval = TimeDelta::from_millis(16);
        assert_eq!(
            predictor.resample_latency(frame_interval),
            TimeDelta::from_millis(-3)
        );
    }

    #[test]
    fn frame_based_latency_that_is_not_a_finite_number_is_half_a_frame() {
        // `base::StringToDouble` fails on these values, so the latency is 0.5
        // frame: 0.5 * 16ms - 5ms = 3ms.
        for latency in ["inf", "-inf", "nan", "1e400", "", " 1.0", "1.0 "] {
            let predictor = LinearResampling::new(features_with_experimental_prediction(
                true,
                &[("mode", "frames"), ("latency", latency)],
            ));
            assert_eq!(
                predictor.resample_latency(TimeDelta::from_millis(16)),
                TimeDelta::from_millis(3),
                "latency {latency:?}"
            );
        }
    }
}
