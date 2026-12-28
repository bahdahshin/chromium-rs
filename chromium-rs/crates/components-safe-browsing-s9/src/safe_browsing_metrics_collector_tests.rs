// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `safe_browsing_metrics_collector`, ported from
//! `safe_browsing_metrics_collector_unittest.cc`, with the same inputs and
//! expected values. The fixture stands in for the C++ `TaskEnvironment` with
//! mock time: `fast_forward_by` moves the clock and runs the daily logging
//! timer at each deadline it passes.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, List, Value};
use components_password_manager_s1::common::password_manager_pref_names::PASSWORD_LEAK_DETECTION_ENABLED;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::value_conv::{int64_to_value, time_to_value, value_to_int64};
use components_safe_browsing_s2::features::{
    EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY, HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING,
};
use components_safe_browsing_s3::safe_browsing_prefs::{
    prefs, set_extended_reporting_pref_for_tests, set_safe_browsing_state, SafeBrowsingState,
};

use super::*;
use crate::test_support::{make_prefs_with_managed, MemoryPrefStore};

fn register_test_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        prefs::SAFE_BROWSING_METRICS_LAST_LOG_TIME,
        int64_to_value(0),
        0,
        RegisteredPrefType::Int64,
    );
    registry.register_preference(
        prefs::SAFE_BROWSING_ENABLED,
        Value::Bool(true),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        prefs::SAFE_BROWSING_ENHANCED,
        Value::Bool(false),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED,
        Value::Bool(false),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        prefs::SAFE_BROWSING_EVENT_TIMESTAMPS,
        Value::Dict(Dict::new()),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        prefs::ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY,
        Value::Bool(false),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        PASSWORD_LEAK_DETECTION_ENABLED,
        Value::Bool(false),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        time_to_value(Time::default()),
        0,
        RegisteredPrefType::Time,
    );
    registry.register_preference(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        time_to_value(Time::default()),
        0,
        RegisteredPrefType::Time,
    );
}

/// The fixture of `SafeBrowsingMetricsCollectorTest`.
struct Fixture {
    collector: SafeBrowsingMetricsCollector,
    prefs: Rc<PrefService>,
    managed: Rc<MemoryPrefStore>,
    clock: TestClock,
    features: FeatureList,
}

impl Fixture {
    fn new() -> Self {
        Self::with_features(FeatureList::default())
    }

    /// The features are read at construction. The C++ test sets its
    /// `ScopedFeatureList` before it uses the collector, so the same order is
    /// kept here.
    fn with_features(features: FeatureList) -> Self {
        let (prefs, managed) = make_prefs_with_managed(register_test_prefs);
        let clock = TestClock::default();
        let collector = SafeBrowsingMetricsCollector::new(
            prefs.clone(),
            features.clone(),
            Rc::new(clock.clone()),
            Histograms::default(),
        );
        Self {
            collector,
            prefs,
            managed,
            clock,
            features,
        }
    }

    /// A new `HistogramTester`: the samples from now on are the ones it sees.
    fn new_tester(&self) -> Histograms {
        let tester = Histograms::default();
        self.collector.replace_histograms_for_test(tester.clone());
        tester
    }

    fn set_last_log_time(&self, time: Time) {
        self.prefs.set_int64(
            prefs::SAFE_BROWSING_METRICS_LAST_LOG_TIME,
            time.since_origin().in_secs(),
        );
    }

    fn set_state(&self, state: SafeBrowsingState) {
        set_safe_browsing_state(
            &self.prefs,
            &self.features,
            &self.clock,
            state,
            false,
            false,
        );
    }

    fn set_managed_pref(&self, path: &str, value: Value) {
        self.managed.set_value(path, value, 0);
    }

    fn remove_managed_pref(&self, path: &str) {
        self.managed.remove_value(path, 0);
    }

    fn now(&self) -> Time {
        self.clock.now()
    }

    /// `FastForwardBy`: moves the clock, and runs the daily logging timer at
    /// each deadline that the clock passes.
    fn fast_forward_by(&self, delta: TimeDelta) {
        let target: TimeTicks = self.clock.now_ticks() + delta;
        while let Some(deadline) = self.collector.logging_timer_deadline() {
            if deadline > target {
                break;
            }
            let now = self.clock.now_ticks();
            if deadline > now {
                self.clock.advance(deadline - now);
            }
            self.collector.run_logging_timer_if_due();
        }
        let now = self.clock.now_ticks();
        if target > now {
            self.clock.advance(target - now);
        }
    }

    fn fast_forward_and_add_event(&self, delta: TimeDelta, event_type: EventType) {
        self.fast_forward_by(delta);
        self.collector.add_safe_browsing_event_to_pref(event_type);
    }

    /// `GetTsFromUserStateAndEventType`: the timestamps as they are now.
    fn timestamps(&self, user_state: UserState, event_type: EventType) -> List {
        let state_dict = self.prefs.get_dict(prefs::SAFE_BROWSING_EVENT_TIMESTAMPS);
        let event_dict = match state_dict.get(&(user_state as i32).to_string()) {
            Some(Value::Dict(dict)) => dict.clone(),
            _ => panic!("no event dictionary"),
        };
        match event_dict.get(&(event_type as i32).to_string()) {
            Some(Value::List(list)) => list.clone(),
            _ => panic!("no timestamps"),
        }
    }

    fn set_time(&self, path: &str, time: Time) {
        self.prefs.set_time(path, time);
    }
}

/// `IsSortedInChronologicalOrder`.
fn is_sorted_in_chronological_order(timestamps: &List) -> bool {
    timestamps
        .windows(2)
        .all(|pair| value_to_int64(&pair[0]).unwrap_or(0) <= value_to_int64(&pair[1]).unwrap_or(0))
}

/// `HistogramTester::ExpectBucketCount`.
fn expect_bucket_count(histograms: &Histograms, name: &str, sample: i64, expected_count: usize) {
    assert_eq!(
        histograms.count(name, sample),
        expected_count,
        "{name} sample {sample}"
    );
}

/// `HistogramTester::ExpectTotalCount`.
fn expect_total_count(histograms: &Histograms, name: &str, expected_count: usize) {
    assert_eq!(histograms.total(name), expected_count, "{name} total");
}

/// `HistogramTester::ExpectUniqueSample`.
fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64, expected_count: usize) {
    assert_eq!(
        histograms.samples(name),
        vec![sample; expected_count],
        "{name}"
    );
}

/// `HistogramTester::GetAllSamples`: the buckets in order of their values.
fn all_samples(histograms: &Histograms, name: &str) -> Vec<(i64, usize)> {
    let mut buckets: BTreeMap<i64, usize> = BTreeMap::new();
    for sample in histograms.samples(name) {
        *buckets.entry(sample).or_insert(0) += 1;
    }
    buckets.into_iter().collect()
}

fn hours(n: i64) -> TimeDelta {
    TimeDelta::from_hours(n)
}

fn days(n: i64) -> TimeDelta {
    TimeDelta::from_days(n)
}

fn minutes(n: i64) -> TimeDelta {
    TimeDelta::from_minutes(n)
}

/// Rounds a time to whole seconds, as the prefs store it.
fn rounded(time: Time) -> Time {
    Time::from_origin(TimeDelta::from_secs(time.since_origin().in_secs()))
}

/// The enabled features of a `ScopedFeatureList` that enables `features`.
fn enable_features(features: &[&chromium_base::feature::Feature]) -> FeatureList {
    let mut list = FeatureList::default();
    for feature in features {
        list.set_enabled(feature, true);
    }
    list
}

#[test]
fn start_logging_last_logging_interval_longer_than_schedule_interval_with_sber_deprecation() {
    let features = enable_features(&[
        &EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY,
        &HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING,
    ]);
    let f = Fixture::with_features(features);
    let histograms = f.new_tester();
    f.set_last_log_time(f.now() - hours(25));
    f.set_state(SafeBrowsingState::EnhancedProtection);
    set_extended_reporting_pref_for_tests(&f.prefs, true);
    f.collector.start_logging();

    // Should log immediately.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        2,
        1,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        1,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        0,
    );

    f.fast_forward_by(hours(23));
    // Shouldn't log new data before the scheduled time.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        2,
        1,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        1,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        0,
    );

    f.fast_forward_by(hours(1));
    // Should log when the scheduled time arrives.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        2,
        2,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        2,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        0,
    );

    f.fast_forward_by(hours(24));
    // Should log when the scheduled time arrives.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        2,
        3,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        3,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        0,
    );

    // Should now detect SafeBrowsing as Managed.
    f.set_managed_pref(prefs::SAFE_BROWSING_ENABLED, Value::Bool(true));
    f.fast_forward_by(hours(24));
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        3,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        1,
    );
}

#[test]
fn start_logging_last_logging_interval_longer_than_schedule_interval_without_sber_deprecation() {
    let features = enable_features(&[]);
    let mut features = features;
    features.set_enabled(&EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY, false);
    let f = Fixture::with_features(features);
    let histograms = f.new_tester();
    f.set_last_log_time(f.now() - hours(25));
    f.set_state(SafeBrowsingState::StandardProtection);
    set_extended_reporting_pref_for_tests(&f.prefs, true);
    f.collector.start_logging();

    // Should log immediately.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        1,
        1,
    );
    expect_bucket_count(&histograms, "SafeBrowsing.Pref.Daily.Extended", 1, 1);
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        1,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        0,
    );

    f.fast_forward_by(hours(23));
    // Shouldn't log new data before the scheduled time.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        1,
        1,
    );
    expect_bucket_count(&histograms, "SafeBrowsing.Pref.Daily.Extended", 1, 1);
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        1,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        0,
    );

    f.fast_forward_by(hours(1));
    // Should log when the scheduled time arrives.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        1,
        2,
    );
    expect_bucket_count(&histograms, "SafeBrowsing.Pref.Daily.Extended", 1, 2);
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        2,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        0,
    );

    f.fast_forward_by(hours(24));
    // Should log when the scheduled time arrives.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        1,
        3,
    );
    expect_bucket_count(&histograms, "SafeBrowsing.Pref.Daily.Extended", 1, 3);
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        3,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        0,
    );

    // Should now detect SafeBrowsing as Managed.
    f.set_managed_pref(prefs::SAFE_BROWSING_ENABLED, Value::Bool(true));
    f.fast_forward_by(hours(24));
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        0,
        3,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
        1,
        1,
    );
}

#[test]
fn start_logging_last_logging_interval_shorter_than_schedule_interval() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_last_log_time(f.now() - hours(1));
    f.set_state(SafeBrowsingState::StandardProtection);
    f.collector.start_logging();

    // Should not log immediately because the last logging interval is shorter
    // than the interval.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        1,
        0,
    );

    f.fast_forward_by(hours(23));
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        1,
        1,
    );

    f.fast_forward_by(hours(24));
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        1,
        2,
    );
}

#[test]
fn start_logging_pref_change_between_logging() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_last_log_time(f.now() - hours(25));
    f.set_state(SafeBrowsingState::StandardProtection);
    f.collector.start_logging();

    expect_total_count(&histograms, "SafeBrowsing.Pref.Daily.SafeBrowsingState", 1);
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        1,
        1,
    );

    f.set_state(SafeBrowsingState::NoSafeBrowsing);
    f.fast_forward_by(hours(24));

    expect_total_count(&histograms, "SafeBrowsing.Pref.Daily.SafeBrowsingState", 2);
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Pref.Daily.SafeBrowsingState",
        0,
        1,
    );
}

#[test]
fn add_safe_browsing_event_to_pref_oldest_ts_removed() {
    let f = Fixture::new();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.collector
        .add_safe_browsing_event_to_pref(EventType::DatabaseInterstitialBypass);
    f.fast_forward_by(days(1));
    for _ in 0..29 {
        f.collector
            .add_safe_browsing_event_to_pref(EventType::DatabaseInterstitialBypass);
    }
    let timestamps = f.timestamps(
        UserState::EnhancedProtection,
        EventType::DatabaseInterstitialBypass,
    );
    assert_eq!(30, timestamps.len());
    assert!(is_sorted_in_chronological_order(&timestamps));

    f.fast_forward_by(days(1));
    f.collector
        .add_safe_browsing_event_to_pref(EventType::DatabaseInterstitialBypass);
    let timestamps = f.timestamps(
        UserState::EnhancedProtection,
        EventType::DatabaseInterstitialBypass,
    );
    assert_eq!(30, timestamps.len());
    assert!(is_sorted_in_chronological_order(&timestamps));
    // The oldest timestamp should be removed.
    assert_eq!(timestamps[0], timestamps[1]);
    // The newest timestamp should be added as the last element.
    assert_ne!(timestamps[28], timestamps[29]);
}

#[test]
fn add_safe_browsing_event_to_pref_safe_browsing_managed() {
    let f = Fixture::new();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.collector
        .add_safe_browsing_event_to_pref(EventType::DatabaseInterstitialBypass);
    f.set_managed_pref(prefs::SAFE_BROWSING_ENABLED, Value::Bool(true));
    f.collector
        .add_safe_browsing_event_to_pref(EventType::DatabaseInterstitialBypass);
    f.collector
        .add_safe_browsing_event_to_pref(EventType::DatabaseInterstitialBypass);

    let enhanced_timestamps = f.timestamps(
        UserState::EnhancedProtection,
        EventType::DatabaseInterstitialBypass,
    );
    assert_eq!(1, enhanced_timestamps.len());
    let managed_timestamps =
        f.timestamps(UserState::Managed, EventType::DatabaseInterstitialBypass);
    assert_eq!(2, managed_timestamps.len());
}

#[test]
fn log_enhanced_protection_disabled_metrics_get_last_bypass_event_type() {
    let f = Fixture::new();
    let run_test = |f: &Fixture, expected_latest_event_type: EventType| {
        let histograms = f.new_tester();
        // Changing enhanced protection to standard protection should log the
        // metric.
        f.set_state(SafeBrowsingState::StandardProtection);
        expect_unique_sample(
            &histograms,
            "SafeBrowsing.EsbDisabled.LastBypassEventType",
            expected_latest_event_type as i64,
            1,
        );

        // Changing standard protection to enhanced protection shouldn't log the
        // metric.
        f.set_state(SafeBrowsingState::EnhancedProtection);
        expect_total_count(
            &histograms,
            "SafeBrowsing.EsbDisabled.LastBypassEventType",
            1,
        );
    };

    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.fast_forward_and_add_event(hours(1), EventType::CsdInterstitialBypass);
    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.fast_forward_and_add_event(hours(1), EventType::CsdInterstitialBypass);
    f.fast_forward_by(hours(1));
    run_test(&f, EventType::CsdInterstitialBypass);

    f.fast_forward_and_add_event(hours(1), EventType::UrlRealTimeInterstitialBypass);
    run_test(&f, EventType::UrlRealTimeInterstitialBypass);

    f.fast_forward_and_add_event(hours(1), EventType::HashPrefixRealTimeInterstitialBypass);
    run_test(&f, EventType::HashPrefixRealTimeInterstitialBypass);

    f.fast_forward_and_add_event(
        days(7),
        EventType::AndroidSafebrowsingRealTimeInterstitialBypass,
    );
    run_test(&f, EventType::AndroidSafebrowsingRealTimeInterstitialBypass);

    f.fast_forward_and_add_event(days(7), EventType::AndroidSafebrowsingInterstitialBypass);
    run_test(&f, EventType::AndroidSafebrowsingInterstitialBypass);
}

#[test]
fn log_enhanced_protection_disabled_metrics_get_last_security_sensitive_event_type() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.fast_forward_and_add_event(
        hours(1),
        EventType::SecuritySensitiveSafeBrowsingInterstitial,
    );
    f.fast_forward_by(hours(1));

    // Changing enhanced protection to standard protection should log the metric.
    f.set_state(SafeBrowsingState::StandardProtection);
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastSecuritySensitiveEventType",
        EventType::SecuritySensitiveSafeBrowsingInterstitial as i64,
        1,
    );

    // Changing standard protection to enhanced protection shouldn't log the
    // metric.
    f.set_state(SafeBrowsingState::EnhancedProtection);
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastSecuritySensitiveEventType",
        EventType::SecuritySensitiveSafeBrowsingInterstitial as i64,
        1,
    );

    // Changing enhanced protection to no protection should log the metric.
    f.fast_forward_and_add_event(
        hours(1),
        EventType::SecuritySensitiveSafeBrowsingInterstitial,
    );
    f.fast_forward_by(days(1));
    f.set_state(SafeBrowsingState::NoSafeBrowsing);
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastSecuritySensitiveEventType",
        2,
    );

    // Changing no protection to enhanced protection shouldn't log the metric.
    f.set_state(SafeBrowsingState::EnhancedProtection);
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastSecuritySensitiveEventType",
        2,
    );
}

#[test]
fn log_enhanced_protection_disabled_metrics_get_last_enabled_interval() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.fast_forward_by(hours(1));
    f.set_state(SafeBrowsingState::StandardProtection);
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastEnabledInterval",
        0,
        1,
    );

    f.set_state(SafeBrowsingState::EnhancedProtection);
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastEnabledInterval",
        1,
    );

    f.fast_forward_by(days(1));
    f.set_state(SafeBrowsingState::NoSafeBrowsing);
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastEnabledInterval",
        1,
        1,
    );
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastEnabledInterval",
        2,
    );

    f.set_state(SafeBrowsingState::EnhancedProtection);
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastEnabledInterval",
        2,
    );

    f.fast_forward_by(days(7));
    f.set_state(SafeBrowsingState::StandardProtection);
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastEnabledInterval",
        7,
        1,
    );
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastEnabledInterval",
        3,
    );
}

#[test]
fn log_enhanced_protection_disabled_metrics_times_disabled_last28_days_suffixes() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    let validate_total_counts = |never: usize, short: usize, medium: usize, long: usize| {
        expect_total_count(
            &histograms,
            "SafeBrowsing.EsbDisabled.TimesDisabledLast28Days.NeverEnabled",
            never,
        );
        expect_total_count(
            &histograms,
            "SafeBrowsing.EsbDisabled.TimesDisabledLast28Days.ShortEnabled",
            short,
        );
        expect_total_count(
            &histograms,
            "SafeBrowsing.EsbDisabled.TimesDisabledLast28Days.MediumEnabled",
            medium,
        );
        expect_total_count(
            &histograms,
            "SafeBrowsing.EsbDisabled.TimesDisabledLast28Days.LongEnabled",
            long,
        );
    };

    f.set_managed_pref(prefs::SAFE_BROWSING_ENABLED, Value::Bool(true));
    f.remove_managed_pref(prefs::SAFE_BROWSING_ENABLED);
    validate_total_counts(0, 0, 0, 0);

    f.set_state(SafeBrowsingState::StandardProtection);
    validate_total_counts(1, 0, 0, 0);
    f.set_state(SafeBrowsingState::EnhancedProtection);
    validate_total_counts(1, 0, 0, 0);
    f.set_state(SafeBrowsingState::StandardProtection);
    validate_total_counts(1, 1, 0, 0);
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.fast_forward_by(minutes(59));
    validate_total_counts(1, 1, 0, 0);
    f.set_state(SafeBrowsingState::StandardProtection);
    validate_total_counts(1, 2, 0, 0);
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.fast_forward_by(hours(1));
    validate_total_counts(1, 2, 0, 0);
    f.set_state(SafeBrowsingState::StandardProtection);
    validate_total_counts(1, 2, 1, 0);
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.fast_forward_by(hours(23));
    validate_total_counts(1, 2, 1, 0);
    f.set_state(SafeBrowsingState::StandardProtection);
    validate_total_counts(1, 2, 2, 0);
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.fast_forward_by(days(1));
    validate_total_counts(1, 2, 2, 0);
    f.set_state(SafeBrowsingState::StandardProtection);
    validate_total_counts(1, 2, 2, 1);

    let name = |suffix: &str| format!("SafeBrowsing.EsbDisabled.TimesDisabledLast28Days.{suffix}");
    assert_eq!(
        all_samples(&histograms, &name("NeverEnabled")),
        vec![(1, 1)]
    );
    assert_eq!(
        all_samples(&histograms, &name("ShortEnabled")),
        vec![(2, 1), (3, 1)]
    );
    assert_eq!(
        all_samples(&histograms, &name("MediumEnabled")),
        vec![(4, 1), (5, 1)]
    );
    assert_eq!(all_samples(&histograms, &name("LongEnabled")), vec![(6, 1)]);
}

#[test]
fn log_enhanced_protection_disabled_metrics_times_disabled_last28_days_resets() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    for _ in 0..3 {
        f.set_state(SafeBrowsingState::EnhancedProtection);
        f.set_state(SafeBrowsingState::StandardProtection);
    }
    f.fast_forward_by(days(27));
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_state(SafeBrowsingState::StandardProtection);
    assert_eq!(
        all_samples(
            &histograms,
            "SafeBrowsing.EsbDisabled.TimesDisabledLast28Days.ShortEnabled"
        ),
        vec![(1, 1), (2, 1), (3, 1), (4, 1)]
    );

    // When we increase one more day, the first 3 disables get out of the range
    // of the past 28 days, so now we log that there have only been 2 disables
    // (the one yesterday and the one we're doing now).
    f.fast_forward_by(days(1));
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_state(SafeBrowsingState::StandardProtection);
    assert_eq!(
        all_samples(
            &histograms,
            "SafeBrowsing.EsbDisabled.TimesDisabledLast28Days.ShortEnabled"
        ),
        vec![(1, 1), (2, 2), (3, 1), (4, 1)]
    );

    // Increasing by 28 days removes all past disables from the range, so now we
    // log that there has only been 1 disable in the past 28 days (the one we're
    // doing that is causing this log).
    f.fast_forward_by(days(28));
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_state(SafeBrowsingState::StandardProtection);
    assert_eq!(
        all_samples(
            &histograms,
            "SafeBrowsing.EsbDisabled.TimesDisabledLast28Days.ShortEnabled"
        ),
        vec![(1, 2), (2, 2), (3, 1), (4, 1)]
    );
}

#[test]
fn log_enhanced_protection_disabled_metrics_not_logged_if_no_event() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_state(SafeBrowsingState::StandardProtection);
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastBypassEventType",
        0,
    );
}

#[test]
fn log_enhanced_protection_disabled_metrics_not_logged_if_hit_quota_limit() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.set_state(SafeBrowsingState::StandardProtection);
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastBypassEventType",
        1,
    );

    f.fast_forward_by(days(1));
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_state(SafeBrowsingState::StandardProtection);
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastBypassEventType",
        2,
    );

    f.fast_forward_by(days(1));
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_state(SafeBrowsingState::StandardProtection);
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastBypassEventType",
        3,
    );

    f.fast_forward_by(days(1));
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_state(SafeBrowsingState::StandardProtection);
    // The metric is not logged because it is already logged 3 times in a week.
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastBypassEventType",
        3,
    );

    f.fast_forward_by(days(7));
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_state(SafeBrowsingState::StandardProtection);
    // The metric is logged again because the oldest entry is more than 7 days
    // ago.
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastBypassEventType",
        4,
    );
}

#[test]
fn log_enhanced_protection_disabled_metrics_not_logged_if_managed() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.set_managed_pref(prefs::SAFE_BROWSING_ENABLED, Value::Bool(false));
    expect_total_count(
        &histograms,
        "SafeBrowsing.EsbDisabled.LastBypassEventType",
        0,
    );
}

#[test]
fn log_daily_event_metrics_logged_daily() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_last_log_time(f.now());
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.collector.start_logging();

    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.fast_forward_and_add_event(hours(1), EventType::CsdInterstitialBypass);
    f.fast_forward_and_add_event(hours(1), EventType::UrlRealTimeInterstitialBypass);
    f.fast_forward_and_add_event(hours(1), EventType::HashPrefixRealTimeInterstitialBypass);
    f.fast_forward_and_add_event(
        hours(1),
        EventType::AndroidSafebrowsingRealTimeInterstitialBypass,
    );
    f.fast_forward_and_add_event(hours(1), EventType::AndroidSafebrowsingInterstitialBypass);
    f.fast_forward_and_add_event(
        hours(1),
        EventType::SecuritySensitiveSafeBrowsingInterstitial,
    );
    f.fast_forward_and_add_event(
        hours(1),
        EventType::SecuritySensitiveSafeBrowsingInterstitial,
    );
    f.fast_forward_by(days(1));

    expect_total_count(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        1,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        7,
        1,
    );
    expect_total_count(
        &histograms,
        "SafeBrowsing.Daily.SecuritySensitiveCountLast28Days.EnhancedProtection.AllEvents",
        1,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Daily.SecuritySensitiveCountLast28Days.EnhancedProtection.AllEvents",
        2,
        1,
    );

    f.fast_forward_and_add_event(hours(1), EventType::CsdInterstitialBypass);
    f.fast_forward_by(days(1));
    expect_total_count(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        2,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        8,
        1,
    );

    f.fast_forward_by(days(1));
    expect_total_count(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        3,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        8,
        2,
    );
}

#[test]
fn log_daily_event_metrics_does_not_count_old_event() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_last_log_time(f.now());
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.collector.start_logging();

    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.fast_forward_by(days(1));
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        0,
        0,
    );
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        1,
        1,
    );

    f.fast_forward_by(days(28));
    // The event is older than 28 days, so it shouldn't be counted.
    expect_bucket_count(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        0,
        1,
    );
}

#[test]
fn log_daily_event_metrics_switch_between_different_user_state() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_last_log_time(f.now());
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.collector.start_logging();

    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.fast_forward_by(days(1));
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.EnhancedProtection.AllEvents",
        1,
        1,
    );

    f.set_state(SafeBrowsingState::StandardProtection);
    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.fast_forward_by(days(1));
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Daily.BypassCountLast28Days.StandardProtection.AllEvents",
        2,
        1,
    );
}

#[test]
fn remove_old_events_from_pref_old_events_removed() {
    let f = Fixture::new();
    f.set_last_log_time(f.now());
    f.set_state(SafeBrowsingState::StandardProtection);
    f.collector.start_logging();

    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    f.fast_forward_and_add_event(days(1), EventType::CsdInterstitialBypass);
    f.fast_forward_by(days(30));

    let db_timestamps = f.timestamps(
        UserState::StandardProtection,
        EventType::DatabaseInterstitialBypass,
    );
    // The event is removed from pref because it was logged more than 30 days.
    assert_eq!(0, db_timestamps.len());

    let csd_timestamps = f.timestamps(
        UserState::StandardProtection,
        EventType::CsdInterstitialBypass,
    );
    // The CSD event is still in pref because it was logged less than 30 days.
    assert_eq!(1, csd_timestamps.len());

    f.fast_forward_by(days(1));
    // The CSD event is also removed because it was logged more than 30 days now.
    let csd_timestamps = f.timestamps(
        UserState::StandardProtection,
        EventType::CsdInterstitialBypass,
    );
    assert_eq!(0, csd_timestamps.len());
}

#[test]
fn get_user_state() {
    let f = Fixture::new();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    assert_eq!(UserState::EnhancedProtection, f.collector.get_user_state());

    f.set_state(SafeBrowsingState::StandardProtection);
    assert_eq!(UserState::StandardProtection, f.collector.get_user_state());

    f.set_managed_pref(prefs::SAFE_BROWSING_ENABLED, Value::Bool(true));
    assert_eq!(UserState::Managed, f.collector.get_user_state());

    f.remove_managed_pref(prefs::SAFE_BROWSING_ENABLED);
    f.set_managed_pref(prefs::SAFE_BROWSING_ENHANCED, Value::Bool(true));
    assert_eq!(UserState::Managed, f.collector.get_user_state());
}

#[test]
fn get_latest_event_timestamp() {
    let f = Fixture::new();
    assert_eq!(
        None,
        f.collector
            .get_latest_event_timestamp(EventType::DatabaseInterstitialBypass)
    );

    // Timestamps are rounded to second when stored in prefs.
    let rounded_time = rounded(f.now());
    f.fast_forward_and_add_event(hours(1), EventType::DatabaseInterstitialBypass);
    assert_eq!(
        Some(rounded_time + hours(1)),
        f.collector
            .get_latest_event_timestamp(EventType::DatabaseInterstitialBypass)
    );

    f.fast_forward_by(days(1));
    assert_eq!(
        Some(rounded_time + hours(1)),
        f.collector
            .get_latest_event_timestamp(EventType::DatabaseInterstitialBypass)
    );
}

#[test]
fn get_latest_security_sensitive_event_timestamp() {
    let f = Fixture::new();
    assert_eq!(
        None,
        f.collector.get_latest_security_sensitive_event_timestamp()
    );

    // Timestamps are rounded to second when stored in prefs.
    let rounded_time = rounded(f.now());

    // Add one security sensitive event.
    f.fast_forward_and_add_event(hours(1), EventType::SecuritySensitiveDownload);
    assert_eq!(
        Some(rounded_time + hours(1)),
        f.collector.get_latest_security_sensitive_event_timestamp()
    );

    // Add another security sensitive event.
    f.fast_forward_and_add_event(hours(1), EventType::SecuritySensitivePasswordProtection);
    assert_eq!(
        Some(rounded_time + hours(2)),
        f.collector.get_latest_security_sensitive_event_timestamp()
    );

    f.fast_forward_by(days(1));
    assert_eq!(
        Some(rounded_time + hours(2)),
        f.collector.get_latest_security_sensitive_event_timestamp()
    );
}

#[test]
fn protego_request_is_not_logged_when_esb_is_not_enabled() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::StandardProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() - minutes(30),
    );
    f.collector.start_logging();
    expect_total_count(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        0,
    );
}

#[test]
fn protego_request_logs_none_if_not_recorded_before_first_run_of_collector() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        Time::default(),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::NoPing as i64,
        1,
    );
}

#[test]
fn protego_request_logs_with_token_when_ping_since_previous_log_time() {
    let f = Fixture::new();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.collector.start_logging();
    let histograms = f.new_tester();
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() + minutes(30),
    );
    f.fast_forward_by(days(1));
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::WithToken as i64,
        1,
    );
}

#[test]
fn protego_request_logs_without_token_when_ping_since_previous_log_time() {
    let f = Fixture::new();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.collector.start_logging();
    let histograms = f.new_tester();
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() + minutes(30),
    );
    f.fast_forward_by(days(1));
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::WithoutToken as i64,
        1,
    );
}

#[test]
fn protego_request_logs_with_token_when_ping_more_recent_than_without_token() {
    let f = Fixture::new();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.collector.start_logging();
    let histograms = f.new_tester();
    let time_of_ping_without_token = f.now() + minutes(30);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        time_of_ping_without_token,
    );
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        time_of_ping_without_token + minutes(1),
    );
    f.fast_forward_by(days(1));
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::WithToken as i64,
        1,
    );
}

#[test]
fn protego_request_logs_without_token_when_ping_more_recent_than_with_token() {
    let f = Fixture::new();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.collector.start_logging();
    let histograms = f.new_tester();
    let time_of_ping_with_token = f.now() + minutes(30);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        time_of_ping_with_token,
    );
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        time_of_ping_with_token + minutes(1),
    );
    f.fast_forward_by(days(1));
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::WithoutToken as i64,
        1,
    );
}

#[test]
fn protego_request_logs_none_when_no_ping_with_token_since_previous_log_time() {
    let f = Fixture::new();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() + minutes(30),
    );
    f.fast_forward_by(minutes(35));
    f.collector.start_logging();
    // Ignore histogram values logged before now.
    let histograms = f.new_tester();
    f.fast_forward_by(days(1));
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::NoPing as i64,
        1,
    );
}

#[test]
fn protego_request_logs_none_when_no_ping_without_token_since_previous_log_time() {
    let f = Fixture::new();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() + minutes(30),
    );
    f.fast_forward_by(minutes(35));
    f.collector.start_logging();
    // Ignore histogram values logged before now.
    let histograms = f.new_tester();
    f.fast_forward_by(days(1));
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::NoPing as i64,
        1,
    );
}

#[test]
fn protego_request_logs_with_token_when_ping_before_collector_has_ever_run() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() - days(1) - minutes(30),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::WithToken as i64,
        1,
    );
}

#[test]
fn protego_request_logs_without_token_when_ping_before_collector_has_ever_run() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - days(1) - minutes(30),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::WithoutToken as i64,
        1,
    );
}

#[test]
fn new_protego_request_logs_with_token_when_with_token_was_send_within_last_24_hrs() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() - minutes(30),
    );
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - minutes(10),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours2",
        ProtegoPingType::WithToken as i64,
        1,
    );
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
        ProtegoPingType::WithoutToken as i64,
        1,
    );
}

#[test]
fn new_protego_request_logs_without_token_when_without_token_was_send_within_last_24_hrs() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - minutes(10),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours2",
        ProtegoPingType::WithoutToken as i64,
        1,
    );
}

#[test]
fn new_protego_request_logs_with_token_when_no_ping_was_send_within_last_24_hrs() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - days(1) - minutes(30),
    );
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() - days(1) - minutes(40),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours2",
        ProtegoPingType::NoPing as i64,
        1,
    );
}

#[test]
fn protego_request_logs_with_token_when_with_token_was_sent_within_last7_days() {
    // This test shows that a ping within the last 7 days is logged to the
    // histogram and that the logic records a ping with a token preferentially
    // over a ping without a token.
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() - days(7) + TimeDelta::from_secs(1),
    );
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - minutes(10),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast7Days",
        ProtegoPingType::WithToken as i64,
        1,
    );
}

#[test]
fn protego_request_logs_without_token_when_without_token_was_sent_within_last7_days() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - days(7) + TimeDelta::from_secs(1),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast7Days",
        ProtegoPingType::WithoutToken as i64,
        1,
    );
}

#[test]
fn protego_request_logs_none_when_no_ping_was_sent_within_last7_days() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - days(7),
    );
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() - days(7),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast7Days",
        ProtegoPingType::NoPing as i64,
        1,
    );
}

#[test]
fn protego_request_logs_with_token_when_with_token_was_sent_within_last28_days() {
    // This test shows that a ping within the last 7 days is logged to the
    // histogram and that the logic records a ping with a token preferentially
    // over a ping without a token.
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() - days(7) + TimeDelta::from_secs(1),
    );
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - minutes(10),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast28Days",
        ProtegoPingType::WithToken as i64,
        1,
    );
}

#[test]
fn protego_request_logs_without_token_when_without_token_was_sent_within_last28_days() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - days(28) + TimeDelta::from_secs(1),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast28Days",
        ProtegoPingType::WithoutToken as i64,
        1,
    );
}

#[test]
fn protego_request_logs_none_when_no_ping_was_sent_within_last28_days() {
    let f = Fixture::new();
    let histograms = f.new_tester();
    f.set_state(SafeBrowsingState::EnhancedProtection);
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        f.now() - days(28),
    );
    f.set_time(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        f.now() - days(28),
    );
    f.collector.start_logging();
    expect_unique_sample(
        &histograms,
        "SafeBrowsing.Enhanced.ProtegoRequestSentInLast28Days",
        ProtegoPingType::NoPing as i64,
        1,
    );
}
