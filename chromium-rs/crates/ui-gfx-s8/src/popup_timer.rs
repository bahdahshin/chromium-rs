// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/message_center/popup_timer.h` and `.cc`: a timer that closes a popup
//! notification after its timeout. It can pause, and continue where it left off.
//!
//! The timer and the wall clock are those of a [`TaskQueue`].

use std::rc::Weak;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};

/// `message_center::PopupTimer::Delegate`.
pub trait PopupTimerDelegate {
    /// Called when the time of the notification with `id` is up.
    fn timer_finished(&self, id: &str);
}

/// `message_center::PopupTimer`.
pub struct PopupTimer {
    /// The notification id that this timer applies to.
    id: String,
    /// Total time that should pass while active before `timer_finished`.
    timeout: TimeDelta,
    /// If paused, the amount of time that passed before the pause.
    passed: TimeDelta,
    /// The time when the timer was last started.
    start_time: Time,
    /// The callback recipient. A timer never calls a delegate that is gone.
    timer_delegate: Weak<dyn PopupTimerDelegate>,
    queue: TaskQueue,
    /// The pending timer task, if the timer was started.
    timer: Option<TaskId>,
}

impl PopupTimer {
    /// Makes a timer for the notification `id`, which calls `delegate` after
    /// `timeout` of running time.
    ///
    /// # Panics
    ///
    /// Panics if `delegate` is already gone, where the C++ code CHECKs that the
    /// weak pointer is set.
    pub fn new(
        id: &str,
        timeout: TimeDelta,
        delegate: Weak<dyn PopupTimerDelegate>,
        queue: TaskQueue,
    ) -> Self {
        assert!(
            delegate.strong_count() > 0,
            "the delegate of a PopupTimer is gone"
        );
        Self {
            id: id.to_string(),
            timeout,
            passed: TimeDelta::ZERO,
            start_time: Time::default(),
            timer_delegate: delegate,
            queue,
            timer: None,
        }
    }

    /// Starts the timer. Unless it is paused, the delegate is called after the
    /// timeout. Does nothing while the timer runs.
    pub fn start(&mut self) {
        if self.is_running() {
            return;
        }

        let timeout_to_close = if self.timeout <= self.passed {
            TimeDelta::ZERO
        } else {
            self.timeout - self.passed
        };
        self.start_time = self.queue.now();
        let id = self.id.clone();
        let delegate = self.timer_delegate.clone();
        let task = self.queue.post_delayed(timeout_to_close, move || {
            if let Some(delegate) = delegate.upgrade() {
                delegate.timer_finished(&id);
            }
        });
        self.timer = Some(task);
    }

    /// Stops the timer, and keeps the time that passed. The next `start`
    /// continues from there. Does nothing if the timer does not run.
    pub fn pause(&mut self) {
        if !self.is_running() {
            return;
        }
        if let Some(task) = self.timer.take() {
            self.queue.cancel(task);
        }
        self.passed += self.queue.now() - self.start_time;
    }

    /// Whether the timer is running.
    pub fn is_running(&self) -> bool {
        self.timer.is_some_and(|task| self.queue.is_pending(task))
    }
}

impl Drop for PopupTimer {
    fn drop(&mut self) {
        // The destructor stops a running timer.
        if let Some(task) = self.timer.take() {
            self.queue.cancel(task);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};

    /// Records the ids that it is told about.
    #[derive(Default)]
    struct Recorder {
        finished: RefCell<Vec<String>>,
    }

    impl PopupTimerDelegate for Recorder {
        fn timer_finished(&self, id: &str) {
            self.finished.borrow_mut().push(id.to_string());
        }
    }

    fn make_timer(recorder: &Rc<Recorder>, timeout: TimeDelta, queue: &TaskQueue) -> PopupTimer {
        let delegate = Rc::downgrade(recorder) as Weak<dyn PopupTimerDelegate>;
        PopupTimer::new("id", timeout, delegate, queue.clone())
    }

    #[test]
    fn fires_after_the_timeout() {
        let queue = TaskQueue::default();
        let recorder = Rc::new(Recorder::default());
        let mut timer = make_timer(&recorder, TimeDelta::from_millis(100), &queue);
        assert!(!timer.is_running());
        timer.start();
        assert!(timer.is_running());
        queue.fast_forward_by(TimeDelta::from_millis(99));
        assert!(recorder.finished.borrow().is_empty());
        queue.fast_forward_by(TimeDelta::from_millis(1));
        assert_eq!(vec!["id".to_string()], *recorder.finished.borrow());
        assert!(!timer.is_running());
    }

    #[test]
    fn pause_keeps_the_time_that_passed() {
        let queue = TaskQueue::default();
        let recorder = Rc::new(Recorder::default());
        let mut timer = make_timer(&recorder, TimeDelta::from_millis(100), &queue);
        timer.start();
        queue.fast_forward_by(TimeDelta::from_millis(60));
        timer.pause();
        assert!(!timer.is_running());
        queue.fast_forward_by(TimeDelta::from_millis(1000));
        assert!(recorder.finished.borrow().is_empty());
        timer.start();
        queue.fast_forward_by(TimeDelta::from_millis(39));
        assert!(recorder.finished.borrow().is_empty());
        queue.fast_forward_by(TimeDelta::from_millis(1));
        assert_eq!(1, recorder.finished.borrow().len());
    }

    #[test]
    fn a_gone_delegate_is_not_called() {
        let queue = TaskQueue::default();
        let recorder = Rc::new(Recorder::default());
        let mut timer = make_timer(&recorder, TimeDelta::from_millis(10), &queue);
        timer.start();
        drop(recorder);
        queue.fast_forward_by(TimeDelta::from_millis(10));
        assert!(!timer.is_running());
    }

    #[test]
    fn dropping_the_timer_cancels_it() {
        let queue = TaskQueue::default();
        let recorder = Rc::new(Recorder::default());
        {
            let mut timer = make_timer(&recorder, TimeDelta::from_millis(10), &queue);
            timer.start();
            assert_eq!(1, queue.pending_count());
        }
        assert_eq!(0, queue.pending_count());
        queue.fast_forward_by(TimeDelta::from_millis(10));
        assert!(recorder.finished.borrow().is_empty());
    }
}
