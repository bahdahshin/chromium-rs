// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fakes and the fixture of `pref_hash_filter_unittest.cc`.
//!
//! `MockPrefHashStore`, `MockHashStoreContents`, `MockValidationDelegateRecord`
//! and `ResetOnLoadObserver` are the C++ test classes of the same names. The
//! PrefService is built from an in-memory user store, as the C++ fixture
//! builds its `TestingPrefServiceSimple`.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::preferences::public::mojom::preferences::{
    ResetOnLoadObserver, TrackedPreferenceMetadata, TrackedPreferenceMetadata_EnforcementLevel,
    TrackedPreferenceMetadata_PrefTrackingStrategy, TrackedPreferenceMetadata_ValueType,
};
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::{
    TrackedPreferenceValidationDelegate, TrackedPreferenceValidationDelegate_ValueState as ValueState,
};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::pref_filter::PrefFilter;
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_services_s1::os_crypt_async::browser::key_provider::{
    KeyCallback, KeyProvider,
};
use components_services_s1::os_crypt_async::browser::os_crypt_async::{OSCryptAsync, Precedence};
use components_services_s1::os_crypt_async::common::encryptor::{Encryptor, Key};
use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
use crate::test_cipher::FakeCipher;

use crate::features::ENCRYPTED_PREF_HASHING;
use crate::hash_store_contents::HashStoreContents;
use crate::pref_hash_store::PrefHashStore;
use crate::pref_hash_store_transaction::PrefHashStoreTransaction;
use crate::pref_names::{
    PREFERENCE_RESET_TIME, SCHEDULE_TO_FLUSH_TO_DISK, TRACKED_PREFERENCES_RESET,
};

use super::PrefHashFilter;
use crate::interceptable_pref_filter::{InterceptablePrefFilter, SharedInterceptableFilter};

pub const ATOMIC_PREF: &str = "atomic_pref";
pub const ATOMIC_PREF2: &str = "atomic_pref2";
pub const ATOMIC_PREF3: &str = "pref3";
pub const ATOMIC_PREF4: &str = "pref4";
pub const DEPRECATED_TRACKED_DICTIONARY_ENTRY: &str = "dictionary.pref";
pub const DEPRECATED_UNTRACKED_DICTIONARY: &str = "dictionary";
pub const REPORT_ONLY_PREF: &str = "report_only";
pub const REPORT_ONLY_SPLIT_PREF: &str = "report_only_split_pref";
pub const SPLIT_PREF: &str = "split_pref";

/// The three values of `EnforcementLevel` that the fixture's `GetParam()` takes.
pub const ENFORCEMENT_LEVELS: [TrackedPreferenceMetadata_EnforcementLevel; 2] = [
    TrackedPreferenceMetadata_EnforcementLevel::NO_ENFORCEMENT,
    TrackedPreferenceMetadata_EnforcementLevel::ENFORCE_ON_LOAD,
];

/// `kTestTrackedPrefs`.
pub fn test_tracked_prefs() -> Vec<(
    u64,
    &'static str,
    TrackedPreferenceMetadata_EnforcementLevel,
    TrackedPreferenceMetadata_PrefTrackingStrategy,
    TrackedPreferenceMetadata_ValueType,
)> {
    use TrackedPreferenceMetadata_EnforcementLevel as E;
    use TrackedPreferenceMetadata_PrefTrackingStrategy as S;
    use TrackedPreferenceMetadata_ValueType as V;
    vec![
        (0, ATOMIC_PREF, E::ENFORCE_ON_LOAD, S::ATOMIC, V::PERSONAL),
        (
            1,
            REPORT_ONLY_PREF,
            E::NO_ENFORCEMENT,
            S::ATOMIC,
            V::IMPERSONAL,
        ),
        (2, SPLIT_PREF, E::ENFORCE_ON_LOAD, S::SPLIT, V::IMPERSONAL),
        (
            3,
            REPORT_ONLY_SPLIT_PREF,
            E::NO_ENFORCEMENT,
            S::SPLIT,
            V::IMPERSONAL,
        ),
        (
            4,
            ATOMIC_PREF2,
            E::ENFORCE_ON_LOAD,
            S::ATOMIC,
            V::IMPERSONAL,
        ),
        (
            5,
            ATOMIC_PREF3,
            E::ENFORCE_ON_LOAD,
            S::ATOMIC,
            V::IMPERSONAL,
        ),
        (
            6,
            ATOMIC_PREF4,
            E::ENFORCE_ON_LOAD,
            S::ATOMIC,
            V::IMPERSONAL,
        ),
    ]
}

/// `GetConfiguration(max_enforcement_level)`: the test prefs, with each
/// enforcement level capped at `max`.
pub fn configuration(
    max: TrackedPreferenceMetadata_EnforcementLevel,
) -> Vec<TrackedPreferenceMetadata> {
    test_tracked_prefs()
        .into_iter()
        .map(|(reporting_id, name, level, strategy, value_type)| {
            let enforcement_level = if level as i32 > max as i32 {
                max
            } else {
                level
            };
            TrackedPreferenceMetadata {
                reporting_id,
                name: name.to_owned(),
                enforcement_level,
                strategy,
                value_type,
            }
        })
        .collect()
}

/// The tracking strategy that a checked or stored value was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    Atomic,
    Split,
}

/// A value that a transaction was given. `None` is a null pointer in the C++.
pub type Recorded = Option<Value>;

/// The state of a `MockPrefHashStore`, shared with its transactions.
pub struct MockStoreState {
    check_results: BTreeMap<String, ValueState>,
    invalid_keys_results: BTreeMap<String, Vec<String>>,
    stamp_super_mac_result: bool,
    is_super_mac_valid_result: bool,
    store_encrypted_hash_called: bool,
    completion_callback: Option<Box<dyn FnOnce()>>,
    /// The values passed to `CheckValue` and `CheckSplitValue`.
    checked_values: BTreeMap<String, (Recorded, Strategy)>,
    /// The values passed to `StoreHmac` and `StoreSplitHmac`.
    stored_values: BTreeMap<String, (Recorded, Strategy)>,
    transactions_performed: usize,
    transaction_active: bool,
    /// Where the completion callback of a transaction is posted.
    task_queue: TaskQueue,
}

/// `MockPrefHashStore`: a store whose check results the test sets, and which
/// records what the filter checks and stores.
#[derive(Clone)]
pub struct MockPrefHashStore {
    pub state: Rc<RefCell<MockStoreState>>,
}

impl MockPrefHashStore {
    pub fn new(task_queue: TaskQueue) -> Self {
        Self {
            state: Rc::new(RefCell::new(MockStoreState {
                check_results: BTreeMap::new(),
                invalid_keys_results: BTreeMap::new(),
                stamp_super_mac_result: false,
                is_super_mac_valid_result: false,
                store_encrypted_hash_called: false,
                completion_callback: None,
                checked_values: BTreeMap::new(),
                stored_values: BTreeMap::new(),
                transactions_performed: 0,
                transaction_active: false,
                task_queue,
            })),
        }
    }

    /// `SetCheckResult`: the result for `path`, also for the next pass.
    pub fn set_check_result(&self, path: &str, result: ValueState) {
        self.state
            .borrow_mut()
            .check_results
            .insert(path.to_owned(), result);
    }

    /// `SetInvalidKeysResult`. `path` must have a changed result.
    pub fn set_invalid_keys_result(&self, path: &str, invalid_keys: &[&str]) {
        let mut state = self.state.borrow_mut();
        let result = state.check_results.get(path).copied();
        assert!(matches!(
            result,
            Some(
                ValueState::CHANGED_HMAC
                    | ValueState::CHANGED_ENCRYPTED
                    | ValueState::CHANGED_VIA_HMAC_FALLBACK
            )
        ));
        state.invalid_keys_results.insert(
            path.to_owned(),
            invalid_keys.iter().map(|k| (*k).to_owned()).collect(),
        );
    }

    pub fn set_stamp_super_mac_result(&self, result: bool) {
        self.state.borrow_mut().stamp_super_mac_result = result;
    }

    pub fn transactions_performed(&self) -> usize {
        self.state.borrow().transactions_performed
    }

    pub fn checked_paths_count(&self) -> usize {
        self.state.borrow().checked_values.len()
    }

    pub fn stored_paths_count(&self) -> usize {
        self.state.borrow().stored_values.len()
    }

    /// `checked_value(path)`: the value and strategy of the last check, or
    /// `None` if `path` was not checked.
    pub fn checked_value(&self, path: &str) -> Option<(Recorded, Strategy)> {
        self.state.borrow().checked_values.get(path).cloned()
    }

    /// `stored_value(path)`: the value and strategy of the last store.
    pub fn stored_value(&self, path: &str) -> Option<(Recorded, Strategy)> {
        self.state.borrow().stored_values.get(path).cloned()
    }

    /// `StoreEncryptedHashCalled()`.
    pub fn store_encrypted_hash_called(&self) -> bool {
        self.state.borrow().store_encrypted_hash_called
    }

    /// `ClearTestState()`: forgets the checked values. The C++ keeps the
    /// store-called flag, and so does this.
    pub fn clear_test_state(&self) {
        self.state.borrow_mut().checked_values.clear();
    }

    /// `SetTransactionCompletionCallback`. The callback is posted to the task
    /// queue when the next transaction ends.
    pub fn set_transaction_completion_callback(&self, callback: Box<dyn FnOnce()>) {
        self.state.borrow_mut().completion_callback = Some(callback);
    }

    fn record_check_value(&self, path: &str, value: Recorded, strategy: Strategy) -> ValueState {
        let mut state = self.state.borrow_mut();
        state
            .checked_values
            .insert(path.to_owned(), (value, strategy));
        state
            .check_results
            .get(path)
            .copied()
            .unwrap_or(ValueState::UNCHANGED_HMAC)
    }

    fn record_store_hash(&self, path: &str, value: Recorded, strategy: Strategy) {
        self.state
            .borrow_mut()
            .stored_values
            .insert(path.to_owned(), (value, strategy));
    }

    fn clear_store_hash(&self, path: &str) {
        self.state.borrow_mut().stored_values.remove(path);
    }
}

fn split_to_value(split: Option<&Dict>) -> Recorded {
    split.map(|d| Value::Dict(d.clone()))
}

impl PrefHashStore for MockPrefHashStore {
    fn begin_transaction<'a>(
        &self,
        _storage: &'a mut dyn HashStoreContents,
        _encryptor: Option<Arc<Encryptor>>,
    ) -> Box<dyn PrefHashStoreTransaction + 'a> {
        {
            let mut state = self.state.borrow_mut();
            assert!(!state.transaction_active, "one transaction at a time");
            state.transaction_active = true;
        }
        Box::new(MockTransaction {
            store: self.clone(),
        })
    }

    fn begin_transaction_without_encryptor<'a>(
        &self,
        storage: &'a mut dyn HashStoreContents,
    ) -> Box<dyn PrefHashStoreTransaction + 'a> {
        self.begin_transaction(storage, None)
    }

    fn compute_hmac(&self, path: &str, _value: Option<&Value>) -> String {
        format!("atomic mac for: {path}")
    }

    fn compute_split_hmacs(&self, path: &str, split_values: Option<&Dict>) -> Dict {
        let mut macs = Dict::new();
        if let Some(split) = split_values {
            for key in split.keys() {
                macs.insert(
                    key.clone(),
                    Value::String(format!("split mac for: {path}/{key}")),
                );
            }
        }
        macs
    }

    fn compute_encrypted_hash(
        &self,
        path: &str,
        _value: Option<&Value>,
        _encryptor: &Encryptor,
    ) -> String {
        format!("encrypted atomic hash for: {path}")
    }

    fn compute_encrypted_hash_dict(
        &self,
        path: &str,
        _dict: Option<&Dict>,
        _encryptor: &Encryptor,
    ) -> String {
        format!("encrypted atomic hash for dict: {path}")
    }

    fn compute_split_encrypted_hashes(
        &self,
        path: &str,
        split_values: Option<&Dict>,
        _encryptor: &Encryptor,
    ) -> Dict {
        let mut hashes = Dict::new();
        if let Some(split) = split_values {
            for key in split.keys() {
                hashes.insert(
                    key.clone(),
                    Value::String(format!("encrypted split hash for: {path}/{key}")),
                );
            }
        }
        hashes
    }
}

/// `MockPrefHashStore::MockPrefHashStoreTransaction`.
struct MockTransaction {
    store: MockPrefHashStore,
}

impl Drop for MockTransaction {
    fn drop(&mut self) {
        let mut state = self.store.state.borrow_mut();
        state.transaction_active = false;
        state.transactions_performed += 1;
        if let Some(callback) = state.completion_callback.take() {
            // Post the callback to avoid re-entrancy, as the C++ does.
            state.task_queue.post(callback);
        }
    }
}

impl PrefHashStoreTransaction for MockTransaction {
    fn get_store_uma_suffix(&self) -> &'static str {
        "unused"
    }

    fn check_value(
        &self,
        path: &str,
        initial_value: Option<&Value>,
        _reporting_id: Option<usize>,
    ) -> ValueState {
        self.store
            .record_check_value(path, initial_value.cloned(), Strategy::Atomic)
    }

    fn store_hmac(&mut self, path: &str, value: Option<&Value>) {
        self.store
            .record_store_hash(path, value.cloned(), Strategy::Atomic);
    }

    fn check_split_value(
        &self,
        path: &str,
        initial_split_value: Option<&Dict>,
        invalid_keys: &mut Vec<String>,
        _reporting_id: Option<usize>,
    ) -> ValueState {
        assert!(invalid_keys.is_empty());
        if let Some(keys) = self.store.state.borrow().invalid_keys_results.get(path) {
            invalid_keys.extend(keys.iter().cloned());
        }
        self.store
            .record_check_value(path, split_to_value(initial_split_value), Strategy::Split)
    }

    fn store_split_hmac(&mut self, path: &str, split_value: Option<&Dict>) {
        self.store
            .record_store_hash(path, split_to_value(split_value), Strategy::Split);
    }

    fn has_authenticator(&self, _path: &str) -> bool {
        panic!("Unexpected call.");
    }

    fn import_auth_data(&mut self, _path: &str, _auth_data: &Value) {
        panic!("Unexpected call.");
    }

    fn clear_authenticators(&mut self, path: &str) {
        // Allowed: the deprecated tracked prefs cleanup calls it.
        self.store.clear_store_hash(path);
    }

    fn is_super_hmac_valid(&self) -> bool {
        self.store.state.borrow().is_super_mac_valid_result
    }

    fn stamp_super_hmac(&mut self) -> bool {
        self.store.state.borrow().stamp_super_mac_result
    }

    fn record_super_encrypted_hash_result(&self) {}

    fn clear_encrypted_hash(&mut self, path: &str) {
        self.store.clear_store_hash(path);
    }

    fn store_encrypted_hash(&mut self, path: &str, value: Option<&Value>) {
        self.store.state.borrow_mut().store_encrypted_hash_called = true;
        // A simple mock: record it like a normal store, as the C++ does.
        self.store
            .record_store_hash(path, value.cloned(), Strategy::Atomic);
    }

    fn store_split_encrypted_hash(&mut self, path: &str, value: Option<&Dict>) {
        self.store.state.borrow_mut().store_encrypted_hash_called = true;
        self.store
            .record_store_hash(path, split_to_value(value), Strategy::Split);
    }

    fn get_encrypted_hash(&self, _path: &str) -> Option<String> {
        None
    }

    fn get_hmac(&self, _path: &str) -> Option<String> {
        None
    }

    fn has_encrypted_hash(&self, _path: &str) -> bool {
        false
    }
}

/// The state of a `MockHashStoreContents`. Copies made by `make_copy` share
/// it, as the C++ copies forward to their origin mock.
#[derive(Default)]
pub struct MockContentsState {
    dictionary: Dict,
    removed_entries: BTreeSet<String>,
    super_encrypted_hash: String,
}

/// `MockHashStoreContents`.
#[derive(Clone)]
pub struct MockHashStoreContents {
    pub state: Rc<RefCell<MockContentsState>>,
}

impl MockHashStoreContents {
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(MockContentsState::default())),
        }
    }

    /// `stored_hashes_count()`.
    pub fn stored_hashes_count(&self) -> usize {
        self.state.borrow().dictionary.len()
    }

    /// `cleared_paths_count()`.
    pub fn cleared_paths_count(&self) -> usize {
        self.state.borrow().removed_entries.len()
    }

    /// `GetStoredMac(path)`: the stored MAC of an atomic preference.
    pub fn get_stored_mac(&self, path: &str) -> String {
        match self.state.borrow().dictionary.get(path) {
            Some(Value::String(mac)) => mac.clone(),
            Some(other) => panic!("the MAC is not a string: {other:?}"),
            None => String::new(),
        }
    }

    /// `GetStoredSplitMac(path, split_path)`.
    pub fn get_stored_split_mac(&self, path: &str, split_path: &str) -> String {
        let state = self.state.borrow();
        match state.dictionary.get(path) {
            None => String::new(),
            Some(Value::Dict(split)) => match split.get(split_path) {
                Some(Value::String(mac)) => mac.clone(),
                Some(other) => panic!("the MAC is not a string: {other:?}"),
                None => String::new(),
            },
            Some(other) => panic!("the split MACs are not a dictionary: {other:?}"),
        }
    }
}

impl Default for MockHashStoreContents {
    fn default() -> Self {
        Self::new()
    }
}

impl HashStoreContents for MockHashStoreContents {
    fn is_copyable(&self) -> bool {
        true
    }

    fn make_copy(&self) -> Box<dyn HashStoreContents> {
        Box::new(self.clone())
    }

    fn get_uma_suffix(&self) -> &'static str {
        "Unused"
    }

    fn reset(&mut self) {
        panic!("Unexpected call.");
    }

    fn get_atomic_pref_authenticator(&self, _path: &str) -> Option<String> {
        panic!("Unexpected call.");
    }

    fn get_split_pref_authenticators(&self, _path: &str) -> Option<BTreeMap<String, String>> {
        panic!("Unexpected call.");
    }

    fn set_atomic_pref_authenticator(&mut self, path: &str, value: &str) {
        self.state
            .borrow_mut()
            .dictionary
            .insert(path.to_owned(), Value::String(value.to_owned()));
    }

    fn set_split_pref_authenticator(&mut self, path: &str, split_path: &str, value: &str) {
        set_by_dotted_path(
            &mut self.state.borrow_mut().dictionary,
            &format!("{path}.{split_path}"),
            Value::String(value.to_owned()),
        );
    }

    fn import_authenticator(&mut self, _path: &str, _in_value: &Value) {
        panic!("Unexpected call.");
    }

    fn remove_authenticator(&mut self, path: &str) -> bool {
        // Don't expect the same pref to be cleared more than once.
        let inserted = self
            .state
            .borrow_mut()
            .removed_entries
            .insert(path.to_owned());
        assert!(inserted, "{path} was cleared twice");
        true
    }

    fn supports_super_authenticator(&self) -> bool {
        false
    }

    fn get_contents(&self) -> Option<&Dict> {
        panic!("Unexpected call.");
    }

    fn get_super_hmac(&self) -> String {
        panic!("Unexpected call.");
    }

    fn set_super_hmac(&mut self, _super_mac: &str) {
        panic!("Unexpected call.");
    }

    fn get_super_encrypted_hash(&self) -> String {
        self.state.borrow().super_encrypted_hash.clone()
    }

    fn set_super_encrypted_hash(&mut self, super_encrypted_hash: &str) {
        self.state.borrow_mut().super_encrypted_hash = super_encrypted_hash.to_owned();
    }
}

/// `MockValidationDelegateRecord::ValidationEvent`.
#[derive(Clone, Debug)]
pub struct ValidationEvent {
    pub pref_path: String,
    pub value_state: ValueState,
    pub external_validation_value_state: ValueState,
    pub is_personal: bool,
    pub strategy: Strategy,
}

/// `MockValidationDelegate` and its `MockValidationDelegateRecord`.
pub struct MockValidationDelegate {
    pub events: Rc<RefCell<Vec<ValidationEvent>>>,
}

impl MockValidationDelegate {
    /// `CountValidationsOfState`.
    pub fn count_validations_of_state(&self, state: ValueState) -> usize {
        self.events
            .borrow()
            .iter()
            .filter(|e| e.value_state == state)
            .count()
    }

    /// `CountExternalValidationsOfState`.
    pub fn count_external_validations_of_state(&self, state: ValueState) -> usize {
        self.events
            .borrow()
            .iter()
            .filter(|e| e.external_validation_value_state == state)
            .count()
    }

    /// `recorded_validations_count()`.
    pub fn recorded_validations_count(&self) -> usize {
        self.events.borrow().len()
    }

    /// `GetEventForPath`: the last event for `path`.
    pub fn event_for_path(&self, path: &str) -> Option<ValidationEvent> {
        self.events
            .borrow()
            .iter()
            .rev()
            .find(|e| e.pref_path == path)
            .cloned()
    }
}

impl TrackedPreferenceValidationDelegate for MockValidationDelegate {
    fn on_atomic_preference_validation(
        &self,
        pref_path: String,
        _value: Option<Value>,
        value_state: ValueState,
        external_validation_value_state: ValueState,
        is_personal: bool,
    ) {
        self.events.borrow_mut().push(ValidationEvent {
            pref_path,
            value_state,
            external_validation_value_state,
            is_personal,
            strategy: Strategy::Atomic,
        });
    }

    fn on_split_preference_validation(
        &self,
        pref_path: String,
        _invalid_keys: Vec<String>,
        _external_validation_invalid_keys: Vec<String>,
        value_state: ValueState,
        external_validation_value_state: ValueState,
        is_personal: bool,
    ) {
        self.events.borrow_mut().push(ValidationEvent {
            pref_path,
            value_state,
            external_validation_value_state,
            is_personal,
            strategy: Strategy::Split,
        });
    }
}

/// `PrefHashFilterTest::OnResetOnLoad`: a reset may be reported only once.
#[derive(Default)]
pub struct ResetRecorder {
    recorded: Cell<bool>,
}

impl ResetRecorder {
    pub fn recorded(&self) -> bool {
        self.recorded.get()
    }
}

impl ResetOnLoadObserver for ResetRecorder {
    fn on_reset_on_load(&self) {
        // As-is `reset_recorded_` is only designed to remember a single reset.
        assert!(!self.recorded.get(), "a reset was recorded twice");
        self.recorded.set(true);
    }
}

/// A user pref store that keeps its values in memory. It is always loaded.
#[derive(Default)]
pub struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        self.report_value_changed(key, flags);
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn remove_value(&self, key: &str, flags: u32) {
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// `PrefHashFilterTest`: the filter with its mocks, and the PrefService that
/// the filter is given.
pub struct Fixture {
    pub task_queue: TaskQueue,
    pub filter: Rc<RefCell<PrefHashFilter>>,
    pub mock_pref_hash_store: MockPrefHashStore,
    pub mock_external_validation_pref_hash_store: MockPrefHashStore,
    pub mock_external_validation_hash_store_contents: MockHashStoreContents,
    pub validation: MockValidationDelegate,
    pub reset: Rc<ResetRecorder>,
    _pref_service: Rc<PrefService>,
    pub pref_service_weak: Weak<PrefService>,
    pub pref_store_contents: Dict,
    pub prefs_altered: Rc<Cell<Option<bool>>>,
    pub histograms: Histograms,
    level: TrackedPreferenceMetadata_EnforcementLevel,
    /// The OSCrypt of the filter. The C++ fixture keeps it as
    /// `test_os_crypt_async_`, and the filter's callbacks refer to it.
    _os_crypt: Option<OSCryptAsync>,
}

/// How the test OSCrypt gives its encryptor: `InitializeSyncOSCrypt` and
/// `InitializeAsyncOSCrypt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsCryptMode {
    /// The key is given at once, so the encryptor is ready in the constructor.
    Sync,
    /// The key is given from a task of the task queue.
    Async,
}

/// The tag of the one key of the test OSCrypt.
const TEST_KEY_TAG: &str = "test_key";

/// A key provider with one key, which is used for encryption.
struct TestKeyProvider {
    queue: Option<TaskQueue>,
}

impl KeyProvider for TestKeyProvider {
    fn get_key(&self, callback: KeyCallback) {
        let key = Key::new(&[0x5a; Key::AES256_GCM_KEY_SIZE], Algorithm::kAES256GCM);
        match &self.queue {
            None => callback(TEST_KEY_TAG.to_owned(), Ok(key)),
            Some(queue) => {
                queue.post(move || callback(TEST_KEY_TAG.to_owned(), Ok(key)));
            }
        }
    }

    fn use_for_encryption(&self) -> bool {
        true
    }
}

/// `GetTestOSCryptAsyncForTesting(is_sync)`: an OSCrypt with one key.
pub fn test_os_crypt(mode: OsCryptMode, task_queue: &TaskQueue) -> OSCryptAsync {
    let queue = match mode {
        OsCryptMode::Sync => None,
        OsCryptMode::Async => Some(task_queue.clone()),
    };
    let providers: Vec<(Precedence, Box<dyn KeyProvider>)> =
        vec![(10, Box::new(TestKeyProvider { queue }))];
    OSCryptAsync::new(providers, Arc::new(FakeCipher), Histograms::default())
}

/// Builds the PrefService that the fixture's `SetUp` registers its prefs in,
/// with an in-memory user store.
pub fn new_pref_service() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    registry.register_preference(
        PREFERENCE_RESET_TIME,
        Value::String("0".to_owned()),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        TRACKED_PREFERENCES_RESET,
        Value::List(Vec::new()),
        0,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        SCHEDULE_TO_FLUSH_TO_DISK,
        Value::String("0".to_owned()),
        0,
        RegisteredPrefType::Other,
    );
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

impl Fixture {
    /// `SetUp()` with `enable_encrypted_hashing` off, as `Reset()` does.
    pub fn new(level: TrackedPreferenceMetadata_EnforcementLevel) -> Self {
        Self::with_feature(level, false)
    }

    /// `ResetImpl(enable_encrypted_hashing_feature, ...)` for the store setup
    /// without OSCrypt. With the feature on, the filter posts its deferred
    /// tasks until an encryptor arrives.
    pub fn with_feature(
        level: TrackedPreferenceMetadata_EnforcementLevel,
        encrypted_hashing: bool,
    ) -> Self {
        Self::build(level, encrypted_hashing, None, None)
    }

    /// `ResetImpl` and `InitializePrefHashFilter`: the filter with the feature
    /// `encrypted_hashing`, the OSCrypt `os_crypt` if given, and the tracked
    /// preferences `tracked` (the test configuration if `None`).
    pub fn build(
        level: TrackedPreferenceMetadata_EnforcementLevel,
        encrypted_hashing: bool,
        os_crypt: Option<OsCryptMode>,
        tracked: Option<Vec<TrackedPreferenceMetadata>>,
    ) -> Self {
        let task_queue = TaskQueue::default();
        let os_crypt = os_crypt.map(|mode| test_os_crypt(mode, &task_queue));
        let (tracked, reporting_ids_count) = match tracked {
            Some(custom) => {
                let count = custom.len();
                (custom, count)
            }
            None => (configuration(level), test_tracked_prefs().len()),
        };
        let mut features = FeatureList::default();
        features.set_enabled(&ENCRYPTED_PREF_HASHING, encrypted_hashing);
        let mock_pref_hash_store = MockPrefHashStore::new(task_queue.clone());
        let mock_external_validation_pref_hash_store = MockPrefHashStore::new(task_queue.clone());
        let mock_external_validation_hash_store_contents = MockHashStoreContents::new();
        let events = Rc::new(RefCell::new(Vec::new()));
        let validation_delegate: Rc<dyn TrackedPreferenceValidationDelegate> =
            Rc::new(MockValidationDelegate {
                events: Rc::clone(&events),
            });
        let reset = Rc::new(ResetRecorder::default());
        let reset_observer: Rc<dyn ResetOnLoadObserver> = reset.clone();
        let pref_service = new_pref_service();
        let histograms = Histograms::default();
        let pref_service_weak = Rc::downgrade(&pref_service);
        let filter = PrefHashFilter::new(
            Box::new(mock_pref_hash_store.clone()),
            Some((
                Box::new(mock_external_validation_pref_hash_store.clone())
                    as Box<dyn PrefHashStore>,
                Box::new(mock_external_validation_hash_store_contents.clone())
                    as Box<dyn HashStoreContents>,
            )),
            &tracked,
            Some(reset_observer),
            Some(validation_delegate),
            reporting_ids_count,
            os_crypt.as_ref(),
            task_queue.clone(),
            &features,
            histograms.clone(),
        );
        let fixture = Self {
            task_queue,
            filter,
            mock_pref_hash_store,
            mock_external_validation_pref_hash_store,
            mock_external_validation_hash_store_contents,
            validation: MockValidationDelegate { events },
            reset,
            _pref_service: pref_service,
            pref_service_weak,
            pref_store_contents: Dict::new(),
            prefs_altered: Rc::new(Cell::new(None)),
            histograms,
            level,
            _os_crypt: os_crypt,
        };
        let weak = fixture.pref_service_weak.clone();
        fixture
            .filter
            .borrow_mut()
            .set_pref_service(Some(&weak as &dyn Any));
        fixture
    }

    /// Gives the filter `service` as the live PrefService, as `SetPrefService`
    /// does in the C++ tests.
    pub fn set_live_pref_service(&mut self, service: Rc<PrefService>) {
        self._pref_service = service;
        self.pref_service_weak = Rc::downgrade(&self._pref_service);
        let weak = self.pref_service_weak.clone();
        self.filter
            .borrow_mut()
            .set_pref_service(Some(&weak as &dyn Any));
    }

    /// `VerifyRecordedReset`: runs the queue, then checks the report and the
    /// reset time in the contents.
    pub fn verify_recorded_reset(&self, reset_expected: bool) {
        self.task_queue.run_until_idle();
        assert_eq!(reset_expected, self.reset.recorded());
        assert_eq!(
            reset_expected,
            find_by_dotted_path(&self.pref_store_contents, PREFERENCE_RESET_TIME).is_some()
        );
    }

    /// `DoFilterOnLoad(expected_final_prefs_altered)`: hands the contents to
    /// the filter, and takes them back from the post callback.
    pub fn do_filter_on_load(&mut self, expected_final_prefs_altered: bool) {
        self.start_filter_on_load(expected_final_prefs_altered);
        self.task_queue.run_until_idle();
    }

    /// `FilterOnLoad(GetPrefsBack, contents)` without running the task queue,
    /// so that a test can check the state before the deferred tasks run.
    pub fn start_filter_on_load(&mut self, expected_final_prefs_altered: bool) {
        let contents = std::mem::take(&mut self.pref_store_contents);
        let out = Rc::new(RefCell::new(None::<Dict>));
        let out_for_callback = Rc::clone(&out);
        let altered = Rc::clone(&self.prefs_altered);
        let mut shared = SharedInterceptableFilter(Rc::clone(&self.filter));
        shared.filter_on_load(
            Box::new(move |prefs, prefs_altered| {
                // `GetPrefsBack`.
                *out_for_callback.borrow_mut() = Some(prefs);
                altered.set(Some(prefs_altered));
            }),
            contents,
        );
        assert_eq!(self.prefs_altered.get(), Some(expected_final_prefs_altered));
        self.pref_store_contents = out.borrow_mut().take().unwrap_or_default();
    }

    /// The enforcement level of the fixture's configuration.
    pub fn level(&self) -> TrackedPreferenceMetadata_EnforcementLevel {
        self.level
    }

    /// Sets a value in the contents, by dotted path.
    pub fn set_contents(&mut self, path: &str, value: Value) {
        set_by_dotted_path(&mut self.pref_store_contents, path, value);
    }

    /// `HistogramTester::ExpectBucketCount`.
    pub fn expect_bucket_count(&self, name: &str, sample: i64, count: usize) {
        assert_eq!(count, self.histograms.count(name, sample), "{name}");
    }

    /// `HistogramTester::ExpectTotalCount`.
    pub fn expect_total_count(&self, name: &str, count: usize) {
        assert_eq!(count, self.histograms.total(name), "{name}");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // `TearDown`: breaks the dependency on the PrefService.
        self.filter.borrow_mut().set_pref_service(None);
    }
}
