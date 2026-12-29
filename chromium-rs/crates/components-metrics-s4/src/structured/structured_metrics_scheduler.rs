//! Port of `components/metrics/structured/structured_metrics_scheduler.{h,cc}`.
//!
//! The C++ class derives from `MetricsRotationScheduler`. Here it holds one.
//! The C++ override of `LogMetricsInitSequence` is not ported: see the
//! crate documentation.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_metrics_s2::metrics_rotation_scheduler::MetricsRotationScheduler;

/// `metrics::structured::StructuredMetricsScheduler`: schedules a periodic
/// rotation of logs and starts a log upload to the reporting service.
pub struct StructuredMetricsScheduler {
    rotation_scheduler: MetricsRotationScheduler,
}

impl StructuredMetricsScheduler {
    /// Creates a scheduler that calls `rotation_callback` when log rotation
    /// should happen. `interval_callback` gives the interval between rotations
    /// in steady state.
    pub fn new(
        queue: TaskQueue,
        rotation_callback: Rc<dyn Fn()>,
        interval_callback: Rc<dyn Fn() -> TimeDelta>,
        fast_startup: bool,
        histograms: Histograms,
    ) -> Self {
        Self {
            rotation_scheduler: MetricsRotationScheduler::new(
                queue,
                rotation_callback,
                interval_callback,
                fast_startup,
                histograms,
            ),
        }
    }

    /// The `MetricsRotationScheduler` that does the work.
    pub fn rotation_scheduler(&self) -> &MetricsRotationScheduler {
        &self.rotation_scheduler
    }
}
