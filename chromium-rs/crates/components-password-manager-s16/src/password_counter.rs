// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_counter.h` and `.cc`.
//!
//! The C++ `ScopedObservation`s are the observer registrations made in
//! [`PasswordCounter::on_get_results`] and removed in `Drop`. The observer that
//! the stores hold is a small adapter with a `Weak` of the counter, so that a
//! store does not keep the counter alive.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::browser::password_form::Scheme;
use components_password_manager_s4::browser::password_store::password_store_change::{
    ChangeType, PasswordStoreChangeList,
};
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::{
    PasswordStoreInterface, PasswordStoreInterfaceObserver,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;

/// `PasswordCounter::Observer`: notified when the count changes.
pub trait PasswordCounterObserver {
    /// `OnPasswordCounterChanged`.
    fn on_password_counter_changed(&self);
}

/// Whether a credential counts: not blocklisted, not federated and not
/// username-only. `IsAutofillableCredential`.
fn is_autofillable_credential(credential: &StoredCredential) -> bool {
    !credential.blocked_by_user
        && !credential.federation_origin.is_valid()
        && credential.scheme != Scheme::UsernameOnly
}

/// Whether `store` is the same object as `other`. The C++ code compares raw
/// pointers.
fn is_same_store(
    store: &dyn PasswordStoreInterface,
    other: &Rc<dyn PasswordStoreInterface>,
) -> bool {
    std::ptr::addr_eq(
        store as *const dyn PasswordStoreInterface,
        Rc::as_ptr(other),
    )
}

/// The observer that the stores call. It holds the counter weakly.
struct StoreObserverAdapter {
    counter: Weak<PasswordCounter>,
}

impl PasswordStoreInterfaceObserver for StoreObserverAdapter {
    fn on_logins_changed(
        &self,
        store: &dyn PasswordStoreInterface,
        changes: &PasswordStoreChangeList,
    ) {
        if let Some(counter) = self.counter.upgrade() {
            counter.on_logins_changed(store, changes);
        }
    }

    fn on_logins_retained(
        &self,
        store: &dyn PasswordStoreInterface,
        retained_credentials: &[StoredCredential],
    ) {
        if let Some(counter) = self.counter.upgrade() {
            counter.on_logins_retained(store, retained_credentials);
        }
    }
}

/// Calculates and keeps up-to-date the number of autofillable (not
/// blocklisted, not federated, password value non-empty) passwords in two
/// password stores.
pub struct PasswordCounter {
    weak_self: Weak<PasswordCounter>,
    /// Number of autofillable passwords in the profile and the account store.
    profile_passwords: Cell<usize>,
    account_passwords: Cell<usize>,
    profile_store: Option<Rc<dyn PasswordStoreInterface>>,
    account_store: Option<Rc<dyn PasswordStoreInterface>>,
    /// Whether the profile store is observed, as `ScopedObservation::Observe`.
    profile_observing: Cell<bool>,
    account_observing: Cell<bool>,
    /// The adapter that both stores call.
    adapter: Rc<StoreObserverAdapter>,
    observers: RefCell<Vec<Weak<dyn PasswordCounterObserver>>>,
}

impl PasswordCounter {
    /// `PasswordCounter(profile_store, account_store)`. Either store may be
    /// absent. It asks each store for its autofillable logins.
    pub fn new(
        profile_store: Option<Rc<dyn PasswordStoreInterface>>,
        account_store: Option<Rc<dyn PasswordStoreInterface>>,
    ) -> Rc<Self> {
        let counter = Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            profile_passwords: Cell::new(0),
            account_passwords: Cell::new(0),
            profile_store,
            account_store,
            profile_observing: Cell::new(false),
            account_observing: Cell::new(false),
            adapter: Rc::new(StoreObserverAdapter {
                counter: weak_self.clone(),
            }),
            observers: RefCell::new(Vec::new()),
        });
        let consumer: Weak<dyn PasswordStoreConsumer> = counter.weak_self.clone();
        if let Some(store) = &counter.profile_store {
            store.get_autofillable_logins(consumer.clone());
        }
        if let Some(store) = &counter.account_store {
            store.get_autofillable_logins(consumer);
        }
        counter
    }

    /// `AddObserver`. The observer is held weakly, and must outlive its use.
    pub fn add_observer(&self, observer: &Rc<dyn PasswordCounterObserver>) {
        self.observers.borrow_mut().push(Rc::downgrade(observer));
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn PasswordCounterObserver>) {
        self.observers.borrow_mut().retain(|existing| {
            existing
                .upgrade()
                .is_some_and(|existing| !Rc::ptr_eq(&existing, observer))
        });
    }

    /// `autofillable_passwords()`: the count in both stores.
    pub fn autofillable_passwords(&self) -> usize {
        self.profile_passwords.get() + self.account_passwords.get()
    }

    /// `OnGetPasswordStoreResultsOrErrorFrom`.
    fn on_get_results(
        &self,
        store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        let Ok(results) = results_or_error else {
            return;
        };
        let counter = results
            .iter()
            .filter(|cred| is_autofillable_credential(cred))
            .count();
        let is_profile = self
            .profile_store
            .as_ref()
            .is_some_and(|profile| is_same_store(store, profile));
        if is_profile {
            self.profile_passwords.set(counter);
            self.observe_profile();
        } else {
            self.account_passwords.set(counter);
            self.observe_account();
        }
        self.notify_observers();
    }

    fn observe_profile(&self) {
        if let Some(store) = &self.profile_store {
            if !self.profile_observing.get() {
                store.add_observer(
                    &(self.adapter.clone() as Rc<dyn PasswordStoreInterfaceObserver>),
                );
                self.profile_observing.set(true);
            }
        }
    }

    fn observe_account(&self) {
        if let Some(store) = &self.account_store {
            if !self.account_observing.get() {
                store.add_observer(
                    &(self.adapter.clone() as Rc<dyn PasswordStoreInterfaceObserver>),
                );
                self.account_observing.set(true);
            }
        }
    }

    /// `OnLoginsChanged`: the counter moves with each added or removed
    /// autofillable credential.
    fn on_logins_changed(
        &self,
        store: &dyn PasswordStoreInterface,
        changes: &PasswordStoreChangeList,
    ) {
        let counter_cell = if self.is_observed_profile(store) {
            &self.profile_passwords
        } else {
            &self.account_passwords
        };
        let old_value = counter_cell.get();
        let mut counter = old_value;
        for change in changes {
            match change.change_type() {
                ChangeType::Add => {
                    if is_autofillable_credential(change.credential()) {
                        counter = counter.wrapping_add(1);
                    }
                }
                ChangeType::Update => {}
                ChangeType::Remove => {
                    if is_autofillable_credential(change.credential()) {
                        counter = counter.wrapping_sub(1);
                    }
                }
            }
        }
        counter_cell.set(counter);
        if old_value != counter {
            self.notify_observers();
        }
    }

    /// `OnLoginsRetained`: the counter is the number of autofillable
    /// credentials in the retained list.
    fn on_logins_retained(
        &self,
        store: &dyn PasswordStoreInterface,
        retained_credentials: &[StoredCredential],
    ) {
        let counter_cell = if self.is_observed_profile(store) {
            &self.profile_passwords
        } else {
            &self.account_passwords
        };
        let old_value = counter_cell.get();
        let counter = retained_credentials
            .iter()
            .filter(|cred| is_autofillable_credential(cred))
            .count();
        counter_cell.set(counter);
        if old_value != counter {
            self.notify_observers();
        }
    }

    /// `profile_observer_.IsObservingSource(store)`.
    fn is_observed_profile(&self, store: &dyn PasswordStoreInterface) -> bool {
        self.profile_observing.get()
            && self
                .profile_store
                .as_ref()
                .is_some_and(|profile| is_same_store(store, profile))
    }

    /// `NotifyObservers`.
    fn notify_observers(&self) {
        let observers: Vec<Rc<dyn PasswordCounterObserver>> = self
            .observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for observer in observers {
            observer.on_password_counter_changed();
        }
    }
}

impl Drop for PasswordCounter {
    /// The `ScopedObservation`s stop observing their stores.
    fn drop(&mut self) {
        let adapter: Rc<dyn PasswordStoreInterfaceObserver> = self.adapter.clone();
        if self.profile_observing.get() {
            if let Some(store) = &self.profile_store {
                store.remove_observer(&adapter);
            }
        }
        if self.account_observing.get() {
            if let Some(store) = &self.account_store {
                store.remove_observer(&adapter);
            }
        }
    }
}

impl KeyedService for PasswordCounter {}

impl PasswordStoreConsumer for PasswordCounter {
    fn on_get_password_store_results_or_error_from(
        &self,
        store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        self.on_get_results(store, results_or_error);
    }
}

#[cfg(test)]
mod tests;
