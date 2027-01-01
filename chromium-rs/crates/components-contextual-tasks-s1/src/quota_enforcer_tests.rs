// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `components/value_store/quota_enforcer_unittest.cc`.
//!
//! The C++ tests use `TestingValueStore` from `components/value_store/
//! testing_value_store.h`, a `QuotaEnforcer` with an in-memory dictionary.
//! It is [`TestingValueStore`] here, with the same counters and the same
//! status behaviour. The feature that the C++ tests set with
//! `base::test::ScopedFeatureList` is set on the store's own `FeatureList`.

use chromium_base::feature::FeatureList;
use chromium_base::value::{Dict, List, Value};
use components_reporting_s1::value_store::{
    write_options, ReadResult, Status, StatusCode, ValueStore, WriteOptions, WriteResult,
};
use components_reporting_s1::value_store_change::ValueStoreChange;
use components_reporting_s1::value_store_change::ValueStoreChangeList;

use crate::quota_enforcer::{
    Limits, QuotaBackend, QuotaEnforcer, ScopedQuotaTransaction,
    OPTIMIZE_VALUE_STORE_QUOTA_ENFORCEMENT,
};

/// `UINT_MAX` of C++ (an `unsigned int`), used as a limit.
const UINT_MAX: usize = u32::MAX as usize;

const DEFAULTS: WriteOptions = write_options::DEFAULTS;
const IGNORE_QUOTA: WriteOptions = write_options::IGNORE_QUOTA;
const NO_GENERATE_CHANGES: WriteOptions = write_options::NO_GENERATE_CHANGES;

/// The data of [`TestingValueStore`] that the quota enforcer reads through
/// [`QuotaBackend`].
struct TestingData {
    storage: Dict,
    read_count: i32,
    write_count: i32,
    calculate_usage_count: i32,
    status: Status,
    features: FeatureList,
}

impl TestingData {
    /// `Get()`: counts one read.
    fn get_all(&mut self) -> ReadResult {
        self.read_count += 1;
        if !self.status.ok() {
            return ReadResult::from_status(self.status.clone());
        }
        ReadResult::new(self.storage.clone(), self.status.clone())
    }
}

impl QuotaBackend for TestingData {
    fn optimize_quota_enforcement(&self) -> bool {
        self.features
            .is_enabled(&OPTIMIZE_VALUE_STORE_QUOTA_ENFORCEMENT)
    }

    fn calculate_usage(&mut self) -> Option<Vec<(String, usize)>> {
        self.calculate_usage_count += 1;
        if !self.status.ok() {
            return None;
        }
        Some(
            self.storage
                .iter()
                .map(|(key, value)| (key.clone(), key.len() + value.to_json().len()))
                .collect(),
        )
    }

    fn get_all_settings(&mut self) -> ReadResult {
        self.get_all()
    }
}

/// `TestingValueStore`: a quota-enforcing in-memory store.
pub struct TestingValueStore {
    quota: QuotaEnforcer,
    data: TestingData,
}

impl TestingValueStore {
    /// `TestingValueStore()`.
    pub fn new() -> Self {
        Self {
            quota: QuotaEnforcer::new(),
            data: TestingData {
                storage: Dict::new(),
                read_count: 0,
                write_count: 0,
                calculate_usage_count: 0,
                status: Status::default(),
                features: FeatureList::default(),
            },
        }
    }

    /// `set_status_code`: every request fails with this code, unless it is OK.
    pub fn set_status_code(&mut self, status_code: StatusCode) {
        self.data.status = Status::new(status_code, "TestingValueStore configured to error");
    }

    /// `SetQuotaLimits`.
    pub fn set_quota_limits(&mut self, limits: Limits) {
        self.quota.set_quota_limits(limits);
    }

    /// The feature list of the store, which the tests change as a
    /// `ScopedFeatureList` does.
    pub fn features_mut(&mut self) -> &mut FeatureList {
        &mut self.data.features
    }

    /// `read_count()`.
    pub fn read_count(&self) -> i32 {
        self.data.read_count
    }

    /// `write_count()`.
    pub fn write_count(&self) -> i32 {
        self.data.write_count
    }

    /// `calculate_usage_count()`.
    pub fn calculate_usage_count(&self) -> i32 {
        self.data.calculate_usage_count
    }

    /// `Set(options, key, value)`.
    fn set_one(&mut self, options: WriteOptions, key: &str, value: &Value) -> WriteResult {
        let mut quota_transaction = ScopedQuotaTransaction::new(&mut self.quota);
        let quota_status = quota_transaction.stage(&mut self.data, options, key, value, None);
        if !quota_status.ok() {
            return WriteResult::from_status(quota_status);
        }
        self.data.write_count += 1;
        if !self.data.status.ok() {
            return WriteResult::from_status(self.data.status.clone());
        }
        let mut changes = ValueStoreChangeList::new();
        if (options & NO_GENERATE_CHANGES) == 0 {
            if self.data.storage.get(key) != Some(value) {
                let old_value = self.data.storage.get(key).cloned();
                changes.push(ValueStoreChange::new(key, old_value, Some(value.clone())));
                self.data.storage.insert(key.to_owned(), value.clone());
            }
        } else {
            self.data.storage.insert(key.to_owned(), value.clone());
        }
        quota_transaction.commit();
        WriteResult::new(changes, self.data.status.clone())
    }
}

impl Default for TestingValueStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ValueStore for TestingValueStore {
    fn get_bytes_in_use_key(&mut self, key: &str) -> usize {
        self.quota.get_bytes_in_use_key(&mut self.data, key)
    }

    fn get_bytes_in_use_keys(&mut self, keys: &[String]) -> usize {
        self.quota.get_bytes_in_use_keys(&mut self.data, keys)
    }

    fn get_bytes_in_use_all(&mut self) -> usize {
        self.quota.get_bytes_in_use_all(&mut self.data)
    }

    fn get_keys(&mut self) -> ReadResult {
        self.data.read_count += 1;
        if !self.data.status.ok() {
            return ReadResult::from_status(self.data.status.clone());
        }
        let mut settings = Dict::new();
        for key in self.data.storage.keys() {
            settings.insert(key.clone(), Value::Null);
        }
        ReadResult::new(settings, self.data.status.clone())
    }

    fn get(&mut self, key: &str) -> ReadResult {
        self.get_multiple(&[key.to_owned()])
    }

    fn get_multiple(&mut self, keys: &[String]) -> ReadResult {
        self.data.read_count += 1;
        if !self.data.status.ok() {
            return ReadResult::from_status(self.data.status.clone());
        }
        let mut settings = Dict::new();
        for key in keys {
            if let Some(value) = self.data.storage.get(key) {
                settings.insert(key.clone(), value.clone());
            }
        }
        ReadResult::new(settings, self.data.status.clone())
    }

    fn get_all(&mut self) -> ReadResult {
        self.data.get_all()
    }

    fn set(&mut self, options: WriteOptions, key: &str, value: &Value) -> WriteResult {
        self.set_one(options, key, value)
    }

    fn set_multiple(&mut self, options: WriteOptions, settings: &Dict) -> WriteResult {
        let mut quota_transaction = ScopedQuotaTransaction::new(&mut self.quota);
        let quota_status =
            quota_transaction.stage_settings(&mut self.data, options, settings, None);
        if !quota_status.ok() {
            return WriteResult::from_status(quota_status);
        }
        self.data.write_count += 1;
        if !self.data.status.ok() {
            return WriteResult::from_status(self.data.status.clone());
        }
        let mut changes = ValueStoreChangeList::new();
        for (key, value) in settings {
            if (options & NO_GENERATE_CHANGES) == 0 {
                if self.data.storage.get(key) != Some(value) {
                    let old_value = self.data.storage.get(key).cloned();
                    changes.push(ValueStoreChange::new(key, old_value, Some(value.clone())));
                    self.data.storage.insert(key.clone(), value.clone());
                }
            } else {
                self.data.storage.insert(key.clone(), value.clone());
            }
        }
        quota_transaction.commit();
        WriteResult::new(changes, self.data.status.clone())
    }

    fn remove(&mut self, key: &str) -> WriteResult {
        self.remove_multiple(&[key.to_owned()])
    }

    fn remove_multiple(&mut self, keys: &[String]) -> WriteResult {
        self.data.write_count += 1;
        if !self.data.status.ok() {
            return WriteResult::from_status(self.data.status.clone());
        }
        let mut changes = ValueStoreChangeList::new();
        for key in keys {
            if let Some(old_value) = self.data.storage.remove(key) {
                changes.push(ValueStoreChange::new(key, Some(old_value), None));
            }
            self.quota.free_quota_usage(key);
        }
        WriteResult::new(changes, self.data.status.clone())
    }

    fn clear(&mut self) -> WriteResult {
        let keys: Vec<String> = self.data.storage.keys().cloned().collect();
        let result = self.remove_multiple(&keys);
        if result.status().ok() {
            self.quota.reset_quota_usage();
        }
        result
    }
}

/// The fixture `QuotaEnforcerTest`.
struct Fixture {
    byte_value_1: Value,
    byte_value_16: Value,
    byte_value_256: Value,
    storage: TestingValueStore,
}

impl Fixture {
    fn new() -> Self {
        let byte_value_1 = Value::Int(1);
        let byte_value_16 = Value::String("sixteen bytes.".to_owned());
        let mut byte_value_256 = Value::List(List::new());
        if let Value::List(list) = &mut byte_value_256 {
            for i in 1..89 {
                list.push(Value::Int(i));
            }
        }
        let fixture = Self {
            byte_value_1,
            byte_value_16,
            byte_value_256,
            storage: TestingValueStore::new(),
        };
        fixture.validate_byte_values();
        fixture
    }

    /// `ValidateByteValues`.
    fn validate_byte_values(&self) {
        assert_eq!(1, self.byte_value_1.to_json().len());
        assert_eq!(16, self.byte_value_16.to_json().len());
        assert_eq!(256, self.byte_value_256.to_json().len());
    }

    /// `CreateStorage`.
    fn create_storage(
        &mut self,
        quota_bytes: usize,
        quota_bytes_per_item: usize,
        max_items: usize,
    ) {
        self.storage.set_quota_limits(Limits {
            quota_bytes,
            quota_bytes_per_item,
            max_items,
        });
    }

    /// `SettingsEqual`.
    fn settings_equal(&mut self, settings: &Dict) -> bool {
        let mut result = self.storage.get_all();
        *result.settings() == *settings
    }
}

fn put(settings: &mut Dict, key: &str, value: &Value) {
    settings.insert(key.to_owned(), value.clone());
}

fn ok(result: &WriteResult) -> bool {
    result.status().ok()
}

#[test]
fn zero_quota_bytes() {
    let mut f = Fixture::new();
    let empty = Dict::new();
    f.create_storage(0, UINT_MAX, UINT_MAX);

    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(ok(&f.storage.remove("a")));
    assert!(ok(&f.storage.remove("b")));
    assert!(f.settings_equal(&empty));
}

#[test]
fn key_size_taken_into_account() {
    let mut f = Fixture::new();
    let empty = Dict::new();
    f.create_storage(8, UINT_MAX, UINT_MAX);
    assert!(!ok(&f.storage.set(
        DEFAULTS,
        "Really long key",
        &f.byte_value_1
    )));
    assert!(f.settings_equal(&empty));
}

#[test]
fn small_byte_quota() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(8, UINT_MAX, UINT_MAX);

    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    put(&mut settings, "a", &f.byte_value_1);
    assert!(f.settings_equal(&settings));

    assert!(!ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_16)));
    assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_256)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn medium_byte_quota() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(40, UINT_MAX, UINT_MAX);

    let mut to_set = Dict::new();
    put(&mut to_set, "a", &f.byte_value_1);
    put(&mut to_set, "b", &f.byte_value_16);
    assert!(ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
    put(&mut settings, "a", &f.byte_value_1);
    put(&mut settings, "b", &f.byte_value_16);
    assert!(f.settings_equal(&settings));

    // Should be able to set value to other under-quota value.
    put(&mut to_set, "a", &f.byte_value_16);
    assert!(ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
    put(&mut settings, "a", &f.byte_value_16);
    assert!(f.settings_equal(&settings));

    assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_256)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn zero_max_keys() {
    let mut f = Fixture::new();
    let empty = Dict::new();
    f.create_storage(UINT_MAX, UINT_MAX, 0);

    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(ok(&f.storage.remove("a")));
    assert!(ok(&f.storage.remove("b")));
    assert!(f.settings_equal(&empty));
}

#[test]
fn small_max_keys() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(UINT_MAX, UINT_MAX, 1);

    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    put(&mut settings, "a", &f.byte_value_1);
    assert!(f.settings_equal(&settings));

    // Should be able to set existing key to other value without going over quota.
    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_16)));
    put(&mut settings, "a", &f.byte_value_16);
    assert!(f.settings_equal(&settings));

    assert!(!ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_16)));
    assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_256)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn medium_max_keys() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(UINT_MAX, UINT_MAX, 2);

    let mut to_set = Dict::new();
    put(&mut to_set, "a", &f.byte_value_1);
    put(&mut to_set, "b", &f.byte_value_16);
    assert!(ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
    put(&mut settings, "a", &f.byte_value_1);
    put(&mut settings, "b", &f.byte_value_16);
    assert!(f.settings_equal(&settings));

    // Should be able to set existing keys to other values without going over
    // quota.
    put(&mut to_set, "a", &f.byte_value_16);
    assert!(ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
    put(&mut settings, "a", &f.byte_value_16);
    assert!(f.settings_equal(&settings));

    assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_256)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn removing_existing_settings() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(266, UINT_MAX, 2);
    let _ = f.storage.set(DEFAULTS, "b", &f.byte_value_16);
    put(&mut settings, "b", &f.byte_value_16);

    // Not enough quota.
    let _ = f.storage.set(DEFAULTS, "c", &f.byte_value_256);
    assert!(f.settings_equal(&settings));

    // Try again with "b" removed, enough quota.
    assert!(ok(&f.storage.remove("b")));
    settings.remove("b");
    assert!(ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_256)));
    put(&mut settings, "c", &f.byte_value_256);
    assert!(f.settings_equal(&settings));

    // Enough byte quota but max keys not high enough.
    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    put(&mut settings, "a", &f.byte_value_1);
    assert!(f.settings_equal(&settings));
    assert!(!ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_1)));
    assert!(f.settings_equal(&settings));

    // Back under max keys.
    assert!(ok(&f.storage.remove("a")));
    settings.remove("a");
    assert!(ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_1)));
    put(&mut settings, "b", &f.byte_value_1);
    assert!(f.settings_equal(&settings));
}

#[test]
fn removing_nonexistent_settings() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(36, UINT_MAX, 3);

    // Max out bytes.
    let mut to_set = Dict::new();
    put(&mut to_set, "b1", &f.byte_value_16);
    put(&mut to_set, "b2", &f.byte_value_16);
    let _ = f.storage.set_multiple(DEFAULTS, &to_set);
    put(&mut settings, "b1", &f.byte_value_16);
    put(&mut settings, "b2", &f.byte_value_16);
    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(f.settings_equal(&settings));

    // Remove some settings that don't exist.
    let to_remove = vec!["a1".to_owned(), "a2".to_owned()];
    assert!(ok(&f.storage.remove_multiple(&to_remove)));
    assert!(ok(&f.storage.remove("b")));
    assert!(f.settings_equal(&settings));

    // Still no quota.
    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(f.settings_equal(&settings));

    // Max out key count.
    to_set.clear();
    put(&mut to_set, "b1", &f.byte_value_1);
    put(&mut to_set, "b2", &f.byte_value_1);
    let _ = f.storage.set_multiple(DEFAULTS, &to_set);
    put(&mut settings, "b1", &f.byte_value_1);
    put(&mut settings, "b2", &f.byte_value_1);
    let _ = f.storage.set(DEFAULTS, "b3", &f.byte_value_1);
    put(&mut settings, "b3", &f.byte_value_1);
    assert!(f.settings_equal(&settings));

    // Remove some settings that don't exist.
    let to_remove = vec!["a1".to_owned(), "a2".to_owned()];
    assert!(ok(&f.storage.remove_multiple(&to_remove)));
    assert!(ok(&f.storage.remove("b")));
    assert!(f.settings_equal(&settings));

    // Still no quota.
    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn clear() {
    let mut f = Fixture::new();
    f.create_storage(40, UINT_MAX, 5);

    // Test running out of byte quota.
    {
        let mut to_set = Dict::new();
        put(&mut to_set, "a", &f.byte_value_16);
        put(&mut to_set, "b", &f.byte_value_16);
        assert!(ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
        assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_16)));
        assert!(ok(&f.storage.clear()));
        // (repeat)
        assert!(ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
        assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_16)));
    }

    // Test reaching max keys.
    let _ = f.storage.clear();
    {
        let mut to_set = Dict::new();
        put(&mut to_set, "a", &f.byte_value_1);
        put(&mut to_set, "b", &f.byte_value_1);
        put(&mut to_set, "c", &f.byte_value_1);
        put(&mut to_set, "d", &f.byte_value_1);
        put(&mut to_set, "e", &f.byte_value_1);
        assert!(ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
        assert!(!ok(&f.storage.set(DEFAULTS, "f", &f.byte_value_1)));
        let _ = f.storage.clear();
        // (repeat)
        assert!(ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
        assert!(!ok(&f.storage.set(DEFAULTS, "f", &f.byte_value_1)));
    }
}

#[test]
fn changing_used_bytes_with_set() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(20, UINT_MAX, UINT_MAX);

    // Change a setting to make it go over quota.
    let _ = f.storage.set(DEFAULTS, "a", &f.byte_value_16);
    put(&mut settings, "a", &f.byte_value_16);
    assert!(f.settings_equal(&settings));
    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_256)));
    assert!(f.settings_equal(&settings));

    // Change a setting to reduce usage and room for another setting.
    assert!(!ok(&f.storage.set(DEFAULTS, "foobar", &f.byte_value_1)));
    let _ = f.storage.set(DEFAULTS, "a", &f.byte_value_1);
    put(&mut settings, "a", &f.byte_value_1);
    assert!(ok(&f.storage.set(DEFAULTS, "foobar", &f.byte_value_1)));
    put(&mut settings, "foobar", &f.byte_value_1);
    assert!(f.settings_equal(&settings));
}

#[test]
fn sets_only_entirely_completed_with_byte_quota() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(40, UINT_MAX, UINT_MAX);
    let _ = f.storage.set(DEFAULTS, "a", &f.byte_value_16);
    put(&mut settings, "a", &f.byte_value_16);

    // The entire change is over quota.
    let mut to_set = Dict::new();
    put(&mut to_set, "b", &f.byte_value_16);
    put(&mut to_set, "c", &f.byte_value_16);
    assert!(!ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
    assert!(f.settings_equal(&settings));

    // The entire change is over quota, but quota reduced in existing key.
    put(&mut to_set, "a", &f.byte_value_1);
    assert!(ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
    put(&mut settings, "a", &f.byte_value_1);
    put(&mut settings, "b", &f.byte_value_16);
    put(&mut settings, "c", &f.byte_value_16);
    assert!(f.settings_equal(&settings));
}

#[test]
fn sets_only_entire_completed_with_max_keys() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(UINT_MAX, UINT_MAX, 2);
    let _ = f.storage.set(DEFAULTS, "a", &f.byte_value_1);
    put(&mut settings, "a", &f.byte_value_1);

    let mut to_set = Dict::new();
    put(&mut to_set, "b", &f.byte_value_16);
    put(&mut to_set, "c", &f.byte_value_16);
    assert!(!ok(&f.storage.set_multiple(DEFAULTS, &to_set)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn with_initial_data_and_byte_quota() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    let _ = f.storage.set(DEFAULTS, "a", &f.byte_value_256);
    put(&mut settings, "a", &f.byte_value_256);
    f.create_storage(280, UINT_MAX, UINT_MAX);
    assert!(f.settings_equal(&settings));

    // Add some data.
    assert!(ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_16)));
    put(&mut settings, "b", &f.byte_value_16);
    assert!(f.settings_equal(&settings));

    // Not enough quota.
    assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_16)));
    assert!(f.settings_equal(&settings));

    // Reduce usage of original setting so that "c" can fit.
    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_16)));
    put(&mut settings, "a", &f.byte_value_16);
    assert!(f.settings_equal(&settings));
    assert!(ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_16)));
    put(&mut settings, "c", &f.byte_value_16);
    assert!(f.settings_equal(&settings));

    // Remove to free up some more data.
    assert!(!ok(&f.storage.set(DEFAULTS, "d", &f.byte_value_256)));
    let to_remove = vec!["a".to_owned(), "b".to_owned()];
    let _ = f.storage.remove_multiple(&to_remove);
    settings.remove("a");
    settings.remove("b");
    assert!(f.settings_equal(&settings));

    assert!(ok(&f.storage.set(DEFAULTS, "d", &f.byte_value_256)));
    put(&mut settings, "d", &f.byte_value_256);
    assert!(f.settings_equal(&settings));
}

#[test]
fn with_initial_data_and_max_keys() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    let _ = f.storage.set(DEFAULTS, "a", &f.byte_value_1);
    put(&mut settings, "a", &f.byte_value_1);
    f.create_storage(UINT_MAX, UINT_MAX, 2);

    assert!(ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_1)));
    put(&mut settings, "b", &f.byte_value_1);
    assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_1)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn initially_over_byte_quota() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    put(&mut settings, "a", &f.byte_value_16);
    put(&mut settings, "b", &f.byte_value_16);
    put(&mut settings, "c", &f.byte_value_16);
    let _ = f.storage.set_multiple(DEFAULTS, &settings);
    f.create_storage(40, UINT_MAX, UINT_MAX);
    assert!(f.settings_equal(&settings));

    assert!(!ok(&f.storage.set(DEFAULTS, "d", &f.byte_value_16)));

    // Take under quota by reducing size of an existing setting
    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    put(&mut settings, "a", &f.byte_value_1);
    assert!(f.settings_equal(&settings));

    // Should be able set another small setting.
    assert!(ok(&f.storage.set(DEFAULTS, "d", &f.byte_value_1)));
    put(&mut settings, "d", &f.byte_value_1);
    assert!(f.settings_equal(&settings));
}

#[test]
fn initially_over_max_keys() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    put(&mut settings, "a", &f.byte_value_16);
    put(&mut settings, "b", &f.byte_value_16);
    put(&mut settings, "c", &f.byte_value_16);
    let _ = f.storage.set_multiple(DEFAULTS, &settings);
    f.create_storage(UINT_MAX, UINT_MAX, 2);
    assert!(f.settings_equal(&settings));

    // Can't set either an existing or new setting.
    assert!(!ok(&f.storage.set(DEFAULTS, "d", &f.byte_value_16)));
    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(f.settings_equal(&settings));

    // Should be able after removing 2.
    let _ = f.storage.remove("a");
    settings.remove("a");
    let _ = f.storage.remove("b");
    settings.remove("b");
    assert!(f.settings_equal(&settings));

    assert!(ok(&f.storage.set(DEFAULTS, "e", &f.byte_value_1)));
    put(&mut settings, "e", &f.byte_value_1);
    assert!(f.settings_equal(&settings));

    // Still can't set any.
    assert!(!ok(&f.storage.set(DEFAULTS, "d", &f.byte_value_16)));
    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn zero_quota_bytes_per_setting() {
    let mut f = Fixture::new();
    let empty = Dict::new();
    f.create_storage(UINT_MAX, 0, UINT_MAX);

    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(ok(&f.storage.remove("a")));
    assert!(ok(&f.storage.remove("b")));
    assert!(f.settings_equal(&empty));
}

#[test]
fn quota_bytes_per_setting() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    f.create_storage(UINT_MAX, 20, UINT_MAX);

    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_16)));
    put(&mut settings, "a", &f.byte_value_16);
    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_256)));

    assert!(ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_1)));
    assert!(ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_16)));
    put(&mut settings, "b", &f.byte_value_16);
    assert!(!ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_256)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn quota_bytes_per_setting_with_initial_settings() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    let _ = f.storage.set(DEFAULTS, "a", &f.byte_value_1);
    let _ = f.storage.set(DEFAULTS, "b", &f.byte_value_16);
    let _ = f.storage.set(DEFAULTS, "c", &f.byte_value_256);
    f.create_storage(UINT_MAX, 20, UINT_MAX);

    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_1)));
    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_16)));
    put(&mut settings, "a", &f.byte_value_16);
    assert!(!ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_256)));

    assert!(ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_1)));
    assert!(ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_16)));
    put(&mut settings, "b", &f.byte_value_16);
    assert!(!ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_256)));

    assert!(ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_1)));
    assert!(ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_16)));
    put(&mut settings, "c", &f.byte_value_16);
    assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_256)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn quota_bytes_per_setting_with_initial_settings_forced() {
    let mut f = Fixture::new();
    let mut settings = Dict::new();
    let _ = f.storage.set(DEFAULTS, "a", &f.byte_value_1);
    let _ = f.storage.set(DEFAULTS, "b", &f.byte_value_16);
    let _ = f.storage.set(DEFAULTS, "c", &f.byte_value_256);
    f.create_storage(UINT_MAX, 20, UINT_MAX);

    assert!(ok(&f.storage.set(IGNORE_QUOTA, "a", &f.byte_value_1)));
    assert!(ok(&f.storage.set(IGNORE_QUOTA, "a", &f.byte_value_16)));
    assert!(ok(&f.storage.set(IGNORE_QUOTA, "a", &f.byte_value_256)));
    put(&mut settings, "a", &f.byte_value_256);

    assert!(ok(&f.storage.set(IGNORE_QUOTA, "b", &f.byte_value_1)));
    assert!(ok(&f.storage.set(IGNORE_QUOTA, "b", &f.byte_value_16)));
    assert!(ok(&f.storage.set(IGNORE_QUOTA, "b", &f.byte_value_256)));
    put(&mut settings, "b", &f.byte_value_256);

    assert!(ok(&f.storage.set(IGNORE_QUOTA, "c", &f.byte_value_1)));
    assert!(ok(&f.storage.set(IGNORE_QUOTA, "c", &f.byte_value_16)));
    put(&mut settings, "c", &f.byte_value_16);
    assert!(!ok(&f.storage.set(DEFAULTS, "c", &f.byte_value_256)));
    assert!(f.settings_equal(&settings));
}

#[test]
fn get_bytes_in_use() {
    let mut f = Fixture::new();
    f.create_storage(UINT_MAX, UINT_MAX, UINT_MAX);

    let ab = vec!["a".to_owned(), "b".to_owned()];

    assert_eq!(0, f.storage.get_bytes_in_use_all());
    assert_eq!(0, f.storage.get_bytes_in_use_key("a"));
    assert_eq!(0, f.storage.get_bytes_in_use_key("b"));
    assert_eq!(0, f.storage.get_bytes_in_use_keys(&ab));

    let _ = f.storage.set(DEFAULTS, "a", &f.byte_value_1);

    assert_eq!(2, f.storage.get_bytes_in_use_all());
    assert_eq!(2, f.storage.get_bytes_in_use_key("a"));
    assert_eq!(0, f.storage.get_bytes_in_use_key("b"));
    assert_eq!(2, f.storage.get_bytes_in_use_keys(&ab));

    let _ = f.storage.set(DEFAULTS, "b", &f.byte_value_1);

    assert_eq!(4, f.storage.get_bytes_in_use_all());
    assert_eq!(2, f.storage.get_bytes_in_use_key("a"));
    assert_eq!(2, f.storage.get_bytes_in_use_key("b"));
    assert_eq!(4, f.storage.get_bytes_in_use_keys(&ab));

    let _ = f.storage.set(DEFAULTS, "c", &f.byte_value_1);

    assert_eq!(6, f.storage.get_bytes_in_use_all());
    assert_eq!(2, f.storage.get_bytes_in_use_key("a"));
    assert_eq!(2, f.storage.get_bytes_in_use_key("b"));
    assert_eq!(4, f.storage.get_bytes_in_use_keys(&ab));
}

#[test]
fn zero_extra_get_reads_during_quota_enforcement() {
    let mut f = Fixture::new();
    f.storage
        .features_mut()
        .set_enabled(&OPTIMIZE_VALUE_STORE_QUOTA_ENFORCEMENT, true);
    let _ = f.storage.set(DEFAULTS, "existing", &f.byte_value_16);
    assert_eq!(0, f.storage.read_count());
    assert_eq!(1, f.storage.write_count());

    f.create_storage(100, 50, 5);

    // Calculating GetBytesInUse and enforcing quota on Set/Remove/Clear should
    // not issue any Get() round-trips to the underlying ValueStore.
    assert_eq!(24, f.storage.get_bytes_in_use_all());
    assert_eq!(0, f.storage.read_count());

    assert!(ok(&f.storage.set(DEFAULTS, "k1", &f.byte_value_16)));
    assert_eq!(0, f.storage.read_count());
    assert_eq!(2, f.storage.write_count());

    // Quota-exceeded Set should be rejected before writing.
    let over_quota = f.storage.set(DEFAULTS, "k2", &f.byte_value_256);
    assert!(!ok(&over_quota));
    assert_eq!(StatusCode::QuotaExceeded, over_quota.status().code);
    assert_eq!(0, f.storage.read_count());
    assert_eq!(2, f.storage.write_count());
}

#[test]
fn unoptimized_quota_calculation_calls_get() {
    let mut f = Fixture::new();
    // `InitAndDisableFeature`: the feature is off, which is its default.
    f.storage
        .features_mut()
        .set_enabled(&OPTIMIZE_VALUE_STORE_QUOTA_ENFORCEMENT, false);

    let _ = f.storage.set(DEFAULTS, "existing", &f.byte_value_16);
    assert_eq!(0, f.storage.read_count());
    assert_eq!(1, f.storage.write_count());

    f.create_storage(100, 50, 5);

    // When kOptimizeValueStoreQuotaEnforcement is disabled, LazyCalculateUsage()
    // reads the backing store via Get() and re-serializes values to JSON.
    assert_eq!(24, f.storage.get_bytes_in_use_all());
    assert_eq!(1, f.storage.read_count());

    assert!(ok(&f.storage.set(DEFAULTS, "k1", &f.byte_value_16)));
    assert_eq!(1, f.storage.read_count());
    assert_eq!(2, f.storage.write_count());
}

/// The number of usage calculations: reads plus calls of `CalculateUsage()`.
fn usage_calculations(storage: &TestingValueStore) -> i32 {
    storage.read_count() + storage.calculate_usage_count()
}

#[test]
fn ignore_quota_writes_do_not_calculate_usage() {
    for optimize_quota in [false, true] {
        // `SCOPED_TRACE(optimize_quota)`: the loop runs with both states.
        let mut f = Fixture::new();
        f.storage = TestingValueStore::new();
        f.storage
            .features_mut()
            .set_enabled(&OPTIMIZE_VALUE_STORE_QUOTA_ENFORCEMENT, optimize_quota);
        let _ = f.storage.set(DEFAULTS, "existing", &f.byte_value_16);
        f.create_storage(100, 50, 5);

        // Usage is calculated with Get() when the feature is disabled, and with
        // CalculateUsage() when it's enabled.

        // Writes that ignore quota shouldn't read the whole store to calculate
        // usage.
        assert!(ok(&f.storage.set(IGNORE_QUOTA, "a", &f.byte_value_256)));
        let mut batch = Dict::new();
        put(&mut batch, "b", &f.byte_value_1);
        assert!(ok(&f.storage.set_multiple(IGNORE_QUOTA, &batch)));
        assert!(ok(&f.storage.remove("b")));
        assert_eq!(0, usage_calculations(&f.storage));

        // Usage is still calculated on demand and includes those writes.
        assert_eq!(281, f.storage.get_bytes_in_use_all());
        assert_eq!(1, usage_calculations(&f.storage));

        // Once calculated, writes that ignore quota keep it up to date.
        assert!(ok(&f.storage.set(IGNORE_QUOTA, "a", &f.byte_value_16)));
        assert_eq!(17, f.storage.get_bytes_in_use_key("a"));
        assert_eq!(41, f.storage.get_bytes_in_use_all());
        assert_eq!(1, usage_calculations(&f.storage));
    }
}

#[test]
fn early_exit_before_commit_discards_staged_quota() {
    let mut f = Fixture::new();
    f.create_storage(40, 20, 2);
    assert!(ok(&f.storage.set(DEFAULTS, "a", &f.byte_value_16)));
    assert_eq!(17, f.storage.get_bytes_in_use_all());

    // Per-item quota failure on the second key discards the first key's staging.
    let mut per_item_fail = Dict::new();
    put(&mut per_item_fail, "a", &f.byte_value_1);
    put(&mut per_item_fail, "b", &f.byte_value_256);
    assert!(!ok(&f.storage.set_multiple(DEFAULTS, &per_item_fail)));
    assert_eq!(17, f.storage.get_bytes_in_use_key("a"));
    assert_eq!(17, f.storage.get_bytes_in_use_all());

    // Backing-store errors after Stage()/Check() also discard staged quota.
    f.storage.set_status_code(StatusCode::OtherError);
    assert!(!ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_16)));
    let mut valid_batch = Dict::new();
    put(&mut valid_batch, "a", &f.byte_value_1);
    put(&mut valid_batch, "b", &f.byte_value_16);
    assert!(!ok(&f.storage.set_multiple(DEFAULTS, &valid_batch)));
    f.storage.set_status_code(StatusCode::Ok);

    assert_eq!(17, f.storage.get_bytes_in_use_key("a"));
    assert_eq!(0, f.storage.get_bytes_in_use_key("b"));
    assert_eq!(17, f.storage.get_bytes_in_use_all());
    assert!(ok(&f.storage.set(DEFAULTS, "b", &f.byte_value_16)));
    assert_eq!(34, f.storage.get_bytes_in_use_all());
}
