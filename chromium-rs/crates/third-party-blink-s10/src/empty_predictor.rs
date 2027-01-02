// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/prediction/empty_predictor.{h,cc}`.

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_base_s1::ui_base_features::PREDICTOR_NAME_EMPTY;
use ui_base_s5::input_predictor::{InputData, InputPredictor, TIME_INTERVAL};

/// `ui::EmptyPredictor`: a predictor that never predicts. It keeps the last
/// input only so that the tests can read it.
#[derive(Debug, Default)]
pub struct EmptyPredictor {
    last_input: Option<InputData>,
}

impl EmptyPredictor {
    /// `EmptyPredictor()`, which calls `Reset()`.
    pub fn new() -> Self {
        Self::default()
    }
}

impl InputPredictor for EmptyPredictor {
    fn get_name(&self) -> &'static str {
        PREDICTOR_NAME_EMPTY
    }

    fn reset(&mut self) {
        self.last_input = None;
    }

    /// Stores `cur_input` as the last input.
    fn update(&mut self, cur_input: &InputData) {
        self.last_input = Some(*cur_input);
    }

    /// Always false: this predictor does not predict.
    fn has_prediction(&self) -> bool {
        self.last_input.is_some()
    }

    /// Returns the last input, or `None` when there is none.
    fn generate_prediction(
        &mut self,
        _predict_time: TimeTicks,
        _frame_interval: TimeDelta,
    ) -> Option<InputData> {
        if !self.has_prediction() {
            return None;
        }
        self.last_input
    }

    /// `kTimeInterval`.
    fn time_interval(&self) -> TimeDelta {
        TIME_INTERVAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use ui_gfx_s1::geometry::point_f::PointF;

    #[test]
    fn name_and_time_interval() {
        let predictor = EmptyPredictor::new();
        assert_eq!("empty", predictor.get_name());
        assert_eq!(TimeDelta::from_millis(8), predictor.time_interval());
    }

    #[test]
    fn predicts_the_last_input_only_after_an_update() {
        let mut predictor = EmptyPredictor::new();
        let time = TimeTicks::default() + TimeDelta::from_millis(100);
        assert!(!predictor.has_prediction());
        assert_eq!(
            None,
            predictor.generate_prediction(time, TimeDelta::default())
        );

        let input = InputData::new(PointF::new(3.0, 4.0), time);
        predictor.update(&input);
        assert!(predictor.has_prediction());
        assert_eq!(
            Some(input),
            predictor.generate_prediction(time + TimeDelta::from_millis(5), TimeDelta::default())
        );

        predictor.reset();
        assert!(!predictor.has_prediction());
    }
}
