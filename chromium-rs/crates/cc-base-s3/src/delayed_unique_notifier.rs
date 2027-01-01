// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/delayed_unique_notifier.h` and `.cc`.
//!
//! The notifier posts to a [`TaskRunner`] and reads the time from a
//! `chromium_base::time::Clock`, which the C++ class gets from the virtual
//! `Now()`. The C++ `base::WeakPtr` of the posted tasks is a `Weak` to the
//! state. `Shutdown()` cannot drop the `Weak`s that are queued, so it marks the
//! state, and a queued task does nothing once it is marked.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::task_runner::TaskRunner;

struct State {
    task_runner: Rc<dyn TaskRunner>,
    clock: Rc<dyn Clock>,
    /// `base::RepeatingClosure`. It is cloned out before it runs, so that it
    /// may schedule another notification.
    closure: Rc<dyn Fn()>,
    delay: TimeDelta,
    /// The null time (`TimeTicks()`) when the schedule is cancelled.
    next_notification_time: TimeTicks,
    notification_pending: bool,
    /// Set by `Shutdown()`, where the C++ invalidates the weak pointers.
    invalidated: bool,
}

/// `cc::DelayedUniqueNotifier`: runs `closure` once, `delay` after the last
/// call to `schedule()`, however often it was called before then.
pub struct DelayedUniqueNotifier {
    state: Rc<RefCell<State>>,
}

impl DelayedUniqueNotifier {
    /// Configures the notifier to run `closure` in `delay` after `schedule()`.
    /// `delay` must not be zero.
    pub fn new(
        task_runner: Rc<dyn TaskRunner>,
        clock: Rc<dyn Clock>,
        closure: impl Fn() + 'static,
        delay: TimeDelta,
    ) -> Self {
        debug_assert_ne!(delay, TimeDelta::ZERO);
        Self {
            state: Rc::new(RefCell::new(State {
                task_runner,
                clock,
                closure: Rc::new(closure),
                delay,
                next_notification_time: TimeTicks::default(),
                notification_pending: false,
                invalidated: false,
            })),
        }
    }

    /// `Schedule()`: schedules a notification. If one is already pending, it
    /// happens in (at least) `delay` from now.
    pub fn schedule(&self) {
        let (runner, weak, delay) = {
            let mut state = self.state.borrow_mut();
            state.next_notification_time = now(&state) + state.delay;
            if state.notification_pending {
                return;
            }
            (
                state.task_runner.clone(),
                Rc::downgrade(&self.state),
                state.delay,
            )
        };
        runner.post_delayed(delay, Box::new(move || notify_if_time(&weak)));
        self.state.borrow_mut().notification_pending = true;
    }

    /// `Cancel()`: cancels any scheduled notification.
    pub fn cancel(&self) {
        self.state.borrow_mut().next_notification_time = TimeTicks::default();
    }

    /// `Shutdown()`: cancels any scheduled notification, and prevents new ones.
    pub fn shutdown(&self) {
        let mut state = self.state.borrow_mut();
        state.invalidated = true;
        // Deliberately left pending forever, so that no new task is posted.
        state.notification_pending = true;
    }

    /// `HasPendingNotification()`: whether a notification is scheduled to run.
    pub fn has_pending_notification(&self) -> bool {
        let state = self.state.borrow();
        state.notification_pending && !state.next_notification_time.is_null()
    }
}

/// `Now()`: the time of the clock of the notifier.
fn now(state: &State) -> TimeTicks {
    state.clock.now_ticks()
}

/// `NotifyIfTime()`: the posted task. It runs the closure when the time has
/// come, or posts itself again for the rest of the time.
fn notify_if_time(weak: &Weak<RefCell<State>>) {
    let Some(state_rc) = weak.upgrade() else {
        return;
    };
    let (runner, closure, remaining) = {
        let mut state = state_rc.borrow_mut();
        if state.invalidated {
            return;
        }
        // If the next notification time is null, the schedule was cancelled.
        if state.next_notification_time.is_null() {
            state.notification_pending = false;
            return;
        }
        // If the notification was rescheduled or arrived too early, post
        // another task instead of running the closure.
        let current = now(&state);
        if state.next_notification_time > current {
            let remaining = state.next_notification_time - current;
            (state.task_runner.clone(), None, remaining)
        } else {
            // The order here is important, since the closure might schedule
            // another run.
            state.notification_pending = false;
            (
                state.task_runner.clone(),
                Some(state.closure.clone()),
                TimeDelta::ZERO,
            )
        }
    };
    match closure {
        Some(closure) => closure(),
        None => {
            let weak = weak.clone();
            runner.post_delayed(remaining, Box::new(move || notify_if_time(&weak)));
        }
    }
}

#[cfg(test)]
mod tests;
