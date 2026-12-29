// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/geolocation/wifi_data_provider_handle.h` and
//! `wifi_data_provider_handle.cc`.
//!
//! The C++ handle shares one `WifiDataProvider` by a weak pointer, and creates
//! it with a factory function when none is alive. Here the provider is a
//! [`WifiDataProviderInstance`]: the callback set of
//! `services_device_geolocation_2::wifi_data_provider::WifiDataCallbacks`,
//! and a scanner, the trait [`WifiDataProviderScanner`], which the platform
//! scanners implement.
//!
//! The C++ `DefaultFactoryFunction()` is defined in the platform backends, not
//! in this slice. Here no default factory is installed, so [`create_handle`]
//! returns `None` until a test or the platform sets one with
//! [`set_factory_for_testing`].

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use services_device_geolocation_2::wifi_data::WifiData;
use services_device_geolocation_2::wifi_data_provider::{
    WifiDataCallbacks, WifiDataUpdateCallback,
};

/// The scanner of a provider: the methods of `WifiDataProvider` that a
/// platform implements. They take `&self`, and the scanner keeps its state in
/// cells, so that no borrow of the scanner is held while the WLAN API runs.
/// The WLAN API may run its callback before `get_access_point_data` returns,
/// and then it may call into the handle.
pub trait WifiDataProviderScanner {
    /// `StartDataProvider()`. Callbacks get notified after this.
    fn start_data_provider(&self);
    /// `StopDataProvider()`.
    fn stop_data_provider(&self);
    /// `DelayedByPolicy()`.
    fn delayed_by_policy(&self) -> bool;
    /// `GetData()`: fills `data` and returns whether this is all the data.
    fn get_data(&self, data: &mut WifiData) -> bool;
    /// `ForceRescan()`.
    fn force_rescan(&self);
}

/// `WifiDataProvider`: the callback set and the scanner of one provider.
pub struct WifiDataProviderInstance {
    callbacks: WifiDataCallbacks,
    backend: Rc<dyn WifiDataProviderScanner>,
}

impl WifiDataProviderInstance {
    /// Builds a provider from a callback set and a scanner. The scanner
    /// should hold a clone of `callbacks`, so that it can run them.
    pub fn new(callbacks: WifiDataCallbacks, backend: Rc<dyn WifiDataProviderScanner>) -> Self {
        Self { callbacks, backend }
    }

    /// `WifiDataProvider::AddCallback()`.
    pub fn add_callback(&self, callback: &WifiDataUpdateCallback) {
        self.callbacks.add_callback(callback);
    }

    /// `WifiDataProvider::RemoveCallback()`.
    pub fn remove_callback(&self, callback: &WifiDataUpdateCallback) -> bool {
        self.callbacks.remove_callback(callback)
    }

    /// `WifiDataProvider::has_callbacks()`.
    pub fn has_callbacks(&self) -> bool {
        self.callbacks.has_callbacks()
    }

    /// `WifiDataProvider::StartDataProvider()`, which the backend implements.
    pub fn start_data_provider(&self) {
        self.backend.start_data_provider();
    }

    /// `WifiDataProvider::StopDataProvider()`.
    pub fn stop_data_provider(&self) {
        self.backend.stop_data_provider();
    }

    /// `WifiDataProvider::DelayedByPolicy()`.
    pub fn delayed_by_policy(&self) -> bool {
        self.backend.delayed_by_policy()
    }

    /// `WifiDataProvider::GetData()`.
    pub fn get_data(&self, data: &mut WifiData) -> bool {
        self.backend.get_data(data)
    }

    /// `WifiDataProvider::ForceRescan()`.
    pub fn force_rescan(&self) {
        self.backend.force_rescan();
    }
}

/// `WifiDataProviderHandle::ImplFactoryFunction`.
pub type ImplFactoryFunction = fn() -> Rc<WifiDataProviderInstance>;

thread_local! {
    /// `WifiDataProviderHandle::factory_function_`. Unset, as the platform
    /// default is not in this slice.
    static FACTORY_FUNCTION: Cell<Option<ImplFactoryFunction>> = const { Cell::new(None) };
    /// `GetProviderStorage()`: the weak pointer to the live provider.
    static PROVIDER_STORAGE: RefCell<Weak<WifiDataProviderInstance>> =
        const { RefCell::new(Weak::new()) };
}

/// `WifiDataProviderHandle::SetFactoryForTesting()`.
pub fn set_factory_for_testing(factory_function: ImplFactoryFunction) {
    FACTORY_FUNCTION.with(|factory| factory.set(Some(factory_function)));
}

/// `WifiDataProviderHandle::ResetFactoryForTesting()`. Also drops the stored
/// weak pointer to the provider.
pub fn reset_factory_for_testing() {
    FACTORY_FUNCTION.with(|factory| factory.set(None));
    PROVIDER_STORAGE.with(|storage| *storage.borrow_mut() = Weak::new());
}

/// `WifiDataProviderHandle::GetOrCreateProvider()`. Returns `None` when no
/// provider is alive and no factory is set (the C++ DCHECKs the factory).
fn get_or_create_provider() -> Option<Rc<WifiDataProviderInstance>> {
    if let Some(existing) = PROVIDER_STORAGE.with(|storage| storage.borrow().upgrade()) {
        return Some(existing);
    }
    let factory = FACTORY_FUNCTION.with(Cell::get)?;
    let created = factory();
    PROVIDER_STORAGE.with(|storage| *storage.borrow_mut() = Rc::downgrade(&created));
    Some(created)
}

/// A handle on the shared Wi-Fi data provider. Dropping it removes its
/// callback, and stops the provider when no callbacks are left.
pub struct WifiDataProviderHandle {
    impl_: Rc<WifiDataProviderInstance>,
    callback: WifiDataUpdateCallback,
}

impl WifiDataProviderHandle {
    /// `WifiDataProviderHandle::CreateHandle()`. Returns `None` when no
    /// provider can be created.
    pub fn create_handle(callback: WifiDataUpdateCallback) -> Option<Self> {
        let impl_ = get_or_create_provider()?;
        let need_to_start_provider = !impl_.has_callbacks();
        impl_.add_callback(&callback);
        let handle = Self { impl_, callback };
        if need_to_start_provider {
            handle.impl_.start_data_provider();
        }
        Some(handle)
    }

    /// `WifiDataProviderHandle::DelayedByPolicy()`.
    pub fn delayed_by_policy(&self) -> bool {
        self.impl_.delayed_by_policy()
    }

    /// `WifiDataProviderHandle::GetData()`.
    pub fn get_data(&self, data: &mut WifiData) -> bool {
        self.impl_.get_data(data)
    }

    /// `WifiDataProviderHandle::ForceRescan()`.
    pub fn force_rescan(&self) {
        self.impl_.force_rescan();
    }
}

impl Drop for WifiDataProviderHandle {
    fn drop(&mut self) {
        let removed = self.impl_.remove_callback(&self.callback);
        debug_assert!(removed, "the callback of the handle was not registered");
        if !self.impl_.has_callbacks() {
            self.impl_.stop_data_provider();
        }
    }
}
