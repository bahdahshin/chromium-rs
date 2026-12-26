// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/dwa/dwa_rotation_scheduler.{h,cc}`.
//!
//! The C++ class derives from `metrics::MetricsRotationScheduler` and overrides
//! only `LogMetricsInitSequence`, so that the init sequence goes to
//! `DWA.InitSequence` and not to `UMA.InitSequence`. The base scheduler of
//! `components-metrics-s2` keeps its gate private, so this module builds the
//! same rotation logic on the public parts of `MetricsScheduler`
//! ([`MetricsScheduler::with_gate`], [`MetricsScheduler::task_done`] and
//! [`MetricsScheduler::trigger_task`]), with the DWA histogram name. The base
//! crate is not changed.

use std::cell::Cell;
use std::ops::Deref;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_metrics_s2::metrics_rotation_scheduler::InitSequence;
use components_metrics_s2::metrics_scheduler::{MetricsScheduler, TriggerGate};

/// The histogram that the DWA scheduler records the init sequence in.
pub const DWA_INIT_SEQUENCE_HISTOGRAM: &str = "DWA.InitSequence";

/// The state of the DWA rotation scheduler, which the C++ class keeps as
/// `init_task_complete_` and `waiting_for_init_task_complete_`.
struct DwaRotationGate {
    /// Whether `init_task_complete` has been called.
    init_task_complete: Cell<bool>,
    /// Whether the initial timer fired before the init task completed.
    waiting_for_init_task_complete: Cell<bool>,
    histograms: Histograms,
}

impl DwaRotationGate {
    /// `DwaRotationScheduler::LogMetricsInitSequence`.
    fn log_metrics_init_sequence(&self, sequence: InitSequence) {
        self.histograms
            .record(DWA_INIT_SEQUENCE_HISTOGRAM, sequence as i64);
    }
}

impl TriggerGate for DwaRotationGate {
    /// `MetricsRotationScheduler::TriggerTask`: if the timer fired before the
    /// init task completed, the upload waits for the init task.
    fn should_trigger(&self) -> bool {
        if !self.init_task_complete.get() {
            self.log_metrics_init_sequence(InitSequence::TimerFiredFirst);
            self.waiting_for_init_task_complete.set(true);
            return false;
        }
        true
    }
}

/// Scheduler to drive a DWA service's log rotations.
pub struct DwaRotationScheduler {
    scheduler: Rc<MetricsScheduler>,
    gate: Rc<DwaRotationGate>,
    /// Gets the interval between rotations in steady state.
    upload_interval_callback: Rc<dyn Fn() -> TimeDelta>,
}

impl DwaRotationScheduler {
    /// Creates a scheduler with `rotation_callback`, which is called when log
    /// rotation should happen, and `interval_callback`, which gives the interval
    /// between rotations in steady state. The callback must arrange to call
    /// [`Self::rotation_finished`] when the rotation completes.
    pub fn new(
        queue: TaskQueue,
        rotation_callback: Rc<dyn Fn()>,
        interval_callback: Rc<dyn Fn() -> TimeDelta>,
        fast_startup: bool,
        histograms: Histograms,
    ) -> Self {
        let gate = Rc::new(DwaRotationGate {
            init_task_complete: Cell::new(false),
            waiting_for_init_task_complete: Cell::new(false),
            histograms,
        });
        let scheduler =
            MetricsScheduler::with_gate(queue, rotation_callback, fast_startup, gate.clone());
        Self {
            scheduler,
            gate,
            upload_interval_callback: interval_callback,
        }
    }

    /// `MetricsRotationScheduler::InitTaskComplete`: called when the startup init
    /// task has completed.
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

    /// `MetricsRotationScheduler::RotationFinished`: called when a triggered
    /// rotation finishes.
    pub fn rotation_finished(&self) {
        let next_interval = (self.upload_interval_callback)();
        self.scheduler.task_done(next_interval);
    }

    /// The base scheduler, for `start`, `stop` and the other `MetricsScheduler`
    /// methods.
    pub fn base(&self) -> &MetricsScheduler {
        &self.scheduler
    }
}

impl Deref for DwaRotationScheduler {
    type Target = MetricsScheduler;

    fn deref(&self) -> &MetricsScheduler {
        &self.scheduler
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_that_fires_before_init_waits_and_logs_to_dwa() {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let count = Rc::new(Cell::new(0));
        let task_count = count.clone();
        let scheduler = DwaRotationScheduler::new(
            queue.clone(),
            Rc::new(move || task_count.set(task_count.get() + 1)),
            Rc::new(|| TimeDelta::from_hours(1)),
            false,
            histograms.clone(),
        );

        scheduler.start();
        queue.fast_forward_by(TimeDelta::from_secs(60));
        assert_eq!(0, count.get());
        assert_eq!(
            vec![InitSequence::TimerFiredFirst as i64],
            histograms.samples(DWA_INIT_SEQUENCE_HISTOGRAM)
        );
        assert!(histograms.samples("UMA.InitSequence").is_empty());

        // The init task completes, and the waiting upload runs.
        scheduler.init_task_complete();
        assert_eq!(1, count.get());

        // The next rotation is one hour after the rotation finishes.
        scheduler.rotation_finished();
        queue.fast_forward_by(TimeDelta::from_hours(1));
        assert_eq!(2, count.get());
    }

    #[test]
    fn init_task_that_completes_first_logs_to_dwa() {
        let histograms = Histograms::default();
        let scheduler = DwaRotationScheduler::new(
            TaskQueue::default(),
            Rc::new(|| {}),
            Rc::new(|| TimeDelta::from_hours(1)),
            false,
            histograms.clone(),
        );
        scheduler.init_task_complete();
        assert_eq!(
            vec![InitSequence::InitTaskCompletedFirst as i64],
            histograms.samples(DWA_INIT_SEQUENCE_HISTOGRAM)
        );
        assert!(histograms.samples("UMA.InitSequence").is_empty());
    }
}
