// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/legacy_auth_surface_registry.{h,cc}`.
//!
//! `base::OnceCallbackList` runs each callback once and then drops it. Here
//! the callbacks are kept in a list in this module. [`Subscription`] removes
//! its callback when it is dropped, as `base::CallbackListSubscription` does.
//! The callbacks get the connector as `&mut dyn AuthHubConnector`, since the C++
//! passes a raw pointer to it.
//!
//! `NOTIMPLEMENTED()` only logs in C++, so the two notifications that are not
//! implemented do nothing here.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s15::auth_hub_common::AuthHubConnector;
use chromeos_ash_s25::auth_surface_registry::AuthSurface;

/// `LegacyAuthSurfaceRegistry::CallbackList::CallbackType`: runs once, with the
/// connector and the surface.
pub type ShownCallback = Box<dyn FnOnce(&mut dyn AuthHubConnector, AuthSurface)>;

type Entries = Vec<(u64, ShownCallback)>;

/// `base::CallbackListSubscription`: the callback is removed when this is dropped.
#[must_use]
pub struct Subscription {
    id: u64,
    entries: Weak<RefCell<Entries>>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let Some(entries) = self.entries.upgrade() else {
            return;
        };
        // The removed callbacks are dropped after the borrow ends, since
        // dropping one can use the list.
        let removed: Vec<(u64, ShownCallback)> = {
            let mut entries = entries.borrow_mut();
            let (removed, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut *entries)
                .into_iter()
                .partition(|e| e.0 == self.id);
            *entries = kept;
            removed
        };
        drop(removed);
    }
}

/// `ash::LegacyAuthSurfaceRegistry`.
#[derive(Default)]
pub struct LegacyAuthSurfaceRegistry {
    entries: Rc<RefCell<Entries>>,
    next_id: Cell<u64>,
}

impl LegacyAuthSurfaceRegistry {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `NotifyLoginScreenAuthDialogShown`: not implemented, so nothing runs.
    pub fn notify_login_screen_auth_dialog_shown(&self, _connector: &mut dyn AuthHubConnector) {}

    /// `NotifyLockScreenAuthDialogShown`: not implemented, so nothing runs.
    pub fn notify_lock_screen_auth_dialog_shown(&self, _connector: &mut dyn AuthHubConnector) {}

    /// `NotifyInSessionAuthDialogShown`: runs the callbacks in order, each once,
    /// and removes them, as `base::OnceCallbackList::Notify` does. A callback
    /// removed meanwhile is not run. A callback added meanwhile is run by this
    /// call too, since it is at the end of the list.
    pub fn notify_in_session_auth_dialog_shown(&self, connector: &mut dyn AuthHubConnector) {
        loop {
            // The entry is taken out before it runs, so that it runs only once,
            // and the borrow ends before the callback runs.
            let next = {
                let mut entries = self.entries.borrow_mut();
                if entries.is_empty() {
                    None
                } else {
                    Some(entries.remove(0).1)
                }
            };
            let Some(callback) = next else {
                break;
            };
            callback(connector, AuthSurface::InSession);
        }
    }

    /// `RegisterShownCallback`.
    pub fn register_shown_callback(&self, on_shown: ShownCallback) -> Subscription {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.entries.borrow_mut().push((id, on_shown));
        Subscription {
            id,
            entries: Rc::downgrade(&self.entries),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s10::common_types::AshAuthFactor;
    use chromeos_ash_s13::auth_factor_engine::AuthFactorEngine;
    use std::cell::Cell;

    struct NullConnector;

    impl AuthHubConnector for NullConnector {
        fn get_engine(&mut self, _factor: AshAuthFactor) -> Option<&mut dyn AuthFactorEngine> {
            None
        }
    }

    #[test]
    fn in_session_notify_runs_each_callback_once() {
        let registry = LegacyAuthSurfaceRegistry::new();
        let calls = Rc::new(Cell::new(0));
        let seen = calls.clone();
        let _subscription = registry.register_shown_callback(Box::new(move |_, surface| {
            assert_eq!(surface, AuthSurface::InSession);
            seen.set(seen.get() + 1);
        }));
        registry.notify_in_session_auth_dialog_shown(&mut NullConnector);
        registry.notify_in_session_auth_dialog_shown(&mut NullConnector);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn callback_added_during_notify_runs_in_the_same_notify() {
        let registry = Rc::new(LegacyAuthSurfaceRegistry::new());
        let calls = Rc::new(Cell::new(0));
        let late_subscriptions: Rc<RefCell<Vec<Subscription>>> = Rc::new(RefCell::new(Vec::new()));
        let weak_registry = Rc::downgrade(&registry);
        let seen_outer = calls.clone();
        let subscriptions = late_subscriptions.clone();
        let _subscription = registry.register_shown_callback(Box::new(move |_, _| {
            let Some(registry) = weak_registry.upgrade() else {
                return;
            };
            let seen = seen_outer.clone();
            let late = registry.register_shown_callback(Box::new(move |_, _| {
                seen.set(seen.get() + 1);
            }));
            subscriptions.borrow_mut().push(late);
        }));
        registry.notify_in_session_auth_dialog_shown(&mut NullConnector);
        assert_eq!(calls.get(), 1);
        registry.notify_in_session_auth_dialog_shown(&mut NullConnector);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn login_and_lock_notifications_do_nothing() {
        let registry = LegacyAuthSurfaceRegistry::new();
        let calls = Rc::new(Cell::new(0));
        let seen = calls.clone();
        let _subscription = registry.register_shown_callback(Box::new(move |_, _| {
            seen.set(seen.get() + 1);
        }));
        registry.notify_login_screen_auth_dialog_shown(&mut NullConnector);
        registry.notify_lock_screen_auth_dialog_shown(&mut NullConnector);
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn dropping_the_subscription_removes_the_callback() {
        let registry = LegacyAuthSurfaceRegistry::new();
        let calls = Rc::new(Cell::new(0));
        let seen = calls.clone();
        let subscription = registry.register_shown_callback(Box::new(move |_, _| {
            seen.set(seen.get() + 1);
        }));
        drop(subscription);
        registry.notify_in_session_auth_dialog_shown(&mut NullConnector);
        assert_eq!(calls.get(), 0);
    }
}
