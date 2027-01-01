// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::TimeTicks::Now()`. `chromium-base` has no clock of its own, so the
//! time is read from `std::time::Instant`, measured from the first call in the
//! process.

use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};

/// `base::TimeTicks::Now()`.
pub(crate) fn time_ticks_now() -> TimeTicks {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    let micros = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}
