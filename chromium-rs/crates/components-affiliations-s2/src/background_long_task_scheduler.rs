// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/unexportable_keys/background_long_task_scheduler.h` and
//! `.cc`.
//!
//! The tasks are kept as `Rc<dyn BackgroundTask>`, so that the running task can
//! be cloned out of the scheduler's state before a reply runs. No borrow of the
//! state is held while a task runs, replies, or is posted. The C++ `WeakPtr` of
//! the scheduler is a `Weak` of the `Rc` that owns it, and the histogram
//! samples go to a [`Histograms`] that the caller passes in.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use components_download_s1::background_task_type::get_background_task_type_suffix_for_histograms;
use components_prefs_s1::background_task_priority::{
    get_background_task_priority_suffix_for_histograms, BackgroundTaskPriority, NUM_TASK_PRIORITIES,
};
use components_skills_s1::background_task::{
    BackgroundTask, BackgroundTaskStatus, SequencedTaskRunner,
};

/// `RecordDurationHistogramWithAndWithoutSuffix`: records `duration` in the
/// histogram `base_histogram_name` and in the same name with `suffix` appended.
fn record_duration_histogram_with_and_without_suffix(
    histograms: &Histograms,
    base_histogram_name: &str,
    suffix: &str,
    duration: TimeDelta,
) {
    histograms.record(base_histogram_name, duration.in_millis());
    histograms.record(
        &format!("{base_histogram_name}{suffix}"),
        duration.in_millis(),
    );
}

/// `unexportable_keys::BackgroundLongTaskScheduler`: runs the background tasks
/// one at a time, in the order of their priority and of their posting.
pub struct BackgroundLongTaskScheduler {
    /// One queue per priority; the index is the priority.
    task_queue_by_priority: RefCell<[VecDeque<Rc<dyn BackgroundTask>>; NUM_TASK_PRIORITIES]>,
    /// The task that is running on `background_task_runner`. `None` if no task
    /// is running.
    running_task: RefCell<Option<Rc<dyn BackgroundTask>>>,
    /// The runner that has at most one task of the scheduler in its queue at any
    /// moment.
    background_task_runner: Rc<dyn SequencedTaskRunner>,
    histograms: Histograms,
    weak_self: Weak<Self>,
}

impl BackgroundLongTaskScheduler {
    /// `BackgroundLongTaskScheduler(background_task_runner)`.
    pub fn new(
        background_task_runner: Rc<dyn SequencedTaskRunner>,
        histograms: Histograms,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            task_queue_by_priority: RefCell::new(std::array::from_fn(|_| VecDeque::new())),
            running_task: RefCell::new(None),
            background_task_runner,
            histograms,
            weak_self: weak_self.clone(),
        })
    }

    /// `PostTask(task)`: queues the task, and runs it now if no task is running.
    pub fn post_task(&self, task: Box<dyn BackgroundTask>) {
        self.post_task_rc(Rc::from(task));
    }

    /// `PostTask` for a task that is already shared.
    fn post_task_rc(&self, task: Rc<dyn BackgroundTask>) {
        let priority = task.get_priority();
        self.get_task_queue_for_priority(priority).push_back(task);
        // If no task is running, schedule `task` immediately.
        if self.running_task.borrow().is_none() {
            self.maybe_run_next_pending_task();
        }
    }

    /// `OnTaskCompleted(task)`. Called by the task on the posting sequence, when
    /// it has run. Does nothing if the scheduler has been destroyed.
    fn on_task_completed(weak_self: &Weak<Self>, task: &dyn BackgroundTask) {
        let Some(this) = weak_self.upgrade() else {
            return;
        };
        // The task is the running task: the scheduler runs one task at a time,
        // and a running task is not replaced until it completes. The task that
        // the callback gets shares its state with the running task, and is not
        // the same object, so the identity is not compared here.
        let running = this.running_task.borrow().clone();
        // Task must have been run before being completed.
        // `CHECK(elapsed_time_since_run.has_value())`: a failed check panics.
        let elapsed_time_since_run = task.get_elapsed_time_since_run();
        assert!(
            elapsed_time_since_run.is_some(),
            "Task must have been run before being completed"
        );
        let elapsed_time_since_run = elapsed_time_since_run.unwrap_or_default();
        record_duration_histogram_with_and_without_suffix(
            &this.histograms,
            "Crypto.UnexportableKeys.BackgroundTaskRunDuration",
            get_background_task_type_suffix_for_histograms(task.get_type()),
            elapsed_time_since_run,
        );
        record_duration_histogram_with_and_without_suffix(
            &this.histograms,
            "Crypto.UnexportableKeys.BackgroundTaskDuration",
            get_background_task_priority_suffix_for_histograms(task.get_priority()),
            task.get_elapsed_time_since_scheduled(),
        );
        if task.should_retry() {
            task.reset_state_before_retry();
            // `PostTask()` schedules the next task, so `maybe_run_next_pending_task`
            // is not called here.
            *this.running_task.borrow_mut() = None;
            if let Some(retried) = running {
                this.post_task_rc(retried);
            }
        } else {
            // The reply runs while the task is still the running task, so a post
            // from the reply only queues its task.
            task.reply_with_result();
            *this.running_task.borrow_mut() = None;
            this.maybe_run_next_pending_task();
        }
    }

    /// `MaybeRunNextPendingTask()`: runs the next task, if there is one.
    fn maybe_run_next_pending_task(&self) {
        debug_assert!(self.running_task.borrow().is_none());
        let next_task = self.take_next_pending_task();
        *self.running_task.borrow_mut() = next_task.clone();
        let Some(next_task) = next_task else {
            // There are no more pending tasks. Nothing to do.
            return;
        };
        record_duration_histogram_with_and_without_suffix(
            &self.histograms,
            "Crypto.UnexportableKeys.BackgroundTaskQueueWaitDuration",
            get_background_task_priority_suffix_for_histograms(next_task.get_priority()),
            next_task.get_elapsed_time_since_scheduled(),
        );
        let weak_self = self.weak_self.clone();
        next_task.run(
            self.background_task_runner.as_ref(),
            Box::new(move |task: &dyn BackgroundTask| {
                Self::on_task_completed(&weak_self, task);
            }),
        );
    }

    /// `GetTaskQueueForPriority(priority)`.
    ///
    /// # Panics
    ///
    /// Panics if the priority has no queue, as the C++ `CHECK_LT` does.
    fn get_task_queue_for_priority(
        &self,
        priority: BackgroundTaskPriority,
    ) -> std::cell::RefMut<'_, VecDeque<Rc<dyn BackgroundTask>>> {
        let index = priority as usize;
        assert!(index < NUM_TASK_PRIORITIES);
        std::cell::RefMut::map(self.task_queue_by_priority.borrow_mut(), |queues| {
            &mut queues[index]
        })
    }

    /// `GetHighestPriorityNonEmptyTaskQueue()`: the index of the queue with the
    /// highest priority that has a task, if there is one.
    fn get_highest_priority_non_empty_task_queue(&self) -> Option<usize> {
        // Highest priority has the highest value.
        let queues = self.task_queue_by_priority.borrow();
        (0..NUM_TASK_PRIORITIES)
            .rev()
            .find(|&index| !queues[index].is_empty())
    }

    /// `TakeNextPendingTask()`: removes the task of the highest priority, and
    /// drops the canceled tasks that it finds first.
    fn take_next_pending_task(&self) -> Option<Rc<dyn BackgroundTask>> {
        loop {
            let index = self.get_highest_priority_non_empty_task_queue()?;
            let next_task = self.task_queue_by_priority.borrow_mut()[index].pop_front();
            let Some(next_task) = next_task else {
                continue;
            };
            if next_task.get_status() == BackgroundTaskStatus::Canceled {
                // Dismiss a canceled task and try the next one.
                continue;
            }
            debug_assert_eq!(next_task.get_status(), BackgroundTaskStatus::Pending);
            return Some(next_task);
        }
    }
}
