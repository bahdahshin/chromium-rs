// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/auth_surface_registry.{h,cc}`.
//!
//! The C++ `OnceCallbackList` runs each callback once and then drops it. Here
//! the callbacks are kept in a [`CallbackList`] of the same shape, and each
//! wrapper takes its `FnOnce` the first time it runs, so it runs only once.
//! The entry itself is removed when its [`Subscription`] is dropped.
//!
//! `NOTIMPLEMENTED()` only logs in C++, so the two notifications that are not
//! implemented do nothing here.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::{CallbackList, Subscription};

/// `AuthSurfaceRegistry::AuthSurface`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthSurface {
    LoginScreen,
    LockScreen,
    InSession,
}

/// `AuthSurfaceRegistry::kMaxValue`.
pub const AUTH_SURFACE_MAX_VALUE: AuthSurface = AuthSurface::InSession;

/// `AuthSurfaceRegistry::CallbackList::CallbackType`: a callback that gets the
/// surface.
pub type AuthSurfaceCallback = Box<dyn FnOnce(AuthSurface)>;

/// `ash::AuthSurfaceRegistry`.
#[derive(Default)]
pub struct AuthSurfaceRegistry {
    callback_list: CallbackList<AuthSurface>,
}

impl AuthSurfaceRegistry {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `NotifyLoginScreenAuthDialogShown`: not implemented, so nothing runs.
    pub fn notify_login_screen_auth_dialog_shown(&self) {}

    /// `NotifyLockScreenAuthDialogShown`: not implemented, so nothing runs.
    pub fn notify_lock_screen_auth_dialog_shown(&self) {}

    /// `NotifyInSessionAuthDialogShown`: runs the registered callbacks with
    /// [`AuthSurface::InSession`].
    pub fn notify_in_session_auth_dialog_shown(&self) {
        self.callback_list.notify(&AuthSurface::InSession);
    }

    /// `RegisterShownCallback`: the callback runs once, at the next notify
    /// that it is registered for. Dropping the subscription removes it.
    pub fn register_shown_callback(&self, on_shown: AuthSurfaceCallback) -> Subscription {
        let slot: Rc<RefCell<Option<AuthSurfaceCallback>>> = Rc::new(RefCell::new(Some(on_shown)));
        self.callback_list.add(move |surface| {
            // The callback is taken out before it runs, so that a callback that
            // notifies again does not run twice.
            let callback = slot.borrow_mut().take();
            if let Some(callback) = callback {
                callback(*surface);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn in_session_notify_runs_the_callback_once() {
        let registry = AuthSurfaceRegistry::new();
        let seen: Rc<RefCell<Vec<AuthSurface>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        let _subscription = registry.register_shown_callback(Box::new(move |surface| {
            sink.borrow_mut().push(surface);
        }));
        registry.notify_in_session_auth_dialog_shown();
        registry.notify_in_session_auth_dialog_shown();
        assert_eq!(*seen.borrow(), vec![AuthSurface::InSession]);
    }

    #[test]
    fn login_and_lock_notifications_do_nothing() {
        let registry = AuthSurfaceRegistry::new();
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        let _subscription = registry.register_shown_callback(Box::new(move |_| flag.set(true)));
        registry.notify_login_screen_auth_dialog_shown();
        registry.notify_lock_screen_auth_dialog_shown();
        assert!(!called.get());
    }

    #[test]
    fn dropped_subscription_is_not_called() {
        let registry = AuthSurfaceRegistry::new();
        let called = Rc::new(Cell::new(false));
        let flag = called.clone();
        let subscription = registry.register_shown_callback(Box::new(move |_| flag.set(true)));
        drop(subscription);
        registry.notify_in_session_auth_dialog_shown();
        assert!(!called.get());
        assert_eq!(AUTH_SURFACE_MAX_VALUE, AuthSurface::InSession);
    }
}
