// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/geolocation/wifi_polling_policy.h` and
//! `wifi_polling_policy.cc`.
//!
//! The C++ `WifiPollingPolicy` is one process-wide object, which outlives the
//! Wi-Fi provider. Here it is a thread-local slot, as the platform code that
//! uses it runs on one sequence. The slot holds an `Rc<RefCell<Box<...>>>`, so
//! [`get`] returns a handle that the caller borrows for each call.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_mojom::services::device::public::mojom::geolocation_internals::WifiPollingPolicyDiagnostics;

/// `base::Clock` backed by the operating system clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

fn process_origin() -> Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    *ORIGIN.get_or_init(Instant::now)
}

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_unix.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_origin().elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// `WifiPollingPolicy`. Methods that the C++ declares pure virtual.
pub trait WifiPollingPolicy {
    /// Calculates the new polling interval for wifi scans, given the previous
    /// interval and whether the last scan produced new results.
    fn update_polling_interval(&mut self, scan_results_differ: bool);

    /// Returns the number of milliseconds before the initial scan should be
    /// performed. May return zero if the policy allows a scan immediately.
    fn initial_interval(&mut self) -> i32;

    /// Returns the duration in milliseconds of a new interval starting now, or
    /// the remainder of the current one. Use only if WLAN hardware is present.
    fn polling_interval(&mut self) -> i32;

    /// Like [`WifiPollingPolicy::polling_interval`], for when no WLAN hardware
    /// is present. Should not be used when scanning is available.
    fn no_wifi_interval(&mut self) -> i32;

    /// Fills the diagnostic info of the policy.
    fn fill_diagnostics(&self, diagnostics: &mut WifiPollingPolicyDiagnostics);
}

/// The shared handle to the policy that [`get`] returns.
pub type PolicyHandle = Rc<RefCell<Box<dyn WifiPollingPolicy>>>;

thread_local! {
    static POLICY: RefCell<Option<PolicyHandle>> = const { RefCell::new(None) };
}

/// `WifiPollingPolicy::Initialize()`. The C++ DCHECKs that no policy exists;
/// here a second policy replaces the first.
pub fn initialize(policy: Box<dyn WifiPollingPolicy>) {
    POLICY.with(|slot| {
        let previous = slot.borrow_mut().replace(Rc::new(RefCell::new(policy)));
        debug_assert!(previous.is_none(), "WifiPollingPolicy initialised twice");
        // The old policy is dropped after the borrow ends.
        drop(previous);
    });
}

/// `WifiPollingPolicy::Shutdown()`. Does nothing if no policy exists.
pub fn shutdown() {
    let previous = POLICY.with(|slot| slot.borrow_mut().take());
    drop(previous);
}

/// `WifiPollingPolicy::Get()`. Returns `None` where the C++ DCHECKs that the
/// policy exists.
pub fn get() -> Option<PolicyHandle> {
    POLICY.with(|slot| slot.borrow().clone())
}

/// `WifiPollingPolicy::IsInitialized()`.
pub fn is_initialized() -> bool {
    POLICY.with(|slot| slot.borrow().is_some())
}

/// `GenericWifiPollingPolicy<DEFAULT_INTERVAL, NO_CHANGE_INTERVAL,
/// TWO_NO_CHANGE_INTERVAL, NO_WIFI_INTERVAL>`. All intervals are in
/// milliseconds.
pub struct GenericWifiPollingPolicy<
    const DEFAULT_INTERVAL: i32,
    const NO_CHANGE_INTERVAL: i32,
    const TWO_NO_CHANGE_INTERVAL: i32,
    const NO_WIFI_INTERVAL: i32,
> {
    clock: Box<dyn Clock>,
    /// The current duration of the polling interval. When wifi data is
    /// substantially the same from one scan to the next, this may be increased
    /// to reduce the frequency of wifi scanning.
    polling_interval: i32,
    /// The start time for the most recent interval. Initialised to the null
    /// time value.
    interval_start: Time,
    /// Duration for the interval starting at `interval_start`.
    interval_duration: i32,
}

impl<
        const DEFAULT_INTERVAL: i32,
        const NO_CHANGE_INTERVAL: i32,
        const TWO_NO_CHANGE_INTERVAL: i32,
        const NO_WIFI_INTERVAL: i32,
    >
    GenericWifiPollingPolicy<
        DEFAULT_INTERVAL,
        NO_CHANGE_INTERVAL,
        TWO_NO_CHANGE_INTERVAL,
        NO_WIFI_INTERVAL,
    >
{
    /// A policy that reads the operating system clock.
    pub fn new() -> Self {
        Self::with_clock(Box::new(SystemClock))
    }

    /// A policy that reads `clock` for the current time.
    pub fn with_clock(clock: Box<dyn Clock>) -> Self {
        Self {
            clock,
            polling_interval: DEFAULT_INTERVAL,
            interval_start: Time::default(),
            interval_duration: DEFAULT_INTERVAL,
        }
    }

    /// `ComputeInterval()`. Returns the remaining milliseconds of the current
    /// interval, or 0 when a new interval was started now.
    fn compute_interval(&mut self, polling_interval: i32) -> i32 {
        let now = self.clock.now();
        let mut remaining_millis: i64 = 0;

        if !self.interval_start.is_null() {
            // If the new interval duration differs from the initial duration,
            // use the shorter duration.
            if polling_interval < self.interval_duration {
                self.interval_duration = polling_interval;
            }

            // Compute the remaining duration of the current interval. If the
            // interval is not yet complete, a scan is scheduled once it is.
            let remaining = self.interval_start
                + TimeDelta::from_millis(i64::from(self.interval_duration))
                - now;
            remaining_millis = remaining.in_millis();
        }

        // If the current interval is complete (or this is the first scan),
        // start a new interval beginning now.
        if remaining_millis <= 0 {
            self.interval_start = now;
            self.interval_duration = polling_interval;
            remaining_millis = 0;
        }

        // The C++ returns an `int`, so the value is narrowed.
        remaining_millis as i32
    }
}

impl<
        const DEFAULT_INTERVAL: i32,
        const NO_CHANGE_INTERVAL: i32,
        const TWO_NO_CHANGE_INTERVAL: i32,
        const NO_WIFI_INTERVAL: i32,
    > Default
    for GenericWifiPollingPolicy<
        DEFAULT_INTERVAL,
        NO_CHANGE_INTERVAL,
        TWO_NO_CHANGE_INTERVAL,
        NO_WIFI_INTERVAL,
    >
{
    fn default() -> Self {
        Self::new()
    }
}

impl<
        const DEFAULT_INTERVAL: i32,
        const NO_CHANGE_INTERVAL: i32,
        const TWO_NO_CHANGE_INTERVAL: i32,
        const NO_WIFI_INTERVAL: i32,
    > WifiPollingPolicy
    for GenericWifiPollingPolicy<
        DEFAULT_INTERVAL,
        NO_CHANGE_INTERVAL,
        TWO_NO_CHANGE_INTERVAL,
        NO_WIFI_INTERVAL,
    >
{
    fn update_polling_interval(&mut self, scan_results_differ: bool) {
        if scan_results_differ {
            self.polling_interval = DEFAULT_INTERVAL;
        } else if self.polling_interval == DEFAULT_INTERVAL {
            self.polling_interval = NO_CHANGE_INTERVAL;
        } else {
            debug_assert!(
                self.polling_interval == NO_CHANGE_INTERVAL
                    || self.polling_interval == TWO_NO_CHANGE_INTERVAL
            );
            self.polling_interval = TWO_NO_CHANGE_INTERVAL;
        }
    }

    fn initial_interval(&mut self) -> i32 {
        self.compute_interval(self.polling_interval)
    }

    fn polling_interval(&mut self) -> i32 {
        let interval = self.compute_interval(self.polling_interval);
        if interval <= 0 {
            self.polling_interval
        } else {
            interval
        }
    }

    fn no_wifi_interval(&mut self) -> i32 {
        let interval = self.compute_interval(NO_WIFI_INTERVAL);
        if interval <= 0 {
            NO_WIFI_INTERVAL
        } else {
            interval
        }
    }

    fn fill_diagnostics(&self, diagnostics: &mut WifiPollingPolicyDiagnostics) {
        // `mojo_base.mojom.Time?`: a null time is sent as no value.
        diagnostics.interval_start = if self.interval_start.is_null() {
            None
        } else {
            Some(self.interval_start)
        };
        diagnostics.interval_duration = TimeDelta::from_millis(i64::from(self.interval_duration));
        diagnostics.polling_interval = TimeDelta::from_millis(i64::from(self.polling_interval));
        diagnostics.default_interval = TimeDelta::from_millis(i64::from(DEFAULT_INTERVAL));
        diagnostics.no_change_interval = TimeDelta::from_millis(i64::from(NO_CHANGE_INTERVAL));
        diagnostics.two_no_change_interval =
            TimeDelta::from_millis(i64::from(TWO_NO_CHANGE_INTERVAL));
        diagnostics.no_wifi_interval = TimeDelta::from_millis(i64::from(NO_WIFI_INTERVAL));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_INTERVAL_MILLIS: i32 = 200;
    const NO_CHANGE_INTERVAL_MILLIS: i32 = 300;
    const TWO_NO_CHANGE_INTERVAL_MILLIS: i32 = 400;
    const NO_WIFI_INTERVAL_MILLIS: i32 = 100;

    type Policy = GenericWifiPollingPolicy<
        DEFAULT_INTERVAL_MILLIS,
        NO_CHANGE_INTERVAL_MILLIS,
        TWO_NO_CHANGE_INTERVAL_MILLIS,
        NO_WIFI_INTERVAL_MILLIS,
    >;

    /// The fixture: `SetUp()` initialises the global policy, `TearDown()`
    /// shuts it down.
    struct Fixture {
        polling_policy: PolicyHandle,
    }

    impl Fixture {
        fn new() -> Self {
            initialize(Box::new(Policy::new()));
            let polling_policy = get();
            assert!(polling_policy.is_some());
            Self {
                polling_policy: polling_policy.unwrap_or_else(|| unreachable!()),
            }
        }

        fn with<R>(&self, f: impl FnOnce(&mut dyn WifiPollingPolicy) -> R) -> R {
            let mut policy = self.polling_policy.borrow_mut();
            f(policy.as_mut())
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            shutdown();
        }
    }

    #[test]
    fn create_destroy() {
        let fixture = Fixture::new();
        assert!(is_initialized());
        drop(fixture);
        assert!(!is_initialized());
    }

    #[test]
    fn initial_interval_zero() {
        let fixture = Fixture::new();
        // The first call should return zero, indicating we may scan
        // immediately. Internally, the policy starts a new interval now.
        assert_eq!(0, fixture.with(|p| p.initial_interval()));
        // The second call should return the non-zero remainder of the interval
        // created by the first call.
        let interval = fixture.with(|p| p.initial_interval());
        assert!(interval > 0);
        assert!(interval <= DEFAULT_INTERVAL_MILLIS);
    }

    #[test]
    fn polling_interval_non_zero() {
        let fixture = Fixture::new();
        assert_eq!(
            DEFAULT_INTERVAL_MILLIS,
            fixture.with(|p| p.polling_interval())
        );
        let interval = fixture.with(|p| p.polling_interval());
        assert!(interval > 0);
        assert!(interval <= DEFAULT_INTERVAL_MILLIS);
    }

    #[test]
    fn no_wifi_interval_non_zero() {
        let fixture = Fixture::new();
        assert_eq!(
            NO_WIFI_INTERVAL_MILLIS,
            fixture.with(|p| p.no_wifi_interval())
        );
        let interval = fixture.with(|p| p.no_wifi_interval());
        assert!(interval > 0);
        assert!(interval <= NO_WIFI_INTERVAL_MILLIS);
    }

    #[test]
    fn update_polling_interval_once() {
        let fixture = Fixture::new();
        fixture.with(|p| p.update_polling_interval(false));
        assert_eq!(
            NO_CHANGE_INTERVAL_MILLIS,
            fixture.with(|p| p.polling_interval())
        );
    }

    #[test]
    fn update_polling_interval_twice() {
        let fixture = Fixture::new();
        fixture.with(|p| p.update_polling_interval(false));
        fixture.with(|p| p.update_polling_interval(false));
        assert_eq!(
            TWO_NO_CHANGE_INTERVAL_MILLIS,
            fixture.with(|p| p.polling_interval())
        );
    }

    #[test]
    fn update_polling_interval_thrice() {
        let fixture = Fixture::new();
        fixture.with(|p| p.update_polling_interval(false));
        fixture.with(|p| p.update_polling_interval(false));
        fixture.with(|p| p.update_polling_interval(false));
        assert_eq!(
            TWO_NO_CHANGE_INTERVAL_MILLIS,
            fixture.with(|p| p.polling_interval())
        );
    }

    #[test]
    fn update_polling_interval_results_differ() {
        let fixture = Fixture::new();
        fixture.with(|p| p.update_polling_interval(false));
        fixture.with(|p| p.update_polling_interval(false));
        fixture.with(|p| p.update_polling_interval(true));
        assert_eq!(
            DEFAULT_INTERVAL_MILLIS,
            fixture.with(|p| p.polling_interval())
        );
    }

    #[test]
    fn shorter_interval() {
        let fixture = Fixture::new();
        assert_eq!(
            DEFAULT_INTERVAL_MILLIS,
            fixture.with(|p| p.polling_interval())
        );
        // The no-wifi interval is shorter. The returned interval must be no
        // longer than the shorter of the two intervals.
        let interval = fixture.with(|p| p.no_wifi_interval());
        assert!(interval > 0);
        assert!(interval <= NO_WIFI_INTERVAL_MILLIS);
    }

    #[test]
    fn longer_interval() {
        let fixture = Fixture::new();
        assert_eq!(
            NO_WIFI_INTERVAL_MILLIS,
            fixture.with(|p| p.no_wifi_interval())
        );
        // The polling interval is longer. The returned interval must be no
        // longer than the shorter of the two intervals.
        let interval = fixture.with(|p| p.polling_interval());
        assert!(interval > 0);
        assert!(interval <= NO_WIFI_INTERVAL_MILLIS);
    }

    #[test]
    fn diagnostics_follow_the_constants() {
        let fixture = Fixture::new();
        let mut diagnostics = WifiPollingPolicyDiagnostics::default();
        fixture.with(|p| p.fill_diagnostics(&mut diagnostics));
        assert_eq!(diagnostics.interval_start, None);
        assert_eq!(diagnostics.default_interval, TimeDelta::from_millis(200));
        assert_eq!(diagnostics.no_change_interval, TimeDelta::from_millis(300));
        assert_eq!(
            diagnostics.two_no_change_interval,
            TimeDelta::from_millis(400)
        );
        assert_eq!(diagnostics.no_wifi_interval, TimeDelta::from_millis(100));
    }
}
