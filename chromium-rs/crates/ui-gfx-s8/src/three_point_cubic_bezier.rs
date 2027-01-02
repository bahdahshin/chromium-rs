// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/three_point_cubic_bezier.h` and `.cc`: a curve made of two
//! cubic curves that share a midpoint.

use ui_gfx_s6::cubic_bezier::CubicBezier;

/// `gfx::ThreePointCubicBezier`. The curve runs through (0, 0), the midpoint
/// and (1, 1).
#[derive(Clone, Debug)]
pub struct ThreePointCubicBezier {
    first_curve: CubicBezier,
    second_curve: CubicBezier,
    midpointx: f64,
    midpointy: f64,
}

impl ThreePointCubicBezier {
    /// `p1x`, `p1y`, `p2x` and `p2y` are the control points of the first
    /// curve. `p3x`, `p3y`, `p4x` and `p4y` are those of the second curve.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        p1x: f64,
        p1y: f64,
        p2x: f64,
        p2y: f64,
        midpointx: f64,
        midpointy: f64,
        p3x: f64,
        p3y: f64,
        p4x: f64,
        p4y: f64,
    ) -> Self {
        Self {
            first_curve: CubicBezier::new(
                p1x / midpointx,
                p1y / midpointy,
                p2x / midpointx,
                p2y / midpointy,
            ),
            second_curve: CubicBezier::new(
                (p3x - midpointx) / (1.0 - midpointx),
                (p3y - midpointy) / (1.0 - midpointy),
                (p4x - midpointx) / (1.0 - midpointx),
                (p4y - midpointy) / (1.0 - midpointy),
            ),
            midpointx,
            midpointy,
        }
    }

    /// Evaluates y at the given x.
    pub fn solve(&self, x: f64) -> f64 {
        let in_first_curve = x < self.midpointx;
        let scaled_x = (x - if in_first_curve { 0.0 } else { self.midpointx })
            / if in_first_curve {
                self.midpointx
            } else {
                1.0 - self.midpointx
            };
        if in_first_curve {
            self.first_curve.solve(scaled_x) * self.midpointy
        } else {
            self.second_curve.solve(scaled_x) * (1.0 - self.midpointy) + self.midpointy
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        let function =
            ThreePointCubicBezier::new(0.125, 0.0, 0.375, 0.5, 0.5, 0.5, 0.625, 0.5, 0.875, 1.0);
        let epsilon = 0.00015;
        let cases = [
            (0.0, 0.0),
            (0.05, 0.01989),
            (0.1, 0.06402),
            (0.15, 0.12058),
            (0.2, 0.18381),
            (0.25, 0.25),
            (0.3, 0.31619),
            (0.35, 0.37942),
            (0.4, 0.43598),
            (0.45, 0.48011),
            (0.5, 0.5),
            (0.55, 0.51989),
            (0.6, 0.56402),
            (0.65, 0.62058),
            (0.7, 0.68381),
            (0.75, 0.75),
            (0.8, 0.81619),
            (0.85, 0.87942),
            (0.9, 0.93598),
            (0.95, 0.98001),
            (1.0, 1.0),
        ];
        for (x, expected) in cases {
            assert!(
                (function.solve(x) - expected).abs() < epsilon,
                "solve({x}) = {}, expected {expected}",
                function.solve(x)
            );
        }
    }
}
