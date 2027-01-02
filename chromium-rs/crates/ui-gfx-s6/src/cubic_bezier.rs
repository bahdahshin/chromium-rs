// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/cubic_bezier.h` and `cubic_bezier.cc`: a cubic Bezier curve
//! from (0, 0) to (1, 1) with two control points, as used by CSS timing
//! functions.

/// `CUBIC_BEZIER_SPLINE_SAMPLES`: the number of samples of the spline.
pub const CUBIC_BEZIER_SPLINE_SAMPLES: usize = 11;

const MAX_NEWTON_ITERATIONS: usize = 4;
const BEZIER_EPSILON: f64 = 1e-7;

/// `gfx::CubicBezier`.
#[derive(Clone, Copy, Debug)]
pub struct CubicBezier {
    ax: f64,
    bx: f64,
    cx: f64,
    ay: f64,
    by: f64,
    cy: f64,
    start_gradient: f64,
    end_gradient: f64,
    range_min: f64,
    range_max: f64,
    spline_samples: [f64; CUBIC_BEZIER_SPLINE_SAMPLES],
    // The C++ keeps this only in debug builds. It guards `solve_curve_x`.
    monotonically_increasing: bool,
}

/// `std::min({a, b, c})`: the first value is kept unless a later one is less.
fn cpp_min3(a: f64, b: f64, c: f64) -> f64 {
    let mut result = a;
    if b < result {
        result = b;
    }
    if c < result {
        result = c;
    }
    result
}

/// `std::max({a, b, c})`: the first value is kept unless a later one is greater.
fn cpp_max3(a: f64, b: f64, c: f64) -> f64 {
    let mut result = a;
    if result < b {
        result = b;
    }
    if result < c {
        result = c;
    }
    result
}

impl CubicBezier {
    /// The C++ constructor `CubicBezier(p1x, p1y, p2x, p2y)`.
    pub fn new(p1x: f64, p1y: f64, p2x: f64, p2y: f64) -> Self {
        let mut bezier = Self {
            ax: 0.0,
            bx: 0.0,
            cx: 0.0,
            ay: 0.0,
            by: 0.0,
            cy: 0.0,
            start_gradient: 0.0,
            end_gradient: 0.0,
            range_min: 0.0,
            range_max: 0.0,
            spline_samples: [0.0; CUBIC_BEZIER_SPLINE_SAMPLES],
            monotonically_increasing: false,
        };
        bezier.init_coefficients(p1x, p1y, p2x, p2y);
        bezier.init_gradients(p1x, p1y, p2x, p2y);
        bezier.init_range(p1y, p2y);
        bezier.init_spline();
        bezier
    }

    /// Clamps an infinite value to the largest finite double of the same sign.
    /// NaN is returned unchanged.
    fn to_finite(value: f64) -> f64 {
        if value.is_infinite() {
            if value > 0.0 {
                return f64::MAX;
            }
            return f64::MIN;
        }
        value
    }

    fn init_coefficients(&mut self, p1x: f64, p1y: f64, p2x: f64, p2y: f64) {
        // Calculate the polynomial coefficients, implicit first and last control
        // points are (0,0) and (1,1).
        self.cx = 3.0 * p1x;
        self.bx = 3.0 * (p2x - p1x) - self.cx;
        self.ax = 1.0 - self.cx - self.bx;

        self.cy = Self::to_finite(3.0 * p1y);
        self.by = Self::to_finite(3.0 * (p2y - p1y) - self.cy);
        self.ay = Self::to_finite(1.0 - self.cy - self.by);

        // Bezier curves with x-coordinates outside the range [0,1] for internal
        // control points may have multiple values for t for a given value of x.
        // In this case, calls to SolveCurveX may produce ambiguous results.
        self.monotonically_increasing = (0.0..=1.0).contains(&p1x) && (0.0..=1.0).contains(&p2x);
    }

    fn init_gradients(&mut self, p1x: f64, p1y: f64, p2x: f64, p2y: f64) {
        // End-point gradients are used to calculate timing function results
        // outside the range [0, 1].
        //
        // There are four possibilities for the gradient at each end:
        // (1) the closest control point is not horizontally coincident with regard
        //     to (0, 0) or (1, 1). In this case the line between the end point and
        //     the control point is tangent to the bezier at the end point.
        // (2) the closest control point is coincident with the end point. In this
        //     case the line between the end point and the far control point is
        //     tangent to the bezier at the end point.
        // (3) both internal control points are coincident with an endpoint. There
        //     are two special case that fall into this category: CubicBezier(0, 0,
        //     0, 0) and CubicBezier(1, 1, 1, 1). Both are equivalent to linear.
        // (4) the closest control point is horizontally coincident with the end
        //     point, but vertically distinct. In this case the gradient at the end
        //     point is Infinite. However, this causes issues when interpolating. As
        //     a result, we break down to a simple case of 0 gradient under these
        //     conditions.

        if p1x > 0.0 {
            self.start_gradient = p1y / p1x;
        } else if p1y == 0.0 && p2x > 0.0 {
            self.start_gradient = p2y / p2x;
        } else if p1y == 0.0 && p2y == 0.0 {
            self.start_gradient = 1.0;
        } else {
            self.start_gradient = 0.0;
        }

        if p2x < 1.0 {
            self.end_gradient = (p2y - 1.0) / (p2x - 1.0);
        } else if p2y == 1.0 && p1x < 1.0 {
            self.end_gradient = (p1y - 1.0) / (p1x - 1.0);
        } else if p2y == 1.0 && p1y == 1.0 {
            self.end_gradient = 1.0;
        } else {
            self.end_gradient = 0.0;
        }
    }

    // This works by taking the derivative of the cubic bezier, on the y axis. We
    // can then solve for where the derivative is zero to find the min and max
    // distance along the line. We then have to solve those in terms of time
    // rather than distance on the x-axis.
    fn init_range(&mut self, p1y: f64, p2y: f64) {
        self.range_min = 0.0;
        self.range_max = 1.0;
        if (0.0..1.0).contains(&p1y) && (0.0..=1.0).contains(&p2y) {
            return;
        }

        let epsilon = BEZIER_EPSILON;

        // Represent the function's derivative in the form at^2 + bt + c as in
        // sample_curve_derivative_y. (Technically this is (dy/dt)*(1/3), which is
        // suitable for finding zeros but does not actually give the slope of the
        // curve.)
        let a = 3.0 * self.ay;
        let b = 2.0 * self.by;
        let c = self.cy;

        // Check if the derivative is constant.
        if a.abs() < epsilon && b.abs() < epsilon {
            return;
        }

        // Zeros of the function's derivative. For a linear derivative, t2 stays 0.
        let (t1, t2) = if a.abs() < epsilon {
            // The function's derivative is linear.
            (-c / b, 0.0)
        } else {
            // The function's derivative is a quadratic. We find the zeros of this
            // quadratic using the quadratic formula.
            let discriminant = b * b - 4.0 * a * c;
            if discriminant < 0.0 {
                return;
            }
            let discriminant_sqrt = discriminant.sqrt();
            (
                (-b + discriminant_sqrt) / (2.0 * a),
                (-b - discriminant_sqrt) / (2.0 * a),
            )
        };

        let mut sol1 = 0.0;
        let mut sol2 = 0.0;

        // If the solution is in the range [0,1] then we include it, otherwise we
        // ignore it.
        //
        // An interesting fact about these beziers is that they are only actually
        // evaluated in [0,1]. After that we take the tangent at that point and
        // linearly project it out.
        if 0.0 < t1 && t1 < 1.0 {
            sol1 = self.sample_curve_y(t1);
        }

        if 0.0 < t2 && t2 < 1.0 {
            sol2 = self.sample_curve_y(t2);
        }

        self.range_min = cpp_min3(self.range_min, sol1, sol2);
        self.range_max = cpp_max3(self.range_max, sol1, sol2);
    }

    fn init_spline(&mut self) {
        let delta_t = 1.0 / (CUBIC_BEZIER_SPLINE_SAMPLES - 1) as f64;
        for (i, sample) in self.spline_samples.iter_mut().enumerate() {
            *sample = Self::sample_curve_x_of(self.ax, self.bx, self.cx, i as f64 * delta_t);
        }
    }

    /// `CubicBezier::SampleCurveX`.
    pub fn sample_curve_x(&self, t: f64) -> f64 {
        Self::sample_curve_x_of(self.ax, self.bx, self.cx, t)
    }

    // `ax t^3 + bx t^2 + cx t' expanded using Horner's rule. The x values are in
    // the range [0, 1]. So it isn't needed toFinite clamping.
    fn sample_curve_x_of(ax: f64, bx: f64, cx: f64, t: f64) -> f64 {
        ((ax * t + bx) * t + cx) * t
    }

    /// `CubicBezier::SampleCurveY`.
    pub fn sample_curve_y(&self, t: f64) -> f64 {
        Self::to_finite(((self.ay * t + self.by) * t + self.cy) * t)
    }

    /// `CubicBezier::SampleCurveDerivativeX`.
    pub fn sample_curve_derivative_x(&self, t: f64) -> f64 {
        (3.0 * self.ax * t + 2.0 * self.bx) * t + self.cx
    }

    /// `CubicBezier::SampleCurveDerivativeY`.
    pub fn sample_curve_derivative_y(&self, t: f64) -> f64 {
        Self::to_finite(
            Self::to_finite(Self::to_finite(3.0 * self.ay) * t + Self::to_finite(2.0 * self.by))
                * t
                + self.cy,
        )
    }

    /// `CubicBezier::GetDefaultEpsilon`.
    pub fn get_default_epsilon() -> f64 {
        BEZIER_EPSILON
    }

    /// Given an x value, finds a parametric value it came from. `x` must be in
    /// the [0, 1] range. Does not use gradients.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `x` is outside [0, 1] or if the curve is not
    /// monotonic in x, as the C++ DCHECKs do.
    pub fn solve_curve_x(&self, x: f64, epsilon: f64) -> f64 {
        debug_assert!(x >= 0.0);
        debug_assert!(x <= 1.0);

        // t0 and t1 are set by the search below. If no spline sample is at or above
        // x, they stay 0 and the bisection is skipped.
        let mut t0 = 0.0;
        let mut t1 = 0.0;
        let mut t2 = x;
        let mut x2 = 0.0;
        let mut d2;

        debug_assert!(self.monotonically_increasing);

        // Linear interpolation of spline curve for initial guess.
        let delta_t = 1.0 / (CUBIC_BEZIER_SPLINE_SAMPLES - 1) as f64;
        for (i, &sample) in self.spline_samples.iter().enumerate().skip(1) {
            if x <= sample {
                let prev = self.spline_samples[i - 1];
                t1 = delta_t * i as f64;
                t0 = t1 - delta_t;
                t2 = t0 + (t1 - t0) * (x - prev) / (sample - prev);
                break;
            }
        }

        // Perform a few iterations of Newton's method -- normally very fast.
        // See https://en.wikipedia.org/wiki/Newton%27s_method.
        let newton_epsilon = if epsilon < BEZIER_EPSILON {
            epsilon
        } else {
            BEZIER_EPSILON
        };
        for _ in 0..MAX_NEWTON_ITERATIONS {
            x2 = self.sample_curve_x(t2) - x;
            if x2.abs() < newton_epsilon {
                return t2;
            }
            d2 = self.sample_curve_derivative_x(t2);
            if d2.abs() < BEZIER_EPSILON {
                break;
            }
            t2 -= x2 / d2;
        }
        if x2.abs() < epsilon {
            return t2;
        }

        // Fall back to the bisection method for reliability.
        while t0 < t1 {
            x2 = self.sample_curve_x(t2);
            if (x2 - x).abs() < epsilon {
                return t2;
            }
            if x > x2 {
                t0 = t2;
            } else {
                t1 = t2;
            }
            t2 = (t1 + t0) * 0.5;
        }

        // Failure.
        t2
    }

    /// Evaluates y at the given x with the default epsilon.
    pub fn solve(&self, x: f64) -> f64 {
        self.solve_with_epsilon(x, BEZIER_EPSILON)
    }

    /// Evaluates y at the given x. The epsilon parameter provides a hint as to the
    /// required accuracy and is not guaranteed. Uses gradients if x is out of the
    /// [0, 1] range.
    pub fn solve_with_epsilon(&self, x: f64, epsilon: f64) -> f64 {
        if x < 0.0 {
            return Self::to_finite(0.0 + self.start_gradient * x);
        }
        if x > 1.0 {
            return Self::to_finite(1.0 + self.end_gradient * (x - 1.0));
        }
        self.sample_curve_y(self.solve_curve_x(x, epsilon))
    }

    /// Returns an approximation of dy/dx at the given x with the default epsilon.
    pub fn slope(&self, x: f64) -> f64 {
        self.slope_with_epsilon(x, BEZIER_EPSILON)
    }

    /// Returns an approximation of dy/dx at the given x. Clamps x to [0, 1].
    pub fn slope_with_epsilon(&self, x: f64, epsilon: f64) -> f64 {
        let x = x.clamp(0.0, 1.0);
        let t = self.solve_curve_x(x, epsilon);
        let dx = self.sample_curve_derivative_x(t);
        let dy = self.sample_curve_derivative_y(t);
        if dx == 0.0 && dy == 0.0 {
            return 0.0;
        }
        Self::to_finite(dy / dx)
    }

    /// The x of the first control point, reverse computed from the coefficients.
    pub fn get_x1(&self) -> f64 {
        self.cx / 3.0
    }

    /// The y of the first control point, reverse computed from the coefficients.
    pub fn get_y1(&self) -> f64 {
        self.cy / 3.0
    }

    /// The x of the second control point, reverse computed from the coefficients.
    pub fn get_x2(&self) -> f64 {
        (self.bx + self.cx) / 3.0 + self.get_x1()
    }

    /// The y of the second control point, reverse computed from the coefficients.
    pub fn get_y2(&self) -> f64 {
        (self.by + self.cy) / 3.0 + self.get_y1()
    }

    /// The bezier's minimum y value in the interval [0, 1].
    pub fn range_min(&self) -> f64 {
        self.range_min
    }

    /// The bezier's maximum y value in the interval [0, 1].
    pub fn range_max(&self) -> f64 {
        self.range_max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ui/gfx/geometry/cubic_bezier_unittest.cc

    #[test]
    fn basic() {
        let function = CubicBezier::new(0.25, 0.0, 0.75, 1.0);
        let epsilon = 0.00015;
        let expected = [
            (0.0, 0.0),
            (0.05, 0.01136),
            (0.1, 0.03978),
            (0.15, 0.079780),
            (0.2, 0.12803),
            (0.25, 0.18235),
            (0.3, 0.24115),
            (0.35, 0.30323),
            (0.4, 0.36761),
            (0.45, 0.43345),
            (0.5, 0.5),
            (0.6, 0.63238),
            (0.65, 0.69676),
            (0.7, 0.75884),
            (0.75, 0.81764),
            (0.8, 0.87196),
            (0.85, 0.92021),
            (0.9, 0.96021),
            (0.95, 0.98863),
            (1.0, 1.0),
        ];
        for (x, y) in expected {
            assert!((function.solve(x) - y).abs() <= epsilon, "x = {x}");
        }

        let basic_use = CubicBezier::new(0.5, 1.0, 0.5, 1.0);
        assert_eq!(0.875, basic_use.solve(0.5));

        let overshoot = CubicBezier::new(0.5, 2.0, 0.5, 2.0);
        assert_eq!(1.625, overshoot.solve(0.5));

        let undershoot = CubicBezier::new(0.5, -1.0, 0.5, -1.0);
        assert_eq!(-0.625, undershoot.solve(0.5));
    }

    // Tests that solving the bezier works with knots with y not in (0, 1).
    #[test]
    fn unclamped_y_values() {
        let function = CubicBezier::new(0.5, -1.0, 0.5, 2.0);
        let epsilon = 0.00015;
        let expected = [
            (0.0, 0.0),
            (0.05, -0.08954),
            (0.1, -0.15613),
            (0.15, -0.19641),
            (0.2, -0.20651),
            (0.25, -0.18232),
            (0.3, -0.11992),
            (0.35, -0.01672),
            (0.4, 0.12660),
            (0.45, 0.30349),
            (0.5, 0.50000),
            (0.55, 0.69651),
            (0.6, 0.87340),
            (0.65, 1.01672),
            (0.7, 1.11992),
            (0.75, 1.18232),
            (0.8, 1.20651),
            (0.85, 1.19641),
            (0.9, 1.15613),
            (0.95, 1.08954),
            (1.0, 1.0),
        ];
        for (x, y) in expected {
            assert!((function.solve(x) - y).abs() <= epsilon, "x = {x}");
        }
    }

    fn test_bezier_finite_range(function: &CubicBezier) {
        let mut i = 0.0;
        while i <= 1.01 {
            assert!(function.solve(i).is_finite());
            assert!(function.slope(i).is_finite());
            assert!(function.get_x2().is_finite());
            assert!(function.get_y2().is_finite());
            assert!(function.sample_curve_x(i).is_finite());
            assert!(function.sample_curve_y(i).is_finite());
            assert!(function.sample_curve_derivative_x(i).is_finite());
            assert!(function.sample_curve_derivative_y(i).is_finite());
            i += 0.05;
        }
    }

    // Tests that solving the bezier works with huge value infinity evaluation.
    #[test]
    fn clamp_infinity_evaluation() {
        let max = f64::MAX;
        let lowest = f64::MIN;
        let test_cases = [
            CubicBezier::new(0.5, max, 0.5, max),
            CubicBezier::new(0.5, lowest, 0.5, max),
            CubicBezier::new(0.5, max, 0.5, lowest),
            CubicBezier::new(0.5, lowest, 0.5, lowest),
            CubicBezier::new(0.0, max, 0.0, max),
            CubicBezier::new(0.0, lowest, 0.0, max),
            CubicBezier::new(0.0, max, 0.0, lowest),
            CubicBezier::new(0.0, lowest, 0.0, lowest),
            CubicBezier::new(1.0, max, 1.0, max),
            CubicBezier::new(1.0, lowest, 1.0, max),
            CubicBezier::new(1.0, max, 1.0, lowest),
            CubicBezier::new(1.0, lowest, 1.0, lowest),
            CubicBezier::new(0.0, 0.0, 0.0, max),
            CubicBezier::new(0.0, lowest, 0.0, 0.0),
            CubicBezier::new(1.0, 0.0, 0.0, lowest),
            CubicBezier::new(0.0, lowest, 1.0, 1.0),
        ];
        for tc in &test_cases {
            test_bezier_finite_range(tc);
        }
    }

    #[test]
    fn range() {
        let epsilon = 0.00015;

        // Derivative is a constant.
        let mut function = CubicBezier::new(0.25, 1.0 / 3.0, 0.75, 2.0 / 3.0);
        assert_eq!(0.0, function.range_min());
        assert_eq!(1.0, function.range_max());

        // Derivative is linear.
        function = CubicBezier::new(0.25, -0.5, 0.75, -1.0 / 6.0);
        assert!((function.range_min() - -0.225).abs() < epsilon);
        assert_eq!(1.0, function.range_max());

        // Derivative has no real roots.
        function = CubicBezier::new(0.25, 0.25, 0.75, 0.5);
        assert_eq!(0.0, function.range_min());
        assert_eq!(1.0, function.range_max());

        // Derivative has exactly one real root.
        function = CubicBezier::new(0.0, 1.0, 1.0, 0.0);
        assert_eq!(0.0, function.range_min());
        assert_eq!(1.0, function.range_max());

        // Derivative has one root < 0 and one root > 1.
        function = CubicBezier::new(0.25, 0.1, 0.75, 0.9);
        assert_eq!(0.0, function.range_min());
        assert_eq!(1.0, function.range_max());

        // Derivative has two roots in [0,1].
        function = CubicBezier::new(0.25, 2.5, 0.75, 0.5);
        assert_eq!(0.0, function.range_min());
        assert!((function.range_max() - 1.28818).abs() < epsilon);

        function = CubicBezier::new(0.25, 0.5, 0.75, -1.5);
        assert!((function.range_min() - -0.28818).abs() < epsilon);
        assert_eq!(1.0, function.range_max());

        // Derivative has one root < 0 and one root in [0,1].
        function = CubicBezier::new(0.25, 0.1, 0.75, 1.5);
        assert_eq!(0.0, function.range_min());
        assert!((function.range_max() - 1.10755).abs() < epsilon);

        // Derivative has one root in [0,1] and one root > 1.
        function = CubicBezier::new(0.25, -0.5, 0.75, 0.9);
        assert!((function.range_min() - -0.10755).abs() < epsilon);
        assert_eq!(1.0, function.range_max());

        // Derivative has two roots < 0.
        function = CubicBezier::new(0.25, 0.3, 0.75, 0.633);
        assert_eq!(0.0, function.range_min());
        assert_eq!(1.0, function.range_max());

        // Derivative has two roots > 1.
        function = CubicBezier::new(0.25, 0.367, 0.75, 0.7);
        assert_eq!(0.0, function.range_min());
        assert_eq!(1.0, function.range_max());
    }

    #[test]
    fn slope() {
        let function = CubicBezier::new(0.25, 0.0, 0.75, 1.0);
        let epsilon = 0.00015;
        let expected = [
            (-0.1, 0.0),
            (0.0, 0.0),
            (0.05, 0.42170),
            (0.1, 0.69778),
            (0.15, 0.89121),
            (0.2, 1.03184),
            (0.25, 1.13576),
            (0.3, 1.21239),
            (0.35, 1.26751),
            (0.4, 1.30474),
            (0.45, 1.32628),
            (0.5, 1.33333),
            (0.55, 1.32628),
            (0.6, 1.30474),
            (0.65, 1.26751),
            (0.7, 1.21239),
            (0.75, 1.13576),
            (0.8, 1.03184),
            (0.85, 0.89121),
            (0.9, 0.69778),
            (0.95, 0.42170),
            (1.0, 0.0),
            (1.1, 0.0),
        ];
        for (x, y) in expected {
            assert!((function.slope(x) - y).abs() <= epsilon, "x = {x}");
        }
    }

    #[test]
    fn input_out_of_range() {
        let simple = CubicBezier::new(0.5, 1.0, 0.5, 1.0);
        assert_eq!(-2.0, simple.solve(-1.0));
        assert_eq!(1.0, simple.solve(2.0));

        let at_edge_of_range = CubicBezier::new(0.5, 1.0, 0.5, 1.0);
        assert_eq!(0.0, at_edge_of_range.solve(0.0));
        assert_eq!(1.0, at_edge_of_range.solve(1.0));

        let large_epsilon = CubicBezier::new(0.5, 1.0, 0.5, 1.0);
        assert_eq!(-2.0, large_epsilon.solve_with_epsilon(-1.0, 1.0));
        assert_eq!(1.0, large_epsilon.solve_with_epsilon(2.0, 1.0));

        let coincident_endpoints = CubicBezier::new(0.0, 0.0, 1.0, 1.0);
        assert_eq!(-1.0, coincident_endpoints.solve(-1.0));
        assert_eq!(2.0, coincident_endpoints.solve(2.0));

        let vertical_gradient = CubicBezier::new(0.0, 1.0, 1.0, 0.0);
        assert_eq!(0.0, vertical_gradient.solve(-1.0));
        assert_eq!(1.0, vertical_gradient.solve(2.0));

        let vertical_trailing_gradient = CubicBezier::new(0.5, 0.0, 1.0, 0.5);
        assert_eq!(0.0, vertical_trailing_gradient.solve(-1.0));
        assert_eq!(1.0, vertical_trailing_gradient.solve(2.0));

        let distinct_endpoints = CubicBezier::new(0.1, 0.2, 0.8, 0.8);
        assert_eq!(-2.0, distinct_endpoints.solve(-1.0));
        assert_eq!(2.0, distinct_endpoints.solve(2.0));

        let coincident_leading_endpoint = CubicBezier::new(0.0, 0.0, 0.5, 1.0);
        assert_eq!(-2.0, coincident_leading_endpoint.solve(-1.0));
        assert_eq!(1.0, coincident_leading_endpoint.solve(2.0));

        let coincident_trailing_endpoint = CubicBezier::new(1.0, 0.5, 1.0, 1.0);
        assert_eq!(-0.5, coincident_trailing_endpoint.solve(-1.0));
        assert_eq!(1.0, coincident_trailing_endpoint.solve(2.0));

        // Two special cases with three coincident points. Both are equivalent to
        // linear.
        let all_zeros = CubicBezier::new(0.0, 0.0, 0.0, 0.0);
        assert_eq!(-1.0, all_zeros.solve(-1.0));
        assert_eq!(2.0, all_zeros.solve(2.0));

        let all_ones = CubicBezier::new(1.0, 1.0, 1.0, 1.0);
        assert_eq!(-1.0, all_ones.solve(-1.0));
        assert_eq!(2.0, all_ones.solve(2.0));
    }

    #[test]
    fn get_points() {
        let epsilon = 0.00015;

        let cubic1 = CubicBezier::new(0.1, 0.2, 0.8, 0.9);
        assert!((0.1 - cubic1.get_x1()).abs() < epsilon);
        assert!((0.2 - cubic1.get_y1()).abs() < epsilon);
        assert!((0.8 - cubic1.get_x2()).abs() < epsilon);
        assert!((0.9 - cubic1.get_y2()).abs() < epsilon);

        let cubic_zero = CubicBezier::new(0.0, 0.0, 0.0, 0.0);
        assert!(cubic_zero.get_x1().abs() < epsilon);
        assert!(cubic_zero.get_y1().abs() < epsilon);
        assert!(cubic_zero.get_x2().abs() < epsilon);
        assert!(cubic_zero.get_y2().abs() < epsilon);

        let cubic_one = CubicBezier::new(1.0, 1.0, 1.0, 1.0);
        assert!((1.0 - cubic_one.get_x1()).abs() < epsilon);
        assert!((1.0 - cubic_one.get_y1()).abs() < epsilon);
        assert!((1.0 - cubic_one.get_x2()).abs() < epsilon);
        assert!((1.0 - cubic_one.get_y2()).abs() < epsilon);

        let cubic_oor = CubicBezier::new(-0.5, -1.5, 1.5, -1.6);
        assert!((-0.5 - cubic_oor.get_x1()).abs() < epsilon);
        assert!((-1.5 - cubic_oor.get_y1()).abs() < epsilon);
        assert!((1.5 - cubic_oor.get_x2()).abs() < epsilon);
        assert!((-1.6 - cubic_oor.get_y2()).abs() < epsilon);
    }

    fn validate_solver(cubic_bezier: &CubicBezier) {
        let epsilon = 1e-7;
        let precision = 1e-5;
        let mut t = 0.0;
        while t <= 1.0 {
            let x = cubic_bezier.sample_curve_x(t);
            let root = cubic_bezier.solve_curve_x(x, epsilon);
            assert!((t - root).abs() <= precision, "t = {t}");
            t += 0.05;
        }
    }

    #[test]
    fn common_easing_functions() {
        validate_solver(&CubicBezier::new(0.25, 0.1, 0.25, 1.0)); // ease
        validate_solver(&CubicBezier::new(0.42, 0.0, 1.0, 1.0)); // ease-in
        validate_solver(&CubicBezier::new(0.0, 0.0, 0.58, 1.0)); // ease-out
        validate_solver(&CubicBezier::new(0.42, 0.0, 0.58, 1.0)); // ease-in-out
    }

    #[test]
    fn linear_equivalent_beziers() {
        validate_solver(&CubicBezier::new(0.0, 0.0, 0.0, 0.0));
        validate_solver(&CubicBezier::new(1.0, 1.0, 1.0, 1.0));
    }

    #[test]
    fn control_points_outside_unit_square() {
        validate_solver(&CubicBezier::new(0.3, 1.5, 0.8, 1.5));
        validate_solver(&CubicBezier::new(0.4, -0.8, 0.7, 1.7));
        validate_solver(&CubicBezier::new(0.7, -2.0, 1.0, -1.5));
        validate_solver(&CubicBezier::new(0.0, 4.0, 1.0, -3.0));
    }

    #[test]
    fn default_epsilon() {
        assert_eq!(BEZIER_EPSILON, CubicBezier::get_default_epsilon());
    }
}
