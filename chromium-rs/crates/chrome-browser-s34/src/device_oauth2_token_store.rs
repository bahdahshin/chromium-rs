// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/device_identity/device_oauth2_token_store.h`: the
//! interface of the encrypted storage for the device's robot GAIA account.
//!
//! The header has no implementation here. Its observer and the observer slot
//! of the C++ class (`SetObserver` and `observer()`) are [`ObserverSlot`]. The
//! observer is held weakly, as the C++ holds a raw pointer that the owner
//! resets.

use std::rc::{Rc, Weak};

use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// `DeviceOAuth2TokenStore::Observer`: implemented by the service that is told
/// about changes of the token storage.
pub trait Observer {
    /// Called when the refresh token becomes available, at which point it is
    /// returned by a call to `get_refresh_token`.
    fn on_refresh_token_available(&self);
}

/// `DeviceOAuth2TokenStore::StatusCallback`: `OnceCallback<void(bool)>`.
pub type StatusCallback = Box<dyn FnOnce(bool)>;

/// `DeviceOAuth2TokenStore::InitCallback`: `OnceCallback<void(bool, bool)>`. The
/// first argument is the init result, the second is whether the calling service
/// must validate the token before it uses it.
pub type InitCallback = Box<dyn FnOnce(bool, bool)>;

/// `DeviceOAuth2TokenStore::TrustedAccountIdCallback`:
/// `RepeatingCallback<void(bool)>`. The argument is whether the store was able to
/// prepare a trusted account ID.
pub type TrustedAccountIdCallback = Box<dyn FnMut(bool)>;

/// The observer of a store: `DeviceOAuth2TokenStore::SetObserver` and
/// `observer()`. It does not keep the observer alive.
#[derive(Default)]
pub struct ObserverSlot {
    observer: Option<Weak<dyn Observer>>,
}

impl ObserverSlot {
    /// `SetObserver`. `None` clears the observer.
    pub fn set_observer(&mut self, observer: Option<&Rc<dyn Observer>>) {
        self.observer = observer.map(Rc::downgrade);
    }

    /// `observer()`: the observer, if it is set and still alive.
    pub fn observer(&self) -> Option<Rc<dyn Observer>> {
        self.observer.as_ref().and_then(Weak::upgrade)
    }
}

/// `DeviceOAuth2TokenStore`: an encrypted storage facility for the device's robot
/// GAIA account.
pub trait DeviceOAuth2TokenStore {
    /// Initializes this storage object and performs the setup needed to store,
    /// load, encrypt and decrypt the relevant data. Calls `callback` when done.
    fn init(&mut self, callback: InitCallback);

    /// Returns the current service account ID for this device.
    fn get_account_id(&self) -> CoreAccountId;

    /// Returns the current refresh token for the account ID of the device. This
    /// is empty if the token is not yet ready or if there was an error during
    /// initialization. The token is bytes, as the C++ `std::string` is.
    fn get_refresh_token(&self) -> Vec<u8>;

    /// Persists the given refresh token on the device. Overwrites any previous
    /// value. Should only be called during initial device setup. Signals the
    /// result through `result_callback`.
    fn set_and_save_refresh_token(&mut self, refresh_token: &[u8], result_callback: StatusCallback);

    /// Requests that this store prepare its underlying storage to be queried for
    /// a trusted account ID. This does not change the state of this object or
    /// the stored token. Invokes `callback` when the operation completes.
    fn prepare_trusted_account_id(&mut self, callback: TrustedAccountIdCallback);

    /// Requests that this store persist the current service account's email.
    /// On ChromeOS the account email comes from CrosSettings, so this is never
    /// called there.
    fn set_account_email(&mut self, account_email: &str);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct CountingObserver {
        calls: Cell<u32>,
    }

    impl Observer for CountingObserver {
        fn on_refresh_token_available(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    #[test]
    fn observer_slot_is_empty_by_default() {
        let slot = ObserverSlot::default();
        assert!(slot.observer().is_none());
    }

    #[test]
    fn observer_slot_returns_the_observer_while_it_is_alive() {
        let mut slot = ObserverSlot::default();
        let observer: Rc<dyn Observer> = Rc::new(CountingObserver {
            calls: Cell::new(0),
        });
        slot.set_observer(Some(&observer));
        let Some(found) = slot.observer() else {
            panic!("observer should be set");
        };
        found.on_refresh_token_available();
        assert!(Rc::ptr_eq(&found, &observer));
    }

    #[test]
    fn observer_slot_does_not_keep_the_observer_alive() {
        let mut slot = ObserverSlot::default();
        let observer: Rc<dyn Observer> = Rc::new(CountingObserver {
            calls: Cell::new(0),
        });
        slot.set_observer(Some(&observer));
        drop(observer);
        assert!(slot.observer().is_none());
    }

    #[test]
    fn observer_slot_clears_with_none() {
        let mut slot = ObserverSlot::default();
        let observer: Rc<dyn Observer> = Rc::new(CountingObserver {
            calls: Cell::new(0),
        });
        slot.set_observer(Some(&observer));
        slot.set_observer(None);
        assert!(slot.observer().is_none());
    }
}
