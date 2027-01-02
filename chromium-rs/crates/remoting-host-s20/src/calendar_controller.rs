// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/calendar/calendar_controller.{h,cc}`, with the tests of the
//! controller.
//!
//! The C++ constructor adds the controller to `SessionController::Get()` as an
//! observer, and its destructor removes it. Here the caller passes the session
//! controller as a [`SessionObserverRegistry`], and the controller is created in
//! an `Rc`, because the registry keeps a `Weak` pointer to it.
//!
//! `CalendarClient` (`ash/calendar/calendar_client.h`) is not ported by any
//! crate. The controller only stores pointers to clients, so it is the marker
//! trait [`CalendarClient`] here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ash_public_s5::session_observer::{SessionObserver, SessionObserverRegistry};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_user_manager_s1::account_id::AccountId;

/// `ash::CalendarClient`. Its methods are in `calendar_client.h`, which no crate
/// of this tree has; this controller only stores pointers to clients.
pub trait CalendarClient {}

/// `ash::CalendarController`: the calendar client of the active user.
pub struct CalendarController {
    session_controller: Rc<dyn SessionObserverRegistry>,
    /// The observer that is registered with the session controller. It is
    /// removed again when the controller is dropped.
    observer: Weak<dyn SessionObserver>,
    /// The currently active user account id.
    active_user_account_id: RefCell<AccountId>,
    /// The clients by the account id of their user, in the order they were
    /// registered. They are not owned here, so an entry whose client is gone
    /// finds no client.
    clients_by_account_id: RefCell<Vec<(AccountId, Weak<dyn CalendarClient>)>>,
}

impl CalendarController {
    /// `CalendarController()`: observes `session_controller`.
    pub fn new(session_controller: Rc<dyn SessionObserverRegistry>) -> Rc<Self> {
        let controller = Rc::new_cyclic(|self_weak: &Weak<Self>| {
            let observer: Weak<dyn SessionObserver> = self_weak.clone();
            Self {
                session_controller: Rc::clone(&session_controller),
                observer,
                active_user_account_id: RefCell::new(AccountId::default()),
                clients_by_account_id: RefCell::new(Vec::new()),
            }
        });
        controller
            .session_controller
            .add_observer(controller.observer.clone());
        controller
    }

    /// `RegisterProfilePrefs`: registers the calendar integration pref, which is
    /// on by default.
    pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
        // `RegisterBooleanPref(path, true)` has no registration flags.
        registry.register_boolean_pref(
            ash_constants_s2::ash_pref_names::CALENDAR_INTEGRATION_ENABLED,
            true,
            0,
        );
    }

    /// `RegisterClientForUser`: sets the client of `account_id`, which replaces
    /// the one that was there.
    pub fn register_client_for_user(
        &self,
        account_id: &AccountId,
        client: &Rc<dyn CalendarClient>,
    ) {
        let mut clients = self.clients_by_account_id.borrow_mut();
        let client = Rc::downgrade(client);
        match clients.iter_mut().find(|(id, _)| id == account_id) {
            Some((_, registered)) => *registered = client,
            None => clients.push((account_id.clone(), client)),
        }
    }

    /// `GetClient`: the client of the active user, or `None` if there is none.
    pub fn get_client(&self) -> Option<Rc<dyn CalendarClient>> {
        let active = self.active_user_account_id.borrow().clone();
        let clients = self.clients_by_account_id.borrow();
        clients
            .iter()
            .find(|(id, _)| *id == active)
            .and_then(|(_, client)| client.upgrade())
    }

    /// `SetActiveUserAccountIdForTesting`.
    pub fn set_active_user_account_id_for_testing(&self, account_id: &AccountId) {
        *self.active_user_account_id.borrow_mut() = account_id.clone();
    }
}

impl SessionObserver for CalendarController {
    /// `OnActiveUserSessionChanged`.
    fn on_active_user_session_changed(&self, account_id: &AccountId) {
        *self.active_user_account_id.borrow_mut() = account_id.clone();
    }
}

impl Drop for CalendarController {
    /// The destructor. Removes the observer from the session controller.
    fn drop(&mut self) {
        self.session_controller.remove_observer(&self.observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The session controller. It records the observers that are added and
    /// removed.
    #[derive(Default)]
    struct FakeSessionController {
        observers: RefCell<Vec<Weak<dyn SessionObserver>>>,
        removed: Cell<u32>,
    }

    impl SessionObserverRegistry for FakeSessionController {
        fn add_observer(&self, observer: Weak<dyn SessionObserver>) {
            self.observers.borrow_mut().push(observer);
        }

        fn remove_observer(&self, observer: &Weak<dyn SessionObserver>) {
            self.observers
                .borrow_mut()
                .retain(|registered| !std::ptr::addr_eq(registered.as_ptr(), observer.as_ptr()));
            self.removed.set(self.removed.get() + 1);
        }
    }

    struct FakeClient;

    impl CalendarClient for FakeClient {}

    fn account(email: &str) -> AccountId {
        AccountId::from_user_email(email)
    }

    #[test]
    fn observes_the_session_controller_while_it_lives() {
        let session = Rc::new(FakeSessionController::default());
        let controller = CalendarController::new(session.clone());
        assert_eq!(session.observers.borrow().len(), 1);
        drop(controller);
        assert_eq!(session.removed.get(), 1);
        assert!(session.observers.borrow().is_empty());
    }

    #[test]
    fn no_client_before_a_user_is_active() {
        let session = Rc::new(FakeSessionController::default());
        let controller = CalendarController::new(session);
        let client: Rc<dyn CalendarClient> = Rc::new(FakeClient);
        controller.register_client_for_user(&account("a@example.com"), &client);
        assert!(controller.get_client().is_none());
    }

    #[test]
    fn get_client_follows_the_active_user() {
        let session = Rc::new(FakeSessionController::default());
        let controller = CalendarController::new(session);
        let alice: Rc<dyn CalendarClient> = Rc::new(FakeClient);
        controller.register_client_for_user(&account("alice@example.com"), &alice);

        controller.on_active_user_session_changed(&account("alice@example.com"));
        let found = controller.get_client().expect("alice has a client");
        assert!(Rc::ptr_eq(&found, &alice));

        // A user without a client finds none.
        controller.on_active_user_session_changed(&account("bob@example.com"));
        assert!(controller.get_client().is_none());
    }

    #[test]
    fn registering_again_replaces_the_client() {
        let session = Rc::new(FakeSessionController::default());
        let controller = CalendarController::new(session);
        let first: Rc<dyn CalendarClient> = Rc::new(FakeClient);
        let second: Rc<dyn CalendarClient> = Rc::new(FakeClient);
        let alice = account("alice@example.com");
        controller.register_client_for_user(&alice, &first);
        controller.register_client_for_user(&alice, &second);
        controller.set_active_user_account_id_for_testing(&alice);
        let found = controller.get_client().expect("alice has a client");
        assert!(Rc::ptr_eq(&found, &second));
    }

    #[test]
    fn a_client_that_is_gone_is_not_found() {
        let session = Rc::new(FakeSessionController::default());
        let controller = CalendarController::new(session);
        let alice = account("alice@example.com");
        {
            let client: Rc<dyn CalendarClient> = Rc::new(FakeClient);
            controller.register_client_for_user(&alice, &client);
        }
        controller.set_active_user_account_id_for_testing(&alice);
        assert!(controller.get_client().is_none());
    }
}
