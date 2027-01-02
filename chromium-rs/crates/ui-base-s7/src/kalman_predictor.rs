// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::KalmanPredictor`: predicts the next input position from the last
//! points with one Kalman filter per axis and one for the time intervals.

use std::collections::VecDeque;

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_base_s1::ui_base_features::PREDICTOR_NAME_KALMAN;
use ui_base_s4::kalman_filter::KalmanFilter;
use ui_base_s5::input_predictor::{
    InputData, InputPredictor, MAX_TIME_DELTA, MIN_TIME_INTERVAL, TIME_INTERVAL,
};
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::{scale_vector2d_uniform, Vector2dF};

/// `kAccelerationInfluence` of kalman_predictor.cc.
const ACCELERATION_INFLUENCE: f32 = 0.5;
/// `kVelocityInfluence` of kalman_predictor.cc.
const VELOCITY_INFLUENCE: f32 = 1.0;

/// `KalmanPredictor::kMaxTimeInQueue`: the maximum time between the first and
/// the last event of the queue.
const MAX_TIME_IN_QUEUE: TimeDelta = TimeDelta::from_millis(40);

/// `ui::KalmanPredictor`.
#[derive(Debug)]
pub struct KalmanPredictor {
    /// Predictor for the x axis.
    x_predictor: KalmanFilter,
    /// Predictor for the y axis.
    y_predictor: KalmanFilter,
    /// Filter that smooths the time intervals.
    time_filter: KalmanFilter,
    /// The most recent input data.
    last_points: VecDeque<InputData>,
}

impl Default for KalmanPredictor {
    fn default() -> Self {
        Self::new()
    }
}

impl KalmanPredictor {
    /// Creates a predictor with no input.
    pub fn new() -> Self {
        Self {
            x_predictor: KalmanFilter::new(),
            y_predictor: KalmanFilter::new(),
            time_filter: KalmanFilter::new(),
            last_points: VecDeque::new(),
        }
    }

    /// `PredictPosition()`. Only the tests read it, as the C++ code does not.
    #[cfg(test)]
    fn predict_position(&self) -> Vector2dF {
        Vector2dF::new(
            self.x_predictor.get_position() as f32,
            self.y_predictor.get_position() as f32,
        )
    }

    /// `PredictVelocity()`.
    fn predict_velocity(&self) -> Vector2dF {
        Vector2dF::new(
            self.x_predictor.get_velocity() as f32,
            self.y_predictor.get_velocity() as f32,
        )
    }

    /// `PredictAcceleration()`.
    fn predict_acceleration(&self) -> Vector2dF {
        Vector2dF::new(
            self.x_predictor.get_acceleration() as f32,
            self.y_predictor.get_acceleration() as f32,
        )
    }
}

/// Returns `base::Milliseconds(ms)` for a double, which truncates toward zero.
fn milliseconds_f(ms: f64) -> TimeDelta {
    TimeDelta::from_micros((ms * 1000.0) as i64)
}

/// Returns the milliseconds of a delta as a double, like `InMillisecondsF()`.
fn in_milliseconds_f(delta: TimeDelta) -> f64 {
    delta.in_micros() as f64 / 1000.0
}

impl InputPredictor for KalmanPredictor {
    fn get_name(&self) -> &'static str {
        PREDICTOR_NAME_KALMAN
    }

    fn reset(&mut self) {
        self.x_predictor.reset();
        self.y_predictor.reset();
        self.last_points.clear();
        self.time_filter.reset();
    }

    fn update(&mut self, cur_input: &InputData) {
        if let Some(last) = self.last_points.back().copied() {
            // When the last point is kMaxTimeDelta away, it is not continuous.
            let dt = cur_input.time_stamp - last.time_stamp;
            if dt > MAX_TIME_DELTA {
                self.reset();
            } else {
                self.time_filter.update(in_milliseconds_f(dt), 0.0);
            }
        }

        let dt_ms = self.time_filter.get_position();
        self.last_points.push_back(*cur_input);
        self.x_predictor.update(f64::from(cur_input.pos.x()), dt_ms);
        self.y_predictor.update(f64::from(cur_input.pos.y()), dt_ms);

        // The newest point is always kept, because its distance to itself is zero.
        while let Some(front) = self.last_points.front() {
            let Some(back) = self.last_points.back() else {
                break;
            };
            if back.time_stamp - front.time_stamp > MAX_TIME_IN_QUEUE {
                self.last_points.pop_front();
            } else {
                break;
            }
        }
    }

    fn has_prediction(&self) -> bool {
        self.x_predictor.stable() && self.y_predictor.stable()
    }

    /// `# Panics` if there is no input point while the filters are stable, as
    /// the C++ `CHECK` does. That cannot happen: stable filters have been
    /// updated, and each update keeps the newest point.
    fn generate_prediction(
        &mut self,
        predict_time: TimeTicks,
        _frame_interval: TimeDelta,
    ) -> Option<InputData> {
        if !self.has_prediction() {
            return None;
        }
        let last = *self
            .last_points
            .back()
            .expect("last_points is not empty when the filters are stable");
        let pred_dt = in_milliseconds_f(predict_time - last.time_stamp) as f32;

        let mut position = PointF::new(last.pos.x(), last.pos.y());
        let velocity = self.predict_velocity();
        let acceleration = self.predict_acceleration();

        position += scale_vector2d_uniform(&velocity, VELOCITY_INFLUENCE * pred_dt);
        position +=
            scale_vector2d_uniform(&acceleration, ACCELERATION_INFLUENCE * pred_dt * pred_dt);

        Some(InputData::new(position, predict_time))
    }

    fn time_interval(&self) -> TimeDelta {
        let position = self.time_filter.get_position();
        if position != 0.0 {
            std::cmp::max(MIN_TIME_INTERVAL, milliseconds_f(position))
        } else {
            TIME_INTERVAL
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `kExpectedStableIterNum` of kalman_predictor_unittest.cc.
    const EXPECTED_STABLE_ITER_NUM: u32 = 4;
    /// `InputPredictorTest::kEpsilon`.
    const EPSILON: f64 = 0.1;

    /// `InputPredictorTest::FromMilliseconds()`, relative to the static time
    /// stamp of the prediction tests (123 seconds).
    fn from_milliseconds(ms: f64) -> TimeTicks {
        TimeTicks::default() + TimeDelta::from_micros(123_000_000) + milliseconds_f(ms)
    }

    /// `InputPredictorTest::ValidatePredictor(x, y, timestamp_ms)`.
    fn validate_predictor(predictor: &mut dyn InputPredictor, x: &[f64], y: &[f64], ts: &[f64]) {
        predictor.reset();
        for i in 0..ts.len() {
            if predictor.has_prediction() {
                let result = predictor
                    .generate_prediction(from_milliseconds(ts[i]), TimeDelta::default())
                    .expect("a prediction is expected");
                assert!((f64::from(result.pos.x()) - x[i]).abs() <= EPSILON);
                assert!((f64::from(result.pos.y()) - y[i]).abs() <= EPSILON);
            }
            predictor.update(&InputData::new(
                PointF::new(x[i] as f32, y[i] as f32),
                from_milliseconds(ts[i]),
            ));
        }
    }

    /// `ValidateSingleKalmanFilter` of kalman_predictor_unittest.cc.
    fn validate_single_kalman_filter(
        initial_observation: f64,
        observation: &[f64],
        position: &[f64],
        velocity: &[f64],
        acceleration: &[f64],
    ) {
        const EPS: f64 = 0.001;
        const DT_MS: f64 = 8.0;
        let mut filter = KalmanFilter::new();
        filter.update(initial_observation, DT_MS);
        for i in 0..observation.len() {
            filter.update(observation[i], DT_MS);
            assert!((position[i] - filter.get_position()).abs() < EPS);
            assert!((velocity[i] - filter.get_velocity()).abs() < EPS);
            assert!((acceleration[i] - filter.get_acceleration()).abs() < EPS);
        }
    }

    #[test]
    fn kalman_filter_predicted_value() {
        validate_single_kalman_filter(
            0.0,
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
            &[0.999, 2.007, 3.001, 3.999, 5.000, 6.000],
            &[0.242, 0.130, 0.122, 0.124, 0.125, 0.125],
            &[0.029, 0.000, 0.000, 0.000, 0.000, 0.000],
        );
        validate_single_kalman_filter(
            0.0,
            &[1.0, 2.0, 4.0, 8.0, 16.0, 32.0],
            &[0.999, 2.007, 3.976, 7.970, 15.950, 31.896],
            &[0.242, 0.130, 0.298, 0.623, 1.240, 2.475],
            &[0.029, 0.000, 0.015, 0.034, 0.065, 0.130],
        );
    }

    #[test]
    fn should_has_prediction() {
        let mut predictor = KalmanPredictor::new();
        for i in 0..EXPECTED_STABLE_ITER_NUM {
            assert!(!predictor.has_prediction());
            predictor.update(&InputData::new(
                PointF::new(1.0, 1.0),
                from_milliseconds(8.0 * f64::from(i)),
            ));
        }
        assert!(predictor.has_prediction());

        predictor.reset();
        assert!(!predictor.has_prediction());
    }

    #[test]
    fn predict_constant_value() {
        let mut predictor = KalmanPredictor::new();
        validate_predictor(
            &mut predictor,
            &[50.0; 6],
            &[-50.0; 6],
            &[8.0, 16.0, 24.0, 32.0, 40.0, 48.0],
        );
    }

    #[test]
    fn predict_linear_value() {
        let mut predictor = KalmanPredictor::new();
        let x_stabilizer = [-40.0, -32.0, -24.0, -16.0, -8.0];
        let y_stabilizer = [-10.0, -2.0, 6.0, 14.0, 22.0];
        let t_stabilizer = [-40.0, -32.0, -24.0, -16.0, -8.0];
        for i in 0..t_stabilizer.len() {
            predictor.update(&InputData::new(
                PointF::new(x_stabilizer[i] as f32, y_stabilizer[i] as f32),
                from_milliseconds(t_stabilizer[i]),
            ));
        }

        let x = [0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 48.0, 60.0];
        let y = [30.0, 38.0, 46.0, 54.0, 62.0, 70.0, 78.0, 90.0];
        let t = [0.0, 8.0, 16.0, 24.0, 32.0, 40.0, 48.0, 60.0];
        for i in 0..t.len() {
            if predictor.has_prediction() {
                let result = predictor
                    .generate_prediction(from_milliseconds(t[i]), TimeDelta::default())
                    .expect("a prediction is expected");
                assert!((f64::from(result.pos.x()) - x[i]).abs() <= EPSILON);
                assert!((f64::from(result.pos.y()) - y[i]).abs() <= EPSILON);
            }
            predictor.update(&InputData::new(
                PointF::new(x[i] as f32, y[i] as f32),
                from_milliseconds(t[i]),
            ));
        }
    }

    #[test]
    fn predict_quadratic_value() {
        let mut predictor = KalmanPredictor::new();
        validate_predictor(
            &mut predictor,
            &[0.0, 2.0, 8.0, 18.0, 32.0, 50.0, 72.0, 98.0],
            &[10.0, 11.0, 14.0, 19.0, 26.0, 35.0, 46.0, 59.0],
            &[8.0, 16.0, 24.0, 32.0, 40.0, 48.0, 56.0, 64.0],
        );
    }

    #[test]
    fn time_interval() {
        let mut predictor = KalmanPredictor::new();
        assert_eq!(predictor.time_interval(), TimeDelta::from_millis(8));
        let x = [0.0, 2.0, 8.0, 18.0];
        let y = [10.0, 11.0, 14.0, 19.0];
        let t = [7.0, 14.0, 21.0, 28.0];
        for i in 0..t.len() {
            predictor.update(&InputData::new(
                PointF::new(x[i] as f32, y[i] as f32),
                from_milliseconds(t[i]),
            ));
        }
        assert_eq!(
            in_milliseconds_f(predictor.time_interval()),
            in_milliseconds_f(TimeDelta::from_millis(7))
        );
    }

    #[test]
    fn predict_position_reads_the_axis_filters() {
        let mut predictor = KalmanPredictor::new();
        predictor.update(&InputData::new(
            PointF::new(3.0, 4.0),
            from_milliseconds(0.0),
        ));
        let position = predictor.predict_position();
        assert_eq!(position.x(), 3.0);
        assert_eq!(position.y(), 4.0);
    }

    #[test]
    fn name_is_kalman() {
        assert_eq!(KalmanPredictor::new().get_name(), "kalman");
    }
}
