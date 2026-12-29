// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/triangle_f.h` and `triangle_f.cc`, for `QuadF`.

use ui_gfx_s1::geometry::point_f::PointF;

/// `PointIsInTriangle`: whether `point` is inside, or on the edge of, the
/// triangle `r1`, `r2`, `r3`.
pub fn point_is_in_triangle(point: PointF, r1: PointF, r2: PointF, r3: PointF) -> bool {
    // Barycentric coordinates (u, v, w) of point, from Christer Ericson's
    // Real-Time Collision Detection. The arithmetic is in doubles, as in C++.
    let r31 = r1 - r3;
    let r32 = r2 - r3;
    let r3p = point - r3;
    let r31x = f64::from(r31.x());
    let r31y = f64::from(r31.y());
    let r32x = f64::from(r32.x());
    let r32y = f64::from(r32.y());
    let denom = r32y * r31x - r32x * r31y;
    let u = (r32y * f64::from(r3p.x()) - r32x * f64::from(r3p.y())) / denom;
    let v = (r31x * f64::from(r3p.y()) - r31y * f64::from(r3p.x())) / denom;
    let w = 1.0 - u - v;
    u >= 0.0 && v >= 0.0 && w >= 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_and_outside() {
        let a = PointF::new(0.0, 0.0);
        let b = PointF::new(10.0, 0.0);
        let c = PointF::new(0.0, 10.0);
        assert!(point_is_in_triangle(PointF::new(1.0, 1.0), a, b, c));
        assert!(!point_is_in_triangle(PointF::new(9.0, 9.0), a, b, c));
    }
}
