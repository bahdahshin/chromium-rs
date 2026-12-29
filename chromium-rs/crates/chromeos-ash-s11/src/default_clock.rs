// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::DefaultClock`: the clock of the operating system.
//!
//! This is not a port of a C++ file. `chromium-base` has no system clock, so
//! this module is the stand-in that the operations use by default. Tests give
//! a [`chromium_base::time::TestClock`] instead.

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// The clock of the operating system. The wall clock is read for [`Clock::now`]
/// and a monotonic clock for [`Clock::now_ticks`].
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

fn process_start() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(since_epoch)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_start().elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}
