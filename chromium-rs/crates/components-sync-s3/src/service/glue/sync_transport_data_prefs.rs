// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/glue/sync_transport_data_prefs.h` and `.cc`.
//!
//! The C++ `SEQUENCE_CHECKER` is not ported: the object is used on one thread,
//! and the `PrefService` it borrows is not `Send`.

use std::collections::BTreeSet;

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Value;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::value_conv::{value_to_time, value_to_time_delta};
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::base::account_pref_utils::{
    clear_account_keyed_pref_value, get_account_keyed_pref_dict_entry,
    keep_account_keyed_pref_values_only_for_users, set_account_keyed_pref_dict_entry,
};
use crate::base::pref_names::prefs::internal::SYNC_TRANSPORT_DATA_PER_ACCOUNT;

const SYNC_GAIA_ID: &str = "sync.gaia_id";
const SYNC_CACHE_GUID: &str = "sync.cache_guid";
const SYNC_BIRTHDAY: &str = "sync.birthday";
const SYNC_BAG_OF_CHIPS: &str = "sync.bag_of_chips";
const SYNC_LAST_SYNCED_TIME: &str = "sync.last_synced_time";
const SYNC_LAST_POLL_TIME: &str = "sync.last_poll_time";
const SYNC_POLL_INTERVAL: &str = "sync.short_poll_interval";

/// `SyncTransportDataPrefs`: the transport data of one account. The account
/// keyed values are stored under the `gaia_id_hash` given at construction.
pub struct SyncTransportDataPrefs<'a> {
    pref_service: &'a PrefService,
    gaia_id_hash: GaiaIdHash,
}

impl<'a> SyncTransportDataPrefs<'a> {
    /// `SyncTransportDataPrefs(pref_service, gaia_id_hash)`.
    pub fn new(pref_service: &'a PrefService, gaia_id_hash: GaiaIdHash) -> Self {
        Self {
            pref_service,
            gaia_id_hash,
        }
    }

    /// `RegisterProfilePrefs`.
    pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
        registry.register_string_pref(SYNC_GAIA_ID, "", NO_REGISTRATION_FLAGS);
        registry.register_dictionary_pref(SYNC_TRANSPORT_DATA_PER_ACCOUNT, NO_REGISTRATION_FLAGS);
    }

    /// `ClearForCurrentAccount`: clears the values of the account of this object.
    pub fn clear_for_current_account(&self) {
        clear_account_keyed_pref_value(
            self.pref_service,
            SYNC_TRANSPORT_DATA_PER_ACCOUNT,
            &self.gaia_id_hash,
        );
    }

    /// `KeepAccountSettingsPrefsOnlyForUsers`: clears the values of the accounts
    /// that are not in `available_gaia_ids`.
    pub fn keep_account_settings_prefs_only_for_users(
        pref_service: &PrefService,
        available_gaia_ids: &[GaiaIdHash],
    ) {
        keep_account_keyed_pref_values_only_for_users(
            pref_service,
            SYNC_TRANSPORT_DATA_PER_ACCOUNT,
            available_gaia_ids,
        );
    }

    /// `GetLastSyncedTime`. Null if it is not set.
    pub fn get_last_synced_time(&self) -> Time {
        self.get_account_time(SYNC_LAST_SYNCED_TIME)
    }

    /// `SetLastSyncedTime`.
    pub fn set_last_synced_time(&self, time: Time) {
        self.set_account_value(
            SYNC_LAST_SYNCED_TIME,
            components_prefs_s2::value_conv::time_to_value(time),
        );
    }

    /// `GetLastPollTime`. Null if it is not set.
    pub fn get_last_poll_time(&self) -> Time {
        self.get_account_time(SYNC_LAST_POLL_TIME)
    }

    /// `SetLastPollTime`.
    pub fn set_last_poll_time(&self, time: Time) {
        self.set_account_value(
            SYNC_LAST_POLL_TIME,
            components_prefs_s2::value_conv::time_to_value(time),
        );
    }

    /// `GetPollInterval`. An interval shorter than one minute is reset to zero,
    /// so that callers use their default. That fixes a past bug where seconds
    /// were read as microseconds (crbug.com/1246850).
    pub fn get_poll_interval(&self) -> TimeDelta {
        let poll_interval = self
            .get_account_value(SYNC_POLL_INTERVAL)
            .and_then(|value| value_to_time_delta(&value))
            .unwrap_or_default();
        if poll_interval < TimeDelta::from_minutes(1) {
            return TimeDelta::ZERO;
        }
        poll_interval
    }

    /// `SetPollInterval`.
    pub fn set_poll_interval(&self, interval: TimeDelta) {
        self.set_account_value(
            SYNC_POLL_INTERVAL,
            components_prefs_s2::value_conv::time_delta_to_value(interval),
        );
    }

    /// `SetCurrentSyncingGaiaId`: the Gaia ID for which sync was last active.
    pub fn set_current_syncing_gaia_id(&self, gaia_id: &GaiaId) {
        self.pref_service.set_string(SYNC_GAIA_ID, gaia_id.as_str());
    }

    /// `GetCurrentSyncingGaiaId`.
    pub fn get_current_syncing_gaia_id(&self) -> GaiaId {
        GaiaId::new(self.pref_service.get_string(SYNC_GAIA_ID))
    }

    /// `ClearCurrentSyncingGaiaId`.
    pub fn clear_current_syncing_gaia_id(&self) {
        self.pref_service.clear_pref(SYNC_GAIA_ID);
    }

    /// `HasCurrentSyncingGaiaId`.
    pub fn has_current_syncing_gaia_id(pref_service: &PrefService) -> bool {
        !pref_service.get_string(SYNC_GAIA_ID).is_empty()
    }

    /// `ClearCurrentSyncingGaiaId(PrefService*)`. Named apart from the method,
    /// which Rust does not allow to share a name.
    pub fn clear_current_syncing_gaia_id_pref(pref_service: &PrefService) {
        pref_service.clear_pref(SYNC_GAIA_ID);
    }

    /// `GetCurrentDeviceCacheGuidsForAllGaiaIds`: the non-empty cache GUIDs of
    /// every account in the profile, sorted and without repeats.
    pub fn get_current_device_cache_guids_for_all_gaia_ids(
        pref_service: &PrefService,
    ) -> BTreeSet<String> {
        let data_per_account = pref_service.get_dict(SYNC_TRANSPORT_DATA_PER_ACCOUNT);
        data_per_account
            .values()
            .filter_map(Value::as_dict)
            .filter_map(|data| data.get(SYNC_CACHE_GUID).and_then(Value::as_str))
            .filter(|cache_guid| !cache_guid.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// `SetCacheGuid`.
    pub fn set_cache_guid(&self, cache_guid: &str) {
        self.set_account_value(SYNC_CACHE_GUID, Value::String(cache_guid.to_owned()));
    }

    /// `GetCacheGuid`. Empty if it is not set.
    pub fn get_cache_guid(&self) -> String {
        self.get_account_string(SYNC_CACHE_GUID)
    }

    /// `SetBirthday`.
    pub fn set_birthday(&self, birthday: &str) {
        self.set_account_value(SYNC_BIRTHDAY, Value::String(birthday.to_owned()));
    }

    /// `GetBirthday`. Empty if it is not set.
    pub fn get_birthday(&self) -> String {
        self.get_account_string(SYNC_BIRTHDAY)
    }

    /// `SetBagOfChips`. The bag is a serialized proto, which is not UTF-8, so it
    /// is stored in Base64.
    pub fn set_bag_of_chips(&self, bag_of_chips: &[u8]) {
        self.set_account_value(
            SYNC_BAG_OF_CHIPS,
            Value::String(base64_encode(bag_of_chips)),
        );
    }

    /// `GetBagOfChips`. Empty if it is not set, or if the stored Base64 is not
    /// valid.
    pub fn get_bag_of_chips(&self) -> Vec<u8> {
        let encoded = self.get_account_string(SYNC_BAG_OF_CHIPS);
        base64_decode(&encoded).unwrap_or_default()
    }

    fn get_account_value(&self, key: &str) -> Option<Value> {
        get_account_keyed_pref_dict_entry(
            self.pref_service,
            SYNC_TRANSPORT_DATA_PER_ACCOUNT,
            &self.gaia_id_hash,
            key,
        )
    }

    fn get_account_time(&self, key: &str) -> Time {
        self.get_account_value(key)
            .and_then(|value| value_to_time(&value))
            .unwrap_or_default()
    }

    fn get_account_string(&self, key: &str) -> String {
        match self.get_account_value(key) {
            Some(Value::String(value)) => value,
            _ => String::new(),
        }
    }

    fn set_account_value(&self, key: &str, value: Value) {
        set_account_keyed_pref_dict_entry(
            self.pref_service,
            SYNC_TRANSPORT_DATA_PER_ACCOUNT,
            &self.gaia_id_hash,
            key,
            value,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::time::{Time, TimeDelta};
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, ReadErrorDelegate};
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    use super::*;

    /// An in-memory user store, as the C++ `TestingPrefServiceSimple` has.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for MemoryPrefStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            self.values.borrow().get(key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_owned(), value);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            self.values.borrow_mut().remove(key);
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match self.values.borrow_mut().get_mut(key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_owned(), value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            self.values
                .borrow_mut()
                .retain(|key, _| !key.starts_with(prefix));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> components_prefs_s1::persistent_pref_store::PrefReadError {
            components_prefs_s1::persistent_pref_store::PrefReadError::None
        }

        fn read_prefs(&self) -> components_prefs_s1::persistent_pref_store::PrefReadError {
            components_prefs_s1::persistent_pref_store::PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// The `GaiaIdHash` of a test account. The C++ test hashes the Gaia ID with
    /// SHA-256. The tests check only that two accounts have different keys, so
    /// the ID bytes are used directly, padded to the size of a digest.
    fn account_hash(gaia_id: &str) -> GaiaIdHash {
        let mut bytes = [0u8; 32];
        for (dst, src) in bytes.iter_mut().zip(gaia_id.bytes()) {
            *dst = src;
        }
        GaiaIdHash::from_binary(bytes.to_vec())
    }

    /// The fixture of the C++ `SyncTransportDataPrefsTest`. The C++ calls
    /// `RegisterProfilePrefs`, which takes a `PrefRegistrySimple` that does not
    /// give up its registry. The fixture registers the same two preferences
    /// with the registry, using the same defaults.
    struct Fixture {
        pref_service: Rc<PrefService>,
    }

    impl Fixture {
        fn new() -> Self {
            let registry = PrefRegistry::new();
            registry.register_preference(
                "sync.gaia_id",
                Value::String(String::new()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
            registry.register_preference(
                crate::base::pref_names::prefs::internal::SYNC_TRANSPORT_DATA_PER_ACCOUNT,
                Value::Dict(Dict::new()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
            let mut factory = PrefServiceFactory::default();
            let store: Rc<dyn PersistentPrefStore> = Rc::new(MemoryPrefStore::default());
            factory.set_user_prefs(Some(store));
            Self {
                pref_service: factory.create(Rc::new(registry)),
            }
        }

        fn prefs(&self, gaia_id: &str) -> SyncTransportDataPrefs<'_> {
            SyncTransportDataPrefs::new(&self.pref_service, account_hash(gaia_id))
        }
    }

    fn sample_time() -> Time {
        Time::from_time_t(1_600_000_000) + TimeDelta::from_micros(123_456)
    }

    #[test]
    fn poll_interval() {
        let fixture = Fixture::new();
        let sync_prefs = fixture.prefs("gaia_id");
        assert!(sync_prefs.get_poll_interval() == TimeDelta::ZERO);
        sync_prefs.set_poll_interval(TimeDelta::from_minutes(30));
        assert_ne!(sync_prefs.get_poll_interval(), TimeDelta::ZERO);
        assert_eq!(sync_prefs.get_poll_interval().in_minutes(), 30);
    }

    #[test]
    fn resets_very_short_poll_interval() {
        let fixture = Fixture::new();
        let sync_prefs = fixture.prefs("gaia_id");
        // Set the poll interval to something unreasonably short.
        sync_prefs.set_poll_interval(TimeDelta::from_millis(100));
        // This resets the pref to empty, so that callers use a default.
        assert!(sync_prefs.get_poll_interval() == TimeDelta::ZERO);
    }

    #[test]
    fn last_sync_time() {
        let fixture = Fixture::new();
        let sync_prefs = fixture.prefs("gaia_id");
        assert_eq!(Time::default(), sync_prefs.get_last_synced_time());
        let now = sample_time();
        sync_prefs.set_last_synced_time(now);
        assert_eq!(now, sync_prefs.get_last_synced_time());
    }

    #[test]
    fn clear() {
        let fixture = Fixture::new();
        let sync_prefs = fixture.prefs("gaia_id");
        sync_prefs.set_last_synced_time(sample_time());
        assert_ne!(Time::default(), sync_prefs.get_last_synced_time());
        // ClearForCurrentAccount clears the persisted value.
        sync_prefs.clear_for_current_account();
        assert_eq!(Time::default(), sync_prefs.get_last_synced_time());
    }

    #[test]
    fn values_are_account_scoped() {
        let fixture = Fixture::new();
        let sync_prefs = fixture.prefs("gaia_id");
        let sync_prefs_2 = fixture.prefs("gaia_id_2");
        let now = sample_time();

        // Set some values for the first account.
        sync_prefs.set_cache_guid("cache_guid_1");
        sync_prefs.set_birthday("birthday_1");
        sync_prefs.set_bag_of_chips(b"bag_of_chips_1");
        sync_prefs.set_last_synced_time(now - TimeDelta::from_secs(1));
        sync_prefs.set_last_poll_time(now - TimeDelta::from_minutes(1));
        sync_prefs.set_poll_interval(TimeDelta::from_hours(1));

        assert_eq!(sync_prefs.get_cache_guid(), "cache_guid_1");
        assert_eq!(sync_prefs.get_birthday(), "birthday_1");
        assert_eq!(sync_prefs.get_bag_of_chips(), b"bag_of_chips_1");
        assert_eq!(
            sync_prefs.get_last_synced_time(),
            now - TimeDelta::from_secs(1)
        );
        assert_eq!(
            sync_prefs.get_last_poll_time(),
            now - TimeDelta::from_minutes(1)
        );
        assert_eq!(sync_prefs.get_poll_interval(), TimeDelta::from_hours(1));

        // The second account's values are still empty.
        assert!(sync_prefs_2.get_cache_guid().is_empty());
        assert!(sync_prefs_2.get_birthday().is_empty());
        assert!(sync_prefs_2.get_bag_of_chips().is_empty());
        assert_eq!(sync_prefs_2.get_last_synced_time(), Time::default());
        assert_eq!(sync_prefs_2.get_last_poll_time(), Time::default());
        assert_eq!(sync_prefs_2.get_poll_interval(), TimeDelta::ZERO);

        // Set some values for the second account.
        sync_prefs_2.set_cache_guid("cache_guid_2");
        sync_prefs_2.set_birthday("birthday_2");
        sync_prefs_2.set_bag_of_chips(b"bag_of_chips_2");
        sync_prefs_2.set_last_synced_time(now - TimeDelta::from_secs(2));
        sync_prefs_2.set_last_poll_time(now - TimeDelta::from_minutes(2));
        sync_prefs_2.set_poll_interval(TimeDelta::from_hours(2));

        assert_eq!(sync_prefs_2.get_cache_guid(), "cache_guid_2");
        assert_eq!(sync_prefs_2.get_birthday(), "birthday_2");
        assert_eq!(sync_prefs_2.get_bag_of_chips(), b"bag_of_chips_2");
        assert_eq!(
            sync_prefs_2.get_last_synced_time(),
            now - TimeDelta::from_secs(2)
        );
        assert_eq!(
            sync_prefs_2.get_last_poll_time(),
            now - TimeDelta::from_minutes(2)
        );
        assert_eq!(sync_prefs_2.get_poll_interval(), TimeDelta::from_hours(2));

        // The first account's values are unchanged.
        assert_eq!(sync_prefs.get_cache_guid(), "cache_guid_1");
        assert_eq!(sync_prefs.get_birthday(), "birthday_1");
        assert_eq!(sync_prefs.get_bag_of_chips(), b"bag_of_chips_1");
        assert_eq!(
            sync_prefs.get_last_synced_time(),
            now - TimeDelta::from_secs(1)
        );
        assert_eq!(
            sync_prefs.get_last_poll_time(),
            now - TimeDelta::from_minutes(1)
        );
        assert_eq!(sync_prefs.get_poll_interval(), TimeDelta::from_hours(1));

        // Clear the values of the first account.
        sync_prefs.clear_for_current_account();
        assert!(sync_prefs.get_cache_guid().is_empty());
        assert!(sync_prefs.get_birthday().is_empty());
        assert!(sync_prefs.get_bag_of_chips().is_empty());
        assert_eq!(sync_prefs.get_last_synced_time(), Time::default());
        assert_eq!(sync_prefs.get_last_poll_time(), Time::default());
        assert_eq!(sync_prefs.get_poll_interval(), TimeDelta::ZERO);

        // The second account's values are unchanged.
        assert_eq!(sync_prefs_2.get_cache_guid(), "cache_guid_2");
        assert_eq!(sync_prefs_2.get_birthday(), "birthday_2");
        assert_eq!(sync_prefs_2.get_bag_of_chips(), b"bag_of_chips_2");
        assert_eq!(
            sync_prefs_2.get_last_synced_time(),
            now - TimeDelta::from_secs(2)
        );
        assert_eq!(
            sync_prefs_2.get_last_poll_time(),
            now - TimeDelta::from_minutes(2)
        );
        assert_eq!(sync_prefs_2.get_poll_interval(), TimeDelta::from_hours(2));
    }
}
