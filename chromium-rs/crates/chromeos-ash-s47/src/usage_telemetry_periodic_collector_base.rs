// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/
//! usage_telemetry_periodic_collector_base.h` and `.cc`: collects usage
//! telemetry at a rate that the reporting settings give.
//!
//! The rate timer starts when the collector is created. The collector does not
//! check a reporting setting, since the usage observers check it when they
//! collect.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s10::metric_rate_controller::MetricRateController;
use chromeos_ash_s6::collector_base::{collect as collect_base, Collector};
use chromeos_ash_s6::sampler::Sampler;
use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;
use chromium_proto::components::reporting::proto::synced::metric_data::MetricData;

use crate::metric_report_queue::{set_timestamp, MetricReportQueue, RateSetting, ReportingContext};

/// `reporting::UsageTelemetryPeriodicCollectorBase`.
pub struct UsageTelemetryPeriodicCollectorBase {
    inner: Rc<RefCell<UsageState>>,
}

/// The state that the collection and the rate controller share.
struct UsageState {
    sampler: Rc<RefCell<dyn Sampler>>,
    metric_report_queue: Rc<MetricReportQueue>,
    queue: TaskQueue,
    /// `rate_controller_`: started when the collector is created.
    rate_controller: Rc<MetricRateController>,
}

impl UsageTelemetryPeriodicCollectorBase {
    /// Creates the collector and starts its rate timer.
    pub fn new(
        ctx: &ReportingContext,
        sampler: Rc<RefCell<dyn Sampler>>,
        metric_report_queue: Rc<MetricReportQueue>,
        rate: RateSetting<'_>,
    ) -> Self {
        let inner = Rc::new_cyclic(|weak: &Weak<RefCell<UsageState>>| {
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
            RefCell::new(UsageState {
                sampler,
                metric_report_queue,
                queue: ctx.queue.clone(),
                rate_controller: Rc::new(rate_controller),
            })
        });
        let rate_controller = Rc::clone(&inner.borrow().rate_controller);
        rate_controller.start();
        Self { inner }
    }

    /// `Collect(is_event_driven)`: collects metric data from the sampler.
    pub fn collect(&self, is_event_driven: bool) {
        let queue = self.inner.borrow().queue.clone();
        collect_base(&self.inner, &queue, is_event_driven);
    }
}

impl Collector for UsageState {
    fn sampler(&self) -> Rc<RefCell<dyn Sampler>> {
        Rc::clone(&self.sampler)
    }

    fn on_metric_data_collected(
        &mut self,
        _is_event_driven: bool,
        metric_data: Option<MetricData>,
    ) {
        let Some(mut metric_data) = metric_data else {
            // No data to report.
            return;
        };
        set_timestamp(&mut metric_data, self.queue.now());
        self.metric_report_queue
            .enqueue(metric_data, Box::new(|_status| {}));
    }

    fn can_collect(&self) -> bool {
        // Relevant checks and validation is performed during metric collection by
        // corresponding usage observers. Because we normally do not record timestamp
        // with usage telemetry data, we report it right away to prevent staleness.
        true
    }
}
