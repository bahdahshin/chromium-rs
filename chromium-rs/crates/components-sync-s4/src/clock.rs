// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The system clock that the C++ code gets from `base::Time::Now()` and
//! `base::TimeTicks::Now()`. Code that needs a clock takes a
//! [`chromium_base::time::Clock`], so that tests can use a
//! [`chromium_base::time::TestClock`].

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

/// `base::DefaultClock`: the system clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Time {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(since_epoch) => Time::UNIX_EPOCH + micros_delta(since_epoch.as_micros()),
            Err(before_epoch) => {
                Time::UNIX_EPOCH - micros_delta(before_epoch.duration().as_micros())
            }
        }
    }

    fn now_ticks(&self) -> TimeTicks {
        // The origin is a fixed point in the process, one second before the first
        // call, so that no tick is the null value.
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        let origin = *ORIGIN.get_or_init(Instant::now);
        let elapsed = Instant::now().saturating_duration_since(origin);
        TimeTicks::default() + TimeDelta::from_secs(1) + micros_delta(elapsed.as_micros())
    }
}

fn micros_delta(micros: u128) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
}
