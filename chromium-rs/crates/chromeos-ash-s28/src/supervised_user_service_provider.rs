// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/supervised_user/supervised_user_service_provider.{h,cc}`.
//!
//! The C++ class is a process-wide singleton that the constructor registers and
//! the destructor unregisters. Here the singleton is per thread: [`register`],
//! [`unregister`] and [`get`] keep one provider of each thread, as the C++ `g_instance`
//! does for the UI thread. An owner that does not need the singleton can keep the
//! [`SupervisedUserServiceProviderSlot`] instead.
//!
//! The `SupervisedUserService` class is not in this source tree, so its type is the
//! associated type [`SupervisedUserServiceProvider::Service`].

use std::any::Any;
use std::cell::RefCell;

use components_user_manager_s1::account_id::AccountId;

/// `ash::SupervisedUserServiceProvider`: finds the supervised user service of an
/// account.
pub trait SupervisedUserServiceProvider {
    /// `supervised_user::SupervisedUserService`.
    type Service;

    /// `Find`: the service that is associated with `account_id`, or `None` if
    /// none is available. The provider owns the service, so the caller must not
    /// drop it.
    fn find(&mut self, account_id: &AccountId) -> Option<&mut Self::Service>;
}

thread_local! {
    /// `g_instance`: the provider of the thread, which is of the type that was registered.
    static INSTANCE: RefCell<Option<Box<dyn Any>>> = const { RefCell::new(None) };
}

/// `SupervisedUserServiceProvider()`: registers `provider` as the provider of the
/// thread. The C++ constructor CHECKs that there is no other provider. Here the
/// provider that would be second is returned, and the registered one is kept.
pub fn register<P: SupervisedUserServiceProvider + 'static>(provider: P) -> Result<(), P> {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        if instance.is_some() {
            return Err(provider);
        }
        *instance = Some(Box::new(provider));
        Ok(())
    })
}

/// `~SupervisedUserServiceProvider()`: removes the registered provider, which must
/// be of type `P`, and returns it. `None` is returned, and the registered provider
/// is kept, when there is no provider of type `P`. The C++ destructor CHECKs that
/// the provider is the registered one.
pub fn unregister<P: 'static>() -> Option<P> {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        match instance.take()?.downcast::<P>() {
            Ok(provider) => Some(*provider),
            Err(other) => {
                *instance = Some(other);
                None
            }
        }
    })
}

/// `SupervisedUserServiceProvider::Get()`: runs `f` with the registered provider of
/// type `P`. `None` is returned when no provider of type `P` is registered. The C++
/// code CHECKs that the provider exists.
///
/// # Panics
///
/// Panics when `f` calls [`register`], [`unregister`] or [`get`], since the provider
/// is borrowed while `f` runs.
pub fn get<P: SupervisedUserServiceProvider + 'static, R>(
    f: impl FnOnce(&mut P) -> R,
) -> Option<R> {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        let provider = instance.as_mut()?.downcast_mut::<P>()?;
        Some(f(provider))
    })
}

/// Holds one provider that the owner keeps, as the C++ `g_instance` does for the
/// process.
pub struct SupervisedUserServiceProviderSlot<P: SupervisedUserServiceProvider> {
    instance: Option<P>,
}

impl<P: SupervisedUserServiceProvider> Default for SupervisedUserServiceProviderSlot<P> {
    fn default() -> Self {
        Self { instance: None }
    }
}

impl<P: SupervisedUserServiceProvider> SupervisedUserServiceProviderSlot<P> {
    /// Registers `provider` as the one provider. The C++ constructor CHECKs that
    /// there is no other provider. Here the provider that would be second is
    /// returned, and the registered one is kept.
    pub fn register(&mut self, provider: P) -> Result<(), P> {
        if self.instance.is_some() {
            return Err(provider);
        }
        self.instance = Some(provider);
        Ok(())
    }

    /// Removes the registered provider, as the C++ destructor does. It returns
    /// the provider, or `None` when there is none.
    pub fn unregister(&mut self) -> Option<P> {
        self.instance.take()
    }

    /// `Get`: the registered provider. The C++ code CHECKs that it exists, and here
    /// `None` is returned instead.
    pub fn get(&mut self) -> Option<&mut P> {
        self.instance.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The account of the tests.
    fn test_account() -> AccountId {
        AccountId::from_user_email("user@example.com")
    }

    /// A provider whose service is a counter. It has a service only for the test
    /// account.
    struct CounterProvider {
        service: u32,
    }

    impl SupervisedUserServiceProvider for CounterProvider {
        type Service = u32;

        fn find(&mut self, account_id: &AccountId) -> Option<&mut u32> {
            if account_id.get_user_email() == "user@example.com" {
                Some(&mut self.service)
            } else {
                None
            }
        }
    }

    #[test]
    fn slot_keeps_the_first_provider() {
        let mut slot = SupervisedUserServiceProviderSlot::default();
        assert!(slot.register(CounterProvider { service: 1 }).is_ok());
        assert!(slot.register(CounterProvider { service: 2 }).is_err());
        assert_eq!(
            slot.get().and_then(|p| p.find(&test_account())).copied(),
            Some(1)
        );
        assert!(slot.unregister().is_some());
        assert!(slot.get().is_none());
    }

    #[test]
    fn thread_provider_is_registered_found_and_removed() {
        assert!(register(CounterProvider { service: 7 }).is_ok());
        // A second provider is refused, and the first one is kept.
        assert!(register(CounterProvider { service: 8 }).is_err());

        let found = get::<CounterProvider, _>(|provider| provider.find(&test_account()).copied());
        assert_eq!(found, Some(Some(7)));

        // The provider of another type is not removed.
        assert_eq!(unregister::<u8>(), None);
        assert!(get::<CounterProvider, _>(|_| ()).is_some());

        let removed = unregister::<CounterProvider>();
        assert_eq!(removed.map(|provider| provider.service), Some(7));
        assert!(get::<CounterProvider, _>(|_| ()).is_none());
    }
}
