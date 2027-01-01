// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/relaunch_notification/relaunch_required_timer.h`
//! and `.cc`.
//!
//! The C++ `base::WallClockTimer` is a timer on the task queue. Its time is
//! `TaskQueue::now()`, and the refresh is posted with a delay, which is the
//! same as starting the timer at `now + refresh_delta`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};

use crate::relaunch_required_timer_internal::{compute_deadline_delta, compute_next_refresh_delta};

/// `RelaunchRequiredTimer`.
pub struct RelaunchRequiredTimer {
    this: Weak<Self>,
    queue: TaskQueue,
    /// The time at which Chrome will be forcefully relaunched.
    deadline: Cell<Time>,
    /// The pending title refresh, if any.
    refresh_timer: RefCell<Option<TaskId>>,
    /// Callback which triggers the actual title update.
    callback: Rc<dyn Fn()>,
}

impl RelaunchRequiredTimer {
    /// `RelaunchRequiredTimer(deadline, callback)`: `deadline` is the time at
    /// which Chrome will be relaunched. `callback` is called every time the
    /// notification title has to be updated.
    pub fn new(deadline: Time, queue: TaskQueue, callback: Rc<dyn Fn()>) -> Rc<Self> {
        let timer = Rc::new_cyclic(|this| Self {
            this: this.clone(),
            queue,
            deadline: Cell::new(deadline),
            refresh_timer: RefCell::new(None),
            callback,
        });
        timer.schedule_next_title_refresh();
        timer
    }

    /// `deadline()`.
    pub fn deadline(&self) -> Time {
        self.deadline.get()
    }

    /// `SetDeadline()`: sets the deadline and refreshes the title at once.
    pub fn set_deadline(&self, deadline: Time) {
        if deadline != self.deadline.get() {
            self.deadline.set(deadline);
            // Refresh the title immediately.
            self.on_title_refresh();
        }
    }

    /// `GetRoundedDeadlineDelta()`: how much time is left until the deadline,
    /// rounded to the nearest day, hour, minute or second.
    pub fn get_rounded_deadline_delta(&self) -> TimeDelta {
        compute_deadline_delta(self.deadline.get() - self.queue.now())
    }

    /// `ScheduleNextTitleRefresh()`: refreshes at the next second, minute, hour
    /// or day boundary, depending on the deadline.
    fn schedule_next_title_refresh(&self) {
        let now = self.queue.now();
        let deadline_offset = self.deadline.get() - now;
        // Don't start the timer if the deadline is in the past or right now.
        if deadline_offset <= TimeDelta::ZERO {
            return;
        }
        let refresh_delta = compute_next_refresh_delta(deadline_offset);
        let weak = self.this.clone();
        let id = self.queue.post_delayed(refresh_delta, move || {
            if let Some(timer) = weak.upgrade() {
                timer.on_title_refresh();
            }
        });
        // The previous refresh is cancelled, as Start() replaces a running timer.
        let previous = self.refresh_timer.borrow_mut().replace(id);
        if let Some(previous) = previous {
            self.queue.cancel(previous);
        }
    }

    /// `OnTitleRefresh()`.
    fn on_title_refresh(&self) {
        // The callback may call back into this timer, so it runs without a borrow.
        let callback = Rc::clone(&self.callback);
        callback();
        self.schedule_next_title_refresh();
    }
}

impl Drop for RelaunchRequiredTimer {
    fn drop(&mut self) {
        // The timer stops when it is destroyed, as `base::WallClockTimer` does.
        if let Some(id) = self.refresh_timer.get_mut().take() {
            self.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn fires_the_callback_and_refreshes_the_title() {
        let queue = TaskQueue::default();
        let now = queue.now();
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let deadline = now + TimeDelta::from_secs(3);
        let timer = RelaunchRequiredTimer::new(
            deadline,
            queue.clone(),
            Rc::new(move || counter.set(counter.get() + 1)),
        );
        assert_eq!(count.get(), 0);
        assert_eq!(timer.get_rounded_deadline_delta(), TimeDelta::from_secs(3));
        // The first refresh is due when the deadline's title changes, one second
        // from the deadline's rounding boundary.
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(count.get(), 1);
        assert_eq!(timer.get_rounded_deadline_delta(), TimeDelta::from_secs(2));
    }

    #[test]
    fn set_deadline_refreshes_at_once_and_a_past_deadline_does_not_schedule() {
        let queue = TaskQueue::default();
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let timer = RelaunchRequiredTimer::new(
            queue.now() - TimeDelta::from_secs(5),
            queue.clone(),
            Rc::new(move || counter.set(counter.get() + 1)),
        );
        // A deadline in the past schedules nothing.
        queue.fast_forward_by(TimeDelta::from_secs(10));
        assert_eq!(count.get(), 0);
        // A new deadline refreshes the title at once.
        timer.set_deadline(queue.now() + TimeDelta::from_minutes(2));
        assert_eq!(count.get(), 1);
        assert_eq!(
            timer.get_rounded_deadline_delta(),
            TimeDelta::from_minutes(2)
        );
    }
}
