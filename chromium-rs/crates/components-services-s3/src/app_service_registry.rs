// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/app_service_registry.h`
//! and `.cc`.
//!
//! The registry maps each user to the AppService instance that serves that
//! user. It does not own the instances. The C++ keeps raw pointers that must
//! outlive the registration; here the registry keeps weak pointers, so a
//! dropped instance is not found any more instead of being a dangling pointer.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use components_user_manager_s1::account_id::AccountId;

thread_local! {
    // `g_instance` of the C++ file: at most one registry exists at a time. The
    // flag is per thread, because tests run on several threads.
    static INSTANCE_EXISTS: Cell<bool> = const { Cell::new(false) };
}

/// Maintains the AppService instance of each user. `S` is the AppService type.
pub struct AppServiceRegistry<S: ?Sized> {
    // The C++ `std::map` is ordered by `AccountId`, which has no `Ord` here,
    // and nothing iterates the map, so a list is used.
    service_map: Vec<(AccountId, Weak<S>)>,
}

impl<S: ?Sized> AppServiceRegistry<S> {
    /// Creates the registry.
    ///
    /// # Panics
    ///
    /// Panics if another registry is alive on this thread (the C++ `CHECK`).
    pub fn new() -> Self {
        INSTANCE_EXISTS.with(|exists| {
            assert!(!exists.get(), "AppServiceRegistry already exists");
            exists.set(true);
        });
        Self {
            service_map: Vec::new(),
        }
    }

    /// Returns the AppService instance for the user represented by
    /// `account_id`. Returns `None` if there is no instance, or if the
    /// instance has been dropped.
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty (the C++ `CHECK`).
    pub fn find(&self, account_id: &AccountId) -> Option<Rc<S>> {
        assert!(!account_id.empty());
        self.service_map
            .iter()
            .find(|(id, _)| id == account_id)
            .and_then(|(_, service)| service.upgrade())
    }

    /// Registers `app_service` as the AppService of the user.
    /// `unregister` must be called later.
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty, or if the user is already registered
    /// (the C++ `CHECK`s).
    pub fn register(&mut self, account_id: &AccountId, app_service: &Rc<S>) {
        assert!(!account_id.empty());
        assert!(!self.service_map.iter().any(|(id, _)| id == account_id));
        self.service_map
            .push((account_id.clone(), Rc::downgrade(app_service)));
    }

    /// Unregisters the AppService instance of the user.
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty, or if the user is not registered (the
    /// C++ `CHECK`s).
    pub fn unregister(&mut self, account_id: &AccountId) {
        assert!(!account_id.empty());
        let position = self.service_map.iter().position(|(id, _)| id == account_id);
        let Some(position) = position else {
            panic!("AppServiceRegistry::unregister: user is not registered");
        };
        self.service_map.remove(position);
    }
}

impl<S: ?Sized> Default for AppServiceRegistry<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: ?Sized> Drop for AppServiceRegistry<S> {
    fn drop(&mut self) {
        INSTANCE_EXISTS.with(|exists| exists.set(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeAppService;

    fn user(email: &str) -> AccountId {
        AccountId::from_user_email(email)
    }

    #[test]
    fn register_find_and_unregister() {
        let mut registry = AppServiceRegistry::<FakeAppService>::new();
        let service = Rc::new(FakeAppService);
        let account = user("a@example.com");
        assert!(registry.find(&account).is_none());
        registry.register(&account, &service);
        let found = registry.find(&account);
        assert!(found.is_some_and(|found| Rc::ptr_eq(&found, &service)));
        assert!(registry.find(&user("b@example.com")).is_none());
        registry.unregister(&account);
        assert!(registry.find(&account).is_none());
    }

    #[test]
    fn dropped_service_is_not_found() {
        let mut registry = AppServiceRegistry::<FakeAppService>::new();
        let account = user("a@example.com");
        {
            let service = Rc::new(FakeAppService);
            registry.register(&account, &service);
        }
        assert!(registry.find(&account).is_none());
    }

    #[test]
    #[should_panic(expected = "already exists")]
    fn second_registry_on_same_thread_panics() {
        let _first = AppServiceRegistry::<FakeAppService>::new();
        let _second = AppServiceRegistry::<FakeAppService>::new();
    }

    #[test]
    #[should_panic]
    fn register_twice_panics() {
        let mut registry = AppServiceRegistry::<FakeAppService>::new();
        let service = Rc::new(FakeAppService);
        let account = user("a@example.com");
        registry.register(&account, &service);
        registry.register(&account, &service);
    }

    #[test]
    #[should_panic]
    fn unregister_unknown_user_panics() {
        let mut registry = AppServiceRegistry::<FakeAppService>::new();
        registry.unregister(&user("a@example.com"));
    }
}
