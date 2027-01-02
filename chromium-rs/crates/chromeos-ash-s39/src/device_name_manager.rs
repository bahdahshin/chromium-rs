// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/device_name_manager.h` and
//! `.cc`: the interface that stores the nicknames of Bluetooth devices.

use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use components_prefs_s2::pref_service::PrefService;

/// `DeviceNameManager::kDeviceIdToNicknameMapPrefName`.
pub const DEVICE_ID_TO_NICKNAME_MAP_PREF_NAME: &str = "bluetooth.floss_device_id_to_nickname_map";

/// `DeviceNameManager::kDeviceIdToNicknameMapPrefNameLegacy`.
pub const DEVICE_ID_TO_NICKNAME_MAP_PREF_NAME_LEGACY: &str = "bluetooth.device_id_to_nickname_map";

/// `DeviceNameManager::Observer`.
pub trait DeviceNameObserver {
    /// Called when the nickname of the device `device_id` has changed to
    /// `nickname`. If `nickname` is `None`, the nickname was removed.
    fn on_device_nickname_changed(&self, device_id: &str, nickname: Option<&str>);
}

/// `bluetooth_config::DeviceNameManager`. Implementations keep their observers
/// in the list that [`Self::observers`] returns.
pub trait DeviceNameManager {
    /// The observers. Implementations store an [`ObserverList`] and return it.
    fn observers(&self) -> &ObserverList<dyn DeviceNameObserver>;

    /// Returns the nickname of the Bluetooth device `device_id`, or `None` if
    /// there is none.
    fn get_device_nickname(&self, device_id: &str) -> Option<String>;

    /// Sets the nickname of the Bluetooth device `device_id` for all users of
    /// the current device, if `nickname` is valid.
    fn set_device_nickname(&self, device_id: &str, nickname: &str);

    /// Removes the nickname of the Bluetooth device `device_id` for all users
    /// of the current device.
    fn remove_device_nickname(&self, device_id: &str);

    /// Sets the pref service used to store nicknames. The C++ keeps a raw
    /// pointer that the caller owns, so this keeps a `Weak` pointer.
    fn set_prefs(&self, local_state: Weak<PrefService>);

    fn add_observer(&self, observer: &Rc<dyn DeviceNameObserver>) {
        self.observers().add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn DeviceNameObserver>) {
        self.observers().remove(observer);
    }

    /// Notifies all observers that a nickname has changed. Implementations call
    /// this after they change a nickname.
    fn notify_device_nickname_changed(&self, device_id: &str, nickname: Option<&str>) {
        self.observers()
            .notify(|observer| observer.on_device_nickname_changed(device_id, nickname));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A manager that keeps the nicknames in a map.
    struct FakeNameManager {
        observers: ObserverList<dyn DeviceNameObserver>,
        nicknames: RefCell<std::collections::BTreeMap<String, String>>,
    }

    impl FakeNameManager {
        fn new() -> Self {
            Self {
                observers: ObserverList::default(),
                nicknames: RefCell::new(std::collections::BTreeMap::new()),
            }
        }
    }

    impl DeviceNameManager for FakeNameManager {
        fn observers(&self) -> &ObserverList<dyn DeviceNameObserver> {
            &self.observers
        }

        fn get_device_nickname(&self, device_id: &str) -> Option<String> {
            self.nicknames.borrow().get(device_id).cloned()
        }

        fn set_device_nickname(&self, device_id: &str, nickname: &str) {
            self.nicknames
                .borrow_mut()
                .insert(device_id.to_owned(), nickname.to_owned());
            self.notify_device_nickname_changed(device_id, Some(nickname));
        }

        fn remove_device_nickname(&self, device_id: &str) {
            self.nicknames.borrow_mut().remove(device_id);
            self.notify_device_nickname_changed(device_id, None);
        }

        fn set_prefs(&self, _local_state: Weak<PrefService>) {}
    }

    /// Records the notifications it gets.
    #[derive(Default)]
    struct RecordingObserver {
        events: RefCell<Vec<(String, Option<String>)>>,
    }

    impl DeviceNameObserver for RecordingObserver {
        fn on_device_nickname_changed(&self, device_id: &str, nickname: Option<&str>) {
            self.events
                .borrow_mut()
                .push((device_id.to_owned(), nickname.map(str::to_owned)));
        }
    }

    #[test]
    fn pref_names_match_the_chromium_names() {
        assert_eq!(
            DEVICE_ID_TO_NICKNAME_MAP_PREF_NAME,
            "bluetooth.floss_device_id_to_nickname_map"
        );
        assert_eq!(
            DEVICE_ID_TO_NICKNAME_MAP_PREF_NAME_LEGACY,
            "bluetooth.device_id_to_nickname_map"
        );
    }

    #[test]
    fn set_get_and_remove_nickname_notify_observers() {
        let manager = FakeNameManager::new();
        let observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn DeviceNameObserver> = observer.clone();
        manager.add_observer(&observer_dyn);

        manager.set_device_nickname("device", "nick");
        assert_eq!(
            manager.get_device_nickname("device").as_deref(),
            Some("nick")
        );
        manager.remove_device_nickname("device");
        assert_eq!(manager.get_device_nickname("device"), None);

        assert_eq!(
            *observer.events.borrow(),
            vec![
                ("device".to_owned(), Some("nick".to_owned())),
                ("device".to_owned(), None),
            ]
        );
    }

    #[test]
    fn removed_observer_gets_no_notification() {
        let manager = FakeNameManager::new();
        let observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn DeviceNameObserver> = observer.clone();
        manager.add_observer(&observer_dyn);
        manager.remove_observer(&observer_dyn);

        manager.set_device_nickname("device", "nick");

        assert!(observer.events.borrow().is_empty());
    }

    #[test]
    fn unknown_device_has_no_nickname() {
        let manager = FakeNameManager::new();
        assert_eq!(manager.get_device_nickname("missing"), None);
    }
}
