// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/scheduler/task_runner.h` and `.cc`: the task runner of each
//! request priority, which the embedder sets on the net task scheduler thread.
//!
//! The C++ keeps the runners in a process-wide global, which the embedder sets.
//! Here the runners are per thread, as the C++ check on the caller requires.
//! Use [`with_task_runner_globals`] on the scheduler thread to set them.
//!
//! `base::SingleThreadTaskRunner::GetCurrentDefault()` is passed to
//! [`get_task_runner`] as `current_default`. The UMA histogram of the C++ is
//! recorded in the `Histograms` that is passed in.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::token::{Random, SystemRandom};
use net_base_s2::request_priority::{RequestPriority, NUM_PRIORITIES};

/// The UMA histogram that `get_task_runner` records, sampled.
pub const TASK_RUNNER_REQUEST_PRIORITY_HISTOGRAM: &str = "Net.TaskRunner.RequestPriority";

thread_local! {
    /// `g_is_net_task_scheduler_thread`.
    static IS_NET_TASK_SCHEDULER_THREAD: Cell<bool> = const { Cell::new(false) };
    /// `GetTaskRunnerGlobals()`, per thread.
    static TASK_RUNNER_GLOBALS: RefCell<TaskRunnerGlobals> = RefCell::new(TaskRunnerGlobals::default());
}

/// `internal::TaskRunnerGlobals`: the task runner of each priority.
#[derive(Default)]
pub struct TaskRunnerGlobals {
    /// Task runners for each `net::RequestPriority` level. This is set by the
    /// embedder (e.g., NetworkServiceTaskScheduler).
    pub task_runners: [Option<Rc<TaskQueue>>; NUM_PRIORITIES],
}

/// `internal::GetTaskRunnerGlobals()`, for this thread. `f` must not call
/// [`get_task_runner`], which borrows the same globals.
pub fn with_task_runner_globals<T>(f: impl FnOnce(&mut TaskRunnerGlobals) -> T) -> T {
    TASK_RUNNER_GLOBALS.with(|globals| f(&mut globals.borrow_mut()))
}

/// `internal::SetIsNetTaskSchedulerThread`.
pub fn set_is_net_task_scheduler_thread(is_scheduler_thread: bool) {
    IS_NET_TASK_SCHEDULER_THREAD.with(|flag| flag.set(is_scheduler_thread));
}

/// `IsOnNetTaskSchedulerThread()`.
pub fn is_on_net_task_scheduler_thread() -> bool {
    IS_NET_TASK_SCHEDULER_THREAD.with(Cell::get)
}

/// `GetTaskRunner(priority)`. Returns the runner that the embedder set for the
/// priority, or `current_default` if there is none.
///
/// # Panics
///
/// If the embedder set a runner for the priority, and this is not the net task
/// scheduler thread. The C++ has a `CHECK`.
pub fn get_task_runner(
    priority: RequestPriority,
    current_default: &Rc<TaskQueue>,
    histograms: &Histograms,
) -> Rc<TaskQueue> {
    // Sample with a 0.001 probability to reduce metrics overhead.
    if SystemRandom.double() < 0.001 {
        histograms.record(TASK_RUNNER_REQUEST_PRIORITY_HISTOGRAM, priority as i64);
    }

    let runner = TASK_RUNNER_GLOBALS.with(|globals| {
        globals
            .borrow()
            .task_runners
            .get(priority as usize)
            .cloned()
            .flatten()
    });
    if let Some(runner) = runner {
        assert!(
            is_on_net_task_scheduler_thread(),
            "net task runner is used on another thread"
        );
        return runner;
    }

    // Fall back to the default task runner if the embedder does not inject one,
    // for example, when the NetworkServiceTaskScheduler feature is disabled.
    current_default.clone()
}
