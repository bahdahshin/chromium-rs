// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/animation/keyframe/timing_function.h` and `timing_function.cc`: the
//! easing functions of CSS transitions and animations. See
//! <http://www.w3.org/TR/css3-transitions/>.

use crate::cubic_bezier::CubicBezier;

/// `gfx::TimingFunction::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimingFunctionType {
    Linear,
    CubicBezier,
    Steps,
}

/// `gfx::TimingFunction::LimitDirection`: which limit to apply at a
/// discontinuous boundary. See <https://drafts.csswg.org/css-easing/#step-easing-algo>.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitDirection {
    Left,
    Right,
}

/// `gfx::TimingFunction`. Note that `Linear` is a `None` timing function for now.
pub trait TimingFunction {
    fn get_type(&self) -> TimingFunctionType;
    fn get_value(&self, t: f64, limit_direction: LimitDirection) -> f64;
    fn velocity(&self, time: f64) -> f64;
    /// `Clone()`, which returns the function as a trait object.
    fn clone_box(&self) -> Box<dyn TimingFunction>;
}

/// `gfx::CubicBezierTimingFunction::EaseType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EaseType {
    Ease,
    EaseIn,
    EaseOut,
    EaseInOut,
    Custom,
}

/// `gfx::CubicBezierTimingFunction`.
#[derive(Clone, Copy, Debug)]
pub struct CubicBezierTimingFunction {
    bezier: CubicBezier,
    ease_type: EaseType,
}

impl CubicBezierTimingFunction {
    /// `CreatePreset`. The preset's control points come from
    /// <http://www.w3.org/TR/css3-transitions/#transition-timing-function_tag>.
    ///
    /// # Panics
    ///
    /// Panics for `EaseType::Custom`, which is not a preset. The C++ calls
    /// `NOTREACHED()` there.
    pub fn create_preset(ease_type: EaseType) -> Box<Self> {
        let (x1, y1, x2, y2) = match ease_type {
            EaseType::Ease => (0.25, 0.1, 0.25, 1.0),
            EaseType::EaseIn => (0.42, 0.0, 1.0, 1.0),
            EaseType::EaseOut => (0.0, 0.0, 0.58, 1.0),
            EaseType::EaseInOut => (0.42, 0.0, 0.58, 1.0),
            EaseType::Custom => unreachable!("CreatePreset is not called with CUSTOM"),
        };
        Box::new(Self::new(ease_type, x1, y1, x2, y2))
    }

    /// `Create(x1, y1, x2, y2)`: a custom cubic Bezier timing function.
    pub fn create(x1: f64, y1: f64, x2: f64, y2: f64) -> Box<Self> {
        Box::new(Self::new(EaseType::Custom, x1, y1, x2, y2))
    }

    fn new(ease_type: EaseType, x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self {
            bezier: CubicBezier::new(x1, y1, x2, y2),
            ease_type,
        }
    }

    /// `ease_type()`.
    pub fn ease_type(&self) -> EaseType {
        self.ease_type
    }

    /// `bezier()`.
    pub fn bezier(&self) -> &CubicBezier {
        &self.bezier
    }
}

impl TimingFunction for CubicBezierTimingFunction {
    fn get_type(&self) -> TimingFunctionType {
        TimingFunctionType::CubicBezier
    }

    fn get_value(&self, x: f64, _limit_direction: LimitDirection) -> f64 {
        self.bezier.solve(x)
    }

    fn velocity(&self, x: f64) -> f64 {
        self.bezier.slope(x)
    }

    fn clone_box(&self) -> Box<dyn TimingFunction> {
        Box::new(*self)
    }
}

/// `gfx::StepsTimingFunction::StepPosition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepPosition {
    /// Discontinuity at progress = 0. Alias for jump-start. Kept as a separate
    /// value for serialization.
    Start,
    /// Discontinuity at progress = 1. Alias for jump-end. Kept as a separate
    /// value for serialization.
    End,
    /// Discontinuities at progress = 0 and 1.
    JumpBoth,
    /// Discontinuity at progress = 1.
    JumpEnd,
    /// Continuous at progress = 0 and 1.
    JumpNone,
    /// Discontinuity at progress = 0.
    JumpStart,
}

/// `gfx::StepsTimingFunction`.
#[derive(Clone, Copy, Debug)]
pub struct StepsTimingFunction {
    steps: i32,
    step_position: StepPosition,
}

impl StepsTimingFunction {
    /// `Create(steps, step_position)`.
    pub fn create(steps: i32, step_position: StepPosition) -> Box<Self> {
        Box::new(Self {
            steps,
            step_position,
        })
    }

    /// `steps()`.
    pub fn steps(&self) -> i32 {
        self.steps
    }

    /// `step_position()`.
    pub fn step_position(&self) -> StepPosition {
        self.step_position
    }

    /// The number of jumps is the number of discontinuities in the timing
    /// function. The number of steps is the number of intervals. The two differ
    /// when both or neither end point has a discontinuity.
    /// <https://drafts.csswg.org/css-easing-1/#step-easing-functions>
    ///
    /// # Panics
    ///
    /// Debug builds panic for `JumpNone` with `steps <= 1`, as the C++
    /// `DCHECK_GT` does.
    fn number_of_jumps(&self) -> i32 {
        match self.step_position {
            StepPosition::End
            | StepPosition::Start
            | StepPosition::JumpEnd
            | StepPosition::JumpStart => self.steps,
            StepPosition::JumpBoth => {
                if self.steps < i32::MAX {
                    self.steps + 1
                } else {
                    self.steps
                }
            }
            StepPosition::JumpNone => {
                debug_assert!(self.steps > 1);
                self.steps.wrapping_sub(1)
            }
        }
    }

    fn get_steps_start_offset(&self) -> f32 {
        match self.step_position {
            StepPosition::JumpBoth | StepPosition::JumpStart | StepPosition::Start => 1.0,
            StepPosition::JumpEnd | StepPosition::JumpNone | StepPosition::End => 0.0,
        }
    }
}

impl TimingFunction for StepsTimingFunction {
    fn get_type(&self) -> TimingFunctionType {
        TimingFunctionType::Steps
    }

    fn get_value(&self, t: f64, direction: LimitDirection) -> f64 {
        let steps = self.steps as f64;
        let mut current_step = (steps * t + f64::from(self.get_steps_start_offset())).floor();
        // Adjust step if using a left limit at a discontinuous step boundary.
        if direction == LimitDirection::Left && steps * t - (steps * t).floor() == 0.0 {
            current_step -= 1.0;
        }

        // Jumps may differ from steps based on the number of end-point
        // discontinuities, which may be 0, 1 or 2.
        let jumps = self.number_of_jumps();
        if t >= 0.0 && current_step < 0.0 {
            current_step = 0.0;
        }
        if t <= 1.0 && current_step > jumps as f64 {
            current_step = jumps as f64;
        }
        current_step / jumps as f64
    }

    fn velocity(&self, _x: f64) -> f64 {
        0.0
    }

    fn clone_box(&self) -> Box<dyn TimingFunction> {
        Box::new(*self)
    }
}

/// `gfx::LinearEasingPoint`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinearEasingPoint {
    /// Input position stored as a percentage (e.g. 50 represents 50%, i.e. 0.5).
    pub input: f64,
    pub output: f64,
}

impl LinearEasingPoint {
    pub fn new(input: f64, output: f64) -> Self {
        Self { input, output }
    }

    /// Converts the percentage input to a fractional progress value.
    pub fn input_as_fraction(&self) -> f64 {
        self.input / 100.0
    }
}

/// `std::lerp` for doubles, as the standard's reference implementation computes
/// it: exact at both ends and monotonic.
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    if (a <= 0.0 && b >= 0.0) || (a >= 0.0 && b <= 0.0) {
        return t * b + (1.0 - t) * a;
    }
    if t == 1.0 {
        return b;
    }
    let x = a + t * (b - a);
    if (t > 1.0) == (b > a) {
        if b > x {
            b
        } else {
            x
        }
    } else if b < x {
        b
    } else {
        x
    }
}

/// `gfx::LinearTimingFunction`. An empty list of points is the trivial
/// function, which returns its input.
#[derive(Clone, Debug, Default)]
pub struct LinearTimingFunction {
    points: Vec<LinearEasingPoint>,
}

impl LinearTimingFunction {
    /// `Create()`: the trivial linear function.
    pub fn create() -> Box<Self> {
        Box::new(Self::default())
    }

    /// `Create(points)`.
    ///
    /// # Panics
    ///
    /// Panics if `points` has fewer than two entries, as the C++ `CHECK` does.
    pub fn create_with_points(points: Vec<LinearEasingPoint>) -> Box<Self> {
        assert!(points.len() >= 2);
        Box::new(Self { points })
    }

    /// `Point(i)`. `None` if `i` is out of range.
    pub fn point(&self, i: usize) -> Option<&LinearEasingPoint> {
        self.points.get(i)
    }

    /// `Points()`.
    pub fn points(&self) -> &[LinearEasingPoint] {
        &self.points
    }

    /// `IsTrivial()`.
    pub fn is_trivial(&self) -> bool {
        self.points.is_empty()
    }
}

impl TimingFunction for LinearTimingFunction {
    fn get_type(&self) -> TimingFunctionType {
        TimingFunctionType::Linear
    }

    fn get_value(&self, input_progress: f64, _limit_direction: LimitDirection) -> f64 {
        if self.is_trivial() {
            return input_progress;
        }
        if input_progress.is_nan() {
            return input_progress;
        }
        // https://w3c.github.io/csswg-drafts/css-easing/#linear-easing-function-output
        // 1. Let points be linearEasingFunction's points.
        // 2. Let pointAIndex be index of the last item in points with an input less
        //    than or equal to inputProgress, or 0 if there is no match. Compare in
        //    fractional progress units (converting point percentage inputs rather
        //    than multiplying |input_progress| by 100) to avoid overflow.
        let len = self.points.len();
        let points = &self.points;
        // std::upper_bound with the predicate `progress < point.InputAsFraction()`.
        let mut low = 0;
        let mut high = len;
        while low < high {
            let mid = low + (high - low) / 2;
            let fraction = points[mid].input_as_fraction();
            if input_progress < fraction {
                high = mid;
            } else {
                low = mid + 1;
            }
        }
        let index = if low == len {
            len.saturating_sub(1)
        } else {
            low
        };
        let mut point_a_index = index.saturating_sub(1);
        // 3. If pointAIndex is equal to points size minus 1, decrement pointAIndex
        //    by 1.
        if point_a_index + 1 == len {
            point_a_index = point_a_index.saturating_sub(1);
        }
        let index = point_a_index;
        // 4. Let pointA be points[pointAIndex].
        // 5. Let pointB be points[pointAIndex + 1].
        let (Some(point_a), Some(point_b)) = (points.get(index), points.get(index + 1)) else {
            return input_progress;
        };
        let input_a = point_a.input_as_fraction();
        let input_b = point_b.input_as_fraction();
        // 6. If pointA's input is equal to pointB's input, return pointB's output.
        if input_a == input_b {
            return point_b.output;
        }
        // Short-circuit constant segments and exact endpoints to avoid 0 * inf = NaN
        // when inputs or outputs are extreme or non-finite.
        if point_a.output == point_b.output {
            return point_a.output;
        }
        if input_progress == input_a {
            return point_a.output;
        }
        if input_progress == input_b {
            return point_b.output;
        }
        // 7. Let progressFromPointA be inputProgress minus pointA's input.
        let progress_from_point_a = input_progress - input_a;
        // 8. Let pointInputRange be pointB's input minus pointA's input.
        let point_input_range = input_b - input_a;
        // 9. Let progressBetweenPoints be progressFromPointA divided by
        //    pointInputRange.
        let progress_between_points = progress_from_point_a / point_input_range;
        if progress_between_points.is_infinite() {
            let positive = (progress_between_points > 0.0) == (point_b.output > point_a.output);
            return if positive {
                f64::INFINITY
            } else {
                f64::NEG_INFINITY
            };
        }
        // 10-12. Linearly interpolate between pointA's output and pointB's output
        //        without overflowing (pointB.output - pointA.output).
        lerp(point_a.output, point_b.output, progress_between_points)
    }

    fn velocity(&self, _x: f64) -> f64 {
        0.0
    }

    fn clone_box(&self) -> Box<dyn TimingFunction> {
        Box::new(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_bezier_presets_match_css_values() {
        let ease = CubicBezierTimingFunction::create_preset(EaseType::Ease);
        assert_eq!(ease.ease_type(), EaseType::Ease);
        assert!((ease.bezier().get_x1() - 0.25).abs() < 1e-12);
        assert!((ease.bezier().get_y1() - 0.1).abs() < 1e-12);
        assert!((ease.bezier().get_x2() - 0.25).abs() < 1e-12);
        assert!((ease.bezier().get_y2() - 1.0).abs() < 1e-12);
        assert_eq!(ease.get_type(), TimingFunctionType::CubicBezier);

        let ease_in_out = CubicBezierTimingFunction::create_preset(EaseType::EaseInOut);
        assert_eq!(ease_in_out.ease_type(), EaseType::EaseInOut);
        assert!((ease_in_out.bezier().get_x2() - 0.58).abs() < 1e-12);
    }

    #[test]
    fn custom_cubic_bezier_is_custom() {
        let custom = CubicBezierTimingFunction::create(0.1, 0.2, 0.8, 0.9);
        assert_eq!(custom.ease_type(), EaseType::Custom);
        assert_eq!(custom.get_value(0.0, LimitDirection::Right), 0.0);
        assert_eq!(custom.get_value(1.0, LimitDirection::Right), 1.0);
        let clone = custom.clone_box();
        assert_eq!(clone.get_type(), TimingFunctionType::CubicBezier);
    }

    #[test]
    #[should_panic]
    fn create_preset_panics_for_custom() {
        let _ = CubicBezierTimingFunction::create_preset(EaseType::Custom);
    }

    #[test]
    fn steps_start_and_end() {
        // JUMP_END, four steps: 0 to 1/4 to 2/4 to 3/4 to 1.
        let end = StepsTimingFunction::create(4, StepPosition::End);
        assert_eq!(end.steps(), 4);
        assert_eq!(end.step_position(), StepPosition::End);
        assert_eq!(end.get_value(0.0, LimitDirection::Right), 0.0);
        assert_eq!(end.get_value(0.2, LimitDirection::Right), 0.0);
        assert_eq!(end.get_value(0.25, LimitDirection::Right), 0.25);
        assert_eq!(end.get_value(0.5, LimitDirection::Right), 0.5);
        assert_eq!(end.get_value(0.99, LimitDirection::Right), 0.75);
        assert_eq!(end.get_value(1.0, LimitDirection::Right), 1.0);
        // The left limit at a step boundary uses the previous step.
        assert_eq!(end.get_value(0.5, LimitDirection::Left), 0.25);
        assert_eq!(end.velocity(0.3), 0.0);
        assert_eq!(end.get_type(), TimingFunctionType::Steps);
    }

    #[test]
    fn steps_jump_start_begins_at_one_step() {
        let start = StepsTimingFunction::create(4, StepPosition::Start);
        assert_eq!(start.get_value(0.0, LimitDirection::Right), 0.25);
        assert_eq!(start.get_value(0.3, LimitDirection::Right), 0.5);
    }

    #[test]
    fn steps_jump_both_and_none_jump_counts() {
        // JUMP_BOTH with 2 steps has 3 jumps.
        let both = StepsTimingFunction::create(2, StepPosition::JumpBoth);
        assert_eq!(both.get_value(0.0, LimitDirection::Right), 1.0 / 3.0);
        assert_eq!(both.get_value(1.0, LimitDirection::Right), 1.0);
        // JUMP_NONE with 3 steps has 2 jumps.
        let none = StepsTimingFunction::create(3, StepPosition::JumpNone);
        assert_eq!(none.get_value(0.0, LimitDirection::Right), 0.0);
        assert_eq!(none.get_value(1.0, LimitDirection::Right), 1.0);
    }

    #[test]
    fn steps_clamp_out_of_range_progress() {
        let end = StepsTimingFunction::create(4, StepPosition::End);
        // The step index is clamped only on the side that t is in range for, so
        // the values outside [0, 1] are not clamped.
        assert_eq!(end.get_value(-1.0, LimitDirection::Right), -1.0);
        assert_eq!(end.get_value(2.0, LimitDirection::Right), 2.0);
    }

    #[test]
    fn linear_trivial_returns_input() {
        let trivial = LinearTimingFunction::create();
        assert!(trivial.is_trivial());
        assert_eq!(trivial.get_value(0.3, LimitDirection::Right), 0.3);
        assert!(trivial.get_value(f64::NAN, LimitDirection::Right).is_nan());
        assert_eq!(trivial.velocity(0.3), 0.0);
        assert_eq!(trivial.get_type(), TimingFunctionType::Linear);
        assert!(trivial.point(0).is_none());
    }

    #[test]
    fn linear_interpolates_between_points() {
        let linear = LinearTimingFunction::create_with_points(vec![
            LinearEasingPoint::new(0.0, 0.0),
            LinearEasingPoint::new(50.0, 1.0),
            LinearEasingPoint::new(100.0, 0.0),
        ]);
        assert!(!linear.is_trivial());
        assert_eq!(linear.points().len(), 3);
        assert_eq!(linear.point(1), Some(&LinearEasingPoint::new(50.0, 1.0)));
        assert_eq!(linear.get_value(0.0, LimitDirection::Right), 0.0);
        assert_eq!(linear.get_value(0.25, LimitDirection::Right), 0.5);
        assert_eq!(linear.get_value(0.5, LimitDirection::Right), 1.0);
        assert_eq!(linear.get_value(0.75, LimitDirection::Right), 0.5);
        assert_eq!(linear.get_value(1.0, LimitDirection::Right), 0.0);
        // Beyond the last point the last segment is extended.
        assert_eq!(linear.get_value(1.5, LimitDirection::Right), -1.0);
    }

    #[test]
    fn linear_equal_inputs_return_point_b_output() {
        let linear = LinearTimingFunction::create_with_points(vec![
            LinearEasingPoint::new(0.0, 0.0),
            LinearEasingPoint::new(100.0, 0.5),
            LinearEasingPoint::new(100.0, 1.0),
        ]);
        // Point A and point B both have input 1.0, so the output of point B is used.
        assert_eq!(linear.get_value(1.0, LimitDirection::Right), 1.0);
        assert_eq!(linear.get_value(0.5, LimitDirection::Right), 0.25);
    }

    #[test]
    fn linear_clone_keeps_points() {
        let linear = LinearTimingFunction::create_with_points(vec![
            LinearEasingPoint::new(0.0, 0.0),
            LinearEasingPoint::new(100.0, 2.0),
        ]);
        let clone = linear.clone_box();
        assert_eq!(clone.get_value(0.5, LimitDirection::Right), 1.0);
    }

    #[test]
    #[should_panic]
    fn linear_create_requires_two_points() {
        let _ = LinearTimingFunction::create_with_points(vec![LinearEasingPoint::new(0.0, 0.0)]);
    }
}
