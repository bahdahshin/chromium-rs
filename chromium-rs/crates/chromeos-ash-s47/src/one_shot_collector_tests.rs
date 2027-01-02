// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/one_shot_collector_unittest.cc`.

use chromium_base::time::TimeDelta;
use chromium_proto::components::reporting::proto::synced::record_constants::Destination;

use crate::metric_report_queue::EnableSetting;
use crate::metric_test_fakes::{
    enable, flag_callback, info_data_record, telemetry_data_record, CollectorEnv,
    ENABLE_SETTING_PATH,
};
use crate::one_shot_collector::{OneShotCollector, NO_METRIC_DATA_METRICS_NAME};

/// `InitiallyEnabled`.
#[test]
fn initially_enabled() {
    let env = CollectorEnv::new();
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(telemetry_data_record()));
    let (callback, done) = flag_callback();
    let collector = OneShotCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        callback,
    );

    // Setting is initially enabled, data is being collected.
    assert_eq!(env.collect_calls(), 1);

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, false);
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    // No more data should be collected even if the setting was disabled then
    // re-enabled.
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    assert!(done.get());

    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    assert!(!reported.telemetry_data().has_is_event_driven());
    assert!(env.reported_is_empty());

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, false);
    collector.collect(true);
    // No new data collection, setting is disabled.
    assert_eq!(env.collect_calls(), 1);

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    collector.collect(true);
    // Number of collection calls increased by one, setting is enabled and manual
    // collection called.
    assert_eq!(env.collect_calls(), 2);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    assert!(reported.telemetry_data().is_event_driven());
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
}

/// `InitiallyEnabled_Delayed`.
#[test]
fn initially_enabled_delayed() {
    let init_delay = TimeDelta::from_minutes(2);
    let env = CollectorEnv::new();
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(telemetry_data_record()));
    let (callback, done) = flag_callback();
    let collector = OneShotCollector::with_init_delay(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        init_delay,
        callback,
    );

    let elapsed = TimeDelta::from_secs(90);
    env.queue.fast_forward_by(elapsed);
    // `init_delay` is not elapsed yet.
    assert_eq!(env.collect_calls(), 0);

    collector.collect(true);
    // Data manually collected before `init_delay`.
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    assert!(reported.telemetry_data().is_event_driven());
    assert!(env.reported_is_empty());

    env.queue.fast_forward_by(init_delay - elapsed);
    // Setting is initially enabled and `init_delay` elapsed, data is collected.
    assert_eq!(env.collect_calls(), 2);

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, false);
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    // No more data should be collected even if the setting was disabled then
    // re-enabled.
    assert_eq!(env.collect_calls(), 2);
    env.queue.run_until_idle();
    assert!(done.get());
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}

/// `NoMetricData`.
#[test]
fn no_metric_data() {
    let env = CollectorEnv::new();
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    env.sampler.borrow_mut().set_metric_data(None);
    let collector = OneShotCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        Box::new(|_status| {}),
    );

    // Setting is initially enabled, data is being collected.
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    assert!(env.reported_is_empty());
    assert_eq!(
        env.histograms.count(
            NO_METRIC_DATA_METRICS_NAME,
            i64::from(Destination::UNDEFINED_DESTINATION.0)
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
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(info_data_record()));
    let collector = OneShotCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        Box::new(|_status| {}),
    );

    // Setting is initially disabled, no data is collected.
    assert_eq!(env.collect_calls(), 0);

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    // Setting is enabled, data is being collected.
    assert_eq!(env.collect_calls(), 1);

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, false);
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    // No more data should be collected even if the setting was disabled then
    // re-enabled.
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_info_data());
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}

/// `InitiallyDisabled_Delayed`.
#[test]
fn initially_disabled_delayed() {
    let init_delay = TimeDelta::from_minutes(1);
    let env = CollectorEnv::new();
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, false);
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(info_data_record()));
    let collector = OneShotCollector::with_init_delay(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        init_delay,
        Box::new(|_status| {}),
    );

    env.queue.fast_forward_by(init_delay);
    // Setting is initially disabled, no data is collected.
    assert_eq!(env.collect_calls(), 0);

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    // Setting is enabled, data is being collected.
    assert_eq!(env.collect_calls(), 1);

    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, false);
    env.settings
        .set_reporting_enabled(ENABLE_SETTING_PATH, true);
    // No more data should be collected even if the setting was disabled then
    // re-enabled.
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_info_data());
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}

/// `DefaultEnabled`.
#[test]
fn default_enabled() {
    let env = CollectorEnv::new();
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(info_data_record()));
    let (callback, done) = flag_callback();
    let collector = OneShotCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        EnableSetting {
            path: "invalid/path",
            default_value: true,
        },
        callback,
    );

    // Setting is enabled by default, data is being collected.
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    assert!(done.get());
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_info_data());
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}

/// `DefaultDisabled`.
#[test]
fn default_disabled() {
    let env = CollectorEnv::new();
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(info_data_record()));
    let collector = OneShotCollector::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        enable(false),
        Box::new(|_status| {}),
    );
    env.queue.run_until_idle();
    // Setting is disabled by default, no data is collected.
    assert_eq!(env.collect_calls(), 0);
    assert!(env.reported_is_empty());
    assert_eq!(env.histograms.total(NO_METRIC_DATA_METRICS_NAME), 0);
    drop(collector);
}
