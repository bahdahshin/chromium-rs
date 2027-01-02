// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `base::TimeDelta` that this crate uses and that
//! `chromium_base::time::TimeDelta` does not have.

use chromium_base::time::TimeDelta;

/// Methods of `base::TimeDelta` that `chromium_base` lacks.
pub trait TimeDeltaExt: Sized {
    /// `base::TimeDelta::is_zero()`.
    fn is_zero(&self) -> bool;
    /// `base::TimeDelta::is_negative()`.
    fn is_negative(&self) -> bool;
    /// `base::TimeDelta::IntDiv()`: the number of whole `divisor` periods in
    /// `self`. Returns zero when `divisor` is zero, where the C++ divides by
    /// zero.
    fn int_div(self, divisor: TimeDelta) -> i64;
    /// `TimeDelta / n` for an integer `n`. Returns `self` when `n` is zero.
    fn div_int(self, n: i64) -> TimeDelta;
}

impl TimeDeltaExt for TimeDelta {
    fn is_zero(&self) -> bool {
        *self == TimeDelta::ZERO
    }

    fn is_negative(&self) -> bool {
        *self < TimeDelta::ZERO
    }

    fn int_div(self, divisor: TimeDelta) -> i64 {
        let d = divisor.in_micros();
        if d == 0 {
            return 0;
        }
        self.in_micros() / d
    }

    fn div_int(self, n: i64) -> TimeDelta {
        if n == 0 {
            return self;
        }
        TimeDelta::from_micros(self.in_micros() / n)
    }
}
