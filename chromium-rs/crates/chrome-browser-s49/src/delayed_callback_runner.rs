// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/incident_reporting/delayed_callback_runner.{h,cc}`.
//!
//! The C++ class posts each callback to a task runner, one after another, with a
//! delay before the first callback and between callbacks. The timer is a
//! delayed task of a [`TaskQueue`]. The task runner is a [`TaskQueue`] as well,
//! since the callbacks are not `Send`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// The state that the timer task and the public methods share.
struct Shared {
    task_runner: TaskQueue,
    delay: TimeDelta,
    /// The list of callbacks to run. A callback is removed when it is posted.
    callbacks: VecDeque<Box<dyn FnOnce()>>,
    /// Whether there is work to be done from `callbacks`.
    has_work: bool,
    /// The pending timer task, if the timer is running.
    timer: Option<TaskId>,
}

/// Runs registered callbacks on a task runner, waiting for `delay` before the
/// first callback and between callbacks.
pub struct DelayedCallbackRunner {
    shared: Rc<RefCell<Shared>>,
}

impl DelayedCallbackRunner {
    /// Creates a runner that posts its callbacks to `task_runner`, and waits
    /// for `delay` before and between each callback.
    pub fn new(delay: TimeDelta, task_runner: TaskQueue) -> Self {
        Self {
            shared: Rc::new(RefCell::new(Shared {
                task_runner,
                delay,
                callbacks: VecDeque::new(),
                has_work: false,
                timer: None,
            })),
        }
    }

    /// Registers `callback` with the runner. The callback is held until it is
    /// run, or until the runner is dropped.
    pub fn register_callback(&self, callback: Box<dyn FnOnce()>) {
        self.shared.borrow_mut().callbacks.push_back(callback);
    }

    /// Starts running the callbacks after the delay.
    pub fn start(&self) {
        // Nothing to do if the runner is already running or nothing has been added.
        {
            let shared = self.shared.borrow();
            if shared.has_work || shared.callbacks.is_empty() {
                return;
            }
        }
        // Prime the system with the first callback.
        self.shared.borrow_mut().has_work = true;
        // Point the starter pistol in the air and pull the trigger.
        reset_timer(&self.shared);
    }
}

impl Drop for DelayedCallbackRunner {
    fn drop(&mut self) {
        // The callbacks are dropped after the borrow ends, since a callback
        // can run code when it is dropped.
        let (task_runner, timer, callbacks) = {
            let mut shared = self.shared.borrow_mut();
            (
                shared.task_runner.clone(),
                shared.timer.take(),
                std::mem::take(&mut shared.callbacks),
            )
        };
        if let Some(id) = timer {
            task_runner.cancel(id);
        }
        drop(callbacks);
    }
}

/// Restarts the timer with the delay of the runner. The timer holds only a weak
/// reference to the runner, so that the runner can be dropped while it waits.
fn reset_timer(shared: &Rc<RefCell<Shared>>) {
    let (task_runner, delay, previous) = {
        let mut state = shared.borrow_mut();
        (state.task_runner.clone(), state.delay, state.timer.take())
    };
    if let Some(id) = previous {
        task_runner.cancel(id);
    }
    let weak: Weak<RefCell<Shared>> = Rc::downgrade(shared);
    let id = task_runner.post_delayed(delay, move || {
        if let Some(shared) = weak.upgrade() {
            on_timer(&shared);
        }
    });
    shared.borrow_mut().timer = Some(id);
}

/// Runs the next callback on the task runner. The timer is restarted to process
/// the next callback if there is one.
fn on_timer(shared: &Rc<RefCell<Shared>>) {
    let (task_runner, next) = {
        let mut state = shared.borrow_mut();
        state.timer = None;
        (state.task_runner.clone(), state.callbacks.pop_front())
    };
    if let Some(callback) = next {
        task_runner.post(callback);
    }
    // Remove this callback and get ready for the next if there is one.
    let has_work = {
        let mut state = shared.borrow_mut();
        state.has_work = !state.callbacks.is_empty();
        state.has_work
    };
    if has_work {
        reset_timer(shared);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default, Clone, Copy)]
    struct CallbackState {
        run: bool,
        deleted: bool,
    }

    /// Records which callbacks ran and which were deleted, as the C++ fixture does.
    #[derive(Default)]
    struct Fixture {
        callbacks: BTreeMap<String, CallbackState>,
        deletions_remaining: usize,
    }

    /// Dropping the guard records the deletion of the callback it belongs to.
    struct CallbackArgument {
        name: String,
        fixture: Rc<RefCell<Fixture>>,
    }

    impl Drop for CallbackArgument {
        fn drop(&mut self) {
            let mut fixture = self.fixture.borrow_mut();
            let state = fixture.callbacks.entry(self.name.clone()).or_default();
            assert!(!state.deleted, "{} deleted twice", self.name);
            state.deleted = true;
            fixture.deletions_remaining -= 1;
        }
    }

    fn new_queue_and_fixture() -> (TaskQueue, Rc<RefCell<Fixture>>) {
        (
            TaskQueue::default(),
            Rc::new(RefCell::new(Fixture::default())),
        )
    }

    /// Registers a callback that records its running and deletion under `name`.
    fn register_test_callback(
        runner: &DelayedCallbackRunner,
        fixture: &Rc<RefCell<Fixture>>,
        name: &str,
    ) {
        {
            let mut state = fixture.borrow_mut();
            state
                .callbacks
                .insert(name.to_string(), CallbackState::default());
            state.deletions_remaining += 1;
        }
        runner.register_callback(make_callback(fixture, name));
    }

    /// Returns a callback that records that it ran. Its guard records the
    /// deletion when the callback is destroyed.
    fn make_callback(fixture: &Rc<RefCell<Fixture>>, name: &str) -> Box<dyn FnOnce()> {
        let guard = CallbackArgument {
            name: name.to_string(),
            fixture: Rc::clone(fixture),
        };
        let fixture = Rc::clone(fixture);
        let name = name.to_string();
        Box::new(move || {
            let _guard = guard;
            let mut fixture = fixture.borrow_mut();
            let state = fixture.callbacks.entry(name.clone()).or_default();
            assert!(!state.run, "{name} run twice");
            state.run = true;
        })
    }

    fn callback_was_run(fixture: &Rc<RefCell<Fixture>>, name: &str) -> bool {
        fixture
            .borrow()
            .callbacks
            .get(name)
            .is_some_and(|state| state.run)
    }

    fn callback_was_deleted(fixture: &Rc<RefCell<Fixture>>, name: &str) -> bool {
        fixture
            .borrow()
            .callbacks
            .get(name)
            .is_some_and(|state| state.deleted)
    }

    /// Runs the queue until every callback is deleted, as the C++ run loop does.
    fn wait_for_all_deletions(queue: &TaskQueue, fixture: &Rc<RefCell<Fixture>>) {
        queue.run_until_idle();
        assert_eq!(fixture.borrow().deletions_remaining, 0);
    }

    #[test]
    fn not_run_deleted() {
        let (queue, fixture) = new_queue_and_fixture();
        let runner = DelayedCallbackRunner::new(TimeDelta::ZERO, queue.clone());
        let name = "one";
        register_test_callback(&runner, &fixture, name);
        drop(runner);
        wait_for_all_deletions(&queue, &fixture);
        assert!(!callback_was_run(&fixture, name));
        assert!(callback_was_deleted(&fixture, name));
    }

    #[test]
    fn run_deleted() {
        let (queue, fixture) = new_queue_and_fixture();
        let runner = DelayedCallbackRunner::new(TimeDelta::ZERO, queue.clone());
        let name = "one";
        register_test_callback(&runner, &fixture, name);
        runner.start();
        wait_for_all_deletions(&queue, &fixture);
        assert!(callback_was_run(&fixture, name));
        assert!(callback_was_deleted(&fixture, name));
    }

    #[test]
    fn add_while_running_run() {
        let (queue, fixture) = new_queue_and_fixture();
        let runner = Rc::new(DelayedCallbackRunner::new(TimeDelta::ZERO, queue.clone()));
        let name = "one";
        let name2 = "two";
        // Post a task to register a new callback after start() is called.
        {
            let runner = Rc::clone(&runner);
            let fixture = Rc::clone(&fixture);
            queue.post(move || register_test_callback(&runner, &fixture, "two"));
        }
        register_test_callback(&runner, &fixture, name);
        runner.start();
        wait_for_all_deletions(&queue, &fixture);
        assert!(callback_was_run(&fixture, name));
        assert!(callback_was_deleted(&fixture, name));
        assert!(callback_was_run(&fixture, name2));
        assert!(callback_was_deleted(&fixture, name2));
    }

    #[test]
    fn multiple_runs() {
        let (queue, fixture) = new_queue_and_fixture();
        let runner = DelayedCallbackRunner::new(TimeDelta::ZERO, queue.clone());
        let name = "one";
        let name2 = "two";
        register_test_callback(&runner, &fixture, name);
        runner.start();
        wait_for_all_deletions(&queue, &fixture);
        assert!(callback_was_run(&fixture, name));
        assert!(callback_was_deleted(&fixture, name));
        register_test_callback(&runner, &fixture, name2);
        runner.start();
        wait_for_all_deletions(&queue, &fixture);
        assert!(callback_was_run(&fixture, name2));
        assert!(callback_was_deleted(&fixture, name2));
    }
}
