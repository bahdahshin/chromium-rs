// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ukm/ukm_rotation_scheduler.h` and `.cc`: the scheduler
//! that drives the log rotations of the UKM service.
//!
//! The C++ class derives from `metrics::MetricsRotationScheduler` and only
//! changes the histogram of the init sequence, to `UKM.InitSequence`. The Rust
//! `MetricsRotationScheduler` has its histogram fixed to `UMA.InitSequence`, so
//! this file builds the same rotation gate on `MetricsScheduler::with_gate`,
//! with the UKM histogram.

use std::cell::Cell;
use std::ops::Deref;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_metrics_s2::metrics_rotation_scheduler::InitSequence;
use components_metrics_s2::metrics_scheduler::{MetricsScheduler, TriggerGate};

/// The histogram of the init sequence, as `UMA_HISTOGRAM_ENUMERATION` records it.
pub const UKM_INIT_SEQUENCE_HISTOGRAM: &str = "UKM.InitSequence";

/// The rotation state that the C++ `MetricsRotationScheduler` keeps.
struct RotationGate {
    init_task_complete: Cell<bool>,
    waiting_for_init_task_complete: Cell<bool>,
    histograms: Histograms,
}

impl RotationGate {
    /// `LogMetricsInitSequence`, with the UKM histogram.
    fn log_metrics_init_sequence(&self, sequence: InitSequence) {
        self.histograms
            .record(UKM_INIT_SEQUENCE_HISTOGRAM, sequence as i64);
    }
}

impl TriggerGate for RotationGate {
    fn should_trigger(&self) -> bool {
        if !self.init_task_complete.get() {
            self.log_metrics_init_sequence(InitSequence::TimerFiredFirst);
            self.waiting_for_init_task_complete.set(true);
            return false;
        }
        true
    }
}

/// `ukm::UkmRotationScheduler`.
pub struct UkmRotationScheduler {
    scheduler: Rc<MetricsScheduler>,
    gate: Rc<RotationGate>,
    /// The interval between rotations in steady state.
    upload_interval_callback: Rc<dyn Fn() -> TimeDelta>,
}

impl UkmRotationScheduler {
    /// `rotation_callback` runs when a log rotation should happen, and must call
    /// [`UkmRotationScheduler::rotation_finished`] when it completes.
    /// `interval_callback` gives the steady interval between rotations.
    pub fn new(
        queue: TaskQueue,
        rotation_callback: Rc<dyn Fn()>,
        fast_startup: bool,
        interval_callback: Rc<dyn Fn() -> TimeDelta>,
        histograms: Histograms,
    ) -> Self {
        let gate = Rc::new(RotationGate {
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

    /// `InitTaskComplete`: called when the startup init task has completed.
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

    /// `RotationFinished`: called when a triggered rotation has finished.
    pub fn rotation_finished(&self) {
        let next_interval = (self.upload_interval_callback)();
        self.scheduler.task_done(next_interval);
    }
}

impl Deref for UkmRotationScheduler {
    type Target = MetricsScheduler;

    fn deref(&self) -> &MetricsScheduler {
        &self.scheduler
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_task_completed_first_is_recorded_under_the_ukm_histogram() {
        let histograms = Histograms::default();
        let scheduler = UkmRotationScheduler::new(
            TaskQueue::default(),
            Rc::new(|| {}),
            false,
            Rc::new(|| TimeDelta::from_secs(60)),
            histograms.clone(),
        );
        scheduler.init_task_complete();
        assert_eq!(
            1,
            histograms.count(
                UKM_INIT_SEQUENCE_HISTOGRAM,
                InitSequence::InitTaskCompletedFirst as i64
            )
        );
        assert_eq!(0, histograms.total("UMA.InitSequence"));
    }
}
