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
//!
//! The C++ singleton `AppServiceRegistry::Get()` is [`AppServiceRegistry::get`].
//! Its instance is kept in a thread-local slot, so it is per thread, not per
//! process: a registry made on one thread is not seen on another thread.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use components_user_manager_s1::account_id::AccountId;

/// The entries of one registry: the account of each user and its service.
type Entries<S> = RefCell<Vec<(AccountId, Weak<S>)>>;

thread_local! {
    // `g_instance` of the C++ file: at most one registry exists at a time. The
    // flag is per thread, because tests run on several threads.
    static INSTANCE_EXISTS: Cell<bool> = const { Cell::new(false) };
    // The entries of the registry of this thread, type-erased so that one
    // thread-local slot serves every service type. It holds a `Weak`, so it
    // does not keep the registry alive; it is cleared when the registry drops.
    static INSTANCE: RefCell<Option<Weak<dyn Any>>> = const { RefCell::new(None) };
}

/// Maintains the AppService instance of each user. `S` is the AppService type.
pub struct AppServiceRegistry<S: ?Sized> {
    // The C++ `std::map` is ordered by `AccountId`, which has no `Ord` here,
    // and nothing iterates the map, so a list is used.
    entries: Rc<Entries<S>>,
}

/// A handle to the registry of this thread, as returned by
/// [`AppServiceRegistry::get`]. It refers to the entries of the registry, so
/// it sees the registrations made through either of them.
pub struct AppServiceRegistryHandle<S: ?Sized> {
    entries: Rc<Entries<S>>,
}

fn find_in<S: ?Sized>(entries: &Entries<S>, account_id: &AccountId) -> Option<Rc<S>> {
    assert!(!account_id.empty());
    entries
        .borrow()
        .iter()
        .find(|(id, _)| id == account_id)
        .and_then(|(_, service)| service.upgrade())
}

fn register_in<S: ?Sized>(entries: &Entries<S>, account_id: &AccountId, app_service: &Rc<S>) {
    assert!(!account_id.empty());
    let mut entries = entries.borrow_mut();
    assert!(!entries.iter().any(|(id, _)| id == account_id));
    entries.push((account_id.clone(), Rc::downgrade(app_service)));
}

fn unregister_in<S: ?Sized>(entries: &Entries<S>, account_id: &AccountId) {
    assert!(!account_id.empty());
    let mut entries = entries.borrow_mut();
    let position = entries.iter().position(|(id, _)| id == account_id);
    let Some(position) = position else {
        panic!("AppServiceRegistry::unregister: user is not registered");
    };
    entries.remove(position);
}

impl<S: 'static + ?Sized> AppServiceRegistry<S> {
    /// Creates the registry, and makes it the registry of this thread.
    ///
    /// # Panics
    ///
    /// Panics if another registry is alive on this thread (the C++ `CHECK`).
    pub fn new() -> Self {
        INSTANCE_EXISTS.with(|exists| {
            assert!(!exists.get(), "AppServiceRegistry already exists");
            exists.set(true);
        });
        let entries: Rc<Entries<S>> = Rc::new(RefCell::new(Vec::new()));
        let weak: Weak<Entries<S>> = Rc::downgrade(&entries);
        let erased: Weak<dyn Any> = weak;
        INSTANCE.with(|slot| *slot.borrow_mut() = Some(erased));
        Self { entries }
    }

    /// Returns the registry of this thread (the C++ `AppServiceRegistry::Get`),
    /// or `None` if no registry is alive on this thread, or if it was made for
    /// another service type `S`.
    pub fn get() -> Option<AppServiceRegistryHandle<S>> {
        let erased =
            INSTANCE.with(|slot| slot.borrow().as_ref().and_then(|weak| weak.upgrade()))?;
        let entries = erased.downcast::<Entries<S>>().ok()?;
        Some(AppServiceRegistryHandle { entries })
    }
}

impl<S: ?Sized> AppServiceRegistry<S> {
    /// Returns the AppService instance for the user represented by
    /// `account_id`. Returns `None` if there is no instance, or if the
    /// instance has been dropped.
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty (the C++ `CHECK`).
    pub fn find(&self, account_id: &AccountId) -> Option<Rc<S>> {
        find_in(&self.entries, account_id)
    }

    /// Registers `app_service` as the AppService of the user.
    /// `unregister` must be called later.
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty, or if the user is already registered
    /// (the C++ `CHECK`s).
    pub fn register(&mut self, account_id: &AccountId, app_service: &Rc<S>) {
        register_in(&self.entries, account_id, app_service);
    }

    /// Unregisters the AppService instance of the user.
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty, or if the user is not registered (the
    /// C++ `CHECK`s).
    pub fn unregister(&mut self, account_id: &AccountId) {
        unregister_in(&self.entries, account_id);
    }
}

impl<S: ?Sized> AppServiceRegistryHandle<S> {
    /// Same as [`AppServiceRegistry::find`].
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty (the C++ `CHECK`).
    pub fn find(&self, account_id: &AccountId) -> Option<Rc<S>> {
        find_in(&self.entries, account_id)
    }

    /// Same as [`AppServiceRegistry::register`].
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty, or if the user is already registered.
    pub fn register(&self, account_id: &AccountId, app_service: &Rc<S>) {
        register_in(&self.entries, account_id, app_service);
    }

    /// Same as [`AppServiceRegistry::unregister`].
    ///
    /// # Panics
    ///
    /// Panics if `account_id` is empty, or if the user is not registered.
    pub fn unregister(&self, account_id: &AccountId) {
        unregister_in(&self.entries, account_id);
    }
}

impl<S: 'static + ?Sized> Default for AppServiceRegistry<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: ?Sized> Drop for AppServiceRegistry<S> {
    fn drop(&mut self) {
        // The registry is gone: its entries go, so handles that are still held
        // find nothing, and the slot of this thread is empty again.
        self.entries.borrow_mut().clear();
        INSTANCE.with(|slot| *slot.borrow_mut() = None);
        INSTANCE_EXISTS.with(|exists| exists.set(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeAppService;

    struct OtherAppService;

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

    #[test]
    fn get_is_none_without_a_registry() {
        assert!(AppServiceRegistry::<FakeAppService>::get().is_none());
    }

    #[test]
    fn get_finds_the_registered_instance() {
        let mut registry = AppServiceRegistry::<FakeAppService>::new();
        let service = Rc::new(FakeAppService);
        let account = user("a@example.com");
        registry.register(&account, &service);
        let handle = AppServiceRegistry::<FakeAppService>::get();
        let found = handle.and_then(|handle| handle.find(&account));
        assert!(found.is_some_and(|found| Rc::ptr_eq(&found, &service)));
    }

    #[test]
    fn registration_through_get_is_seen_by_the_registry() {
        let registry = AppServiceRegistry::<FakeAppService>::new();
        let service = Rc::new(FakeAppService);
        let account = user("a@example.com");
        let Some(handle) = AppServiceRegistry::<FakeAppService>::get() else {
            panic!("the registry of this thread must be found");
        };
        handle.register(&account, &service);
        assert!(registry
            .find(&account)
            .is_some_and(|found| Rc::ptr_eq(&found, &service)));
        handle.unregister(&account);
        assert!(registry.find(&account).is_none());
    }

    #[test]
    fn get_is_none_after_drop() {
        let mut registry = AppServiceRegistry::<FakeAppService>::new();
        let account = user("a@example.com");
        let service = Rc::new(FakeAppService);
        registry.register(&account, &service);
        let handle = AppServiceRegistry::<FakeAppService>::get();
        drop(registry);
        assert!(AppServiceRegistry::<FakeAppService>::get().is_none());
        // A handle that is still held sees no registrations any more.
        assert!(handle.and_then(|handle| handle.find(&account)).is_none());
    }

    #[test]
    fn get_is_none_for_another_service_type() {
        let _registry = AppServiceRegistry::<FakeAppService>::new();
        assert!(AppServiceRegistry::<OtherAppService>::get().is_none());
        assert!(AppServiceRegistry::<FakeAppService>::get().is_some());
    }

    #[test]
    fn a_new_registry_can_be_made_after_drop() {
        let registry = AppServiceRegistry::<FakeAppService>::new();
        drop(registry);
        let registry = AppServiceRegistry::<FakeAppService>::new();
        assert!(AppServiceRegistry::<FakeAppService>::get().is_some());
        drop(registry);
    }
}
