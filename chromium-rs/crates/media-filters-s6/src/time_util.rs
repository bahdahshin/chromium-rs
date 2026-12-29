// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Operators of `base::TimeDelta` that `chromium-base` does not have yet.
//!
//! These are free functions, so that the port reads like the C++ without a
//! change to another crate.

use chromium_base::time::{TimeDelta, TimeTicks};

/// The difference of two `TimeTicks` as raw microseconds, like the C++
/// `TimeTicks::operator-`. `chromium_base` subtracts through `TimeDelta`, which
/// keeps infinite values infinite, so `MAX - MAX` would not be zero there.
pub fn ticks_difference(later: TimeTicks, earlier: TimeTicks) -> TimeDelta {
    TimeDelta::from_micros(
        later
            .since_origin()
            .in_micros()
            .wrapping_sub(earlier.since_origin().in_micros()),
    )
}

/// `TimeDelta::is_zero()`.
pub fn is_zero(delta: TimeDelta) -> bool {
    delta == TimeDelta::ZERO
}

/// `TimeDelta::is_positive()`: greater than zero.
pub fn is_positive(delta: TimeDelta) -> bool {
    delta > TimeDelta::ZERO
}

/// `TimeDelta::magnitude()`: the absolute value. The C++ value saturates, so
/// the minimum is `TimeDelta::MAX`, which is the same as the Rust type.
pub fn magnitude(delta: TimeDelta) -> TimeDelta {
    if delta < TimeDelta::ZERO {
        -delta
    } else {
        delta
    }
}

/// `TimeDelta::IntDiv(divisor)`: how many whole `divisor`s fit in `delta`.
///
/// If `delta` is infinite or `divisor` is zero, the C++ result is `i64::MAX`
/// or `i64::MIN`, by the signs of the two values. A zero `delta` with a zero
/// `divisor`, or two infinite values, fail the C++ `CHECK`s, and panic here.
///
/// # Panics
///
/// Panics if both values are zero, or if both are infinite.
pub fn int_div(delta: TimeDelta, divisor: TimeDelta) -> i64 {
    if !delta.is_infinite() && divisor != TimeDelta::ZERO {
        return delta
            .in_micros()
            .checked_div(divisor.in_micros())
            .unwrap_or(i64::MAX);
    }
    assert!(
        delta != TimeDelta::ZERO || divisor != TimeDelta::ZERO,
        "IntDiv of two zero values"
    );
    assert!(
        !delta.is_infinite() || !divisor.is_infinite(),
        "IntDiv of two infinite values"
    );
    if (delta.in_micros() < 0) == (divisor.in_micros() < 0) {
        i64::MAX
    } else {
        i64::MIN
    }
}

/// `TimeDelta / int`: the microseconds divided by `divisor`, truncated.
pub fn div_count(delta: TimeDelta, divisor: i64) -> TimeDelta {
    TimeDelta::from_micros(delta.in_micros().checked_div(divisor).unwrap_or(0))
}

/// `TimeDelta * double`: the microseconds times `factor`, truncated toward
/// zero.
pub fn mul_f64(delta: TimeDelta, factor: f64) -> TimeDelta {
    TimeDelta::from_micros((delta.in_micros() as f64 * factor) as i64)
}

/// `TimeDelta / double`: the microseconds divided by `divisor`, truncated
/// toward zero.
pub fn div_f64(delta: TimeDelta, divisor: f64) -> TimeDelta {
    TimeDelta::from_micros((delta.in_micros() as f64 / divisor) as i64)
}

/// `TimeDelta::FloorToMultiple(interval)`. An infinite value or a zero
/// interval gives the value itself.
pub fn floor_to_multiple(delta: TimeDelta, interval: TimeDelta) -> TimeDelta {
    if delta.is_infinite() || interval == TimeDelta::ZERO {
        return delta;
    }
    let (value, step) = (delta.in_micros(), interval.in_micros());
    let remainder = value.checked_rem(step).unwrap_or(0);
    if value < 0 {
        if remainder == 0 {
            delta
        } else {
            delta - TimeDelta::from_micros(remainder) - magnitude(interval)
        }
    } else {
        delta - TimeDelta::from_micros(remainder)
    }
}

/// `base::Seconds(double)`.
pub fn seconds(value: f64) -> TimeDelta {
    TimeDelta::from_secs_f64(value)
}

/// `base::Milliseconds(int)`.
pub const fn milliseconds(value: i64) -> TimeDelta {
    TimeDelta::from_millis(value)
}

/// `base::Microseconds(int)`.
pub const fn microseconds(value: i64) -> TimeDelta {
    TimeDelta::from_micros(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnitude_and_sign() {
        assert_eq!(magnitude(milliseconds(-5)), milliseconds(5));
        assert_eq!(magnitude(milliseconds(5)), milliseconds(5));
        assert!(is_positive(milliseconds(1)));
        assert!(!is_positive(TimeDelta::ZERO));
        assert!(!is_positive(milliseconds(-1)));
    }

    #[test]
    fn int_div_truncates() {
        assert_eq!(int_div(milliseconds(10), milliseconds(3)), 3);
        assert_eq!(int_div(milliseconds(-10), milliseconds(3)), -3);
        // A zero divisor or an infinite value gives the C++ limits.
        assert_eq!(int_div(milliseconds(10), TimeDelta::ZERO), i64::MAX);
        assert_eq!(int_div(milliseconds(-10), TimeDelta::ZERO), i64::MIN);
        assert_eq!(int_div(TimeDelta::MAX, milliseconds(1)), i64::MAX);
        assert_eq!(int_div(TimeDelta::MIN, milliseconds(1)), i64::MIN);
        assert_eq!(int_div(TimeDelta::ZERO, milliseconds(1)), 0);
    }

    #[test]
    fn floor_to_multiple_rounds_toward_minus_infinity() {
        assert_eq!(
            floor_to_multiple(microseconds(250), microseconds(100)),
            microseconds(200)
        );
        assert_eq!(
            floor_to_multiple(microseconds(-250), microseconds(100)),
            microseconds(-300)
        );
        assert_eq!(
            floor_to_multiple(microseconds(-200), microseconds(100)),
            microseconds(-200)
        );
    }

    #[test]
    fn div_count_and_mul() {
        assert_eq!(div_count(microseconds(7), 2), microseconds(3));
        assert_eq!(div_count(microseconds(7), 0), TimeDelta::ZERO);
        assert_eq!(mul_f64(microseconds(10), 0.55), microseconds(5));
    }
}
