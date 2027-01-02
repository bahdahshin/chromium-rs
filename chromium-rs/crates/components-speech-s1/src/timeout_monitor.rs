// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/input/timeout_monitor.{h,cc}`.
//!
//! [`TimeoutMonitor`] runs a handler when a deadline passes without a call to
//! [`TimeoutMonitor::stop`]. The C++ `base::OneShotTimer` is a task of the
//! [`TaskQueue`], which is kept and cancelled to stop it. The task holds a
//! `Weak` reference to the state, so that dropping the monitor ends it.
//!
//! The C++ TRACE_EVENT calls are not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `TimeoutMonitor::TimeoutHandler`: the function that runs on a timeout.
pub type TimeoutHandler = Rc<dyn Fn()>;

/// The state that the timer task also refers to.
struct Shared {
    timeout_handler: TimeoutHandler,
    task_queue: TaskQueue,
    /// The time in the future at which the input is considered timed out.
    /// The null time means that [`TimeoutMonitor::stop`] was called.
    time_when_considered_timed_out: TimeTicks,
    /// The task of the `OneShotTimer`, if the timer is running.
    timer: Option<TaskId>,
    /// `GetCurrentDelay()` of the timer: the delay it was started with.
    timer_delay: TimeDelta,
}

/// `TimeoutMonitor`: reports a timeout when a delay passes without a stop.
///
/// The handler runs on the thread of the [`TaskQueue`] that was passed to
/// [`TimeoutMonitor::new`].
pub struct TimeoutMonitor {
    shared: Rc<RefCell<Shared>>,
}

impl TimeoutMonitor {
    /// Creates a monitor that runs `timeout_handler` on `task_queue`.
    pub fn new(timeout_handler: TimeoutHandler, task_queue: TaskQueue) -> Self {
        Self {
            shared: Rc::new(RefCell::new(Shared {
                timeout_handler,
                task_queue,
                time_when_considered_timed_out: TimeTicks::default(),
                timer: None,
                timer_delay: TimeDelta::ZERO,
            })),
        }
    }

    /// Schedules the timeout to fire `delay` from now. If a timeout is already
    /// scheduled, it is rescheduled only if `delay` is sooner.
    pub fn start(&mut self, delay: TimeDelta) {
        start_impl(&self.shared, delay);
    }

    /// Schedules the timeout to fire `delay` from now. Unlike
    /// [`Self::start`], a timeout that is already scheduled is replaced.
    pub fn restart(&mut self, delay: TimeDelta) {
        if !self.is_running() {
            self.start(delay);
            return;
        }
        // A null time makes start_impl schedule the timeout again.
        self.shared.borrow_mut().time_when_considered_timed_out = TimeTicks::default();
        start_impl(&self.shared, delay);
    }

    /// Stops the timeout. The timer task is left in place, since the common
    /// use is to start it again shortly.
    pub fn stop(&mut self) {
        if !self.is_running() {
            return;
        }
        self.shared.borrow_mut().time_when_considered_timed_out = TimeTicks::default();
    }

    /// True if the timer is running and the timeout has not been stopped.
    pub fn is_running(&self) -> bool {
        let shared = self.shared.borrow();
        shared.timer.is_some() && !shared.time_when_considered_timed_out.is_null()
    }

    /// The time left until the timeout. It can be negative if the timeout is
    /// overdue. Must only be called while the timeout is scheduled.
    pub fn get_current_delay(&self) -> TimeDelta {
        let shared = self.shared.borrow();
        let now = shared.task_queue.now_ticks();
        let when = shared.time_when_considered_timed_out;
        debug_assert!(!when.is_null());
        when - now
    }
}

impl Drop for TimeoutMonitor {
    fn drop(&mut self) {
        self.stop();
        // The C++ timer is destroyed with the monitor, which cancels it.
        let (task_queue, timer) = {
            let mut shared = self.shared.borrow_mut();
            (shared.task_queue.clone(), shared.timer.take())
        };
        if let Some(id) = timer {
            task_queue.cancel(id);
        }
    }
}

/// `StartImpl`: sets the time of the timeout if it is null or later than the
/// request, and starts the timer if it is not running or runs later.
fn start_impl(shared: &Rc<RefCell<Shared>>, delay: TimeDelta) {
    let (task_queue, now) = {
        let shared = shared.borrow();
        (shared.task_queue.clone(), shared.task_queue.now_ticks())
    };
    let requested_end_time = now + delay;
    {
        let mut shared = shared.borrow_mut();
        let current = shared.time_when_considered_timed_out;
        if current.is_null() || current > requested_end_time {
            shared.time_when_considered_timed_out = requested_end_time;
        }
        // If the timer already runs at the same or a shorter delay, it can
        // stay. If the time was null, it may fire early, and check_timed_out
        // then starts it again with the time that is left.
        if shared.timer.is_some() && shared.timer_delay <= delay {
            return;
        }
        // The timer must fire sooner, or is not running yet.
        shared.time_when_considered_timed_out = requested_end_time;
    }
    // Stop the old timer and start a new one. Cancelling is done without
    // holding the borrow, since it can drop tasks.
    let old_timer = shared.borrow_mut().timer.take();
    if let Some(id) = old_timer {
        task_queue.cancel(id);
    }
    let weak = Rc::downgrade(shared);
    let id = task_queue.post_delayed(delay, move || on_timer_fired(&weak));
    let mut shared = shared.borrow_mut();
    shared.timer = Some(id);
    shared.timer_delay = delay;
}

/// The timer task. The timer is no longer running when the check runs.
fn on_timer_fired(weak: &Weak<RefCell<Shared>>) {
    let Some(shared) = weak.upgrade() else {
        return;
    };
    shared.borrow_mut().timer = None;
    check_timed_out(&shared);
}

/// `CheckTimedOut`: runs the handler if the time has come, and otherwise waits
/// for the rest of the time.
fn check_timed_out(shared: &Rc<RefCell<Shared>>) {
    let (time_when, now) = {
        let shared = shared.borrow();
        (
            shared.time_when_considered_timed_out,
            shared.task_queue.now_ticks(),
        )
    };
    // The timeout was stopped.
    if time_when.is_null() {
        return;
    }
    // Not long enough yet: wait for the rest.
    if now < time_when {
        start_impl(shared, time_when - now);
        return;
    }
    let handler = {
        let mut shared = shared.borrow_mut();
        shared.time_when_considered_timed_out = TimeTicks::default();
        shared.timeout_handler.clone()
    };
    handler();
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn counting_monitor(queue: &TaskQueue) -> (TimeoutMonitor, Rc<Cell<u32>>) {
        let count = Rc::new(Cell::new(0));
        let handler_count = Rc::clone(&count);
        let handler: TimeoutHandler = Rc::new(move || handler_count.set(handler_count.get() + 1));
        (TimeoutMonitor::new(handler, queue.clone()), count)
    }

    #[test]
    fn fires_after_the_delay() {
        let queue = TaskQueue::default();
        let (mut monitor, count) = counting_monitor(&queue);
        monitor.start(TimeDelta::from_millis(100));
        assert!(monitor.is_running());
        queue.fast_forward_by(TimeDelta::from_millis(99));
        assert_eq!(count.get(), 0);
        assert!(monitor.is_running());
        queue.fast_forward_by(TimeDelta::from_millis(1));
        assert_eq!(count.get(), 1);
        assert!(!monitor.is_running());
    }

    #[test]
    fn current_delay_counts_down() {
        let queue = TaskQueue::default();
        let (mut monitor, _count) = counting_monitor(&queue);
        monitor.start(TimeDelta::from_millis(100));
        queue.fast_forward_by(TimeDelta::from_millis(30));
        assert_eq!(monitor.get_current_delay(), TimeDelta::from_millis(70));
    }

    #[test]
    fn a_later_start_does_not_postpone_the_timeout() {
        let queue = TaskQueue::default();
        let (mut monitor, count) = counting_monitor(&queue);
        monitor.start(TimeDelta::from_millis(100));
        monitor.start(TimeDelta::from_millis(200));
        queue.fast_forward_by(TimeDelta::from_millis(100));
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn an_earlier_start_moves_the_timeout_forward() {
        let queue = TaskQueue::default();
        let (mut monitor, count) = counting_monitor(&queue);
        monitor.start(TimeDelta::from_millis(200));
        monitor.start(TimeDelta::from_millis(50));
        queue.fast_forward_by(TimeDelta::from_millis(50));
        assert_eq!(count.get(), 1);
        // The cancelled timer of 200 ms does not fire again.
        queue.fast_forward_by(TimeDelta::from_millis(200));
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn stop_prevents_the_handler() {
        let queue = TaskQueue::default();
        let (mut monitor, count) = counting_monitor(&queue);
        monitor.start(TimeDelta::from_millis(100));
        monitor.stop();
        assert!(!monitor.is_running());
        queue.fast_forward_by(TimeDelta::from_millis(200));
        assert_eq!(count.get(), 0);
    }

    #[test]
    fn restart_replaces_the_timeout() {
        let queue = TaskQueue::default();
        let (mut monitor, count) = counting_monitor(&queue);
        monitor.start(TimeDelta::from_millis(100));
        queue.fast_forward_by(TimeDelta::from_millis(50));
        // The new timeout is at 150 ms. The timer of 100 ms fires first, finds
        // that the time has not come, and waits for the rest.
        monitor.restart(TimeDelta::from_millis(100));
        queue.fast_forward_by(TimeDelta::from_millis(99));
        assert_eq!(count.get(), 0);
        queue.fast_forward_by(TimeDelta::from_millis(1));
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn restart_when_stopped_starts_the_timeout() {
        let queue = TaskQueue::default();
        let (mut monitor, count) = counting_monitor(&queue);
        monitor.restart(TimeDelta::from_millis(10));
        assert!(monitor.is_running());
        queue.fast_forward_by(TimeDelta::from_millis(10));
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn dropping_the_monitor_cancels_the_timer() {
        let queue = TaskQueue::default();
        let (mut monitor, count) = counting_monitor(&queue);
        monitor.start(TimeDelta::from_millis(10));
        drop(monitor);
        queue.fast_forward_by(TimeDelta::from_millis(20));
        assert_eq!(count.get(), 0);
    }
}
