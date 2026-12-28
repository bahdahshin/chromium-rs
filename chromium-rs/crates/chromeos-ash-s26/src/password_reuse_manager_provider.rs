// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/password_manager/password_reuse_manager_provider.{h,cc}`.
//!
//! The C++ class is abstract, with one pure virtual method, so it is a trait.
//! The C++ process-wide singleton is a thread-local slot that holds a `Weak`
//! reference. The C++ constructor registers the object; in Rust the owner
//! calls [`PasswordReuseManagerProvider::register`] and keeps the returned
//! [`Registration`], whose drop unregisters it, as the C++ destructor does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_password_manager_s6::password_reuse_manager::PasswordReuseManager;
use components_user_manager_s1::account_id::AccountId;

/// `ash::PasswordReuseManagerProvider`.
pub trait PasswordReuseManagerProvider {
    /// `Find`: the manager of `account_id`, or `None` if there is none. The
    /// manager is owned elsewhere.
    fn find(&self, account_id: &AccountId) -> Option<&dyn PasswordReuseManager>;
}

type Slot = Weak<RefCell<dyn PasswordReuseManagerProvider>>;

thread_local! {
    /// `g_instance`. Per thread, since the C++ runs on the UI thread only.
    static INSTANCE: RefCell<Option<Slot>> = const { RefCell::new(None) };
}

/// Keeps a provider registered. Dropping it unregisters the provider, as the
/// C++ destructor does.
#[must_use]
pub struct Registration {
    provider: Slot,
}

impl Registration {
    /// The C++ constructor: makes `provider` the singleton returned by [`get`].
    ///
    /// # Panics
    ///
    /// Panics if another provider is registered on this thread (`CHECK(!g_instance)`).
    pub fn new(provider: &Rc<RefCell<dyn PasswordReuseManagerProvider>>) -> Self {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            assert!(
                instance.as_ref().is_none_or(|old| old.upgrade().is_none()),
                "a PasswordReuseManagerProvider is already registered"
            );
            let slot = Rc::downgrade(provider);
            *instance = Some(slot.clone());
            Self { provider: slot }
        })
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            // `CHECK_EQ(g_instance, this)`.
            assert!(
                instance
                    .as_ref()
                    .is_some_and(|current| Weak::ptr_eq(current, &self.provider)),
                "the registered PasswordReuseManagerProvider is not this one"
            );
            *instance = None;
        });
    }
}

/// `PasswordReuseManagerProvider::Get`: the registered singleton.
///
/// # Panics
///
/// Panics if no provider is registered (`CHECK_DEREF(g_instance)`).
pub fn get() -> Rc<RefCell<dyn PasswordReuseManagerProvider>> {
    INSTANCE
        .with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
        .expect("no PasswordReuseManagerProvider is registered")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeProvider;

    impl PasswordReuseManagerProvider for FakeProvider {
        fn find(&self, _account_id: &AccountId) -> Option<&dyn PasswordReuseManager> {
            None
        }
    }

    #[test]
    fn get_returns_the_registered_provider_until_it_is_unregistered() {
        let provider: Rc<RefCell<dyn PasswordReuseManagerProvider>> =
            Rc::new(RefCell::new(FakeProvider));
        let registration = Registration::new(&provider);
        assert!(Rc::ptr_eq(&get(), &provider));
        drop(registration);
        assert!(INSTANCE.with(|instance| instance.borrow().is_none()));
    }

    #[test]
    #[should_panic(expected = "no PasswordReuseManagerProvider is registered")]
    fn get_without_a_provider_panics() {
        let _ = get();
    }

    #[test]
    #[should_panic(expected = "already registered")]
    fn a_second_registration_panics() {
        let provider: Rc<RefCell<dyn PasswordReuseManagerProvider>> =
            Rc::new(RefCell::new(FakeProvider));
        let _first = Registration::new(&provider);
        let _second = Registration::new(&provider);
    }
}
