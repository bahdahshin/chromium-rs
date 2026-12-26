// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/signin/identity_manager_provider.h` and `.cc`.
//!
//! `signin::IdentityManager` is not in any crate, so the provider is generic over
//! the type `M` that it returns.
//!
//! The C++ class is a process-wide singleton, which the constructor sets and the
//! destructor clears. Here that is [`IdentityManagerProviderSingleton`]: the
//! caller keeps one, for example in a `thread_local!`, and registers the provider
//! with it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_user_manager_s1::account_id::AccountId;

/// Finds the identity manager of the user with an account.
pub trait IdentityManagerProvider<M: ?Sized> {
    /// Returns the identity manager for the user of `account_id`, or `None` if
    /// there is none. The C++ header declares the result as a nullable pointer.
    fn find(&self, account_id: &AccountId) -> Option<&M>;
}

/// The process-wide [`IdentityManagerProvider`] of C++, as a slot for one
/// provider.
pub struct IdentityManagerProviderSingleton<M: ?Sized> {
    instance: RefCell<Option<Weak<dyn IdentityManagerProvider<M>>>>,
}

impl<M: ?Sized> Default for IdentityManagerProviderSingleton<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: ?Sized> IdentityManagerProviderSingleton<M> {
    /// An empty slot.
    pub fn new() -> Self {
        Self {
            instance: RefCell::new(None),
        }
    }

    /// The constructor of `IdentityManagerProvider`: makes `provider` the
    /// singleton.
    ///
    /// # Panics
    ///
    /// Panics if a provider is already registered, as the C++ `CHECK` does.
    pub fn register(&self, provider: &Rc<dyn IdentityManagerProvider<M>>) {
        assert!(
            self.current().is_none(),
            "an IdentityManagerProvider is already registered"
        );
        *self.instance.borrow_mut() = Some(Rc::downgrade(provider));
    }

    /// The destructor of `IdentityManagerProvider`: clears the singleton.
    ///
    /// # Panics
    ///
    /// Panics if `provider` is not the registered one, as the C++ `CHECK_EQ`
    /// does.
    pub fn unregister(&self, provider: &Rc<dyn IdentityManagerProvider<M>>) {
        let registered = self.current();
        assert!(
            registered
                .as_ref()
                .is_some_and(|p| std::ptr::addr_eq(Rc::as_ptr(p), Rc::as_ptr(provider))),
            "the IdentityManagerProvider being destroyed is not the registered one"
        );
        *self.instance.borrow_mut() = None;
    }

    /// `IdentityManagerProvider::Get()`: the registered provider.
    ///
    /// # Panics
    ///
    /// Panics if no provider is registered, or if the registered one has been
    /// dropped, as the C++ `CHECK_DEREF` does.
    pub fn get(&self) -> Rc<dyn IdentityManagerProvider<M>> {
        match self.current() {
            Some(provider) => provider,
            None => panic!("no IdentityManagerProvider is registered"),
        }
    }

    fn current(&self) -> Option<Rc<dyn IdentityManagerProvider<M>>> {
        self.instance.borrow().as_ref().and_then(Weak::upgrade)
    }
}
