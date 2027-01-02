// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/usage_telemetry_periodic_collector_base_unittest.cc`.

use chromium_base::time::TimeDelta;

use crate::metric_report_queue::RateSetting;
use crate::metric_test_fakes::{telemetry_data_record, CollectorEnv};
use crate::usage_telemetry_periodic_collector_base::UsageTelemetryPeriodicCollectorBase;

const RATE_SETTING_PATH: &str = "rate_setting_path";

fn default_interval() -> TimeDelta {
    TimeDelta::from_minutes(2)
}

fn interval() -> TimeDelta {
    TimeDelta::from_minutes(5)
}

fn rate() -> RateSetting<'static> {
    RateSetting {
        path: RATE_SETTING_PATH,
        default_rate: default_interval(),
        rate_unit_to_ms: 1,
    }
}

/// `CollectUsageTelemetryWithDefaultRate`.
#[test]
fn collect_usage_telemetry_with_default_rate() {
    let env = CollectorEnv::new();
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(telemetry_data_record()));
    let collector = UsageTelemetryPeriodicCollectorBase::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        rate(),
    );
    assert_eq!(env.collect_calls(), 0);

    // Advance timer and verify data is collected.
    env.queue.fast_forward_by(default_interval());
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    drop(collector);
}

/// `CollectUsageTelemetryWithRateSetting`.
#[test]
fn collect_usage_telemetry_with_rate_setting() {
    let env = CollectorEnv::new();
    env.settings
        .set_integer(RATE_SETTING_PATH, interval().in_millis() as i32);
    env.sampler
        .borrow_mut()
        .set_metric_data(Some(telemetry_data_record()));
    let collector = UsageTelemetryPeriodicCollectorBase::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        rate(),
    );
    assert_eq!(env.collect_calls(), 0);

    // Advance timer and verify data is collected.
    env.queue.fast_forward_by(interval());
    assert_eq!(env.collect_calls(), 1);
    env.queue.run_until_idle();
    let reported = env.take_reported();
    assert!(reported.has_timestamp_ms());
    assert!(reported.has_telemetry_data());
    drop(collector);
}

/// `NoMetricData`.
#[test]
fn no_metric_data() {
    let env = CollectorEnv::new();
    env.settings
        .set_integer(RATE_SETTING_PATH, interval().in_millis() as i32);
    let collector = UsageTelemetryPeriodicCollectorBase::new(
        &env.ctx,
        env.sampler.clone(),
        env.metric_report_queue.clone(),
        rate(),
    );
    assert_eq!(env.collect_calls(), 0);

    // Advance timer and verify no data is reported.
    env.queue.fast_forward_by(interval());
    env.queue.run_until_idle();
    assert!(env.reported_is_empty());
    drop(collector);
}
