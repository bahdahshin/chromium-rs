// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/renderer/modules/xr/average_timer.h` and `.cc`.
//!
//! `base::TimeTicks::Now()` is `ProcessTimeOverrideCoordinator::current_ticks`
//! of `third-party-blink-s5`, which returns the overridden clock when one is
//! set and the real monotonic clock otherwise.

use chromium_base::time::{TimeDelta, TimeTicks};
use third_party_blink_s5::process_time_override_coordinator::ProcessTimeOverrideCoordinator;

/// `blink::AverageTimer`: the average time of the runs that were timed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AverageTimer {
    /// The time when the timer was started.
    start: TimeTicks,
    /// The total time spent in the timer.
    total_time: TimeDelta,
    /// The number of times the timer was stopped or collected.
    size: i32,
}

impl AverageTimer {
    /// `StartTimer`.
    pub fn start_timer(&mut self) {
        self.start = ProcessTimeOverrideCoordinator::current_ticks();
    }

    /// `StopTimer`. The count wraps, as an `int` of the C++ would overflow.
    pub fn stop_timer(&mut self) {
        self.total_time += ProcessTimeOverrideCoordinator::current_ticks() - self.start;
        self.size = self.size.wrapping_add(1);
    }

    /// `TakeAverageMicroseconds`: the average of the runs since the last call,
    /// or zero if there were none. It starts a new average.
    pub fn take_average_microseconds(&mut self) -> TimeDelta {
        let average = if self.size == 0 {
            TimeDelta::default()
        } else {
            // Integer division truncates toward zero, as the C++ `TimeDelta / int` does.
            TimeDelta::from_micros(
                self.total_time
                    .in_micros()
                    .wrapping_div(i64::from(self.size)),
            )
        };
        self.total_time = TimeDelta::default();
        self.size = 0;
        average
    }
}
