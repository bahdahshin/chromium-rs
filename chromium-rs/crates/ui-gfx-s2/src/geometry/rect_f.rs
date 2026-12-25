// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Floating-point rectangles, `ui/gfx/geometry/rect_f.h` and `rect_f.cc`.

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, AddAssign, Sub, SubAssign};

use ui_gfx_s1::geometry::{
    insets_f::InsetsF, outsets_f::OutsetsF, point_f::scale_point, point_f::PointF, size::Size,
    size_f::scale_size, size_f::SizeF, vector2d_f::Vector2dF,
};

use crate::geometry::rect::Rect;
use crate::numeric::{next_after_toward_infinity, std_max, std_min};

/// `AdjustAlongAxis` in `rect_f.cc`.
fn adjust_along_axis(dst_origin: f32, dst_size: f32, origin: &mut f32, size: &mut f32) {
    *size = std_min(dst_size, *size);
    if *origin < dst_origin {
        *origin = dst_origin;
    } else {
        *origin = std_min(dst_origin + dst_size, *origin + *size) - *size;
    }
}

/// `base::IsValueInRangeForNumericType<int>` for a float.
fn is_value_in_range_for_int(value: f32) -> bool {
    (-2_147_483_648.0..2_147_483_648.0).contains(&value)
}

/// A rectangle of floats: an origin and a size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RectF {
    origin: PointF,
    size: SizeF,
}

impl RectF {
    /// A rectangle at the origin with the given width and height.
    pub fn new(width: f32, height: f32) -> Self {
        RectF {
            origin: PointF::new(0.0, 0.0),
            size: SizeF::new(width, height),
        }
    }

    /// A rectangle at `(x, y)` with the given width and height.
    pub fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Self {
        RectF {
            origin: PointF::new(x, y),
            size: SizeF::new(width, height),
        }
    }

    /// A rectangle at the origin with the given size.
    pub fn from_size(size: SizeF) -> Self {
        RectF {
            origin: PointF::new(0.0, 0.0),
            size,
        }
    }

    /// A rectangle at the origin with an integer size.
    pub fn from_int_size(size: Size) -> Self {
        RectF::from_size(SizeF::new(size.width() as f32, size.height() as f32))
    }

    /// A rectangle at `origin` with the given size.
    pub fn from_origin_size(origin: PointF, size: SizeF) -> Self {
        RectF { origin, size }
    }

    pub fn x(&self) -> f32 {
        self.origin.x()
    }

    pub fn set_x(&mut self, x: f32) {
        self.origin.set_x(x);
    }

    pub fn y(&self) -> f32 {
        self.origin.y()
    }

    pub fn set_y(&mut self, y: f32) {
        self.origin.set_y(y);
    }

    pub fn width(&self) -> f32 {
        self.size.width()
    }

    pub fn set_width(&mut self, width: f32) {
        self.size.set_width(width);
    }

    pub fn height(&self) -> f32 {
        self.size.height()
    }

    pub fn set_height(&mut self, height: f32) {
        self.size.set_height(height);
    }

    pub fn origin(&self) -> &PointF {
        &self.origin
    }

    pub fn set_origin(&mut self, origin: PointF) {
        self.origin = origin;
    }

    pub fn size(&self) -> &SizeF {
        &self.size
    }

    pub fn set_size(&mut self, size: SizeF) {
        self.size = size;
    }

    pub fn right(&self) -> f32 {
        self.x() + self.width()
    }

    pub fn bottom(&self) -> f32 {
        self.y() + self.height()
    }

    pub fn top_right(&self) -> PointF {
        PointF::new(self.right(), self.y())
    }

    pub fn bottom_left(&self) -> PointF {
        PointF::new(self.x(), self.bottom())
    }

    pub fn bottom_right(&self) -> PointF {
        PointF::new(self.right(), self.bottom())
    }

    pub fn left_center(&self) -> PointF {
        PointF::new(self.x(), self.y() + self.height() / 2.0)
    }

    pub fn top_center(&self) -> PointF {
        PointF::new(self.x() + self.width() / 2.0, self.y())
    }

    pub fn right_center(&self) -> PointF {
        PointF::new(self.right(), self.y() + self.height() / 2.0)
    }

    pub fn bottom_center(&self) -> PointF {
        PointF::new(self.x() + self.width() / 2.0, self.bottom())
    }

    pub fn offset_from_origin(&self) -> Vector2dF {
        Vector2dF::new(self.x(), self.y())
    }

    pub fn set_rect(&mut self, x: f32, y: f32, width: f32, height: f32) {
        self.origin.set_point(x, y);
        self.size.set_size(width, height);
    }

    /// Shrinks the rectangle by `inset` on every side.
    pub fn inset_uniform(&mut self, inset: f32) {
        self.inset(InsetsF::new(inset));
    }

    /// Shrinks the rectangle by `insets`.
    pub fn inset(&mut self, insets: InsetsF) {
        self.origin += Vector2dF::new(insets.left(), insets.top());
        self.set_width(self.width() - insets.width());
        self.set_height(self.height() - insets.height());
    }

    /// Grows the rectangle by `outset` on every side.
    pub fn outset_uniform(&mut self, outset: f32) {
        self.inset_uniform(-outset);
    }

    /// Grows the rectangle by `outsets`.
    pub fn outset(&mut self, outsets: OutsetsF) {
        self.inset(outsets.to_insets());
    }

    /// Moves the rectangle by `(horizontal, vertical)`.
    pub fn offset(&mut self, horizontal: f32, vertical: f32) {
        self.origin += Vector2dF::new(horizontal, vertical);
    }

    /// Moves the rectangle by `distance`.
    pub fn offset_by_vector(&mut self, distance: Vector2dF) {
        self.offset(distance.x(), distance.y());
    }

    /// The insets from this rectangle's edges to the edges of `inner`.
    pub fn insets_from(&self, inner: &RectF) -> InsetsF {
        InsetsF::tlbr(
            inner.y() - self.y(),
            inner.x() - self.x(),
            self.bottom() - inner.bottom(),
            self.right() - inner.right(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.size.is_empty()
    }

    /// Whether `(point_x, point_y)` is inside. The right and bottom edges are
    /// not inside.
    pub fn contains_xy(&self, point_x: f32, point_y: f32) -> bool {
        point_x >= self.x()
            && point_x < self.right()
            && point_y >= self.y()
            && point_y < self.bottom()
    }

    pub fn contains(&self, point: &PointF) -> bool {
        self.contains_xy(point.x(), point.y())
    }

    /// Whether `(point_x, point_y)` is inside, with the right and bottom edges
    /// included.
    pub fn inclusive_contains_xy(&self, point_x: f32, point_y: f32) -> bool {
        point_x >= self.x()
            && point_x <= self.right()
            && point_y >= self.y()
            && point_y <= self.bottom()
    }

    pub fn inclusive_contains(&self, point: &PointF) -> bool {
        self.inclusive_contains_xy(point.x(), point.y())
    }

    /// Whether `rect` is entirely inside this rectangle.
    pub fn contains_rect(&self, rect: &RectF) -> bool {
        rect.x() >= self.x()
            && rect.right() <= self.right()
            && rect.y() >= self.y()
            && rect.bottom() <= self.bottom()
    }

    pub fn intersects(&self, rect: &RectF) -> bool {
        !self.is_empty()
            && !rect.is_empty()
            && rect.x() < self.right()
            && rect.right() > self.x()
            && rect.y() < self.bottom()
            && rect.bottom() > self.y()
    }

    pub fn intersect(&mut self, rect: &RectF) {
        if self.is_empty() || rect.is_empty() {
            self.set_rect(0.0, 0.0, 0.0, 0.0);
            return;
        }
        let rx = std_max(self.x(), rect.x());
        let ry = std_max(self.y(), rect.y());
        let rr = std_min(self.right(), rect.right());
        let rb = std_min(self.bottom(), rect.bottom());
        if rx >= rr || ry >= rb {
            self.set_rect(0.0, 0.0, 0.0, 0.0);
            return;
        }
        self.set_rect(rx, ry, rr - rx, rb - ry);
    }

    /// Intersects with `rect`, keeping the edges. Returns false and makes the
    /// rectangle empty when the two do not overlap or touch.
    pub fn inclusive_intersect(&mut self, rect: &RectF) -> bool {
        let rx = std_max(self.x(), rect.x());
        let ry = std_max(self.y(), rect.y());
        let rr = std_min(self.right(), rect.right());
        let rb = std_min(self.bottom(), rect.bottom());
        if rx > rr || ry > rb {
            self.set_rect(0.0, 0.0, 0.0, 0.0);
            return false;
        }
        self.set_rect(rx, ry, rr - rx, rb - ry);
        true
    }

    /// Grows the rectangle to contain `rect`. An empty rectangle is replaced
    /// by `rect`, and an empty `rect` is ignored.
    pub fn union(&mut self, rect: &RectF) {
        if self.is_empty() {
            *self = *rect;
            return;
        }
        if rect.is_empty() {
            return;
        }
        self.union_even_if_empty(rect);
    }

    /// Grows the rectangle to contain `rect`, even when either is empty. When
    /// the float result cannot hold the right or bottom edge exactly, the
    /// size is raised by one ulp, as in the C++.
    pub fn union_even_if_empty(&mut self, rect: &RectF) {
        let rx = std_min(self.x(), rect.x());
        let ry = std_min(self.y(), rect.y());
        let rr = std_max(self.right(), rect.right());
        let rb = std_max(self.bottom(), rect.bottom());
        self.set_rect(rx, ry, rr - rx, rb - ry);
        if self.right() < rr && self.width() < f32::MAX {
            self.size.set_to_next_width();
        }
        if self.bottom() < rb && self.height() < f32::MAX {
            self.size.set_to_next_height();
        }
    }

    /// Removes `rect` from this rectangle. See [`Rect::subtract`].
    pub fn subtract(&mut self, rect: &RectF) {
        if !self.intersects(rect) {
            return;
        }
        if rect.contains_rect(self) {
            self.set_rect(0.0, 0.0, 0.0, 0.0);
            return;
        }
        let mut rx = self.x();
        let mut ry = self.y();
        let mut rr = self.right();
        let mut rb = self.bottom();
        if rect.y() <= self.y() && rect.bottom() >= self.bottom() {
            if rect.x() <= self.x() {
                rx = rect.right();
            } else if rect.right() >= self.right() {
                rr = rect.x();
            }
        } else if rect.x() <= self.x() && rect.right() >= self.right() {
            if rect.y() <= self.y() {
                ry = rect.bottom();
            } else if rect.bottom() >= self.bottom() {
                rb = rect.y();
            }
        }
        self.set_rect(rx, ry, rr - rx, rb - ry);
    }

    /// Moves and shrinks the rectangle so that it lies inside `rect`.
    pub fn adjust_to_fit(&mut self, rect: &RectF) {
        let mut new_x = self.x();
        let mut new_y = self.y();
        let mut new_width = self.width();
        let mut new_height = self.height();
        adjust_along_axis(rect.x(), rect.width(), &mut new_x, &mut new_width);
        adjust_along_axis(rect.y(), rect.height(), &mut new_y, &mut new_height);
        self.set_rect(new_x, new_y, new_width, new_height);
    }

    pub fn center_point(&self) -> PointF {
        PointF::new(
            self.x() + self.width() / 2.0,
            self.y() + self.height() / 2.0,
        )
    }

    /// Shrinks to `size` at most, and keeps the centre.
    pub fn clamp_to_centered_size(&mut self, size: &SizeF) {
        let new_width = std_min(self.width(), size.width());
        let new_height = std_min(self.height(), size.height());
        let new_x = self.x() + (self.width() - new_width) / 2.0;
        let new_y = self.y() + (self.height() - new_height) / 2.0;
        self.set_rect(new_x, new_y, new_width, new_height);
    }

    /// Swaps x with y and width with height.
    pub fn transpose(&mut self) {
        self.set_rect(self.y(), self.x(), self.height(), self.width());
    }

    /// Splits into a left half and a right half.
    pub fn split_vertically(&self, left_half: &mut RectF, right_half: &mut RectF) {
        left_half.set_rect(self.x(), self.y(), self.width() / 2.0, self.height());
        right_half.set_rect(
            left_half.right(),
            self.y(),
            self.width() - left_half.width(),
            self.height(),
        );
    }

    /// Splits into a top half and a bottom half.
    pub fn split_horizontally(&self, top_half: &mut RectF, bottom_half: &mut RectF) {
        top_half.set_rect(self.x(), self.y(), self.width(), self.height() / 2.0);
        bottom_half.set_rect(
            self.x(),
            top_half.bottom(),
            self.width(),
            self.height() - top_half.height(),
        );
    }

    /// Whether the two rectangles touch along a full edge.
    pub fn shares_edge_with(&self, rect: &RectF) -> bool {
        (self.y() == rect.y()
            && self.height() == rect.height()
            && (self.x() == rect.right() || self.right() == rect.x()))
            || (self.x() == rect.x()
                && self.width() == rect.width()
                && (self.y() == rect.bottom() || self.bottom() == rect.y()))
    }

    pub fn manhattan_distance_to_point(&self, point: &PointF) -> f32 {
        let x_distance = std_max(0.0, std_max(self.x() - point.x(), point.x() - self.right()));
        let y_distance = std_max(
            0.0,
            std_max(self.y() - point.y(), point.y() - self.bottom()),
        );
        x_distance + y_distance
    }

    pub fn manhattan_internal_distance(&self, rect: &RectF) -> f32 {
        let mut c = *self;
        c.union(rect);
        let epsilon = f32::EPSILON;
        let x = std_max(0.0, c.width() - self.width() - rect.width() + epsilon);
        let y = std_max(0.0, c.height() - self.height() - rect.height() + epsilon);
        x + y
    }

    /// The point of this rectangle nearest to `point`.
    pub fn closest_point(&self, point: &PointF) -> PointF {
        PointF::new(
            std_min(std_max(point.x(), self.x()), self.right()),
            std_min(std_max(point.y(), self.y()), self.bottom()),
        )
    }

    /// Scales the origin and the size by `scale`.
    pub fn scale(&mut self, scale: f32) {
        self.scale_xy(scale, scale);
    }

    /// Scales the origin and the size by `x_scale` and `y_scale`.
    pub fn scale_xy(&mut self, x_scale: f32, y_scale: f32) {
        self.set_origin(scale_point(self.origin, x_scale, y_scale));
        self.set_size(scale_size(self.size, x_scale, y_scale));
    }

    /// Divides the origin and the size by `inv_scale`.
    pub fn inv_scale(&mut self, inv_scale: f32) {
        self.inv_scale_xy(inv_scale, inv_scale);
    }

    /// Divides the origin and the size by `x_scale` and `y_scale`.
    pub fn inv_scale_xy(&mut self, x_scale: f32, y_scale: f32) {
        self.origin.inv_scale_xy(x_scale, y_scale);
        self.size.inv_scale_xy(x_scale, y_scale);
    }

    /// Whether the rectangle can be an integer `Rect` without overflow.
    pub fn is_expressible_as_rect(&self) -> bool {
        is_value_in_range_for_int(self.x())
            && is_value_in_range_for_int(self.y())
            && is_value_in_range_for_int(self.width())
            && is_value_in_range_for_int(self.height())
            && is_value_in_range_for_int(self.right())
            && is_value_in_range_for_int(self.bottom())
    }

    /// Whether the four edges are finite numbers.
    pub fn is_finite(&self) -> bool {
        self.x().is_finite()
            && self.y().is_finite()
            && self.right().is_finite()
            && self.bottom().is_finite()
    }

    /// Whether every edge is within the given tolerance of `rect`.
    pub fn approximately_equal(&self, rect: &RectF, tolerance_x: f32, tolerance_y: f32) -> bool {
        (self.x() - rect.x()).abs() <= tolerance_x
            && (self.y() - rect.y()).abs() <= tolerance_y
            && (self.right() - rect.right()).abs() <= tolerance_x
            && (self.bottom() - rect.bottom()).abs() <= tolerance_y
    }
}

impl From<Rect> for RectF {
    fn from(r: Rect) -> Self {
        RectF::from_xywh(
            r.x() as f32,
            r.y() as f32,
            r.width() as f32,
            r.height() as f32,
        )
    }
}

impl From<SizeF> for RectF {
    fn from(size: SizeF) -> Self {
        RectF::from_size(size)
    }
}

impl From<Size> for RectF {
    fn from(size: Size) -> Self {
        RectF::from_int_size(size)
    }
}

/// `RectF::ToString`: the origin as `x,y`, then the size as `wxh`, with `%g`.
impl fmt::Display for RectF {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{},{} {}x{}",
            crate::printf::format_g(self.x() as f64),
            crate::printf::format_g(self.y() as f64),
            crate::printf::format_g(self.width() as f64),
            crate::printf::format_g(self.height() as f64),
        )
    }
}

impl PartialOrd for RectF {
    /// `RectF::operator<`. The origins are compared first. When they are equal,
    /// the width is compared, then the height.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if self.origin != other.origin {
            return self.origin.partial_cmp(&other.origin);
        }
        if self.width() == other.width() {
            return self.height().partial_cmp(&other.height());
        }
        self.width().partial_cmp(&other.width())
    }
}

impl AddAssign<Vector2dF> for RectF {
    fn add_assign(&mut self, offset: Vector2dF) {
        self.offset_by_vector(offset);
    }
}

impl SubAssign<Vector2dF> for RectF {
    fn sub_assign(&mut self, offset: Vector2dF) {
        self.origin -= offset;
    }
}

impl Add<Vector2dF> for RectF {
    type Output = RectF;

    fn add(self, rhs: Vector2dF) -> RectF {
        RectF::from_origin_size(
            PointF::new(self.x() + rhs.x(), self.y() + rhs.y()),
            self.size,
        )
    }
}

impl Sub<Vector2dF> for RectF {
    type Output = RectF;

    fn sub(self, rhs: Vector2dF) -> RectF {
        RectF::from_origin_size(
            PointF::new(self.x() - rhs.x(), self.y() - rhs.y()),
            self.size,
        )
    }
}

impl Add<RectF> for Vector2dF {
    type Output = RectF;

    fn add(self, rhs: RectF) -> RectF {
        rhs + self
    }
}

/// The intersection of `a` and `b`.
pub fn intersect_rects(a: &RectF, b: &RectF) -> RectF {
    let mut result = *a;
    result.intersect(b);
    result
}

/// The smallest rectangle that contains `a` and `b`, ignoring empty ones.
pub fn union_rects(a: &RectF, b: &RectF) -> RectF {
    let mut result = *a;
    result.union(b);
    result
}

/// The smallest rectangle that contains all of `rects`, ignoring empty ones.
pub fn union_rects_slice(rects: &[RectF]) -> RectF {
    let mut result = RectF::default();
    for rect in rects {
        result.union(rect);
    }
    result
}

/// The smallest rectangle that contains `a` and `b`, including empty ones.
pub fn union_rects_even_if_empty(a: &RectF, b: &RectF) -> RectF {
    let mut result = *a;
    result.union_even_if_empty(b);
    result
}

/// `a` with `b` removed. See [`RectF::subtract`].
pub fn subtract_rects(a: &RectF, b: &RectF) -> RectF {
    let mut result = *a;
    result.subtract(b);
    result
}

/// `r` scaled by `x_scale` and `y_scale`.
pub fn scale_rect(r: &RectF, x_scale: f32, y_scale: f32) -> RectF {
    RectF::from_xywh(
        r.x() * x_scale,
        r.y() * y_scale,
        r.width() * x_scale,
        r.height() * y_scale,
    )
}

/// `r` scaled by `scale` on both axes.
pub fn scale_rect_uniform(r: &RectF, scale: f32) -> RectF {
    scale_rect(r, scale, scale)
}

/// `r` scaled by the width and height of `size`.
pub fn scale_rect_to_size(r: &RectF, size: &SizeF) -> RectF {
    scale_rect(r, size.width(), size.height())
}

/// `r` scaled by the width and height of the integer `size`.
pub fn scale_rect_to_int_size(r: &RectF, size: &Size) -> RectF {
    scale_rect_to_size(r, &SizeF::new(size.width() as f32, size.height() as f32))
}

/// `r` with x and y swapped, and width and height swapped.
pub fn transpose_rect(r: &RectF) -> RectF {
    RectF::from_xywh(r.y(), r.x(), r.height(), r.width())
}

/// The rectangle with opposite corners `p1` and `p2`. The width and height are
/// raised by one ulp when the sum does not reproduce the far edge.
pub fn bounding_rect(p1: &PointF, p2: &PointF) -> RectF {
    let left = std_min(p1.x(), p2.x());
    let top = std_min(p1.y(), p2.y());
    let right = std_max(p1.x(), p2.x());
    let bottom = std_max(p1.y(), p2.y());
    let mut width = right - left;
    let mut height = bottom - top;
    if left + width != right {
        width = next_after_toward_infinity(width);
        if width.is_infinite() {
            width = f32::MAX;
        }
    }
    if top + height != bottom {
        height = next_after_toward_infinity(height);
        if height.is_infinite() {
            height = f32::MAX;
        }
    }
    RectF::from_xywh(left, top, width, height)
}

/// The larger of `a` and `b` and the two rectangles made from their overlap
/// stretched in one direction. The largest by area wins; ties keep the
/// earlier candidate.
pub fn maximum_covered_rect(a: &RectF, b: &RectF) -> RectF {
    let mut maximum = *a;
    let mut maximum_area = a.size().get_area();
    if b.size().get_area() > maximum_area {
        maximum = *b;
        maximum_area = b.size().get_area();
    }

    let mut intersection = *a;
    intersection.inclusive_intersect(b);
    if !intersection.size().is_zero() {
        let mut vert_expanded_intersection = intersection;
        vert_expanded_intersection.set_y(std_min(a.y(), b.y()));
        vert_expanded_intersection
            .set_height(std_max(a.bottom(), b.bottom()) - vert_expanded_intersection.y());
        if vert_expanded_intersection.size().get_area() > maximum_area {
            maximum = vert_expanded_intersection;
            maximum_area = vert_expanded_intersection.size().get_area();
        }

        let mut horiz_expanded_intersection = intersection;
        horiz_expanded_intersection.set_x(std_min(a.x(), b.x()));
        horiz_expanded_intersection
            .set_width(std_max(a.right(), b.right()) - horiz_expanded_intersection.x());
        if horiz_expanded_intersection.size().get_area() > maximum_area {
            maximum = horiz_expanded_intersection;
        }
    }
    maximum
}

/// Maps `r` from the coordinates of `src_rect` to those of `dest_rect`. An
/// empty `src_rect` gives an empty rectangle.
pub fn map_rect(r: &RectF, src_rect: &RectF, dest_rect: &RectF) -> RectF {
    if src_rect.is_empty() {
        return RectF::default();
    }
    let width_scale = dest_rect.width() / src_rect.width();
    let height_scale = dest_rect.height() / src_rect.height();
    RectF::from_xywh(
        dest_rect.x() + (r.x() - src_rect.x()) * width_scale,
        dest_rect.y() + (r.y() - src_rect.y()) * height_scale,
        r.width() * width_scale,
        r.height() * height_scale,
    )
}
