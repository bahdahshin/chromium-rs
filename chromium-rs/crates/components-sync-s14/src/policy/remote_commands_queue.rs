// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/policy/core/common/remote_commands/remote_commands_queue.h` and
//! `.cc`.
//!
//! The timer of the C++ code is a task of a [`TaskQueue`], and the clocks are
//! [`Clock`]s. By default both clocks are the task queue's clock.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeTicks};
use components_password_manager_s6::remote_command_job::RemoteCommandJob;

/// `RemoteCommandsQueue::Observer`.
pub trait Observer {
    /// `OnJobStarted`. Called when a remote command starts running.
    fn on_job_started(&self, command: &RemoteCommandJob);
    /// `OnJobFinished`. Called when a remote command finishes, fails or is being
    /// terminated. After this call the command is destroyed.
    fn on_job_finished(&self, command: &RemoteCommandJob);
}

/// `RemoteCommandsQueue`: runs the commands one at a time, in order.
///
/// The queue lives on one thread. The command runs asynchronously on the task
/// queue that the queue was made with.
pub struct RemoteCommandsQueue {
    inner: Rc<Inner>,
}

struct Inner {
    /// `incoming_commands_`.
    incoming_commands: RefCell<VecDeque<Box<RemoteCommandJob>>>,
    /// `running_command_`. It is `None` while the running command is taken out to
    /// be terminated.
    running_command: RefCell<Option<Box<RemoteCommandJob>>>,
    /// Set while the running command is taken out, and its finished callback has
    /// run. The finish is then done when the command is put back.
    finish_deferred: Cell<bool>,
    /// `clock_`.
    clock: RefCell<Rc<dyn Clock>>,
    /// `tick_clock_`.
    tick_clock: RefCell<Rc<dyn Clock>>,
    /// The task queue of the timer.
    task_queue: TaskQueue,
    /// `execution_timeout_timer_`: the task that terminates the running command.
    timeout_task: Cell<Option<TaskId>>,
    /// `observer_list_`.
    observer_list: ObserverList<dyn Observer>,
}

impl RemoteCommandsQueue {
    /// `RemoteCommandsQueue()`. The timer runs on `task_queue`, and the clocks
    /// are the clock of `task_queue`.
    pub fn new(task_queue: TaskQueue) -> Self {
        let clock: Rc<dyn Clock> = Rc::new(task_queue.clone());
        Self {
            inner: Rc::new(Inner {
                incoming_commands: RefCell::new(VecDeque::new()),
                running_command: RefCell::new(None),
                finish_deferred: Cell::new(false),
                clock: RefCell::new(clock.clone()),
                tick_clock: RefCell::new(clock),
                task_queue,
                timeout_task: Cell::new(None),
                observer_list: ObserverList::default(),
            }),
        }
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.inner.observer_list.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.inner.observer_list.remove(observer);
    }

    /// `AddJob`: adds `job` to the queue. It starts at once if nothing runs.
    pub fn add_job(&self, job: Box<RemoteCommandJob>) {
        self.inner.incoming_commands.borrow_mut().push_back(job);
        let running = self.inner.running_command.borrow().is_some();
        if !running {
            schedule_next_job(&self.inner);
        }
    }

    /// `SetClocksForTesting`.
    pub fn set_clocks_for_testing(&self, clock: Rc<dyn Clock>, tick_clock: Rc<dyn Clock>) {
        *self.inner.clock.borrow_mut() = clock;
        *self.inner.tick_clock.borrow_mut() = tick_clock;
    }

    /// `GetNowTicks`.
    pub fn get_now_ticks(&self) -> TimeTicks {
        let tick_clock = self.inner.tick_clock.borrow().clone();
        tick_clock.now_ticks()
    }

    /// The number of commands that wait to run, not counting the running one.
    pub fn incoming_count(&self) -> usize {
        self.inner.incoming_commands.borrow().len()
    }

    /// Whether a command is running.
    pub fn has_running_command(&self) -> bool {
        self.inner.running_command.borrow().is_some()
    }

    /// The task queue of the timer.
    pub fn task_queue(&self) -> &TaskQueue {
        &self.inner.task_queue
    }
}

impl Drop for RemoteCommandsQueue {
    /// `~RemoteCommandsQueue`: drops the waiting commands, and terminates the
    /// running one.
    fn drop(&mut self) {
        self.inner.incoming_commands.borrow_mut().clear();
        if let Some(job) = take_running_for_terminate(&self.inner) {
            put_back_after_terminate(&self.inner, job);
        }
    }
}

/// `ScheduleNextJob`.
fn schedule_next_job(inner: &Rc<Inner>) {
    let next = inner.incoming_commands.borrow_mut().pop_front();
    let Some(job) = next else {
        return;
    };
    *inner.running_command.borrow_mut() = Some(job);

    let timeout = match inner.running_command.borrow().as_ref() {
        Some(job) => job.get_command_timeout(),
        None => return,
    };
    let weak: Weak<Inner> = Rc::downgrade(inner);
    let timeout_task = inner.task_queue.post_delayed(timeout, move || {
        if let Some(inner) = weak.upgrade() {
            on_command_timeout(&inner);
        }
    });
    inner.timeout_task.set(Some(timeout_task));

    let now = inner.clock.borrow().clone().now();
    let now_ticks = inner.tick_clock.borrow().clone().now_ticks();
    let weak: Weak<Inner> = Rc::downgrade(inner);
    // The command is taken out while it runs, so that no borrow of the queue is
    // held if its finished callback runs inside `run`. The finish is then done
    // below, after the command is put back.
    let Some(mut job) = inner.running_command.borrow_mut().take() else {
        return;
    };
    let started = job.run(
        now,
        now_ticks,
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                current_job_finished(&inner);
            }
        }),
    );
    *inner.running_command.borrow_mut() = Some(job);
    if started {
        {
            let running = inner.running_command.borrow();
            if let Some(job) = running.as_ref() {
                inner
                    .observer_list
                    .notify(|observer| observer.on_job_started(job));
            }
        }
        // A finish that came during `run` is done now.
        if inner.finish_deferred.replace(false) {
            finish_running(inner);
        }
    } else {
        finish_running(inner);
    }
}

/// `CurrentJobFinished`. It is also the finished callback of the running
/// command. The command can call it while it is out of the queue, during
/// [`schedule_next_job`] or [`on_command_timeout`]. The work is then left to the
/// caller, which does it once the command is back.
fn current_job_finished(inner: &Rc<Inner>) {
    let running = inner.running_command.borrow().is_some();
    if !running {
        inner.finish_deferred.set(true);
        return;
    }
    finish_running(inner);
}

/// The part of `CurrentJobFinished` that needs the running command.
fn finish_running(inner: &Rc<Inner>) {
    if let Some(timeout_task) = inner.timeout_task.take() {
        inner.task_queue.cancel(timeout_task);
    }
    {
        let running = inner.running_command.borrow();
        if let Some(job) = running.as_ref() {
            inner
                .observer_list
                .notify(|observer| observer.on_job_finished(job));
        }
    }
    // Dropped after the borrow ends, since dropping can run code.
    let finished = inner.running_command.borrow_mut().take();
    drop(finished);
    schedule_next_job(inner);
}

/// `OnCommandTimeout`: terminates the running command.
fn on_command_timeout(inner: &Rc<Inner>) {
    if let Some(job) = take_running_for_terminate(inner) {
        put_back_after_terminate(inner, job);
    }
}

/// Takes the running command out, so that it can be terminated. The finished
/// callback runs during the termination, and must not see a borrow of the
/// command.
fn take_running_for_terminate(inner: &Rc<Inner>) -> Option<Box<RemoteCommandJob>> {
    let mut job = inner.running_command.borrow_mut().take()?;
    job.terminate();
    Some(job)
}

/// Puts the command back, and does the finish that the callback deferred.
fn put_back_after_terminate(inner: &Rc<Inner>, job: Box<RemoteCommandJob>) {
    *inner.running_command.borrow_mut() = Some(job);
    if inner.finish_deferred.replace(false) {
        finish_running(inner);
    }
}

#[cfg(test)]
mod tests;
