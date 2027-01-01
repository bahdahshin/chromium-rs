// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/discovered_devices_provider.{h,cc}`.
//!
//! The C++ base class holds the observer list and the notify method. Here
//! [`DiscoveredDevicesObservers`] holds them, and a provider keeps one.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_mojom::chromeos::ash::services::bluetooth_config::public::mojom::cros_bluetooth_config::BluetoothDeviceProperties;

/// Observer of the list of discovered devices.
pub trait DiscoveredDevicesProviderObserver {
    /// Invoked when the list of discovered devices has changed: a device was
    /// added or removed, or a property of a device in the list changed.
    fn on_discovered_devices_list_changed(&self);
}

/// Provides the list of Bluetooth devices found by discovery.
pub trait DiscoveredDevicesProvider {
    /// Returns the list of discovered devices.
    fn get_discovered_devices(&self) -> Vec<BluetoothDeviceProperties>;
}

/// The observer list of a discovered devices provider.
#[derive(Default)]
pub struct DiscoveredDevicesObservers {
    observers: ObserverList<dyn DiscoveredDevicesProviderObserver>,
}

impl DiscoveredDevicesObservers {
    /// Adds an observer. Observers are held weakly.
    pub fn add_observer(&self, observer: &Rc<dyn DiscoveredDevicesProviderObserver>) {
        self.observers.add(observer);
    }

    /// Removes an observer.
    pub fn remove_observer(&self, observer: &Rc<dyn DiscoveredDevicesProviderObserver>) {
        self.observers.remove(observer);
    }

    /// Tells every observer that the list of discovered devices changed, in
    /// the order they were added.
    pub fn notify_discovered_devices_list_changed(&self) {
        self.observers
            .notify(|observer| observer.on_discovered_devices_list_changed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Counter {
        calls: RefCell<u32>,
    }

    impl DiscoveredDevicesProviderObserver for Counter {
        fn on_discovered_devices_list_changed(&self) {
            *self.calls.borrow_mut() += 1;
        }
    }

    #[test]
    fn notify_calls_added_observers_until_removed() {
        let observers = DiscoveredDevicesObservers::default();
        let counter = Rc::new(Counter {
            calls: RefCell::new(0),
        });
        let observer: Rc<dyn DiscoveredDevicesProviderObserver> = counter.clone();
        observers.add_observer(&observer);
        observers.notify_discovered_devices_list_changed();
        assert_eq!(*counter.calls.borrow(), 1);
        observers.remove_observer(&observer);
        observers.notify_discovered_devices_list_changed();
        assert_eq!(*counter.calls.borrow(), 1);
    }
}
