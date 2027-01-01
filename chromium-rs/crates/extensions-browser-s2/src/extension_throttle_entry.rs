// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/renderer/extension_throttle_entry.h` and `.cc`: the
//! throttling state of one URL, with a sliding window and an exponential
//! back-off.
//!
//! The back-off state is `net::BackoffEntry` from `net-base-s3`. That type
//! borrows its policy, so this entry borrows it too: the default constructor
//! uses a static default policy, and [`ExtensionThrottleEntry::with_backoff_policy`]
//! takes the policy from the caller. Both clocks are the system monotonic
//! clock of the back-off entry, as in C++.
//!
//! The C++ virtual methods `ImplGetTimeNow` and `GetBackoffEntry` are plain
//! methods here, because Rust has no overriding in the tests of this slice.

use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use net_base_s3::backoff_entry::{BackoffEntry, Policy};

/// The DCHECKs of the C++ constructor that takes a policy.
fn check_policy(backoff_policy: &Policy) {
    debug_assert!(backoff_policy.initial_delay_ms >= 0);
    debug_assert!(backoff_policy.multiply_factor > 0.0);
    debug_assert!(backoff_policy.jitter_factor >= 0.0);
    debug_assert!(backoff_policy.jitter_factor < 1.0);
    debug_assert!(backoff_policy.maximum_backoff_ms >= 0);
}

/// The policy of the default constructor: `Initialize()` sets these values.
static DEFAULT_BACKOFF_POLICY: Policy = Policy {
    num_errors_to_ignore: 2,
    initial_delay_ms: 700,
    multiply_factor: 1.4,
    jitter_factor: 0.4,
    maximum_backoff_ms: 15 * 60 * 1000,
    entry_lifetime_ms: 2 * 60 * 1000,
    always_use_initial_delay: false,
};

/// `ExtensionThrottleEntry`: the throttling state for one URL.
pub struct ExtensionThrottleEntry<'a> {
    /// Timestamp calculated by the sliding window algorithm for when we advise
    /// clients the next request should be made, at the earliest. Advisory only,
    /// not used to deny requests.
    sliding_window_release_time: TimeTicks,
    /// A list of the recent send events. We use them to decide whether there
    /// are too many requests sent in sliding window.
    send_log: VecDeque<TimeTicks>,
    /// The sliding window period.
    sliding_window_period: TimeDelta,
    /// The maximum number of requests allowed in the sliding window period.
    max_send_threshold: i32,
    /// True if `disable_backoff_throttling` has been called on this object.
    is_backoff_disabled: bool,
    /// Access it through `get_backoff_entry` to allow a unit test seam.
    backoff_entry: BackoffEntry<'a>,
    /// Canonicalized URL string that this entry is for; used for logging only.
    url_id: Vec<u8>,
}

impl<'a> ExtensionThrottleEntry<'a> {
    /// Sliding window period, in milliseconds.
    pub const DEFAULT_SLIDING_WINDOW_PERIOD_MS: i32 = 2000;
    /// Maximum number of requests allowed in sliding window period.
    pub const DEFAULT_MAX_SEND_THRESHOLD: i32 = 20;
    /// Number of initial errors to ignore before starting exponential back-off.
    pub const DEFAULT_NUM_ERRORS_TO_IGNORE: i32 = 2;
    /// Initial delay for exponential back-off, in milliseconds.
    pub const DEFAULT_INITIAL_DELAY_MS: i32 = 700;
    /// Factor by which the waiting time will be multiplied.
    pub const DEFAULT_MULTIPLY_FACTOR: f64 = 1.4;
    /// Fuzzing percentage. 10% spreads requests randomly between 90%-100% of
    /// the calculated time.
    pub const DEFAULT_JITTER_FACTOR: f64 = 0.4;
    /// Maximum amount of time we are willing to delay our request, in
    /// milliseconds.
    pub const DEFAULT_MAXIMUM_BACKOFF_MS: i32 = 15 * 60 * 1000;
    /// Time after which the entry is considered outdated, in milliseconds.
    pub const DEFAULT_ENTRY_LIFETIME_MS: i32 = 2 * 60 * 1000;

    /// `ExtensionThrottleEntry(const std::string& url_id)`: the entry with the
    /// default back-off policy, which is static.
    pub fn new(url_id: &[u8]) -> ExtensionThrottleEntry<'static> {
        ExtensionThrottleEntry::make(url_id, BackoffEntry::new(&DEFAULT_BACKOFF_POLICY))
    }

    /// `ExtensionThrottleEntry(url_id, backoff_policy)`. The life span of the
    /// entry is infinite, and the number of initial errors to ignore is the
    /// policy's. It is only used by unit tests in C++.
    pub fn with_backoff_policy(url_id: &[u8], backoff_policy: &'a Policy) -> Self {
        check_policy(backoff_policy);
        Self::make(url_id, BackoffEntry::new(backoff_policy))
    }

    /// `ExtensionThrottleEntry(url_id, backoff_policy)` with the clock of the
    /// back-off entry set to `clock`. The C++ unit tests replace the clock of
    /// the entry by overriding `ImplGetTimeNow` and `GetBackoffEntry`; here the
    /// clock is a parameter, and both times of the entry read it.
    pub fn with_backoff_policy_and_clock(
        url_id: &[u8],
        backoff_policy: &'a Policy,
        clock: Rc<dyn Clock>,
    ) -> Self {
        check_policy(backoff_policy);
        Self::make(
            url_id,
            BackoffEntry::with_shared_clock(backoff_policy, clock),
        )
    }

    /// The common part of the constructors. The sliding window values are the
    /// defaults, as in the C++ initializer lists. The release time is the
    /// clock's now, which `Initialize()` sets.
    fn make(url_id: &[u8], backoff_entry: BackoffEntry<'a>) -> Self {
        let now = backoff_entry.get_time_ticks_now();
        Self {
            sliding_window_release_time: now,
            send_log: VecDeque::new(),
            sliding_window_period: TimeDelta::from_millis(i64::from(
                Self::DEFAULT_SLIDING_WINDOW_PERIOD_MS,
            )),
            max_send_threshold: Self::DEFAULT_MAX_SEND_THRESHOLD,
            is_backoff_disabled: false,
            backoff_entry,
            url_id: url_id.to_vec(),
        }
    }

    /// `IsEntryOutdated()`: used by the manager, returns true if the entry
    /// needs to be garbage collected.
    pub fn is_entry_outdated(&self) -> bool {
        // If there are send events in the sliding window period, we still need
        // this entry.
        if let Some(&last) = self.send_log.back() {
            if last + self.sliding_window_period > self.impl_get_time_now() {
                return false;
            }
        }
        self.get_backoff_entry().can_discard()
    }

    /// `DisableBackoffThrottling()`: causes this entry to never reject requests
    /// due to back-off.
    pub fn disable_backoff_throttling(&mut self) {
        self.is_backoff_disabled = true;
    }

    /// `ShouldRejectRequest()`: returns true when we have encountered server
    /// errors and are doing exponential back-off.
    pub fn should_reject_request(&self) -> bool {
        if self.is_backoff_disabled {
            return false;
        }
        self.get_backoff_entry().should_reject_request()
    }

    /// `ReserveSendingTimeForNextRequest(earliest_time)`: calculates a
    /// recommended sending time for the next request and reserves it. The
    /// sending time is not earlier than the current exponential back-off
    /// release time or `earliest_time`. The previous results are taken into
    /// account, so that they are spread over time.
    ///
    /// Returns the recommended delay before sending the next request, in
    /// milliseconds. The value is never negative.
    pub fn reserve_sending_time_for_next_request(&mut self, earliest_time: TimeTicks) -> i64 {
        let now = self.impl_get_time_now();
        // If a lot of requests were successfully made recently,
        // sliding_window_release_time may be greater than the exponential
        // back-off release time.
        let recommended_sending_time = now.max(earliest_time).max(
            self.get_backoff_entry()
                .get_release_time()
                .max(self.sliding_window_release_time),
        );

        debug_assert!(self
            .send_log
            .back()
            .is_none_or(|&last| recommended_sending_time >= last));

        // Log the new send event.
        self.send_log.push_back(recommended_sending_time);
        self.sliding_window_release_time = recommended_sending_time;

        // Drop the out-of-date events in the event list. The queue does not
        // become empty, since its last element is sliding_window_release_time.
        let max_send_threshold = self.max_send_threshold_as_usize();
        while let Some(&front) = self.send_log.front() {
            if front + self.sliding_window_period <= self.sliding_window_release_time
                || self.send_log.len() > max_send_threshold
            {
                self.send_log.pop_front();
            } else {
                break;
            }
        }

        // Check if there are too many send events in recent time.
        if self.send_log.len() == max_send_threshold {
            if let Some(&front) = self.send_log.front() {
                self.sliding_window_release_time = front + self.sliding_window_period;
            }
        }
        in_millis_rounded_up(recommended_sending_time - now)
    }

    /// `GetExponentialBackoffReleaseTime()`: the time after which requests are
    /// allowed.
    pub fn get_exponential_backoff_release_time(&self) -> TimeTicks {
        // If a site opts out, it's likely because they have problems that
        // trigger the back-off mechanism when it shouldn't be triggered, in
        // which case returning the calculated back-off release time would
        // probably be the wrong thing to do. Therefore, we return "now" so that
        // retries are not delayed.
        if self.is_backoff_disabled {
            return self.impl_get_time_now();
        }
        self.get_backoff_entry().get_release_time()
    }

    /// `UpdateWithResponse(status_code)`: called each time a response is
    /// received.
    pub fn update_with_response(&mut self, status_code: i32) {
        let succeeded = Self::is_considered_success(status_code);
        self.get_backoff_entry_mut().inform_of_request(succeeded);
    }

    /// `ReceivedContentWasMalformed(response_code)`: lets higher-level modules
    /// that parse response bodies report malformed content. It counts as a
    /// failure, unless the response code is already one of those counted as an
    /// error.
    pub fn received_content_was_malformed(&mut self, response_code: i32) {
        // A malformed body can only occur when the request to fetch a resource
        // was successful. Therefore, in such a situation, we will receive one
        // call to this method and one call to `update_with_response` with a
        // response categorized as "good". To end up counting one failure, we
        // need to count two failures here against the one success in
        // `update_with_response`.
        //
        // We do nothing for a response that is already being considered an
        // error based on its status code (otherwise we would count 3 errors
        // instead of 1).
        if Self::is_considered_success(response_code) {
            self.get_backoff_entry_mut().inform_of_request(false);
            self.get_backoff_entry_mut().inform_of_request(false);
        }
    }

    /// `GetURLIdForDebugging()`: the URL ID of this entry. Only for debugging.
    pub fn get_url_id_for_debugging(&self) -> &[u8] {
        &self.url_id
    }

    /// `sliding_window_release_time()`: used by tests.
    pub fn sliding_window_release_time(&self) -> TimeTicks {
        self.sliding_window_release_time
    }

    /// `set_sliding_window_release_time(release_time)`: used by tests.
    pub fn set_sliding_window_release_time(&mut self, release_time: TimeTicks) {
        self.sliding_window_release_time = release_time;
    }

    /// `IsConsideredSuccess(response_code)`: returns true if the response code
    /// is a success for throttling purposes.
    fn is_considered_success(response_code: i32) -> bool {
        // We throttle only for the status codes most likely to indicate the
        // server is failing because it is too busy or otherwise are likely to
        // be because of DDoS.
        //
        // 500 is the generic error when no better message is suitable, and as
        //     such does not necessarily indicate a temporary state, but other
        //     status codes cover most of the permanent error states.
        // 503 is explicitly documented as a temporary state where the server
        //     is either overloaded or down for maintenance.
        // 509 is the (non-standard but widely implemented) Bandwidth Limit
        //     Exceeded status code, which might indicate DDoS.
        //
        // We do not back off on 502 or 504, which are reported by gateways
        // (proxies) on timeouts or failures, because in many cases these
        // requests have not made it to the destination server and so we do not
        // actually know that it is down or busy. One degenerate case could be a
        // proxy on localhost, where you are not actually connected to the
        // network.
        !matches!(response_code, 500 | 503 | 509)
    }

    /// `ImplGetTimeNow()`: the same as `TimeTicks::Now()`. The clock is the one
    /// of the back-off entry, so that both times have the same origin.
    fn impl_get_time_now(&self) -> TimeTicks {
        self.backoff_entry.get_time_ticks_now()
    }

    /// `GetBackoffEntry() const`.
    fn get_backoff_entry(&self) -> &BackoffEntry<'a> {
        &self.backoff_entry
    }

    /// `GetBackoffEntry()`.
    fn get_backoff_entry_mut(&mut self) -> &mut BackoffEntry<'a> {
        &mut self.backoff_entry
    }

    /// The maximum number of send events, as the `unsigned` of the C++ compare.
    fn max_send_threshold_as_usize(&self) -> usize {
        self.max_send_threshold as u32 as usize
    }
}

/// `TimeDelta::InMillisecondsRoundedUp()`: the milliseconds, rounded toward
/// positive infinity. An infinite delta gives its microsecond value, as in C++.
fn in_millis_rounded_up(delta: TimeDelta) -> i64 {
    if delta.is_infinite() {
        return delta.in_micros();
    }
    let micros = delta.in_micros();
    let result = micros / 1000;
    if micros > result * 1000 {
        result + 1
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_constants_match_the_cpp_header() {
        assert_eq!(
            ExtensionThrottleEntry::DEFAULT_SLIDING_WINDOW_PERIOD_MS,
            2000
        );
        assert_eq!(ExtensionThrottleEntry::DEFAULT_MAX_SEND_THRESHOLD, 20);
        assert_eq!(ExtensionThrottleEntry::DEFAULT_NUM_ERRORS_TO_IGNORE, 2);
        assert_eq!(ExtensionThrottleEntry::DEFAULT_INITIAL_DELAY_MS, 700);
        assert_eq!(ExtensionThrottleEntry::DEFAULT_MULTIPLY_FACTOR, 1.4);
        assert_eq!(ExtensionThrottleEntry::DEFAULT_JITTER_FACTOR, 0.4);
        assert_eq!(ExtensionThrottleEntry::DEFAULT_MAXIMUM_BACKOFF_MS, 900_000);
        assert_eq!(ExtensionThrottleEntry::DEFAULT_ENTRY_LIFETIME_MS, 120_000);
    }

    #[test]
    fn default_policy_is_the_initialized_one() {
        let entry = ExtensionThrottleEntry::new(b"https://a.example/");
        let policy = &DEFAULT_BACKOFF_POLICY;
        assert_eq!(policy.num_errors_to_ignore, 2);
        assert_eq!(policy.initial_delay_ms, 700);
        assert_eq!(policy.multiply_factor, 1.4);
        assert_eq!(policy.jitter_factor, 0.4);
        assert_eq!(policy.maximum_backoff_ms, 900_000);
        assert_eq!(policy.entry_lifetime_ms, 120_000);
        assert!(!policy.always_use_initial_delay);
        assert_eq!(entry.get_backoff_entry().failure_count(), 0);
        assert_eq!(entry.get_url_id_for_debugging(), b"https://a.example/");
    }

    #[test]
    fn considered_success_codes() {
        assert!(!ExtensionThrottleEntry::is_considered_success(500));
        assert!(!ExtensionThrottleEntry::is_considered_success(503));
        assert!(!ExtensionThrottleEntry::is_considered_success(509));
        assert!(ExtensionThrottleEntry::is_considered_success(502));
        assert!(ExtensionThrottleEntry::is_considered_success(504));
        assert!(ExtensionThrottleEntry::is_considered_success(200));
    }

    #[test]
    fn malformed_content_counts_two_failures_for_a_good_response() {
        let policy = DEFAULT_BACKOFF_POLICY;
        let mut entry = ExtensionThrottleEntry::with_backoff_policy(b"u", &policy);
        entry.received_content_was_malformed(200);
        assert_eq!(entry.get_backoff_entry().failure_count(), 2);
        entry.received_content_was_malformed(503);
        assert_eq!(entry.get_backoff_entry().failure_count(), 2);
    }

    #[test]
    fn disabled_backoff_never_rejects_and_releases_now() {
        let policy = DEFAULT_BACKOFF_POLICY;
        let mut entry = ExtensionThrottleEntry::with_backoff_policy(b"u", &policy);
        for _ in 0..10 {
            entry.update_with_response(503);
        }
        entry.disable_backoff_throttling();
        assert!(!entry.should_reject_request());
        let now = entry.impl_get_time_now();
        assert!(entry.get_exponential_backoff_release_time() >= now);
    }

    #[test]
    fn reserve_sending_time_is_never_negative() {
        let policy = DEFAULT_BACKOFF_POLICY;
        let mut entry = ExtensionThrottleEntry::with_backoff_policy(b"u", &policy);
        for _ in 0..30 {
            assert!(entry.reserve_sending_time_for_next_request(TimeTicks::default()) >= 0);
        }
        assert!(entry.send_log.len() <= 20);
    }

    #[test]
    fn milliseconds_round_up() {
        assert_eq!(in_millis_rounded_up(TimeDelta::from_micros(1)), 1);
        assert_eq!(in_millis_rounded_up(TimeDelta::from_micros(1000)), 1);
        assert_eq!(in_millis_rounded_up(TimeDelta::from_micros(1001)), 2);
        assert_eq!(in_millis_rounded_up(TimeDelta::ZERO), 0);
    }
}

/// The tests of `ExtensionThrottleEntryTest` in
/// `extensions/renderer/extension_throttle_unittest.cc`. The C++ mock entry
/// uses a fake clock, and a policy with no jitter and no initial errors to
/// ignore (`InitPolicy`). Here the fake clock is the clock of the back-off
/// entry, which both times of the entry read.
#[cfg(test)]
mod fixture_tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
    use net_base_s3::backoff_entry::Policy;

    use super::ExtensionThrottleEntry;

    /// The policy of `MockExtensionThrottleEntry`: the default policy, with no
    /// jitter and no initial errors to ignore.
    static MOCK_POLICY: Policy = Policy {
        num_errors_to_ignore: 0,
        initial_delay_ms: 700,
        multiply_factor: 1.4,
        jitter_factor: 0.0,
        maximum_backoff_ms: 15 * 60 * 1000,
        entry_lifetime_ms: 2 * 60 * 1000,
        always_use_initial_delay: false,
    };

    /// `TestTickClock`: a tick clock that moves only when the test sets it.
    struct TestTickClock(Cell<TimeTicks>);

    impl Clock for TestTickClock {
        fn now(&self) -> Time {
            Time::UNIX_EPOCH
        }

        fn now_ticks(&self) -> TimeTicks {
            self.0.get()
        }
    }

    /// `ExtensionThrottleEntryTest`: the entry, and the `now_` of the test.
    struct Fixture {
        clock: Rc<TestTickClock>,
        entry: ExtensionThrottleEntry<'static>,
        now: TimeTicks,
    }

    impl Fixture {
        /// `ExtensionThrottleEntryTest::SetUp`, which runs `ResetToBlank`.
        fn set_up() -> Self {
            let now = TimeTicks::default() + TimeDelta::from_days(1);
            let clock = Rc::new(TestTickClock(Cell::new(now)));
            let shared: Rc<dyn Clock> = clock.clone();
            let mut entry =
                ExtensionThrottleEntry::with_backoff_policy_and_clock(b"", &MOCK_POLICY, shared);
            // ResetToBlank(now): the clock is set, the back-off is reset, and
            // the sliding window starts now.
            clock.0.set(now);
            entry.get_backoff_entry_mut().reset();
            entry.set_sliding_window_release_time(now);
            Self { clock, entry, now }
        }

        /// `set_fake_now`.
        fn set_fake_now(&self, now: TimeTicks) {
            self.clock.0.set(now);
        }

        /// `ImplGetTimeNow()`.
        fn impl_now(&self) -> TimeTicks {
            self.entry.impl_get_time_now()
        }

        /// `set_exponential_backoff_release_time`.
        fn set_exponential_backoff_release_time(&mut self, release_time: TimeTicks) {
            self.entry
                .get_backoff_entry_mut()
                .set_custom_release_time(release_time);
        }
    }

    #[test]
    fn can_throttle_request() {
        let mut f = Fixture::set_up();
        let release = f.impl_now() + TimeDelta::from_millis(1);
        f.set_exponential_backoff_release_time(release);
        assert!(f.entry.should_reject_request());
    }

    #[test]
    fn can_throttle_request_not_during_exponential_backoff() {
        let mut f = Fixture::set_up();
        let now = f.impl_now();
        f.set_exponential_backoff_release_time(now);
        assert!(!f.entry.should_reject_request());
        f.set_exponential_backoff_release_time(now - TimeDelta::from_millis(1));
        assert!(!f.entry.should_reject_request());
    }

    #[test]
    fn interface_update_failure() {
        let mut f = Fixture::set_up();
        f.entry.update_with_response(503);
        // A failure should increase the release time.
        assert!(f.entry.get_exponential_backoff_release_time() > f.impl_now());
    }

    #[test]
    fn interface_update_success() {
        let mut f = Fixture::set_up();
        f.entry.update_with_response(200);
        // A success should not add any delay.
        assert_eq!(f.entry.get_exponential_backoff_release_time(), f.impl_now());
    }

    #[test]
    fn interface_update_success_then_failure() {
        let mut f = Fixture::set_up();
        f.entry.update_with_response(200);
        f.entry.update_with_response(503);
        // This scenario should add delay.
        assert!(f.entry.get_exponential_backoff_release_time() > f.impl_now());
        f.entry.update_with_response(200);
    }

    #[test]
    fn is_entry_really_outdated() {
        let mut f = Fixture::set_up();
        let lifetime =
            TimeDelta::from_millis(i64::from(ExtensionThrottleEntry::DEFAULT_ENTRY_LIFETIME_MS));
        let five_ms = TimeDelta::from_millis(5);
        let now = f.now;
        let test_values = [
            (now, false),
            (now - five_ms, false),
            (now + five_ms, false),
            (now - (lifetime - five_ms), false),
            (now - lifetime, true),
            (now - (lifetime + five_ms), true),
        ];
        for (i, (time, expected)) in test_values.into_iter().enumerate() {
            f.set_exponential_backoff_release_time(time);
            assert_eq!(f.entry.is_entry_outdated(), expected, "test case #{i}");
        }
    }

    #[test]
    fn max_allowed_backoff() {
        let mut f = Fixture::set_up();
        for _ in 0..30 {
            f.entry.update_with_response(503);
        }
        let delay = f.entry.get_exponential_backoff_release_time() - f.now;
        assert_eq!(
            delay.in_millis(),
            i64::from(ExtensionThrottleEntry::DEFAULT_MAXIMUM_BACKOFF_MS)
        );
    }

    #[test]
    fn malformed_content() {
        let mut f = Fixture::set_up();
        for _ in 0..5 {
            f.entry.update_with_response(503);
        }
        let release_after_failures = f.entry.get_exponential_backoff_release_time();
        // A malformed body is supposed to increase the back-off time. A
        // successful response is submitted with it, as in practice.
        f.entry.received_content_was_malformed(200);
        f.entry.update_with_response(200);
        assert!(f.entry.get_exponential_backoff_release_time() > release_after_failures);
    }

    #[test]
    fn sliding_window() {
        let mut f = Fixture::set_up();
        let max_send = ExtensionThrottleEntry::DEFAULT_MAX_SEND_THRESHOLD;
        let sliding_window = ExtensionThrottleEntry::DEFAULT_SLIDING_WINDOW_PERIOD_MS;
        let time_1 = f.impl_now() + TimeDelta::from_millis(i64::from(sliding_window / 3));
        let time_2 = f.impl_now() + TimeDelta::from_millis(i64::from(2 * sliding_window / 3));
        let time_3 = f.impl_now() + TimeDelta::from_millis(i64::from(sliding_window));
        let time_4 = f.impl_now()
            + TimeDelta::from_millis(i64::from(sliding_window + 2 * sliding_window / 3));

        f.set_exponential_backoff_release_time(time_1);
        for _ in 0..max_send / 2 {
            assert_eq!(
                f.entry.reserve_sending_time_for_next_request(time_2),
                i64::from(2 * sliding_window / 3)
            );
        }
        assert_eq!(f.entry.sliding_window_release_time(), time_2);

        f.set_fake_now(time_3);
        for _ in 0..(max_send + 1) / 2 {
            assert_eq!(
                f.entry
                    .reserve_sending_time_for_next_request(TimeTicks::default()),
                0
            );
        }
        assert_eq!(f.entry.sliding_window_release_time(), time_4);
    }
}

/// The tests of `URLRequestThrottlerSimulation` in
/// `extensions/renderer/extension_throttle_simulation_unittest.cc`: a discrete
/// time simulation of a server under attack, and of the downtime that a client
/// perceives with and without the throttling.
///
/// The C++ mock entry has a fake clock that both the entry and its back-off
/// entry read, and the default back-off policy. Here the clock is a
/// [`FakeClock`] shared with the entry, and the random numbers come from a
/// thread-local generator with a fixed seed, so each test thread runs the same
/// numbers. The C++ `base::test::SingleThreadTaskEnvironment` has nothing to
/// run here: no task is posted by the simulation.
#[cfg(test)]
mod simulation_tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
    use chromium_base::token::{Random, TestRandom};

    use super::{ExtensionThrottleEntry, DEFAULT_BACKOFF_POLICY};

    /// `SHOW_SIMULATION_RESULTS`: the variable that turns the verbose output on.
    macro_rules! verbose_out {
        ($($arg:tt)*) => {
            if std::env::var_os("SHOW_SIMULATION_RESULTS").is_some() {
                print!($($arg)*);
            }
        };
    }

    thread_local! {
        /// The generator of `base::RandDouble()`, with a fixed seed.
        static RNG: TestRandom = const { TestRandom(Cell::new(0x5EED_0001)) };
    }

    /// `base::RandDouble()`.
    fn rand_double() -> f64 {
        RNG.with(|rng| rng.double())
    }

    /// `base::RandTimeDelta(min, max)`.
    fn rand_time_delta(min: TimeDelta, max: TimeDelta) -> TimeDelta {
        let span = (max - min).in_micros() as f64;
        min + TimeDelta::from_micros((rand_double() * span) as i64)
    }

    /// `base::RandTimeDeltaUpTo(max)`.
    fn rand_time_delta_up_to(max: TimeDelta) -> TimeDelta {
        rand_time_delta(TimeDelta::ZERO, max)
    }

    /// `TestTickClock`: a tick clock that moves only when it is set.
    struct FakeClock(Cell<TimeTicks>);

    impl FakeClock {
        /// `set_now`.
        fn set_now(&self, now: TimeTicks) {
            self.0.set(now);
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Time {
            Time::UNIX_EPOCH
        }

        fn now_ticks(&self) -> TimeTicks {
            self.0.get()
        }
    }

    /// `DiscreteTimeSimulation::Actor`.
    trait Actor {
        fn advance_time(&mut self, absolute_time: TimeTicks);
        fn perform_action(&mut self);
    }

    /// `DiscreteTimeSimulation`: a two-phase tick. Phase 1 advances the time of
    /// every actor, phase 2 asks each actor to act, in the order they were
    /// added.
    #[derive(Default)]
    struct DiscreteTimeSimulation {
        actors: Vec<Rc<RefCell<dyn Actor>>>,
    }

    impl DiscreteTimeSimulation {
        /// `AddActor`.
        fn add_actor(&mut self, actor: Rc<RefCell<dyn Actor>>) {
            self.actors.push(actor);
        }

        /// `RunSimulation`: the ticks go on while the simulated time so far is
        /// at most `maximum_simulated_duration`.
        fn run_simulation(
            &self,
            maximum_simulated_duration: TimeDelta,
            time_between_ticks: TimeDelta,
        ) {
            let start_time = TimeTicks::default();
            let mut now = start_time;
            while (now - start_time) <= maximum_simulated_duration {
                for actor in &self.actors {
                    actor.borrow_mut().advance_time(now);
                }
                for actor in &self.actors {
                    actor.borrow_mut().perform_action();
                }
                now = now + time_between_ticks;
            }
        }
    }

    /// `Server`: a web server under attack, or down for maintenance. It must be
    /// added to the simulation after all the requesters.
    struct Server {
        now: TimeTicks,
        start_downtime: TimeTicks,
        end_downtime: TimeTicks,
        max_queries_per_tick: i32,
        request_drop_ratio: f64,
        num_overloaded_ticks_remaining: i32,
        num_current_tick_queries: i32,
        num_overloaded_ticks: i32,
        max_experienced_queries_per_tick: i32,
        requests_per_tick: Vec<i32>,
    }

    impl Server {
        fn new(max_queries_per_tick: i32, request_drop_ratio: f64) -> Self {
            Self {
                now: TimeTicks::default(),
                start_downtime: TimeTicks::default(),
                end_downtime: TimeTicks::default(),
                max_queries_per_tick,
                request_drop_ratio,
                num_overloaded_ticks_remaining: 0,
                num_current_tick_queries: 0,
                num_overloaded_ticks: 0,
                max_experienced_queries_per_tick: 0,
                requests_per_tick: Vec::new(),
            }
        }

        /// `SetDowntime(start_time, duration)`.
        fn set_downtime(&mut self, start_time: TimeTicks, duration: TimeDelta) {
            self.start_downtime = start_time;
            self.end_downtime = start_time + duration;
        }

        /// `HandleRequest()`: returns the response code from the server.
        fn handle_request(&mut self) -> i32 {
            self.num_current_tick_queries += 1;
            if !self.start_downtime.is_null()
                && self.start_downtime < self.now
                && self.now < self.end_downtime
            {
                return 503;
            }

            if (self.num_overloaded_ticks_remaining > 0
                || self.num_current_tick_queries > self.max_queries_per_tick)
                && rand_double() < self.request_drop_ratio
            {
                return 503;
            }

            200
        }

        fn num_overloaded_ticks(&self) -> i32 {
            self.num_overloaded_ticks
        }

        fn max_experienced_queries_per_tick(&self) -> i32 {
            self.max_experienced_queries_per_tick
        }

        /// `VisualizeASCII(terminal_width)`: the traffic graph, 50 rows high.
        fn visualize_ascii(&self, terminal_width: i32) -> String {
            // Account for | characters we place at left of graph.
            let terminal_width = terminal_width - 1;

            verbose_out!(
                "Overloaded for {} of {} ticks.\n",
                self.num_overloaded_ticks,
                self.requests_per_tick.len()
            );
            verbose_out!(
                "Got maximum of {} requests in a tick.\n\n",
                self.max_experienced_queries_per_tick
            );
            verbose_out!("Traffic graph:\n\n");

            // Find the smallest number of whole ticks we need to group into a
            // column that will let all ticks fit into the column width we have.
            let num_ticks = self.requests_per_tick.len() as i32;
            let ticks_per_column_exact = f64::from(num_ticks) / f64::from(terminal_width);
            let ticks_per_column = ticks_per_column_exact.ceil() as i32;
            debug_assert!(ticks_per_column * terminal_width >= num_ticks);

            // Sum up the column values.
            let mut num_columns = num_ticks / ticks_per_column;
            if num_ticks % ticks_per_column != 0 {
                num_columns += 1;
            }
            debug_assert!(num_columns <= terminal_width);
            let mut columns = vec![0_i32; num_columns as usize];
            for tx in 0..num_ticks {
                let cx = (tx / ticks_per_column) as usize;
                if tx % ticks_per_column == 0 {
                    columns[cx] = 0;
                }
                columns[cx] += self.requests_per_tick[tx as usize];
            }

            // Find the lowest integer divisor that will let the column values
            // be represented in a graph of maximum height 50.
            let mut max_value = 0;
            for &column in &columns {
                max_value = max_value.max(column);
            }
            const NUM_ROWS: i32 = 50;
            let row_divisor_exact = f64::from(max_value) / f64::from(NUM_ROWS);
            let row_divisor = row_divisor_exact.ceil() as i32;
            debug_assert!(row_divisor * NUM_ROWS >= max_value);

            // To show the overload line, we calculate the appropriate value.
            let overload_value = self.max_queries_per_tick * ticks_per_column;

            // When num_ticks is not a whole multiple of ticks_per_column, the
            // last column includes fewer ticks than the others. In this case,
            // don't print it so that we don't show an inconsistent value.
            let mut num_printed_columns = num_columns;
            if num_ticks % ticks_per_column != 0 {
                num_printed_columns -= 1;
            }

            // A top-to-bottom traversal of rows, left-to-right per row.
            let mut output = String::new();
            for rx in 0..NUM_ROWS {
                let mut range_min = (NUM_ROWS - rx) * row_divisor;
                let range_max = range_min + row_divisor;
                if range_min == 0 {
                    range_min = -1; // Make 0 values fit in the bottom range.
                }
                output.push('|');
                for &column in columns.iter().take(num_printed_columns as usize) {
                    let mut block = ' ';
                    // Show the overload line.
                    if range_min < overload_value && overload_value <= range_max {
                        block = '-';
                    }
                    // Preferentially, show the graph line.
                    if range_min < column && column <= range_max {
                        block = '#';
                    }
                    output.push(block);
                }
                output.push('\n');
            }
            output.push('|');
            for _ in 0..num_printed_columns {
                output.push('=');
            }
            output
        }
    }

    impl Actor for Server {
        fn advance_time(&mut self, absolute_time: TimeTicks) {
            self.now = absolute_time;
        }

        fn perform_action(&mut self) {
            // The server is added after all the requesters, so they have
            // already done their part of this tick.
            if self.num_current_tick_queries > self.max_experienced_queries_per_tick {
                self.max_experienced_queries_per_tick = self.num_current_tick_queries;
            }

            if self.num_current_tick_queries > self.max_queries_per_tick {
                // The server fails for the next several ticks after it gets
                // overloaded.
                self.num_overloaded_ticks_remaining = 5;
                self.num_overloaded_ticks += 1;
            } else if self.num_overloaded_ticks_remaining > 0 {
                self.num_overloaded_ticks_remaining -= 1;
            }

            self.requests_per_tick.push(self.num_current_tick_queries);
            self.num_current_tick_queries = 0;
        }
    }

    /// `RequesterResults`: the counts of one class of requesters.
    #[derive(Default)]
    struct RequesterResults {
        num_attempts: i32,
        num_successful: i32,
        num_failed: i32,
        num_blocked: i32,
    }

    impl RequesterResults {
        fn add_success(&mut self) {
            self.num_attempts += 1;
            self.num_successful += 1;
        }

        fn add_failure(&mut self) {
            self.num_attempts += 1;
            self.num_failed += 1;
        }

        fn add_blocked(&mut self) {
            self.num_attempts += 1;
            self.num_blocked += 1;
        }

        fn num_attempts(&self) -> i32 {
            self.num_attempts
        }

        fn num_successful(&self) -> i32 {
            self.num_successful
        }

        fn num_failed(&self) -> i32 {
            self.num_failed
        }

        fn num_blocked(&self) -> i32 {
            self.num_blocked
        }

        fn get_blocked_ratio(&self) -> f64 {
            debug_assert!(self.num_attempts != 0);
            f64::from(self.num_blocked) / f64::from(self.num_attempts)
        }

        fn get_success_ratio(&self) -> f64 {
            debug_assert!(self.num_attempts != 0);
            f64::from(self.num_successful) / f64::from(self.num_attempts)
        }

        fn print_results(&self, class_description: &str) {
            if self.num_attempts() == 0 {
                verbose_out!("No data for {}\n", class_description);
                return;
            }

            verbose_out!("Requester results for {}\n", class_description);
            verbose_out!("  {} attempts\n", self.num_attempts());
            verbose_out!("  {} successes\n", self.num_successful());
            verbose_out!("  {} 5xx responses\n", self.num_failed());
            verbose_out!("  {} requests blocked\n", self.num_blocked());
            verbose_out!("  {:.2} success ratio\n", self.get_success_ratio());
            verbose_out!("  {:.2} blocked ratio\n", self.get_blocked_ratio());
            verbose_out!("\n");
        }
    }

    /// `Requester`: a client that periodically requests one resource, through
    /// an [`ExtensionThrottleEntry`] with the fake clock.
    struct Requester {
        entry: ExtensionThrottleEntry<'static>,
        clock: Rc<FakeClock>,
        time_between_requests: TimeDelta,
        request_jitter: TimeDelta,
        time_of_last_attempt: TimeTicks,
        time_of_last_success: TimeTicks,
        last_attempt_was_failure: bool,
        last_downtime_duration: TimeDelta,
        server: Rc<RefCell<Server>>,
        /// May be absent.
        results: Option<Rc<RefCell<RequesterResults>>>,
    }

    impl Requester {
        /// The constructor. The C++ test creates the mock entry, disables its
        /// back-off when throttling is off, and passes it in: both are done here.
        fn new(
            enable_throttling: bool,
            time_between_requests: TimeDelta,
            server: Rc<RefCell<Server>>,
            results: Option<Rc<RefCell<RequesterResults>>>,
        ) -> Self {
            let clock = Rc::new(FakeClock(Cell::new(TimeTicks::default())));
            let shared: Rc<dyn Clock> = clock.clone();
            let mut entry = ExtensionThrottleEntry::with_backoff_policy_and_clock(
                b"",
                &DEFAULT_BACKOFF_POLICY,
                shared,
            );
            if !enable_throttling {
                entry.disable_backoff_throttling();
            }
            Self {
                entry,
                clock,
                time_between_requests,
                request_jitter: TimeDelta::ZERO,
                time_of_last_attempt: TimeTicks::default(),
                time_of_last_success: TimeTicks::default(),
                last_attempt_was_failure: false,
                last_downtime_duration: TimeDelta::ZERO,
                server,
                results,
            }
        }

        /// `SetStartupJitter(max_delay)`: adds a delay until the first request,
        /// uniformly distributed between now and now + `max_delay`.
        fn set_startup_jitter(&mut self, max_delay: TimeDelta) {
            self.time_of_last_attempt = TimeTicks::default() + rand_time_delta_up_to(max_delay)
                - self.time_between_requests;
        }

        fn set_request_jitter(&mut self, request_jitter: TimeDelta) {
            self.request_jitter = request_jitter;
        }

        fn last_downtime_duration(&self) -> TimeDelta {
            self.last_downtime_duration
        }

        fn add_result(&self, add: impl FnOnce(&mut RequesterResults)) {
            if let Some(results) = &self.results {
                add(&mut results.borrow_mut());
            }
        }
    }

    impl Actor for Requester {
        fn advance_time(&mut self, absolute_time: TimeTicks) {
            if self.time_of_last_success.is_null() {
                self.time_of_last_success = absolute_time;
            }
            self.clock.set_now(absolute_time);
        }

        fn perform_action(&mut self) {
            let current_jitter = if self.request_jitter == TimeDelta::ZERO {
                TimeDelta::ZERO
            } else {
                rand_time_delta(-self.request_jitter, self.request_jitter)
            };
            let effective_delay = self.time_between_requests + current_jitter;

            if self.entry.impl_get_time_now() - self.time_of_last_attempt > effective_delay {
                if !self.entry.should_reject_request() {
                    let status_code = self.server.borrow_mut().handle_request();
                    self.entry.update_with_response(status_code);

                    if status_code == 200 {
                        self.add_result(RequesterResults::add_success);

                        if self.last_attempt_was_failure {
                            self.last_downtime_duration =
                                self.entry.impl_get_time_now() - self.time_of_last_success;
                        }

                        self.time_of_last_success = self.entry.impl_get_time_now();
                        self.last_attempt_was_failure = false;
                    } else {
                        self.add_result(RequesterResults::add_failure);
                        self.last_attempt_was_failure = true;
                    }
                } else {
                    self.add_result(RequesterResults::add_blocked);
                    self.last_attempt_was_failure = true;
                }

                self.time_of_last_attempt = self.entry.impl_get_time_now();
            }
        }
    }

    /// `SimulateAttack`: 50 attackers that ping the server at every tick, and
    /// 50 clients that request every two minutes, plus or minus one minute.
    fn simulate_attack(
        server: &Rc<RefCell<Server>>,
        attacker_results: &Rc<RefCell<RequesterResults>>,
        client_results: &Rc<RefCell<RequesterResults>>,
        enable_throttling: bool,
    ) {
        const NUM_ATTACKERS: usize = 50;
        const NUM_CLIENTS: usize = 50;
        let mut simulation = DiscreteTimeSimulation::default();
        for _ in 0..NUM_ATTACKERS {
            // A tiny time_between_requests, so the attackers ping the server
            // at every tick of the simulation.
            let attacker = Rc::new(RefCell::new(Requester::new(
                enable_throttling,
                TimeDelta::from_millis(1),
                Rc::clone(server),
                Some(Rc::clone(attacker_results)),
            )));
            attacker
                .borrow_mut()
                .set_startup_jitter(TimeDelta::from_secs(120));
            simulation.add_actor(attacker);
        }
        for _ in 0..NUM_CLIENTS {
            let client = Rc::new(RefCell::new(Requester::new(
                enable_throttling,
                TimeDelta::from_minutes(2),
                Rc::clone(server),
                Some(Rc::clone(client_results)),
            )));
            client
                .borrow_mut()
                .set_startup_jitter(TimeDelta::from_secs(120));
            client
                .borrow_mut()
                .set_request_jitter(TimeDelta::from_minutes(1));
            simulation.add_actor(client);
        }
        simulation.add_actor(server.clone());

        simulation.run_simulation(TimeDelta::from_minutes(6), TimeDelta::from_secs(1));
    }

    #[test]
    fn helps_in_attack() {
        let unprotected_server = Rc::new(RefCell::new(Server::new(30, 1.0)));
        let unprotected_attacker_results = Rc::new(RefCell::new(RequesterResults::default()));
        let unprotected_client_results = Rc::new(RefCell::new(RequesterResults::default()));
        let protected_server = Rc::new(RefCell::new(Server::new(30, 1.0)));
        let protected_attacker_results = Rc::new(RefCell::new(RequesterResults::default()));
        let protected_client_results = Rc::new(RefCell::new(RequesterResults::default()));
        simulate_attack(
            &unprotected_server,
            &unprotected_attacker_results,
            &unprotected_client_results,
            false,
        );
        simulate_attack(
            &protected_server,
            &protected_attacker_results,
            &protected_client_results,
            true,
        );

        // These assert that the DDoS protection actually benefits the server.
        {
            let unprotected = unprotected_server.borrow();
            let protected = protected_server.borrow();
            assert!(unprotected.num_overloaded_ticks() > protected.num_overloaded_ticks());
            assert!(
                unprotected.max_experienced_queries_per_tick()
                    > protected.max_experienced_queries_per_tick()
            );
        }

        // These assert that the DDoS protection actually benefits non-malicious
        // (and non-degenerate/accidentally DDoSing) users.
        {
            let protected_client = protected_client_results.borrow();
            let protected_attacker = protected_attacker_results.borrow();
            let unprotected_client = unprotected_client_results.borrow();
            assert!(protected_client.get_blocked_ratio() < protected_attacker.get_blocked_ratio());
            assert!(protected_client.get_success_ratio() > unprotected_client.get_success_ratio());
        }

        // The rest is just for optional manual evaluation of the results; in
        // particular the traffic pattern is interesting.
        verbose_out!("\nUnprotected server's results:\n\n");
        let graph = unprotected_server.borrow().visualize_ascii(132);
        verbose_out!("{}\n\n", graph);
        verbose_out!("Protected server's results:\n\n");
        let graph = protected_server.borrow().visualize_ascii(132);
        verbose_out!("{}\n\n", graph);

        unprotected_attacker_results
            .borrow()
            .print_results("attackers attacking unprotected server.");
        unprotected_client_results
            .borrow()
            .print_results("normal clients making requests to unprotected server.");
        protected_attacker_results
            .borrow()
            .print_results("attackers attacking protected server.");
        protected_client_results
            .borrow()
            .print_results("normal clients making requests to protected server.");
    }

    /// `SimulateDowntime`: the downtime perceived by the client, as a ratio of
    /// the actual downtime.
    fn simulate_downtime(
        duration: TimeDelta,
        average_client_interval: TimeDelta,
        enable_throttling: bool,
    ) -> f64 {
        let time_between_ticks = TimeDelta::from_micros(duration.in_micros() / 200);
        let start_downtime =
            TimeTicks::default() + TimeDelta::from_micros(duration.in_micros() / 2);

        // A server that never rejects requests, but goes down for maintenance.
        let server = Rc::new(RefCell::new(Server::new(i32::MAX, 1.0)));
        server.borrow_mut().set_downtime(start_downtime, duration);

        let requester = Rc::new(RefCell::new(Requester::new(
            enable_throttling,
            average_client_interval,
            Rc::clone(&server),
            None,
        )));
        requester
            .borrow_mut()
            .set_startup_jitter(TimeDelta::from_micros(duration.in_micros() / 3));
        requester
            .borrow_mut()
            .set_request_jitter(average_client_interval);

        let mut simulation = DiscreteTimeSimulation::default();
        simulation.add_actor(requester.clone());
        simulation.add_actor(server);

        simulation.run_simulation(
            TimeDelta::from_micros(duration.in_micros() * 2),
            time_between_ticks,
        );

        let last_downtime = requester.borrow().last_downtime_duration().in_millis();
        last_downtime as f64 / duration.in_millis() as f64
    }

    /// `Stats`: the ratios of one set of trials, and the interval that their
    /// increase should fall within.
    #[derive(Default)]
    struct Stats {
        expected_min_increase: f64,
        expected_max_increase: f64,
        num_runs: usize,
        total_ratio_unprotected: f64,
        total_ratio_protected: f64,
    }

    impl Stats {
        /// `DidConverge(&increase_ratio)`: returns whether the increase is in
        /// the expected interval, and the increase ratio.
        fn did_converge(&self) -> (bool, f64) {
            let unprotected_ratio = self.total_ratio_unprotected / self.num_runs as f64;
            let protected_ratio = self.total_ratio_protected / self.num_runs as f64;
            let increase_ratio = protected_ratio / unprotected_ratio;
            let converged = self.expected_min_increase <= increase_ratio
                && increase_ratio <= self.expected_max_increase;
            (converged, increase_ratio)
        }

        fn report_trial_result(&self, increase_ratio: f64) {
            verbose_out!(
                "  Perceived downtime with throttling is {:.4} times without.\n",
                increase_ratio
            );
            verbose_out!("  Test result after {} trials.\n", self.num_runs);
        }
    }

    /// `Trial`: a downtime and the interval of the client's requests.
    struct Trial {
        duration: TimeDelta,
        average_client_interval: TimeDelta,
        stats: Stats,
    }

    impl Trial {
        fn print_trial_description(&self) {
            let minute = TimeDelta::from_minutes(1).in_micros() as f64;
            let duration_minutes = self.duration.in_micros() as f64 / minute;
            let interval_minutes = self.average_client_interval.in_micros() as f64 / minute;
            verbose_out!(
                "Trial with {:.2} min downtime, avg. interval {:.2} min.\n",
                duration_minutes,
                interval_minutes
            );
        }
    }

    #[test]
    fn perceived_downtime_ratio() {
        let mut global_stats = Stats {
            expected_min_increase: 1.08,
            expected_max_increase: 1.15,
            ..Stats::default()
        };

        // We don't set or check expected ratio intervals on individual
        // experiments, as this might make the test too fragile. The ratios are
        // printed at the end for manual evaluation.
        let intervals = [
            (TimeDelta::from_secs(10), TimeDelta::from_secs(3)),
            (TimeDelta::from_secs(30), TimeDelta::from_secs(7)),
            (TimeDelta::from_minutes(5), TimeDelta::from_secs(30)),
            (TimeDelta::from_minutes(10), TimeDelta::from_secs(20)),
            (TimeDelta::from_minutes(20), TimeDelta::from_secs(15)),
            (TimeDelta::from_minutes(20), TimeDelta::from_secs(50)),
            (TimeDelta::from_minutes(30), TimeDelta::from_minutes(2)),
            (TimeDelta::from_minutes(30), TimeDelta::from_minutes(5)),
            (TimeDelta::from_minutes(40), TimeDelta::from_minutes(7)),
            (TimeDelta::from_minutes(40), TimeDelta::from_minutes(2)),
            (TimeDelta::from_minutes(40), TimeDelta::from_secs(15)),
            (TimeDelta::from_minutes(60), TimeDelta::from_minutes(7)),
            (TimeDelta::from_minutes(60), TimeDelta::from_minutes(2)),
            (TimeDelta::from_minutes(60), TimeDelta::from_secs(15)),
            (TimeDelta::from_minutes(80), TimeDelta::from_minutes(20)),
            (TimeDelta::from_minutes(80), TimeDelta::from_minutes(3)),
            (TimeDelta::from_minutes(80), TimeDelta::from_secs(15)),
            // Most brutal?
            (TimeDelta::from_minutes(45), TimeDelta::from_millis(500)),
        ];
        let mut trials: Vec<Trial> = intervals
            .into_iter()
            .map(|(duration, average_client_interval)| Trial {
                duration,
                average_client_interval,
                stats: Stats::default(),
            })
            .collect();

        // If things don't converge by the time we've done 100K trials, then
        // one or more of the expected intervals are wrong.
        while global_stats.num_runs < 100_000 {
            for trial in &mut trials {
                global_stats.num_runs += 1;
                trial.stats.num_runs += 1;
                let ratio_unprotected =
                    simulate_downtime(trial.duration, trial.average_client_interval, false);
                let ratio_protected =
                    simulate_downtime(trial.duration, trial.average_client_interval, true);
                global_stats.total_ratio_unprotected += ratio_unprotected;
                global_stats.total_ratio_protected += ratio_protected;
                trial.stats.total_ratio_unprotected += ratio_unprotected;
                trial.stats.total_ratio_protected += ratio_protected;
            }

            let (converged, increase_ratio) = global_stats.did_converge();
            if converged {
                break;
            }

            if global_stats.num_runs > 200 {
                verbose_out!("Test has not yet converged on expected interval.\n");
                global_stats.report_trial_result(increase_ratio);
            }
        }

        let (converged, average_increase_ratio) = global_stats.did_converge();
        assert!(
            converged,
            "the average increase ratio is {average_increase_ratio}"
        );

        // Print individual trial results for optional manual evaluation.
        let mut max_increase_ratio = 0.0_f64;
        for trial in &trials {
            let (_, increase_ratio) = trial.stats.did_converge();
            max_increase_ratio = max_increase_ratio.max(increase_ratio);
            trial.print_trial_description();
            trial.stats.report_trial_result(increase_ratio);
        }

        verbose_out!("Average increase ratio was {:.4}\n", average_increase_ratio);
        verbose_out!("Maximum increase ratio was {:.4}\n", max_increase_ratio);
    }
}
