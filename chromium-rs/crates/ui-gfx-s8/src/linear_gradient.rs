// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/linear_gradient.h` and `.cc`: a gradient of up to eight
//! alpha steps along a diagonal, at an angle in degrees.

use std::f32::consts::PI;

use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s4::geometry::transform::Transform;

/// `LinearGradient::kMaxStepSize`.
pub const MAX_STEP_SIZE: usize = 8;

/// `LinearGradient::StepArray`.
pub type StepArray = [Step; MAX_STEP_SIZE];

/// One step of a gradient.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// Fraction that defines a position in diagonal, from 0 to 1.
    pub fraction: f32,
    /// Alpha, from 0 to 255.
    pub alpha: u8,
}

/// `gfx::LinearGradient`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinearGradient {
    /// Angle in degrees.
    angle: i16,
    step_count: usize,
    steps: StepArray,
}

/// The gradient that `LinearGradient::GetEmpty` gives. It is shared and
/// read-only here.
static EMPTY: LinearGradient = LinearGradient {
    angle: 0,
    step_count: 0,
    steps: [Step {
        fraction: 0.0,
        alpha: 0,
    }; MAX_STEP_SIZE],
};

/// `base::DegToRad` for `float`.
fn deg_to_rad(deg: f32) -> f32 {
    deg * (PI / 180.0)
}

/// `base::RadToDeg` for `float`.
fn rad_to_deg(rad: f32) -> f32 {
    rad * (180.0 / PI)
}

/// `static_cast<int16_t>(std::round(angle))`, negated as an `int16_t`.
fn negated_rounded_angle(angle: f32) -> i16 {
    let rounded = angle.round() as i16;
    (-i32::from(rounded)) as i16
}

impl LinearGradient {
    /// The gradient with angle 0 and no steps.
    pub fn new() -> Self {
        Self::default()
    }

    /// A gradient with no steps at `angle` degrees.
    pub fn with_angle(angle: i16) -> Self {
        Self {
            angle,
            ..Self::default()
        }
    }

    /// `LinearGradient::GetEmpty`, which is read-only here.
    pub fn get_empty() -> &'static LinearGradient {
        &EMPTY
    }

    pub fn is_empty(&self) -> bool {
        self.step_count == 0
    }

    /// Adds a new step. The fractions must increase. A step beyond
    /// [`MAX_STEP_SIZE`] is ignored.
    pub fn add_step(&mut self, fraction: f32, alpha: u8) {
        debug_assert!(self.step_count < MAX_STEP_SIZE);
        debug_assert!(fraction >= 0.0);
        debug_assert!(fraction <= 1.0);
        debug_assert!(
            self.step_count == 0
                || self
                    .step_count
                    .checked_sub(1)
                    .and_then(|i| self.steps.get(i))
                    .is_some_and(|previous| previous.fraction < fraction),
            "the fractions of the steps must increase"
        );
        if let Some(slot) = self.steps.get_mut(self.step_count) {
            *slot = Step { fraction, alpha };
            self.step_count += 1;
        }
    }

    pub fn steps(&self) -> &StepArray {
        &self.steps
    }

    pub fn steps_mut(&mut self) -> &mut StepArray {
        &mut self.steps
    }

    pub fn step_count(&self) -> usize {
        self.step_count
    }

    /// The angle in degrees.
    pub fn angle(&self) -> i16 {
        self.angle
    }

    pub fn set_angle(&mut self, degree: i16) {
        self.angle = degree;
    }

    /// Reverses the steps.
    pub fn reverse_steps(&mut self) {
        self.steps.reverse();
        // `std::rotate(begin, end - step_count, end)`: the last `step_count`
        // elements move to the front. `step_count` is at most the array size.
        self.steps.rotate_right(self.step_count);
        for step in self.steps.iter_mut().take(self.step_count) {
            step.fraction = 1.0 - step.fraction;
        }
    }

    /// Transforms the angle by `transform`.
    pub fn apply_transform(&mut self, transform: &Transform) {
        if transform.is_identity_or_translation() {
            return;
        }

        let radian = deg_to_rad(f32::from(self.angle));
        let y = -radian.sin();
        let x = radian.cos();
        let origin: PointF = transform.map_point(PointF::default());
        let end: PointF = transform.map_point(PointF::new(x, y));
        let diff: Vector2dF = end - origin;
        let new_angle = rad_to_deg(diff.y().atan2(diff.x()));
        self.angle = negated_rounded_angle(new_angle);
    }

    /// Transforms the angle by an axis-aligned transform.
    pub fn apply_axis_transform(&mut self, transform: &AxisTransform2d) {
        let scale = transform.scale();
        if scale.x() == scale.y() {
            return;
        }

        let radian = deg_to_rad(f32::from(self.angle));
        let y = -radian.sin() * scale.y();
        let x = radian.cos() * scale.x();
        let new_angle = rad_to_deg(y.atan2(x));
        self.angle = negated_rounded_angle(new_angle);
    }

    /// `LinearGradient::ToString`.
    pub fn to_string_cc(&self) -> String {
        let mut result = format!(
            "LinearGradient{{angle={}, step_count={} [",
            self.angle, self.step_count
        );
        for (i, step) in self.steps.iter().take(self.step_count).enumerate() {
            if i > 0 {
                result.push_str(" - ");
            }
            result.push_str(&format!("{:.6}:{}", step.fraction, step.alpha));
        }
        result.push_str("]}");
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        let mut gradient = LinearGradient::with_angle(45);
        assert!(gradient.is_empty());
        gradient.add_step(0.1, 0);
        gradient.add_step(0.5, 50);
        gradient.add_step(0.8, 1);
        assert!(!gradient.is_empty());
        assert_eq!(45, gradient.angle());
        assert_eq!(3, gradient.step_count());
        assert!((gradient.steps()[0].fraction - 0.1).abs() < f32::EPSILON);
        assert_eq!(0, gradient.steps()[0].alpha);
        assert!((gradient.steps()[1].fraction - 0.5).abs() < f32::EPSILON);
        assert_eq!(50, gradient.steps()[1].alpha);
        assert!((gradient.steps()[2].fraction - 0.8).abs() < f32::EPSILON);
        assert_eq!(1, gradient.steps()[2].alpha);

        let mut gradient2 = LinearGradient::with_angle(90);
        gradient2.add_step(0.1, 0);
        gradient2.add_step(0.5, 50);
        gradient2.add_step(0.8, 1);
        assert_ne!(gradient, gradient2);
        gradient2.set_angle(45);
        assert_eq!(gradient, gradient2);
        gradient2.add_step(0.9, 0);
        assert_ne!(gradient, gradient2);
    }

    #[test]
    fn reverse() {
        let mut gradient = LinearGradient::with_angle(45);
        // Reversing an empty gradient does nothing.
        gradient.reverse_steps();
        gradient.add_step(0.1, 0);
        gradient.add_step(0.5, 50);
        gradient.add_step(0.8, 1);
        gradient.reverse_steps();
        assert_eq!(45, gradient.angle());
        assert_eq!(3, gradient.step_count());
        assert!((gradient.steps()[0].fraction - 0.2).abs() < 1e-6);
        assert_eq!(1, gradient.steps()[0].alpha);
        assert!((gradient.steps()[1].fraction - 0.5).abs() < 1e-6);
        assert_eq!(50, gradient.steps()[1].alpha);
        assert!((gradient.steps()[2].fraction - 0.9).abs() < 1e-6);
        assert_eq!(0, gradient.steps()[2].alpha);
    }

    #[test]
    fn apply_transform() {
        {
            let mut gradient = LinearGradient::with_angle(45);
            let mut transform = Transform::default();
            transform.translate(10.0, 50.0);
            gradient.apply_transform(&transform);
            assert_eq!(45, gradient.angle());
        }
        // Scale can change the angle.
        {
            let mut gradient = LinearGradient::with_angle(45);
            let mut transform = Transform::default();
            transform.scale(1.0, 10.0);
            gradient.apply_transform(&transform);
            assert_eq!(84, gradient.angle());
        }
        {
            let mut gradient = LinearGradient::with_angle(45);
            let mut transform = Transform::default();
            transform.rotate(45.0);
            gradient.apply_transform(&transform);
            assert_eq!(0, gradient.angle());
        }
    }

    #[test]
    fn apply_axis_transform2d() {
        {
            let mut gradient = LinearGradient::with_angle(45);
            let transform = AxisTransform2d::from_scale_and_translation(
                Vector2dF::new(1.0, 1.0),
                Vector2dF::new(10.0, 50.0),
            );
            gradient.apply_axis_transform(&transform);
            assert_eq!(45, gradient.angle());
        }
        // Scale can change the angle.
        {
            let mut gradient = LinearGradient::with_angle(45);
            let transform = AxisTransform2d::from_scale_and_translation(
                Vector2dF::new(1.0, 10.0),
                Vector2dF::new(10.0, 50.0),
            );
            gradient.apply_axis_transform(&transform);
            assert_eq!(84, gradient.angle());
        }
    }

    #[test]
    fn empty_is_shared_and_empty() {
        assert!(LinearGradient::get_empty().is_empty());
        assert_eq!(&LinearGradient::default(), LinearGradient::get_empty());
    }

    #[test]
    fn to_string_lists_the_steps() {
        let mut gradient = LinearGradient::with_angle(-30);
        gradient.add_step(0.25, 7);
        gradient.add_step(1.0, 255);
        assert_eq!(
            "LinearGradient{angle=-30, step_count=2 [0.250000:7 - 1.000000:255]}",
            gradient.to_string_cc()
        );
    }
}
