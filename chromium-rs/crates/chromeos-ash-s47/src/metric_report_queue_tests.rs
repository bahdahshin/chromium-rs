// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/metric_report_queue_unittest.cc`.

use std::cell::Cell;
use std::rc::Rc;

use chromeos_ash_s7::reporting_settings::ReportingSettings;
use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::components::reporting::proto::synced::metric_data::MetricData;
use chromium_proto::components::reporting::proto::synced::record_constants::{
    Destination, Priority,
};

use crate::metric_report_queue::{MetricReportQueue, RateSetting, ReportingContext};
use crate::metric_test_fakes::{fake_report_queue, FakeReportingSettings};

const RATE_SETTING_PATH: &str = "rate_path";
const RATE_MS: i32 = 10000;

fn default_rate() -> TimeDelta {
    TimeDelta::from_millis(100)
}

fn context(settings: &Rc<FakeReportingSettings>, queue: &TaskQueue) -> ReportingContext {
    ReportingContext {
        queue: queue.clone(),
        features: Rc::new(FeatureList::default()),
        settings: Rc::clone(settings) as Rc<dyn ReportingSettings>,
    }
}

fn record_with_timestamp(timestamp_ms: i64) -> MetricData {
    MetricData {
        timestamp_ms: Some(timestamp_ms),
        ..Default::default()
    }
}

/// `ManualUpload`.
#[test]
fn manual_upload() {
    let (report, handle) = fake_report_queue(Destination::UNDEFINED_DESTINATION);
    let record = record_with_timestamp(123456);
    let metric_report_queue = MetricReportQueue::new(report, Priority::SLOW_BATCH);

    let callback_called = Rc::new(Cell::new(false));
    let flag = Rc::clone(&callback_called);
    metric_report_queue.enqueue(record.clone(), Box::new(move |_status| flag.set(true)));
    {
        let log = handle.log.borrow();
        assert_eq!(log.reported.len(), 1);
        assert_eq!(log.reported[0].timestamp_ms(), record.timestamp_ms());
        assert_eq!(log.priorities, vec![Priority::SLOW_BATCH]);
    }
    assert!(callback_called.get());

    metric_report_queue.upload();
    assert_eq!(handle.log.borrow().flushes, vec![Priority::SLOW_BATCH]);
}

/// `ManualUploadWithTimer`.
#[test]
fn manual_upload_with_timer() {
    let settings = Rc::new(FakeReportingSettings::default());
    settings.set_integer(RATE_SETTING_PATH, RATE_MS);
    let task_queue = TaskQueue::default();
    let ctx = context(&settings, &task_queue);
    let (report, handle) = fake_report_queue(Destination::UNDEFINED_DESTINATION);
    let record = record_with_timestamp(123456);
    let metric_report_queue = MetricReportQueue::with_rate_control(
        report,
        Priority::SLOW_BATCH,
        RateSetting {
            path: RATE_SETTING_PATH,
            default_rate: default_rate(),
            rate_unit_to_ms: 1,
        },
        &ctx,
    );

    let callback_called = Rc::new(Cell::new(false));
    let flag = Rc::clone(&callback_called);
    metric_report_queue.enqueue(record.clone(), Box::new(move |_status| flag.set(true)));
    {
        let log = handle.log.borrow();
        assert_eq!(log.reported.len(), 1);
        assert_eq!(log.reported[0].timestamp_ms(), record.timestamp_ms());
        assert_eq!(log.priorities, vec![Priority::SLOW_BATCH]);
    }
    assert!(callback_called.get());

    let half_rate = TimeDelta::from_millis(i64::from(RATE_MS) / 2);
    task_queue.fast_forward_by(half_rate);
    metric_report_queue.upload();
    assert_eq!(handle.log.borrow().flushes.len(), 1);

    // Manual upload should have reset the timer so no upload should be expected
    // after the time is elapsed.
    task_queue.fast_forward_by(half_rate);
    assert_eq!(handle.log.borrow().flushes.len(), 1);

    // Full time elapsed after manual upload, new upload should be initiated.
    task_queue.fast_forward_by(half_rate);
    assert_eq!(handle.log.borrow().flushes.len(), 2);
}

/// `RateControlledFlush_TimeNotElapsed`.
#[test]
fn rate_controlled_flush_time_not_elapsed() {
    let settings = Rc::new(FakeReportingSettings::default());
    settings.set_integer(RATE_SETTING_PATH, RATE_MS);
    let task_queue = TaskQueue::default();
    let ctx = context(&settings, &task_queue);
    let (report, handle) = fake_report_queue(Destination::UNDEFINED_DESTINATION);
    let record = record_with_timestamp(123456);
    let metric_report_queue = MetricReportQueue::with_rate_control(
        report,
        Priority::SLOW_BATCH,
        RateSetting {
            path: RATE_SETTING_PATH,
            default_rate: default_rate(),
            rate_unit_to_ms: 1,
        },
        &ctx,
    );

    let callback_called = Rc::new(Cell::new(false));
    let flag = Rc::clone(&callback_called);
    metric_report_queue.enqueue(record.clone(), Box::new(move |_status| flag.set(true)));
    {
        let log = handle.log.borrow();
        assert_eq!(log.reported.len(), 1);
        assert_eq!(log.reported[0].timestamp_ms(), record.timestamp_ms());
        assert_eq!(log.priorities, vec![Priority::SLOW_BATCH]);
    }
    assert!(callback_called.get());

    task_queue.fast_forward_by(TimeDelta::from_millis(i64::from(RATE_MS) - 1));
    assert!(handle.log.borrow().flushes.is_empty());
}

/// `RateControlledFlush_TimeElapsed`.
#[test]
fn rate_controlled_flush_time_elapsed() {
    let settings = Rc::new(FakeReportingSettings::default());
    settings.set_integer(RATE_SETTING_PATH, RATE_MS);
    let task_queue = TaskQueue::default();
    let ctx = context(&settings, &task_queue);
    let (report, handle) = fake_report_queue(Destination::UNDEFINED_DESTINATION);
    let record = record_with_timestamp(123456);
    let metric_report_queue = MetricReportQueue::with_rate_control(
        report,
        Priority::SLOW_BATCH,
        RateSetting {
            path: RATE_SETTING_PATH,
            default_rate: default_rate(),
            rate_unit_to_ms: 1,
        },
        &ctx,
    );

    let callback_called = Rc::new(Cell::new(false));
    let flag = Rc::clone(&callback_called);
    metric_report_queue.enqueue(record.clone(), Box::new(move |_status| flag.set(true)));
    {
        let log = handle.log.borrow();
        assert_eq!(log.reported.len(), 1);
        assert_eq!(log.reported[0].timestamp_ms(), record.timestamp_ms());
        assert_eq!(log.priorities, vec![Priority::SLOW_BATCH]);
    }
    assert!(callback_called.get());

    task_queue.fast_forward_by(TimeDelta::from_millis(i64::from(RATE_MS)));
    assert_eq!(handle.log.borrow().flushes, vec![Priority::SLOW_BATCH]);
}

/// `GetDestination`.
#[test]
fn get_destination() {
    let (report, _handle) = fake_report_queue(Destination::TELEMETRY_METRIC);
    let metric_report_queue = MetricReportQueue::new(report, Priority::SLOW_BATCH);
    assert_eq!(
        metric_report_queue.get_destination(),
        Destination::TELEMETRY_METRIC
    );
}
