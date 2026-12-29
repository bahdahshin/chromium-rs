// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/persistent_host_scan_cache_impl.h`
//! and `.cc`.
//!
//! The entries are kept in a list pref. Each list item is a dictionary with the
//! fields of a [`HostScanCacheEntry`].
//!
//! An item that fails to parse is skipped. If two entries have one GUID, the
//! first one wins, as `std::unordered_map::emplace` does.

use std::collections::{BTreeMap, HashMap, HashSet};

use chromeos_ash_s10::persistent_host_scan_cache::PersistentHostScanCache;
use chromeos_ash_s8::tether::pref_names::HOST_SCAN_CACHE;
use chromeos_ash_s9::tether::host_scan_cache::{HostScanCache, Observer};
use chromeos_ash_s9::tether::host_scan_cache_entry::{Builder, HostScanCacheEntry};
use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

const TETHER_NETWORK_GUID_KEY: &str = "tether_network_guid";
const DEVICE_NAME_KEY: &str = "device_name";
const CARRIER_KEY: &str = "carrier";
const BATTERY_PERCENTAGE_KEY: &str = "battery_percentage";
const SIGNAL_STRENGTH_KEY: &str = "signal_strength";
const SETUP_REQUIRED_KEY: &str = "setup_required";

/// `HostScanCacheEntryToDictionary()`.
fn host_scan_cache_entry_to_dictionary(entry: &HostScanCacheEntry) -> Dict {
    let mut dictionary = Dict::new();
    dictionary.insert(
        TETHER_NETWORK_GUID_KEY.to_string(),
        Value::String(entry.tether_network_guid.clone()),
    );
    dictionary.insert(
        DEVICE_NAME_KEY.to_string(),
        Value::String(entry.device_name.clone()),
    );
    dictionary.insert(
        CARRIER_KEY.to_string(),
        Value::String(entry.carrier.clone()),
    );
    dictionary.insert(
        BATTERY_PERCENTAGE_KEY.to_string(),
        Value::Int(entry.battery_percentage),
    );
    dictionary.insert(
        SIGNAL_STRENGTH_KEY.to_string(),
        Value::Int(entry.signal_strength),
    );
    dictionary.insert(
        SETUP_REQUIRED_KEY.to_string(),
        Value::Bool(entry.setup_required),
    );
    dictionary
}

/// `DictionaryToHostScanCacheEntry()`. Returns `None` if a field is missing,
/// has the wrong type, or is out of range.
fn dictionary_to_host_scan_cache_entry(dictionary: &Dict) -> Option<HostScanCacheEntry> {
    let string_field = |key: &str| dictionary.get(key).and_then(Value::as_str);
    let int_field = |key: &str| dictionary.get(key).and_then(Value::as_int);

    let tether_network_guid =
        string_field(TETHER_NETWORK_GUID_KEY).filter(|guid| !guid.is_empty())?;
    let device_name = string_field(DEVICE_NAME_KEY)?;
    let carrier = string_field(CARRIER_KEY)?;
    let battery_percentage = int_field(BATTERY_PERCENTAGE_KEY).filter(|v| (0..=100).contains(v))?;
    let signal_strength = int_field(SIGNAL_STRENGTH_KEY).filter(|v| (0..=100).contains(v))?;
    let setup_required = dictionary
        .get(SETUP_REQUIRED_KEY)
        .and_then(Value::as_bool)?;

    Some(
        Builder::new()
            .set_tether_network_guid(tether_network_guid)
            .set_device_name(device_name)
            .set_carrier(carrier)
            .set_battery_percentage(battery_percentage)
            .set_signal_strength(signal_strength)
            .set_setup_required(setup_required)
            .build(),
    )
}

/// `ash::tether::PersistentHostScanCacheImpl`.
pub struct PersistentHostScanCacheImpl<'a> {
    pref_service: &'a PrefService,
    observers: ObserverList<dyn Observer>,
}

impl<'a> PersistentHostScanCacheImpl<'a> {
    /// `RegisterPrefs()`: registers the list pref that the cache uses.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_list_pref(HOST_SCAN_CACHE, 0);
    }

    pub fn new(pref_service: &'a PrefService) -> Self {
        Self {
            pref_service,
            observers: ObserverList::default(),
        }
    }

    /// `StoreCacheEntriesToPrefs()`. The entries are written in the order of
    /// their GUIDs, so the stored list does not depend on the map order.
    fn store_cache_entries_to_prefs(&self, entries: &HashMap<String, HostScanCacheEntry>) {
        let sorted: BTreeMap<&String, &HostScanCacheEntry> = entries.iter().collect();
        let list: List = sorted
            .values()
            .map(|entry| Value::Dict(host_scan_cache_entry_to_dictionary(entry)))
            .collect();
        self.pref_service.set_list(HOST_SCAN_CACHE, list);
    }
}

impl HostScanCache for PersistentHostScanCacheImpl<'_> {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    /// `SetHostScanResult()`: replaces any entry with the same GUID.
    fn set_host_scan_result(&self, entry: &HostScanCacheEntry) {
        let mut entries = self.get_stored_cache_entries();
        entries.remove(&entry.tether_network_guid);
        entries.insert(entry.tether_network_guid.clone(), entry.clone());
        self.store_cache_entries_to_prefs(&entries);
    }

    fn exists_in_cache(&self, tether_network_guid: &str) -> bool {
        self.get_stored_cache_entries()
            .contains_key(tether_network_guid)
    }

    fn get_tether_guids_in_cache(&self) -> HashSet<String> {
        self.get_stored_cache_entries().into_keys().collect()
    }

    /// `DoesHostRequireSetup()`. A GUID that is not in the cache gives `false`.
    fn does_host_require_setup(&self, tether_network_guid: &str) -> bool {
        self.get_stored_cache_entries()
            .get(tether_network_guid)
            .is_some_and(|entry| entry.setup_required)
    }

    /// `RemoveHostScanResultImpl()`. The prefs are written only if an entry was
    /// removed.
    fn remove_host_scan_result_impl(&self, tether_network_guid: &str) -> bool {
        let mut entries = self.get_stored_cache_entries();
        let result_was_removed = entries.remove(tether_network_guid).is_some();
        if result_was_removed {
            self.store_cache_entries_to_prefs(&entries);
        }
        result_was_removed
    }
}

impl PersistentHostScanCache for PersistentHostScanCacheImpl<'_> {
    /// `GetStoredCacheEntries()`.
    fn get_stored_cache_entries(&self) -> HashMap<String, HostScanCacheEntry> {
        let cache_entry_list = self.pref_service.get_list(HOST_SCAN_CACHE);
        let mut entries = HashMap::new();
        for cache_entry_value in &cache_entry_list {
            let Some(dictionary) = cache_entry_value.as_dict() else {
                // All prefs stored in the list should be dictionaries. Others
                // are skipped.
                continue;
            };
            let Some(entry) = dictionary_to_host_scan_cache_entry(dictionary) else {
                continue;
            };
            // Only the first entry for a GUID is kept.
            entries
                .entry(entry.tether_network_guid.clone())
                .or_insert(entry);
        }
        entries
    }
}

#[cfg(test)]
mod tests {
    // persistent_host_scan_cache_impl_unittest.cc. The entries are those of
    // host_scan_test_util.cc, which is not in any crate.

    use std::collections::{HashMap, HashSet};
    use std::rc::Rc;

    use components_prefs_s1::pref_registry::PrefRegistry;

    use crate::test_prefs::{make_service, register};

    use super::*;

    const TETHER_GUIDS: [&str; 4] = [
        "kTetherGuid0",
        "kTetherGuid1",
        "kTetherGuid2",
        "kTetherGuid3",
    ];
    const TETHER_DEVICE_NAMES: [&str; 4] = [
        "kDeviceName0",
        "kDeviceName1",
        "kDeviceName2",
        "kDeviceName3",
    ];
    const TETHER_CARRIERS: [&str; 4] = [
        "kTetherCarrier0",
        "kTetherCarrier1",
        "kTetherCarrier2",
        "kTetherCarrier3",
    ];
    const TETHER_BATTERY_PERCENTAGES: [i32; 4] = [20, 40, 60, 80];
    const TETHER_SIGNAL_STRENGTHS: [i32; 4] = [25, 50, 75, 100];
    const TETHER_SETUP_REQUIRED: [bool; 4] = [true, false, true, false];

    fn test_entry(index: usize) -> HostScanCacheEntry {
        Builder::new()
            .set_tether_network_guid(TETHER_GUIDS[index])
            .set_device_name(TETHER_DEVICE_NAMES[index])
            .set_carrier(TETHER_CARRIERS[index])
            .set_battery_percentage(TETHER_BATTERY_PERCENTAGES[index])
            .set_signal_strength(TETHER_SIGNAL_STRENGTHS[index])
            .set_setup_required(TETHER_SETUP_REQUIRED[index])
            .build()
    }

    fn create_test_entries() -> HashMap<String, HostScanCacheEntry> {
        (0..4)
            .map(|index| (TETHER_GUIDS[index].to_string(), test_entry(index)))
            .collect()
    }

    /// The entry that changes the "setup required" field of entry 0.
    fn updated_entry_0() -> HostScanCacheEntry {
        Builder::new()
            .set_tether_network_guid(TETHER_GUIDS[0])
            .set_device_name(TETHER_DEVICE_NAMES[0])
            .set_carrier(TETHER_CARRIERS[1])
            .set_battery_percentage(TETHER_BATTERY_PERCENTAGES[1])
            .set_signal_strength(TETHER_SIGNAL_STRENGTHS[1])
            .set_setup_required(TETHER_SETUP_REQUIRED[1])
            .build()
    }

    fn make_pref_service() -> Rc<PrefService> {
        make_service(|registry: &PrefRegistry| {
            register(registry, HOST_SCAN_CACHE, Value::List(List::new()));
        })
    }

    /// The in-memory model that the persistent cache must match.
    struct Fixture {
        pref_service: Rc<PrefService>,
        expected: HashMap<String, HostScanCacheEntry>,
        test_entries: HashMap<String, HostScanCacheEntry>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                pref_service: make_pref_service(),
                expected: HashMap::new(),
                test_entries: create_test_entries(),
            }
        }

        fn cache(&self) -> PersistentHostScanCacheImpl<'_> {
            PersistentHostScanCacheImpl::new(&self.pref_service)
        }

        fn set_host_scan_result(&mut self, entry: HostScanCacheEntry) {
            self.cache().set_host_scan_result(&entry);
            assert!(self.cache().exists_in_cache(&entry.tether_network_guid));
            self.expected
                .insert(entry.tether_network_guid.clone(), entry);
        }

        fn set_test_entry(&mut self, index: usize) {
            let entry = self.test_entries[TETHER_GUIDS[index]].clone();
            self.set_host_scan_result(entry);
        }

        fn remove_host_scan_result(&mut self, guid: &str) {
            self.cache().remove_host_scan_result(guid);
            self.expected.remove(guid);
            assert!(!self.cache().exists_in_cache(guid));
        }

        fn verify_persistent_cache_matches_in_memory_cache(&self, expected_size: usize) {
            let entries = self.cache().get_stored_cache_entries();
            assert_eq!(expected_size, entries.len());
            assert_eq!(expected_size, self.expected.len());
            assert_eq!(self.expected, entries);
            let guids: HashSet<String> = self.expected.keys().cloned().collect();
            assert_eq!(guids, self.cache().get_tether_guids_in_cache());
        }
    }

    #[test]
    fn test_set_and_remove() {
        let mut fixture = Fixture::new();
        fixture.set_test_entry(0);
        fixture.verify_persistent_cache_matches_in_memory_cache(1);
        fixture.set_test_entry(1);
        fixture.verify_persistent_cache_matches_in_memory_cache(2);
        fixture.set_test_entry(2);
        fixture.verify_persistent_cache_matches_in_memory_cache(3);
        fixture.set_test_entry(3);
        fixture.verify_persistent_cache_matches_in_memory_cache(4);
        fixture.remove_host_scan_result(TETHER_GUIDS[0]);
        fixture.verify_persistent_cache_matches_in_memory_cache(3);
        fixture.remove_host_scan_result(TETHER_GUIDS[1]);
        fixture.verify_persistent_cache_matches_in_memory_cache(2);
        fixture.remove_host_scan_result(TETHER_GUIDS[2]);
        fixture.verify_persistent_cache_matches_in_memory_cache(1);
        fixture.remove_host_scan_result(TETHER_GUIDS[3]);
        fixture.verify_persistent_cache_matches_in_memory_cache(0);
    }

    #[test]
    fn test_update() {
        let mut fixture = Fixture::new();
        fixture.set_test_entry(0);
        fixture.verify_persistent_cache_matches_in_memory_cache(1);
        assert_eq!(
            TETHER_SETUP_REQUIRED[0],
            fixture.cache().does_host_require_setup(TETHER_GUIDS[0])
        );

        // Update existing entry, including changing the "setup required" field.
        fixture.set_host_scan_result(updated_entry_0());
        fixture.verify_persistent_cache_matches_in_memory_cache(1);
        assert_eq!(
            TETHER_SETUP_REQUIRED[1],
            fixture.cache().does_host_require_setup(TETHER_GUIDS[0])
        );
    }

    #[test]
    fn test_stored_persistently() {
        let mut fixture = Fixture::new();
        fixture.set_test_entry(0);
        fixture.verify_persistent_cache_matches_in_memory_cache(1);
        fixture.set_test_entry(1);
        fixture.verify_persistent_cache_matches_in_memory_cache(2);

        // A new cache object reads the entries that the old one stored. The
        // old object is simply not used any more.
        fixture.verify_persistent_cache_matches_in_memory_cache(2);

        // Make some changes: update one existing result, add a new one, and
        // remove an old one.
        fixture.set_host_scan_result(updated_entry_0());
        fixture.verify_persistent_cache_matches_in_memory_cache(2);
        fixture.set_test_entry(2);
        fixture.verify_persistent_cache_matches_in_memory_cache(3);
        fixture.remove_host_scan_result(TETHER_GUIDS[1]);
        fixture.verify_persistent_cache_matches_in_memory_cache(2);
        fixture.verify_persistent_cache_matches_in_memory_cache(2);
    }
}
