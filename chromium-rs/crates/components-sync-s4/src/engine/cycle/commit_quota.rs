// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cycle/commit_quota.h` and `.cc`.

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::clock::SystemClock;

/// Tracks quota for commits with `max_tokens` being also the initial token
/// count. A token is refilled every `refill_interval` if below the maximum token
/// count. Tokens are consumed one by one by `consume_token()` until they reach
/// zero. When having zero tokens, calls to `consume_token()` only reset the
/// refill "timer" (pushing away the next refill to happen after
/// `refill_interval` from now).
///
/// The clock is a parameter, so that tests can move it. The C++ reads
/// `base::TimeTicks::Now()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitQuota<C: Clock = SystemClock> {
    /// Params of the quota.
    max_tokens: i32,
    refill_interval: TimeDelta,
    /// Current state of the quota.
    tokens: i32,
    last_refilled: TimeTicks,
    clock: C,
}

impl CommitQuota<SystemClock> {
    /// Creates a quota that reads the system clock.
    pub fn new(max_tokens: i32, refill_interval: TimeDelta) -> Self {
        Self::with_clock(max_tokens, refill_interval, SystemClock)
    }
}

impl<C: Clock> CommitQuota<C> {
    /// Creates a quota that reads `clock`.
    pub fn with_clock(max_tokens: i32, refill_interval: TimeDelta, clock: C) -> Self {
        debug_assert!(max_tokens > 0);
        debug_assert!(refill_interval > TimeDelta::ZERO);
        let last_refilled = clock.now_ticks();
        Self {
            max_tokens,
            refill_interval,
            tokens: max_tokens,
            last_refilled,
            clock,
        }
    }

    /// Changes the current quota params to the values provided as arguments.
    pub fn set_params(&mut self, new_max_tokens: i32, refill_interval: TimeDelta) {
        debug_assert!(new_max_tokens > 0);
        debug_assert!(refill_interval > TimeDelta::ZERO);
        if self.max_tokens > new_max_tokens {
            // Cap current tokens by the newly lowered `new_max_tokens` count.
            self.tokens = self.tokens.min(new_max_tokens);
        } else if self.max_tokens < new_max_tokens {
            // Raise current tokens by the newly raised `max_tokens` count. This
            // respects the current level of consumed tokens and does not reset
            // the token count to `max_tokens`.
            let additional_tokens = new_max_tokens - self.max_tokens;
            self.tokens = self.tokens.saturating_add(additional_tokens);
        }
        self.max_tokens = new_max_tokens;
        self.refill_interval = refill_interval;
        debug_assert!(self.tokens >= 0);
        debug_assert!(self.tokens <= self.max_tokens);
    }

    /// Returns whether the current token count is greater than zero.
    pub fn has_tokens_available(&mut self) -> bool {
        self.refill_tokens();
        self.tokens > 0
    }

    /// Consumes a token. If the current token count is zero, it only resets the
    /// refill "timer".
    pub fn consume_token(&mut self) {
        self.refill_tokens();
        if self.tokens > 0 {
            self.tokens -= 1;
            return;
        }
        // With no token to consume, push away the next refill time, so that
        // `has_tokens_available()` calls in the next `refill_interval` period
        // return false.
        self.last_refilled = self.clock.now_ticks();
    }

    /// Refills any tokens and updates `last_refilled` if possible.
    fn refill_tokens(&mut self) {
        let since_last_refilled = self.clock.now_ticks() - self.last_refilled;
        // `TimeDelta / TimeDelta` is an integer division of the microseconds.
        // The C++ narrows the count to `int`. Here it saturates instead.
        let Some(periods) = since_last_refilled
            .in_micros()
            .checked_div(self.refill_interval.in_micros())
        else {
            return;
        };
        let new_tokens = i32::try_from(periods).unwrap_or(i32::MAX);
        if new_tokens == 0 {
            return;
        }
        self.tokens = self.tokens.saturating_add(new_tokens).min(self.max_tokens);
        self.last_refilled = self.last_refilled + self.refill_interval.mul(i64::from(new_tokens));
        debug_assert!(self.tokens >= 0);
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TestClock;

    use super::*;

    fn consume_tokens_and_expect_depleted(quota: &mut CommitQuota<TestClock>, mut n: i32) {
        while n > 0 {
            assert!(quota.has_tokens_available());
            quota.consume_token();
            n -= 1;
        }
        assert!(!quota.has_tokens_available());
    }

    fn new_quota(clock: &TestClock) -> CommitQuota<TestClock> {
        CommitQuota::with_clock(2, TimeDelta::from_secs(1), clock.clone())
    }

    #[test]
    fn no_tokens_available_when_depleted() {
        let clock = TestClock::default();
        let mut quota = new_quota(&clock);
        consume_tokens_and_expect_depleted(&mut quota, 2);
    }

    #[test]
    fn tokens_refill() {
        let clock = TestClock::default();
        let mut quota = new_quota(&clock);
        consume_tokens_and_expect_depleted(&mut quota, 2);
        clock.advance(TimeDelta::from_millis(1500));
        consume_tokens_and_expect_depleted(&mut quota, 1);
        clock.advance(TimeDelta::from_millis(501));
        consume_tokens_and_expect_depleted(&mut quota, 1);
    }

    #[test]
    fn tokens_cannot_get_below_zero() {
        let clock = TestClock::default();
        let mut quota = new_quota(&clock);
        consume_tokens_and_expect_depleted(&mut quota, 2);
        // Try to consume another token. This has no effect.
        quota.consume_token();
        // After one second, there is another token available.
        clock.advance(TimeDelta::from_millis(1001));
        consume_tokens_and_expect_depleted(&mut quota, 1);
    }

    #[test]
    fn refill_postponed_when_consuming_at_zero() {
        let clock = TestClock::default();
        let mut quota = new_quota(&clock);
        consume_tokens_and_expect_depleted(&mut quota, 2);
        // After half a second, there are still no tokens.
        clock.advance(TimeDelta::from_millis(501));
        assert!(!quota.has_tokens_available());
        // When consuming with zero tokens, the next refill gets postponed.
        quota.consume_token();
        clock.advance(TimeDelta::from_millis(501));
        assert!(!quota.has_tokens_available());
        clock.advance(TimeDelta::from_millis(501));
        consume_tokens_and_expect_depleted(&mut quota, 1);
    }

    #[test]
    fn tokens_refill_up_to_initial_tokens() {
        let clock = TestClock::default();
        let mut quota = new_quota(&clock);
        consume_tokens_and_expect_depleted(&mut quota, 2);
        clock.advance(TimeDelta::from_millis(3001));
        // Waiting longer does not help: there are still only the initial tokens.
        consume_tokens_and_expect_depleted(&mut quota, 2);
    }

    #[test]
    fn tokens_stay_at_initial_tokens() {
        let clock = TestClock::default();
        let mut quota = new_quota(&clock);
        // The quota is full, waiting has no effect.
        clock.advance(TimeDelta::from_days(1));
        consume_tokens_and_expect_depleted(&mut quota, 2);
        clock.advance(TimeDelta::from_millis(1001));
        // The quota does not fill up faster later on.
        consume_tokens_and_expect_depleted(&mut quota, 1);
    }
}
