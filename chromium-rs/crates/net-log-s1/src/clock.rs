// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The clock behind `base::TimeTicks::Now()` and `base::Time::Now()`.
//!
//! `chromium-base` has no system clock: its clocks are injected. The NetLog
//! reads the clock on every entry, as the C++ does, so the reading is here.

use chromium_base::time::{Time, TimeDelta, TimeTicks};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static ORIGIN: OnceLock<Instant> = OnceLock::new();

/// `base::TimeTicks::Now()`: monotonic time since the first call in this
/// process. It is one microsecond past the origin, so it is never null.
pub(crate) fn ticks_now() -> TimeTicks {
    let origin = *ORIGIN.get_or_init(Instant::now);
    let micros = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros.saturating_add(1)))
}

/// `base::Time::Now()`: wall-clock time.
pub(crate) fn time_now() -> Time {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_are_not_null_and_do_not_go_back() {
        let first = ticks_now();
        let second = ticks_now();
        assert!(!first.is_null());
        assert!(first <= second);
    }

    #[test]
    fn time_is_after_the_unix_epoch() {
        assert!(time_now() > Time::UNIX_EPOCH);
    }
}
