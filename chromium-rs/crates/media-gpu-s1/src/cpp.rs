// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers that match the C++ standard library's behaviour exactly.
//!
//! `std::clamp`, `std::min` and `std::max` on floats are not the same as Rust's
//! `f32::clamp`, `f32::min` and `f32::max` when a value is NaN or when the
//! bounds are in the wrong order (Rust panics there, C++ does not). These
//! helpers follow the C++ comparisons.

use chromium_base::time::TimeDelta;

/// `std::clamp(value, low, high)`: `low` if `value < low`, `high` if
/// `high < value`, otherwise `value`. The bounds are not checked.
pub(crate) fn clamp_cpp<T: PartialOrd>(value: T, low: T, high: T) -> T {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

/// `std::min(a, b)`.
pub(crate) fn min_cpp<T: PartialOrd>(a: T, b: T) -> T {
    if b < a {
        b
    } else {
        a
    }
}

/// `std::max(a, b)`.
pub(crate) fn max_cpp<T: PartialOrd>(a: T, b: T) -> T {
    if a < b {
        b
    } else {
        a
    }
}

/// `base::TimeDelta::InMillisecondsF()`: the microseconds as a double, divided
/// by 1000.
pub(crate) fn in_milliseconds_f(delta: TimeDelta) -> f64 {
    delta.in_micros() as f64 / 1000.0
}
