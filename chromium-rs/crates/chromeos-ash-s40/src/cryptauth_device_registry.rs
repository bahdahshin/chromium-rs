// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_device_registry.{h,cc}`.
//!
//! The C++ class is abstract: its subclasses implement
//! `OnDeviceRegistryUpdated()`. Here that hook is a closure given to
//! [`CryptAuthDeviceRegistry::new`], which runs after every change.

use std::collections::BTreeMap;

use chromeos_ash_s37::cryptauth_logging::TimeFormatter;
use chromium_base::value::{Dict, Value};

use crate::cryptauth_device::{dict_debug_string, CryptAuthDevice};

/// `CryptAuthDeviceRegistry::InstanceIdToDeviceMap`. The keys are instance IDs,
/// which are bytes, and are ordered as `std::string` orders them.
pub type InstanceIdToDeviceMap = BTreeMap<Vec<u8>, CryptAuthDevice>;

/// `CryptAuthDeviceRegistry`.
pub struct CryptAuthDeviceRegistry {
    instance_id_to_device_map: InstanceIdToDeviceMap,
    on_device_registry_updated: Box<dyn FnMut()>,
}

impl CryptAuthDeviceRegistry {
    /// The constructor. `on_device_registry_updated` is the derived class's
    /// `OnDeviceRegistryUpdated()`.
    pub fn new(on_device_registry_updated: Box<dyn FnMut()>) -> Self {
        Self {
            instance_id_to_device_map: BTreeMap::new(),
            on_device_registry_updated,
        }
    }

    /// `instance_id_to_device_map()`.
    pub fn instance_id_to_device_map(&self) -> &InstanceIdToDeviceMap {
        &self.instance_id_to_device_map
    }

    /// `GetDevice()`: `None` if there is no device with that instance ID.
    pub fn get_device(&self, instance_id: &[u8]) -> Option<&CryptAuthDevice> {
        self.instance_id_to_device_map.get(instance_id)
    }

    /// `AddDevice()`: returns false if the same device is already there.
    pub fn add_device(&mut self, device: &CryptAuthDevice) -> bool {
        if let Some(existing_device) = self.get_device(device.instance_id()) {
            if device == existing_device {
                return false;
            }
        }
        self.instance_id_to_device_map
            .insert(device.instance_id().to_vec(), device.clone());
        (self.on_device_registry_updated)();
        true
    }

    /// `DeleteDevice()`: returns false if there is no such device.
    pub fn delete_device(&mut self, instance_id: &[u8]) -> bool {
        if !self.instance_id_to_device_map.contains_key(instance_id) {
            return false;
        }
        self.instance_id_to_device_map.remove(instance_id);
        (self.on_device_registry_updated)();
        true
    }

    /// `SetRegistry()`: replaces the whole map. Returns false if it is equal to
    /// the current map.
    pub fn set_registry(&mut self, instance_id_to_device_map: &InstanceIdToDeviceMap) -> bool {
        if self.instance_id_to_device_map == *instance_id_to_device_map {
            return false;
        }
        self.instance_id_to_device_map = instance_id_to_device_map.clone();
        (self.on_device_registry_updated)();
        true
    }

    /// `operator<<`: the readable dictionary as `DictValue::DebugString()`
    /// gives it, which is pretty-printed JSON.
    pub fn readable_json(&self, formatter: &dyn TimeFormatter) -> String {
        dict_debug_string(&self.as_readable_dictionary(formatter))
    }

    /// `AsReadableDictionary()`: one entry per device, keyed by
    /// "<device name> (ID: <instance ID>)". A key that is not UTF-8 is shown
    /// with U+FFFD replacement characters.
    pub fn as_readable_dictionary(&self, formatter: &dyn TimeFormatter) -> Dict {
        let mut dict = Dict::new();
        for device in self.instance_id_to_device_map.values() {
            let mut key = device.device_name.clone();
            key.extend_from_slice(b" (ID: ");
            key.extend_from_slice(device.instance_id());
            key.push(b')');
            dict.insert(
                String::from_utf8_lossy(&key).into_owned(),
                Value::Dict(device.as_readable_dictionary(formatter)),
            );
        }
        dict
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Time, TimeDelta};
    use std::cell::Cell;
    use std::rc::Rc;

    struct FixedFormatter;

    impl TimeFormatter for FixedFormatter {
        fn format_short_date_and_time_with_time_zone(&self, _time: Time) -> String {
            String::new()
        }
        fn format_duration_with_seconds_narrow(&self, _delta: TimeDelta) -> Option<String> {
            Some(String::new())
        }
    }

    fn device(instance_id: &[u8], name: &[u8]) -> CryptAuthDevice {
        let mut device = CryptAuthDevice::new(instance_id.to_vec());
        device.device_name = name.to_vec();
        device
    }

    fn registry_with_counter() -> (CryptAuthDeviceRegistry, Rc<Cell<u32>>) {
        let updates = Rc::new(Cell::new(0));
        let updates_for_hook = Rc::clone(&updates);
        let registry = CryptAuthDeviceRegistry::new(Box::new(move || {
            updates_for_hook.set(updates_for_hook.get() + 1);
        }));
        (registry, updates)
    }

    #[test]
    fn add_device_reports_changes_only() {
        let (mut registry, updates) = registry_with_counter();
        let a = device(b"a", b"Pixel");
        assert!(registry.add_device(&a));
        assert!(!registry.add_device(&a));
        assert_eq!(updates.get(), 1);
        let a_changed = device(b"a", b"Other");
        assert!(registry.add_device(&a_changed));
        assert_eq!(updates.get(), 2);
        assert_eq!(
            registry.get_device(b"a").map(|d| d.device_name.clone()),
            Some(b"Other".to_vec())
        );
    }

    #[test]
    fn delete_device_reports_missing() {
        let (mut registry, updates) = registry_with_counter();
        assert!(!registry.delete_device(b"missing"));
        assert_eq!(updates.get(), 0);
        registry.add_device(&device(b"a", b"Pixel"));
        assert!(registry.delete_device(b"a"));
        assert!(registry.get_device(b"a").is_none());
        assert_eq!(updates.get(), 2);
    }

    #[test]
    fn set_registry_compares_the_whole_map() {
        let (mut registry, updates) = registry_with_counter();
        let map: InstanceIdToDeviceMap = BTreeMap::from([(b"a".to_vec(), device(b"a", b"Pixel"))]);
        assert!(registry.set_registry(&map));
        assert!(!registry.set_registry(&map));
        assert_eq!(updates.get(), 1);
        assert_eq!(registry.instance_id_to_device_map().len(), 1);
    }

    #[test]
    fn readable_dictionary_keys() {
        let (mut registry, _updates) = registry_with_counter();
        registry.add_device(&device(b"id2", b"Phone"));
        let dict = registry.as_readable_dictionary(&FixedFormatter);
        assert!(dict.contains_key("Phone (ID: id2)"));
    }
}
