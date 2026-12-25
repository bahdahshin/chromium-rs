// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/quad_f.h` and `quad_f.cc`.
//!
//! Neither file is in a slice, so they are ported here, because `Transform`
//! maps quads.

use std::ops::{Add, Sub};

use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::size_f::SizeF;
use ui_gfx_s1::geometry::vector2d_f::{cross_product, Vector2dF};
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s2::printf::format_g;

use crate::geometry::triangle_f::point_is_in_triangle;

/// `gfx::QuadF`: four points, in clockwise order on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QuadF {
    p1: PointF,
    p2: PointF,
    p3: PointF,
    p4: PointF,
}

/// `std::min` of four floats, as the C++ initializer list gives it.
fn min4(a: f32, b: f32, c: f32, d: f32) -> f32 {
    let mut m = a;
    for v in [b, c, d] {
        if v < m {
            m = v;
        }
    }
    m
}

/// `std::max` of four floats, as the C++ initializer list gives it.
fn max4(a: f32, b: f32, c: f32, d: f32) -> f32 {
    let mut m = a;
    for v in [b, c, d] {
        if m < v {
            m = v;
        }
    }
    m
}

/// `RightMostCornerToVector`: the corner of `rect` that, if it is to the left
/// of `vector`, means that all of `rect` is to the left.
fn right_most_corner_to_vector(rect: &RectF, vector: &Vector2dF) -> PointF {
    let y = if vector.x() >= 0.0 {
        rect.bottom()
    } else {
        rect.y()
    };
    let x = if vector.y() >= 0.0 {
        rect.x()
    } else {
        rect.right()
    };
    PointF::new(x, y)
}

/// `LineIntersectsCircle`.
fn line_intersects_circle(center: PointF, radius: f32, p0: PointF, p1: PointF) -> bool {
    let x0 = p0.x() - center.x();
    let y0 = p0.y() - center.y();
    let x1 = p1.x() - center.x();
    let y1 = p1.y() - center.y();
    let radius2 = radius * radius;
    if (x0 * x0 + y0 * y0) <= radius2 || (x1 * x1 + y1 * y1) <= radius2 {
        return true;
    }
    if p0 == p1 {
        return false;
    }
    let a = y0 - y1;
    let b = x1 - x0;
    let c = x0 * y1 - x1 * y0;
    let distance2 = c * c / (a * a + b * b);
    // If the distance from the centre to the line is more than the radius, the
    // line does not cross the circle.
    if distance2 > radius2 {
        return false;
    }
    // Is the nearest point on the line between p0 and p1?
    let x = -a * c / (a * a + b * b);
    let y = -b * c / (a * a + b * b);
    ((x0 <= x && x <= x1) || (x0 >= x && x >= x1)) && ((y0 <= y && y <= y1) || (y1 <= y && y <= y0))
}

/// `WithinEpsilon`.
fn within_epsilon(a: f32, b: f32) -> bool {
    (a - b).abs() < f32::EPSILON
}

/// `ToString` of `PointF`: `%g,%g`.
fn point_to_string(p: &PointF) -> String {
    format!(
        "{},{}",
        format_g(f64::from(p.x())),
        format_g(f64::from(p.y()))
    )
}

impl QuadF {
    /// `QuadF(p1, p2, p3, p4)`.
    pub fn new(p1: PointF, p2: PointF, p3: PointF, p4: PointF) -> Self {
        Self { p1, p2, p3, p4 }
    }

    /// `explicit QuadF(const RectF&)`: the corners of `rect`, clockwise from
    /// the upper left.
    pub fn from_rect(rect: &RectF) -> Self {
        Self::new(
            PointF::new(rect.x(), rect.y()),
            PointF::new(rect.right(), rect.y()),
            PointF::new(rect.right(), rect.bottom()),
            PointF::new(rect.x(), rect.bottom()),
        )
    }

    /// `operator=(const RectF&)`: sets the corners to those of `rect`.
    pub fn set_rect(&mut self, rect: &RectF) {
        *self = Self::from_rect(rect);
    }

    pub fn set_p1(&mut self, p: PointF) {
        self.p1 = p;
    }

    pub fn set_p2(&mut self, p: PointF) {
        self.p2 = p;
    }

    pub fn set_p3(&mut self, p: PointF) {
        self.p3 = p;
    }

    pub fn set_p4(&mut self, p: PointF) {
        self.p4 = p;
    }

    pub fn p1(&self) -> PointF {
        self.p1
    }

    pub fn p2(&self) -> PointF {
        self.p2
    }

    pub fn p3(&self) -> PointF {
        self.p3
    }

    pub fn p4(&self) -> PointF {
        self.p4
    }

    /// `IsRectilinear()`: every side is horizontal or vertical.
    pub fn is_rectilinear(&self) -> bool {
        (within_epsilon(self.p1.x(), self.p2.x())
            && within_epsilon(self.p2.y(), self.p3.y())
            && within_epsilon(self.p3.x(), self.p4.x())
            && within_epsilon(self.p4.y(), self.p1.y()))
            || (within_epsilon(self.p1.y(), self.p2.y())
                && within_epsilon(self.p2.x(), self.p3.x())
                && within_epsilon(self.p3.y(), self.p4.y())
                && within_epsilon(self.p4.x(), self.p1.x()))
    }

    /// `IsCounterClockwise()`. The signed area is computed with the
    /// screen's y axis pointing down, so a clockwise quad has positive area.
    pub fn is_counter_clockwise(&self) -> bool {
        let p24 = self.p2.y() - self.p4.y();
        let p31 = self.p3.y() - self.p1.y();
        // Up-cast to double so that this cannot overflow.
        let element1 = f64::from(self.p1.x()) * f64::from(p24);
        let element2 = f64::from(self.p2.x()) * f64::from(p31);
        let element3 = f64::from(self.p3.x()) * f64::from(p24);
        let element4 = f64::from(self.p4.x()) * f64::from(p31);
        element1 + element2 < element3 + element4
    }

    /// `Contains(point)`.
    pub fn contains(&self, point: PointF) -> bool {
        point_is_in_triangle(point, self.p1, self.p2, self.p3)
            || point_is_in_triangle(point, self.p1, self.p3, self.p4)
    }

    /// `ContainsQuad(quad)`.
    pub fn contains_quad(&self, other: &QuadF) -> bool {
        self.contains(other.p1)
            && self.contains(other.p2)
            && self.contains(other.p3)
            && self.contains(other.p4)
    }

    /// `Extents()`: the minimum and maximum corners of the bounding box.
    pub fn extents(&self) -> (PointF, PointF) {
        let rl = min4(self.p1.x(), self.p2.x(), self.p3.x(), self.p4.x());
        let rr = max4(self.p1.x(), self.p2.x(), self.p3.x(), self.p4.x());
        let rt = min4(self.p1.y(), self.p2.y(), self.p3.y(), self.p4.y());
        let rb = max4(self.p1.y(), self.p2.y(), self.p3.y(), self.p4.y());
        (PointF::new(rl, rt), PointF::new(rr, rb))
    }

    /// `BoundingBox()`.
    pub fn bounding_box(&self) -> RectF {
        let (min, max) = self.extents();
        RectF::from_xywh(min.x(), min.y(), max.x() - min.x(), max.y() - min.y())
    }

    /// `Realign(times)`: moves the corners along by `times` places.
    pub fn realign(&mut self, times: usize) {
        for _ in 0..times {
            let temp = self.p1;
            self.p1 = self.p2;
            self.p2 = self.p3;
            self.p3 = self.p4;
            self.p4 = temp;
        }
    }

    /// `operator+=(const Vector2dF&)`.
    pub fn add_vector(&mut self, rhs: Vector2dF) {
        self.p1 += rhs;
        self.p2 += rhs;
        self.p3 += rhs;
        self.p4 += rhs;
    }

    /// `operator-=(const Vector2dF&)`.
    pub fn subtract_vector(&mut self, rhs: Vector2dF) {
        self.p1 -= rhs;
        self.p2 -= rhs;
        self.p3 -= rhs;
        self.p4 -= rhs;
    }

    /// `Scale(scale)`.
    pub fn scale(&mut self, scale: f32) {
        self.scale_xy(scale, scale);
    }

    /// `Scale(x_scale, y_scale)`.
    pub fn scale_xy(&mut self, x_scale: f32, y_scale: f32) {
        self.p1.scale_xy(x_scale, y_scale);
        self.p2.scale_xy(x_scale, y_scale);
        self.p3.scale_xy(x_scale, y_scale);
        self.p4.scale_xy(x_scale, y_scale);
    }

    /// `IntersectsRect(rect)`.
    pub fn intersects_rect(&self, rect: &RectF) -> bool {
        let (min, max) = self.extents();
        if min.y() > rect.bottom() || rect.y() > max.y() {
            return false;
        }
        if min.x() > rect.right() || rect.x() > max.x() {
            return false;
        }
        self.intersects_rect_partial(rect)
    }

    /// `IntersectsRectPartial(rect)`. This only works when the quad is convex.
    pub fn intersects_rect_partial(&self, rect: &RectF) -> bool {
        let (v1, v2, v3, v4) = if self.is_counter_clockwise() {
            (
                self.p4 - self.p1,
                self.p1 - self.p2,
                self.p2 - self.p3,
                self.p3 - self.p4,
            )
        } else {
            (
                self.p2 - self.p1,
                self.p3 - self.p2,
                self.p4 - self.p3,
                self.p1 - self.p4,
            )
        };
        let p = right_most_corner_to_vector(rect, &v1);
        if cross_product(&v1, &(p - self.p1)) < 0.0 {
            return false;
        }
        let p = right_most_corner_to_vector(rect, &v2);
        if cross_product(&v2, &(p - self.p2)) < 0.0 {
            return false;
        }
        let p = right_most_corner_to_vector(rect, &v3);
        if cross_product(&v3, &(p - self.p3)) < 0.0 {
            return false;
        }
        let p = right_most_corner_to_vector(rect, &v4);
        if cross_product(&v4, &(p - self.p4)) < 0.0 {
            return false;
        }
        // Some of the rectangle is not outside one of the sides, so the two
        // overlap.
        true
    }

    /// `IsToTheLeftOfOrTouchingLine`.
    fn is_to_the_left_of_or_touching_line(&self, base: PointF, vector: &Vector2dF) -> bool {
        if cross_product(vector, &(self.p1 - base)) >= 0.0 {
            return false;
        }
        if cross_product(vector, &(self.p2 - base)) >= 0.0 {
            return false;
        }
        if cross_product(vector, &(self.p3 - base)) >= 0.0 {
            return false;
        }
        if cross_product(vector, &(self.p4 - base)) >= 0.0 {
            return false;
        }
        true
    }

    /// `FullyOutsideOneEdge(quad)`: whether `quad` is outside one of the sides
    /// of this quad. This only works when both quads are convex.
    fn fully_outside_one_edge(&self, quad: &QuadF) -> bool {
        let (v1, v2, v3, v4) = if self.is_counter_clockwise() {
            (
                self.p4 - self.p1,
                self.p1 - self.p2,
                self.p2 - self.p3,
                self.p3 - self.p4,
            )
        } else {
            (
                self.p2 - self.p1,
                self.p3 - self.p2,
                self.p4 - self.p3,
                self.p1 - self.p4,
            )
        };
        quad.is_to_the_left_of_or_touching_line(self.p1, &v1)
            || quad.is_to_the_left_of_or_touching_line(self.p2, &v2)
            || quad.is_to_the_left_of_or_touching_line(self.p3, &v3)
            || quad.is_to_the_left_of_or_touching_line(self.p4, &v4)
    }

    /// `IntersectsQuad(quad)`.
    pub fn intersects_quad(&self, quad: &QuadF) -> bool {
        !self.fully_outside_one_edge(quad) && !quad.fully_outside_one_edge(self)
    }

    /// `IntersectsCircle(center, radius)`.
    pub fn intersects_circle(&self, center: PointF, radius: f32) -> bool {
        self.contains(center)
            || line_intersects_circle(center, radius, self.p1, self.p2)
            || line_intersects_circle(center, radius, self.p2, self.p3)
            || line_intersects_circle(center, radius, self.p3, self.p4)
            || line_intersects_circle(center, radius, self.p4, self.p1)
    }

    /// `IntersectsEllipse(center, radii)`.
    pub fn intersects_ellipse(&self, center: PointF, radii: SizeF) -> bool {
        // Map the ellipse to a circle at the origin, whose radius is the
        // product of the two radii, and map the quad the same way.
        let mut transformed_quad = *self;
        transformed_quad.subtract_vector(center.offset_from_origin());
        transformed_quad.scale_xy(radii.height(), radii.width());
        let origin_point = PointF::new(0.0, 0.0);
        transformed_quad.intersects_circle(origin_point, radii.height() * radii.width())
    }

    /// `CenterPoint()`.
    pub fn center_point(&self) -> PointF {
        PointF::new(
            ((f64::from(self.p1.x())
                + f64::from(self.p2.x())
                + f64::from(self.p3.x())
                + f64::from(self.p4.x()))
                / 4.0) as f32,
            ((f64::from(self.p1.y())
                + f64::from(self.p2.y())
                + f64::from(self.p3.y())
                + f64::from(self.p4.y()))
                / 4.0) as f32,
        )
    }

    /// `ToString`: the four points separated by semicolons.
    pub fn to_string_cc(&self) -> String {
        format!(
            "{};{};{};{}",
            point_to_string(&self.p1),
            point_to_string(&self.p2),
            point_to_string(&self.p3),
            point_to_string(&self.p4)
        )
    }
}

impl Add<Vector2dF> for QuadF {
    type Output = Self;

    fn add(self, rhs: Vector2dF) -> Self {
        let mut result = self;
        result.add_vector(rhs);
        result
    }
}

impl Sub<Vector2dF> for QuadF {
    type Output = Self;

    fn sub(self, rhs: Vector2dF) -> Self {
        let mut result = self;
        result.subtract_vector(rhs);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounding_box_of_a_rect_quad() {
        let quad = QuadF::from_rect(&RectF::from_xywh(1.0, 2.0, 3.0, 4.0));
        assert_eq!(quad.bounding_box(), RectF::from_xywh(1.0, 2.0, 3.0, 4.0));
        assert!(quad.is_rectilinear());
        assert!(!quad.is_counter_clockwise());
    }
}
