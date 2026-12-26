//! Port of `components/metrics/metrics_upload_scheduler.{h,cc}`.
//!
//! The C++ class derives from `MetricsScheduler`. Here it holds the shared
//! `MetricsScheduler` and calls its public methods.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_metrics_s2::metrics_scheduler::MetricsScheduler;

/// `kBackoffMultiplier`.
const BACKOFF_MULTIPLIER: f64 = 2.0;

/// `kMaxBackoffIntervalHours`.
const MAX_BACKOFF_INTERVAL_HOURS: i64 = 24;

/// `BackOffUploadInterval`: increases the upload interval each time it is
/// called, up to a maximum of 24 hours.
fn back_off_upload_interval(interval: TimeDelta) -> TimeDelta {
    // The product is computed in floating point and converted, as in the C++
    // static_cast<int64_t>.
    let interval =
        TimeDelta::from_micros((BACKOFF_MULTIPLIER * interval.in_micros() as f64) as i64);
    let max_interval = TimeDelta::from_hours(MAX_BACKOFF_INTERVAL_HOURS);
    if interval > max_interval || interval.in_secs() < 0 {
        return max_interval;
    }
    interval
}

/// `metrics::MetricsUploadScheduler`: drives the uploading of a reporting
/// service.
pub struct MetricsUploadScheduler {
    scheduler: Rc<MetricsScheduler>,
    /// Time to wait between uploads on success.
    unsent_logs_interval: TimeDelta,
    /// Initial time to wait between upload retry attempts.
    initial_backoff_interval: TimeDelta,
    /// Time to wait for the next upload attempt if the next one fails.
    backoff_interval: Cell<TimeDelta>,
}

impl MetricsUploadScheduler {
    /// Creates a scheduler that calls `upload_callback` when uploading should
    /// happen. The callback must arrange to call [`Self::upload_finished`] or
    /// [`Self::stop_and_upload_cancelled`] on completion.
    pub fn new(queue: TaskQueue, upload_callback: Rc<dyn Fn()>, fast_startup: bool) -> Self {
        let unsent_logs_interval = Self::get_unsent_logs_interval();
        let initial_backoff_interval = Self::get_initial_backoff_interval();
        Self {
            scheduler: MetricsScheduler::new(queue, upload_callback, fast_startup),
            unsent_logs_interval,
            initial_backoff_interval,
            backoff_interval: Cell::new(initial_backoff_interval),
        }
    }

    /// The shared scheduler that does the work of `MetricsScheduler`.
    pub fn scheduler(&self) -> &Rc<MetricsScheduler> {
        &self.scheduler
    }

    /// `UploadFinished`: called by the service when an upload finishes. With
    /// `backoff` set, the next upload waits longer.
    pub fn upload_finished(&self, backoff: bool) {
        if backoff {
            self.scheduler.task_done(self.backoff_interval.get());
            self.backoff_interval
                .set(back_off_upload_interval(self.backoff_interval.get()));
        } else {
            self.backoff_interval.set(self.initial_backoff_interval);
            self.scheduler.task_done(self.unsent_logs_interval);
        }
    }

    /// `StopAndUploadCancelled`: called when an upload is cancelled. Also
    /// stops the scheduler.
    pub fn stop_and_upload_cancelled(&self) {
        self.scheduler.stop();
        self.scheduler.task_done(self.unsent_logs_interval);
    }

    /// `GetUnsentLogsInterval`: the time delay after a log is uploaded
    /// successfully before attempting another. It is short, since keeping the
    /// radio on is expensive on mobile.
    pub fn get_unsent_logs_interval() -> TimeDelta {
        TimeDelta::from_secs(3)
    }

    /// `GetInitialBackoffInterval`: the initial time delay after a log upload
    /// fails before retrying it.
    pub fn get_initial_backoff_interval() -> TimeDelta {
        TimeDelta::from_minutes(5)
    }
}
