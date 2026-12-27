// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The devices the adapter knows about, and the removal of devices that have
//! not been seen for a while.

use std::collections::{BTreeMap, HashMap};

use chromium_base::time::TimeDelta;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use crate::adapter::BluetoothAdapter;
use crate::platform::{AdapterDevice, Platform};

/// `BluetoothAdapter::timeoutSec`: a device that has not been seen for this
/// long is removed, unless it is paired, connected or connected over GATT.
pub const DEVICE_TIMEOUT: TimeDelta = TimeDelta::from_secs(180);

/// `BluetoothDevice::UUIDList`.
pub type UuidList = Vec<BluetoothUuid>;

/// `BluetoothDevice::ServiceDataMap`: the service data of an advertisement,
/// keyed by service UUID. The C++ map is unordered, so its order is not part of
/// the behaviour. `device-bluetooth-s4` has the same type, and cannot be used
/// here because it depends on this crate.
pub type ServiceDataMap = BTreeMap<BluetoothUuid, Vec<u8>>;

/// `BluetoothDevice::ManufacturerId`.
pub type ManufacturerId = u16;

/// `BluetoothDevice::ManufacturerData`.
pub type ManufacturerData = Vec<u8>;

/// `BluetoothDevice::ManufacturerDataMap`, keyed by manufacturer ID.
pub type ManufacturerDataMap = BTreeMap<ManufacturerId, ManufacturerData>;

/// `BluetoothDevice::BatteryType`, in the C++ order. The `BatteryInfo` map
/// of `device-bluetooth-s4` uses the same values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BatteryType {
    /// Used for devices who have a single battery.
    #[default]
    Default,
    /// The left bud on a True Wireless device.
    LeftBudTrueWireless,
    /// The right bud on a True Wireless device.
    RightBudTrueWireless,
    /// The True Wireless device case.
    CaseTrueWireless,
}

/// `BluetoothDevice::AddressType`, in the C++ order. `ConnectDevice` takes it
/// as an optional value, and an unset option is `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AddressType {
    #[default]
    Unknown,
    Public,
    Random,
}

impl<P: Platform> BluetoothAdapter<P> {
    /// `GetDevices()`. The order is not defined, as in C++.
    pub fn get_devices(&self) -> Vec<&P::Device> {
        self.devices.values().collect()
    }

    /// `GetDevice(address)`. The address is canonicalised first, so any valid
    /// spelling of it finds the device. An invalid address finds nothing.
    pub fn get_device(&self, address: &str) -> Option<&P::Device> {
        let canonical = P::canonicalize_address(address);
        if canonical.is_empty() {
            return None;
        }
        self.devices.get(&canonical)
    }

    /// `DeleteDeviceForTesting()`. The address is not canonicalised, as in C++.
    pub fn delete_device_for_testing(&mut self, address: &str) {
        self.devices.remove(address);
    }

    /// `ClearAllDevices()`: removes every device, and tells the observers about
    /// each one. The map is empty while the observers run, so they see no devices.
    pub fn clear_all_devices(&mut self) {
        let removed: HashMap<String, P::Device> = std::mem::take(&mut self.devices);
        for device in removed.values() {
            self.notify_device_removed(device);
        }
    }

    /// `RemoveTimedOutDevices()`. Only for platforms that are not told when a
    /// device is lost. A device is removed when it is not paired, not connected
    /// and not connected over GATT, and it was last updated more than
    /// [`DEVICE_TIMEOUT`] ago.
    pub fn remove_timed_out_devices(&mut self) {
        let now = self.clock.now();

        // Decide on every device before removing any, so that the removals do not
        // change which devices are checked.
        let expired: Vec<String> = self
            .devices
            .iter()
            .filter(|(_, device)| {
                if device.is_paired() || device.is_connected() || device.is_gatt_connected() {
                    return false;
                }
                let last_update_time = device.last_update_time();
                (now - last_update_time) > DEVICE_TIMEOUT
            })
            .map(|(address, _)| address.clone())
            .collect();

        for address in expired {
            if let Some(removed_device) = self.devices.remove(&address) {
                self.notify_device_removed(&removed_device);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::{Clock, TimeDelta};
    use std::rc::Rc;

    use super::*;
    use crate::platform::Observer;
    use crate::testing::{harness, FakeDevice, FakeObserver};

    const ADDRESS: &str = "AA:BB:CC:DD:EE:FF";

    fn insert(adapter: &mut BluetoothAdapter<crate::testing::FakePlatform>, device: FakeDevice) {
        let key = device.address.clone();
        adapter.devices.insert(key, device);
    }

    #[test]
    fn get_device_canonicalizes_the_address() {
        let mut h = harness();
        let now = h.clock.now();
        insert(&mut h.adapter, FakeDevice::new(ADDRESS, now));
        assert!(h.adapter.get_device("aa:bb:cc:dd:ee:ff").is_some());
        assert!(h.adapter.get_device(ADDRESS).is_some());
        assert!(h.adapter.get_device("not an address").is_none());
        assert!(h.adapter.get_device("").is_none());
    }

    #[test]
    fn delete_device_does_not_canonicalize() {
        // DeleteDeviceForTesting uses the address as it is given.
        let mut h = harness();
        let now = h.clock.now();
        insert(&mut h.adapter, FakeDevice::new(ADDRESS, now));
        h.adapter.delete_device_for_testing("aa:bb:cc:dd:ee:ff");
        assert_eq!(h.adapter.get_devices().len(), 1);
        h.adapter.delete_device_for_testing(ADDRESS);
        assert!(h.adapter.get_devices().is_empty());
    }

    #[test]
    fn remove_timed_out_devices_keeps_recent_and_connected_devices() {
        let mut h = harness();
        let now = h.clock.now();
        let observer = Rc::new(FakeObserver::default());
        h.adapter
            .add_observer(observer.clone() as Rc<dyn Observer<FakeDevice>>);

        let stale = now - DEVICE_TIMEOUT - TimeDelta::from_secs(1);
        // Stale and not paired, connected or GATT connected: removed.
        insert(&mut h.adapter, FakeDevice::new("00:00:00:00:00:01", stale));
        // Stale but paired: kept.
        let mut paired = FakeDevice::new("00:00:00:00:00:02", stale);
        paired.paired = true;
        insert(&mut h.adapter, paired);
        // Stale but connected over GATT: kept.
        let mut gatt = FakeDevice::new("00:00:00:00:00:03", stale);
        gatt.gatt_connected = true;
        insert(&mut h.adapter, gatt);
        // Exactly at the timeout is not expired.
        insert(
            &mut h.adapter,
            FakeDevice::new("00:00:00:00:00:04", now - DEVICE_TIMEOUT),
        );
        // Recent: kept.
        insert(&mut h.adapter, FakeDevice::new("00:00:00:00:00:05", now));

        h.adapter.remove_timed_out_devices();

        assert!(h.adapter.get_device("00:00:00:00:00:01").is_none());
        assert!(h.adapter.get_device("00:00:00:00:00:02").is_some());
        assert!(h.adapter.get_device("00:00:00:00:00:03").is_some());
        assert!(h.adapter.get_device("00:00:00:00:00:04").is_some());
        assert!(h.adapter.get_device("00:00:00:00:00:05").is_some());
        assert_eq!(
            *observer.events.borrow(),
            vec!["removed:00:00:00:00:00:01".to_string()]
        );
    }

    #[test]
    fn clear_all_devices_notifies_each_device() {
        let mut h = harness();
        let now = h.clock.now();
        let observer = Rc::new(FakeObserver::default());
        h.adapter
            .add_observer(observer.clone() as Rc<dyn Observer<FakeDevice>>);
        insert(&mut h.adapter, FakeDevice::new("00:00:00:00:00:01", now));
        insert(&mut h.adapter, FakeDevice::new("00:00:00:00:00:02", now));

        h.adapter.clear_all_devices();

        assert!(h.adapter.get_devices().is_empty());
        let mut events = observer.events.borrow().clone();
        events.sort();
        assert_eq!(
            events,
            vec![
                "removed:00:00:00:00:00:01".to_string(),
                "removed:00:00:00:00:00:02".to_string()
            ]
        );
    }

    #[test]
    fn timeout_uses_the_adapter_clock() {
        // The timeout is measured from the clock, so moving the clock forward
        // expires the device.
        let mut h = harness();
        let now = h.clock.now();
        insert(&mut h.adapter, FakeDevice::new(ADDRESS, now));
        h.adapter.remove_timed_out_devices();
        assert!(h.adapter.get_device(ADDRESS).is_some());
        h.clock.advance(DEVICE_TIMEOUT + TimeDelta::from_micros(1));
        h.adapter.remove_timed_out_devices();
        assert!(h.adapter.get_device(ADDRESS).is_none());
    }
}
