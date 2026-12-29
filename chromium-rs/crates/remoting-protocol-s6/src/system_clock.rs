// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The clock of the process. It stands for `base::Time::Now()` and
//! `base::TimeTicks::Now()`, which the C++ calls directly.
//!
//! Dispatchers take a [`Clock`] so that tests can move time, as
//! `base::TestMockTimeTaskRunner` does in the C++ tests.

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// The monotonic origin of [`SystemClock`]: the first time it was read.
fn ticks_origin() -> Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    *ORIGIN.get_or_init(Instant::now)
}

/// Converts a duration to microseconds, saturating at `i64::MAX`.
fn micros_saturating(duration: std::time::Duration) -> i64 {
    i64::try_from(duration.as_micros()).unwrap_or(i64::MAX)
}

/// The real clock. `now_ticks()` counts from the first time the clock was
/// read in this process, so its values are small, unlike the C++ values
/// since boot. Only differences between values are meaningful.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(micros_saturating)
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(since_epoch)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = micros_saturating(Instant::now().duration_since(ticks_origin()));
        TimeTicks::from_origin(TimeDelta::from_micros(elapsed))
    }
}
