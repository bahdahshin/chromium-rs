// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-in for the clock of `third_party/webrtc/rtc_base/time_utils.h`:
//! `webrtc::TimeNanos()`, `TimeMicros()`, `TimeMillis()` and
//! `SetClockForTesting()`.
//!
//! The C++ clock is global. Here the override is per thread, so tests that run
//! on different threads do not see each other's clock.

use std::cell::Cell;
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! {
    static FAKE_NANOS: Cell<Option<i64>> = const { Cell::new(None) };
}

/// `webrtc::TimeNanos()`: the fake clock of this thread if one is set, else the
/// system clock.
pub fn time_nanos() -> i64 {
    FAKE_NANOS.with(Cell::get).unwrap_or_else(system_nanos)
}

/// `webrtc::TimeMicros()`.
pub fn time_micros() -> i64 {
    time_nanos() / 1_000
}

/// `webrtc::TimeMillis()`.
pub fn time_millis() -> i64 {
    time_nanos() / 1_000_000
}

fn system_nanos() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_nanos()).ok())
        .unwrap_or(0)
}

/// Makes this thread's clock return `nanos`. The clock goes back to the one it
/// had before when the guard is dropped.
pub fn set_nanos_for_testing(nanos: i64) -> ClockGuard {
    let previous = FAKE_NANOS.with(|clock| clock.replace(Some(nanos)));
    ClockGuard { previous }
}

/// Restores the clock of the thread when it is dropped.
#[must_use]
pub struct ClockGuard {
    previous: Option<i64>,
}

impl Drop for ClockGuard {
    fn drop(&mut self) {
        FAKE_NANOS.with(|clock| clock.set(self.previous));
    }
}
