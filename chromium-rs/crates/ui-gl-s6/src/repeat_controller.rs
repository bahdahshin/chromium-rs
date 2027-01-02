// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/views/repeat_controller.h` and `ui/views/repeat_controller.cc`.
//!
//! A [`RepeatController`] calls its callback once after a longer initial wait,
//! and then every [`REPEATING_WAIT`] until it is stopped. This is the
//! auto-repeat of a button that is held down.
//!
//! The C++ `base::OneShotTimer` is a task of the [`TaskQueue`] that is kept
//! while it is pending, as [`chromium_base::task`] describes. The tick clock of
//! the C++ constructor is the clock of that queue. The C++ default of a null
//! tick clock has no counterpart: the queue is always given.
//!
//! The timer task holds a weak pointer to the controller's state, so that a
//! pending task does not keep the controller alive.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// Initial time required before the first callback occurs (`kInitialWait`).
const INITIAL_WAIT: TimeDelta = TimeDelta::from_millis(250);

/// Period of callbacks after the first callback (`kRepeatingWait`).
const REPEATING_WAIT: TimeDelta = TimeDelta::from_millis(50);

/// The state of a controller, shared with its pending timer task.
struct Inner {
    queue: TaskQueue,
    // The pending timer, if one was started and has not fired or stopped.
    timer: Option<TaskId>,
    // `callback_`. It is taken out while it runs, so that the callback can call
    // `start` and `stop`.
    callback: Option<Box<dyn FnMut()>>,
}

/// An object that handles auto-repeating UI actions (`RepeatController`).
///
/// There is a longer initial delay after which point repeats become constant.
/// The callback is notified when each repeat occurs so that it can perform the
/// associated action.
pub struct RepeatController {
    inner: Rc<RefCell<Inner>>,
}

impl RepeatController {
    /// `RepeatController(RepeatingClosure, const TickClock*)`, where the tick
    /// clock is the clock of `queue`.
    pub fn new(callback: impl FnMut() + 'static, queue: TaskQueue) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                queue,
                timer: None,
                callback: Some(Box::new(callback)),
            })),
        }
    }

    /// Starts repeating. The first callback comes after [`INITIAL_WAIT`].
    pub fn start(&self) {
        // The first timer is slightly longer than subsequent repeats.
        start_timer(&self.inner, INITIAL_WAIT);
    }

    /// Stops repeating.
    pub fn stop(&self) {
        stop_timer(&self.inner);
    }

    /// `GetInitialWaitForTesting()`.
    pub const fn get_initial_wait_for_testing() -> TimeDelta {
        INITIAL_WAIT
    }

    /// `GetRepeatingWaitForTesting()`.
    pub const fn get_repeating_wait_for_testing() -> TimeDelta {
        REPEATING_WAIT
    }

    /// `timer_for_testing()`: whether the timer is running. The C++ accessor
    /// returns the timer itself; its only state that is kept here is this.
    pub fn timer_is_running_for_testing(&self) -> bool {
        let inner = self.inner.borrow();
        inner
            .timer
            .is_some_and(|timer| inner.queue.is_pending(timer))
    }
}

impl Drop for RepeatController {
    /// The C++ timer is destroyed with the controller, which stops it.
    fn drop(&mut self) {
        stop_timer(&self.inner);
    }
}

/// `base::OneShotTimer::Start` with `RepeatController::Run` as the function:
/// a running timer is stopped first.
fn start_timer(inner: &Rc<RefCell<Inner>>, delay: TimeDelta) {
    let weak = Rc::downgrade(inner);
    let mut state = inner.borrow_mut();
    if let Some(previous) = state.timer.take() {
        state.queue.cancel(previous);
    }
    let timer = state.queue.post_delayed(delay, move || {
        if let Some(inner) = weak.upgrade() {
            run(&inner);
        }
    });
    state.timer = Some(timer);
}

/// `base::OneShotTimer::Stop`.
fn stop_timer(inner: &Rc<RefCell<Inner>>) {
    let mut state = inner.borrow_mut();
    if let Some(timer) = state.timer.take() {
        state.queue.cancel(timer);
    }
}

/// `RepeatController::Run()`: called when the timer expires.
fn run(inner: &Rc<RefCell<Inner>>) {
    start_timer(inner, REPEATING_WAIT);
    // The callback runs without a borrow of the state, since it may call
    // `start` or `stop`.
    let callback = inner.borrow_mut().callback.take();
    if let Some(mut callback) = callback {
        callback();
        inner.borrow_mut().callback = Some(callback);
    }
}

#[cfg(test)]
mod tests;
