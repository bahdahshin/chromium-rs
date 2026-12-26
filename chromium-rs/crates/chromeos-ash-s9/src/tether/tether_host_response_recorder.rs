// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/tether_host_response_recorder.h`
//! and `.cc`.
//!
//! Keeps the device IDs of the hosts that answered the last requests, most
//! recent first, in the user's preferences.

use chromeos_ash_s8::tether::pref_names::{
    MOST_RECENT_CONNECT_TETHERING_RESPONDER_IDS, MOST_RECENT_TETHER_AVAILABLILITY_RESPONDER_IDS,
};
use chromium_base::observers::ObserverList;
use chromium_base::value::{List, Value};
use components_prefs_s2::pref_registry_syncable::{PrefRegistrySyncable, SYNCABLE_OS_PREF};
use components_prefs_s2::pref_service::PrefService;
use std::rc::Rc;

/// `TetherHostResponseRecorder::Observer`.
pub trait Observer {
    fn on_previously_connected_host_ids_changed(&self);
}

/// Records the responses of the tether hosts. The preferences are borrowed, as
/// the C++ keeps a raw pointer to them.
pub struct TetherHostResponseRecorder<'a> {
    pref_service: &'a PrefService,
    observer_list: ObserverList<dyn Observer>,
}

impl<'a> TetherHostResponseRecorder<'a> {
    /// Registers the preferences that this class uses.
    pub fn register_prefs(registry: &PrefRegistrySyncable) {
        registry.register_list_pref(
            MOST_RECENT_TETHER_AVAILABLILITY_RESPONDER_IDS,
            SYNCABLE_OS_PREF,
        );
        registry.register_list_pref(
            MOST_RECENT_CONNECT_TETHERING_RESPONDER_IDS,
            SYNCABLE_OS_PREF,
        );
    }

    pub fn new(pref_service: &'a PrefService) -> Self {
        TetherHostResponseRecorder {
            pref_service,
            observer_list: ObserverList::default(),
        }
    }

    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.remove(observer);
    }

    pub fn record_successful_tether_availability_response(&self, device_id: &str) {
        self.add_recent_response(device_id, MOST_RECENT_TETHER_AVAILABLILITY_RESPONDER_IDS);
    }

    pub fn get_previously_available_host_ids(&self) -> Vec<String> {
        self.get_device_ids_for_pref(MOST_RECENT_TETHER_AVAILABLILITY_RESPONDER_IDS)
    }

    pub fn record_successful_connect_tethering_response(&self, device_id: &str) {
        if self.add_recent_response(device_id, MOST_RECENT_CONNECT_TETHERING_RESPONDER_IDS) {
            self.notify_observers_previously_connected_host_ids_changed();
        }
    }

    pub fn get_previously_connected_host_ids(&self) -> Vec<String> {
        self.get_device_ids_for_pref(MOST_RECENT_CONNECT_TETHERING_RESPONDER_IDS)
    }

    fn notify_observers_previously_connected_host_ids_changed(&self) {
        self.observer_list
            .notify(|observer| observer.on_previously_connected_host_ids_changed());
    }

    /// Moves `device_id` to the front of the list. Returns false if it was
    /// already first, and the list is not changed then.
    fn add_recent_response(&self, device_id: &str, pref_name: &str) -> bool {
        let ids_list = self.pref_service.get_list(pref_name);
        // A first entry that is not a string counts as the empty string, as in
        // the C++.
        let first_device_id_in_list = ids_list.first().and_then(Value::as_str).unwrap_or("");
        if device_id == first_device_id_in_list {
            return false;
        }

        // EraseValue() removes every entry equal to the value. It works on a
        // copy, and inserts at the front.
        let device_id_value = Value::String(device_id.to_string());
        let mut updated_ids: List = ids_list
            .into_iter()
            .filter(|entry| *entry != device_id_value)
            .collect();
        updated_ids.insert(0, device_id_value);
        self.pref_service.set_list(pref_name, updated_ids);
        true
    }

    fn get_device_ids_for_pref(&self, pref_name: &str) -> Vec<String> {
        self.pref_service
            .get_list(pref_name)
            .iter()
            .filter_map(|entry| entry.as_str().map(str::to_string))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};

    use super::*;
    use crate::test_util::make_service;

    #[derive(Default)]
    struct TestObserver {
        num_callbacks: Cell<u32>,
    }

    impl Observer for TestObserver {
        fn on_previously_connected_host_ids_changed(&self) {
            self.num_callbacks.set(self.num_callbacks.get() + 1);
        }
    }

    /// The service of the C++ fixture: both list prefs are registered as
    /// syncable OS prefs.
    fn make_pref_service() -> Rc<PrefService> {
        make_service(|registry: &PrefRegistry| {
            for name in [
                MOST_RECENT_TETHER_AVAILABLILITY_RESPONDER_IDS,
                MOST_RECENT_CONNECT_TETHERING_RESPONDER_IDS,
            ] {
                registry.register_preference(
                    name,
                    Value::List(List::new()),
                    SYNCABLE_OS_PREF,
                    RegisteredPrefType::Other,
                );
            }
        })
    }

    #[test]
    fn test_tether_availability_responses() {
        let pref_service = make_pref_service();
        let recorder = TetherHostResponseRecorder::new(&pref_service);
        let test_observer = Rc::new(TestObserver::default());
        let observer: Rc<dyn Observer> = test_observer.clone();
        recorder.add_observer(&observer);

        let number_of_responses = 10;
        for i in 0..number_of_responses {
            recorder.record_successful_tether_availability_response(&i.to_string());
        }

        // The most recent response is first.
        let expected: Vec<String> = (0..number_of_responses)
            .rev()
            .map(|i| i.to_string())
            .collect();
        assert_eq!(expected, recorder.get_previously_available_host_ids());
        assert_eq!(0, test_observer.num_callbacks.get());
    }

    #[test]
    fn test_connect_tethering_responses() {
        let pref_service = make_pref_service();
        let recorder = TetherHostResponseRecorder::new(&pref_service);
        let test_observer = Rc::new(TestObserver::default());
        let observer: Rc<dyn Observer> = test_observer.clone();
        recorder.add_observer(&observer);

        let number_of_responses = 10;
        for i in 0..number_of_responses {
            recorder.record_successful_connect_tethering_response(&i.to_string());
        }

        let expected: Vec<String> = (0..number_of_responses)
            .rev()
            .map(|i| i.to_string())
            .collect();
        assert_eq!(expected, recorder.get_previously_connected_host_ids());
        assert_eq!(10, test_observer.num_callbacks.get());
    }

    #[test]
    fn test_repeated_first_response_is_not_recorded_again() {
        let pref_service = make_pref_service();
        let recorder = TetherHostResponseRecorder::new(&pref_service);
        let test_observer = Rc::new(TestObserver::default());
        let observer: Rc<dyn Observer> = test_observer.clone();
        recorder.add_observer(&observer);

        recorder.record_successful_connect_tethering_response("a");
        recorder.record_successful_connect_tethering_response("a");
        assert_eq!(1, test_observer.num_callbacks.get());

        recorder.record_successful_connect_tethering_response("b");
        recorder.record_successful_connect_tethering_response("a");
        assert_eq!(
            vec!["a".to_string(), "b".to_string()],
            recorder.get_previously_connected_host_ids()
        );
        assert_eq!(3, test_observer.num_callbacks.get());
    }
}
