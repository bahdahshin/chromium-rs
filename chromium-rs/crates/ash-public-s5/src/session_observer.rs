// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/session/session_observer.h` and `.cc`: the observer of the
//! session state. Every method does nothing by default, and
//! [`ScopedSessionObserver`] registers an observer for the lifetime of a value.
//!
//! The `SessionController` of `ash-public-s1` has `add_observer` and
//! `remove_observer`, but its `SessionObserver` there is a marker trait without
//! methods, so the calls of the controller cannot reach these methods yet. The
//! registration is therefore taken as the trait [`SessionObserverRegistry`],
//! which the caller supplies; it is the two calls that the C++ makes.

use std::rc::{Rc, Weak};

use components_prefs_s2::pref_service::PrefService;
use components_user_manager_s1::account_id::AccountId;
use components_user_manager_s1::session_manager_types::SessionState;

/// `ash::LoginStatus`, from `ash/login_status.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginStatus {
    /// Not logged in.
    NotLoggedIn,
    /// A user has locked the screen.
    Locked,
    /// A regular user is logged in.
    User,
    /// A guest is logged in (i.e. incognito).
    Guest,
    /// A public account is logged in.
    Public,
    /// A Family Link user is logged in.
    Child,
    /// In kiosk mode for a Chrome app, ARC, or PWA.
    KioskApp,
}

/// `ash::SessionObserver`.
pub trait SessionObserver {
    /// The active user session has changed.
    fn on_active_user_session_changed(&self, _account_id: &AccountId) {}

    /// A user session was added to the existing sessions.
    fn on_user_session_added(&self, _account_id: &AccountId) {}

    /// The first user session starts. It is called before the session is fully
    /// initialized.
    fn on_first_session_started(&self) {}

    /// The first user session finishes the post login work.
    fn on_first_session_ready(&self) {}

    /// The session state changed.
    fn on_session_state_changed(&self, _state: SessionState) {}

    /// The Kiosk user session starts, before the profile is ready.
    fn on_app_mode_session_started(&self) {}

    /// The login status changed. `login_status` is the new status.
    fn on_login_status_changed(&self, _login_status: LoginStatus) {}

    /// The lock state changed. `locked` is the current lock state.
    fn on_lock_state_changed(&self, _locked: bool) {}

    /// Chrome is terminating.
    fn on_chrome_terminating(&self) {}

    /// The session length limit became available or changed.
    fn on_session_length_limit_changed(&self) {}

    /// The sign-in screen profile preferences are ready.
    fn on_signin_screen_pref_service_initialized(&self, _prefs: &PrefService) {}

    /// The preferences of the active user session changed.
    fn on_active_user_pref_service_changed(&self, _pref_service: &PrefService) {}

    /// The user is going to be removed soon.
    fn on_user_to_be_removed(&self, _account_id: &AccountId) {}
}

/// The two calls that [`ScopedSessionObserver`] makes on the session
/// controller: `AddObserver` and `RemoveObserver`. The observer is held weakly,
/// as the C++ observer is owned by its caller.
pub trait SessionObserverRegistry {
    /// `SessionController::AddObserver`.
    fn add_observer(&self, observer: Weak<dyn SessionObserver>);

    /// `SessionController::RemoveObserver`.
    fn remove_observer(&self, observer: &Weak<dyn SessionObserver>);
}

/// `ash::ScopedSessionObserver`: observes the session controller while it
/// lives. Dropping it removes the observer.
///
/// The C++ constructor checks that `SessionController::Get()` exists, which is
/// the caller's job here: the registry is passed in.
pub struct ScopedSessionObserver<'a> {
    registry: &'a dyn SessionObserverRegistry,
    observer: Weak<dyn SessionObserver>,
}

impl<'a> ScopedSessionObserver<'a> {
    /// Starts observing through `registry`, with `observer` as the observer.
    pub fn new(
        registry: &'a dyn SessionObserverRegistry,
        observer: &Rc<dyn SessionObserver>,
    ) -> Self {
        let observer = Rc::downgrade(observer);
        registry.add_observer(observer.clone());
        Self { registry, observer }
    }
}

impl Drop for ScopedSessionObserver<'_> {
    /// The C++ destructor removes the observation.
    fn drop(&mut self) {
        self.registry.remove_observer(&self.observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn login_status_has_the_seven_values_of_the_header() {
        let all = [
            LoginStatus::NotLoggedIn,
            LoginStatus::Locked,
            LoginStatus::User,
            LoginStatus::Guest,
            LoginStatus::Public,
            LoginStatus::Child,
            LoginStatus::KioskApp,
        ];
        assert_eq!(all.len(), 7);
        assert_ne!(all[0], all[6]);
        assert_eq!(LoginStatus::KioskApp as u8, 6);
    }

    /// A registry that keeps the observers in a list, as the controller does.
    #[derive(Default)]
    struct FakeRegistry {
        observers: RefCell<Vec<Weak<dyn SessionObserver>>>,
    }

    impl SessionObserverRegistry for FakeRegistry {
        fn add_observer(&self, observer: Weak<dyn SessionObserver>) {
            self.observers.borrow_mut().push(observer);
        }

        fn remove_observer(&self, observer: &Weak<dyn SessionObserver>) {
            self.observers
                .borrow_mut()
                .retain(|item| !Weak::ptr_eq(item, observer));
        }
    }

    struct Observer;

    impl SessionObserver for Observer {}

    #[test]
    fn scoped_observer_is_added_and_removed_on_drop() {
        let registry = FakeRegistry::default();
        let observer: Rc<dyn SessionObserver> = Rc::new(Observer);
        {
            let _scoped = ScopedSessionObserver::new(&registry, &observer);
            let observers = registry.observers.borrow();
            assert_eq!(observers.len(), 1);
            assert!(observers[0].upgrade().is_some());
        }
        assert!(registry.observers.borrow().is_empty());
    }

    #[test]
    fn scoped_observer_holds_the_observer_weakly() {
        let registry = FakeRegistry::default();
        let observer: Rc<dyn SessionObserver> = Rc::new(Observer);
        let scoped = ScopedSessionObserver::new(&registry, &observer);
        drop(observer);
        assert!(registry.observers.borrow()[0].upgrade().is_none());
        drop(scoped);
        assert!(registry.observers.borrow().is_empty());
    }
}
