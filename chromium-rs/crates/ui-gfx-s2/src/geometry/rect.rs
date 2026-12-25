// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Integer rectangles, `ui/gfx/geometry/rect.h` and `rect.cc`.

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, AddAssign, Sub, SubAssign};

use ui_gfx_s1::geometry::{Insets, Outsets, Point, Size, Vector2d};

use crate::geometry::rect_conversions::to_enclosing_rect_ignoring_error;
use crate::geometry::rect_f::RectF;

/// An integer rectangle: an origin and a size. The right and bottom edges
/// are `x + width` and `y + height`, and the size is clamped so that they do
/// not overflow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    origin: Point,
    size: Size,
}

/// Adds `width_or_height` to `x_or_y`, saturating, and gives back the size
/// that remains after the origin is subtracted again.
fn clamp_width_or_height(x_or_y: i32, width_or_height: i32) -> i32 {
    x_or_y.saturating_add(width_or_height).wrapping_sub(x_or_y)
}

/// Moves `origin` and `size` so that they fit inside `dst_origin` and
/// `dst_size`. This is `AdjustAlongAxis` in `rect.cc`.
fn adjust_along_axis(dst_origin: i32, dst_size: i32, origin: &mut i32, size: &mut i32) {
    *size = dst_size.min(*size);
    if *origin < dst_origin {
        *origin = dst_origin;
    } else {
        *origin = dst_origin
            .saturating_add(dst_size)
            .min(origin.saturating_add(*size))
            - *size;
    }
}

/// Gives the origin and span of the range from `min` to `max` when the range
/// is too big for an `int`. This is `SaturatedClampRange` in `rect.cc`.
fn saturated_clamp_range(min: i32, max: i32, origin: &mut i32, span: &mut i32) {
    if max < min {
        *span = 0;
        *origin = min;
        return;
    }
    let effective_span = max.saturating_sub(min);
    let span_loss = max.saturating_sub(min.saturating_add(effective_span));
    if span_loss == 0 {
        *span = effective_span;
        *origin = min;
        return;
    }
    let max_dimension = i32::MAX / 2;
    if max.unsigned_abs() < max_dimension as u32 {
        *span = effective_span;
        *origin = max - effective_span;
    } else if min.unsigned_abs() < max_dimension as u32 {
        *span = effective_span;
        *origin = min;
    } else {
        *span = effective_span;
        *origin = min + span_loss / 2;
    }
}

impl Rect {
    /// A rectangle at the origin with the given width and height.
    pub fn new(width: i32, height: i32) -> Self {
        Rect {
            origin: Point::new(0, 0),
            size: Size::new(width, height),
        }
    }

    /// A rectangle at `(x, y)` with the given width and height. The width and
    /// height are clamped so that the right and bottom edges do not overflow.
    pub fn from_xywh(x: i32, y: i32, width: i32, height: i32) -> Self {
        Rect {
            origin: Point::new(x, y),
            size: Size::new(
                clamp_width_or_height(x, width),
                clamp_width_or_height(y, height),
            ),
        }
    }

    /// A rectangle at the origin with the given size.
    pub fn from_size(size: Size) -> Self {
        Rect {
            origin: Point::new(0, 0),
            size,
        }
    }

    /// A rectangle at `origin` with the given size, clamped as in
    /// [`Rect::from_xywh`].
    pub fn from_origin_size(origin: Point, size: Size) -> Self {
        Rect {
            origin,
            size: Size::new(
                clamp_width_or_height(origin.x(), size.width()),
                clamp_width_or_height(origin.y(), size.height()),
            ),
        }
    }

    pub fn x(&self) -> i32 {
        self.origin.x()
    }

    pub fn set_x(&mut self, x: i32) {
        self.origin.set_x(x);
        self.size.set_width(clamp_width_or_height(x, self.width()));
    }

    pub fn y(&self) -> i32 {
        self.origin.y()
    }

    pub fn set_y(&mut self, y: i32) {
        self.origin.set_y(y);
        self.size
            .set_height(clamp_width_or_height(y, self.height()));
    }

    pub fn width(&self) -> i32 {
        self.size.width()
    }

    pub fn set_width(&mut self, width: i32) {
        self.size.set_width(clamp_width_or_height(self.x(), width));
    }

    pub fn height(&self) -> i32 {
        self.size.height()
    }

    pub fn set_height(&mut self, height: i32) {
        self.size
            .set_height(clamp_width_or_height(self.y(), height));
    }

    pub fn origin(&self) -> &Point {
        &self.origin
    }

    pub fn set_origin(&mut self, origin: Point) {
        self.origin = origin;
        let (width, height) = (self.width(), self.height());
        self.set_width(width);
        self.set_height(height);
    }

    pub fn size(&self) -> &Size {
        &self.size
    }

    pub fn set_size(&mut self, size: Size) {
        self.set_width(size.width());
        self.set_height(size.height());
    }

    pub fn right(&self) -> i32 {
        self.x().saturating_add(self.width())
    }

    pub fn bottom(&self) -> i32 {
        self.y().saturating_add(self.height())
    }

    pub fn top_right(&self) -> Point {
        Point::new(self.right(), self.y())
    }

    pub fn bottom_left(&self) -> Point {
        Point::new(self.x(), self.bottom())
    }

    pub fn bottom_right(&self) -> Point {
        Point::new(self.right(), self.bottom())
    }

    pub fn left_center(&self) -> Point {
        Point::new(self.x(), self.y() + self.height() / 2)
    }

    pub fn top_center(&self) -> Point {
        Point::new(self.x() + self.width() / 2, self.y())
    }

    pub fn right_center(&self) -> Point {
        Point::new(self.right(), self.y() + self.height() / 2)
    }

    pub fn bottom_center(&self) -> Point {
        Point::new(self.x() + self.width() / 2, self.bottom())
    }

    pub fn offset_from_origin(&self) -> Vector2d {
        Vector2d::new(self.x(), self.y())
    }

    pub fn set_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.origin.set_point(x, y);
        self.set_width(width);
        self.set_height(height);
    }

    pub fn set_by_bounds(&mut self, left: i32, top: i32, right: i32, bottom: i32) {
        self.set_horizontal_bounds(left, right);
        self.set_vertical_bounds(top, bottom);
    }

    pub fn set_horizontal_bounds(&mut self, left: i32, right: i32) {
        self.set_x(left);
        self.set_width(right.saturating_sub(left));
        if self.right() != right {
            self.adjust_for_saturated_right(right);
        }
    }

    pub fn set_vertical_bounds(&mut self, top: i32, bottom: i32) {
        self.set_y(top);
        self.set_height(bottom.saturating_sub(top));
        if self.bottom() != bottom {
            self.adjust_for_saturated_bottom(bottom);
        }
    }

    /// Shrinks the rectangle by `inset` on every side.
    pub fn inset_uniform(&mut self, inset: i32) {
        self.inset(Insets::new(inset));
    }

    /// Shrinks the rectangle by `insets`.
    pub fn inset(&mut self, insets: Insets) {
        self.origin += Vector2d::new(insets.left(), insets.top());
        self.set_width(self.width().saturating_sub(insets.width()));
        self.set_height(self.height().saturating_sub(insets.height()));
    }

    /// Grows the rectangle by `outset` on every side.
    pub fn outset_uniform(&mut self, outset: i32) {
        self.inset_uniform(outset.wrapping_neg());
    }

    /// Grows the rectangle by `outsets`.
    pub fn outset(&mut self, outsets: Outsets) {
        self.inset(outsets.to_insets());
    }

    /// Moves the rectangle by `(horizontal, vertical)`.
    pub fn offset(&mut self, horizontal: i32, vertical: i32) {
        self.offset_by_vector(Vector2d::new(horizontal, vertical));
    }

    /// Moves the rectangle by `distance`.
    pub fn offset_by_vector(&mut self, distance: Vector2d) {
        self.origin += distance;
        let (width, height) = (self.width(), self.height());
        self.set_width(width);
        self.set_height(height);
    }

    /// The insets from this rectangle's edges to the edges of `inner`.
    pub fn insets_from(&self, inner: &Rect) -> Insets {
        Insets::tlbr(
            inner.y().wrapping_sub(self.y()),
            inner.x().wrapping_sub(self.x()),
            self.bottom().wrapping_sub(inner.bottom()),
            self.right().wrapping_sub(inner.right()),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.size.is_empty()
    }

    /// Whether the point `(point_x, point_y)` is inside the rectangle. The
    /// right and bottom edges are not inside.
    pub fn contains_xy(&self, point_x: i32, point_y: i32) -> bool {
        point_x >= self.x()
            && point_x < self.right()
            && point_y >= self.y()
            && point_y < self.bottom()
    }

    pub fn contains(&self, point: &Point) -> bool {
        self.contains_xy(point.x(), point.y())
    }

    /// Whether `rect` is entirely inside this rectangle.
    pub fn contains_rect(&self, rect: &Rect) -> bool {
        rect.x() >= self.x()
            && rect.right() <= self.right()
            && rect.y() >= self.y()
            && rect.bottom() <= self.bottom()
    }

    pub fn intersects(&self, rect: &Rect) -> bool {
        !(self.is_empty()
            || rect.is_empty()
            || rect.x() >= self.right()
            || rect.right() <= self.x()
            || rect.y() >= self.bottom()
            || rect.bottom() <= self.y())
    }

    pub fn intersect(&mut self, rect: &Rect) {
        if self.is_empty() || rect.is_empty() {
            // Throws away empty position.
            self.set_rect(0, 0, 0, 0);
            return;
        }
        let left = self.x().max(rect.x());
        let top = self.y().max(rect.y());
        let new_right = self.right().min(rect.right());
        let new_bottom = self.bottom().min(rect.bottom());
        if left >= new_right || top >= new_bottom {
            // Throws away empty position.
            self.set_rect(0, 0, 0, 0);
            return;
        }
        self.set_by_bounds(left, top, new_right, new_bottom);
    }

    /// Intersects with `rect`, keeping the edges. Returns false and makes the
    /// rectangle empty when the two do not overlap or touch.
    pub fn inclusive_intersect(&mut self, rect: &Rect) -> bool {
        let left = self.x().max(rect.x());
        let top = self.y().max(rect.y());
        let new_right = self.right().min(rect.right());
        let new_bottom = self.bottom().min(rect.bottom());
        if left > new_right || top > new_bottom {
            self.set_rect(0, 0, 0, 0);
            return false;
        }
        self.set_by_bounds(left, top, new_right, new_bottom);
        true
    }

    /// Grows the rectangle to contain `rect`. An empty rectangle is replaced
    /// by `rect`, and an empty `rect` is ignored.
    pub fn union(&mut self, rect: &Rect) {
        if self.is_empty() {
            *self = *rect;
            return;
        }
        if rect.is_empty() {
            return;
        }
        self.union_even_if_empty(rect);
    }

    /// Grows the rectangle to contain `rect`, even when either is empty.
    pub fn union_even_if_empty(&mut self, rect: &Rect) {
        self.set_by_bounds(
            self.x().min(rect.x()),
            self.y().min(rect.y()),
            self.right().max(rect.right()),
            self.bottom().max(rect.bottom()),
        );
    }

    /// Removes `rect` from this rectangle. The result is a rectangle only when
    /// `rect` cuts off one side; otherwise this rectangle is kept.
    pub fn subtract(&mut self, rect: &Rect) {
        if !self.intersects(rect) {
            return;
        }
        if rect.contains_rect(self) {
            self.set_rect(0, 0, 0, 0);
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
        self.set_by_bounds(rx, ry, rr, rb);
    }

    /// Moves and shrinks the rectangle so that it lies inside `rect`.
    pub fn adjust_to_fit(&mut self, rect: &Rect) {
        let mut new_x = self.x();
        let mut new_y = self.y();
        let mut new_width = self.width();
        let mut new_height = self.height();
        adjust_along_axis(rect.x(), rect.width(), &mut new_x, &mut new_width);
        adjust_along_axis(rect.y(), rect.height(), &mut new_y, &mut new_height);
        self.set_rect(new_x, new_y, new_width, new_height);
    }

    /// The centre of the rectangle, rounded down.
    pub fn center_point(&self) -> Point {
        Point::new(self.x() + self.width() / 2, self.y() + self.height() / 2)
    }

    /// Resizes to `size` and keeps the centre.
    pub fn to_centered_size(&mut self, size: Size) {
        let new_x = self.x() + (self.width() - size.width()) / 2;
        let new_y = self.y() + (self.height() - size.height()) / 2;
        self.set_rect(new_x, new_y, size.width(), size.height());
    }

    /// Shrinks to `size` at most, and keeps the centre.
    pub fn clamp_to_centered_size(&mut self, to_size: Size) {
        let mut new_size = self.size;
        new_size.set_to_min(&to_size);
        self.to_centered_size(new_size);
    }

    /// Swaps x with y and width with height.
    pub fn transpose(&mut self) {
        self.set_rect(self.y(), self.x(), self.height(), self.width());
    }

    /// Splits into a left half and a right half. The left half gets the
    /// rounded-down width.
    pub fn split_vertically(&self, left_half: &mut Rect, right_half: &mut Rect) {
        left_half.set_rect(self.x(), self.y(), self.width() / 2, self.height());
        right_half.set_rect(
            left_half.right(),
            self.y(),
            self.width() - left_half.width(),
            self.height(),
        );
    }

    /// Splits into a top half and a bottom half. The top half gets the
    /// rounded-down height.
    pub fn split_horizontally(&self, top_half: &mut Rect, bottom_half: &mut Rect) {
        top_half.set_rect(self.x(), self.y(), self.width(), self.height() / 2);
        bottom_half.set_rect(
            self.x(),
            top_half.bottom(),
            self.width(),
            self.height() - top_half.height(),
        );
    }

    /// Whether the two rectangles touch along a full edge.
    pub fn shares_edge_with(&self, rect: &Rect) -> bool {
        (self.y() == rect.y()
            && self.height() == rect.height()
            && (self.x() == rect.right() || self.right() == rect.x()))
            || (self.x() == rect.x()
                && self.width() == rect.width()
                && (self.y() == rect.bottom() || self.bottom() == rect.y()))
    }

    pub fn manhattan_distance_to_point(&self, point: &Point) -> i32 {
        let x_distance = 0.max(
            self.x()
                .wrapping_sub(point.x())
                .max(point.x().wrapping_sub(self.right())),
        );
        let y_distance = 0.max(
            self.y()
                .wrapping_sub(point.y())
                .max(point.y().wrapping_sub(self.bottom())),
        );
        x_distance.wrapping_add(y_distance)
    }

    pub fn manhattan_internal_distance(&self, rect: &Rect) -> i32 {
        let mut c = *self;
        c.union(rect);
        let x = 0.max(
            c.width()
                .wrapping_sub(self.width())
                .wrapping_sub(rect.width())
                .wrapping_add(1),
        );
        let y = 0.max(
            c.height()
                .wrapping_sub(self.height())
                .wrapping_sub(rect.height())
                .wrapping_add(1),
        );
        x.wrapping_add(y)
    }

    /// Whether every edge is within `tolerance` of the edge of `rect`.
    pub fn approximately_equal(&self, rect: &Rect, tolerance: i32) -> bool {
        self.x().wrapping_sub(rect.x()).wrapping_abs() <= tolerance
            && self.y().wrapping_sub(rect.y()).wrapping_abs() <= tolerance
            && self.right().wrapping_sub(rect.right()).wrapping_abs() <= tolerance
            && self.bottom().wrapping_sub(rect.bottom()).wrapping_abs() <= tolerance
    }

    fn adjust_for_saturated_right(&mut self, right: i32) {
        let mut new_x = 0;
        let mut width = 0;
        saturated_clamp_range(self.x(), right, &mut new_x, &mut width);
        self.set_x(new_x);
        self.size.set_width(width);
    }

    fn adjust_for_saturated_bottom(&mut self, bottom: i32) {
        let mut new_y = 0;
        let mut height = 0;
        saturated_clamp_range(self.y(), bottom, &mut new_y, &mut height);
        self.set_y(new_y);
        self.size.set_height(height);
    }
}

/// `Rect::ToString` in `rect.cc`: the origin as `x,y`, then the size as `wxh`.
impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{},{} {}x{}",
            self.x(),
            self.y(),
            self.width(),
            self.height()
        )
    }
}

impl PartialOrd for Rect {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `Rect::operator<`: the origins are compared first, then the width, then the
/// height.
impl Ord for Rect {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.origin == other.origin {
            if self.width() == other.width() {
                self.height().cmp(&other.height())
            } else {
                self.width().cmp(&other.width())
            }
        } else {
            self.origin.cmp(&other.origin)
        }
    }
}

impl AddAssign<Vector2d> for Rect {
    fn add_assign(&mut self, offset: Vector2d) {
        self.offset_by_vector(offset);
    }
}

impl SubAssign<Vector2d> for Rect {
    fn sub_assign(&mut self, offset: Vector2d) {
        self.offset_by_vector(-offset);
    }
}

impl Add<Vector2d> for Rect {
    type Output = Rect;

    fn add(self, rhs: Vector2d) -> Rect {
        let mut result = self;
        result += rhs;
        result
    }
}

impl Sub<Vector2d> for Rect {
    type Output = Rect;

    fn sub(self, rhs: Vector2d) -> Rect {
        let mut result = self;
        result -= rhs;
        result
    }
}

impl Add<Rect> for Vector2d {
    type Output = Rect;

    fn add(self, rhs: Rect) -> Rect {
        rhs + self
    }
}

/// The intersection of `a` and `b`.
pub fn intersect_rects(a: &Rect, b: &Rect) -> Rect {
    let mut result = *a;
    result.intersect(b);
    result
}

/// The smallest rectangle that contains `a` and `b`, ignoring empty ones.
pub fn union_rects(a: &Rect, b: &Rect) -> Rect {
    let mut result = *a;
    result.union(b);
    result
}

/// The smallest rectangle that contains all of `rects`, ignoring empty ones.
pub fn union_rects_slice(rects: &[Rect]) -> Rect {
    let mut result = Rect::default();
    for rect in rects {
        result.union(rect);
    }
    result
}

/// The smallest rectangle that contains `a` and `b`, including empty ones.
pub fn union_rects_even_if_empty(a: &Rect, b: &Rect) -> Rect {
    let mut result = *a;
    result.union_even_if_empty(b);
    result
}

/// `a` with `b` removed. See [`Rect::subtract`].
pub fn subtract_rects(a: &Rect, b: &Rect) -> Rect {
    let mut result = *a;
    result.subtract(b);
    result
}

/// The rectangle with opposite corners `p1` and `p2`.
pub fn bounding_rect(p1: &Point, p2: &Point) -> Rect {
    let mut result = Rect::default();
    result.set_by_bounds(
        p1.x().min(p2.x()),
        p1.y().min(p2.y()),
        p1.x().max(p2.x()),
        p1.y().max(p2.y()),
    );
    result
}

/// Scales `rect` by `x_scale` and `y_scale`, and gives the smallest integer
/// rectangle that contains the result.
pub fn scale_to_enclosing_rect(rect: &Rect, x_scale: f32, y_scale: f32) -> Rect {
    if x_scale == 1.0 && y_scale == 1.0 {
        return *rect;
    }
    let x = (rect.x() as f32 * x_scale).floor() as i32;
    let y = (rect.y() as f32 * y_scale).floor() as i32;
    let r = if rect.width() == 0 {
        x
    } else {
        (rect.right() as f32 * x_scale).ceil() as i32
    };
    let b = if rect.height() == 0 {
        y
    } else {
        (rect.bottom() as f32 * y_scale).ceil() as i32
    };
    let mut result = Rect::default();
    result.set_by_bounds(x, y, r, b);
    result
}

/// [`scale_to_enclosing_rect`] with one scale for both axes.
pub fn scale_to_enclosing_rect_uniform(rect: &Rect, scale: f32) -> Rect {
    scale_to_enclosing_rect(rect, scale, scale)
}

/// Scales `rect` and gives the largest integer rectangle inside the result.
pub fn scale_to_enclosed_rect(rect: &Rect, x_scale: f32, y_scale: f32) -> Rect {
    if x_scale == 1.0 && y_scale == 1.0 {
        return *rect;
    }
    let x = (rect.x() as f32 * x_scale).ceil() as i32;
    let y = (rect.y() as f32 * y_scale).ceil() as i32;
    let r = if rect.width() == 0 {
        x
    } else {
        (rect.right() as f32 * x_scale).floor() as i32
    };
    let b = if rect.height() == 0 {
        y
    } else {
        (rect.bottom() as f32 * y_scale).floor() as i32
    };
    let mut result = Rect::default();
    result.set_by_bounds(x, y, r, b);
    result
}

/// [`scale_to_enclosed_rect`] with one scale for both axes.
pub fn scale_to_enclosed_rect_uniform(rect: &Rect, scale: f32) -> Rect {
    scale_to_enclosed_rect(rect, scale, scale)
}

/// Scales `rect` and rounds each edge to the nearest integer.
pub fn scale_to_rounded_rect(rect: &Rect, x_scale: f32, y_scale: f32) -> Rect {
    if x_scale == 1.0 && y_scale == 1.0 {
        return *rect;
    }
    let x = (rect.x() as f32 * x_scale).round() as i32;
    let y = (rect.y() as f32 * y_scale).round() as i32;
    let r = if rect.width() == 0 {
        x
    } else {
        (rect.right() as f32 * x_scale).round() as i32
    };
    let b = if rect.height() == 0 {
        y
    } else {
        (rect.bottom() as f32 * y_scale).round() as i32
    };
    let mut result = Rect::default();
    result.set_by_bounds(x, y, r, b);
    result
}

/// [`scale_to_rounded_rect`] with one scale for both axes.
pub fn scale_to_rounded_rect_uniform(rect: &Rect, scale: f32) -> Rect {
    scale_to_rounded_rect(rect, scale, scale)
}

/// Scales `rect` by `scale`, then gives the enclosing rectangle, ignoring an
/// error of up to `epsilon` in each edge.
pub fn scale_to_enclosing_rect_ignoring_error(rect: &Rect, scale: f32, epsilon: f32) -> Rect {
    let mut rect_f = RectF::from(*rect);
    rect_f.scale(scale);
    to_enclosing_rect_ignoring_error(&rect_f, epsilon)
}

/// The larger of `a` and `b` and the two rectangles made from their overlap
/// stretched in one direction. The largest by area wins; ties keep the
/// earlier candidate.
pub fn maximum_covered_rect(a: &Rect, b: &Rect) -> Rect {
    let mut maximum = *a;
    let mut maximum_area = a.size().area64();
    if b.size().area64() > maximum_area {
        maximum = *b;
        maximum_area = b.size().area64();
    }

    let mut intersection = *a;
    intersection.inclusive_intersect(b);
    if !intersection.size().is_zero() {
        let mut vert_expanded_intersection = intersection;
        vert_expanded_intersection
            .set_vertical_bounds(a.y().min(b.y()), a.bottom().max(b.bottom()));
        if vert_expanded_intersection.size().area64() > maximum_area {
            maximum = vert_expanded_intersection;
            maximum_area = vert_expanded_intersection.size().area64();
        }

        let mut horiz_expanded_intersection = intersection;
        horiz_expanded_intersection
            .set_horizontal_bounds(a.x().min(b.x()), a.right().max(b.right()));
        if horiz_expanded_intersection.size().area64() > maximum_area {
            maximum = horiz_expanded_intersection;
        }
    }
    maximum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty_at_origin() {
        let r = Rect::default();
        assert_eq!(r.x(), 0);
        assert_eq!(r.width(), 0);
        assert!(r.is_empty());
    }

    #[test]
    fn saturated_bounds_keep_the_edges_in_range() {
        let r = Rect::from_xywh(i32::MAX - 1, 0, 10, 10);
        assert_eq!(r.right(), i32::MAX);
        assert_eq!(r.width(), 1);
    }

    #[test]
    fn scaled_enclosing_rect_covers_the_scaled_rect() {
        let r = scale_to_enclosing_rect(&Rect::from_xywh(1, 1, 2, 2), 1.5, 1.5);
        assert_eq!(r, Rect::from_xywh(1, 1, 4, 4));
    }
}
