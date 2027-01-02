// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/common/quick_pair_browser_delegate.h` and `.cc`.
//!
//! The C++ class is an interface with one global instance and one test
//! instance. Its dependencies (image fetcher, preferences, the Quick Pair
//! mojom receiver) have no crate here, so they are associated types. The
//! global instance is a `QuickPairBrowserDelegateSlot`, which the owner keeps
//! in a `thread_local` or passes to the code that needs it.

use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use std::cell::RefCell;
use std::rc::Rc;
use url_s2::gurl::GURL;

/// `ash::quick_pair::QuickPairBrowserDelegate`.
pub trait QuickPairBrowserDelegate {
    /// `image_fetcher::ImageFetcher`.
    type ImageFetcher;
    /// `PrefService`.
    type PrefService;
    /// `mojo::PendingReceiver<mojom::QuickPairService>`.
    type ServiceReceiver;

    /// Returns the URL loader factory of the active user's profile.
    fn get_url_loader_factory(&self) -> Rc<dyn SharedURLLoaderFactory>;

    fn get_image_fetcher(&self) -> Box<Self::ImageFetcher>;

    /// Prefs of the active user. `None` where the C++ returns `nullptr`.
    fn get_active_pref_service(&self) -> Option<&Self::PrefService>;

    /// Starts the utility process which houses QuickPairService, and gives it
    /// the receiver.
    fn request_service(&self, receiver: Self::ServiceReceiver);

    fn companion_app_installed(&self, app_id: &str) -> bool;

    /// Launches the companion app. Its result is not returned.
    fn launch_companion_app(&self, app_id: &str);

    /// Opens the link in the Play store app. The caller has checked that
    /// `play_store_uri` is a valid Play Store URL.
    fn open_play_store_page(&self, play_store_uri: GURL);
}

/// Holds the global instance and the test instance of a delegate type `D`.
///
/// `set_instance` and `get` keep the C++ rules: the instance is set once and
/// reset once, and `get` prefers the test instance.
pub struct QuickPairBrowserDelegateSlot<D: ?Sized> {
    instance: RefCell<Option<Rc<D>>>,
    test_instance: RefCell<Option<Rc<D>>>,
}

impl<D: ?Sized> Default for QuickPairBrowserDelegateSlot<D> {
    fn default() -> Self {
        Self {
            instance: RefCell::new(None),
            test_instance: RefCell::new(None),
        }
    }
}

impl<D: ?Sized> QuickPairBrowserDelegateSlot<D> {
    pub fn new() -> Self {
        Self::default()
    }

    /// `QuickPairBrowserDelegate::Get()`. Returns the test instance if one is
    /// set. Otherwise returns the instance, or `None` when there is none.
    ///
    /// The C++ DCHECKs that an instance is set when there is no test instance.
    /// Debug builds panic in that case.
    pub fn get(&self) -> Option<Rc<D>> {
        if let Some(test) = self.test_instance.borrow().as_ref() {
            return Some(Rc::clone(test));
        }
        let instance = self.instance.borrow();
        debug_assert!(instance.is_some());
        instance.as_ref().map(Rc::clone)
    }

    /// `QuickPairBrowserDelegate::SetInstance()`. Sets an unset instance, or
    /// resets a set instance to `None`.
    ///
    /// The C++ DCHECKs that exactly one of the current and new value is set.
    /// Debug builds panic when that is not so.
    pub fn set_instance(&self, instance: Option<Rc<D>>) {
        // The old value is dropped after the borrow ends, because dropping a
        // delegate can run code that calls `get`.
        let old = {
            let mut current = self.instance.borrow_mut();
            debug_assert!(current.is_some() != instance.is_some());
            std::mem::replace(&mut *current, instance)
        };
        drop(old);
    }

    /// `QuickPairBrowserDelegate::SetInstanceForTesting()`.
    pub fn set_instance_for_testing(&self, instance: Option<Rc<D>>) {
        let old = std::mem::replace(&mut *self.test_instance.borrow_mut(), instance);
        drop(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_instance_wins_over_instance() {
        let slot: QuickPairBrowserDelegateSlot<String> = QuickPairBrowserDelegateSlot::new();
        slot.set_instance(Some(Rc::new("instance".to_owned())));
        assert_eq!(slot.get().as_deref().map(String::as_str), Some("instance"));
        slot.set_instance_for_testing(Some(Rc::new("test".to_owned())));
        assert_eq!(slot.get().as_deref().map(String::as_str), Some("test"));
        slot.set_instance_for_testing(None);
        slot.set_instance(None);
    }
}
