// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/backoff_entry.h` and `net/base/backoff_entry.cc`: the
//! randomized exponential back-off for requests to one resource.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::token::{Random, SystemRandom};

/// `net::BackoffEntry::Policy`: the parameters of a back-off policy. Times in
/// milliseconds, as in C++. A value of -1 means no maximum, or never discard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Policy {
    /// Number of initial errors, in sequence, to ignore before back-off.
    pub num_errors_to_ignore: i32,
    /// Initial delay. Either the wait between requests before back-off starts,
    /// or the delay of the first request after back-off starts, depending on
    /// `always_use_initial_delay`.
    pub initial_delay_ms: i64,
    /// Factor by which the waiting time is multiplied.
    pub multiply_factor: f64,
    /// Fuzzing fraction. 0.1 spreads requests between 90% and 100% of the time.
    pub jitter_factor: f64,
    /// Maximum delay, or -1 for no maximum.
    pub maximum_backoff_ms: i64,
    /// Time to keep an entry that has no significant state, or -1 to never
    /// discard it.
    pub entry_lifetime_ms: i64,
    /// If true, the initial delay is used even before `num_errors_to_ignore`
    /// errors are seen.
    pub always_use_initial_delay: bool,
}

/// `net::BackoffEntry`: the state of the back-off for one resource.
///
/// The policy and the clock are borrowed, and must outlive the entry, as in C++.
/// [`BackoffEntry::with_shared_clock`] takes a counted clock instead.
/// Without a clock, the time is read from the system's monotonic clock.
pub struct BackoffEntry<'a> {
    /// The time after which requests are no longer rejected.
    exponential_backoff_release_time: TimeTicks,
    /// Counts request errors. It is decremented on success.
    failure_count: i32,
    policy: &'a Policy,
    clock: EntryClock<'a>,
}

/// The clock of an entry.
enum EntryClock<'a> {
    System,
    Borrowed(&'a dyn Clock),
    Shared(Rc<dyn Clock>),
}

impl<'a> BackoffEntry<'a> {
    /// `BackoffEntry(const Policy* policy)`: uses the system clock.
    pub fn new(policy: &'a Policy) -> Self {
        Self::with_clock(policy, None)
    }

    /// `BackoffEntry(const Policy* policy, const base::TickClock* clock)`. A
    /// `None` clock uses the system clock, as a null `clock` does in C++.
    pub fn with_clock(policy: &'a Policy, clock: Option<&'a dyn Clock>) -> Self {
        Self::with_entry_clock(
            policy,
            clock.map_or(EntryClock::System, EntryClock::Borrowed),
        )
    }

    /// Like [`BackoffEntry::with_clock`], for an entry whose owner cannot lend
    /// it a clock, for example the clock of a task queue.
    pub fn with_shared_clock(policy: &'a Policy, clock: Rc<dyn Clock>) -> Self {
        Self::with_entry_clock(policy, EntryClock::Shared(clock))
    }

    fn with_entry_clock(policy: &'a Policy, clock: EntryClock<'a>) -> Self {
        let mut entry = Self {
            exponential_backoff_release_time: TimeTicks::default(),
            failure_count: 0,
            policy,
            clock,
        };
        entry.reset();
        entry
    }

    /// `InformOfRequest(bool succeeded)`: records a request that failed or
    /// succeeded.
    pub fn inform_of_request(&mut self, succeeded: bool) {
        if !succeeded {
            self.failure_count = self.failure_count.saturating_add(1);
            self.exponential_backoff_release_time = self.calculate_release_time();
        } else {
            // The count decays slowly instead of being reset, so that successes
            // interleaved with many failures keep the back-off stable.
            if self.failure_count > 0 {
                self.failure_count -= 1;
            }
            // The release time is not cut to now, so that a release time set by
            // `set_custom_release_time`, and the horizon of other in-flight
            // requests, are kept.
            let mut delay = TimeDelta::ZERO;
            if self.policy.always_use_initial_delay {
                delay = TimeDelta::from_millis(self.policy.initial_delay_ms);
            }
            self.exponential_backoff_release_time = std::cmp::max(
                self.get_time_ticks_now() + delay,
                self.exponential_backoff_release_time,
            );
        }
    }

    /// `ShouldRejectRequest()`: true if a request must wait at the present time.
    pub fn should_reject_request(&self) -> bool {
        self.exponential_backoff_release_time > self.get_time_ticks_now()
    }

    /// `GetReleaseTime()`: the absolute time after which requests are accepted.
    pub fn get_release_time(&self) -> TimeTicks {
        self.exponential_backoff_release_time
    }

    /// `GetTimeUntilRelease()`: zero if the release time is in the past.
    pub fn get_time_until_release(&self) -> TimeDelta {
        let now = self.get_time_ticks_now();
        if self.exponential_backoff_release_time <= now {
            return TimeDelta::ZERO;
        }
        self.exponential_backoff_release_time - now
    }

    /// `BackoffDurationToReleaseTime(base::TimeDelta)`: adds the duration to
    /// now, limited by `maximum_backoff_ms`. Overflow saturates to the largest
    /// value, as in C++.
    pub fn backoff_duration_to_release_time(&self, backoff_duration: TimeDelta) -> TimeTicks {
        let now_us = self.get_time_ticks_now().since_origin().in_micros();
        // Each step saturates to i64::MAX on overflow, as the CheckedNumeric
        // values of C++ do.
        let calculated_release_time_us = backoff_duration
            .in_micros()
            .checked_add(now_us)
            .unwrap_or(i64::MAX);
        let maximum_release_time_us = if self.policy.maximum_backoff_ms >= 0 {
            self.policy
                .maximum_backoff_ms
                .checked_mul(1000)
                .and_then(|us| us.checked_add(now_us))
                .unwrap_or(i64::MAX)
        } else {
            i64::MAX
        };
        let release_time_us = calculated_release_time_us.min(maximum_release_time_us);
        TimeTicks::from_origin(TimeDelta::from_micros(release_time_us))
    }

    /// `SetCustomReleaseTime(const base::TimeTicks&)`: rejects requests until
    /// the given time, for example for a Retry-After header.
    pub fn set_custom_release_time(&mut self, release_time: TimeTicks) {
        self.exponential_backoff_release_time = release_time;
    }

    /// `CanDiscard()`: true if the entry has no significant state and has been
    /// unused for the entry lifetime.
    pub fn can_discard(&self) -> bool {
        if self.policy.entry_lifetime_ms == -1 {
            return false;
        }
        let now = self.get_time_ticks_now();
        let unused_since_ms = (now - self.exponential_backoff_release_time).in_millis();
        // The release time is in the future, so this entry is managing it.
        if unused_since_ms < 0 {
            return false;
        }
        if self.failure_count > 0 {
            // Failures are kept until the maximum back-off has passed, since
            // further failures can add to the back-off.
            return unused_since_ms
                >= std::cmp::max(
                    self.policy.maximum_backoff_ms,
                    self.policy.entry_lifetime_ms,
                );
        }
        unused_since_ms >= self.policy.entry_lifetime_ms
    }

    /// `Reset()`: returns the entry to the state of a new one.
    pub fn reset(&mut self) {
        self.failure_count = 0;
        // The release time goes back to the null time, as in C++. The effect is
        // the same as the current time: requests are not rejected.
        self.exponential_backoff_release_time = TimeTicks::default();
    }

    /// `failure_count()`: the number of failures of this entry.
    pub fn failure_count(&self) -> i32 {
        self.failure_count
    }

    /// `GetTimeTicksNow()`: the clock's time, or the system time without a clock.
    pub fn get_time_ticks_now(&self) -> TimeTicks {
        match &self.clock {
            EntryClock::System => system_time_ticks_now(),
            EntryClock::Borrowed(clock) => clock.now_ticks(),
            EntryClock::Shared(clock) => clock.now_ticks(),
        }
    }

    /// `CalculateReleaseTime()`: the release time after a failure. The delay is
    /// `initial * multiply^(n - 1) * Uniform(1 - jitter, 1]`, where n is the
    /// effective failure count.
    fn calculate_release_time(&self) -> TimeTicks {
        let mut effective_failure_count = self
            .failure_count
            .saturating_sub(self.policy.num_errors_to_ignore)
            .max(0);
        // With always_use_initial_delay, the count is one more than without.
        if self.policy.always_use_initial_delay {
            effective_failure_count = effective_failure_count.saturating_add(1);
        }
        if effective_failure_count == 0 {
            // Never reduce a release time that was set before, for example by a
            // Retry-After header.
            return std::cmp::max(
                self.get_time_ticks_now(),
                self.exponential_backoff_release_time,
            );
        }
        // An infinite or NaN delay is handled below, as the C++ CheckedNumeric
        // does.
        let mut delay_ms = self.policy.initial_delay_ms as f64;
        delay_ms *= self
            .policy
            .multiply_factor
            .powf(f64::from(effective_failure_count - 1));
        delay_ms -= SystemRandom.double() * self.policy.jitter_factor * delay_ms;

        // Overflow is checked in microseconds, the internal unit of TimeTicks.
        // A value that does not fit, or NaN, is the largest int64, as the
        // ValueOrDefault of C++ gives.
        let rounded = delay_ms + 0.5;
        let backoff_duration_us = if rounded.is_finite()
            && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&rounded)
        {
            (rounded as i64).checked_mul(1000).unwrap_or(i64::MAX)
        } else {
            i64::MAX
        };
        let backoff_duration = TimeDelta::from_micros(backoff_duration_us);

        let release_time = self.backoff_duration_to_release_time(backoff_duration);
        // Never reduce a release time that was set before.
        std::cmp::max(release_time, self.exponential_backoff_release_time)
    }
}

/// `base::TimeTicks::Now()`: the time since the first call in this process,
/// which is monotonic. The C++ value is the system uptime, which has no meaning
/// here.
fn system_time_ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A clock whose ticks only move when the test sets them.
    struct TestTickClock {
        now_ticks: Cell<TimeTicks>,
    }

    impl TestTickClock {
        fn new() -> Self {
            Self {
                now_ticks: Cell::new(TimeTicks::default()),
            }
        }
        fn set_now(&self, now: TimeTicks) {
            self.now_ticks.set(now);
        }
        fn now(&self) -> TimeTicks {
            self.now_ticks.get()
        }
    }

    impl Clock for TestTickClock {
        fn now(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::UNIX_EPOCH
        }
        fn now_ticks(&self) -> TimeTicks {
            self.now_ticks.get()
        }
    }

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    fn days(n: i64) -> TimeDelta {
        TimeDelta::from_days(n)
    }

    fn base_policy() -> Policy {
        Policy {
            num_errors_to_ignore: 0,
            initial_delay_ms: 1000,
            multiply_factor: 2.0,
            jitter_factor: 0.0,
            maximum_backoff_ms: 20000,
            entry_lifetime_ms: 2000,
            always_use_initial_delay: false,
        }
    }

    #[test]
    fn base_test() {
        let clock = TestTickClock::new();
        let policy = base_policy();
        let mut entry = BackoffEntry::with_clock(&policy, Some(&clock));
        assert!(!entry.should_reject_request());
        assert_eq!(TimeDelta::ZERO, entry.get_time_until_release());
        entry.inform_of_request(false);
        assert!(entry.should_reject_request());
        assert_eq!(ms(1000), entry.get_time_until_release());
    }

    #[test]
    fn can_discard_never_expires() {
        let policy = Policy {
            entry_lifetime_ms: -1,
            ..base_policy()
        };
        let clock = TestTickClock::new();
        let entry = BackoffEntry::with_clock(&policy, Some(&clock));
        assert!(!entry.can_discard());
        clock.set_now(TimeTicks::default() + days(100));
        assert!(!entry.can_discard());
    }

    #[test]
    fn can_discard() {
        let policy = base_policy();
        let clock = TestTickClock::new();
        let mut entry = BackoffEntry::with_clock(&policy, Some(&clock));
        // The lifetime is not zero, so the entry cannot be discarded yet.
        assert!(!entry.can_discard());
        // The entry is being used.
        entry.inform_of_request(false);
        assert!(!entry.can_discard());
        // There are errors, but the entry can time out.
        clock.set_now(entry.get_release_time() + ms(1));
        assert!(!entry.can_discard());
        clock.set_now(entry.get_release_time() + ms(policy.maximum_backoff_ms + 1));
        assert!(entry.can_discard());
        // No errors: only the lifetime matters.
        clock.set_now(entry.get_release_time() + ms(policy.entry_lifetime_ms - 1));
        entry.inform_of_request(true);
        assert!(!entry.can_discard());
        clock.set_now(entry.get_release_time() + ms(policy.entry_lifetime_ms));
        assert!(entry.can_discard());
    }

    #[test]
    fn can_discard_always_delay() {
        let policy = Policy {
            always_use_initial_delay: true,
            entry_lifetime_ms: 0,
            ..base_policy()
        };
        let clock = TestTickClock::new();
        let mut entry = BackoffEntry::with_clock(&policy, Some(&clock));
        clock.set_now(entry.get_release_time() + ms(2000));
        assert!(entry.can_discard());
        // Even with no failures, the initial delay must pass before a discard.
        entry.inform_of_request(true);
        assert!(!entry.can_discard());
        clock.set_now(entry.get_release_time() + ms(1000));
        assert!(entry.can_discard());
    }

    #[test]
    fn can_discard_not_stored() {
        let policy = Policy {
            entry_lifetime_ms: 0,
            ..base_policy()
        };
        let clock = TestTickClock::new();
        let entry = BackoffEntry::with_clock(&policy, Some(&clock));
        assert!(entry.can_discard());
    }

    #[test]
    fn should_ignore_first_two() {
        let policy = Policy {
            num_errors_to_ignore: 2,
            ..base_policy()
        };
        let mut entry = BackoffEntry::new(&policy);
        entry.inform_of_request(false);
        assert!(!entry.should_reject_request());
        entry.inform_of_request(false);
        assert!(!entry.should_reject_request());
        entry.inform_of_request(false);
        assert!(entry.should_reject_request());
    }

    #[test]
    fn release_time_calculation() {
        let policy = base_policy();
        let clock = TestTickClock::new();
        let mut entry = BackoffEntry::with_clock(&policy, Some(&clock));
        // With no errors, the release time is now.
        assert_eq!(clock.now(), entry.get_release_time());
        entry.inform_of_request(false);
        assert_eq!(clock.now() + ms(1000), entry.get_release_time());
        assert_eq!(ms(1000), entry.get_time_until_release());
        entry.inform_of_request(false);
        assert_eq!(clock.now() + ms(2000), entry.get_release_time());
        assert_eq!(ms(2000), entry.get_time_until_release());
        entry.inform_of_request(false);
        assert_eq!(clock.now() + ms(4000), entry.get_release_time());
        assert_eq!(ms(4000), entry.get_time_until_release());
        // Six errors: the delay does not pass the maximum.
        entry.inform_of_request(false);
        entry.inform_of_request(false);
        entry.inform_of_request(false);
        assert_eq!(clock.now() + ms(20000), entry.get_release_time());
    }

    #[test]
    fn release_time_calculation_always_delay() {
        let policy = Policy {
            always_use_initial_delay: true,
            num_errors_to_ignore: 2,
            ..base_policy()
        };
        let clock = TestTickClock::new();
        let mut entry = BackoffEntry::with_clock(&policy, Some(&clock));
        assert_eq!(TimeDelta::ZERO, entry.get_time_until_release());
        entry.inform_of_request(false);
        assert_eq!(ms(1000), entry.get_time_until_release());
        entry.inform_of_request(false);
        assert_eq!(ms(1000), entry.get_time_until_release());
        // The third error starts the exponential back-off.
        entry.inform_of_request(false);
        assert_eq!(ms(2000), entry.get_time_until_release());
        entry.inform_of_request(false);
        assert_eq!(ms(4000), entry.get_time_until_release());
        // Eight errors: the delay does not pass the maximum.
        entry.inform_of_request(false);
        entry.inform_of_request(false);
        entry.inform_of_request(false);
        entry.inform_of_request(false);
        assert_eq!(ms(20000), entry.get_time_until_release());
    }

    #[test]
    fn release_time_calculation_with_jitter() {
        for _ in 0..10 {
            let policy = Policy {
                jitter_factor: 0.2,
                ..base_policy()
            };
            let clock = TestTickClock::new();
            let mut entry = BackoffEntry::with_clock(&policy, Some(&clock));
            entry.inform_of_request(false);
            entry.inform_of_request(false);
            entry.inform_of_request(false);
            let result = entry.get_release_time();
            assert!(clock.now() + ms(3200) <= result);
            assert!(clock.now() + ms(4000) >= result);
        }
    }

    #[test]
    fn failure_then_success() {
        let policy = base_policy();
        let clock = TestTickClock::new();
        let mut entry = BackoffEntry::with_clock(&policy, Some(&clock));
        // One failure establishes the horizon.
        entry.inform_of_request(false);
        let release_time = entry.get_release_time();
        assert_eq!(TimeTicks::default() + ms(1000), release_time);
        // A success does not move the release time past the horizon.
        clock.set_now(release_time - ms(200));
        entry.inform_of_request(true);
        assert_eq!(release_time, entry.get_release_time());
        // A failure, with the count back at one.
        entry.inform_of_request(false);
        assert_eq!(release_time + ms(800), entry.get_release_time());
    }

    #[test]
    fn failure_then_success_always_delay() {
        let policy = Policy {
            always_use_initial_delay: true,
            num_errors_to_ignore: 1,
            ..base_policy()
        };
        let clock = TestTickClock::new();
        let mut entry = BackoffEntry::with_clock(&policy, Some(&clock));
        entry.inform_of_request(false);
        assert_eq!(ms(1000), entry.get_time_until_release());
        entry.inform_of_request(false);
        assert_eq!(ms(2000), entry.get_time_until_release());
        clock.set_now(entry.get_release_time() + ms(2000));
        // A success goes back to the original delay.
        entry.inform_of_request(true);
        assert_eq!(ms(1000), entry.get_time_until_release());
        // The count reaches two again, so the delay grows once more.
        entry.inform_of_request(false);
        assert_eq!(ms(2000), entry.get_time_until_release());
    }

    #[test]
    fn retain_custom_horizon() {
        let policy = base_policy();
        let clock = TestTickClock::new();
        let mut custom = BackoffEntry::with_clock(&policy, Some(&clock));
        let custom_horizon = TimeTicks::default() + days(3);
        custom.set_custom_release_time(custom_horizon);
        custom.inform_of_request(false);
        custom.inform_of_request(true);
        clock.set_now(TimeTicks::default() + days(2));
        custom.inform_of_request(false);
        custom.inform_of_request(true);
        assert_eq!(custom_horizon, custom.get_release_time());
        // At or past the custom horizon, the back-off is normal again.
        clock.set_now(TimeTicks::default() + days(3));
        custom.inform_of_request(false);
        assert_eq!(
            TimeTicks::default() + days(3) + ms(1000),
            custom.get_release_time()
        );
    }

    #[test]
    fn retain_custom_horizon_when_initial_errors_ignored() {
        // Regression test for a bug found in review.
        let policy = Policy {
            num_errors_to_ignore: 1,
            ..base_policy()
        };
        let clock = TestTickClock::new();
        let mut custom = BackoffEntry::with_clock(&policy, Some(&clock));
        let custom_horizon = TimeTicks::default() + days(3);
        custom.set_custom_release_time(custom_horizon);
        // This failure must not reset the horizon.
        custom.inform_of_request(false);
        assert_eq!(custom_horizon, custom.get_release_time());
    }

    #[test]
    fn overflow_protection() {
        let policy = Policy {
            multiply_factor: 256.0,
            ..base_policy()
        };
        let clock = TestTickClock::new();
        let mut custom = BackoffEntry::with_clock(&policy, Some(&clock));
        // 129 failures use more than 11 bits of exponent: 2^(8 * 128) is 2^1024.
        for _ in 0..129 {
            clock.set_now(clock.now() + custom.get_time_until_release());
            custom.inform_of_request(false);
            assert!(custom.should_reject_request());
        }
        // The maximum delay is still respected.
        assert_eq!(20000, custom.get_time_until_release().in_millis());
    }

    #[test]
    fn reset_and_failure_count() {
        let policy = base_policy();
        let clock = TestTickClock::new();
        let mut entry = BackoffEntry::with_clock(&policy, Some(&clock));
        entry.inform_of_request(false);
        entry.inform_of_request(false);
        assert_eq!(2, entry.failure_count());
        entry.reset();
        assert_eq!(0, entry.failure_count());
        assert!(!entry.should_reject_request());
    }
}
