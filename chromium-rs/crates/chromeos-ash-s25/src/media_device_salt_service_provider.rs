// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/media_device_salt/media_device_salt_service_provider.{h,cc}`.
//!
//! The C++ class is a process-wide singleton whose constructor sets the
//! global instance and whose destructor clears it. Here the instance is a
//! thread-local slot, filled by [`register`]. The returned [`Registration`]
//! clears the slot when it is dropped, as the destructor does.
//!
//! `MediaDeviceSaltService` is in no crate. The class is generic over its type, through the
//! associated type [`MediaDeviceSaltServiceProvider::Model`].

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use components_user_manager_s1::account_id::AccountId;

/// `MediaDeviceSaltServiceProvider`: returns the MediaDeviceSaltService of an account, or `None` when there is none.
pub trait MediaDeviceSaltServiceProvider {
    /// The type of the model, which is in no crate.
    type Model: ?Sized;

    /// `Find`: the MediaDeviceSaltService associated with `account_id`, or `None`. The model
    /// is owned by the service infrastructure of the implementor.
    fn find(&self, account_id: &AccountId) -> Option<&Self::Model>;
}

thread_local! {
    /// `g_instance`: the registered provider of this thread.
    static INSTANCE: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// The registration of a provider. Dropping it clears the instance, as the
/// C++ destructor does.
pub struct Registration {
    registered: Rc<dyn Any>,
}

/// `MediaDeviceSaltServiceProvider::MediaDeviceSaltServiceProvider`: makes `provider` the instance of this thread.
///
/// # Panics
///
/// Panics when another provider is already registered on this thread, as
/// `CHECK(!g_instance)` does.
pub fn register<P: MediaDeviceSaltServiceProvider + 'static>(provider: Rc<P>) -> Registration {
    INSTANCE.with(|slot| {
        let mut slot = slot.borrow_mut();
        assert!(
            slot.is_none(),
            "a MediaDeviceSaltServiceProvider is already registered"
        );
        let registered: Rc<dyn Any> = provider;
        *slot = Some(registered.clone());
        Registration { registered }
    })
}

impl Drop for Registration {
    /// `MediaDeviceSaltServiceProvider::~MediaDeviceSaltServiceProvider`.
    ///
    /// # Panics
    ///
    /// Panics when the instance of this thread is not this registration, as
    /// `CHECK_EQ(g_instance, this)` does.
    fn drop(&mut self) {
        INSTANCE.with(|slot| {
            let mut slot = slot.borrow_mut();
            let is_this = slot
                .as_ref()
                .is_some_and(|current| Rc::ptr_eq(current, &self.registered));
            assert!(
                is_this,
                "the MediaDeviceSaltServiceProvider of this thread is not this one"
            );
            *slot = None;
        })
    }
}

/// `MediaDeviceSaltServiceProvider::Get`: the registered provider of this thread.
///
/// # Panics
///
/// Panics when no provider is registered, or when the registered provider is
/// not of type `P`, as `CHECK_DEREF` does.
pub fn get<P: MediaDeviceSaltServiceProvider + 'static>() -> Rc<P> {
    let registered = INSTANCE.with(|slot| slot.borrow().clone());
    let Some(registered) = registered else {
        panic!("no MediaDeviceSaltServiceProvider is registered");
    };
    match registered.downcast::<P>() {
        Ok(provider) => provider,
        Err(_) => panic!("the registered MediaDeviceSaltServiceProvider has another type"),
    }
}
