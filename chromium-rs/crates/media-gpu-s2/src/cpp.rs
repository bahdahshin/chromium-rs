// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Comparison helpers with the C++ semantics of `std::clamp`, `std::min` and
//! `std::max`. Rust's `Ord::clamp` and `f32::clamp` panic when the bounds are
//! in the wrong order. The C++ versions only give an undefined result there,
//! and these helpers return a value without panicking.

/// `std::clamp(value, low, high)`: `low` if `value < low`, `high` if
/// `high < value`, else `value`. With `low > high` this returns `low` for
/// small values, as the C++ expression does.
pub(crate) fn clamp_cpp<T: PartialOrd>(value: T, low: T, high: T) -> T {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

/// `std::min(a, b)`: `b` if `b < a`, else `a`.
pub(crate) fn min_cpp<T: PartialOrd>(a: T, b: T) -> T {
    if b < a {
        b
    } else {
        a
    }
}

/// `std::max(a, b)`: `b` if `a < b`, else `a`.
pub(crate) fn max_cpp<T: PartialOrd>(a: T, b: T) -> T {
    if a < b {
        b
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_cpp_keeps_values_in_range() {
        assert_eq!(5, clamp_cpp(5, 1, 10));
        assert_eq!(1, clamp_cpp(0, 1, 10));
        assert_eq!(10, clamp_cpp(11, 1, 10));
    }

    #[test]
    fn clamp_cpp_with_inverted_bounds_does_not_panic() {
        assert_eq!(10, clamp_cpp(0, 10, 1));
        assert_eq!(1, clamp_cpp(20, 10, 1));
    }

    #[test]
    fn min_max_cpp_pick_the_same_operand_as_std() {
        assert_eq!(2, min_cpp(2, 3));
        assert_eq!(3, max_cpp(2, 3));
        assert_eq!(2, max_cpp(2, 2));
    }
}
