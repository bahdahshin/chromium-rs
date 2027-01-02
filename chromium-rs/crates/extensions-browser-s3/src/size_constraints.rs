// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/app_window/size_constraints.{h,cc}`.

use ui_gfx_s1::geometry::{Insets, Size};
use ui_gfx_s3::geometry::rounded_corners_f::RoundedCornersF;

/// The value that represents an unbounded width or height.
pub const UNBOUNDED_SIZE: i32 = 0;

/// The minimum and maximum size of a window. A zero component means that the
/// size is unbounded in that direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeConstraints {
    minimum_size: Size,
    maximum_size: Size,
}

impl Default for SizeConstraints {
    /// No minimum, and an unbounded maximum.
    fn default() -> Self {
        Self {
            minimum_size: Size::new(0, 0),
            maximum_size: Size::new(UNBOUNDED_SIZE, UNBOUNDED_SIZE),
        }
    }
}

/// Converts a float to an int the way the C++ implicit conversion to `int`
/// does: the value is truncated towards zero.
fn float_to_int(value: f32) -> i32 {
    value as i32
}

impl SizeConstraints {
    pub fn new(min_size: Size, max_size: Size) -> Self {
        Self {
            minimum_size: min_size,
            maximum_size: max_size,
        }
    }

    /// Returns the minimum size required to prevent overlapping of rounded
    /// corners.
    pub fn get_minimum_size_supporting_rounded_corners(radii: &RoundedCornersF) -> Size {
        let width = (radii.upper_left() + radii.upper_right())
            .max(radii.lower_left() + radii.lower_right());
        let height = (radii.upper_left() + radii.lower_left())
            .max(radii.upper_right() + radii.lower_right());
        Size::new(float_to_int(width), float_to_int(height))
    }

    /// Adds the window constraints (frame insets and window radii) to a size
    /// constraint.
    pub fn add_window_to_constraints(
        size_constraints: Size,
        frame_insets: &Insets,
        window_radii: &RoundedCornersF,
    ) -> Size {
        let minimum_size = Self::get_minimum_size_supporting_rounded_corners(window_radii);
        let width = if size_constraints.width() == UNBOUNDED_SIZE {
            UNBOUNDED_SIZE
        } else {
            minimum_size
                .width()
                .max(size_constraints.width() + frame_insets.width())
        };
        let height = if size_constraints.height() == UNBOUNDED_SIZE {
            UNBOUNDED_SIZE
        } else {
            minimum_size
                .height()
                .max(size_constraints.height() + frame_insets.height())
        };
        Size::new(width, height)
    }

    /// Returns `size` with its components clamped to the minimum and maximum
    /// size.
    pub fn clamp_size(&self, mut size: Size) -> Size {
        let max_size = self.get_maximum_size();
        if max_size.width() != UNBOUNDED_SIZE {
            size.set_width(size.width().min(max_size.width()));
        }
        if max_size.height() != UNBOUNDED_SIZE {
            size.set_height(size.height().min(max_size.height()));
        }
        size.set_to_max(&self.get_minimum_size());
        size
    }

    /// True if either component of the minimum size is specified. The size
    /// is not checked with `Size::is_empty`, which is true when either
    /// component is zero.
    pub fn has_minimum_size(&self) -> bool {
        let min_size = self.get_minimum_size();
        min_size.width() != UNBOUNDED_SIZE || min_size.height() != UNBOUNDED_SIZE
    }

    /// True if either component of the maximum size is specified.
    pub fn has_maximum_size(&self) -> bool {
        let max_size = self.get_maximum_size();
        max_size.width() != UNBOUNDED_SIZE || max_size.height() != UNBOUNDED_SIZE
    }

    /// True if all components are specified and the minimum and maximum sizes
    /// are equal.
    pub fn has_fixed_size(&self) -> bool {
        !self.get_minimum_size().is_empty() && self.get_minimum_size() == self.get_maximum_size()
    }

    pub fn get_maximum_size(&self) -> Size {
        let width = if self.maximum_size.width() == UNBOUNDED_SIZE {
            UNBOUNDED_SIZE
        } else {
            self.maximum_size.width().max(self.minimum_size.width())
        };
        let height = if self.maximum_size.height() == UNBOUNDED_SIZE {
            UNBOUNDED_SIZE
        } else {
            self.maximum_size.height().max(self.minimum_size.height())
        };
        Size::new(width, height)
    }

    pub fn get_minimum_size(&self) -> Size {
        self.minimum_size
    }

    pub fn set_minimum_size(&mut self, min_size: Size) {
        self.minimum_size = min_size;
    }

    pub fn set_maximum_size(&mut self, max_size: Size) {
        self.maximum_size = max_size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corners(
        upper_left: f32,
        upper_right: f32,
        lower_right: f32,
        lower_left: f32,
    ) -> RoundedCornersF {
        let mut radii = RoundedCornersF::default();
        radii.set(upper_left, upper_right, lower_right, lower_left);
        radii
    }

    #[test]
    fn default_is_unbounded_with_no_minimum() {
        let constraints = SizeConstraints::default();
        assert_eq!(Size::new(0, 0), constraints.get_minimum_size());
        assert_eq!(Size::new(0, 0), constraints.get_maximum_size());
        assert!(!constraints.has_minimum_size());
        assert!(!constraints.has_maximum_size());
        assert!(!constraints.has_fixed_size());
    }

    #[test]
    fn minimum_size_supporting_rounded_corners() {
        // Opposite corners add up: the width is the larger of the top and
        // bottom sums, and the height the larger of the left and right sums.
        let radii = corners(10.0, 20.0, 5.0, 3.0);
        assert_eq!(
            Size::new(30, 25),
            SizeConstraints::get_minimum_size_supporting_rounded_corners(&radii)
        );
        // The float sums are truncated, as the implicit conversion to int does.
        let radii = corners(1.5, 1.5, 0.25, 0.25);
        assert_eq!(
            Size::new(3, 1),
            SizeConstraints::get_minimum_size_supporting_rounded_corners(&radii)
        );
    }

    #[test]
    fn add_window_keeps_unbounded_components() {
        let insets = Insets::tlbr(10, 4, 6, 8);
        let radii = RoundedCornersF::default();
        let size = SizeConstraints::add_window_to_constraints(
            Size::new(UNBOUNDED_SIZE, 100),
            &insets,
            &radii,
        );
        assert_eq!(Size::new(UNBOUNDED_SIZE, 100 + 16), size);
    }

    #[test]
    fn add_window_adds_the_frame_and_respects_the_corner_minimum() {
        let insets = Insets::tlbr(10, 4, 6, 8);
        let radii = corners(10.0, 10.0, 10.0, 10.0);
        let size = SizeConstraints::add_window_to_constraints(Size::new(50, 50), &insets, &radii);
        // 50 + 12 = 62 and 50 + 16 = 66, both above the corner minimum of 20.
        assert_eq!(Size::new(62, 66), size);
        // With a small size the corner minimum wins.
        let small = SizeConstraints::add_window_to_constraints(
            Size::new(1, 1),
            &Insets::default(),
            &corners(30.0, 30.0, 30.0, 30.0),
        );
        assert_eq!(Size::new(60, 60), small);
    }

    #[test]
    fn clamp_size_applies_maximum_then_minimum() {
        let mut constraints = SizeConstraints::default();
        constraints.set_minimum_size(Size::new(100, 0));
        constraints.set_maximum_size(Size::new(200, UNBOUNDED_SIZE));
        assert_eq!(
            Size::new(200, 500),
            constraints.clamp_size(Size::new(300, 500))
        );
        assert_eq!(
            Size::new(100, 30),
            constraints.clamp_size(Size::new(10, 30))
        );
    }

    #[test]
    fn maximum_is_never_below_minimum() {
        let constraints = SizeConstraints::new(Size::new(100, 50), Size::new(80, 60));
        assert_eq!(Size::new(100, 60), constraints.get_maximum_size());
        assert!(constraints.has_minimum_size());
        assert!(constraints.has_maximum_size());
    }

    #[test]
    fn fixed_size_needs_equal_non_empty_bounds() {
        assert!(SizeConstraints::new(Size::new(40, 40), Size::new(40, 40)).has_fixed_size());
        assert!(!SizeConstraints::new(Size::new(40, 0), Size::new(40, 0)).has_fixed_size());
        assert!(!SizeConstraints::new(Size::new(40, 40), Size::new(50, 40)).has_fixed_size());
    }
}
