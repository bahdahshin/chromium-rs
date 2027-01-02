// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/component_updater/timer.h` and `.cc`: a timer that runs
//! a task after an initial delay, and then again after each `delay`.
//!
//! The C++ `base::OneShotTimer` is a posted task of [`TaskQueue`], and its id
//! is kept so that it can be cancelled.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

struct TimerState {
    delay: TimeDelta,
    user_task: Option<Rc<dyn Fn()>>,
    /// The task that fires the timer next, if it is pending.
    task: Option<TaskId>,
}

/// `component_updater::Timer`.
pub struct Timer {
    queue: TaskQueue,
    state: Rc<RefCell<TimerState>>,
}

impl Timer {
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            state: Rc::new(RefCell::new(TimerState {
                delay: TimeDelta::ZERO,
                user_task: None,
                task: None,
            })),
        }
    }

    /// Runs `user_task` after `initial_delay`, and then after each `delay`,
    /// until [`Timer::stop`] or the timer is dropped.
    pub fn start(&mut self, initial_delay: TimeDelta, delay: TimeDelta, user_task: Rc<dyn Fn()>) {
        {
            let mut state = self.state.borrow_mut();
            state.delay = delay;
            state.user_task = Some(user_task);
        }
        schedule(&self.queue, &self.state, initial_delay);
    }

    /// Stops the timer. A task that is running still finishes.
    pub fn stop(&self) {
        let task = self.state.borrow_mut().task.take();
        if let Some(task) = task {
            self.queue.cancel(task);
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Posts the task that fires the timer after `delay`. Starting again replaces
/// the task that was pending.
fn schedule(queue: &TaskQueue, state: &Rc<RefCell<TimerState>>, delay: TimeDelta) {
    let previous = state.borrow_mut().task.take();
    if let Some(previous) = previous {
        queue.cancel(previous);
    }
    let weak = Rc::downgrade(state);
    let task_queue = queue.clone();
    let id = queue.post_delayed(delay, move || on_delay(&weak, &task_queue));
    state.borrow_mut().task = Some(id);
}

/// `Timer::OnDelay`: runs the user task, then starts the timer again with the
/// steady delay. The user task runs with no borrow held, so it may call
/// `stop`.
fn on_delay(state: &Weak<RefCell<TimerState>>, queue: &TaskQueue) {
    let Some(strong) = state.upgrade() else {
        return;
    };
    // The task that just ran is no longer pending.
    let (user_task, delay) = {
        let mut current = strong.borrow_mut();
        current.task = None;
        (current.user_task.clone(), current.delay)
    };
    if let Some(user_task) = user_task {
        user_task();
    }
    schedule(queue, &strong, delay);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::RunLoop;
    use chromium_base::time::TimeDelta;

    /// Stands in for `TimerClientMock`.
    struct TimerClientMock {
        max_count: i32,
        count: RefCell<i32>,
        quit: Box<dyn Fn()>,
    }

    impl TimerClientMock {
        fn on_timer_event(&self) {
            *self.count.borrow_mut() += 1;
            if *self.count.borrow() >= self.max_count {
                (self.quit)();
            }
        }

        fn count(&self) -> i32 {
            *self.count.borrow()
        }
    }

    #[test]
    fn start() {
        let queue = TaskQueue::default();
        let run_loop = RunLoop::default();
        let client = Rc::new(TimerClientMock {
            max_count: 3,
            count: RefCell::new(0),
            quit: Box::new(run_loop.quit_closure()),
        });
        assert_eq!(0, client.count());

        let mut timer = Timer::new(queue.clone());
        let delay = TimeDelta::from_millis(1);
        let weak_client = Rc::downgrade(&client);
        timer.start(
            delay,
            delay,
            Rc::new(move || {
                if let Some(client) = weak_client.upgrade() {
                    client.on_timer_event();
                }
            }),
        );
        run_loop.run(&queue);
        timer.stop();
        assert_eq!(3, client.count());
    }
}
