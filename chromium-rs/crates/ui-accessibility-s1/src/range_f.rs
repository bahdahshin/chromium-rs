// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/range/range_f.h` and `range_f.cc`.
//!
//! `Floor`, `Ceil` and `Round` are declared in the C++ header, but no file of
//! the source tree defines them, so they are not ported.

use ui_gfx_s1::range::Range;

/// The next float above `x` (`std::nextafter(x, +infinity)`).
fn next_up(x: f32) -> f32 {
    if x.is_nan() || x == f32::INFINITY {
        return x;
    }
    if x == 0.0 {
        return f32::from_bits(1);
    }
    let bits = x.to_bits();
    f32::from_bits(if x > 0.0 { bits + 1 } else { bits - 1 })
}

/// A range of floats that is either forward or reversed.
///
/// The default range is `{0, 0}`.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct RangeF {
    start: f32,
    end: f32,
}

impl Default for RangeF {
    fn default() -> Self {
        Self::at_position(0.0)
    }
}

impl RangeF {
    /// Initializes the range with a start and an end.
    pub const fn new(start: f32, end: f32) -> Self {
        Self { start, end }
    }

    /// Initializes the range with the same start and end positions.
    pub const fn at_position(position: f32) -> Self {
        Self::new(position, position)
    }

    /// A range that is invalid, which is `{f32::MAX, f32::MAX}`.
    pub const fn invalid_range() -> Self {
        Self::at_position(f32::MAX)
    }

    /// The closed interval between `start` and `end`. Since a `RangeF` excludes
    /// its max endpoint, the max is extended to the next float. The direction
    /// is preserved.
    pub fn closed_range(start: f32, end: f32) -> Self {
        if start <= end {
            Self::new(start, next_up(end))
        } else {
            Self::new(next_up(start), end)
        }
    }

    /// Checks whether the range is valid, by comparing it with `invalid_range`.
    pub fn is_valid(&self) -> bool {
        *self != Self::invalid_range()
    }

    /// Reverses this range if its direction differs from `other`. Returns a
    /// mutable reference to `self`, to allow chaining.
    pub fn match_direction(&mut self, other: &Self) -> &mut Self {
        if self.is_reversed() != other.is_reversed() {
            std::mem::swap(&mut self.start, &mut self.end);
        }
        self
    }

    pub fn start(&self) -> f32 {
        self.start
    }

    pub fn set_start(&mut self, start: f32) {
        self.start = start;
    }

    pub fn end(&self) -> f32 {
        self.end
    }

    pub fn set_end(&mut self, end: f32) {
        self.end = end;
    }

    /// The absolute value of the length.
    pub fn length(&self) -> f32 {
        self.get_max() - self.get_min()
    }

    pub fn is_reversed(&self) -> bool {
        self.start() > self.end()
    }

    pub fn is_empty(&self) -> bool {
        self.start() == self.end()
    }

    /// The smaller of the two endpoints.
    pub fn get_min(&self) -> f32 {
        if self.start() < self.end() {
            self.start()
        } else {
            self.end()
        }
    }

    /// The larger of the two endpoints.
    pub fn get_max(&self) -> f32 {
        if self.start() > self.end() {
            self.start()
        } else {
            self.end()
        }
    }

    /// Whether the ranges have the same minimum and maximum, in any direction.
    pub fn equals_ignoring_direction(&self, other: &Self) -> bool {
        self.get_min() == other.get_min() && self.get_max() == other.get_max()
    }

    /// Whether this range intersects `range`.
    pub fn intersects(&self, range: &Self) -> bool {
        self.intersect(range).is_valid()
    }

    /// Whether this range lies within `range`. An invalid range is never
    /// bounded.
    pub fn is_bounded_by(&self, range: &Self) -> bool {
        self.is_valid()
            && range.is_valid()
            && self.get_min() >= range.get_min()
            && self.get_max() <= range.get_max()
    }

    /// Whether this range contains `range`.
    pub fn contains(&self, range: &Self) -> bool {
        range.is_bounded_by(self)
            // A non-empty range does not contain the range [max, max).
            && (range.get_max() != self.get_max() || range.is_empty() == self.is_empty())
    }

    /// The intersection with `range`. If the ranges do not intersect, the
    /// result is `invalid_range`. The result is always empty or forward.
    #[must_use]
    pub fn intersect(&self, range: &Self) -> Self {
        let min = max_f32(self.get_min(), range.get_min());
        let max = min_f32(self.get_max(), range.get_max());
        if min < max || self.contains(range) || range.contains(self) {
            Self::new(min, max)
        } else {
            Self::invalid_range()
        }
    }

    /// The intersection with an integer `Range`, converted to floats.
    #[must_use]
    pub fn intersect_range(&self, range: &Range) -> Self {
        self.intersect(&Self::new(range.start() as f32, range.end() as f32))
    }

    /// `RangeF::ToString`: `{start,end}` with six decimals, like `%f`.
    pub fn to_string_range(&self) -> String {
        format!(
            "{{{},{}}}",
            format_float_like_printf(self.start()),
            format_float_like_printf(self.end())
        )
    }
}

/// Formats a float like `printf("%f")`: six decimals, `inf` and `-inf`, and
/// `nan` or `-nan` for a NaN with its sign.
fn format_float_like_printf(value: f32) -> String {
    if value.is_nan() {
        if value.is_sign_negative() {
            "-nan".to_string()
        } else {
            "nan".to_string()
        }
    } else {
        format!("{value:.6}")
    }
}

/// `std::max` for floats: returns `a` unless `b` is larger.
fn max_f32(a: f32, b: f32) -> f32 {
    if a < b {
        b
    } else {
        a
    }
}

/// `std::min` for floats: returns `a` unless `b` is smaller.
fn min_f32(a: f32, b: f32) -> f32 {
    if b < a {
        b
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_invalid() {
        assert_eq!(RangeF::default(), RangeF::new(0.0, 0.0));
        assert!(!RangeF::invalid_range().is_valid());
        assert!(RangeF::new(0.0, 0.0).is_valid());
    }

    #[test]
    fn closed_range_extends_the_max() {
        let forward = RangeF::closed_range(1.0, 2.0);
        assert_eq!(forward.start(), 1.0);
        assert!(forward.end() > 2.0);
        assert_eq!(forward.end(), next_up(2.0));
        let reversed = RangeF::closed_range(2.0, 1.0);
        assert!(reversed.start() > 2.0);
        assert_eq!(reversed.end(), 1.0);
    }

    #[test]
    fn next_up_crosses_zero() {
        assert_eq!(next_up(0.0), f32::from_bits(1));
        assert_eq!(next_up(-0.0), f32::from_bits(1));
        assert_eq!(next_up(-1.0), f32::from_bits((-1.0f32).to_bits() - 1));
        assert!(next_up(-1.0) > -1.0);
        assert_eq!(next_up(f32::INFINITY), f32::INFINITY);
    }

    #[test]
    fn direction_and_min_max() {
        let mut reversed = RangeF::new(5.0, 1.0);
        assert!(reversed.is_reversed());
        assert_eq!(reversed.get_min(), 1.0);
        assert_eq!(reversed.get_max(), 5.0);
        assert_eq!(reversed.length(), 4.0);
        reversed.match_direction(&RangeF::new(0.0, 1.0));
        assert_eq!(reversed, RangeF::new(1.0, 5.0));
        let mut same = RangeF::new(1.0, 5.0);
        same.match_direction(&RangeF::new(3.0, 2.0));
        assert_eq!(same, RangeF::new(5.0, 1.0));
    }

    #[test]
    fn intersection() {
        let a = RangeF::new(0.0, 10.0);
        let b = RangeF::new(5.0, 20.0);
        assert_eq!(a.intersect(&b), RangeF::new(5.0, 10.0));
        assert!(a.intersects(&b));
        let c = RangeF::new(30.0, 40.0);
        assert!(!a.intersect(&c).is_valid());
        assert!(!a.intersects(&c));
        assert!(a.contains(&RangeF::new(2.0, 3.0)));
        assert!(RangeF::new(2.0, 3.0).is_bounded_by(&a));
        assert!(!a.is_bounded_by(&RangeF::invalid_range()));
    }

    #[test]
    fn contains_excludes_max_of_non_empty_range() {
        let range = RangeF::new(0.0, 10.0);
        assert!(range.contains(&RangeF::new(0.0, 5.0)));
        assert!(!range.contains(&RangeF::new(10.0, 10.0)));
        assert!(RangeF::new(0.0, 0.0).contains(&RangeF::new(0.0, 0.0)));
    }

    #[test]
    fn equals_ignoring_direction() {
        assert!(RangeF::new(1.0, 2.0).equals_ignoring_direction(&RangeF::new(2.0, 1.0)));
        assert!(!RangeF::new(1.0, 2.0).equals_ignoring_direction(&RangeF::new(1.0, 3.0)));
    }

    #[test]
    fn intersect_with_integer_range() {
        let range = Range::try_new(2, 8).expect("valid range");
        assert_eq!(
            RangeF::new(0.0, 5.0).intersect_range(&range),
            RangeF::new(2.0, 5.0)
        );
    }

    #[test]
    fn to_string_uses_six_decimals() {
        assert_eq!(
            RangeF::new(1.5, 2.0).to_string_range(),
            "{1.500000,2.000000}"
        );
    }

    #[test]
    fn to_string_of_special_values_is_like_printf() {
        assert_eq!(
            RangeF::new(f32::INFINITY, -f32::INFINITY).to_string_range(),
            "{inf,-inf}"
        );
        assert_eq!(
            RangeF::new(f32::NAN, f32::from_bits(f32::NAN.to_bits() | 0x8000_0000))
                .to_string_range(),
            "{nan,-nan}"
        );
        assert_eq!(
            RangeF::new(-0.0, 0.0).to_string_range(),
            "{-0.000000,0.000000}"
        );
    }
}
