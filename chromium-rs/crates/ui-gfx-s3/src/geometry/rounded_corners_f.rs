// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/rounded_corners_f.h` and `.cc`.

use std::fmt;

/// `gfx::RoundedCornersF`: the geometry of a region with rounded corners. The
/// four radii are in the order upper left, upper right, lower right and lower
/// left.
///
/// A radius that is smaller than a few epsilons is stored as zero, as in
/// `gfx::Size`. A NaN radius is stored as zero too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoundedCornersF {
    upper_left: f32,
    upper_right: f32,
    lower_right: f32,
    lower_left: f32,
}

/// Radii at or below this value are zero.
const K_TRIVIAL: f32 = 8.0 * f32::EPSILON;

impl RoundedCornersF {
    /// Orders two sets of radii by their four values, in the order of the
    /// constructor parameters.
    pub fn compare(a: &Self, b: &Self) -> bool {
        (a.upper_left, a.upper_right, a.lower_right, a.lower_left)
            < (b.upper_left, b.upper_right, b.lower_right, b.lower_left)
    }

    /// Creates the same radius for all corners.
    pub fn new(all: f32) -> Self {
        Self::from_corners(all, all, all, all)
    }

    /// Creates four different corner radii.
    pub fn from_corners(
        upper_left: f32,
        upper_right: f32,
        lower_right: f32,
        lower_left: f32,
    ) -> Self {
        Self {
            upper_left: Self::clamp(upper_left),
            upper_right: Self::clamp(upper_right),
            lower_right: Self::clamp(lower_right),
            lower_left: Self::clamp(lower_left),
        }
    }

    pub fn upper_left(&self) -> f32 {
        self.upper_left
    }

    pub fn upper_right(&self) -> f32 {
        self.upper_right
    }

    pub fn lower_right(&self) -> f32 {
        self.lower_right
    }

    pub fn lower_left(&self) -> f32 {
        self.lower_left
    }

    pub fn set_upper_left(&mut self, upper_left: f32) {
        self.upper_left = Self::clamp(upper_left);
    }

    pub fn set_upper_right(&mut self, upper_right: f32) {
        self.upper_right = Self::clamp(upper_right);
    }

    pub fn set_lower_right(&mut self, lower_right: f32) {
        self.lower_right = Self::clamp(lower_right);
    }

    pub fn set_lower_left(&mut self, lower_left: f32) {
        self.lower_left = Self::clamp(lower_left);
    }

    /// Sets the four radii, in the order of the constructor parameters.
    pub fn set(&mut self, upper_left: f32, upper_right: f32, lower_right: f32, lower_left: f32) {
        *self = Self::from_corners(upper_left, upper_right, lower_right, lower_left);
    }

    /// True if all of the corners are square.
    pub fn is_empty(&self) -> bool {
        self.upper_left == 0.0
            && self.upper_right == 0.0
            && self.lower_right == 0.0
            && self.lower_left == 0.0
    }

    /// Scales each corner radius by `scale`.
    pub fn scale(&mut self, scale: f32) {
        self.set(
            self.upper_left * scale,
            self.upper_right * scale,
            self.lower_right * scale,
            self.lower_left * scale,
        );
    }

    /// Prevents values that are smaller than zero or negligibly small.
    const fn clamp(f: f32) -> f32 {
        if f > K_TRIVIAL {
            f
        } else {
            0.0
        }
    }
}

impl fmt::Display for RoundedCornersF {
    /// Prints the four radii in the order of the constructor parameters, with
    /// six decimals, as `%f` does.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:.6},{:.6},{:.6},{:.6}",
            self.upper_left, self.upper_right, self.lower_right, self.lower_left
        )
    }
}

/// `gfx::ScaleRoundedCorners`: a copy of `corners`, with each radius scaled.
pub fn scale_rounded_corners(mut corners: RoundedCornersF, scale: f32) -> RoundedCornersF {
    corners.scale(scale);
    corners
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_empty_and_zero(rc: &RoundedCornersF) {
        assert!(rc.is_empty());
        assert_eq!(rc.upper_left(), 0.0);
        assert_eq!(rc.upper_right(), 0.0);
        assert_eq!(rc.lower_right(), 0.0);
        assert_eq!(rc.lower_left(), 0.0);
    }

    #[test]
    fn default_constructor() {
        let rc = RoundedCornersF::default();
        assert_eq!(rc.upper_left(), 0.0);
        assert_eq!(rc.upper_right(), 0.0);
        assert_eq!(rc.lower_right(), 0.0);
        assert_eq!(rc.lower_left(), 0.0);
    }

    #[test]
    fn from_single_value() {
        let value = 1.33f32;
        let rc = RoundedCornersF::new(value);
        assert_eq!(rc.upper_left(), value);
        assert_eq!(rc.upper_right(), value);
        assert_eq!(rc.lower_right(), value);
        assert_eq!(rc.lower_left(), value);
    }

    #[test]
    fn from_four_values() {
        let rc = RoundedCornersF::from_corners(1.33, 2.66, 0.1, 50.0);
        assert_eq!(rc.upper_left(), 1.33);
        assert_eq!(rc.upper_right(), 2.66);
        assert_eq!(rc.lower_right(), 0.1);
        assert_eq!(rc.lower_left(), 50.0);
    }

    #[test]
    fn is_empty() {
        assert!(RoundedCornersF::default().is_empty());
        assert!(!RoundedCornersF::new(1.0).is_empty());
        assert!(!RoundedCornersF::from_corners(1.0, 0.0, 0.0, 0.0).is_empty());
        assert!(!RoundedCornersF::from_corners(0.0, 1.0, 0.0, 0.0).is_empty());
        assert!(!RoundedCornersF::from_corners(0.0, 0.0, 1.0, 0.0).is_empty());
        assert!(!RoundedCornersF::from_corners(0.0, 0.0, 0.0, 1.0).is_empty());
    }

    #[test]
    fn equality() {
        let corners = RoundedCornersF::from_corners(1.33, 2.66, 0.1, 50.0);
        let mut rc = corners;
        assert!(rc == corners);
        assert!(!(rc != corners));
        rc.set_upper_left(2.0);
        assert!(rc != corners);
        rc = corners;
        rc.set_upper_right(2.0);
        assert!(rc != corners);
        rc = corners;
        rc.set_lower_left(2.0);
        assert!(rc != corners);
        rc = corners;
        rc.set_lower_right(2.0);
        assert!(rc != corners);
    }

    #[test]
    fn compare() {
        let corners = RoundedCornersF::from_corners(1.0, 2.0, 3.0, 4.0);
        assert!(!RoundedCornersF::compare(&corners, &corners));
        // upper_left.
        assert!(RoundedCornersF::compare(
            &RoundedCornersF::from_corners(0.0, 2.0, 3.0, 4.0),
            &corners
        ));
        assert!(!RoundedCornersF::compare(
            &RoundedCornersF::from_corners(2.0, 2.0, 3.0, 4.0),
            &corners
        ));
        // upper_right.
        assert!(RoundedCornersF::compare(
            &RoundedCornersF::from_corners(1.0, 1.0, 3.0, 4.0),
            &corners
        ));
        assert!(!RoundedCornersF::compare(
            &RoundedCornersF::from_corners(1.0, 3.0, 3.0, 4.0),
            &corners
        ));
        // lower_right.
        assert!(RoundedCornersF::compare(
            &RoundedCornersF::from_corners(1.0, 2.0, 2.0, 4.0),
            &corners
        ));
        assert!(!RoundedCornersF::compare(
            &RoundedCornersF::from_corners(1.0, 2.0, 4.0, 4.0),
            &corners
        ));
        // lower_left.
        assert!(RoundedCornersF::compare(
            &RoundedCornersF::from_corners(1.0, 2.0, 3.0, 3.0),
            &corners
        ));
        assert!(!RoundedCornersF::compare(
            &RoundedCornersF::from_corners(1.0, 2.0, 3.0, 5.0),
            &corners
        ));
    }

    #[test]
    fn set() {
        let mut rc = RoundedCornersF::from_corners(1.0, 2.0, 3.0, 4.0);
        rc.set(4.0, 3.0, 2.0, 1.0);
        assert_eq!(rc.upper_left(), 4.0);
        assert_eq!(rc.upper_right(), 3.0);
        assert_eq!(rc.lower_right(), 2.0);
        assert_eq!(rc.lower_left(), 1.0);
    }

    #[test]
    fn set_properties() {
        let mut rc = RoundedCornersF::from_corners(1.0, 2.0, 3.0, 4.0);
        rc.set_upper_left(50.0);
        assert_eq!(rc.upper_left(), 50.0);
        assert_eq!(rc.upper_right(), 2.0);
        assert_eq!(rc.lower_right(), 3.0);
        assert_eq!(rc.lower_left(), 4.0);
        rc.set_upper_right(40.0);
        assert_eq!(rc.upper_left(), 50.0);
        assert_eq!(rc.upper_right(), 40.0);
        assert_eq!(rc.lower_right(), 3.0);
        assert_eq!(rc.lower_left(), 4.0);
        rc.set_lower_right(30.0);
        assert_eq!(rc.upper_left(), 50.0);
        assert_eq!(rc.upper_right(), 40.0);
        assert_eq!(rc.lower_right(), 30.0);
        assert_eq!(rc.lower_left(), 4.0);
        rc.set_lower_left(20.0);
        assert_eq!(rc.upper_left(), 50.0);
        assert_eq!(rc.upper_right(), 40.0);
        assert_eq!(rc.lower_right(), 30.0);
        assert_eq!(rc.lower_left(), 20.0);
    }

    #[test]
    fn epsilon() {
        let epsilon = f32::EPSILON;
        let mut rc = RoundedCornersF::from_corners(epsilon, epsilon, epsilon, epsilon);
        verify_empty_and_zero(&rc);
        rc.set_upper_left(epsilon);
        verify_empty_and_zero(&rc);
        rc.set_upper_right(epsilon);
        verify_empty_and_zero(&rc);
        rc.set_lower_right(epsilon);
        verify_empty_and_zero(&rc);
        rc.set_lower_left(epsilon);
        verify_empty_and_zero(&rc);
        rc.set(epsilon, epsilon, epsilon, epsilon);
        verify_empty_and_zero(&rc);
    }

    #[test]
    fn negative() {
        let negative = -0.5f32;
        let mut rc = RoundedCornersF::from_corners(negative, negative, negative, negative);
        verify_empty_and_zero(&rc);
        rc.set_upper_left(negative);
        verify_empty_and_zero(&rc);
        rc.set_upper_right(negative);
        verify_empty_and_zero(&rc);
        rc.set_lower_right(negative);
        verify_empty_and_zero(&rc);
        rc.set_lower_left(negative);
        verify_empty_and_zero(&rc);
        rc.set(negative, negative, negative, negative);
        verify_empty_and_zero(&rc);
    }

    #[test]
    fn scale() {
        let mut rc = RoundedCornersF::from_corners(1.33, 2.66, 3.99, 5.32);
        rc.scale(2.0);
        assert_eq!(rc.upper_left(), 2.66);
        assert_eq!(rc.upper_right(), 5.32);
        assert_eq!(rc.lower_right(), 7.98);
        assert_eq!(rc.lower_left(), 10.64);

        let scaled = scale_rounded_corners(rc, 2.0);
        assert_eq!(scaled.upper_left(), 5.32);
        assert_eq!(scaled.upper_right(), 10.64);
        assert_eq!(scaled.lower_right(), 15.96);
        assert_eq!(scaled.lower_left(), 21.28);

        // A negative scale gives zero.
        rc.scale(-1.0);
        verify_empty_and_zero(&rc);
    }

    #[test]
    fn display_prints_four_fixed_decimals() {
        let rc = RoundedCornersF::from_corners(1.0, 2.5, 0.0, 3.0);
        assert_eq!(rc.to_string(), "1.000000,2.500000,0.000000,3.000000");
    }
}
