// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/metric_rate_controller.h`
//! and `.cc`: runs a task repeatedly, at a rate read from the reporting settings.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s7::reporting_settings::ReportingSettings;
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `kEnableTelemetryTestingRates`: when enabled, the default rate is used even if
/// the setting has a rate.
pub const ENABLE_TELEMETRY_TESTING_RATES: Feature = Feature {
    name: "kEnableTelemetryTestingRates",
    enabled_by_default: false,
};

/// `reporting::MetricRateController`. Controls the rate of the repeated metric
/// collections. The rate is read from the setting at `rate_setting_path`, and
/// `default_rate` is used when the setting is too low or the testing feature is on.
///
/// The C++ `OneShotTimer` is a task posted on `queue`, cancelled when the
/// controller stops or is dropped.
pub struct MetricRateController {
    inner: Rc<RateInner>,
}

struct RateInner {
    task: Box<dyn Fn()>,
    reporting_settings: Rc<dyn ReportingSettings>,
    rate_setting_path: String,
    rate: Cell<TimeDelta>,
    default_rate: TimeDelta,
    rate_unit_to_ms: i64,
    queue: TaskQueue,
    features: Rc<FeatureList>,
    timer: RefCell<Option<TaskId>>,
}

impl MetricRateController {
    /// `rate_unit_to_ms` multiplied by the rate in the settings gives the rate in
    /// milliseconds. The product saturates instead of overflowing.
    /// `features` is the feature state that `kEnableTelemetryTestingRates` is read
    /// from; C++ reads a process-wide list.
    pub fn new(
        task: Box<dyn Fn()>,
        reporting_settings: Rc<dyn ReportingSettings>,
        rate_setting_path: &str,
        default_rate: TimeDelta,
        rate_unit_to_ms: i64,
        queue: TaskQueue,
        features: Rc<FeatureList>,
    ) -> Self {
        Self {
            inner: Rc::new(RateInner {
                task,
                reporting_settings,
                rate_setting_path: rate_setting_path.to_owned(),
                rate: Cell::new(default_rate),
                default_rate,
                rate_unit_to_ms,
                queue,
                features,
                timer: RefCell::new(None),
            }),
        }
    }

    /// `Start()`: reads the rate and starts the timer. Starting again restarts it.
    pub fn start(&self) {
        self.inner.start();
    }

    /// `Stop()`: cancels the timer.
    pub fn stop(&self) {
        self.inner.stop();
    }
}

impl Drop for MetricRateController {
    fn drop(&mut self) {
        // The C++ OneShotTimer stops when it is destroyed.
        self.inner.stop();
    }
}

impl RateInner {
    fn start(self: &Rc<Self>) {
        // The C++ code passes DoNothing: no callback is needed when the values
        // become trusted, since the next run reads the setting again.
        let trusted = self
            .reporting_settings
            .prepare_trusted_values(Box::new(|| {}));
        let mut trusted_rate = None;
        if trusted {
            let mut current_rate: i32 = 0;
            if self
                .reporting_settings
                .get_integer(&self.rate_setting_path, &mut current_rate)
            {
                trusted_rate = Some(TimeDelta::from_millis(
                    i64::from(current_rate).saturating_mul(self.rate_unit_to_ms),
                ));
            }
        }
        if let Some(rate) = trusted_rate {
            self.rate.set(rate);
        }
        // Use the default rate if the setting rate is too low, or if the testing
        // feature is enabled to have a higher rate set by the default rate.
        let rate = self.rate.get();
        if rate < TimeDelta::from_millis(1)
            || self.features.is_enabled(&ENABLE_TELEMETRY_TESTING_RATES)
        {
            if self.default_rate < TimeDelta::from_millis(1) {
                return;
            }
            self.rate.set(self.default_rate);
        }
        // Restarting a timer that runs cancels the earlier one.
        self.stop();
        let weak = Rc::downgrade(self);
        let id = self.queue.post_delayed(self.rate.get(), move || {
            run(&weak);
        });
        *self.timer.borrow_mut() = Some(id);
    }

    fn stop(&self) {
        if let Some(id) = self.timer.borrow_mut().take() {
            self.queue.cancel(id);
        }
    }
}

/// `MetricRateController::Run`: runs the task and then starts the timer again.
fn run(weak: &Weak<RateInner>) {
    let Some(this) = weak.upgrade() else {
        return;
    };
    // The timer has fired, so there is nothing left to cancel.
    this.timer.borrow_mut().take();
    // The borrow of the timer ends before the task runs, so the task may stop
    // or destroy the controller.
    (this.task)();
    this.start();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeReportingSettings;
    use std::cell::Cell;

    struct Fixture {
        settings: Rc<FakeReportingSettings>,
        queue: TaskQueue,
        run_count: Rc<Cell<i32>>,
    }

    fn fixture() -> Fixture {
        let run_count = Rc::new(Cell::new(0));
        Fixture {
            settings: Rc::new(FakeReportingSettings::default()),
            queue: TaskQueue::default(),
            run_count,
        }
    }

    fn controller(
        f: &Fixture,
        path: &str,
        default_rate: TimeDelta,
        rate_unit_to_ms: i64,
    ) -> MetricRateController {
        let count = Rc::clone(&f.run_count);
        MetricRateController::new(
            Box::new(move || count.set(count.get() + 1)),
            Rc::clone(&f.settings) as Rc<dyn ReportingSettings>,
            path,
            default_rate,
            rate_unit_to_ms,
            f.queue.clone(),
            Rc::new(FeatureList::default()),
        )
    }

    const RATE_PATH: &str = "rate_path";

    #[test]
    fn invalid_path() {
        let f = fixture();
        let c = controller(&f, "invalid_path", TimeDelta::from_secs(5), 1);
        c.start();
        assert_eq!(f.run_count.get(), 0);
        f.queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(f.run_count.get(), 1);
    }

    #[test]
    fn trusted_check() {
        let f = fixture();
        // Set the rate setting to 7000 milliseconds.
        f.settings.set_integer(RATE_PATH, 7000);
        f.settings.set_is_trusted(false);
        let c = controller(&f, RATE_PATH, TimeDelta::from_millis(5000), 1);
        c.start();
        assert_eq!(f.run_count.get(), 0);
        f.queue.fast_forward_by(TimeDelta::from_millis(5000));
        assert_eq!(f.run_count.get(), 1);
        // The values are trusted now, but this is picked up only at the next run.
        f.settings.set_is_trusted(true);
        f.queue.fast_forward_by(TimeDelta::from_millis(5000));
        assert_eq!(f.run_count.get(), 2);
        // Now the rate setting is used. No new run after 5000 milliseconds.
        f.queue.fast_forward_by(TimeDelta::from_millis(5000));
        assert_eq!(f.run_count.get(), 2);
        // A new run after 7000 milliseconds (5000 + 2000).
        f.queue.fast_forward_by(TimeDelta::from_millis(2000));
        assert_eq!(f.run_count.get(), 3);
    }

    #[test]
    fn base_rate_setting() {
        let f = fixture();
        // Set the rate setting to 10 seconds.
        f.settings.set_integer(RATE_PATH, 10);
        let c = controller(&f, RATE_PATH, TimeDelta::from_secs(5), 1000);
        // Start is not called, so no runs are expected.
        f.queue.fast_forward_by(TimeDelta::from_secs(20));
        assert_eq!(f.run_count.get(), 0);
        c.start();
        f.queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(f.run_count.get(), 0);
        f.queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(f.run_count.get(), 1);
        f.queue.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(f.run_count.get(), 2);
        c.stop();
        // The controller is stopped, so there are no new runs.
        f.queue.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(f.run_count.get(), 2);
    }

    #[test]
    fn update_rate_setting() {
        let f = fixture();
        f.settings.set_integer(RATE_PATH, 9000);
        let c = controller(&f, RATE_PATH, TimeDelta::from_millis(5000), 1);
        c.start();
        f.queue.fast_forward_by(TimeDelta::from_millis(9000));
        assert_eq!(f.run_count.get(), 1);
        // The updated rate is picked up only at the next run.
        f.settings.set_integer(RATE_PATH, 2000);
        f.queue.fast_forward_by(TimeDelta::from_millis(2000));
        assert_eq!(f.run_count.get(), 1);
        f.queue.fast_forward_by(TimeDelta::from_millis(7000));
        assert_eq!(f.run_count.get(), 2);
        f.queue.fast_forward_by(TimeDelta::from_millis(2000));
        assert_eq!(f.run_count.get(), 3);
    }

    #[test]
    fn rate_setting_zero() {
        let f = fixture();
        f.settings.set_integer(RATE_PATH, 0);
        let c = controller(&f, RATE_PATH, TimeDelta::from_millis(5000), 1);
        c.start();
        // Falls back to the default rate.
        f.queue.fast_forward_by(TimeDelta::from_millis(5000));
        assert_eq!(f.run_count.get(), 1);
    }
}
