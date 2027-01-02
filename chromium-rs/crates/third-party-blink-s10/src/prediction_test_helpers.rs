// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers for the predictors. They stand in for
//! `ui/base/prediction/input_predictor_unittest_helpers.{h,cc}` and
//! `ui/base/prediction/prediction_unittest_helpers.h`.

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_base_s5::input_predictor::{InputData, InputPredictor};
use ui_gfx_s1::geometry::point_f::PointF;

/// `kEpsilon` of `InputPredictorTest`.
pub const EPSILON: f64 = 0.1;

/// `PredictionUnittestHelpers::GetStaticTimeStampForTests()`: 123 seconds.
pub fn static_time_stamp_for_tests() -> TimeTicks {
    TimeTicks::default() + TimeDelta::from_micros(123_000_000)
}

/// `InputPredictorTest::FromMilliseconds()`.
pub fn from_milliseconds(ms: f64) -> TimeTicks {
    static_time_stamp_for_tests() + TimeDelta::from_micros((ms * 1000.0) as i64)
}

/// `InputPredictorTest::ValidatePredictor(x, y, timestamp_ms)`: before each
/// update, predicts the position at the next event time once there is a
/// prediction, and checks it against the event.
pub fn validate_predictor(
    predictor: &mut dyn InputPredictor,
    x: &[f64],
    y: &[f64],
    timestamp_ms: &[f64],
) {
    predictor.reset();
    for (i, &ts) in timestamp_ms.iter().enumerate() {
        if predictor.has_prediction() {
            let result = predictor.generate_prediction(from_milliseconds(ts), TimeDelta::default());
            let result = result.expect("a prediction is expected");
            assert!((f64::from(result.pos.x()) - x[i]).abs() <= EPSILON);
            assert!((f64::from(result.pos.y()) - y[i]).abs() <= EPSILON);
        }
        let data = InputData::new(PointF::new(x[i] as f32, y[i] as f32), from_milliseconds(ts));
        predictor.update(&data);
    }
}

/// `InputPredictorTest::ValidatePredictor` with prediction times: feeds the
/// events, and compares each prediction with the expected values.
pub fn validate_predictor_at(
    predictor: &mut dyn InputPredictor,
    events_x: &[f64],
    events_y: &[f64],
    events_time_ms: &[f64],
    prediction_time_ms: &[f64],
    predicted_x: &[f64],
    predicted_y: &[f64],
) {
    predictor.reset();
    let mut computed_x = Vec::new();
    let mut computed_y = Vec::new();
    let mut current_prediction_index = 0;
    for i in 0..events_time_ms.len() {
        let data = InputData::new(
            PointF::new(events_x[i] as f32, events_y[i] as f32),
            from_milliseconds(events_time_ms[i]),
        );
        predictor.update(&data);
        if predictor.has_prediction() {
            let result = predictor.generate_prediction(
                from_milliseconds(prediction_time_ms[current_prediction_index]),
                TimeDelta::default(),
            );
            let result = result.expect("a prediction is expected");
            computed_x.push(f64::from(result.pos.x()));
            computed_y.push(f64::from(result.pos.y()));
            assert!(result.time_stamp > TimeTicks::default());
            current_prediction_index += 1;
        }
    }
    assert_eq!(predicted_x.len(), computed_x.len());
    for i in 0..predicted_x.len() {
        assert!((computed_x[i] - predicted_x[i]).abs() <= EPSILON);
        assert!((computed_y[i] - predicted_y[i]).abs() <= EPSILON);
    }
}
