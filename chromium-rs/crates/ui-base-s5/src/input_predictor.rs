// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::InputPredictor`: the interface of the input predictors.

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_gfx_s1::geometry::point_f::PointF;

/// `InputPredictor::kMaxTimeDelta`.
pub const MAX_TIME_DELTA: TimeDelta = TimeDelta::from_millis(20);
/// `InputPredictor::kTimeInterval`: the default time between events.
pub const TIME_INTERVAL: TimeDelta = TimeDelta::from_millis(8);
/// `InputPredictor::kMinTimeInterval`: the minimum time between events.
pub const MIN_TIME_INTERVAL: TimeDelta = TimeDelta::from_micros(2_500);
/// `InputPredictor::kMaxPredictionTime`: the longest prediction time that has
/// no side effects.
pub const MAX_PREDICTION_TIME: TimeDelta = TimeDelta::from_millis(25);

/// `InputPredictor::InputData`: a position and the time it was sent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputData {
    pub pos: PointF,
    pub time_stamp: TimeTicks,
}

impl InputData {
    pub fn new(event_pos: PointF, event_time: TimeTicks) -> Self {
        Self {
            pos: event_pos,
            time_stamp: event_time,
        }
    }
}

impl Default for InputData {
    /// The position (0, 0) at the null time.
    fn default() -> Self {
        Self::new(PointF::new(0.0, 0.0), TimeTicks::default())
    }
}

/// `ui::InputPredictor`. `GeneratePrediction` returns `None` where the C++
/// returns a null `unique_ptr`.
pub trait InputPredictor {
    /// Returns the name of the predictor.
    fn get_name(&self) -> &'static str;

    /// Called each time a new line starts.
    fn reset(&mut self);

    /// Updates the predictor with a new input point.
    fn update(&mut self, new_input: &InputData);

    /// Returns true if the predictor can predict points.
    fn has_prediction(&self) -> bool;

    /// Generates the prediction from the current points. `frame_interval` is
    /// the vsync interval, for a latency that depends on the frame. The C++
    /// default of it is `base::Seconds(0)`, which callers pass as
    /// `TimeDelta::default()`.
    fn generate_prediction(
        &mut self,
        predict_time: TimeTicks,
        frame_interval: TimeDelta,
    ) -> Option<InputData>;

    /// Returns the maximum prediction time, as `MaxPredictionTime()` does.
    fn max_prediction_time(&self) -> TimeDelta {
        MAX_PREDICTION_TIME
    }

    /// Returns the time interval based on the current points.
    fn time_interval(&self) -> TimeDelta;

    /// Returns the latency offset to apply for resampling. The default is zero.
    fn resample_latency(&self, _frame_interval: TimeDelta) -> TimeDelta {
        TimeDelta::default()
    }

    /// Returns true if the predictor adds `resample_latency` to the prediction
    /// time internally. The default is false.
    fn applies_resample_latency_internally(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_cpp() {
        assert_eq!(MAX_TIME_DELTA, TimeDelta::from_millis(20));
        assert_eq!(TIME_INTERVAL, TimeDelta::from_millis(8));
        assert_eq!(MIN_TIME_INTERVAL, TimeDelta::from_micros(2500));
        assert_eq!(MAX_PREDICTION_TIME, TimeDelta::from_millis(25));
    }

    #[test]
    fn default_input_data_is_null() {
        let data = InputData::default();
        assert_eq!(data.pos, PointF::new(0.0, 0.0));
        assert!(data.time_stamp.is_null());
    }

    struct Fixed;

    impl InputPredictor for Fixed {
        fn get_name(&self) -> &'static str {
            "fixed"
        }
        fn reset(&mut self) {}
        fn update(&mut self, _new_input: &InputData) {}
        fn has_prediction(&self) -> bool {
            false
        }
        fn generate_prediction(&mut self, _: TimeTicks, _: TimeDelta) -> Option<InputData> {
            None
        }
        fn time_interval(&self) -> TimeDelta {
            TIME_INTERVAL
        }
    }

    #[test]
    fn default_methods() {
        let predictor = Fixed;
        assert_eq!(predictor.max_prediction_time(), MAX_PREDICTION_TIME);
        assert_eq!(
            predictor.resample_latency(TIME_INTERVAL),
            TimeDelta::default()
        );
        assert!(!predictor.applies_resample_latency_internally());
    }
}
