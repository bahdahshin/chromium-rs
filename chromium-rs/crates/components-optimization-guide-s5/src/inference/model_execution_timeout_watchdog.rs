// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/inference/model_execution_timeout_watchdog`.
//!
//! The C++ class lives on a background sequence and posts its arming, disarming
//! and alarm work to a watchdog sequence. Here both sequences are the
//! [`TaskQueue`] that the caller gives: the work is posted to it, and the
//! `OneShotTimer` is a posted task that is cancelled to stop it. The C++ lock
//! around the cancel closure is not needed, because the closure is only used on
//! the one thread.
//!
//! Differences from the C++:
//! - The `UmaHistogramBoolean` call goes to the [`Histograms`] that the caller
//!   gives, which tests can read.
//! - `DCHECK_GE(duration, 0)` is a `debug_assert!`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use components_optimization_guide_s2::model_util::get_string_name_for_optimization_target;

/// The `OptimizationGuide.ModelExecutor.DidTimeout.` histogram prefix.
const DID_TIMEOUT_HISTOGRAM_PREFIX: &str = "OptimizationGuide.ModelExecutor.DidTimeout.";

/// `RecordDidTimeoutHistogram`.
fn record_did_timeout_histogram(
    histograms: &Histograms,
    optimization_target: OptimizationTarget,
    did_timeout: bool,
) {
    let name = format!(
        "{DID_TIMEOUT_HISTOGRAM_PREFIX}{}",
        get_string_name_for_optimization_target(optimization_target)
    );
    histograms.record(&name, i64::from(did_timeout));
}

/// The state that the posted tasks share. They hold a [`Weak`] pointer, so that
/// a task that runs after the watchdog is dropped does nothing, as the C++ timer
/// does when it is destroyed.
struct Inner {
    watchdog_task_queue: TaskQueue,
    histograms: Histograms,
    optimization_target: OptimizationTarget,
    duration: TimeDelta,
    // `cancel_closure_`. It is taken out before it runs or is dropped.
    cancel_closure: RefCell<Option<Box<dyn FnOnce()>>>,
    // The pending task of `watchdog_timer_`, if the timer is running.
    watchdog_timer: Cell<Option<TaskId>>,
}

impl Inner {
    /// `ArmOnWatchdogSequence`: starts the timer, which restarts it if it runs.
    fn arm_on_watchdog_sequence(self: &Rc<Self>) {
        self.stop_timer();
        let weak: Weak<Self> = Rc::downgrade(self);
        let id = self
            .watchdog_task_queue
            .post_delayed(self.duration, move || {
                if let Some(inner) = weak.upgrade() {
                    inner.alarm_on_watchdog_sequence();
                }
            });
        self.watchdog_timer.set(Some(id));
    }

    /// `DisarmOnWatchdogSequence`: stops the timer.
    fn disarm_on_watchdog_sequence(&self) {
        self.stop_timer();
    }

    fn stop_timer(&self) {
        if let Some(id) = self.watchdog_timer.take() {
            self.watchdog_task_queue.cancel(id);
        }
    }

    /// `AlarmOnWatchdogSequence`: runs the cancel closure, if it is still set.
    fn alarm_on_watchdog_sequence(&self) {
        // The timer has fired, so it is no longer running.
        self.watchdog_timer.set(None);
        // Take the closure out before it runs, so that no borrow is held.
        let Some(cancel_closure) = self.cancel_closure.take() else {
            // This could happen in a race where Disarm was called at the same time
            // as the alarm going off.
            return;
        };
        cancel_closure();

        record_did_timeout_histogram(&self.histograms, self.optimization_target, true);
    }
}

/// `optimization_guide::ModelExecutionTimeoutWatchdog`: a helper of the
/// TFLite model executor that cancels a model execution that runs too long.
pub struct ModelExecutionTimeoutWatchdog {
    inner: Rc<Inner>,
}

impl ModelExecutionTimeoutWatchdog {
    /// The constructor. `duration` must not be negative (`DCHECK_GE`).
    pub fn new(
        watchdog_task_queue: TaskQueue,
        histograms: Histograms,
        optimization_target: OptimizationTarget,
        duration: TimeDelta,
    ) -> Self {
        debug_assert!(duration >= TimeDelta::default());
        Self {
            inner: Rc::new(Inner {
                watchdog_task_queue,
                histograms,
                optimization_target,
                duration,
                cancel_closure: RefCell::new(None),
                watchdog_timer: Cell::new(None),
            }),
        }
    }

    /// `ArmWithTask`: sets the closure that cancels the execution, and arms the
    /// watchdog timer on the watchdog sequence.
    pub fn arm_with_task(&self, cancel_closure: Box<dyn FnOnce()>) {
        // The previous closure, if any, is dropped after the borrow ends.
        let previous = self.inner.cancel_closure.replace(Some(cancel_closure));
        drop(previous);

        let weak = Rc::downgrade(&self.inner);
        self.inner.watchdog_task_queue.post(move || {
            if let Some(inner) = weak.upgrade() {
                inner.arm_on_watchdog_sequence();
            }
        });
    }

    /// `DisarmOnExecutionComplete`: clears the closure, disarms the timer and
    /// records that the execution did not time out. Does nothing if the closure
    /// is already gone, which happens when the alarm ran first.
    pub fn disarm_on_execution_complete(&self) {
        // Take the closure out, then drop it after the borrow ends.
        let Some(cancel_closure) = self.inner.cancel_closure.take() else {
            return;
        };
        drop(cancel_closure);

        let weak = Rc::downgrade(&self.inner);
        self.inner.watchdog_task_queue.post(move || {
            if let Some(inner) = weak.upgrade() {
                inner.disarm_on_watchdog_sequence();
            }
        });
        record_did_timeout_histogram(
            &self.inner.histograms,
            self.inner.optimization_target,
            false,
        );
    }
}

impl Drop for ModelExecutionTimeoutWatchdog {
    fn drop(&mut self) {
        // The C++ timer is destroyed with the object and cancels its pending
        // task, so the timer task does not run later.
        self.inner.stop_timer();
    }
}
