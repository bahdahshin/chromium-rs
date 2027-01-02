// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/periodic_collector_unittest.cc`.

use chromium_base::time::TimeDelta;

use crate::metric_report_queue::{EnableSetting, RateSetting};
use crate::metric_test_fakes::{
    enable, event_data_record, info_data_record, telemetry_data_record, CollectorEnv,
    ENABLE_SETTING_PATH,
};
use crate::periodic_collector::{PeriodicCollector, NO_METRIC_DATA_METRICS_NAME};

const RATE_SETTING_PATH: &str = "rate_path";

/// `interval` of the C++ test: 10 seconds.
fn interval() -> TimeDelta {
    TimeDelta::from_millis(10000)
}

/// `interval / 2` of the C++ test: 5 seconds.
fn half_interval() -> TimeDelta {
    TimeDelta::from_millis(5000)
}

fn rate(default_rate: TimeDelta) -> RateSetting<'static> {
    RateSetting {
        path: RATE_SETTING_PATH,
        default_rate,
        rate_unit_to_ms: 1,
    }
}

/// `InitiallyEnabled`.
#[test]
fn initially_enabled() {
    let env = CollectorEnv::new();
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    env.settings
        .set_integer(RATE_SETTING_PATH, interval().in_millis() as i32);
    let metric_data_list = [
        telemetry_data_record(),
        info_data_record(),
        event_data_record(),
        {
            let mut record = telemetry_data_record();
            record.event_data = Some(Default::default());
            record
        },
        {
            let mut record = info_data_record();
            record.event_data = Some(Default::default());
            record
        },
    ];
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(metric_data_list[0].clone()));
    let collector = PeriodicCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        rate(half_interval()),
    );

    // One initial collection at startup.
    assert_eq!(env.collect_calls(), 1);

    // Expected calls count initialized to 1 to reflect the initial collection.
    let mut expected_collect_calls = 1;
    for i in 0..2 {
        env.sampler
            .borrow_mut()
            .set_metric_data(Some(metric_data_list[i + 1].clone()));
        // 5 secs elapsed, no new data collected.
        env.queue.fast_forward_by(half_interval());
        assert_eq!(env.collect_calls(), expected_collect_calls);
        expected_collect_calls += 1;

        // 10 secs elapsed, data should be collected.
        env.queue.fast_forward_by(half_interval());
        assert_eq!(env.collect_calls(), expected_collect_calls);
    }

    env.sampler
        .borrow_mut()
        .set_metric_data(Some(metric_data_list[3].clone()));
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, false);
    // Setting disabled, no data should be collected.
    env.queue.fast_forward_by(interval());
    assert_eq!(env.collect_calls(), expected_collect_calls);

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    // Initial collection at policy enablement.
    expected_collect_calls += 1;
    assert_eq!(env.collect_calls(), expected_collect_calls);

    env.sampler
        .borrow_mut()
        .set_metric_data(Some(metric_data_list[4].clone()));
    // Setting enabled, data should be collected after interval.
    env.queue.fast_forward_by(half_interval());
    assert_eq!(env.collect_calls(), expected_collect_calls);
    expected_collect_calls += 1;
    env.queue.fast_forward_by(half_interval());
    assert_eq!(env.collect_calls(), expected_collect_calls);

    for metric_data in &metric_data_list {
        let reported = env.take_reported();
        assert!(reported.has_timestamp_ms());
        assert_eq!(
            reported.has_telemetry_data(),
            metric_data.has_telemetry_data()
        );
        assert_eq!(reported.has_info_data(), metric_data.has_info_data());
        assert_eq!(reported.has_event_data(), metric_data.has_event_data());
    }
    env.queue.run_until_idle();
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}

/// `InitiallyEnabled_Delayed`.
#[test]
fn initially_enabled_delayed() {
    let init_delay = TimeDelta::from_minutes(1);
    let env = CollectorEnv::new();
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    env.settings
        .set_integer(RATE_SETTING_PATH, interval().in_millis() as i32);
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(telemetry_data_record()));
    let collector = PeriodicCollector::with_init_delay(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        rate(half_interval()),
        init_delay,
    );

    // No collection since the init delay is not elapsed.
    assert_eq!(env.collect_calls(), 0);

    env.queue.fast_forward_by(interval());
    // Only interval is elapsed which is less than init delay so still no
    // collection.
    assert_eq!(env.collect_calls(), 0);

    collector.collect(true);
    // `init_delay` not elapsed but manual collection is triggered.
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    assert!(reported.telemetry_data().is_event_driven());
    assert!(env.reported_is_empty());

    env.queue.fast_forward_by(init_delay - interval());
    // One initial collection when the init delay is elapsed.
    assert_eq!(env.collect_calls(), 2);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    assert!(!reported.telemetry_data().is_event_driven());

    env.queue.run_until_idle();
    assert!(env.reported_is_empty());
    env.sampler.borrow_mut().set_metric_data(None);
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}

/// `NoMetricData`.
#[test]
fn no_metric_data() {
    let env = CollectorEnv::new();
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    env.settings
        .set_integer(RATE_SETTING_PATH, interval().in_millis() as i32);
    env.sampler.borrow_mut().set_metric_data(None);
    let collector = PeriodicCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        rate(half_interval()),
    );

    // One initial collection at startup.
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    assert!(env.reported_is_empty());
    assert_eq!(
        env.histograms.count(
            NO_METRIC_DATA_METRICS_NAME,
            i64::from(env.metric_report_queue.get_destination().0)
        ),
        1
    );
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 1);
    drop(collector);
}

/// `InitiallyDisabled`.
#[test]
fn initially_disabled() {
    let env = CollectorEnv::new();
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, false);
    env.settings
        .set_integer(RATE_SETTING_PATH, interval().in_millis() as i32);
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(telemetry_data_record()));
    let collector = PeriodicCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        rate(half_interval()),
    );

    env.queue.fast_forward_by(interval());
    // Setting is disabled, no data collected.
    assert_eq!(env.collect_calls(), 0);

    collector.collect(true);
    // Manual collection is triggered but reporting is disabled.
    assert_eq!(env.collect_calls(), 0);

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    // One initial collection at policy enablement.
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    assert!(!reported.telemetry_data().has_is_event_driven());

    env.queue.fast_forward_by(half_interval());
    collector.collect(true);
    // `interval` not elapsed but manual collection is triggered.
    assert_eq!(env.collect_calls(), 2);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    assert!(reported.telemetry_data().is_event_driven());

    env.queue.fast_forward_by(half_interval());
    // 1 collection at policy enablement + 1 manual collection  + 1 collection
    // after interval.
    assert_eq!(env.collect_calls(), 3);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    assert!(!reported.telemetry_data().has_is_event_driven());

    env.queue.run_until_idle();
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}

/// `DefaultEnabled`.
#[test]
fn default_enabled() {
    let env = CollectorEnv::new();
    env.settings
        .set_integer(RATE_SETTING_PATH, interval().in_millis() as i32);
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(telemetry_data_record()));
    let collector = PeriodicCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        EnableSetting {
            path: "invalid/path",
            default_value: true,
        },
        rate(half_interval()),
    );

    // One initial collection at startup.
    assert_eq!(env.collect_calls(), 1);
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(event_data_record()));

    // 10 secs elapsed, data should be collected.
    env.queue.fast_forward_by(interval());
    // 1 collection at startup + 1 collection after interval.
    assert_eq!(env.collect_calls(), 2);
    env.queue.run_until_idle();

    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(!reported.has_telemetry_data());
    assert!(reported.has_event_data());

    env.queue.run_until_idle();
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}

/// `DefaultDisabled`.
#[test]
fn default_disabled() {
    let env = CollectorEnv::new();
    env.settings
        .set_integer(RATE_SETTING_PATH, interval().in_millis() as i32);
    let collector = PeriodicCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        EnableSetting {
            path: "invalid/path",
            default_value: false,
        },
        rate(half_interval()),
    );
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(telemetry_data_record()));
    env.queue.fast_forward_by(interval());
    env.queue.run_until_idle();
    // Setting is disabled by default, no data collected.
    assert_eq!(env.collect_calls(), 0);
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}
