// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/passwords_private/password_access_auth_timeout_handler.{h,cc}`.
//!
//! Manages the timer at the end of which the timeout callback is called. After
//! a successful re-authentication, the callback runs once the validity period
//! has passed. Restarting the timer only delays the callback; it does not
//! extend the authentication validity period.
//!
//! Differences from the C++:
//! - `base::RetainingOneShotTimer` is a small timer built on the task queue.
//!   It keeps its callback, and `reset` re-arms with the same delay.
//! - The C++ default constructor takes the current sequence. The Rust
//!   constructor takes the [`TaskQueue`] to post the timer on.
//! - The timer is cancelled when the handler is dropped, as the C++ timer is.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use components_password_manager_s1::common::password_manager_constants::PASSWORD_MANAGER_AUTH_VALIDITY;

/// `TimeoutCallback`: `base::RepeatingCallback<void()>`.
pub type TimeoutCallback = Rc<dyn Fn()>;

/// `base::RetainingOneShotTimer`: runs the callback once, after `delay`.
struct RetainingOneShotTimer {
    queue: TaskQueue,
    task: Cell<Option<TaskId>>,
    delay: Cell<TimeDelta>,
    callback: RefCell<Option<TimeoutCallback>>,
}

impl RetainingOneShotTimer {
    fn new(queue: TaskQueue) -> Rc<Self> {
        Rc::new(Self {
            queue,
            task: Cell::new(None),
            delay: Cell::new(TimeDelta::ZERO),
            callback: RefCell::new(None),
        })
    }

    /// `Start`: stops a running timer, then runs `callback` after `delay`.
    fn start(self: &Rc<Self>, delay: TimeDelta, callback: TimeoutCallback) {
        self.stop();
        self.delay.set(delay);
        *self.callback.borrow_mut() = Some(callback);
        self.arm();
    }

    /// `Reset`: restarts a running timer with the same delay.
    fn reset(self: &Rc<Self>) {
        if self.is_running() {
            self.stop();
            self.arm();
        }
    }

    /// `Stop`: the callback does not run. The callback is kept.
    fn stop(&self) {
        if let Some(id) = self.task.take() {
            self.queue.cancel(id);
        }
    }

    /// `IsRunning`.
    fn is_running(&self) -> bool {
        self.task.get().is_some_and(|id| self.queue.is_pending(id))
    }

    fn arm(self: &Rc<Self>) {
        let timer = Rc::clone(self);
        let id = self
            .queue
            .post_delayed(self.delay.get(), move || timer.fire());
        self.task.set(Some(id));
    }

    fn fire(&self) {
        self.task.set(None);
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// Records the authentication timeout of the passwords that the extension
/// shows. It does not manage the authentication itself.
pub struct PasswordAccessAuthTimeoutHandler {
    /// The callback that runs when the timer runs out.
    timeout_call: Option<TimeoutCallback>,
    /// Keeps track of time once the user passed the authentication challenge.
    timeout_timer: Rc<RetainingOneShotTimer>,
}

impl PasswordAccessAuthTimeoutHandler {
    /// `PasswordAccessAuthTimeoutHandler()`. The timer is posted on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            timeout_call: None,
            timeout_timer: RetainingOneShotTimer::new(queue),
        }
    }

    /// `Init`: sets the callback that runs when the timer runs out.
    pub fn init(&mut self, timeout_call: TimeoutCallback) {
        self.timeout_call = Some(timeout_call);
    }

    /// `RestartAuthTimer`: restarts the timer if it is running. Has no effect
    /// if it is not running.
    pub fn restart_auth_timer(&self) {
        self.timeout_timer.reset();
    }

    /// `start_auth_timer`: for tests. Starts the timer with `timeout_call`.
    pub fn start_auth_timer(&mut self, timeout_call: TimeoutCallback) {
        self.timeout_call = Some(Rc::clone(&timeout_call));
        self.timeout_timer
            .start(PASSWORD_MANAGER_AUTH_VALIDITY, timeout_call);
    }

    /// `OnUserReauthenticationResult`: starts the timer after a successful
    /// authentication.
    ///
    /// Panics if `init` was not called, as the C++ `CHECK` does.
    pub fn on_user_reauthentication_result(&self, authenticated: bool) {
        if authenticated {
            let timeout_call = self
                .timeout_call
                .clone()
                .expect("init must be called before the user can re-authenticate");
            self.timeout_timer
                .start(PASSWORD_MANAGER_AUTH_VALIDITY, timeout_call);
        }
    }
}

impl Drop for PasswordAccessAuthTimeoutHandler {
    /// `~PasswordAccessAuthTimeoutHandler`: cancels a running timer.
    fn drop(&mut self) {
        self.timeout_timer.stop();
    }
}
