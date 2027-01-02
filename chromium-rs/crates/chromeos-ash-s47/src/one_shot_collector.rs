// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/one_shot_collector.h` and
//! `.cc`: collects the metric data once, when the reporting setting is on.
//!
//! The collector is a handle over shared state, so that the reporting controller
//! and the posted tasks can hold it through a weak pointer.
//!
//! ## Differences from the C++
//! - The data that reaches `on_data_reported` is passed to it on the task queue,
//!   after the enqueue has returned. The C++ enqueue completes later, on its own
//!   sequence, so a callback never runs while the collector is borrowed.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s10::metric_reporting_controller::MetricReportingController;
use chromeos_ash_s6::collector_base::{collect as collect_base, Collector};
use chromeos_ash_s6::sampler::Sampler;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use chromium_proto::components::reporting::proto::synced::metric_data::{
    MetricData, MetricData_MetricTypeOneof,
};
use components_reporting_s2::report_queue::{EnqueueCallback, DESTINATION_ARRAYSIZE};

use crate::metric_report_queue::{
    set_is_event_driven, set_timestamp, uma_histogram_exact_linear, EnableSetting,
    MetricReportQueue, ReportingContext,
};

/// `OneShotCollector::kNoMetricDataMetricsName`: the histogram of the
/// destination of a collection that gave no data.
pub const NO_METRIC_DATA_METRICS_NAME: &str =
    "Browser.ERP.MetricsReporting.OneShotCollectorNoMetricData";

/// `reporting::OneShotCollector`.
pub struct OneShotCollector {
    inner: Rc<RefCell<OneShotState>>,
}

/// The state that the collection and the reporting controller share.
struct OneShotState {
    sampler: Rc<RefCell<dyn Sampler>>,
    metric_report_queue: Rc<MetricReportQueue>,
    queue: TaskQueue,
    reporting_controller: Rc<MetricReportingController>,
    /// `on_data_reported_`: taken by the one collection that is not event driven.
    on_data_reported: Option<EnqueueCallback>,
    /// `data_collected_`: whether the collection that is not event driven ran.
    data_collected: bool,
}

impl OneShotCollector {
    /// Starts observing the reporting setting immediately, to start collection.
    pub fn new(
        ctx: &ReportingContext,
        sampler: Rc<RefCell<dyn Sampler>>,
        metric_report_queue: Rc<MetricReportQueue>,
        enable: EnableSetting<'_>,
        on_data_reported: EnqueueCallback,
    ) -> Self {
        Self::with_init_delay(
            ctx,
            sampler,
            metric_report_queue,
            enable,
            TimeDelta::ZERO,
            on_data_reported,
        )
    }

    /// Starts observing the reporting setting after `init_delay`, to start
    /// collection.
    pub fn with_init_delay(
        ctx: &ReportingContext,
        sampler: Rc<RefCell<dyn Sampler>>,
        metric_report_queue: Rc<MetricReportQueue>,
        enable: EnableSetting<'_>,
        init_delay: TimeDelta,
        on_data_reported: EnqueueCallback,
    ) -> Self {
        let reporting_controller = Rc::new(MetricReportingController::new(
            Rc::clone(&ctx.settings),
            enable.path,
            enable.default_value,
            ctx.queue.clone(),
        ));
        let inner = Rc::new(RefCell::new(OneShotState {
            sampler,
            metric_report_queue,
            queue: ctx.queue.clone(),
            reporting_controller,
            on_data_reported: Some(on_data_reported),
            data_collected: false,
        }));
        if init_delay == TimeDelta::ZERO {
            set_reporting_controller_cb(&inner);
        } else {
            let weak = Rc::downgrade(&inner);
            ctx.queue.post_delayed(init_delay, move || {
                if let Some(inner) = weak.upgrade() {
                    set_reporting_controller_cb(&inner);
                }
            });
        }
        Self { inner }
    }

    /// `Collect(is_event_driven)`. A collection that is not event driven runs
    /// only once.
    pub fn collect(&self, is_event_driven: bool) {
        collect_if_allowed(&self.inner, is_event_driven);
    }
}

/// `OneShotCollector::Collect`, for the collector state: the once-only check,
/// then the base collection.
fn collect_if_allowed(inner: &Rc<RefCell<OneShotState>>, is_event_driven: bool) {
    if !is_event_driven {
        let mut state = inner.borrow_mut();
        if state.data_collected {
            return;
        }
        // Only the collection that is not event driven sets this flag.
        state.data_collected = true;
    }
    let queue = inner.borrow().queue.clone();
    collect_base(inner, &queue, is_event_driven);
}

/// `SetReportingControllerCb`: a change of the setting to enabled starts the
/// collection that is not event driven.
fn set_reporting_controller_cb(inner: &Rc<RefCell<OneShotState>>) {
    let controller = Rc::clone(&inner.borrow().reporting_controller);
    let weak = Rc::downgrade(inner);
    controller.set_setting_update_cb(
        Rc::new(move || {
            if let Some(inner) = weak.upgrade() {
                collect_if_allowed(&inner, false);
            }
        }),
        Rc::new(|| {}),
    );
}

impl Collector for OneShotState {
    fn sampler(&self) -> Rc<RefCell<dyn Sampler>> {
        Rc::clone(&self.sampler)
    }

    fn on_metric_data_collected(&mut self, is_event_driven: bool, metric_data: Option<MetricData>) {
        assert!(
            is_event_driven || self.on_data_reported.is_some(),
            "the data of a collection that is not event driven has a callback"
        );
        let histograms = self.metric_report_queue.histograms();
        let Some(mut metric_data) = metric_data else {
            uma_histogram_exact_linear(
                &histograms,
                NO_METRIC_DATA_METRICS_NAME,
                i64::from(self.metric_report_queue.get_destination().0),
                DESTINATION_ARRAYSIZE,
            );
            return;
        };
        set_timestamp(&mut metric_data, self.queue.now());
        if is_event_driven {
            assert!(
                matches!(
                    metric_data.metric_type,
                    Some(MetricData_MetricTypeOneof::TelemetryData(_))
                ),
                "event driven data is telemetry data"
            );
            set_is_event_driven(&mut metric_data);
        }
        let callback: EnqueueCallback = if is_event_driven {
            Box::new(|_status| {})
        } else {
            // The callback runs on the queue, not inside this borrow of the
            // collector.
            let queue = self.queue.clone();
            let on_data_reported = self
                .on_data_reported
                .take()
                .unwrap_or_else(|| Box::new(|_| {}));
            Box::new(move |status| {
                queue.post(move || on_data_reported(status));
            })
        };
        self.metric_report_queue.enqueue(metric_data, callback);
    }

    fn can_collect(&self) -> bool {
        self.reporting_controller.is_enabled()
    }
}
