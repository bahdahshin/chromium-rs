// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The real clocks that the C++ reads with `base::Time::Now()` and
//! `base::TimeTicks::Now()`. `chromium-base` has no system clock of its own,
//! so the ported code reads the standard library here.
//!
//! In tests a `TestClock` can take the place of the system clock, for the
//! current thread only, as `TaskEnvironment::MOCK_TIME` does in the C++ tests.

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta, TimeTicks};

static TICKS_ORIGIN: OnceLock<Instant> = OnceLock::new();

#[cfg(test)]
thread_local! {
    static TEST_CLOCK: std::cell::RefCell<Option<chromium_base::time::TestClock>> =
        const { std::cell::RefCell::new(None) };
}

/// Replaces the system clock of the current thread with `clock`, or restores
/// it with `None`.
#[cfg(test)]
pub fn set_test_clock(clock: Option<chromium_base::time::TestClock>) {
    TEST_CLOCK.with(|slot| *slot.borrow_mut() = clock);
}

#[cfg(test)]
fn test_clock() -> Option<chromium_base::time::TestClock> {
    TEST_CLOCK.with(|slot| slot.borrow().clone())
}

/// `base::TimeTicks::Now()`: a monotonic clock, counted from the first call.
pub fn now_ticks() -> TimeTicks {
    #[cfg(test)]
    if let Some(clock) = test_clock() {
        use chromium_base::time::Clock;
        return clock.now_ticks();
    }
    let origin = TICKS_ORIGIN.get_or_init(Instant::now);
    let micros = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

/// `base::Time::Now()`: the wall clock.
pub fn now_time() -> Time {
    #[cfg(test)]
    if let Some(clock) = test_clock() {
        use chromium_base::time::Clock;
        return clock.now();
    }
    let since_unix_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(since_unix_epoch)
}
