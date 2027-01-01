// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/auto_screen_brightness/monotone_cubic_spline.{h,cc}`.

use std::fmt;

use chromium_base::strings::trim_ascii_whitespace;

/// Tolerance used for the flat-segment test and for equality, as in the C++.
const TOL: f64 = 1e-10;

/// A monotone cubic spline (Fritsch-Carlson), as `ash::power::auto_screen_brightness::MonotoneCubicSpline`.
#[derive(Clone, Debug)]
pub struct MonotoneCubicSpline {
    xs: Vec<f64>,
    ys: Vec<f64>,
    num_points: usize,
    // Tangents of control points.
    ms: Vec<f64>,
}

/// `IsIncreasing` of the C++ file. `is_strict` selects strictly increasing.
/// The non-strict case is `std::ranges::is_sorted`, which only looks for a
/// pair with `next < previous`, so a NaN does not make the data unsorted.
fn is_increasing(data: &[f64], is_strict: bool) -> bool {
    assert!(data.len() > 1, "CHECK_GT(data.size(), 1u) failed");
    if is_strict {
        !data.windows(2).any(|w| match w {
            [a, b] => a >= b,
            _ => false,
        })
    } else {
        !data.windows(2).any(|w| match w {
            [a, b] => b < a,
            _ => false,
        })
    }
}

/// `IsDataValid` of the C++ file.
fn is_data_valid(xs: &[f64], ys: &[f64]) -> bool {
    let num_points = xs.len();
    if num_points < 2 {
        return false;
    }
    if num_points != ys.len() {
        return false;
    }
    if !is_increasing(xs, true) {
        return false;
    }
    if !is_increasing(ys, false) {
        return false;
    }
    true
}

/// `ComputeTangents` of the C++ file.
fn compute_tangents(xs: &[f64], ys: &[f64], num_points: usize) -> Vec<f64> {
    // Calculate the slopes of the secant lines between successive points.
    let mut ds: Vec<f64> = Vec::with_capacity(num_points.saturating_sub(1));
    for i in 0..num_points - 1 {
        let slope = (ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i]);
        assert!(slope >= 0.0, "CHECK_GE(slope, 0) failed");
        ds.push(slope);
    }

    // Initialize the tangents at every point as the average of the secants, and
    // use one-sided differences for endpoints.
    let mut ms: Vec<f64> = Vec::with_capacity(num_points);
    ms.push(ds[0]);
    for i in 1..num_points - 1 {
        ms.push(0.5 * (ds[i - 1] + ds[i]));
    }
    ms.push(ds[num_points - 2]);

    // Refine tangents to ensure spline monotonicity.
    for i in 0..num_points - 1 {
        if ds[i] < TOL {
            // Successive points are equal, spline needs to be flat.
            ms[i] = 0.0;
            ms[i + 1] = 0.0;
        } else {
            let a = ms[i] / ds[i];
            let b = ms[i + 1] / ds[i];
            assert!(a >= 0.0, "CHECK_GE(a, 0.0) failed");
            assert!(b >= 0.0, "CHECK_GE(b, 0.0) failed");

            let r = a.hypot(b);
            if r > 3.0 {
                let t = 3.0 / r;
                ms[i] *= t;
                ms[i + 1] *= t;
            }
        }
    }

    ms
}

/// Splits `data` as `base::SplitStringIntoKeyValuePairs(data, ',', '\n')`
/// does. Pairs are separated by '\n' and trimmed of ASCII whitespace, and blank
/// pairs are skipped. The key is the text before the first ','. The value is
/// the text after all the ',' that follow it, as `AppendStringViewKeyValue`
/// does. A pair without a ',' or without a value makes the whole split fail.
fn split_key_value_pairs(data: &str) -> Option<Vec<(&str, &str)>> {
    let mut pairs = Vec::new();
    for raw in data.split('\n') {
        let pair = trim_ascii_whitespace(raw);
        if pair.is_empty() {
            continue;
        }
        let (key, rest) = pair.split_once(',')?;
        let value = rest.trim_start_matches(',');
        if value.is_empty() {
            return None;
        }
        pairs.push((key, value));
    }
    Some(pairs)
}

/// `base::StringToDouble`: the whole text must be a number, with no leading
/// whitespace. Text that reads as infinity or NaN, or a number that overflows to
/// infinity, is not accepted.
fn parse_double(text: &str) -> Option<f64> {
    let value: f64 = text.parse().ok()?;
    value.is_finite().then_some(value)
}

impl MonotoneCubicSpline {
    /// Parses and returns a `MonotoneCubicSpline` from input `data`, or `None` if
    /// parsing fails. Correct formatting in `data` should be 1 row per
    /// (<x>, <y>) mapping, and values of xs should strictly increase per row and
    /// ys should be non-decreasing.
    pub fn from_string(data: &str) -> Option<MonotoneCubicSpline> {
        if data.is_empty() {
            return None;
        }

        let Some(key_value_pairs) = split_key_value_pairs(data) else {
            // "Ill-formatted spline"
            return None;
        };

        let mut xs = Vec::with_capacity(key_value_pairs.len());
        let mut ys = Vec::with_capacity(key_value_pairs.len());
        for (key, value) in key_value_pairs {
            // "Ill-formatted xs"
            let x = parse_double(key)?;
            // "Ill-formatted ys"
            let y = parse_double(value)?;
            xs.push(x);
            ys.push(y);
        }

        if !is_data_valid(&xs, &ys) {
            return None;
        }

        Some(MonotoneCubicSpline::new(xs, ys))
    }

    /// Creates a `MonotoneCubicSpline` if inputs are valid according to the
    /// comments for the constructor. Otherwise returns `None`.
    pub fn create_monotone_cubic_spline(xs: &[f64], ys: &[f64]) -> Option<MonotoneCubicSpline> {
        if !is_data_valid(xs, ys) {
            return None;
        }

        Some(MonotoneCubicSpline::new(xs.to_vec(), ys.to_vec()))
    }

    /// `xs` and `ys` must have the same size with at least 2 elements. `xs` must
    /// be strictly increasing and `ys` must be monotone (non-decreasing).
    fn new(xs: Vec<f64>, ys: Vec<f64>) -> MonotoneCubicSpline {
        let num_points = xs.len();
        let ms = compute_tangents(&xs, &ys, num_points);
        MonotoneCubicSpline {
            xs,
            ys,
            num_points,
            ms,
        }
    }

    /// Returns the interpolated value for `x`. If `x` is smaller or greater than
    /// the smallest or largest value in `xs`, then the smallest or largest value
    /// in `ys` is returned.
    ///
    /// # Panics
    ///
    /// Never for a spline made by this module: it always has at least two points.
    pub fn interpolate(&self, x: f64) -> f64 {
        assert!(self.num_points > 1, "CHECK_GT(num_points_, 1u) failed");

        let (Some(&x_first), Some(&y_first)) = (self.xs.first(), self.ys.first()) else {
            return f64::NAN;
        };
        let (Some(&x_last), Some(&y_last)) = (self.xs.last(), self.ys.last()) else {
            return f64::NAN;
        };

        if x <= x_first {
            return y_first;
        }

        if x >= x_last {
            return y_last;
        }

        // Get `x_lower` and `x_upper` so that `x_lower <= x <= x_upper`.
        // The size of `xs` is small, so a linear search is fine.
        let mut i = 1;
        while i < self.num_points {
            let curr = self.xs[i];
            if curr == x {
                // Return exact value if `x` is a control point.
                return self.ys[i];
            }
            if curr > x {
                break;
            }
            i += 1;
        }

        assert!(i < self.num_points, "CHECK_LT(i, num_points_) failed");
        let x_upper = self.xs[i];
        let x_lower = self.xs[i - 1];
        assert!(x >= x_lower, "CHECK_GE(x, x_lower) failed");
        assert!(x <= x_upper, "CHECK_LE(x, x_upper) failed");

        let h = x_upper - x_lower;
        let t = (x - x_lower) / h;

        (self.ys[i - 1] * (2.0 * t + 1.0) + h * self.ms[i - 1] * t) * (t - 1.0) * (t - 1.0)
            + (self.ys[i] * (-2.0 * t + 3.0) + h * self.ms[i] * (t - 1.0)) * t * t
    }

    /// Returns a copy of the control points' x values.
    pub fn get_control_points_x(&self) -> Vec<f64> {
        self.xs.clone()
    }

    /// Returns a copy of the control points' y values.
    pub fn get_control_points_y(&self) -> Vec<f64> {
        self.ys.clone()
    }
}

impl PartialEq for MonotoneCubicSpline {
    fn eq(&self, spline: &MonotoneCubicSpline) -> bool {
        if self.xs.len() != spline.xs.len() {
            return false;
        }

        for (i, (x, y)) in self.xs.iter().zip(self.ys.iter()).enumerate() {
            let (Some(other_x), Some(other_y)) = (spline.xs.get(i), spline.ys.get(i)) else {
                return false;
            };
            if (x - other_x).abs() >= TOL || (y - other_y).abs() >= TOL {
                return false;
            }
        }

        true
    }
}

impl fmt::Display for MonotoneCubicSpline {
    /// Converts to a string. Each (x, y) point in this curve is written as one
    /// row in `x,y` format, with rows separated by '\n'. The numbers use Rust's
    /// shortest round-trip form, which is not the same text as `base::NumberToString`
    /// for every value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, (x, y)) in self.xs.iter().zip(self.ys.iter()).enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{x},{y}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that `actual` is within 4 units in the last place of `expected`,
    /// as `EXPECT_DOUBLE_EQ` does.
    fn assert_double_eq(actual: f64, expected: f64) {
        fn ordered(x: f64) -> i64 {
            let bits = x.to_bits() as i64;
            if bits < 0 {
                i64::MIN.wrapping_sub(bits)
            } else {
                bits
            }
        }
        let same_nan = actual.is_nan() && expected.is_nan();
        let distance = ordered(actual).abs_diff(ordered(expected));
        assert!(
            same_nan || distance <= 4,
            "actual {actual} is not within 4 ULPs of expected {expected}"
        );
    }

    #[test]
    fn interpolation() {
        let xs = [
            0.0, 10.0, 20.0, 40.0, 60.0, 80.0, 100.0, 500.0, 1000.0, 2000.0, 3000.0,
        ];
        let ys = [
            0.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 60.0, 80.0, 1000.0,
        ];

        let spline = MonotoneCubicSpline::create_monotone_cubic_spline(&xs, &ys);
        let Some(spline) = spline else {
            panic!("spline must be valid");
        };
        assert_eq!(spline.get_control_points_y().len(), xs.len());

        // Spline's control points get their exact values.
        for (x, y) in xs.iter().zip(ys.iter()) {
            assert_double_eq(spline.interpolate(*x), *y);
        }

        // Data points falling out of the range get boundary values.
        assert_double_eq(spline.interpolate(-0.1), ys[0]);
        assert_double_eq(spline.interpolate(4000.0), ys[ys.len() - 1]);

        // Check interpolation results on non-control points. Results are compared
        // with java implementation of Spline for Android.
        let ts = [2.2, 4.8, 12.3, 46.4, 70.1, 90.5, 95.8];
        let expected = [
            1.1,
            2.3999999999999995,
            6.200916250000001,
            16.599999999999998,
            22.525,
            28.08849264366124,
            29.413985177197368,
        ];
        for (t, e) in ts.iter().zip(expected.iter()) {
            assert_double_eq(spline.interpolate(*t), *e);
        }
    }

    #[test]
    fn monotonicity() {
        // The C++ test uses std::default_random_engine with seed 1. That sequence
        // cannot be reproduced here, so a fixed linear congruential generator
        // stands in for it. The test checks the same property.
        let mut state: u64 = 1;
        let mut next = move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            // Uniform in [0, 200).
            ((state >> 11) as f64 / (1u64 << 53) as f64) * 200.0
        };

        let mut xs: Vec<f64> = (0..10).map(|_| next()).collect();
        let mut ys: Vec<f64> = (0..10).map(|_| next()).collect();

        // Sort xs and ensure they are strictly increasing.
        xs.sort_by(|a, b| a.total_cmp(b));
        for i in 1..xs.len() {
            let prev = xs[i - 1];
            if xs[i] <= prev {
                xs[i] = prev + 1.0;
            }
        }

        ys.sort_by(|a, b| a.total_cmp(b));

        let spline = MonotoneCubicSpline::create_monotone_cubic_spline(&xs, &ys);
        let Some(spline) = spline else {
            panic!("spline must be valid");
        };

        let mut test_points: Vec<f64> = (0..1000).map(|_| next()).collect();
        test_points.sort_by(|a, b| a.total_cmp(b));

        let values: Vec<f64> = test_points.iter().map(|x| spline.interpolate(*x)).collect();
        assert!(values.windows(2).all(|w| match w {
            [a, b] => a <= b,
            _ => true,
        }));
    }

    #[test]
    fn from_string_correct_format() {
        let spline_from_string = MonotoneCubicSpline::from_string("1,10\n2,20\n3,30");
        let Some(spline_from_string) = spline_from_string else {
            panic!("spline must parse");
        };
        let expected_spline = MonotoneCubicSpline::create_monotone_cubic_spline(
            &[1.0, 2.0, 3.0],
            &[10.0, 20.0, 30.0],
        );
        let Some(expected_spline) = expected_spline else {
            panic!("spline must be valid");
        };
        assert!(expected_spline == spline_from_string);
    }

    #[test]
    fn from_string_too_few_rows() {
        assert!(MonotoneCubicSpline::from_string("1,10").is_none());
    }

    #[test]
    fn from_string_rejects_bad_input() {
        // Empty input, a pair without a comma, a pair with two commas, a bad
        // number, and xs that do not strictly increase.
        assert!(MonotoneCubicSpline::from_string("").is_none());
        assert!(MonotoneCubicSpline::from_string("1,10\n2").is_none());
        assert!(MonotoneCubicSpline::from_string("1,10,5\n2,20").is_none());
        assert!(MonotoneCubicSpline::from_string("1,10\nx,20").is_none());
        assert!(MonotoneCubicSpline::from_string("1,10\n2,y").is_none());
        assert!(MonotoneCubicSpline::from_string("1,10\n1,20").is_none());
        assert!(MonotoneCubicSpline::from_string("1,20\n2,10").is_none());
    }

    #[test]
    fn from_string_splits_and_parses_as_base_does() {
        let expected = MonotoneCubicSpline::create_monotone_cubic_spline(
            &[1.0, 2.0, 3.0],
            &[10.0, 20.0, 30.0],
        );
        let Some(expected) = expected else {
            panic!("spline must be valid");
        };

        // Blank pairs are skipped, and the pairs are trimmed of ASCII whitespace.
        for data in ["1,10\n\n2,20\n3,30", " 1,10 \n2,20\r\n3,30\n"] {
            let parsed = MonotoneCubicSpline::from_string(data);
            assert!(parsed.as_ref() == Some(&expected), "input {data:?}");
        }
        // The value starts after all the commas that follow the key.
        let parsed = MonotoneCubicSpline::from_string("1,,10\n2,20\n3,30");
        assert!(parsed.as_ref() == Some(&expected));

        // Whitespace inside a number, a value that is missing, and a number with
        // a trailing comma are all rejected.
        for data in ["1, 10\n2,20\n3,30", "1,\n2,20\n3,30", "1,10,\n2,20\n3,30"] {
            assert!(
                MonotoneCubicSpline::from_string(data).is_none(),
                "input {data:?}"
            );
        }

        // Text that reads as infinity or NaN, and a number that overflows, are
        // not numbers.
        for data in [
            "1,inf\n2,20\n3,30",
            "1,10\n2,-infinity\n3,30",
            "nan,10\n2,20\n3,30",
            "1,10\n2,20\n3,NaN",
            "1,10\n2,1e400\n3,30",
        ] {
            assert!(
                MonotoneCubicSpline::from_string(data).is_none(),
                "input {data:?}"
            );
        }
    }

    #[test]
    fn is_sorted_check_ignores_nan_as_std_ranges_is_sorted() {
        // `std::ranges::is_sorted` only reports `next < previous`, so NaN does not
        // make non-strict data unsorted.
        assert!(is_increasing(&[1.0, f64::NAN], false));
        assert!(!is_increasing(&[2.0, 1.0], false));
        // The strict check uses `previous >= next`, which a NaN never satisfies.
        assert!(is_increasing(&[1.0, f64::NAN], true));
    }

    #[test]
    fn to_string_output() {
        let spline = MonotoneCubicSpline::create_monotone_cubic_spline(
            &[1.0, 2.0, 3.0],
            &[10.0, 20.0, 30.0],
        );
        let Some(spline) = spline else {
            panic!("spline must be valid");
        };
        assert_eq!(spline.to_string(), "1,10\n2,20\n3,30");
    }

    #[test]
    fn assignment_and_equality() {
        let xs1 = [
            0.0, 10.0, 20.0, 40.0, 60.0, 80.0, 100.0, 500.0, 1000.0, 2000.0, 3000.0,
        ];
        let ys1 = [
            0.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 60.0, 80.0, 1000.0,
        ];
        let spline1 = MonotoneCubicSpline::create_monotone_cubic_spline(&xs1, &ys1);

        let spline2 = MonotoneCubicSpline::create_monotone_cubic_spline(
            &[1.0, 2.0, 3.0],
            &[10.0, 20.0, 30.0],
        );
        let (Some(mut spline1), Some(spline2)) = (spline1, spline2) else {
            panic!("splines must be valid");
        };

        assert!(spline1 != spline2);
        spline1 = spline2.clone();
        assert!(spline1 == spline2);

        let spline3 = spline1.clone();
        assert!(spline3 == spline2);
    }
}
