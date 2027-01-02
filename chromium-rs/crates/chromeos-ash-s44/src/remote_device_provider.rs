// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/remote_device_provider.{h,cc}`.

use std::rc::Rc;

use chromeos_ash_s4::remote_device::RemoteDeviceList;
use chromium_base::observers::ObserverList;

/// `RemoteDeviceProvider::Observer`.
pub trait RemoteDeviceProviderObserver {
    /// Called when the list of synced devices changes. The default body is empty,
    /// as in the C++ class.
    fn on_sync_device_list_changed(&self) {}
}

/// `RemoteDeviceProvider`: generates and caches `RemoteDevice` objects when the
/// associated metadata has been synced, and updates this cache when a new sync
/// occurs.
pub trait RemoteDeviceProvider {
    /// Returns a list of all `RemoteDevice`s that have been synced.
    fn get_synced_devices(&self) -> &RemoteDeviceList;
}

/// The part of `RemoteDeviceProvider` that the class itself holds: its observers.
#[derive(Default)]
pub struct RemoteDeviceProviderBase {
    observers: ObserverList<dyn RemoteDeviceProviderObserver>,
}

impl RemoteDeviceProviderBase {
    /// `RemoteDeviceProvider::AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn RemoteDeviceProviderObserver>) {
        self.observers.add(observer);
    }

    /// `RemoteDeviceProvider::RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn RemoteDeviceProviderObserver>) {
        self.observers.remove(observer);
    }

    /// `NotifyObserversDeviceListChanged`.
    pub fn notify_observers_device_list_changed(&self) {
        self.observers
            .notify(|observer| observer.on_sync_device_list_changed());
    }
}
