// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/backoff_timer.{h,cc}`: a timer that calls a task at
//! intervals that grow exponentially up to a maximum.
//!
//! The first call is made at once. Then each delay doubles, up to the maximum.
//!
//! The C++ timer is a member of the object and runs on the current sequence. The
//! port takes the task queue in [`BackoffTimer::new`], and the timer's task
//! holds a `Weak` pointer to the state, so dropping the timer stops it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta};
use net_base_s3::backoff_entry::{BackoffEntry, Policy};

/// The state of a timer. The timer's task refers to it through a `Weak`.
struct State {
    queue: TaskQueue,
    /// `timer_`: the pending call, if any.
    timer: Option<TaskId>,
    /// `user_task_`: the task that is called at each interval.
    user_task: Option<Rc<dyn Fn()>>,
    /// `backoff_policy_`.
    backoff_policy: Policy,
    /// The number of failed calls since the start, which is `backoff_entry_`.
    /// `None` when the timer is stopped.
    failure_count: Option<i32>,
}

impl State {
    /// `GetTimeUntilRelease()` of the back-off entry, for the current failure
    /// count.
    ///
    /// The entry borrows the policy, so it is made here for each call. Its
    /// failures are counted again, with the same result as the C++ entry that
    /// keeps them.
    fn time_until_release(&self) -> TimeDelta {
        let Some(failures) = self.failure_count else {
            return TimeDelta::ZERO;
        };
        let clock: Rc<dyn Clock> = Rc::new(self.queue.clone());
        let mut entry = BackoffEntry::with_shared_clock(&self.backoff_policy, clock);
        for _ in 0..failures {
            entry.inform_of_request(false);
        }
        entry.get_time_until_release()
    }
}

/// `BackoffTimer`: calls a task at intervals that double after each call, up
/// to a maximum delay.
pub struct BackoffTimer {
    state: Rc<RefCell<State>>,
}

impl BackoffTimer {
    /// `BackoffTimer()`. `queue` is the queue that the timer posts its calls to.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                queue,
                timer: None,
                user_task: None,
                backoff_policy: Policy {
                    num_errors_to_ignore: 0,
                    initial_delay_ms: 0,
                    multiply_factor: 2.0,
                    jitter_factor: 0.0,
                    maximum_backoff_ms: 0,
                    entry_lifetime_ms: -1,
                    always_use_initial_delay: false,
                },
                failure_count: None,
            })),
        }
    }

    /// `Start(posted_from, delay, max_delay, user_task)`. Calls `user_task` at
    /// intervals that start at `delay` and grow up to `max_delay`. The first
    /// call is made at once, before the first delay.
    ///
    /// The C++ `base::Location` only labels the task for tracing, so it is not
    /// taken.
    pub fn start(&mut self, delay: TimeDelta, max_delay: TimeDelta, user_task: Rc<dyn Fn()>) {
        {
            let mut state = self.state.borrow_mut();
            state.backoff_policy = Policy {
                num_errors_to_ignore: 0,
                initial_delay_ms: delay.in_millis(),
                multiply_factor: 2.0,
                jitter_factor: 0.0,
                maximum_backoff_ms: max_delay.in_millis(),
                entry_lifetime_ms: -1,
                always_use_initial_delay: false,
            };
            state.failure_count = Some(0);
            state.user_task = Some(user_task);
        }
        start_timer(&self.state);
    }

    /// `Stop()`: prevents the user task from being called again.
    pub fn stop(&mut self) {
        let (timer, queue, user_task) = {
            let mut state = self.state.borrow_mut();
            let timer = state.timer.take();
            state.failure_count = None;
            (timer, state.queue.clone(), state.user_task.take())
        };
        if let Some(timer) = timer {
            queue.cancel(timer);
        }
        // The task is dropped after the borrow ends, since dropping it can run
        // code.
        drop(user_task);
    }

    /// `IsRunning()`: true if the user task may be called in the future.
    pub fn is_running(&self) -> bool {
        self.state.borrow().failure_count.is_some()
    }
}

impl Drop for BackoffTimer {
    /// The C++ destructor stops the timer through its `OneShotTimer` member.
    fn drop(&mut self) {
        self.stop();
    }
}

/// `StartTimer()`: schedules the next call after the current delay. A pending
/// call is cancelled first, as `OneShotTimer::Start` does.
fn start_timer(state: &Rc<RefCell<State>>) {
    let (queue, delay, previous) = {
        let mut current = state.borrow_mut();
        let delay = current.time_until_release();
        (current.queue.clone(), delay, current.timer.take())
    };
    if let Some(previous) = previous {
        queue.cancel(previous);
    }
    let weak: Weak<RefCell<State>> = Rc::downgrade(state);
    let id = queue.post_delayed(delay, move || {
        if let Some(state) = weak.upgrade() {
            on_timer_fired(&state);
        }
    });
    state.borrow_mut().timer = Some(id);
}

/// `OnTimerFired()`: counts the call, schedules the next one and then calls
/// the user task.
fn on_timer_fired(state: &Rc<RefCell<State>>) {
    let user_task = {
        let mut current = state.borrow_mut();
        debug_assert!(current.failure_count.is_some());
        debug_assert!(current.user_task.is_some());
        // The timer has fired, so it has no pending call any more.
        current.timer = None;
        // `InformOfRequest(false)`: a call is counted as a failure.
        if let Some(count) = current.failure_count.as_mut() {
            *count = count.saturating_add(1);
        }
        current.user_task.clone()
    };
    start_timer(state);
    // Running the user task may drop the timer, so the state is not used after
    // this call.
    if let Some(user_task) = user_task {
        user_task();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The test checks the delays by advancing the queue to them: the next
    /// call is not made before its delay has passed, and is made at it.
    fn assert_next_delay_and_fast_forward_by(
        queue: &TaskQueue,
        counter: &Cell<i32>,
        delay: TimeDelta,
    ) {
        let before = counter.get();
        if delay > TimeDelta::ZERO {
            queue.fast_forward_by(delay - TimeDelta::from_micros(1));
            assert_eq!(counter.get(), before);
        }
        queue.fast_forward_by(if delay > TimeDelta::ZERO {
            TimeDelta::from_micros(1)
        } else {
            delay
        });
        assert_eq!(counter.get(), before + 1);
    }

    #[test]
    fn basic() {
        let queue = TaskQueue::default();
        let mut backoff_timer = BackoffTimer::new(queue.clone());
        assert!(!backoff_timer.is_running());

        let initial_delay = TimeDelta::from_millis(10);
        let max_delay = TimeDelta::from_millis(50);
        let counter = Rc::new(Cell::new(0));
        let counter_for_task = counter.clone();
        backoff_timer.start(
            initial_delay,
            max_delay,
            Rc::new(move || counter_for_task.set(counter_for_task.get() + 1)),
        );
        assert!(backoff_timer.is_running());
        assert_eq!(counter.get(), 0);

        // The backoff timer always immediately fires without delay.
        assert_next_delay_and_fast_forward_by(&queue, &counter, TimeDelta::ZERO);
        assert!(backoff_timer.is_running());
        assert_eq!(counter.get(), 1);

        // The next delay is equal to the initial delay.
        assert_next_delay_and_fast_forward_by(&queue, &counter, initial_delay);
        assert!(backoff_timer.is_running());
        assert_eq!(counter.get(), 2);

        // The next delay is doubled.
        assert_next_delay_and_fast_forward_by(&queue, &counter, initial_delay.mul(2));
        assert!(backoff_timer.is_running());
        assert_eq!(counter.get(), 3);

        // The next delay is doubled again.
        assert_next_delay_and_fast_forward_by(&queue, &counter, initial_delay.mul(4));
        assert!(backoff_timer.is_running());
        assert_eq!(counter.get(), 4);

        // The next delay is clamped to the max delay. Otherwise, it would exceed it.
        assert!(initial_delay.mul(8) > max_delay);
        assert_next_delay_and_fast_forward_by(&queue, &counter, max_delay);
        assert!(backoff_timer.is_running());
        assert_eq!(counter.get(), 5);

        // The delay remains constant at the max delay.
        assert_next_delay_and_fast_forward_by(&queue, &counter, max_delay);
        assert!(backoff_timer.is_running());
        assert_eq!(counter.get(), 6);

        backoff_timer.stop();
        assert!(!backoff_timer.is_running());
        // Nothing is called after the stop.
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(counter.get(), 6);
    }

    #[test]
    fn dropping_the_timer_stops_it() {
        let queue = TaskQueue::default();
        let counter = Rc::new(Cell::new(0));
        let counter_for_task = counter.clone();
        {
            let mut backoff_timer = BackoffTimer::new(queue.clone());
            backoff_timer.start(
                TimeDelta::from_millis(10),
                TimeDelta::from_millis(50),
                Rc::new(move || counter_for_task.set(counter_for_task.get() + 1)),
            );
        }
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(counter.get(), 0);
    }
}
