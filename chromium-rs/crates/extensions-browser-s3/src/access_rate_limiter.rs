// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/api/feedback_private/access_rate_limiter.{h,cc}`.

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// Keeps track of how frequently a resource may be accessed. It uses a
/// rechargeable time counter: each successful access deducts `recharge_period`
/// from the counter, and the counter is charged as time passes, up to
/// `recharge_period * max_num_accesses`.
///
/// The counter starts at the maximum, so `max_num_accesses` accesses can be
/// made at once. A `recharge_period` of zero allows unlimited accesses.
pub struct AccessRateLimiter<'a> {
    // Can only accrue up to this many available accesses.
    max_num_accesses: usize,
    // Time when `attempt_access` was last called.
    last_access_time: TimeTicks,
    // The time it takes to accumulate one extra available access.
    recharge_period: TimeDelta,
    // Keeps track of how many available accesses there are.
    counter: TimeDelta,
    // The clock for keeping track of access times. Not owned.
    tick_clock: &'a dyn Clock,
}

/// `recharge_period * count`, as C++ `TimeDelta * int64` does: the product is
/// saturated to the range of `TimeDelta`.
fn multiply(delta: TimeDelta, count: usize) -> TimeDelta {
    delta.mul(i64::try_from(count).unwrap_or(i64::MAX))
}

impl<'a> AccessRateLimiter<'a> {
    pub fn new(
        max_num_accesses: usize,
        recharge_period: TimeDelta,
        tick_clock: &'a dyn Clock,
    ) -> Self {
        Self {
            max_num_accesses,
            last_access_time: TimeTicks::default(),
            recharge_period,
            counter: multiply(recharge_period, max_num_accesses),
            tick_clock,
        }
    }

    /// Attempts to access the resource. Updates the counter by the time that
    /// has passed since the last attempt.
    ///
    /// Returns `true` and deducts `recharge_period` when the counter has at
    /// least that much. Returns `false` otherwise.
    pub fn attempt_access(&mut self) -> bool {
        // If the recharge period is zero, access is unlimited.
        if self.recharge_period == TimeDelta::ZERO {
            return true;
        }

        // First, attempt to recharge.
        let now = self.tick_clock.now_ticks();
        if !self.last_access_time.is_null() {
            self.counter += now - self.last_access_time;
        }
        self.last_access_time = now;
        let maximum = multiply(self.recharge_period, self.max_num_accesses);
        if self.counter > maximum {
            self.counter = maximum;
        }

        // Is an immediate access available?
        if self.counter < self.recharge_period {
            return false;
        }
        self.counter -= self.recharge_period;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    // The example in the header: three accesses at once, then one access per
    // 100 ms.
    #[test]
    fn allows_the_burst_and_then_recharges() {
        let clock = TestClock::default();
        let mut limiter = AccessRateLimiter::new(3, TimeDelta::from_millis(100), &clock);
        assert!(limiter.attempt_access());
        assert!(limiter.attempt_access());
        assert!(limiter.attempt_access());
        // Any further access within the next 100 ms fails.
        assert!(!limiter.attempt_access());
        clock.advance(TimeDelta::from_millis(100));
        assert!(limiter.attempt_access());
        assert!(!limiter.attempt_access());
        // After 200 ms one access is available now, and one more later.
        clock.advance(TimeDelta::from_millis(200));
        assert!(limiter.attempt_access());
        clock.advance(TimeDelta::from_millis(100));
        // The meter has charged enough for two more accesses.
        assert!(limiter.attempt_access());
        assert!(limiter.attempt_access());
        assert!(!limiter.attempt_access());
    }

    #[test]
    fn partial_charges_add_up() {
        let clock = TestClock::default();
        let mut limiter = AccessRateLimiter::new(1, TimeDelta::from_millis(100), &clock);
        assert!(limiter.attempt_access());
        clock.advance(TimeDelta::from_millis(50));
        assert!(!limiter.attempt_access());
        clock.advance(TimeDelta::from_millis(50));
        assert!(limiter.attempt_access());
    }

    #[test]
    fn zero_recharge_period_is_unlimited() {
        let clock = TestClock::default();
        let mut limiter = AccessRateLimiter::new(0, TimeDelta::ZERO, &clock);
        for _ in 0..10 {
            assert!(limiter.attempt_access());
        }
    }

    #[test]
    fn zero_accesses_never_succeeds_after_the_first_attempt() {
        // The counter starts at zero, so nothing is available until time
        // passes.
        let clock = TestClock::default();
        let mut limiter = AccessRateLimiter::new(0, TimeDelta::from_millis(100), &clock);
        assert!(!limiter.attempt_access());
        clock.advance(TimeDelta::from_millis(1000));
        assert!(!limiter.attempt_access());
    }
}
