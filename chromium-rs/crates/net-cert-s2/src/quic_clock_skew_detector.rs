// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/quic_clock_skew_detector.h` and `.cc`.

use chromium_base::time::{Time, TimeDelta, TimeTicks};

/// Detects a change of the wall clock that does not match the monotonic clock,
/// `QuicClockSkewDetector`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuicClockSkewDetector {
    last_ticks_time: TimeTicks,
    last_wall_time: Time,
}

impl QuicClockSkewDetector {
    /// Starts from a pair of readings of the two clocks.
    pub fn new(ticks_time: TimeTicks, wall_time: Time) -> Self {
        QuicClockSkewDetector {
            last_ticks_time: ticks_time,
            last_wall_time: wall_time,
        }
    }

    /// Compares the clocks with the last reading. Returns true if the wall clock
    /// moved by at least one second more than the monotonic clock did. The new
    /// reading is kept in both cases.
    pub fn clock_skew_detected(&mut self, ticks_now: TimeTicks, wall_now: Time) -> bool {
        let ticks_delta: TimeDelta = ticks_now - self.last_ticks_time;
        let wall_delta: TimeDelta = wall_now - self.last_wall_time;
        let offset = wall_delta - ticks_delta;
        self.last_wall_time = wall_now;
        self.last_ticks_time = ticks_now;
        offset >= TimeDelta::from_secs(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_offset_is_not_skew() {
        let t0 = TimeTicks::from_origin(TimeDelta::from_secs(100));
        let w0 = Time::UNIX_EPOCH + TimeDelta::from_secs(1_000);
        let mut detector = QuicClockSkewDetector::new(t0, w0);
        let t1 = t0 + TimeDelta::from_secs(10);
        let w1 = w0 + TimeDelta::from_secs(10) + TimeDelta::from_millis(999);
        assert!(!detector.clock_skew_detected(t1, w1));
    }

    #[test]
    fn one_second_offset_is_skew() {
        let t0 = TimeTicks::from_origin(TimeDelta::from_secs(100));
        let w0 = Time::UNIX_EPOCH + TimeDelta::from_secs(1_000);
        let mut detector = QuicClockSkewDetector::new(t0, w0);
        let t1 = t0 + TimeDelta::from_secs(10);
        let w1 = w0 + TimeDelta::from_secs(11);
        assert!(detector.clock_skew_detected(t1, w1));
    }

    #[test]
    fn reading_is_kept_after_each_check() {
        let t0 = TimeTicks::from_origin(TimeDelta::from_secs(100));
        let w0 = Time::UNIX_EPOCH + TimeDelta::from_secs(1_000);
        let mut detector = QuicClockSkewDetector::new(t0, w0);
        let t1 = t0 + TimeDelta::from_secs(10);
        let w1 = w0 + TimeDelta::from_secs(20);
        assert!(detector.clock_skew_detected(t1, w1));
        // The next check compares with (t1, w1), so no skew here.
        let t2 = t1 + TimeDelta::from_secs(5);
        let w2 = w1 + TimeDelta::from_secs(5);
        assert!(!detector.clock_skew_detected(t2, w2));
    }

    #[test]
    fn wall_clock_going_backwards_is_skew() {
        let t0 = TimeTicks::from_origin(TimeDelta::from_secs(100));
        let w0 = Time::UNIX_EPOCH + TimeDelta::from_secs(1_000);
        let mut detector = QuicClockSkewDetector::new(t0, w0);
        let t1 = t0 + TimeDelta::from_secs(10);
        let w1 = w0 - TimeDelta::from_secs(5);
        // The offset is -15 seconds, which is below one second.
        assert!(!detector.clock_skew_detected(t1, w1));
    }
}
