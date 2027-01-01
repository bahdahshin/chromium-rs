// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/prediction/linear_predictor.{h,cc}`.
//!
//! The predictor fits a first or second order model to the last events. The
//! scale factors given to `scale_vector2d` are `f32`, as the C++ parameters
//! are `float`, so the `f64` results are narrowed in the same places.

use chromium_base::time::{TimeDelta, TimeTicks};
use std::collections::VecDeque;
use ui_base_s1::ui_base_features::{PREDICTOR_NAME_LINEAR_FIRST, PREDICTOR_NAME_LINEAR_SECOND};
use ui_base_s5::input_predictor::{
    InputData, InputPredictor, MAX_TIME_DELTA, MIN_TIME_INTERVAL, TIME_INTERVAL,
};
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::{scale_vector2d_uniform, Vector2dF};

/// `LinearPredictor::EquationOrder`. The value is the number of events the
/// model needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquationOrder {
    /// `pred_p = last_p + velocity * pred_time`.
    FirstOrder = 2,
    /// `pred_p = last_p + velocity * pred_dt + 0.5 * acceleration * pred_dt^2`.
    SecondOrder = 3,
}

/// `base::TimeDelta::InMillisecondsF()`: the microseconds divided by 1000.
fn in_millis_f(delta: TimeDelta) -> f64 {
    delta.in_micros() as f64 / 1000.0
}

/// `ui::LinearPredictor`.
#[derive(Debug)]
pub struct LinearPredictor {
    /// The last events received.
    events_queue: VecDeque<InputData>,
    equation_order: EquationOrder,
    /// The velocity between the last two events.
    cur_velocity: Vector2dF,
    /// The velocity before `cur_velocity`.
    last_velocity: Vector2dF,
    /// The time between the last two events, in milliseconds. The C++ member
    /// has no initializer. Rust starts it at zero.
    events_dt: f32,
}

impl LinearPredictor {
    /// `LinearPredictor(EquationOrder order)`.
    pub fn new(order: EquationOrder) -> Self {
        Self {
            events_queue: VecDeque::new(),
            equation_order: order,
            cur_velocity: Vector2dF::new(0.0, 0.0),
            last_velocity: Vector2dF::new(0.0, 0.0),
            events_dt: 0.0,
        }
    }

    /// `NumberOfEventsNeeded()`.
    pub fn number_of_events_needed(&self) -> usize {
        self.equation_order as usize
    }

    fn generate_prediction_first_order(&self, pred_dt: f32) -> PointF {
        let last = self.events_queue.back().map(|e| e.pos).unwrap_or_default();
        last + scale_vector2d_uniform(&self.cur_velocity, pred_dt)
    }

    /// # Panics
    ///
    /// Panics when the equation is not second order, as the C++ `CHECK` does.
    fn generate_prediction_second_order(&self, pred_dt: f32) -> PointF {
        assert!(
            self.equation_order == EquationOrder::SecondOrder,
            "CHECK failed: second order equation expected"
        );
        let acceleration = scale_vector2d_uniform(
            &(self.cur_velocity - self.last_velocity),
            (1.0 / f64::from(self.events_dt)) as f32,
        );
        let last = self.events_queue.back().map(|e| e.pos).unwrap_or_default();
        let half_square = (0.5 * f64::from(pred_dt) * f64::from(pred_dt)) as f32;
        last + scale_vector2d_uniform(&self.cur_velocity, pred_dt)
            + scale_vector2d_uniform(&acceleration, half_square)
    }
}

impl InputPredictor for LinearPredictor {
    fn get_name(&self) -> &'static str {
        match self.equation_order {
            EquationOrder::FirstOrder => PREDICTOR_NAME_LINEAR_FIRST,
            EquationOrder::SecondOrder => PREDICTOR_NAME_LINEAR_SECOND,
        }
    }

    fn reset(&mut self) {
        self.events_queue.clear();
    }

    /// Stores `new_input` in the queue.
    fn update(&mut self, new_input: &InputData) {
        // The last input received is at least kMaxTimeDelta away, so this is a
        // new trajectory.
        if let Some(back) = self.events_queue.back() {
            if new_input.time_stamp - back.time_stamp > MAX_TIME_DELTA {
                self.reset();
            }
        }

        // Queue the new event and keep only the number of last events needed.
        self.events_queue.push_back(*new_input);
        if self.events_queue.len() > self.number_of_events_needed() {
            self.events_queue.pop_front();
        }

        // Compute the current velocity.
        let len = self.events_queue.len();
        if len >= EquationOrder::FirstOrder as usize {
            self.last_velocity = self.cur_velocity;

            // The delta time between the last two events is also used for the
            // acceleration term.
            let (Some(&last), Some(&before)) = (
                self.events_queue.get(len - 1),
                self.events_queue.get(len - 2),
            ) else {
                return;
            };
            self.events_dt = in_millis_f(last.time_stamp - before.time_stamp) as f32;

            let delta_pos = last.pos - before.pos;
            if self.events_dt > 0.0 {
                self.cur_velocity =
                    scale_vector2d_uniform(&delta_pos, (1.0 / f64::from(self.events_dt)) as f32);
            } else {
                self.cur_velocity = Vector2dF::new(0.0, 0.0);
            }
        }
    }

    /// True when there are enough events for the first order model. The
    /// second order predictor also predicts with two events.
    fn has_prediction(&self) -> bool {
        self.events_queue.len() >= EquationOrder::FirstOrder as usize
    }

    /// Predicts the position at `predict_time`.
    fn generate_prediction(
        &mut self,
        predict_time: TimeTicks,
        _frame_interval: TimeDelta,
    ) -> Option<InputData> {
        if !self.has_prediction() {
            return None;
        }
        let back_time = self.events_queue.back()?.time_stamp;
        let pred_dt = in_millis_f(predict_time - back_time) as f32;

        // A first order prediction is made when only two events are available
        // to the second order predictor.
        let pos = if self.equation_order == EquationOrder::SecondOrder
            && self.events_dt > 0.0
            && self.events_queue.len() == EquationOrder::SecondOrder as usize
        {
            self.generate_prediction_second_order(pred_dt)
        } else {
            self.generate_prediction_first_order(pred_dt)
        };
        Some(InputData::new(pos, predict_time))
    }

    /// The average time between the events in the queue.
    fn time_interval(&self) -> TimeDelta {
        let len = self.events_queue.len();
        if len > 1 {
            let (Some(back), Some(front)) = (self.events_queue.back(), self.events_queue.front())
            else {
                return TIME_INTERVAL;
            };
            // `TimeDelta / int64` divides the microseconds.
            let average = TimeDelta::from_micros(
                (back.time_stamp - front.time_stamp).in_micros() / (len as i64 - 1),
            );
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
    use crate::prediction_test_helpers::{from_milliseconds, validate_predictor_at};
    use chromium_base::time::TimeDelta;

    fn default_time_interval() -> TimeDelta {
        TimeDelta::from_millis(8)
    }

    #[test]
    fn get_name_takes_the_equation_order_into_account() {
        assert_eq!(
            "linear_first",
            LinearPredictor::new(EquationOrder::FirstOrder).get_name()
        );
        assert_eq!(
            "linear_second",
            LinearPredictor::new(EquationOrder::SecondOrder).get_name()
        );
    }

    #[test]
    fn should_have_prediction_first_order() {
        let mut predictor = LinearPredictor::new(EquationOrder::FirstOrder);
        for _ in 0..2 {
            assert!(!predictor.has_prediction());
            predictor.update(&InputData::default());
        }
        assert!(predictor.has_prediction());
        predictor.reset();
        assert!(!predictor.has_prediction());
    }

    #[test]
    fn should_have_prediction_second_order() {
        let mut predictor = LinearPredictor::new(EquationOrder::SecondOrder);
        for i in 0..3 {
            // The first two events give a first order prediction only with the
            // second order predictor still needing a third event.
            assert_eq!(i >= 2, predictor.has_prediction());
            predictor.update(&InputData::default());
        }
        assert!(predictor.has_prediction());
        predictor.reset();
        assert!(!predictor.has_prediction());
    }

    #[test]
    fn number_of_events_needed() {
        assert_eq!(
            2,
            LinearPredictor::new(EquationOrder::FirstOrder).number_of_events_needed()
        );
        assert_eq!(
            3,
            LinearPredictor::new(EquationOrder::SecondOrder).number_of_events_needed()
        );
    }

    #[test]
    fn predicted_value_first_order() {
        let mut predictor = LinearPredictor::new(EquationOrder::FirstOrder);
        validate_predictor_at(
            &mut predictor,
            &[10.0, 20.0],
            &[5.0, 25.0],
            &[17.0, 33.0],
            &[56.0],
            &[34.37],
            &[53.75],
        );
    }

    #[test]
    fn predicted_value_second_order() {
        let mut predictor = LinearPredictor::new(EquationOrder::SecondOrder);
        validate_predictor_at(
            &mut predictor,
            &[0.0, 10.0, 20.0],
            &[0.0, 5.0, 25.0],
            &[0.0, 17.0, 33.0],
            &[40.0, 56.0],
            &[23.52, 34.98],
            &[11.76, 69.55],
        );
    }

    #[test]
    fn constant_position_and_velocity() {
        let mut predictor = LinearPredictor::new(EquationOrder::SecondOrder);
        validate_predictor_at(
            &mut predictor,
            &[10.0, 10.0, 10.0, 10.0, 10.0],
            &[0.0, 5.0, 10.0, 15.0, 20.0],
            &[0.0, 7.0, 14.0, 21.0, 28.0],
            &[17.0, 24.0, 31.0, 38.0],
            &[10.0, 10.0, 10.0, 10.0],
            &[12.14, 17.14, 22.14, 27.14],
        );
    }

    #[test]
    fn time_interval_first_order() {
        let mut predictor = LinearPredictor::new(EquationOrder::FirstOrder);
        assert_eq!(default_time_interval(), predictor.time_interval());
        let x = [10.0, 20.0];
        let y = [5.0, 25.0];
        let t = [17.0, 33.0];
        for i in 0..2 {
            predictor.update(&InputData::new(
                PointF::new(x[i] as f32, y[i] as f32),
                from_milliseconds(t[i]),
            ));
        }
        assert_eq!(TimeDelta::from_millis(16), predictor.time_interval());
    }

    #[test]
    fn time_interval_second_order() {
        let mut predictor = LinearPredictor::new(EquationOrder::SecondOrder);
        assert_eq!(default_time_interval(), predictor.time_interval());
        let x = [0.0, 10.0, 20.0];
        let y = [0.0, 5.0, 25.0];
        let t = [0.0, 17.0, 33.0];
        for i in 0..3 {
            predictor.update(&InputData::new(
                PointF::new(x[i] as f32, y[i] as f32),
                from_milliseconds(t[i]),
            ));
        }
        assert_eq!(TimeDelta::from_micros(16_500), predictor.time_interval());
    }
}
