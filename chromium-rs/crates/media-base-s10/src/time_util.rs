// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers on `TimeDelta` that `chromium_base::time` does not have: the C++
//! `is_zero()`, `is_positive()`, `magnitude()` and `FiniteMax()`, and
//! `operator/` on an integer.

use chromium_base::time::TimeDelta;

/// `base::TimeDelta::FiniteMax()`: the largest value that is not infinity.
pub const FINITE_MAX: TimeDelta = TimeDelta::from_micros(i64::MAX - 1);

/// `TimeDelta::is_zero()`.
pub fn is_zero(delta: TimeDelta) -> bool {
    delta.in_micros() == 0
}

/// `TimeDelta::is_positive()`. Infinity counts as positive.
pub fn is_positive(delta: TimeDelta) -> bool {
    delta.in_micros() > 0
}

/// `TimeDelta::is_inf()`: either the minimum (`kNoTimestamp`) or the maximum
/// (`kInfiniteDuration`).
pub fn is_inf(delta: TimeDelta) -> bool {
    delta.is_infinite()
}

/// `TimeDelta::magnitude()`.
pub fn magnitude(delta: TimeDelta) -> TimeDelta {
    if delta.in_micros() < 0 {
        -delta
    } else {
        delta
    }
}

/// `TimeDelta / int`. Like the C++, it divides the raw value, so infinity is
/// divided too.
///
/// # Panics
///
/// Panics when `divisor` is zero, as the C++ divides by zero.
pub fn div(delta: TimeDelta, divisor: i64) -> TimeDelta {
    TimeDelta::from_micros(delta.in_micros() / divisor)
}

/// `base::Microseconds`.
pub const fn microseconds(n: i64) -> TimeDelta {
    TimeDelta::from_micros(n)
}

/// `base::Milliseconds`.
pub const fn milliseconds(n: i64) -> TimeDelta {
    TimeDelta::from_millis(n)
}

/// `base::Seconds`.
pub const fn seconds(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

/// `base::ClampRound<size_t>(value)` for a double: rounds half away from zero
/// and saturates. NaN gives zero.
pub fn clamp_round_to_usize(value: f64) -> usize {
    value.round() as usize
}

/// Converts a frame count to the `int` that the C++ APIs take. Counts that
/// do not fit are clamped.
pub fn frames_to_i32(frames: usize) -> i32 {
    i32::try_from(frames).unwrap_or(i32::MAX)
}

/// `std::clamp` for `TimeDelta`: `value` limited to `[min, max]`.
pub fn clamp(value: TimeDelta, min: TimeDelta, max: TimeDelta) -> TimeDelta {
    debug_assert!(min <= max, "clamp requires min <= max");
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_max_is_not_infinite() {
        assert!(!FINITE_MAX.is_infinite());
        assert!(!is_inf(FINITE_MAX));
        assert_eq!(FINITE_MAX.in_micros(), i64::MAX - 1);
    }

    #[test]
    fn sign_helpers() {
        assert!(is_zero(TimeDelta::ZERO));
        assert!(is_positive(microseconds(1)));
        assert!(!is_positive(TimeDelta::ZERO));
        assert!(!is_positive(TimeDelta::MIN));
        assert!(is_positive(TimeDelta::MAX));
        assert_eq!(magnitude(microseconds(-5)), microseconds(5));
        assert_eq!(magnitude(microseconds(5)), microseconds(5));
    }

    #[test]
    fn div_truncates_toward_zero() {
        assert_eq!(div(microseconds(7), 2), microseconds(3));
        assert_eq!(div(microseconds(-7), 2), microseconds(-3));
    }

    #[test]
    fn clamp_round_rounds_half_away_and_saturates() {
        assert_eq!(clamp_round_to_usize(2.5), 3);
        assert_eq!(clamp_round_to_usize(2.4), 2);
        assert_eq!(clamp_round_to_usize(-1.0), 0);
        assert_eq!(clamp_round_to_usize(f64::NAN), 0);
        assert_eq!(clamp_round_to_usize(f64::INFINITY), usize::MAX);
    }
}
