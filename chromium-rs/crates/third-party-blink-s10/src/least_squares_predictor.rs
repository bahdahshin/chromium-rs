// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/prediction/least_squares_predictor.{h,cc}`.
//!
//! The predictor fits `y = b0 + b1 * x + b2 * x^2` to the last `SIZE` events
//! by least squares, separately for x and y.

use chromium_base::time::{TimeDelta, TimeTicks};
use std::collections::VecDeque;
use ui_base_s1::ui_base_features::PREDICTOR_NAME_LSQ;
use ui_base_s5::input_predictor::{
    InputData, InputPredictor, MAX_TIME_DELTA, MIN_TIME_INTERVAL, TIME_INTERVAL,
};
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s3::geometry::vector3d_f::{dot_product, Vector3dF};
use ui_gfx_s7::matrix3_f::{matrix_product, matrix_product_vector, Matrix3F};

/// `base::TimeDelta::InMillisecondsF()`: the microseconds divided by 1000.
fn in_millis_f(delta: TimeDelta) -> f64 {
    delta.in_micros() as f64 / 1000.0
}

/// Solves `X B = y` for `B`, as `SolveLeastSquares` of the C++ does. Returns
/// `None` when `x` is singular.
fn solve_least_squares(x: &Matrix3F, y: &VecDeque<f64>) -> Option<Vector3dF> {
    let epsilon = f64::EPSILON;
    let mut values = y.iter().copied();
    let (Some(y0), Some(y1), Some(y2)) = (values.next(), values.next(), values.next()) else {
        return None;
    };

    // Return the last point if y did not change.
    if (y0 - y1).abs() < epsilon && (y1 - y2).abs() < epsilon {
        return Some(Vector3dF::new(y2 as f32, 0.0, 0.0));
    }

    let x_transpose = x.transpose();
    let temp = matrix_product(&x_transpose, x).inverse();
    // Return false if x is singular.
    if temp == Matrix3F::zeros() {
        return None;
    }
    Some(matrix_product_vector(
        &matrix_product(&temp, &x_transpose),
        &Vector3dF::new(y0 as f32, y1 as f32, y2 as f32),
    ))
}

/// `ui::LeastSquaresPredictor`.
#[derive(Debug, Default)]
pub struct LeastSquaresPredictor {
    x_queue: VecDeque<f64>,
    y_queue: VecDeque<f64>,
    time: VecDeque<TimeTicks>,
}

impl LeastSquaresPredictor {
    /// The number of events the model uses. The C++ `kSize`.
    pub const SIZE: usize = 3;

    /// `LeastSquaresPredictor()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Generates the X matrix from the time queue. Its first two events are
    /// read from `time[0]`, `time[1]` and `time[2]`, as the C++ does.
    fn get_x_matrix(&self) -> Matrix3F {
        let mut x = Matrix3F::zeros();
        let mut times = self.time.iter().copied();
        let (Some(t0), Some(t1_time), Some(t2_time)) = (times.next(), times.next(), times.next())
        else {
            return x;
        };
        let t1 = in_millis_f(t1_time - t0);
        let t2 = in_millis_f(t2_time - t0);
        x.set_all(
            1.0,
            0.0,
            0.0,
            1.0,
            t1 as f32,
            (t1 * t1) as f32,
            1.0,
            t2 as f32,
            (t2 * t2) as f32,
        );
        x
    }
}

impl InputPredictor for LeastSquaresPredictor {
    fn get_name(&self) -> &'static str {
        PREDICTOR_NAME_LSQ
    }

    fn reset(&mut self) {
        self.x_queue.clear();
        self.y_queue.clear();
        self.time.clear();
    }

    /// Stores `cur_input` in the queues.
    fn update(&mut self, cur_input: &InputData) {
        if let Some(&last) = self.time.back() {
            // When the last point is kMaxTimeDelta away, it is not continuous.
            if cur_input.time_stamp - last > MAX_TIME_DELTA {
                self.reset();
            }
        }

        self.x_queue.push_back(f64::from(cur_input.pos.x()));
        self.y_queue.push_back(f64::from(cur_input.pos.y()));
        self.time.push_back(cur_input.time_stamp);

        if self.time.len() > Self::SIZE {
            self.x_queue.pop_front();
            self.y_queue.pop_front();
            self.time.pop_front();
        }
    }

    fn has_prediction(&self) -> bool {
        self.time.len() >= Self::SIZE
    }

    /// Predicts the position at `predict_time`. Returns `None` when there is
    /// no prediction, or when the matrix is singular.
    fn generate_prediction(
        &mut self,
        predict_time: TimeTicks,
        _frame_interval: TimeDelta,
    ) -> Option<InputData> {
        if !self.has_prediction() {
            return None;
        }
        let first = *self.time.front()?;
        let pred_dt = in_millis_f(predict_time - first) as f32;

        let time_matrix = self.get_x_matrix();
        let b1 = solve_least_squares(&time_matrix, &self.x_queue)?;
        let b2 = solve_least_squares(&time_matrix, &self.y_queue)?;

        let prediction_time = Vector3dF::new(1.0, pred_dt, pred_dt * pred_dt);
        Some(InputData::new(
            PointF::new(
                dot_product(&prediction_time, &b1),
                dot_product(&prediction_time, &b2),
            ),
            predict_time,
        ))
    }

    /// The average time between the events in the queue.
    fn time_interval(&self) -> TimeDelta {
        let len = self.time.len();
        if len > 1 {
            let (Some(back), Some(front)) = (self.time.back(), self.time.front()) else {
                return TIME_INTERVAL;
            };
            // `TimeDelta / int64` divides the microseconds.
            let average = TimeDelta::from_micros((*back - *front).in_micros() / (len as i64 - 1));
            return if average > MIN_TIME_INTERVAL {
                average
            } else {
                MIN_TIME_INTERVAL
            };
        }
        TIME_INTERVAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prediction_test_helpers::{from_milliseconds, validate_predictor};

    #[test]
    fn name_is_lsq() {
        assert_eq!("lsq", LeastSquaresPredictor::new().get_name());
    }

    #[test]
    fn should_have_prediction() {
        let mut predictor = LeastSquaresPredictor::new();
        for i in 0..LeastSquaresPredictor::SIZE {
            // The first SIZE points have no prediction.
            assert!(!predictor.has_prediction());
            predictor.update(&InputData::new(
                PointF::new(1.0, 1.0),
                from_milliseconds(8.0 * i as f64),
            ));
        }
        assert!(predictor.has_prediction());
    }

    // The data set is generated by a "known to work" quadratic fit.
    #[test]
    fn predicted_value() {
        let mut predictor = LeastSquaresPredictor::new();
        validate_predictor(
            &mut predictor,
            &[22.0, 58.0, 102.0, 108.094],
            &[100.0, 100.0, 100.0, 100.0],
            &[13.0, 21.0, 37.0, 42.0],
        );
        validate_predictor(
            &mut predictor,
            &[100.0, 100.0, 101.0, 104.126],
            &[120.0, 280.0, 600.0, 1364.93],
            &[101.0, 126.0, 148.0, 180.0],
        );
    }

    #[test]
    fn predict_linear_value() {
        let mut predictor = LeastSquaresPredictor::new();
        validate_predictor(
            &mut predictor,
            &[0.0, 4.0, 10.0, 15.0, 20.0, 28.0, 30.0, 38.0],
            &[30.0, 34.0, 40.0, 45.0, 50.0, 58.0, 60.0, 68.0],
            &[0.0, 4.0, 10.0, 15.0, 20.0, 28.0, 30.0, 38.0],
        );
    }

    #[test]
    fn predict_quadratic_value() {
        let mut predictor = LeastSquaresPredictor::new();
        validate_predictor(
            &mut predictor,
            &[2.0, 8.0, 18.0, 32.0, 50.0],
            &[100.0, 400.0, 900.0, 1600.0, 2500.0],
            &[8.0, 16.0, 24.0, 32.0, 40.0],
        );
    }

    #[test]
    fn constant_time_stamp_not_crash() {
        let mut predictor = LeastSquaresPredictor::new();
        let x = [100.0, 101.0, 102.0];
        let y = [101.0, 102.0, 103.0];
        let t = [0.0, 0.0, 0.0];
        for i in 0..t.len() {
            predictor.update(&InputData::new(
                PointF::new(x[i] as f32, y[i] as f32),
                from_milliseconds(t[i]),
            ));
        }
        // The matrix is singular, so there is no prediction.
        assert_eq!(
            None,
            predictor.generate_prediction(from_milliseconds(42.0), TimeDelta::default())
        );

        let x = [100.0, 100.0, 100.0];
        let y = [100.0, 100.0, 100.0];
        let t = [100.0, 100.0, 100.0];
        for i in 0..t.len() {
            predictor.update(&InputData::new(
                PointF::new(x[i] as f32, y[i] as f32),
                from_milliseconds(t[i]),
            ));
        }
        assert!(predictor
            .generate_prediction(from_milliseconds(142.0), TimeDelta::default())
            .is_some());
    }

    #[test]
    fn time_interval() {
        let mut predictor = LeastSquaresPredictor::new();
        assert_eq!(TimeDelta::from_millis(8), predictor.time_interval());
        let x = [0.0, 4.0, 10.0];
        let y = [30.0, 34.0, 40.0];
        let t = [0.0, 4.0, 10.0];
        for i in 0..t.len() {
            predictor.update(&InputData::new(
                PointF::new(x[i] as f32, y[i] as f32),
                from_milliseconds(t[i]),
            ));
        }
        assert_eq!(TimeDelta::from_micros(5_000), predictor.time_interval());
    }
}
