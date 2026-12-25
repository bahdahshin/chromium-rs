// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/rrect_f.h` and `ui/gfx/geometry/rrect_f.cc`.
//!
//! `RRectF` wraps an `SkRRect`, here [`third_party_api::skia::RRect`]. The
//! rounded-rectangle rules (sorting the edges, scaling radii that do not fit,
//! `inset`, `contains`, `scaled`) are the ones of that type.

use std::ops::{Add, AddAssign, Sub, SubAssign};

use third_party_api::skia::{RRect as SkRRect, RRectType, Rect as SkRect};
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::geometry::rect_conversions::{to_enclosing_rect, to_enclosing_rect_ignoring_error};
use ui_gfx_s2::geometry::rect_f::{bounding_rect, RectF};
use ui_gfx_s3::geometry::rounded_corners_f::RoundedCornersF;

/// `std::fixed` with a precision of 3, as the C library prints a float.
fn format_fixed3(value: f32) -> String {
    let value = f64::from(value);
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan".to_string()
        } else {
            "nan".to_string()
        };
    }
    if value.is_infinite() {
        return if value < 0.0 {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    format!("{value:.3}")
}

/// `RectFToSkRect`: the edges are `x`, `y`, `right()` and `bottom()`.
fn rect_f_to_sk_rect(rect: &RectF) -> SkRect {
    SkRect {
        left: rect.x(),
        top: rect.y(),
        right: rect.right(),
        bottom: rect.bottom(),
    }
}

/// `SkRectToRectF`: the bounding rectangle of the two corners.
fn sk_rect_to_rect_f(rect: &SkRect) -> RectF {
    bounding_rect(
        &ui_gfx_s1::geometry::point_f::PointF::new(rect.left, rect.top),
        &ui_gfx_s1::geometry::point_f::PointF::new(rect.right, rect.bottom),
    )
}

/// `AboveTol`.
fn above_tol(val1: f32, val2: f32, tolerance: f32) -> bool {
    (val1 - val2).abs() > tolerance
}

/// `gfx::RRectF::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RRectFType {
    /// Zero width or height.
    Empty,
    /// Non-zero width and height, and zeroed radii: a pure rectangle.
    Rect,
    /// Non-zero width and height, and a single, non-zero value for all radii.
    Single,
    /// Non-zero width and height, X radii all equal and non-zero, Y radii all
    /// equal and non-zero, and not an oval.
    Simple,
    /// Non-zero width and height, X radii all equal to width/2, and Y radii all
    /// equal to height/2.
    Oval,
    /// Non-zero width and height, and arbitrary (non-equal) radii.
    Complex,
}

/// `gfx::RRectF::Corner`, with the values of `SkRRect::Corner`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RRectFCorner {
    UpperLeft = 0,
    UpperRight = 1,
    LowerRight = 2,
    LowerLeft = 3,
}

impl RRectFCorner {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::UpperLeft;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::LowerLeft;

    /// The index of the corner in the `SkRRect` radii.
    fn index(self) -> usize {
        self as usize
    }
}

/// `gfx::RRectF`: a rectangle with a radius for each corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RRectF {
    skrrect: SkRRect,
}

impl RRectF {
    /// `RRectF(const SkRRect& rect)`.
    pub fn from_sk_rrect(rect: SkRRect) -> Self {
        Self { skrrect: rect }
    }

    /// `explicit RRectF(const Rect& rect)`: no rounded corners.
    pub fn from_rect(rect: Rect) -> Self {
        Self::from_rect_f(&RectF::from(rect))
    }

    /// `explicit RRectF(const gfx::RectF& rect)`: no rounded corners.
    pub fn from_rect_f(rect: &RectF) -> Self {
        Self::from_rect_f_radius(rect, 0.0)
    }

    /// `RRectF(const gfx::RectF& rect, float radius)`.
    pub fn from_rect_f_radius(rect: &RectF, radius: f32) -> Self {
        Self::from_rect_f_radii(rect, radius, radius)
    }

    /// `RRectF(const gfx::RectF& rect, float x_rad, float y_rad)`.
    pub fn from_rect_f_radii(rect: &RectF, x_rad: f32, y_rad: f32) -> Self {
        Self::from_xywh_radii(
            rect.x(),
            rect.y(),
            rect.width(),
            rect.height(),
            x_rad,
            y_rad,
        )
    }

    /// `RRectF(float x, float y, float width, float height, float radius)`.
    pub fn from_xywh_radius(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Self {
        Self::from_xywh_radii(x, y, width, height, radius, radius)
    }

    /// `RRectF(float x, float y, float width, float height, float x_rad,
    /// float y_rad)`: all x radii are `x_rad`, and all y radii `y_rad`. If one
    /// of them is zero, all radii are zero.
    pub fn from_xywh_radii(
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        x_rad: f32,
        y_rad: f32,
    ) -> Self {
        let rect = rect_f_to_sk_rect(&RectF::from_xywh(x, y, width, height));
        let skrrect = SkRRect::with_radii_xy(rect, x_rad, y_rad);
        Self::from_sk_rrect_or_empty(skrrect)
    }

    /// `RRectF(float x, float y, float width, float height, float
    /// upper_left_x, ..., float lower_left_y)`: sets all four corners.
    #[allow(clippy::too_many_arguments)]
    pub fn from_xywh_corners(
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        upper_left_x: f32,
        upper_left_y: f32,
        upper_right_x: f32,
        upper_right_y: f32,
        lower_right_x: f32,
        lower_right_y: f32,
        lower_left_x: f32,
        lower_left_y: f32,
    ) -> Self {
        let rect = rect_f_to_sk_rect(&RectF::from_xywh(x, y, width, height));
        let radii = [
            [upper_left_x, upper_left_y],
            [upper_right_x, upper_right_y],
            [lower_right_x, lower_right_y],
            [lower_left_x, lower_left_y],
        ];
        Self::from_sk_rrect_or_empty(SkRRect::with_radii(rect, radii))
    }

    /// `RRectF(const gfx::RectF& rect, float upper_left_x, ...)`.
    #[allow(clippy::too_many_arguments)]
    pub fn from_rect_f_corners(
        rect: &RectF,
        upper_left_x: f32,
        upper_left_y: f32,
        upper_right_x: f32,
        upper_right_y: f32,
        lower_right_x: f32,
        lower_right_y: f32,
        lower_left_x: f32,
        lower_left_y: f32,
    ) -> Self {
        Self::from_xywh_corners(
            rect.x(),
            rect.y(),
            rect.width(),
            rect.height(),
            upper_left_x,
            upper_left_y,
            upper_right_x,
            upper_right_y,
            lower_right_x,
            lower_right_y,
            lower_left_x,
            lower_left_y,
        )
    }

    /// `RRectF(const gfx::RectF& rect, const gfx::RoundedCornersF& corners)`.
    /// Each corner has the same x and y radius.
    pub fn from_rect_f_rounded_corners(rect: &RectF, corners: &RoundedCornersF) -> Self {
        Self::from_rect_f_corners(
            rect,
            corners.upper_left(),
            corners.upper_left(),
            corners.upper_right(),
            corners.upper_right(),
            corners.lower_right(),
            corners.lower_right(),
            corners.lower_left(),
            corners.lower_left(),
        )
    }

    /// The constructors that take a size make an empty rectangle fully empty,
    /// not one with some non-zero dimensions.
    fn from_sk_rrect_or_empty(skrrect: SkRRect) -> Self {
        let mut out = Self { skrrect };
        if out.is_empty() {
            out.skrrect = SkRRect::default();
        }
        out
    }

    /// `rect()`.
    pub fn rect(&self) -> RectF {
        sk_rect_to_rect_f(&self.skrrect.rect)
    }

    /// `GetSimpleRadii`: the radii of the first corner, which are all the same
    /// for the types that have simple radii.
    pub fn get_simple_radii(&self) -> Vector2dF {
        let [x, y] = self.skrrect.radii[0];
        Vector2dF::new(x, y)
    }

    /// `GetSimpleRadius`.
    pub fn get_simple_radius(&self) -> f32 {
        self.skrrect.radii[0][0]
    }

    /// `Clear`: makes the rectangle empty.
    pub fn clear(&mut self) {
        self.skrrect = SkRRect::default();
    }

    /// `Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self == other
    }

    /// `GetType`.
    pub fn get_type(&self) -> RRectFType {
        match self.skrrect.kind() {
            RRectType::Empty => RRectFType::Empty,
            RRectType::Rect => RRectFType::Rect,
            kind @ (RRectType::Simple | RRectType::Oval) => {
                let [x, y] = self.skrrect.radii[0];
                if x == y {
                    RRectFType::Single
                } else if kind == RRectType::Simple {
                    RRectFType::Simple
                } else {
                    RRectFType::Oval
                }
            }
            RRectType::NinePatch | RRectType::Complex => RRectFType::Complex,
        }
    }

    /// `IsEmpty`.
    pub fn is_empty(&self) -> bool {
        self.get_type() == RRectFType::Empty
    }

    /// `HasRoundedCorners`.
    pub fn has_rounded_corners(&self) -> bool {
        !self.is_empty() && self.get_type() != RRectFType::Rect
    }

    /// `GetCornerRadii`.
    pub fn get_corner_radii(&self, corner: RRectFCorner) -> Vector2dF {
        let [x, y] = self.skrrect.radii[corner.index()];
        Vector2dF::new(x, y)
    }

    /// `GetAllRadii`, in the order of the corners.
    fn get_all_radii(&self) -> [[f32; 2]; 4] {
        self.skrrect.radii
    }

    /// `SetCornerRadii`.
    pub fn set_corner_radii(&mut self, corner: RRectFCorner, x_rad: f32, y_rad: f32) {
        let mut radii = self.get_all_radii();
        radii[corner.index()] = [x_rad, y_rad];
        self.skrrect = SkRRect::with_radii(self.skrrect.rect, radii);
    }

    /// `SetCornerRadii(Corner, const Vector2dF&)`.
    pub fn set_corner_radii_vector(&mut self, corner: RRectFCorner, radii: &Vector2dF) {
        self.set_corner_radii(corner, radii.x(), radii.y());
    }

    /// `Contains`: whether all of `rect` is inside the rounded rectangle.
    pub fn contains(&self, rect: &RectF) -> bool {
        self.skrrect.contains(&rect_f_to_sk_rect(rect))
    }

    /// `CornerBoundingRect`: the square that contains the corner's arc.
    pub fn corner_bounding_rect(&self, corner: RRectFCorner) -> RectF {
        let radii = self.get_corner_radii(corner);
        let mut bounding_box = RectF::new(radii.x(), radii.y());
        let rect = self.rect();
        match corner {
            RRectFCorner::UpperLeft => {
                bounding_box.offset(rect.x(), rect.y());
            }
            RRectFCorner::UpperRight => {
                bounding_box.offset(rect.right() - radii.x(), rect.y());
            }
            RRectFCorner::LowerRight => {
                bounding_box.offset(rect.right() - radii.x(), rect.bottom() - radii.y());
            }
            RRectFCorner::LowerLeft => {
                bounding_box.offset(rect.x(), rect.bottom() - radii.y());
            }
        }
        bounding_box
    }

    /// `Scale(float scale)`.
    pub fn scale(&mut self, scale: f32) {
        self.scale_xy(scale, scale);
    }

    /// `Scale(float x_scale, float y_scale)`. An empty rectangle stays empty,
    /// and a scale of zero or one that cannot be applied makes it empty.
    pub fn scale_xy(&mut self, x_scale: f32, y_scale: f32) {
        if self.is_empty() {
            // SkRRect doesn't support scaling of empty rects.
            return;
        }
        if x_scale == 0.0 || y_scale == 0.0 {
            // SkRRect doesn't support scaling TO an empty rect.
            self.skrrect = SkRRect::default();
            return;
        }
        self.skrrect = self.skrrect.scaled(x_scale, y_scale).unwrap_or_default();
    }

    /// `Offset(float horizontal, float vertical)`.
    pub fn offset(&mut self, horizontal: f32, vertical: f32) {
        self.skrrect.offset(horizontal, vertical);
    }

    /// `Offset(const Vector2dF& distance)`.
    pub fn offset_vector(&mut self, distance: &Vector2dF) {
        self.offset(distance.x(), distance.y());
    }

    /// `ToString`, as `to_string_cc`: the rectangle, then the radii.
    pub fn to_string_cc(&self) -> String {
        let rect = self.rect();
        let mut out = format!(
            "{},{} {}x{}",
            format_fixed3(rect.x()),
            format_fixed3(rect.y()),
            format_fixed3(rect.width()),
            format_fixed3(rect.height()),
        );
        let kind = self.get_type();
        if kind <= RRectFType::Rect {
            out.push_str(", rectangular");
        } else if kind <= RRectFType::Single {
            out.push_str(&format!(
                ", radius {}",
                format_fixed3(self.get_simple_radius())
            ));
        } else if kind <= RRectFType::Simple {
            let radii = self.get_simple_radii();
            out.push_str(&format!(
                ", x_rad {}, y_rad {}",
                format_fixed3(radii.x()),
                format_fixed3(radii.y())
            ));
        } else {
            out.push(',');
            for corner in [
                RRectFCorner::UpperLeft,
                RRectFCorner::UpperRight,
                RRectFCorner::LowerRight,
                RRectFCorner::LowerLeft,
            ] {
                let radii = self.get_corner_radii(corner);
                out.push_str(&format!(
                    " [{} {}]",
                    format_fixed3(radii.x()),
                    format_fixed3(radii.y())
                ));
            }
        }
        out
    }

    /// `ApproximatelyEqual`: the rectangles and each radius differ by at most
    /// `tolerance`.
    pub fn approximately_equal(&self, rect: &RRectF, tolerance: f32) -> bool {
        let (a, b) = (self.skrrect.rect, rect.skrrect.rect);
        if above_tol(a.left, b.left, tolerance)
            || above_tol(a.top, b.top, tolerance)
            || above_tol(a.right - a.left, b.right - b.left, tolerance)
            || above_tol(a.bottom - a.top, b.bottom - b.top, tolerance)
        {
            return false;
        }
        for (r1, r2) in self.skrrect.radii.iter().zip(rect.skrrect.radii.iter()) {
            if (r1[0] - r2[0]).abs() > tolerance || (r1[1] - r2[1]).abs() > tolerance {
                return false;
            }
        }
        true
    }

    /// `Inset(float val)`.
    pub fn inset(&mut self, val: f32) {
        self.inset_xy(val, val);
    }

    /// `Inset(float dx, float dy)`.
    pub fn inset_xy(&mut self, dx: f32, dy: f32) {
        self.skrrect = self.skrrect.inset(dx, dy);
    }

    /// `Outset(float val)`.
    pub fn outset(&mut self, val: f32) {
        self.outset_xy(val, val);
    }

    /// `Outset(float dx, float dy)`: the same as an inset by the negative
    /// amounts, as `SkRRect::outset` does.
    pub fn outset_xy(&mut self, dx: f32, dy: f32) {
        self.inset_xy(-dx, -dy);
    }

    /// `explicit operator SkRRect()`.
    pub fn to_sk_rrect(&self) -> SkRRect {
        self.skrrect
    }

    /// `ToEnclosingRRectF`: the enclosing rectangle, with the same corners.
    pub fn to_enclosing_rrect_f(rrect: &RRectF) -> RRectF {
        RRectF::from_rect_f_rounded_corners(
            &RectF::from(to_enclosing_rect(&rrect.rect())),
            &rrect.get_rounded_corners(),
        )
    }

    /// `ToEnclosingRRectFIgnoringError`.
    pub fn to_enclosing_rrect_f_ignoring_error(rrect: &RRectF, error: f32) -> RRectF {
        RRectF::from_rect_f_rounded_corners(
            &RectF::from(to_enclosing_rect_ignoring_error(&rrect.rect(), error)),
            &rrect.get_rounded_corners(),
        )
    }

    /// `GetRoundedCorners`: the x radius of each corner.
    fn get_rounded_corners(&self) -> RoundedCornersF {
        RoundedCornersF::from_corners(
            self.get_corner_radii(RRectFCorner::UpperLeft).x(),
            self.get_corner_radii(RRectFCorner::UpperRight).x(),
            self.get_corner_radii(RRectFCorner::LowerRight).x(),
            self.get_corner_radii(RRectFCorner::LowerLeft).x(),
        )
    }
}

impl From<SkRRect> for RRectF {
    /// `explicit RRectF(const SkRRect& rect)`.
    fn from(rect: SkRRect) -> Self {
        Self::from_sk_rrect(rect)
    }
}

impl AddAssign<Vector2dF> for RRectF {
    /// `operator+=(const gfx::Vector2dF& offset)`.
    fn add_assign(&mut self, offset: Vector2dF) {
        self.offset(offset.x(), offset.y());
    }
}

impl SubAssign<Vector2dF> for RRectF {
    /// `operator-=(const gfx::Vector2dF& offset)`.
    fn sub_assign(&mut self, offset: Vector2dF) {
        self.offset(-offset.x(), -offset.y());
    }
}

impl Add<Vector2dF> for RRectF {
    type Output = RRectF;

    /// `operator+(const RRectF& a, const gfx::Vector2dF& b)`.
    fn add(self, offset: Vector2dF) -> RRectF {
        let mut result = self;
        result += offset;
        result
    }
}

impl Sub<Vector2dF> for RRectF {
    type Output = RRectF;

    /// `operator-(const RRectF& a, const Vector2dF& b)`.
    fn sub(self, offset: Vector2dF) -> RRectF {
        let mut result = self;
        result -= offset;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::rrect_f_builder::RRectFBuilder;
    use ui_gfx_s1::geometry::point_f::PointF;
    use ui_gfx_s1::geometry::size_f::SizeF;

    /// `RRectF(x, y, width, height, radius)`.
    fn r5(x: f32, y: f32, w: f32, h: f32, radius: f32) -> RRectF {
        RRectF::from_xywh_radius(x, y, w, h, radius)
    }

    /// `RRectF(x, y, width, height, x_rad, y_rad)`.
    fn r6(x: f32, y: f32, w: f32, h: f32, x_rad: f32, y_rad: f32) -> RRectF {
        RRectF::from_xywh_radii(x, y, w, h, x_rad, y_rad)
    }

    /// `SkRect::MakeXYWH`.
    fn sk_rect(x: f32, y: f32, w: f32, h: f32) -> SkRect {
        SkRect {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }

    #[test]
    fn is_empty() {
        assert!(RRectF::default().is_empty());
        assert!(r6(0.0, 0.0, 0.0, 0.0, 0.0, 0.0).is_empty());
        assert!(r6(0.0, 0.0, 10.0, 0.0, 0.0, 0.0).is_empty());
        assert!(r6(0.0, 0.0, 0.0, 10.0, 0.0, 0.0).is_empty());
        assert!(r6(0.0, 0.0, 0.0, 10.0, 10.0, 0.0).is_empty());
        assert!(!r6(0.0, 0.0, 10.0, 10.0, 0.0, 0.0).is_empty());
    }

    #[test]
    fn equals() {
        assert_eq!(r6(0., 0., 0., 0., 0., 0.), r6(0., 0., 0., 0., 0., 0.));
        assert_eq!(r6(1., 2., 3., 4., 5., 6.), r6(1., 2., 3., 4., 5., 6.));
        assert_eq!(r6(1., 2., 3., 4., 5., 5.), r5(1., 2., 3., 4., 5.));
        assert_eq!(r6(0., 0., 2., 3., 0., 0.), r6(0., 0., 2., 3., 0., 1.));
        assert_eq!(r6(0., 0., 2., 3., 0., 0.), r6(0., 0., 2., 3., 1., 0.));
        assert_eq!(r6(1., 2., 3., 0., 5., 6.), r6(0., 0., 0., 0., 0., 0.));
        assert_eq!(r6(0., 0., 0., 0., 5., 6.), r6(0., 0., 0., 0., 0., 0.));
        assert_ne!(
            r6(10., 20., 30., 40., 7., 8.),
            r6(1., 20., 30., 40., 7., 8.)
        );
        assert_ne!(
            r6(10., 20., 30., 40., 7., 8.),
            r6(10., 2., 30., 40., 7., 8.)
        );
        assert_ne!(
            r6(10., 20., 30., 40., 7., 8.),
            r6(10., 20., 3., 40., 7., 8.)
        );
        assert_ne!(
            r6(10., 20., 30., 40., 7., 8.),
            r6(10., 20., 30., 4., 7., 8.)
        );
        assert_ne!(
            r6(10., 20., 30., 40., 7., 8.),
            r6(10., 20., 30., 40., 5., 8.)
        );
        assert_ne!(
            r6(10., 20., 30., 40., 7., 8.),
            r6(10., 20., 30., 40., 7., 6.)
        );
    }

    #[test]
    fn plus_minus_offset() {
        let a = r5(40., 50., 60., 70., 5.);
        let offset = Vector2dF::new(23., 34.);
        let mut correct = r5(63., 84., 60., 70., 5.);
        let mut b = a + offset;
        assert_eq!(b, correct);
        b = a;
        b.offset_vector(&offset);
        assert_eq!(b, correct);
        correct = r5(17., 16., 60., 70., 5.);
        b = a - offset;
        assert_eq!(b, correct);
        b = a;
        b.offset_vector(&Vector2dF::new(-23., -34.));
        assert_eq!(b, correct);
    }

    #[test]
    fn rrect_types() {
        let mut a = r6(40., 50., 0., 70., 0., 0.);
        assert_eq!(a.get_type(), RRectFType::Empty);
        assert!(a.is_empty());
        a = r6(40., 50., 60., 70., 0., 0.);
        assert_eq!(a.get_type(), RRectFType::Rect);
        a = r5(40., 50., 60., 70., 5.);
        assert_eq!(a.get_type(), RRectFType::Single);
        a = r6(40., 50., 60., 70., 5., 5.);
        assert_eq!(a.get_type(), RRectFType::Single);
        a = r6(40., 50., 60., 60., 30., 30.);
        assert_eq!(a.get_type(), RRectFType::Single);
        a = r6(40., 50., 60., 70., 6., 3.);
        assert_eq!(a.get_type(), RRectFType::Simple);
        a = r6(40., 50., 60., 70., 30., 3.);
        assert_eq!(a.get_type(), RRectFType::Simple);
        a = r6(40., 50., 60., 70., 30., 35.);
        assert_eq!(a.get_type(), RRectFType::Oval);
        a.set_corner_radii_vector(RRectFCorner::LowerRight, &Vector2dF::new(7., 8.));
        assert_eq!(a.get_type(), RRectFType::Complex);
        // When one radius is larger than half its dimension, both radii are
        // scaled down proportionately.
        a = r6(40., 50., 60., 70., 30., 70.);
        assert_eq!(a.get_type(), RRectFType::Simple);
        assert_eq!(a, r6(40., 50., 60., 70., 15., 35.));
        // If they stay equal to half the radius, it stays oval.
        a = r6(40., 50., 60., 70., 120., 140.);
        assert_eq!(a.get_type(), RRectFType::Oval);
    }

    fn check_radii(val: RRectF, radii: [f32; 8]) {
        let corners = [
            RRectFCorner::UpperLeft,
            RRectFCorner::UpperRight,
            RRectFCorner::LowerRight,
            RRectFCorner::LowerLeft,
        ];
        for (i, corner) in corners.into_iter().enumerate() {
            assert_eq!(
                val.get_corner_radii(corner),
                Vector2dF::new(radii[2 * i], radii[2 * i + 1])
            );
        }
    }

    #[test]
    fn rrect_radii() {
        let mut a = r6(40., 50., 60., 70., 0., 0.);
        check_radii(a, [0.; 8]);
        a.set_corner_radii(RRectFCorner::UpperLeft, 1., 2.);
        check_radii(a, [1., 2., 0., 0., 0., 0., 0., 0.]);
        a.set_corner_radii(RRectFCorner::UpperRight, 3., 4.);
        check_radii(a, [1., 2., 3., 4., 0., 0., 0., 0.]);
        a.set_corner_radii(RRectFCorner::LowerRight, 5., 6.);
        check_radii(a, [1., 2., 3., 4., 5., 6., 0., 0.]);
        a.set_corner_radii(RRectFCorner::LowerLeft, 7., 8.);
        check_radii(a, [1., 2., 3., 4., 5., 6., 7., 8.]);
        let b = RRectF::from_xywh_corners(40., 50., 60., 70., 1., 2., 3., 4., 5., 6., 7., 8.);
        assert_eq!(a, b);
    }

    #[test]
    fn from_rect_f() {
        // Check that explicit conversion from float rect works.
        let a = RectF::from_xywh(40., 50., 60., 70.);
        let b = r6(40., 50., 60., 70., 0., 0.);
        let c = RRectF::from_rect_f(&a);
        assert_eq!(b, c);
    }

    #[test]
    fn from_sk_rrect() {
        // Check that explicit conversion from SkRRect works.
        let a = SkRRect::with_radii_xy(sk_rect(40., 50., 60., 70.), 15., 25.);
        let b = r6(40., 50., 60., 70., 15., 25.);
        let c = RRectF::from_sk_rrect(a);
        assert_eq!(b, c);
        // Try with single radius constructor.
        let a = SkRRect::with_radii_xy(sk_rect(40., 50., 60., 70.), 15., 15.);
        let b = r5(40., 50., 60., 70., 15.);
        let c = RRectF::from_sk_rrect(a);
        assert_eq!(b, c);
    }

    #[test]
    fn from_rounded_corners_f() {
        let rect = RectF::new(50.0, 40.0);
        let corners = RoundedCornersF::from_corners(1.5, 2.5, 3.5, 4.5);
        let rrect_f = RRectF::from_rect_f_rounded_corners(&rect, &corners);
        let upper_left = rrect_f.get_corner_radii(RRectFCorner::UpperLeft);
        assert_eq!(corners.upper_left(), upper_left.x());
        assert_eq!(corners.upper_left(), upper_left.y());
        let upper_right = rrect_f.get_corner_radii(RRectFCorner::UpperRight);
        assert_eq!(corners.upper_right(), upper_right.x());
        assert_eq!(corners.upper_right(), upper_right.y());
        let lower_right = rrect_f.get_corner_radii(RRectFCorner::LowerRight);
        assert_eq!(corners.lower_right(), lower_right.x());
        assert_eq!(corners.lower_right(), lower_right.y());
        let lower_left = rrect_f.get_corner_radii(RRectFCorner::LowerLeft);
        assert_eq!(corners.lower_left(), lower_left.x());
        assert_eq!(corners.lower_left(), lower_left.y());
    }

    #[test]
    fn to_string() {
        let mut a = r6(40., 50., 60., 70., 0., 0.);
        assert_eq!(a.to_string_cc(), "40.000,50.000 60.000x70.000, rectangular");
        a = r5(40., 50., 60., 70., 15.);
        assert_eq!(
            a.to_string_cc(),
            "40.000,50.000 60.000x70.000, radius 15.000"
        );
        a = r6(40., 50., 60., 70., 15., 25.);
        assert_eq!(
            a.to_string_cc(),
            "40.000,50.000 60.000x70.000, x_rad 15.000, y_rad 25.000"
        );
        a.set_corner_radii_vector(RRectFCorner::LowerRight, &Vector2dF::new(7., 8.));
        assert_eq!(
            a.to_string_cc(),
            "40.000,50.000 60.000x70.000, [15.000 25.000] \
             [15.000 25.000] [7.000 8.000] [15.000 25.000]"
        );
    }

    #[test]
    fn sizes() {
        let mut a = r6(40., 50., 60., 70., 5., 6.);
        assert_eq!(a.rect().x(), 40.);
        assert_eq!(a.rect().y(), 50.);
        assert_eq!(a.rect().width(), 60.);
        assert_eq!(a.rect().height(), 70.);
        assert_eq!(a.get_simple_radii().x(), 5.);
        assert_eq!(a.get_simple_radii().y(), 6.);
        a = r6(40., 50., 60., 70., 5., 5.);
        assert_eq!(a.get_simple_radius(), 5.);
        a.clear();
        assert!(a.is_empty());
        // Make sure ovals can still get simple radii.
        a = r6(40., 50., 60., 70., 30., 35.);
        assert_eq!(a.get_type(), RRectFType::Oval);
        assert_eq!(a.get_simple_radii().x(), 30.);
        assert_eq!(a.get_simple_radii().y(), 35.);
    }

    #[test]
    fn contains() {
        let a = r6(40., 50., 60., 70., 5., 6.);
        let mut b = RectF::from_xywh(50., 60., 5., 6.);
        assert!(a.contains(&b));
        b = RectF::from_xywh(40., 50., 5., 6.); // Right on the border.
        assert!(!a.contains(&b));
        b = RectF::from_xywh(95., 114., 5., 6.); // Right on the border.
        assert!(!a.contains(&b));
        b = RectF::from_xywh(40., 50., 60., 70.);
        assert!(!a.contains(&b));
    }

    #[test]
    fn construct_from_rect() {
        let rect = Rect::from_xywh(1, 2, 3, 4);
        let rrect = RRectF::from_rect(rect);
        assert_eq!(RectF::from(rect), rrect.rect());
        assert!(!rrect.has_rounded_corners());
    }

    #[test]
    fn has_rounded_corners() {
        let mut a = RRectF::default();
        assert!(!a.has_rounded_corners());
        a = RRectF::from_rect_f(&RectF::new(10., 10.));
        assert!(!a.has_rounded_corners());
        a = RRectF::from_rect_f_rounded_corners(&RectF::default(), &RoundedCornersF::new(1.0));
        assert!(!a.has_rounded_corners());
        a = RRectF::from_rect_f_rounded_corners(&RectF::new(10., 10.), &RoundedCornersF::new(1.0));
        assert!(a.has_rounded_corners());
        a = RRectF::from_rect_f_rounded_corners(
            &RectF::new(10., 10.),
            &RoundedCornersF::from_corners(1., 0., 0., 0.),
        );
        assert!(a.has_rounded_corners());
    }

    #[test]
    fn scale() {
        struct Test {
            x1: f32,
            y1: f32,
            w1: f32,
            h1: f32,
            x_rad1: f32,
            y_rad1: f32,
            x_scale: f32,
            y_scale: f32,
            x2: f32,
            y2: f32,
            w2: f32,
            h2: f32,
            x_rad2: f32,
            y_rad2: f32,
        }
        let t =
            |x1, y1, w1, h1, x_rad1, y_rad1, x_scale, y_scale, x2, y2, w2, h2, x_rad2, y_rad2| {
                Test {
                    x1,
                    y1,
                    w1,
                    h1,
                    x_rad1,
                    y_rad1,
                    x_scale,
                    y_scale,
                    x2,
                    y2,
                    w2,
                    h2,
                    x_rad2,
                    y_rad2,
                }
            };
        let nan = f32::NAN;
        let max = f32::MAX;
        let tests = [
            t(3., 4., 5., 6., 0., 0., 1.5, 1.5, 4.5, 6., 7.5, 9., 0., 0.),
            t(3., 4., 5., 6., 1., 1., 1.5, 1.5, 4.5, 6., 7.5, 9., 1.5, 1.5),
            t(3., 4., 5., 6., 0., 0., 1.5, 3., 4.5, 12., 7.5, 18., 0., 0.),
            t(3., 4., 5., 6., 1., 1., 1.5, 3., 4.5, 12., 7.5, 18., 1.5, 3.),
            t(3., 4., 0., 6., 1., 1., 1.5, 1.5, 0., 0., 0., 0., 0., 0.),
            t(3., 4., 5., 6., 1., 1., 0., 0., 0., 0., 0., 0., 0., 0.),
            t(3., 4., 5., 6., 1., 1., 1., 0., 0., 0., 0., 0., 0., 0.),
            t(3., 4., 5., 6., 1., 1., 0., 1., 0., 0., 0., 0., 0., 0.),
            t(3., 4., 5., 6., 1., 1., max, 1., 0., 0., 0., 0., 0., 0.),
            t(3., 4., 5., 6., 1., 1., 1., max, 0., 0., 0., 0., 0., 0.),
            t(3., 4., 5., 6., 1., 1., max, max, 0., 0., 0., 0., 0., 0.),
            t(3., 4., 5., 6., 1., 1., nan, 1., 0., 0., 0., 0., 0., 0.),
            t(3., 4., 5., 6., 1., 1., 1., nan, 0., 0., 0., 0., 0., 0.),
            t(3., 4., 5., 6., 1., 1., nan, nan, 0., 0., 0., 0., 0., 0.),
        ];
        for test in &tests {
            let mut r1 = r6(test.x1, test.y1, test.w1, test.h1, test.x_rad1, test.y_rad1);
            let r2 = r6(test.x2, test.y2, test.w2, test.h2, test.x_rad2, test.y_rad2);
            r1.scale_xy(test.x_scale, test.y_scale);
            assert!(r1.get_type() <= RRectFType::Simple);
            assert_eq!(r1.rect().x(), r2.rect().x());
            assert_eq!(r1.rect().y(), r2.rect().y());
            assert_eq!(r1.rect().width(), r2.rect().width());
            assert_eq!(r1.rect().height(), r2.rect().height());
            assert_eq!(r1.get_simple_radii(), r2.get_simple_radii());
        }
    }

    #[test]
    fn inset_outset() {
        let a = r5(40., 50., 60., 70., 5.);
        let mut b = a;
        b.inset(3.);
        assert_eq!(b, r5(43., 53., 54., 64., 2.));
        b = a;
        b.outset(3.);
        assert_eq!(b, r5(37., 47., 66., 76., 8.));
    }

    #[test]
    fn build_from_rect_f() {
        let mut a = RectF::default();
        let b = RRectF::from_rect_f(&a);
        let c = RRectFBuilder::new().set_rect(&a).build();
        assert_eq!(b, c);
        a = RectF::new(60., 70.);
        let b = RRectF::from_rect_f(&a);
        let c = RRectFBuilder::new().set_rect(&a).build();
        assert_eq!(b, c);
        a = RectF::from_xywh(40., 50., 60., 70.);
        let b = RRectF::from_rect_f(&a);
        let c = RRectFBuilder::new().set_rect(&a).build();
        assert_eq!(b, c);
    }

    #[test]
    fn build_from_radius() {
        let mut a = r5(40., 50., 60., 70., 15.);
        let mut b = RRectFBuilder::new()
            .set_origin(40., 50.)
            .set_size(60., 70.)
            .set_radius(15.)
            .build();
        assert_eq!(a, b);
        a = r6(40., 50., 60., 70., 15., 25.);
        b = RRectFBuilder::new()
            .set_origin(40., 50.)
            .set_size(60., 70.)
            .set_radius_xy(15., 25.)
            .build();
        assert_eq!(a, b);
        let p = PointF::new(40., 50.);
        let s = SizeF::new(60., 70.);
        b = RRectFBuilder::new()
            .set_origin_point(&p)
            .set_size_f(&s)
            .set_radius_xy(15., 25.)
            .build();
        assert_eq!(a, b);
    }

    #[test]
    fn build_from_rect_f_with_radius() {
        let a = RectF::from_xywh(40., 50., 60., 70.);
        let b = RRectF::from_rect_f_radius(&a, 15.);
        let c = RRectFBuilder::new().set_rect(&a).set_radius(15.).build();
        assert_eq!(b, c);
        let b = RRectF::from_rect_f_radii(&a, 15., 25.);
        let c = RRectFBuilder::new()
            .set_rect(&a)
            .set_radius_xy(15., 25.)
            .build();
        assert_eq!(b, c);
    }

    #[test]
    fn build_from_corners() {
        let a = RRectF::from_xywh_corners(40., 50., 60., 70., 1., 2., 3., 4., 5., 6., 7., 8.);
        let b = RRectFBuilder::new()
            .set_origin(40., 50.)
            .set_size(60., 70.)
            .set_upper_left(1., 2.)
            .set_upper_right(3., 4.)
            .set_lower_right(5., 6.)
            .set_lower_left(7., 8.)
            .build();
        assert_eq!(a, b);
    }

    #[test]
    fn build_from_rect_f_with_corners() {
        let a = RectF::from_xywh(40., 50., 60., 70.);
        let b = RRectF::from_rect_f_corners(&a, 1., 2., 3., 4., 5., 6., 7., 8.);
        let c = RRectFBuilder::new()
            .set_rect(&a)
            .set_upper_left(1., 2.)
            .set_upper_right(3., 4.)
            .set_lower_right(5., 6.)
            .set_lower_left(7., 8.)
            .build();
        assert_eq!(b, c);
    }

    #[test]
    fn build_from_rounded_corners_f() {
        let a = RectF::from_xywh(40., 50., 60., 70.);
        let corners = RoundedCornersF::from_corners(1.5, 2.5, 3.5, 4.5);
        let b = RRectF::from_rect_f_rounded_corners(&a, &corners);
        let c = RRectFBuilder::new()
            .set_rect(&a)
            .set_corners(&corners)
            .build();
        assert_eq!(b, c);
    }

    #[test]
    fn build_from_corners_higher_than_size() {
        let a = RRectF::from_xywh_corners(0., 0., 20., 10., 12., 2., 8., 4., 14., 6., 6., 8.);
        let b = RRectFBuilder::new()
            .set_origin(0., 0.)
            .set_size(20., 10.)
            .set_upper_left(48., 8.)
            .set_upper_right(32., 16.)
            .set_lower_right(56., 24.)
            .set_lower_left(24., 32.)
            .build();
        assert_eq!(a, b);
    }

    #[test]
    fn build_from_rect_f_with_corners_higher_than_size() {
        let a = RectF::from_xywh(0., 0., 20., 10.);
        let b = RRectF::from_rect_f_corners(&a, 12., 2., 8., 4., 14., 6., 6., 8.);
        let c = RRectFBuilder::new()
            .set_rect(&a)
            .set_upper_left(48., 8.)
            .set_upper_right(32., 16.)
            .set_lower_right(56., 24.)
            .set_lower_left(24., 32.)
            .build();
        assert_eq!(b, c);
    }

    #[test]
    fn build_from_radius_and_corners() {
        let a = RRectF::from_xywh_corners(40., 50., 60., 70., 1., 2., 3., 4., 15., 25., 15., 25.);
        let b = RRectFBuilder::new()
            .set_origin(40., 50.)
            .set_size(60., 70.)
            .set_radius_xy(15., 25.)
            .set_upper_left(1., 2.)
            .set_upper_right(3., 4.)
            .build();
        assert_eq!(a, b);
    }
}
