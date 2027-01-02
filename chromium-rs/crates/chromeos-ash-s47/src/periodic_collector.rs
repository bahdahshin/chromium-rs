// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/periodic_collector.h` and
//! `.cc`: collects the metric data at a rate, while the reporting setting is on.
//!
//! The collector is a handle over shared state. The rate controller and the
//! reporting controller hold the state through weak pointers.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s10::metric_rate_controller::MetricRateController;
use chromeos_ash_s10::metric_reporting_controller::MetricReportingController;
use chromeos_ash_s6::collector_base::{collect as collect_base, Collector};
use chromeos_ash_s6::sampler::Sampler;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use chromium_proto::components::reporting::proto::synced::metric_data::{
    MetricData, MetricData_MetricTypeOneof,
};
use components_reporting_s2::report_queue::DESTINATION_ARRAYSIZE;

use crate::metric_report_queue::{
    set_is_event_driven, set_timestamp, uma_histogram_exact_linear, EnableSetting,
    MetricReportQueue, RateSetting, ReportingContext,
};

/// `PeriodicCollector::kNoMetricDataMetricsName`: the histogram of the
/// destination of a collection that gave no data.
pub const NO_METRIC_DATA_METRICS_NAME: &str =
    "Browser.ERP.MetricsReporting.PeriodicCollectorNoMetricData";

/// `reporting::PeriodicCollector`.
pub struct PeriodicCollector {
    inner: Rc<RefCell<PeriodicState>>,
}

/// The state that the collection and the controllers share.
struct PeriodicState {
    sampler: Rc<RefCell<dyn Sampler>>,
    metric_report_queue: Rc<MetricReportQueue>,
    queue: TaskQueue,
    /// `rate_controller_`. It is created before the reporting controller, as in
    /// C++, since the reporting controller starts it.
    rate_controller: Rc<MetricRateController>,
    reporting_controller: Rc<MetricReportingController>,
}

impl PeriodicCollector {
    /// Starts periodic collection immediately.
    pub fn new(
        ctx: &ReportingContext,
        sampler: Rc<RefCell<dyn Sampler>>,
        metric_report_queue: Rc<MetricReportQueue>,
        enable: EnableSetting<'_>,
        rate: RateSetting<'_>,
    ) -> Self {
        Self::with_init_delay(
            ctx,
            sampler,
            metric_report_queue,
            enable,
            rate,
            TimeDelta::ZERO,
        )
    }

    /// Starts periodic collection after `init_delay`.
    pub fn with_init_delay(
        ctx: &ReportingContext,
        sampler: Rc<RefCell<dyn Sampler>>,
        metric_report_queue: Rc<MetricReportQueue>,
        enable: EnableSetting<'_>,
        rate: RateSetting<'_>,
        init_delay: TimeDelta,
    ) -> Self {
        let inner = Rc::new_cyclic(|weak: &Weak<RefCell<PeriodicState>>| {
            let weak = weak.clone();
            let rate_controller = MetricRateController::new(
                Box::new(move || {
                    if let Some(inner) = weak.upgrade() {
                        let queue = inner.borrow().queue.clone();
                        collect_base(&inner, &queue, false);
                    }
                }),
                Rc::clone(&ctx.settings),
                rate.path,
                rate.default_rate,
                rate.rate_unit_to_ms,
                ctx.queue.clone(),
                Rc::clone(&ctx.features),
            );
            let reporting_controller = MetricReportingController::new(
                Rc::clone(&ctx.settings),
                enable.path,
                enable.default_value,
                ctx.queue.clone(),
            );
            RefCell::new(PeriodicState {
                sampler,
                metric_report_queue,
                queue: ctx.queue.clone(),
                rate_controller: Rc::new(rate_controller),
                reporting_controller: Rc::new(reporting_controller),
            })
        });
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

    /// `Collect(is_event_driven)`: collects metric data from the sampler.
    pub fn collect(&self, is_event_driven: bool) {
        let queue = self.inner.borrow().queue.clone();
        collect_base(&self.inner, &queue, is_event_driven);
    }
}

/// `StartPeriodicCollection`: an initial collection, then the rate timer.
fn start_periodic_collection(inner: &Rc<RefCell<PeriodicState>>) {
    // Do initial collection at startup.
    let queue = inner.borrow().queue.clone();
    collect_base(inner, &queue, false);
    let rate_controller = Rc::clone(&inner.borrow().rate_controller);
    rate_controller.start();
}

/// `StopPeriodicCollection`: stops the rate timer.
fn stop_periodic_collection(inner: &Rc<RefCell<PeriodicState>>) {
    let rate_controller = Rc::clone(&inner.borrow().rate_controller);
    rate_controller.stop();
}

/// `SetReportingControllerCb`: a change of the setting starts or stops the
/// periodic collection.
fn set_reporting_controller_cb(inner: &Rc<RefCell<PeriodicState>>) {
    let controller = Rc::clone(&inner.borrow().reporting_controller);
    let on_enabled = Rc::downgrade(inner);
    let on_disabled = Rc::downgrade(inner);
    controller.set_setting_update_cb(
        Rc::new(move || {
            if let Some(inner) = on_enabled.upgrade() {
                start_periodic_collection(&inner);
            }
        }),
        Rc::new(move || {
            if let Some(inner) = on_disabled.upgrade() {
                stop_periodic_collection(&inner);
            }
        }),
    );
}

impl Collector for PeriodicState {
    fn sampler(&self) -> Rc<RefCell<dyn Sampler>> {
        Rc::clone(&self.sampler)
    }

    fn on_metric_data_collected(&mut self, is_event_driven: bool, metric_data: Option<MetricData>) {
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
        set_timestamp(&mut metric_data, self.queue.now());
        self.metric_report_queue
            .enqueue(metric_data, Box::new(|_status| {}));
    }

    fn can_collect(&self) -> bool {
        self.reporting_controller.is_enabled()
    }
}
