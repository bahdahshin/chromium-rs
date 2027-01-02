// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/renderer/chromeos_delayed_callback_group.h` and
//! `chromeos_delayed_callback_group.cc`.
//!
//! [`DelayedCallbackGroup`] manages a collection of callbacks that are run
//! together when [`DelayedCallbackGroup::run_all`] is called, or with
//! [`RunReason::Timeout`] once the expiration delay has passed.
//!
//! The port runs on one thread, on the [`TaskQueue`] of the caller. It does
//! not lock: the C++ lock and the sequence checker are left out.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `DelayedCallbackGroup::RunReason`: why a callback is run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunReason {
    /// The callback is being run normally, that is, `run_all` was called.
    Normal,
    /// The timeout period elapsed before `run_all` was called.
    Timeout,
}

/// `DelayedCallbackGroup::Callback`.
pub type Callback = Box<dyn FnOnce(RunReason)>;

/// `DelayedCallbackGroup::CallbackEntry`.
struct CallbackEntry {
    callback: Callback,
    /// The task queue that the callback is posted to.
    callback_task_queue: TaskQueue,
    expiration_time: TimeTicks,
}

/// `DelayedCallbackGroup`: runs its callbacks together, or at their expiration.
pub struct DelayedCallbackGroup {
    /// The posted timers hold this, and not a strong reference, so that the
    /// group is not kept alive by its own queue.
    weak_self: Weak<Self>,
    expiration_delay: TimeDelta,
    /// `expiration_task_runner_`: also gives the time of the group.
    expiration_task_queue: TaskQueue,
    callbacks: RefCell<VecDeque<CallbackEntry>>,
    /// True while an expiration task is scheduled on the expiration queue.
    expiration_timer_running: Cell<bool>,
}

impl DelayedCallbackGroup {
    /// `DelayedCallbackGroup::DelayedCallbackGroup` with `base::MakeRefCounted`.
    /// All callbacks are run when `run_all` is called, or after
    /// `expiration_delay`.
    pub fn new(expiration_delay: TimeDelta, expiration_task_queue: TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            expiration_delay,
            expiration_task_queue,
            callbacks: RefCell::new(VecDeque::new()),
            expiration_timer_running: Cell::new(false),
        })
    }

    /// `DelayedCallbackGroup::Add`. `current` is the task queue of the caller,
    /// which the callback is posted to when it runs. The callbacks run in the
    /// order they were added.
    pub fn add(&self, current: &TaskQueue, callback: Callback) {
        let expiration_time = self.expiration_task_queue.now_ticks() + self.expiration_delay;
        self.callbacks.borrow_mut().push_back(CallbackEntry {
            callback,
            callback_task_queue: current.clone(),
            expiration_time,
        });
        let weak = self.weak_self.clone();
        self.expiration_task_queue.post(move || {
            if let Some(group) = weak.upgrade() {
                group.start_expiration_timer();
            }
        });
    }

    /// `DelayedCallbackGroup::RunAll`: posts every callback with
    /// [`RunReason::Normal`], in the order they were added.
    pub fn run_all(&self) {
        let mut callbacks = self.callbacks.borrow_mut();
        while let Some(entry) = callbacks.pop_front() {
            let CallbackEntry {
                callback,
                callback_task_queue,
                ..
            } = entry;
            callback_task_queue.post(move || callback(RunReason::Normal));
        }
    }

    /// `DelayedCallbackGroup::StartExpirationTimer`.
    fn start_expiration_timer(&self) {
        if self.expiration_timer_running.get() {
            return;
        }
        let delay_until_next_expiration = {
            let callbacks = self.callbacks.borrow();
            let Some(front) = callbacks.front() else {
                return;
            };
            front.expiration_time - self.expiration_task_queue.now_ticks()
        };
        let weak = self.weak_self.clone();
        self.expiration_task_queue
            .post_delayed(delay_until_next_expiration, move || {
                if let Some(group) = weak.upgrade() {
                    group.on_expiration_timer();
                }
            });
        // `PostDelayedTask` returns false only when the task runner has shut
        // down. A `TaskQueue` does not shut down, so the timer is running.
        self.expiration_timer_running.set(true);
    }

    /// `DelayedCallbackGroup::OnExpirationTimer`.
    fn on_expiration_timer(&self) {
        self.expiration_timer_running.set(false);
        self.process_expired_callbacks(self.expiration_task_queue.now_ticks());
        self.start_expiration_timer();
    }

    /// `DelayedCallbackGroup::ProcessExpiredCallbacks`: posts the callbacks that
    /// expire at or before `expiration_time` with [`RunReason::Timeout`].
    fn process_expired_callbacks(&self, expiration_time: TimeTicks) {
        let mut callbacks = self.callbacks.borrow_mut();
        // The queue is in order of expiration, so stop at the first one that
        // has not expired.
        while callbacks
            .front()
            .is_some_and(|entry| entry.expiration_time <= expiration_time)
        {
            let Some(entry) = callbacks.pop_front() else {
                break;
            };
            let CallbackEntry {
                callback,
                callback_task_queue,
                ..
            } = entry;
            callback_task_queue.post(move || callback(RunReason::Timeout));
        }
    }
}

impl Drop for DelayedCallbackGroup {
    /// `DelayedCallbackGroup::~DelayedCallbackGroup`: expires all the remaining
    /// callbacks, with [`RunReason::Timeout`].
    fn drop(&mut self) {
        for entry in self.callbacks.get_mut().drain(..) {
            let CallbackEntry {
                callback,
                callback_task_queue,
                ..
            } = entry;
            callback_task_queue.post(move || callback(RunReason::Timeout));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A callback that stores the reason it was run with.
    fn recording_callback() -> (Callback, Rc<Cell<Option<RunReason>>>) {
        let slot = Rc::new(Cell::new(None));
        let writer = slot.clone();
        (Box::new(move |reason| writer.set(Some(reason))), slot)
    }

    #[test]
    fn run_empty() {
        let queue = TaskQueue::default();
        let group = DelayedCallbackGroup::new(TimeDelta::from_secs(1), queue.clone());
        group.run_all();
        queue.run_until_idle();
    }

    #[test]
    fn run_simple() {
        let timeout = TimeDelta::from_secs(1);
        let queue = TaskQueue::default();
        let group = DelayedCallbackGroup::new(timeout, queue.clone());
        let (callback, reason) = recording_callback();
        let time_before_add = queue.now_ticks();
        group.add(&queue, callback);
        group.run_all();
        assert_eq!(reason.get(), None);
        queue.run_until_idle();
        // The run finishes before the timeout, on the clock of the queue.
        assert!(queue.now_ticks() - time_before_add < timeout);
        assert_eq!(reason.get(), Some(RunReason::Normal));
    }

    #[test]
    fn timeout_simple() {
        let timeout = TimeDelta::from_secs(1);
        let queue = TaskQueue::default();
        let group = DelayedCallbackGroup::new(timeout, queue.clone());
        let (callback, reason) = recording_callback();
        group.add(&queue, callback);
        queue.fast_forward_by(timeout);
        assert_eq!(reason.get(), Some(RunReason::Timeout));
    }

    #[test]
    fn timeout_and_run() {
        let timeout = TimeDelta::from_secs(1);
        let queue = TaskQueue::default();
        let group = DelayedCallbackGroup::new(timeout, queue.clone());
        let (callback1, reason1) = recording_callback();
        group.add(&queue, callback1);
        queue.fast_forward_by(timeout + TimeDelta::from_millis(100));
        assert_eq!(reason1.get(), Some(RunReason::Timeout));

        let (callback2, reason2) = recording_callback();
        group.add(&queue, callback2);
        assert_eq!(reason2.get(), None);
        group.run_all();
        queue.run_until_idle();
        assert_eq!(reason2.get(), Some(RunReason::Normal));
    }

    #[test]
    fn double_expiration() {
        let timeout = TimeDelta::from_secs(1);
        let time_diff = TimeDelta::from_millis(100);
        let queue = TaskQueue::default();
        let group = DelayedCallbackGroup::new(timeout, queue.clone());
        let (callback1, reason1) = recording_callback();
        group.add(&queue, callback1);
        queue.fast_forward_by(time_diff);
        let (callback2, reason2) = recording_callback();
        group.add(&queue, callback2);
        queue.fast_forward_by(timeout - time_diff);
        assert_eq!(reason1.get(), Some(RunReason::Timeout));
        assert_eq!(reason2.get(), None);
        queue.fast_forward_by(time_diff);
        assert_eq!(reason2.get(), Some(RunReason::Timeout));
    }

    /// Dropping the group after its expiration timer was scheduled releases the
    /// queued callbacks once the queue is dropped, and does not leak the group
    /// through its own queue.
    #[test]
    fn destroyed_before_expiration_does_not_leak() {
        struct Sentinel(Rc<Cell<bool>>);
        impl Drop for Sentinel {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }
        let callback_destroyed = Rc::new(Cell::new(false));
        {
            let queue = TaskQueue::default();
            let group = DelayedCallbackGroup::new(TimeDelta::from_secs(20), queue.clone());
            let sentinel = Sentinel(callback_destroyed.clone());
            group.add(&queue, Box::new(move |_reason| drop(sentinel)));
            // Runs the start of the expiration timer without advancing time
            // past the timeout.
            queue.run_until_idle();
        }
        assert!(callback_destroyed.get());
    }
}
