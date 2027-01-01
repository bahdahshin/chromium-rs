// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/gcm_delayed_task_controller.h` and
//! `gcm_delayed_task_controller.cc`.
//!
//! Tasks that must wait until the GCM component is ready are queued with
//! [`GcmDelayedTaskController::add_task`]. [`GcmDelayedTaskController::set_ready`]
//! runs them in the order in which they were added.
//!
//! ## Differences from the C++
//!
//! - `UmaHistogramMediumTimes` records into the [`Histograms`] given to
//!   [`GcmDelayedTaskController::new`], in milliseconds.
//! - The tasks are `FnOnce()` boxes.

use std::collections::VecDeque;
use std::time::Instant;

use chromium_base::metrics::Histograms;

/// The histogram of the time until the controller is ready.
const READY_TIME_HISTOGRAM: &str = "GCM.DelayedTaskControlledReadyTime";

/// Controls tasks that must wait until the GCM component is ready.
pub struct GcmDelayedTaskController {
    histograms: Histograms,
    // `time_created_`.
    time_created: Instant,
    // Flag that says that the controlled component is ready.
    ready: bool,
    delayed_tasks: VecDeque<Box<dyn FnOnce()>>,
}

impl GcmDelayedTaskController {
    /// `GCMDelayedTaskController()`.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            histograms,
            time_created: Instant::now(),
            ready: false,
            delayed_tasks: VecDeque::new(),
        }
    }

    /// `AddTask(task)`: adds a task that is run once the controller is ready.
    pub fn add_task(&mut self, task: Box<dyn FnOnce()>) {
        self.delayed_tasks.push_back(task);
    }

    /// `SetReady()`: sets the ready state, and runs all of the pending tasks.
    pub fn set_ready(&mut self) {
        if !self.ready {
            let elapsed = self.time_created.elapsed();
            self.histograms
                .record(READY_TIME_HISTOGRAM, elapsed.as_millis() as i64);
        }
        self.ready = true;
        self.run_tasks();
    }

    /// `CanRunTaskWithoutDelay()`: whether the controller is ready.
    pub fn can_run_task_without_delay(&self) -> bool {
        self.ready
    }

    /// `RunTasks()`: runs the pending tasks in order. A task that adds a task is
    /// followed by that task as well, as in the C++ loop over the vector.
    fn run_tasks(&mut self) {
        debug_assert!(self.ready);
        while let Some(task) = self.delayed_tasks.pop_front() {
            task();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn controller() -> GcmDelayedTaskController {
        GcmDelayedTaskController::new(Histograms::default())
    }

    #[test]
    fn set_ready_with_no_tasks() {
        let mut controller = controller();
        assert!(!controller.can_run_task_without_delay());
        controller.set_ready();
        assert!(controller.can_run_task_without_delay());
    }

    #[test]
    fn pending_tasks_are_triggered_when_set_ready() {
        let mut controller = controller();
        let triggered = Rc::new(Cell::new(0));
        for _ in 0..2 {
            let counter = Rc::clone(&triggered);
            controller.add_task(Box::new(move || counter.set(counter.get() + 1)));
        }
        assert_eq!(0, triggered.get());
        controller.set_ready();
        assert_eq!(2, triggered.get());
    }

    #[test]
    fn tasks_run_in_the_order_they_were_added() {
        let mut controller = controller();
        let order = Rc::new(std::cell::RefCell::new(Vec::new()));
        for value in [1, 2, 3] {
            let order = Rc::clone(&order);
            controller.add_task(Box::new(move || order.borrow_mut().push(value)));
        }
        controller.set_ready();
        assert_eq!(vec![1, 2, 3], *order.borrow());
    }

    #[test]
    fn ready_time_is_recorded_once() {
        let histograms = Histograms::default();
        let mut controller = GcmDelayedTaskController::new(histograms.clone());
        controller.set_ready();
        controller.set_ready();
        assert_eq!(1, histograms.total(READY_TIME_HISTOGRAM));
    }
}
