// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A one-shot timer that can be paused and resumed.
//!
//! Port of `chrome/browser/ash/performance/pausable_timer.{h,cc}`. The C++
//! `base::OneShotTimer` is a posted task on the current sequence, which is the
//! [`TaskQueue`] that the timer is created with here.

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// A timer that keeps the time it has left when it is paused.
pub struct PausableTimer {
    queue: TaskQueue,
    /// The posted task, when the timer has been started and has not fired.
    task: Option<TaskId>,
    last_started: TimeTicks,
    remaining_duration: TimeDelta,
}

impl PausableTimer {
    /// Creates a timer that posts its task to `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            task: None,
            last_started: TimeTicks::default(),
            remaining_duration: TimeDelta::default(),
        }
    }

    /// Starts the timer for the remaining duration, and runs `callback` when it
    /// ends. Does nothing when no time is left.
    ///
    /// # Panics
    ///
    /// Panics if the timer is running, where the C++ `CHECK` fails.
    pub fn start(&mut self, callback: impl FnOnce() + 'static) {
        assert!(!self.is_running(), "PausableTimer::start while running");
        if self.remaining_duration.in_micros() <= 0 {
            return;
        }
        self.task = Some(self.queue.post_delayed(self.remaining_duration, callback));
        self.last_started = self.queue.now_ticks();
    }

    /// Pauses the timer and keeps the time it has left.
    ///
    /// # Panics
    ///
    /// Panics if the timer is not running, where the C++ `CHECK` fails.
    pub fn pause(&mut self) {
        assert!(self.is_running(), "PausableTimer::pause while not running");
        if let Some(id) = self.task.take() {
            self.queue.cancel(id);
        }
        let passed = self.queue.now_ticks() - self.last_started;
        let left = self.remaining_duration - passed;
        self.remaining_duration = if left < TimeDelta::default() {
            TimeDelta::default()
        } else {
            left
        };
    }

    /// Stops the timer and forgets the time it had left.
    pub fn stop(&mut self) {
        if let Some(id) = self.task.take() {
            self.queue.cancel(id);
        }
        self.remaining_duration = TimeDelta::default();
    }

    /// True while the timer has been started and has not fired or been paused.
    pub fn is_running(&self) -> bool {
        self.task.is_some_and(|id| self.queue.is_pending(id))
    }

    /// Sets the time that the next start waits for.
    ///
    /// # Panics
    ///
    /// Panics if the timer is running, where the C++ `CHECK` fails.
    pub fn set_remaining_duration(&mut self, duration: TimeDelta) {
        assert!(
            !self.is_running(),
            "PausableTimer::set_remaining_duration while running"
        );
        self.remaining_duration = duration;
    }

    /// The time that the next start waits for.
    pub fn get_remaining_duration(&self) -> TimeDelta {
        self.remaining_duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn fires_after_the_remaining_duration() {
        let queue = TaskQueue::default();
        let fired = Rc::new(Cell::new(false));
        let mut timer = PausableTimer::new(queue.clone());
        timer.set_remaining_duration(TimeDelta::from_millis(100));
        let flag = Rc::clone(&fired);
        timer.start(move || flag.set(true));
        assert!(timer.is_running());

        queue.fast_forward_by(TimeDelta::from_millis(99));
        assert!(!fired.get());
        assert!(timer.is_running());

        queue.fast_forward_by(TimeDelta::from_millis(1));
        assert!(fired.get());
        assert!(!timer.is_running());
    }

    #[test]
    fn pause_keeps_the_time_left() {
        let queue = TaskQueue::default();
        let fired = Rc::new(Cell::new(false));
        let mut timer = PausableTimer::new(queue.clone());
        timer.set_remaining_duration(TimeDelta::from_millis(100));
        let flag = Rc::clone(&fired);
        timer.start(move || flag.set(true));

        queue.fast_forward_by(TimeDelta::from_millis(30));
        timer.pause();
        assert!(!timer.is_running());
        assert_eq!(timer.get_remaining_duration(), TimeDelta::from_millis(70));

        queue.fast_forward_by(TimeDelta::from_millis(500));
        assert!(!fired.get());

        let flag = Rc::clone(&fired);
        timer.start(move || flag.set(true));
        queue.fast_forward_by(TimeDelta::from_millis(69));
        assert!(!fired.get());
        queue.fast_forward_by(TimeDelta::from_millis(1));
        assert!(fired.get());
    }

    #[test]
    fn start_without_time_left_does_nothing() {
        let queue = TaskQueue::default();
        let mut timer = PausableTimer::new(queue.clone());
        timer.start(|| {});
        assert!(!timer.is_running());
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn stop_forgets_the_time_left() {
        let queue = TaskQueue::default();
        let mut timer = PausableTimer::new(queue.clone());
        timer.set_remaining_duration(TimeDelta::from_secs(5));
        timer.start(|| {});
        timer.stop();
        assert!(!timer.is_running());
        assert_eq!(timer.get_remaining_duration(), TimeDelta::default());
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    #[should_panic]
    fn pause_while_stopped_panics() {
        let mut timer = PausableTimer::new(TaskQueue::default());
        timer.pause();
    }
}
