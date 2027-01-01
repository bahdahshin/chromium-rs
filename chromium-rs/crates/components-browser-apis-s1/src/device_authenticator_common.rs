// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/device_reauth/device_authenticator_common.h` and its
//! `.cc`.
//!
//! [`DeviceAuthenticatorProxy`] keeps the time of the last good authentication
//! and is shared by the authenticators of one profile. [`DeviceAuthenticatorCommon`]
//! is the base of the platform authenticators. It holds the helpers that check
//! whether the user must authenticate again and record the result in a
//! histogram. In C++ the base class also implements the rest of the
//! `DeviceAuthenticator` interface as a base of the platform classes. Here the
//! platform classes implement that interface themselves and use these helpers.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_feature_engagement_s1::device_reauth_metrics_util::ReauthResult;
use components_feature_engagement_s1::keyed_service::KeyedService;

/// The sink of `base::UmaHistogramEnumeration`. No crate has a Rust form of the
/// histogram macros, so the histograms are reported through this trait.
pub trait HistogramSink {
    /// Records `value` in the enumeration histogram `name`.
    fn record_enumeration(&self, name: &str, value: ReauthResult);
}

/// `DeviceAuthenticatorProxy`: the last good authentication of a profile.
///
/// It is shared through an [`Rc`], and the authenticators keep a [`Weak`]
/// reference to it, as the C++ keeps a `WeakPtr`.
#[derive(Default)]
pub struct DeviceAuthenticatorProxy {
    last_good_auth_timestamp: Cell<Option<TimeTicks>>,
}

impl KeyedService for DeviceAuthenticatorProxy {}

impl DeviceAuthenticatorProxy {
    /// `DeviceAuthenticatorProxy()`.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// `GetLastGoodAuthTimestamp()`.
    pub fn get_last_good_auth_timestamp(&self) -> Option<TimeTicks> {
        self.last_good_auth_timestamp.get()
    }

    /// `UpdateLastGoodAuthTimestamp()`. `now` is `TimeTicks::Now()` in C++.
    pub fn update_last_good_auth_timestamp(&self, now: TimeTicks) {
        self.last_good_auth_timestamp.set(Some(now));
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

/// `DeviceAuthenticatorCommon`: the helpers that the platform authenticators
/// share.
pub struct DeviceAuthenticatorCommon {
    device_authenticator_proxy: Weak<DeviceAuthenticatorProxy>,
    clock: Rc<dyn Clock>,
    auth_validity_period: TimeDelta,
    auth_result_histogram: String,
    histogram: Option<Rc<dyn HistogramSink>>,
}

impl DeviceAuthenticatorCommon {
    /// `DeviceAuthenticatorCommon(proxy, auth_validity_period,
    /// auth_result_histogram)`. An empty histogram name records nothing.
    pub fn new(
        proxy: &Rc<DeviceAuthenticatorProxy>,
        clock: Rc<dyn Clock>,
        auth_validity_period: TimeDelta,
        auth_result_histogram: &str,
        histogram: Option<Rc<dyn HistogramSink>>,
    ) -> Self {
        Self {
            device_authenticator_proxy: proxy.get_weak_ptr(),
            clock,
            auth_validity_period,
            auth_result_histogram: auth_result_histogram.to_string(),
            histogram,
        }
    }

    fn record(&self, result: ReauthResult) {
        if self.auth_result_histogram.is_empty() {
            return;
        }
        if let Some(histogram) = &self.histogram {
            histogram.record_enumeration(&self.auth_result_histogram, result);
        }
    }

    /// `NeedsToAuthenticate()`: true when there is no good authentication, or
    /// when the last one is at least `auth_validity_period` old.
    pub fn needs_to_authenticate(&self) -> bool {
        let last_good_auth_timestamp = self
            .device_authenticator_proxy
            .upgrade()
            .and_then(|proxy| proxy.get_last_good_auth_timestamp());
        match last_good_auth_timestamp {
            None => true,
            Some(last) => self.clock.now_ticks() - last >= self.auth_validity_period,
        }
    }

    /// `RecordAuthenticationTimeIfSuccessful(success)`.
    pub fn record_authentication_time_if_successful(&self, success: bool) {
        self.record(if success {
            ReauthResult::Success
        } else {
            ReauthResult::Failure
        });
        if !success {
            return;
        }
        if let Some(proxy) = self.device_authenticator_proxy.upgrade() {
            proxy.update_last_good_auth_timestamp(self.clock.now_ticks());
        }
    }

    /// `RecordAuthResultSkipped()`.
    pub fn record_auth_result_skipped(&self) {
        self.record(ReauthResult::Skipped);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use std::cell::RefCell;

    struct RecordingHistogram(RefCell<Vec<(String, ReauthResult)>>);

    impl HistogramSink for RecordingHistogram {
        fn record_enumeration(&self, name: &str, value: ReauthResult) {
            self.0.borrow_mut().push((name.to_string(), value));
        }
    }

    fn authenticator(
        proxy: &Rc<DeviceAuthenticatorProxy>,
        clock: &TestClock,
        period: TimeDelta,
    ) -> DeviceAuthenticatorCommon {
        DeviceAuthenticatorCommon::new(proxy, Rc::new(clock.clone()), period, "", None)
    }

    #[test]
    fn need_authentication() {
        let period = TimeDelta::from_secs(60);
        let clock = TestClock::default();
        let proxy = DeviceAuthenticatorProxy::new();
        let other_proxy = DeviceAuthenticatorProxy::new();
        let first = authenticator(&proxy, &clock, period);
        let other_profile = authenticator(&other_proxy, &clock, period);

        first.record_authentication_time_if_successful(true);

        clock.advance(TimeDelta::from_secs(30));
        assert!(!first.needs_to_authenticate());
        assert!(other_profile.needs_to_authenticate());

        clock.advance(period);
        assert!(first.needs_to_authenticate());
    }

    #[test]
    fn need_authentication_immediately() {
        let clock = TestClock::default();
        let proxy = DeviceAuthenticatorProxy::new();
        let zero = authenticator(&proxy, &clock, TimeDelta::from_secs(0));

        zero.record_authentication_time_if_successful(true);
        assert!(zero.needs_to_authenticate());
    }

    #[test]
    fn failed_authentication_does_not_update_the_time() {
        let clock = TestClock::default();
        let proxy = DeviceAuthenticatorProxy::new();
        let auth = authenticator(&proxy, &clock, TimeDelta::from_secs(60));

        auth.record_authentication_time_if_successful(false);
        assert_eq!(proxy.get_last_good_auth_timestamp(), None);
        assert!(auth.needs_to_authenticate());
    }

    #[test]
    fn results_are_recorded_in_the_histogram() {
        let clock = TestClock::default();
        let proxy = DeviceAuthenticatorProxy::new();
        let histogram = Rc::new(RecordingHistogram(RefCell::new(Vec::new())));
        let auth = DeviceAuthenticatorCommon::new(
            &proxy,
            Rc::new(clock.clone()),
            TimeDelta::from_secs(60),
            "Test.Histogram",
            Some(histogram.clone()),
        );

        auth.record_authentication_time_if_successful(true);
        auth.record_authentication_time_if_successful(false);
        auth.record_auth_result_skipped();

        assert_eq!(
            *histogram.0.borrow(),
            vec![
                ("Test.Histogram".to_string(), ReauthResult::Success),
                ("Test.Histogram".to_string(), ReauthResult::Failure),
                ("Test.Histogram".to_string(), ReauthResult::Skipped),
            ]
        );
    }
}
