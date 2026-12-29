// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/domain_reliability/dispatcher.{h,cc}.
//!
//! Tasks are keyed by an increasing number instead of by address. Eligible
//! tasks run in the order they were scheduled, where C++ orders them by
//! pointer address (which is not defined behaviour to rely on).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;

use crate::util::{MockableTime, Timer};

/// One scheduled task. The timer is owned by the task, so removing the task
/// stops the timer.
struct Task {
    closure: Option<Box<dyn FnOnce()>>,
    timer: Box<dyn Timer>,
    min_delay: TimeDelta,
    max_delay: TimeDelta,
    eligible: bool,
}

struct Inner {
    time: Rc<dyn MockableTime>,
    /// All tasks, waiting or eligible.
    tasks: BTreeMap<u64, Task>,
    /// The tasks that have passed their minimum delay.
    eligible_tasks: BTreeSet<u64>,
    next_id: u64,
}

/// Runs tasks during a specified interval. `run_eligible_tasks` gives any task
/// a chance to run early, if its minimum delay has passed. Tasks that are not
/// run early run once their maximum delay has passed.
///
/// The handle is cheap to clone, and all clones share the tasks. Timers keep
/// only weak references, so dropping the last handle drops the tasks.
#[derive(Clone)]
pub struct DomainReliabilityDispatcher {
    inner: Rc<RefCell<Inner>>,
}

/// `MakeTaskWaiting`: adds the task to the set of all tasks and starts the
/// timer for its minimum delay.
fn make_task_waiting(inner: &Rc<RefCell<Inner>>, id: u64) {
    let weak: Weak<RefCell<Inner>> = Rc::downgrade(inner);
    let mut state = inner.borrow_mut();
    let Some(task) = state.tasks.get_mut(&id) else {
        return;
    };
    debug_assert!(!task.eligible);
    debug_assert!(!task.timer.is_running());
    let delay = task.min_delay;
    task.timer.start(
        delay,
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                make_task_eligible(&inner, id);
            }
        }),
    );
}

/// `MakeTaskEligible`: marks the task eligible and starts the timer for the
/// rest of its interval.
fn make_task_eligible(inner: &Rc<RefCell<Inner>>, id: u64) {
    let weak: Weak<RefCell<Inner>> = Rc::downgrade(inner);
    let mut state = inner.borrow_mut();
    let Inner {
        tasks,
        eligible_tasks,
        ..
    } = &mut *state;
    let Some(task) = tasks.get_mut(&id) else {
        return;
    };
    debug_assert!(!task.eligible);
    task.eligible = true;
    eligible_tasks.insert(id);
    let delay = task.max_delay - task.min_delay;
    task.timer.start(
        delay,
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                run_and_delete_task(&inner, id);
            }
        }),
    );
}

/// `RunAndDeleteTask`: runs the task's closure, then removes the task from
/// both sets and drops it. The closure runs without the state borrowed, since
/// it may schedule tasks.
///
/// # Panics
///
/// Panics if the task is not found after its closure ran (the C++ `CHECK`).
fn run_and_delete_task(inner: &Rc<RefCell<Inner>>, id: u64) {
    // A task whose closure is already taken is running, or gone.
    let closure = {
        let mut state = inner.borrow_mut();
        let Some(task) = state.tasks.get_mut(&id) else {
            return;
        };
        task.closure.take()
    };
    let Some(closure) = closure else {
        return;
    };
    closure();
    let removed = {
        let mut state = inner.borrow_mut();
        let state = &mut *state;
        let eligible = state.tasks.get(&id).is_some_and(|task| task.eligible);
        if eligible {
            state.eligible_tasks.remove(&id);
        }
        state.tasks.remove(&id)
    };
    // The task owns the timer. Dropping it can run code, so it is dropped
    // after the borrow ends.
    assert!(removed.is_some(), "domain reliability task not found");
    drop(removed);
}

impl DomainReliabilityDispatcher {
    /// `DomainReliabilityDispatcher(MockableTime* time)`.
    pub fn new(time: Rc<dyn MockableTime>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                time,
                tasks: BTreeMap::new(),
                eligible_tasks: BTreeSet::new(),
                next_id: 0,
            })),
        }
    }

    /// Schedules `closure` to run between `min_delay` and `max_delay` from now.
    /// It runs at most `max_delay` from now. Once `min_delay` has passed, any
    /// call to `run_eligible_tasks` runs it earlier.
    pub fn schedule_task(
        &self,
        closure: Box<dyn FnOnce()>,
        min_delay: TimeDelta,
        max_delay: TimeDelta,
    ) {
        debug_assert!(min_delay <= max_delay);
        let id = {
            let mut state = self.inner.borrow_mut();
            let id = state.next_id;
            state.next_id += 1;
            let timer = state.time.create_timer();
            state.tasks.insert(
                id,
                Task {
                    closure: Some(closure),
                    timer,
                    min_delay,
                    max_delay,
                    eligible: false,
                },
            );
            id
        };
        if max_delay.in_micros() < 0 {
            run_and_delete_task(&self.inner, id);
        } else if min_delay.in_micros() < 0 {
            make_task_eligible(&self.inner, id);
        } else {
            make_task_waiting(&self.inner, id);
        }
    }

    /// Runs all existing tasks whose minimum delay has passed. Tasks added by
    /// those tasks are not run, even if their minimum delay has passed.
    pub fn run_eligible_tasks(&self) {
        let tasks = std::mem::take(&mut self.inner.borrow_mut().eligible_tasks);
        for id in tasks {
            run_and_delete_task(&self.inner, id);
        }
    }

    /// Runs all waiting or eligible tasks, whether or not their minimum delay
    /// has passed. A task that an earlier task in the same call has already
    /// run is skipped.
    pub fn run_all_tasks_for_testing(&self) {
        let ids: Vec<u64> = self.inner.borrow().tasks.keys().copied().collect();
        for id in ids {
            run_and_delete_task(&self.inner, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_base::time::{Time, TimeTicks};

    type MockEntry = (u64, TimeTicks, Box<dyn FnOnce()>);

    /// Mock time, as `MockTime` in test_util.h: timers fire when `advance`
    /// moves the clock past their deadline.
    #[derive(Default)]
    struct MockState {
        now: TimeTicks,
        timers: Vec<MockEntry>,
        next_timer_id: u64,
    }

    #[derive(Clone, Default)]
    struct MockTime(Rc<RefCell<MockState>>);

    impl MockTime {
        fn advance(&self, delta: TimeDelta) {
            let target = self.0.borrow().now + delta;
            loop {
                // Run each timer outside the borrow: a task may start timers.
                let task = {
                    let mut state = self.0.borrow_mut();
                    let next = state
                        .timers
                        .iter()
                        .enumerate()
                        .filter(|(_, timer)| timer.1 <= target)
                        .min_by_key(|(_, timer)| timer.1)
                        .map(|(index, _)| index);
                    match next {
                        Some(index) => {
                            let (_, due, task) = state.timers.remove(index);
                            state.now = due;
                            task
                        }
                        None => {
                            state.now = target;
                            break;
                        }
                    }
                };
                task();
            }
        }
    }

    impl MockableTime for MockTime {
        fn now(&self) -> Time {
            Time::from_origin(self.0.borrow().now.since_origin())
        }

        fn now_ticks(&self) -> TimeTicks {
            self.0.borrow().now
        }

        fn create_timer(&self) -> Box<dyn Timer> {
            let id = {
                let mut state = self.0.borrow_mut();
                state.next_timer_id += 1;
                state.next_timer_id
            };
            Box::new(MockTimer {
                id,
                time: self.clone(),
            })
        }
    }

    struct MockTimer {
        id: u64,
        time: MockTime,
    }

    impl MockTimer {
        fn remove(&self) {
            self.time
                .0
                .borrow_mut()
                .timers
                .retain(|timer| timer.0 != self.id);
        }
    }

    impl Timer for MockTimer {
        fn start(&mut self, delay: TimeDelta, user_task: Box<dyn FnOnce()>) {
            self.remove();
            let mut state = self.time.0.borrow_mut();
            let due = state.now + delay;
            state.timers.push((self.id, due, user_task));
        }

        fn stop(&mut self) {
            self.remove();
        }

        fn is_running(&self) -> bool {
            self.time
                .0
                .borrow()
                .timers
                .iter()
                .any(|timer| timer.0 == self.id)
        }
    }

    impl Drop for MockTimer {
        fn drop(&mut self) {
            self.remove();
        }
    }

    /// `TestCallback` from test_util.h.
    fn callback(called: &Rc<Cell<bool>>) -> Box<dyn FnOnce()> {
        let called = called.clone();
        Box::new(move || called.set(true))
    }

    fn dispatcher(time: &MockTime) -> DomainReliabilityDispatcher {
        DomainReliabilityDispatcher::new(Rc::new(time.clone()))
    }

    #[test]
    fn create() {
        let time = MockTime::default();
        let _dispatcher = dispatcher(&time);
    }

    #[test]
    fn task_doesnt_run_early() {
        let time = MockTime::default();
        let dispatcher = dispatcher(&time);
        let delay = TimeDelta::from_secs(1);
        let called = Rc::new(Cell::new(false));
        dispatcher.schedule_task(callback(&called), delay.mul(2), delay.mul(3));
        time.advance(delay);
        dispatcher.run_eligible_tasks();
        assert!(!called.get());
    }

    #[test]
    fn task_runs_when_eligible() {
        let time = MockTime::default();
        let dispatcher = dispatcher(&time);
        let delay = TimeDelta::from_secs(1);
        let called = Rc::new(Cell::new(false));
        dispatcher.schedule_task(callback(&called), delay.mul(2), delay.mul(3));
        time.advance(delay.mul(2));
        assert!(!called.get());
        dispatcher.run_eligible_tasks();
        assert!(called.get());
        time.advance(delay);
    }

    #[test]
    fn task_runs_at_deadline() {
        let time = MockTime::default();
        let dispatcher = dispatcher(&time);
        let delay = TimeDelta::from_secs(1);
        let called = Rc::new(Cell::new(false));
        dispatcher.schedule_task(callback(&called), delay.mul(2), delay.mul(3));
        time.advance(delay.mul(2));
        assert!(!called.get());
        time.advance(delay);
        assert!(called.get());
    }

    #[test]
    fn negative_max_delay_runs_at_once() {
        let time = MockTime::default();
        let dispatcher = dispatcher(&time);
        let called = Rc::new(Cell::new(false));
        dispatcher.schedule_task(
            callback(&called),
            -TimeDelta::from_secs(1),
            -TimeDelta::from_secs(1),
        );
        assert!(called.get());
        assert!(dispatcher.inner.borrow().tasks.is_empty());
    }
}
