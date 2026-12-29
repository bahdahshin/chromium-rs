// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Time arithmetic that the C++ `base::TimeDelta` has and `chromium-base`
//! does not.

use chromium_base::time::TimeDelta;

/// `TimeDelta * double`: the product of the microseconds, truncated towards
/// zero.
pub(crate) fn mul_f64(delta: TimeDelta, factor: f64) -> TimeDelta {
    TimeDelta::from_micros((delta.in_micros() as f64 * factor) as i64)
}
