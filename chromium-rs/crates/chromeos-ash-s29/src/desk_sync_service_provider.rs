// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/desks_storage/desk_sync_service_provider.h`
//! and `.cc`: the process-wide provider of the `DeskSyncService` of a user.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_user_manager_s1::account_id::AccountId;

/// `desks_storage::DeskSyncService`. The class is in no crate of this port, so
/// only its name is here: the provider hands out references to it.
pub trait DeskSyncService {}

/// `ash::DeskSyncServiceProvider`. The implementation is in another slice.
pub trait DeskSyncServiceProvider {
    /// Returns the service of `account_id`, or `None` if none is available. The
    /// service is owned by the caller's infrastructure, not by the provider's user.
    fn find(&self, account_id: &AccountId) -> Option<&dyn DeskSyncService>;
}

thread_local! {
    /// `g_instance`. The C++ global is set by the constructor of the registration
    /// and cleared by its destructor. Here it is per thread and does not keep the
    /// provider alive.
    static INSTANCE: RefCell<Option<Weak<dyn DeskSyncServiceProvider>>> =
        const { RefCell::new(None) };
}

/// The registration of a [`DeskSyncServiceProvider`]: the C++ constructor and
/// destructor of `DeskSyncServiceProvider`. Keep it alive as long as the
/// provider is the one that [`get`] returns.
pub struct DeskSyncServiceProviderRegistration {
    provider: Weak<dyn DeskSyncServiceProvider>,
}

impl DeskSyncServiceProviderRegistration {
    /// `DeskSyncServiceProvider()`: `CHECK(!g_instance)`.
    ///
    /// # Panics
    ///
    /// Panics if another provider of this thread is registered.
    pub fn new(provider: &Rc<dyn DeskSyncServiceProvider>) -> Self {
        INSTANCE.with(|slot| {
            let mut slot = slot.borrow_mut();
            assert!(
                slot.as_ref().and_then(Weak::upgrade).is_none(),
                "a DeskSyncServiceProvider is already registered"
            );
            *slot = Some(Rc::downgrade(provider));
        });
        Self {
            provider: Rc::downgrade(provider),
        }
    }
}

impl Drop for DeskSyncServiceProviderRegistration {
    /// `~DeskSyncServiceProvider()`: `CHECK_EQ(g_instance, this)`.
    fn drop(&mut self) {
        INSTANCE.with(|slot| {
            let mut slot = slot.borrow_mut();
            let same = match slot.as_ref() {
                Some(current) => Weak::ptr_eq(current, &self.provider),
                None => false,
            };
            assert!(
                same,
                "the DeskSyncServiceProvider is not the registered one"
            );
            *slot = None;
        });
    }
}

/// `DeskSyncServiceProvider::Get()`: the registered provider of this thread.
///
/// # Panics
///
/// Panics if no provider is registered, as `CHECK_DEREF` does.
pub fn get() -> Rc<dyn DeskSyncServiceProvider> {
    INSTANCE
        .with(|slot| slot.borrow().as_ref().and_then(Weak::upgrade))
        .expect("no DeskSyncServiceProvider is registered")
}
