// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `FractionTriangleCovered` from `skia/ext/geometry.cc`.
//!
//! That file is not in this slice. Only this function is ported here, because
//! `FractionGamutCovered` in `skia/ext/skcolorspace_primaries.cc` needs it. The
//! rest of `geometry.cc` is not ported.

/// `SkPoint`, for the triangle coverage calculation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Point {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

impl Point {
    /// `SkPoint::isFinite`.
    fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    /// `SkPoint::CrossProduct`.
    fn cross(self, other: Point) -> f32 {
        self.x * other.y - self.y * other.x
    }

    fn sub(self, other: Point) -> Point {
        Point {
            x: self.x - other.x,
            y: self.y - other.y,
        }
    }

    fn add(self, other: Point) -> Point {
        Point {
            x: self.x + other.x,
            y: self.y + other.y,
        }
    }

    fn scale(self, s: f32) -> Point {
        Point {
            x: self.x * s,
            y: self.y * s,
        }
    }
}

/// Returns the fraction of triangle `b` that triangle `a` covers, from 0 to 1.
///
/// The triangles are taken by value: the C++ code reorders its own copies, so
/// the caller does not see a difference.
pub(crate) fn fraction_triangle_covered(mut a: [Point; 3], mut b: [Point; 3]) -> f32 {
    if !a.iter().all(|p| p.is_finite()) || !b.iter().all(|p| p.is_finite()) {
        return 0.0;
    }

    // Ensure triangle `a` is oriented counter-clockwise.
    let area_a_signed = a[1].sub(a[0]).cross(a[2].sub(a[0])) * 0.5;
    if area_a_signed < 0.0 {
        a.swap(1, 2);
    } else if area_a_signed == 0.0 {
        return 0.0;
    }

    // Ensure triangle `b` is oriented counter-clockwise.
    let mut area_b_signed = b[1].sub(b[0]).cross(b[2].sub(b[0])) * 0.5;
    if area_b_signed < 0.0 {
        b.swap(1, 2);
        area_b_signed = -area_b_signed;
    } else if area_b_signed == 0.0 {
        return 0.0;
    }
    let area_b = area_b_signed;

    // Set up the subject polygon, initially triangle `b`. Clipping a triangle
    // against 3 half-planes gives at most 6 vertices.
    let mut p: Vec<Point> = b.to_vec();

    // Sutherland-Hodgman clipping: clip the subject polygon against each edge
    // of `a`.
    for a_edge_index in 0..3 {
        if p.len() < 3 {
            return 0.0;
        }
        // `a1`, `a2` and `a_edge` are the `a_edge_index`-th edge of `a`.
        let (Some(&a1), Some(&a2)) = (a.get(a_edge_index), a.get((a_edge_index + 1) % 3)) else {
            return 0.0;
        };
        let a_edge = a2.sub(a1);

        // Intersect this edge of `a` with all edges of `p`, producing `next_p`.
        let n = p.len();
        let mut next_p: Vec<Point> = Vec::with_capacity(n + 2);
        for p_edge_index in 0..n {
            let (Some(&p1), Some(&p2)) = (p.get(p_edge_index), p.get((p_edge_index + 1) % n))
            else {
                return 0.0;
            };
            // A point is inside if it is left of the directed edge.
            let d1 = a_edge.cross(p1.sub(a1));
            let d2 = a_edge.cross(p2.sub(a1));
            let p1_inside = d1 >= 0.0;
            let p2_inside = d2 >= 0.0;

            // The intersection, if `p1` and `p2` are on opposite sides.
            let mut intersection = Point::default();
            if p1_inside != p2_inside {
                let denom = d1 - d2;
                let t = if denom.abs() > 1e-6 { d1 / denom } else { 0.0 };
                intersection = p1.add(p2.sub(p1).scale(t));
            }

            // Insert `p2` and/or `intersection` into `next_p`.
            if p2_inside {
                if !p1_inside {
                    next_p.push(intersection);
                }
                next_p.push(p2);
            } else if p1_inside {
                next_p.push(intersection);
            }
        }
        p = next_p;
    }

    if p.len() < 3 {
        return 0.0;
    }
    let mut intersection_area = 0.0;
    let n = p.len();
    for i in 0..n {
        let (Some(&p_i), Some(&p_next)) = (p.get(i), p.get((i + 1) % n)) else {
            return 0.0;
        };
        intersection_area += p_i.cross(p_next);
    }
    intersection_area = (intersection_area * 0.5).abs();
    (intersection_area / area_b).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    #[test]
    fn identical_triangles_cover_all() {
        let t = [pt(0.0, 0.0), pt(1.0, 0.0), pt(0.0, 1.0)];
        assert!((fraction_triangle_covered(t, t) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn clockwise_triangle_is_reordered() {
        let ccw = [pt(0.0, 0.0), pt(1.0, 0.0), pt(0.0, 1.0)];
        let cw = [pt(0.0, 0.0), pt(0.0, 1.0), pt(1.0, 0.0)];
        assert!((fraction_triangle_covered(cw, ccw) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn larger_triangle_is_covered_by_its_share() {
        // `a` has area 0.5 and lies inside `b`, which has area 2.
        let a = [pt(0.0, 0.0), pt(1.0, 0.0), pt(0.0, 1.0)];
        let b = [pt(0.0, 0.0), pt(2.0, 0.0), pt(0.0, 2.0)];
        assert!((fraction_triangle_covered(a, b) - 0.25).abs() < 1e-5);
    }

    #[test]
    fn disjoint_triangles_cover_nothing() {
        let a = [pt(0.0, 0.0), pt(1.0, 0.0), pt(0.0, 1.0)];
        let b = [pt(5.0, 5.0), pt(6.0, 5.0), pt(5.0, 6.0)];
        assert_eq!(fraction_triangle_covered(a, b), 0.0);
    }

    #[test]
    fn degenerate_or_non_finite_gives_zero() {
        let line = [pt(0.0, 0.0), pt(1.0, 0.0), pt(2.0, 0.0)];
        let t = [pt(0.0, 0.0), pt(1.0, 0.0), pt(0.0, 1.0)];
        assert_eq!(fraction_triangle_covered(line, t), 0.0);
        let nan = [pt(f32::NAN, 0.0), pt(1.0, 0.0), pt(0.0, 1.0)];
        assert_eq!(fraction_triangle_covered(t, nan), 0.0);
    }
}
