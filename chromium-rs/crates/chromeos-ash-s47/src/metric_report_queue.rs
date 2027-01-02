// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/metric_report_queue.h` and
//! `.cc`.
//!
//! [`MetricReportQueue`] sends metric data to a [`ReportQueue`] of
//! `components/reporting`. The C++ class is shared by its collectors through a
//! raw pointer; here it is an `Rc` handle.
//!
//! The rate controller calls the flush of the queue through a weak pointer, so
//! the queue does not keep itself alive.
//!
//! ## Differences from the C++
//! - `DVLOG` messages of the enqueue and flush callbacks are not ported.
//! - The report queue is a `RefCell`, because [`ReportQueue::flush`] takes
//!   `&mut self`. A flush that finds the queue busy, because it runs inside an
//!   enqueue whose callback asks for it, is done when that enqueue returns.
//! - The C++ histogram functions become the histograms of the report queue, see
//!   [`MetricReportQueue::histograms`].

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s10::metric_rate_controller::MetricRateController;
use chromeos_ash_s7::reporting_settings::ReportingSettings;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::reporting::proto::synced::metric_data::{
    MetricData, MetricData_MetricTypeOneof,
};
use chromium_proto::components::reporting::proto::synced::record_constants::{
    Destination, Priority,
};
use components_reporting_s2::report_queue::{EnqueueCallback, ReportQueue};

/// What the C++ code reads from the global state: the sequence that posts
/// the timers, the feature state, and the reporting settings.
#[derive(Clone)]
pub struct ReportingContext {
    /// The sequence of the C++ current default task runner.
    pub queue: TaskQueue,
    /// The feature state that the rate controllers read.
    pub features: Rc<FeatureList>,
    /// The metrics reporting settings.
    pub settings: Rc<dyn ReportingSettings>,
}

/// A reporting setting that turns a collector on or off, with its default.
#[derive(Clone, Copy, Debug)]
pub struct EnableSetting<'a> {
    /// The path of the setting.
    pub path: &'a str,
    /// The value used when the setting is not set.
    pub default_value: bool,
}

/// A reporting setting that gives the collection rate, with its default.
#[derive(Clone, Copy, Debug)]
pub struct RateSetting<'a> {
    /// The path of the setting.
    pub path: &'a str,
    /// The rate used when the setting is not set or is too low.
    pub default_rate: TimeDelta,
    /// Multiplies the rate in the setting to give milliseconds.
    pub rate_unit_to_ms: i64,
}

/// `reporting::MetricReportQueue`.
#[derive(Clone)]
pub struct MetricReportQueue {
    inner: Rc<QueueInner>,
}

struct QueueInner {
    report_queue: RefCell<Box<dyn ReportQueue>>,
    priority: Priority,
    /// `rate_controller_`: present when the queue uploads on a rate.
    rate_controller: Option<MetricRateController>,
    /// Set when a flush asked for by a callback found the queue busy.
    flush_pending: Cell<bool>,
}

impl MetricReportQueue {
    /// `MetricReportQueue(report_queue, priority)`.
    pub fn new(report_queue: Box<dyn ReportQueue>, priority: Priority) -> Self {
        Self {
            inner: Rc::new(QueueInner {
                report_queue: RefCell::new(report_queue),
                priority,
                rate_controller: None,
                flush_pending: Cell::new(false),
            }),
        }
    }

    /// The constructor that uploads the records on a rate, read from the setting.
    /// The rate controller starts at once, as in C++.
    pub fn with_rate_control(
        report_queue: Box<dyn ReportQueue>,
        priority: Priority,
        rate: RateSetting<'_>,
        ctx: &ReportingContext,
    ) -> Self {
        let inner = Rc::new_cyclic(|weak: &Weak<QueueInner>| {
            let weak = weak.clone();
            let rate_controller = MetricRateController::new(
                Box::new(move || {
                    if let Some(inner) = weak.upgrade() {
                        flush_inner(&inner);
                    }
                }),
                Rc::clone(&ctx.settings),
                rate.path,
                rate.default_rate,
                rate.rate_unit_to_ms,
                ctx.queue.clone(),
                Rc::clone(&ctx.features),
            );
            QueueInner {
                report_queue: RefCell::new(report_queue),
                priority,
                rate_controller: Some(rate_controller),
                flush_pending: Cell::new(false),
            }
        });
        let queue = Self { inner };
        if let Some(rate_controller) = &queue.inner.rate_controller {
            rate_controller.start();
        }
        queue
    }

    /// `Enqueue(MetricData, callback)`: sends the metric data to the report
    /// queue with the priority of this queue.
    pub fn enqueue(&self, metric_data: MetricData, callback: EnqueueCallback) {
        {
            let queue = self.inner.report_queue.borrow();
            queue.enqueue_proto(Box::new(metric_data), self.inner.priority, callback);
        }
        // A flush that a callback of the enqueue asked for runs now.
        if self.inner.flush_pending.replace(false) {
            flush_inner(&self.inner);
        }
    }

    /// `Upload()`: initiates the upload of the records with the priority of this
    /// queue, and restarts the rate timer if there is one.
    pub fn upload(&self) {
        flush_inner(&self.inner);
        // Restart the timer if the flush is rate controlled.
        if let Some(rate_controller) = &self.inner.rate_controller {
            rate_controller.stop();
            rate_controller.start();
        }
    }

    /// `GetDestination()`: the reporting destination of the report queue.
    pub fn get_destination(&self) -> Destination {
        self.inner.report_queue.borrow().get_destination()
    }

    /// The histograms that the collectors record into. They are the histograms of
    /// the report queue, which stand for the global `base::UmaHistogram*`
    /// functions.
    pub fn histograms(&self) -> Histograms {
        self.inner.report_queue.borrow().histograms().clone()
    }
}

/// `Flush()`: initiates the upload with the priority of the queue. If the report
/// queue is busy, the flush is done when its current call returns.
fn flush_inner(inner: &QueueInner) {
    let Ok(mut queue) = inner.report_queue.try_borrow_mut() else {
        inner.flush_pending.set(true);
        return;
    };
    queue.flush(inner.priority, Box::new(|_status| {}));
}

/// Records `sample` in the exact linear histogram `name` with `exclusive_max`
/// buckets, as `base::UmaHistogramExactLinear`. Samples at or above
/// `exclusive_max` go to the overflow bucket, `exclusive_max`.
pub(crate) fn uma_histogram_exact_linear(
    histograms: &Histograms,
    name: &str,
    sample: i64,
    exclusive_max: i64,
) {
    histograms.record(name, sample.clamp(0, exclusive_max));
}

/// Sets the timestamp of the metric data to `now`, in milliseconds since the Unix
/// epoch, as `set_timestamp_ms(base::Time::Now().InMillisecondsSinceUnixEpoch())`.
pub(crate) fn set_timestamp(metric_data: &mut MetricData, now: Time) {
    metric_data.timestamp_ms = Some((now - Time::UNIX_EPOCH).in_millis());
}

/// Sets `is_event_driven` of the telemetry data. The caller checks that the data
/// is telemetry data.
pub(crate) fn set_is_event_driven(metric_data: &mut MetricData) {
    if let Some(MetricData_MetricTypeOneof::TelemetryData(telemetry)) = &mut metric_data.metric_type
    {
        telemetry.is_event_driven = Some(true);
    }
}
