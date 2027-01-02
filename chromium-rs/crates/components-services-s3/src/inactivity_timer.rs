// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/storage/public/cpp/inactivity_timer.h` and
//! `.cc`.
//!
//! A timer that runs an action after a period of inactivity, without stopping
//! or restarting on each activity. The delay is split into three strikes. The
//! timer fires every third of the delay, and the action runs after the third
//! strike. `reset` restarts the count, for example on each activity.
//!
//! The C++ `base::RepeatingTimer` is a posted task of the current sequence.
//! Here the timer posts to the [`TaskQueue`] given to it, and keeps the
//! pending task so that it can be cancelled.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// Number of strikes to divide the total delay into.
const MAX_STRIKES: i32 = 3;

/// The time between two strikes: `delay / kMaxStrikes`. The division is on
/// microseconds, and truncates as the C++ `int64` division does.
fn period_for(delay: TimeDelta) -> TimeDelta {
    TimeDelta::from_micros(delay.in_micros() / i64::from(MAX_STRIKES))
}

/// `period * n` for a strike count `n`.
fn times_strikes(period: TimeDelta, n: i32) -> TimeDelta {
    TimeDelta::from_micros(period.in_micros().wrapping_mul(i64::from(n)))
}

/// The state of a timer. Posted tasks refer to it through a `Weak`.
struct State {
    queue: Rc<TaskQueue>,
    /// The action, a `RepeatingClosure`. `None` until one is set.
    action: Option<Rc<dyn Fn()>>,
    strikes: i32,
    /// The time between two strikes, the delay divided by `MAX_STRIKES`.
    period: TimeDelta,
    running: bool,
    /// The time of the next strike. Valid while running.
    desired_run_time: TimeTicks,
    /// The pending task of the next strike, if any.
    task: Option<TaskId>,
}

/// An inactivity timer. It fires after its delay has passed since the last
/// `reset`. Dropping it stops it.
pub struct InactivityTimer {
    state: Rc<RefCell<State>>,
}

impl InactivityTimer {
    /// `InactivityTimer()`: not started, with no action. `start` or `reset`
    /// begin the timer. This variant takes the queue that runs the timer.
    pub fn new(queue: Rc<TaskQueue>) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                queue,
                action: None,
                strikes: 0,
                period: TimeDelta::ZERO,
                running: false,
                desired_run_time: TimeTicks::default(),
                task: None,
            })),
        }
    }

    /// `InactivityTimer(posted_from, delay, action)`: not started, with the
    /// given delay and action. `reset` or `start` begin the timer. The action
    /// is required by the type, so the C++ `CHECK(action_)` has no counterpart.
    pub fn with_action(queue: Rc<TaskQueue>, delay: TimeDelta, action: Rc<dyn Fn()>) -> Self {
        let timer = Self::new(queue);
        {
            let mut state = timer.state.borrow_mut();
            state.period = period_for(delay);
            state.action = Some(action);
        }
        timer
    }

    /// Starts the timer to run `action` after about `delay`. A running timer
    /// is replaced with the new delay and action.
    pub fn start(&mut self, delay: TimeDelta, action: Rc<dyn Fn()>) {
        self.cancel_pending();
        let mut state = self.state.borrow_mut();
        state.action = Some(action);
        state.strikes = 0;
        state.period = period_for(delay);
        let task = Self::start_timer(&self.state, &mut state);
        state.task = Some(task);
    }

    /// Stops the timer. Does nothing if it is not running.
    pub fn stop(&mut self) {
        self.cancel_pending();
        let mut state = self.state.borrow_mut();
        state.strikes = 0;
        state.running = false;
    }

    /// Starts the timer, or restarts it with the same delay, from now. The
    /// action must be set.
    ///
    /// # Panics
    ///
    /// Panics if the action is not set (the C++ `CHECK`).
    pub fn reset(&mut self) {
        assert!(self.state.borrow().action.is_some());
        self.cancel_pending();
        let mut state = self.state.borrow_mut();
        state.strikes = 0;
        let task = Self::start_timer(&self.state, &mut state);
        state.task = Some(task);
    }

    /// Whether the timer is running.
    pub fn is_running(&self) -> bool {
        self.state.borrow().running
    }

    /// The time at which the timer is expected to fire. The timer must be
    /// running.
    ///
    /// # Panics
    ///
    /// Panics if the timer is not running (the C++ `CHECK`).
    pub fn expected_firing_time_for_testing(&self) -> TimeTicks {
        let state = self.state.borrow();
        assert!(state.running);
        state.desired_run_time + times_strikes(state.period, MAX_STRIKES - state.strikes - 1)
    }

    /// Cancels the pending task of the next strike, if there is one.
    fn cancel_pending(&mut self) {
        let (queue, task) = {
            let mut state = self.state.borrow_mut();
            (Rc::clone(&state.queue), state.task.take())
        };
        if let Some(task) = task {
            queue.cancel(task);
        }
    }

    /// Marks the timer as running, from now, and posts its first strike. The
    /// caller holds the borrow of `state`.
    fn start_timer(handle: &Rc<RefCell<State>>, state: &mut State) -> TaskId {
        state.running = true;
        state.desired_run_time = state.queue.now_ticks() + state.period;
        Self::post_strike(handle, state)
    }

    /// Posts the strike at `desired_run_time`.
    fn post_strike(handle: &Rc<RefCell<State>>, state: &mut State) -> TaskId {
        let delay = state.desired_run_time - state.queue.now_ticks();
        let weak: Weak<RefCell<State>> = Rc::downgrade(handle);
        state.queue.post_delayed(delay, move || {
            if let Some(handle) = weak.upgrade() {
                on_strike(&handle);
            }
        })
    }
}

/// Runs when a strike is due. The repeating timer schedules the next strike
/// first, then counts this one. After the last strike the timer stops and the
/// action runs.
fn on_strike(handle: &Rc<RefCell<State>>) {
    let (action, queue, task) = {
        let mut state = handle.borrow_mut();
        state.task = None;
        if !state.running {
            return;
        }
        state.desired_run_time = state.desired_run_time + state.period;
        let task = InactivityTimer::post_strike(handle, &mut state);
        state.task = Some(task);
        state.strikes += 1;
        if state.strikes != MAX_STRIKES {
            return;
        }
        state.strikes = 0;
        state.running = false;
        let task = state.task.take();
        (state.action.clone(), Rc::clone(&state.queue), task)
    };
    if let Some(task) = task {
        queue.cancel(task);
    }
    if let Some(action) = action {
        action();
    }
}

impl Drop for InactivityTimer {
    fn drop(&mut self) {
        self.cancel_pending();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn queue() -> Rc<TaskQueue> {
        Rc::new(TaskQueue::default())
    }

    fn set_flag(flag: &Rc<Cell<bool>>) -> Rc<dyn Fn()> {
        let flag = Rc::clone(flag);
        Rc::new(move || flag.set(true))
    }

    #[test]
    fn fires_and_stops_after_delay() {
        let queue = queue();
        let fired = Rc::new(Cell::new(false));
        let mut timer = InactivityTimer::new(Rc::clone(&queue));
        timer.start(TimeDelta::from_secs_f64(30.0), set_flag(&fired));
        assert!(timer.is_running());

        queue.fast_forward_by(TimeDelta::from_secs_f64(10.0));
        assert!(!fired.get());
        queue.fast_forward_by(TimeDelta::from_secs_f64(10.0));
        assert!(!fired.get());
        queue.fast_forward_by(TimeDelta::from_secs_f64(10.0));
        assert!(fired.get());
        assert!(!timer.is_running());

        fired.set(false);
        queue.fast_forward_by(TimeDelta::from_secs_f64(100.0));
        assert!(!fired.get());
    }

    #[test]
    fn reset_restarts_countdown() {
        let queue = queue();
        let fired = Rc::new(Cell::new(false));
        let mut timer = InactivityTimer::with_action(
            Rc::clone(&queue),
            TimeDelta::from_secs_f64(30.0),
            set_flag(&fired),
        );
        // Constructing the timer does not start it.
        assert!(!timer.is_running());
        queue.fast_forward_by(TimeDelta::from_secs_f64(100.0));
        assert!(!fired.get());

        timer.reset();
        assert!(timer.is_running());
        queue.fast_forward_by(TimeDelta::from_secs_f64(20.0));
        timer.reset();
        queue.fast_forward_by(TimeDelta::from_secs_f64(20.0));
        assert!(!fired.get());
        queue.fast_forward_by(TimeDelta::from_secs_f64(10.0));
        assert!(fired.get());
    }

    #[test]
    fn stop_and_restart() {
        let queue = queue();
        let fired = Rc::new(Cell::new(false));
        let mut timer = InactivityTimer::new(Rc::clone(&queue));
        timer.start(TimeDelta::from_secs_f64(30.0), set_flag(&fired));

        queue.fast_forward_by(TimeDelta::from_secs_f64(20.0));
        timer.stop();
        assert!(!timer.is_running());

        timer.start(TimeDelta::from_secs_f64(9.0), set_flag(&fired));
        queue.fast_forward_by(TimeDelta::from_secs_f64(9.0));
        assert!(fired.get());
    }

    #[test]
    fn reset_from_within_action() {
        let queue = queue();
        let count = Rc::new(Cell::new(0));
        let timer = Rc::new(RefCell::new(InactivityTimer::new(Rc::clone(&queue))));
        let action: Rc<dyn Fn()> = {
            let timer = Rc::clone(&timer);
            let count = Rc::clone(&count);
            Rc::new(move || {
                count.set(count.get() + 1);
                assert!(!timer.borrow().is_running());
                timer.borrow_mut().reset();
            })
        };
        timer
            .borrow_mut()
            .start(TimeDelta::from_secs_f64(30.0), action);

        queue.fast_forward_by(TimeDelta::from_secs_f64(30.0));
        assert_eq!(count.get(), 1);
        // The action restarted the timer, so it fires again.
        queue.fast_forward_by(TimeDelta::from_secs_f64(30.0));
        assert_eq!(count.get(), 2);
    }

    #[test]
    fn expected_firing_time() {
        let queue = queue();
        let mut timer = InactivityTimer::new(Rc::clone(&queue));
        timer.start(TimeDelta::from_secs_f64(30.0), Rc::new(|| {}));
        let start = queue.now_ticks();
        assert_eq!(
            timer.expected_firing_time_for_testing(),
            start + TimeDelta::from_secs_f64(30.0)
        );

        queue.fast_forward_by(TimeDelta::from_secs_f64(5.0));
        assert_eq!(
            timer.expected_firing_time_for_testing(),
            queue.now_ticks() + TimeDelta::from_secs_f64(25.0)
        );
        queue.fast_forward_by(TimeDelta::from_secs_f64(10.0));
        assert_eq!(
            timer.expected_firing_time_for_testing(),
            queue.now_ticks() + TimeDelta::from_secs_f64(15.0)
        );
        queue.fast_forward_by(TimeDelta::from_secs_f64(10.0));
        assert_eq!(
            timer.expected_firing_time_for_testing(),
            queue.now_ticks() + TimeDelta::from_secs_f64(5.0)
        );
        queue.fast_forward_by(TimeDelta::from_secs_f64(5.0));
        assert!(!timer.is_running());
    }

    #[test]
    fn dropping_the_timer_cancels_it() {
        let queue = queue();
        let fired = Rc::new(Cell::new(false));
        {
            let mut timer = InactivityTimer::new(Rc::clone(&queue));
            timer.start(TimeDelta::from_secs_f64(30.0), set_flag(&fired));
        }
        queue.fast_forward_by(TimeDelta::from_secs_f64(100.0));
        assert!(!fired.get());
        assert_eq!(queue.pending_count(), 0);
    }
}
