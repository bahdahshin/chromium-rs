// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/metrics_rotation_scheduler.{h,cc}`.
//!
//! The C++ class derives from `MetricsScheduler`. Here it holds one, and
//! dereferences to it, so that `start`, `stop` and the other base methods are
//! the same. Its override of `TriggerTask()` is a [`TriggerGate`].

use std::cell::Cell;
use std::ops::Deref;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use crate::metrics_scheduler::{MetricsScheduler, TriggerGate};

/// `MetricsRotationScheduler::InitSequence`: the order in which the initial
/// timer and the init task complete. Recorded in `UMA.InitSequence`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitSequence {
    /// The timer fired before the init task completed.
    TimerFiredFirst = 0,
    /// The init task completed before the timer fired.
    InitTaskCompletedFirst = 1,
}

/// The histogram that records [`InitSequence`].
pub const INIT_SEQUENCE_HISTOGRAM: &str = "UMA.InitSequence";

/// The state that the C++ `MetricsRotationScheduler` keeps for its overrides.
struct RotationGate {
    /// Whether the InitTaskComplete() call has been made.
    init_task_complete: Cell<bool>,
    /// Whether the initial scheduled upload timer fired before the init task
    /// completed.
    waiting_for_init_task_complete: Cell<bool>,
    histograms: Histograms,
}

impl RotationGate {
    /// `MetricsRotationScheduler::LogMetricsInitSequence`.
    fn log_metrics_init_sequence(&self, sequence: InitSequence) {
        self.histograms
            .record(INIT_SEQUENCE_HISTOGRAM, sequence as i64);
    }
}

impl TriggerGate for RotationGate {
    /// The override of `TriggerTask()`: if the timer fired before the init
    /// task has completed, the upload waits for the init task.
    fn should_trigger(&self) -> bool {
        if !self.init_task_complete.get() {
            self.log_metrics_init_sequence(InitSequence::TimerFiredFirst);
            self.waiting_for_init_task_complete.set(true);
            return false;
        }
        true
    }
}

/// `metrics::MetricsRotationScheduler`: a [`MetricsScheduler`] whose interval
/// after each rotation comes from a callback.
pub struct MetricsRotationScheduler {
    scheduler: Rc<MetricsScheduler>,
    gate: Rc<RotationGate>,
    /// Gets the standard upload time, for the interval after a rotation.
    upload_interval_callback: Rc<dyn Fn() -> TimeDelta>,
}

impl MetricsRotationScheduler {
    /// Creates a scheduler that calls `upload_callback` when log rotation should
    /// happen. The callback must arrange to call [`Self::rotation_finished`]
    /// when it completes. `upload_interval_callback` gives the interval between
    /// rotations in steady state. Records into `histograms`.
    pub fn new(
        queue: TaskQueue,
        upload_callback: Rc<dyn Fn()>,
        upload_interval_callback: Rc<dyn Fn() -> TimeDelta>,
        fast_startup: bool,
        histograms: Histograms,
    ) -> Self {
        let gate = Rc::new(RotationGate {
            init_task_complete: Cell::new(false),
            waiting_for_init_task_complete: Cell::new(false),
            histograms,
        });
        let scheduler =
            MetricsScheduler::with_gate(queue, upload_callback, fast_startup, gate.clone());
        Self {
            scheduler,
            gate,
            upload_interval_callback,
        }
    }

    /// `MetricsRotationScheduler::InitTaskComplete`: called by the service when
    /// the startup init task has completed.
    ///
    /// # Panics
    ///
    /// In debug builds only, panics if it was already called.
    pub fn init_task_complete(&self) {
        debug_assert!(!self.gate.init_task_complete.get());
        self.gate.init_task_complete.set(true);
        if self.gate.waiting_for_init_task_complete.get() {
            self.gate.waiting_for_init_task_complete.set(false);
            self.scheduler.trigger_task();
        } else {
            self.gate
                .log_metrics_init_sequence(InitSequence::InitTaskCompletedFirst);
        }
    }

    /// `MetricsRotationScheduler::RotationFinished`: called by the service when
    /// a triggered rotation finishes.
    pub fn rotation_finished(&self) {
        let next_interval = (self.upload_interval_callback)();
        self.scheduler.task_done(next_interval);
    }
}

impl Deref for MetricsRotationScheduler {
    type Target = MetricsScheduler;

    fn deref(&self) -> &MetricsScheduler {
        &self.scheduler
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn timer_that_fires_before_init_waits_for_the_init_task() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let count = Rc::new(Cell::new(0));
        let task_count = count.clone();
        let rotation = MetricsRotationScheduler::new(
            queue.clone(),
            Rc::new(move || task_count.set(task_count.get() + 1)),
            Rc::new(|| TimeDelta::from_hours(1)),
            false,
            histograms.clone(),
        );

        rotation.start();
        queue.fast_forward_by(TimeDelta::from_secs(60));
        assert_eq!(0, count.get());
        assert_eq!(
            vec![InitSequence::TimerFiredFirst as i64],
            histograms.samples(INIT_SEQUENCE_HISTOGRAM)
        );

        // The init task completes, and the waiting upload runs.
        rotation.init_task_complete();
        assert_eq!(1, count.get());
        assert_eq!(
            vec![InitSequence::TimerFiredFirst as i64],
            histograms.samples(INIT_SEQUENCE_HISTOGRAM)
        );

        // The next rotation is one hour after the rotation finishes.
        rotation.rotation_finished();
        queue.fast_forward_by(TimeDelta::from_hours(1));
        assert_eq!(2, count.get());
    }

    #[test]
    fn init_task_that_completes_first_is_recorded() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let rotation = MetricsRotationScheduler::new(
            queue,
            Rc::new(|| {}),
            Rc::new(|| TimeDelta::from_hours(1)),
            false,
            histograms.clone(),
        );
        rotation.init_task_complete();
        assert_eq!(
            vec![InitSequence::InitTaskCompletedFirst as i64],
            histograms.samples(INIT_SEQUENCE_HISTOGRAM)
        );
    }
}
