// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::TimeDelta` operators with a floating-point operand, as functions.
//!
//! chromium-base has the integer operators of `TimeDelta`, but not the ones with
//! `double` or `float`. The C++ `operator*(T)` and `operator/(T)` convert the
//! result to an integer, and [`ratio`] is the `TimeDelta / TimeDelta` that gives a
//! `double`. Float-to-integer conversions here saturate, where C++ leaves
//! out-of-range values undefined.

use chromium_base::time::TimeDelta;

/// `TimeDelta * double`: the microseconds times `factor`, truncated.
pub fn mul_f64(delta: TimeDelta, factor: f64) -> TimeDelta {
    TimeDelta::from_micros((delta.in_micros() as f64 * factor) as i64)
}

/// `TimeDelta * float`. The product is done in `float`, as in C++.
pub fn mul_f32(delta: TimeDelta, factor: f32) -> TimeDelta {
    TimeDelta::from_micros((delta.in_micros() as f32 * factor) as i64)
}

/// `TimeDelta / double`: the microseconds divided by `divisor`, truncated.
pub fn div_f64(delta: TimeDelta, divisor: f64) -> TimeDelta {
    TimeDelta::from_micros((delta.in_micros() as f64 / divisor) as i64)
}

/// `TimeDelta::ToDouble`: infinite values give infinities.
pub fn to_double(delta: TimeDelta) -> f64 {
    if delta.is_infinite() {
        if delta.in_micros() < 0 {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        }
    } else {
        delta.in_micros() as f64
    }
}

/// `TimeDelta / TimeDelta`: floating-point division. Like C++, it is an error
/// (a CHECK) for zero divided by zero, and for infinity divided by infinity.
pub fn ratio(numerator: TimeDelta, denominator: TimeDelta) -> f64 {
    assert!(numerator != TimeDelta::ZERO || denominator != TimeDelta::ZERO);
    assert!(!numerator.is_infinite() || !denominator.is_infinite());
    to_double(numerator) / to_double(denominator)
}
