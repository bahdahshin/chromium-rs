// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/callback_timeout_helpers.h`: wrappers that run a
//! timeout when a callback does not run in time, or is dropped without running.
//!
//! A C++ `OnceCallback<void(Args...)>` is a `Box<dyn FnOnce(A)>` here, where
//! `A` is the argument, or a tuple of the arguments. The sequence checks of
//! the C++ code are not ported, as the wrappers are used on one thread.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

/// The status of a callback that has a timeout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallbackTimeoutStatus {
    /// The callback is created.
    Create = 0,
    /// The callback timed out.
    Timeout = 1,
    /// The callback was destroyed before the timeout.
    DestructedBeforeTimeout = 2,
}

/// The largest value of [`CallbackTimeoutStatus`].
pub const CALLBACK_TIMEOUT_STATUS_MAX_VALUE: CallbackTimeoutStatus =
    CallbackTimeoutStatus::DestructedBeforeTimeout;

/// `TimeoutCallback`: called with whether the callback was destroyed before it
/// ran, which is `true` when the wrapper is dropped.
pub type TimeoutCallback = Box<dyn FnOnce(bool)>;

/// The callback that has not run yet, or `None` after it has run.
type CallbackSlot<A> = RefCell<Option<Box<dyn FnOnce(A)>>>;

/// The state that the timer and the owner share.
struct Shared<A> {
    callback: CallbackSlot<A>,
    timeout_callback: RefCell<Option<TimeoutCallback>>,
}

impl<A> Shared<A> {
    /// `Run`: runs the callback with `args`, and stops the timeout. The
    /// callback runs at most once, so a run after a timeout does nothing.
    fn run(&self, args: A) {
        // Take the timeout out first, and drop it outside the borrow.
        let timeout_callback = self.timeout_callback.borrow_mut().take();
        drop(timeout_callback);
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(args);
        }
    }
}

/// `CallbackWithTimeoutHelper`: holds the callback, and runs the timeout
/// callback when the timeout passes, or when the helper is dropped while the
/// callback is still pending.
pub struct CallbackWithTimeoutHelper<A: 'static> {
    shared: Rc<Shared<A>>,
}

impl<A: 'static> CallbackWithTimeoutHelper<A> {
    /// Creates a helper that runs `timeout_callback` after `timeout_delay` on
    /// `task_queue`, unless the callback has run.
    pub fn new(
        callback: Box<dyn FnOnce(A)>,
        timeout_callback: TimeoutCallback,
        timeout_delay: TimeDelta,
        task_queue: &TaskQueue,
    ) -> Self {
        let shared = Rc::new(Shared {
            callback: RefCell::new(Some(callback)),
            timeout_callback: RefCell::new(Some(timeout_callback)),
        });
        schedule_timeout_callback(&shared, timeout_delay, task_queue);
        Self { shared }
    }

    /// The constructor with bound arguments: on timeout, or when the helper is
    /// dropped before the callback runs, the callback runs with `bound_args`.
    /// Those arguments replace the timeout callback, as in the C++ code, which
    /// binds `RunWithReason` to the arguments.
    pub fn with_bound_args(
        callback: Box<dyn FnOnce(A)>,
        timeout_delay: TimeDelta,
        bound_args: A,
        task_queue: &TaskQueue,
    ) -> Self {
        let shared = Rc::new(Shared {
            callback: RefCell::new(Some(callback)),
            timeout_callback: RefCell::new(None),
        });
        // The timeout callback holds the shared state weakly, so it does not
        // keep the helper alive.
        let weak = Rc::downgrade(&shared);
        let timeout_callback: TimeoutCallback = Box::new(move |called_on_destruction| {
            run_with_reason(&weak, bound_args, called_on_destruction);
        });
        *shared.timeout_callback.borrow_mut() = Some(timeout_callback);
        schedule_timeout_callback(&shared, timeout_delay, task_queue);
        Self { shared }
    }

    /// Runs the callback with `args`. See `Shared::run`.
    pub fn run(&self, args: A) {
        self.shared.run(args);
    }
}

/// `RunWithReason`: runs the callback with the bound arguments. The C++ code
/// takes the reason of the run and does not use it, and so does this function.
fn run_with_reason<A: 'static>(weak: &Weak<Shared<A>>, args: A, _called_on_destruction: bool) {
    if let Some(shared) = weak.upgrade() {
        shared.run(args);
    }
}

impl<A: 'static> Drop for CallbackWithTimeoutHelper<A> {
    fn drop(&mut self) {
        // If the callback is dropped without running, it will time out for sure,
        // so the timeout callback runs now.
        let timeout_callback = self.shared.timeout_callback.borrow_mut().take();
        if let Some(timeout_callback) = timeout_callback {
            timeout_callback(true);
        }
    }
}

/// `ScheduleTimeoutCallback`: posts the timeout. The task holds the shared
/// state weakly, so it does nothing once the helper is gone.
fn schedule_timeout_callback<A: 'static>(
    shared: &Rc<Shared<A>>,
    timeout_delay: TimeDelta,
    task_queue: &TaskQueue,
) {
    let weak: Weak<Shared<A>> = Rc::downgrade(shared);
    task_queue.post_delayed(timeout_delay, move || on_timeout(&weak));
}

/// `OnTimeout`: runs the timeout callback, if it has not run yet.
fn on_timeout<A>(weak: &Weak<Shared<A>>) {
    let Some(shared) = weak.upgrade() else {
        return;
    };
    let timeout_callback = shared.timeout_callback.borrow_mut().take();
    if let Some(timeout_callback) = timeout_callback {
        timeout_callback(false);
    }
}

/// `WrapCallbackWithTimeoutHandler`: wraps `callback` so that `timeout_callback`
/// runs when it times out, or when the wrapper is dropped. The callback can
/// still run after a timeout.
pub fn wrap_callback_with_timeout_handler<A: 'static>(
    callback: Box<dyn FnOnce(A)>,
    timeout_delay: TimeDelta,
    timeout_callback: TimeoutCallback,
    task_queue: &TaskQueue,
) -> Box<dyn FnOnce(A)> {
    let helper =
        CallbackWithTimeoutHelper::new(callback, timeout_callback, timeout_delay, task_queue);
    Box::new(move |args| helper.run(args))
}

/// `WrapCallbackWithDefaultInvokeIfTimeout`: wraps `callback` so that, when it
/// times out or the wrapper is dropped, the callback runs with `default_args`.
/// Running the wrapper afterwards does nothing.
pub fn wrap_callback_with_default_invoke_if_timeout<A: 'static>(
    callback: Box<dyn FnOnce(A)>,
    timeout_delay: TimeDelta,
    default_args: A,
    task_queue: &TaskQueue,
) -> Box<dyn FnOnce(A)> {
    let helper = CallbackWithTimeoutHelper::with_bound_args(
        callback,
        timeout_delay,
        default_args,
        task_queue,
    );
    Box::new(move |args| helper.run(args))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::time::TimeDelta;

    use super::*;

    /// The recorded calls of the original callback and of the timeout handler.
    #[derive(Default)]
    struct Fixture {
        queue: TaskQueue,
        original_calls: Rc<RefCell<Vec<i32>>>,
        timeout_calls: Rc<RefCell<Vec<bool>>>,
    }

    impl Fixture {
        fn original(&self) -> Box<dyn FnOnce(i32)> {
            let calls = Rc::clone(&self.original_calls);
            Box::new(move |value| calls.borrow_mut().push(value))
        }

        fn timeout_handler(&self) -> TimeoutCallback {
            let calls = Rc::clone(&self.timeout_calls);
            Box::new(move |called_on_destruction| calls.borrow_mut().push(called_on_destruction))
        }
    }

    #[test]
    fn timeout_handler_run_before_timeout() {
        let f = Fixture::default();
        let wrapped = wrap_callback_with_timeout_handler(
            f.original(),
            TimeDelta::from_secs(1),
            f.timeout_handler(),
            &f.queue,
        );
        wrapped(123);
        assert_eq!(*f.original_calls.borrow(), vec![123]);
        assert!(f.timeout_calls.borrow().is_empty());
        // The timeout does not fire after the callback ran.
        f.queue.fast_forward_by(TimeDelta::from_secs(2));
        assert!(f.timeout_calls.borrow().is_empty());
    }

    #[test]
    fn timeout_handler_run_after_timeout() {
        let f = Fixture::default();
        let wrapped = wrap_callback_with_timeout_handler(
            f.original(),
            TimeDelta::from_secs(1),
            f.timeout_handler(),
            &f.queue,
        );
        f.queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(*f.timeout_calls.borrow(), vec![false]);
        // The original callback can still run after the timeout.
        wrapped(123);
        assert_eq!(*f.original_calls.borrow(), vec![123]);
        assert_eq!(*f.timeout_calls.borrow(), vec![false]);
    }

    #[test]
    fn timeout_handler_timeout() {
        let f = Fixture::default();
        let _wrapped = wrap_callback_with_timeout_handler(
            f.original(),
            TimeDelta::from_secs(1),
            f.timeout_handler(),
            &f.queue,
        );
        f.queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(*f.timeout_calls.borrow(), vec![false]);
        assert!(f.original_calls.borrow().is_empty());
    }

    #[test]
    fn timeout_handler_destruction() {
        let f = Fixture::default();
        let wrapped = wrap_callback_with_timeout_handler(
            f.original(),
            TimeDelta::from_secs(1),
            f.timeout_handler(),
            &f.queue,
        );
        drop(wrapped);
        assert_eq!(*f.timeout_calls.borrow(), vec![true]);
        assert!(f.original_calls.borrow().is_empty());
    }

    #[test]
    fn default_invoke_run_before_timeout() {
        let f = Fixture::default();
        let wrapped = wrap_callback_with_default_invoke_if_timeout(
            f.original(),
            TimeDelta::from_secs(1),
            456,
            &f.queue,
        );
        wrapped(123);
        assert_eq!(*f.original_calls.borrow(), vec![123]);
    }

    #[test]
    fn default_invoke_run_after_timeout() {
        let f = Fixture::default();
        let wrapped = wrap_callback_with_default_invoke_if_timeout(
            f.original(),
            TimeDelta::from_secs(1),
            456,
            &f.queue,
        );
        f.queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(*f.original_calls.borrow(), vec![456]);
        // Running the original callback afterwards does nothing.
        wrapped(123);
        assert_eq!(*f.original_calls.borrow(), vec![456]);
    }

    #[test]
    fn default_invoke_timeout() {
        let f = Fixture::default();
        let _wrapped = wrap_callback_with_default_invoke_if_timeout(
            f.original(),
            TimeDelta::from_secs(1),
            456,
            &f.queue,
        );
        f.queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(*f.original_calls.borrow(), vec![456]);
    }

    #[test]
    fn default_invoke_destruction() {
        let f = Fixture::default();
        let wrapped = wrap_callback_with_default_invoke_if_timeout(
            f.original(),
            TimeDelta::from_secs(1),
            456,
            &f.queue,
        );
        // Dropping the wrapper means the callback times out for sure, so it runs
        // at once with the default arguments.
        drop(wrapped);
        assert_eq!(*f.original_calls.borrow(), vec![456]);
    }

    #[test]
    fn status_values() {
        assert_eq!(CallbackTimeoutStatus::Create as i32, 0);
        assert_eq!(CallbackTimeoutStatus::Timeout as i32, 1);
        assert_eq!(
            CALLBACK_TIMEOUT_STATUS_MAX_VALUE,
            CallbackTimeoutStatus::DestructedBeforeTimeout
        );
    }
}
