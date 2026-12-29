// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/pref_hash_filter.h` and `.cc`.
//!
//! The filter intercepts preference values as they are loaded, checks them
//! with a [`PrefHashStore`], and keeps the stored hashes up to date.
//!
//! ## Differences from the C++
//!
//! - The C++ class is used through `unique_ptr` and `AsWeakPtr`. Here
//!   [`PrefHashFilter::new`] returns `Rc<RefCell<PrefHashFilter>>`. Use it
//!   through [`SharedInterceptableFilter`], which implements `PrefFilter`.
//!   Callbacks hold a `Weak` to the filter.
//! - The C++ `DeferredSequencedTaskRunner` is [`DeferredTasks`]: posts wait
//!   until `on_encryptor_received` starts them, and then go to the
//!   `TaskQueue` that the constructor was given.
//! - The `PrefService` is held through a `Weak` pointer, which the caller
//!   passes to `set_pref_service` as a `&Weak<PrefService>` in an `&dyn Any`.
//! - Histogram samples go to the [`Histograms`] given to the constructor.
//! - The C++ `base::DictValue` store contents are a `Dict`. A transaction
//!   needs its contents as a `&mut` borrow, so [`with_hash_transaction`] moves
//!   the `protection` entry out of the dictionary for the length of the
//!   transaction, and moves it back afterwards. Tracked preferences must not
//!   have a path under `protection`.
//! - The tracked preferences are in a `BTreeMap`, not an
//!   `absl::flat_hash_map`. Their iteration order is therefore sorted by path.
//! - The C++ `GetDeprecatedPrefs()` list is only set on Windows. It is empty
//!   here, and the setter `set_deprecated_prefs_for_testing` changes it for
//!   the current thread only.
//! - Deleting the entries of the external store uses the same callbacks as
//!   the C++, but the pre-write and post-write callbacks share their state
//!   with `Rc<RefCell<_>>`.

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use chromium_mojom::services::preferences::public::mojom::preferences::{
    ResetOnLoadObserver, TrackedPreferenceMetadata, TrackedPreferenceMetadata_PrefTrackingStrategy,
};
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::TrackedPreferenceValidationDelegate;
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::pref_filter::{OnWriteCallbackPair, PostFilterOnLoadCallback};
use components_prefs_s1::ValueType;
use components_prefs_s2::pref_registry_syncable::PrefRegistrySyncable;
use components_prefs_s2::pref_service::PrefService;
use components_services_s1::os_crypt_async::browser::os_crypt_async::OSCryptAsync;
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

use crate::dictionary_hash_store_contents::DictionaryHashStoreContents;
use crate::features::ENCRYPTED_PREF_HASHING;
use crate::hash_store_contents::HashStoreContents;
use crate::interceptable_pref_filter::{InterceptState, InterceptablePrefFilter};
use crate::pref_hash_store::PrefHashStore;
use crate::pref_hash_store_transaction::PrefHashStoreTransaction;
use crate::pref_names::{
    PREFERENCE_RESET_TIME, SCHEDULE_TO_FLUSH_TO_DISK, TRACKED_PREFERENCES_RESET,
};
use crate::tracked_atomic_preference::TrackedAtomicPreference;
use crate::tracked_preference::{TrackedPreference, TrackedPreferenceType};
use crate::tracked_preference_histogram_names as names;
use crate::tracked_split_preference::TrackedSplitPreference;

/// The key of the authenticators. Every entry that the hash store keeps is
/// under it.
const PROTECTION_KEY: &str = "protection";

/// `PrefHashFilter::StoreContentsPair`: a hash store and the contents it
/// reads and writes. Both are given when external validation is on.
pub type StoreContentsPair = (Box<dyn PrefHashStore>, Box<dyn HashStoreContents>);

thread_local! {
    /// `GetDeprecatedPrefs()`. The C++ list has entries only on Windows.
    static DEPRECATED_PREFS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// `GetValueTypeString()`.
fn value_type_string(value_type: ValueType) -> &'static str {
    match value_type {
        ValueType::None => "None",
        ValueType::Bool => "Boolean",
        ValueType::Int => "Integer",
        ValueType::Double => "Double",
        ValueType::String => "String",
        ValueType::List => "List",
        ValueType::Dict => "Dictionary",
    }
}

/// `CleanupDeprecatedTrackedPreferences()`.
fn cleanup_deprecated_tracked_preferences(
    pref_store_contents: &mut Dict,
    hash_store_transaction: &mut dyn PrefHashStoreTransaction,
) {
    let deprecated = DEPRECATED_PREFS.with(|prefs| prefs.borrow().clone());
    for key in &deprecated {
        remove_by_dotted_path(pref_store_contents, key);
        hash_store_transaction.clear_authenticators(key);
    }
}

/// `ClearFromExternalStore()`: removes the authenticators of the changed paths.
fn clear_from_external_store(
    external_contents: &mut dyn HashStoreContents,
    changed_paths_and_macs: &Dict,
) {
    for changed_path in changed_paths_and_macs.keys() {
        external_contents.remove_authenticator(changed_path);
    }
}

/// `FlushToExternalStore()`: writes the authenticators of the changed paths,
/// if the write succeeded.
fn flush_to_external_store(
    external_contents: &mut dyn HashStoreContents,
    changed_paths_and_macs: &Dict,
    write_success: bool,
) {
    if !write_success {
        return;
    }
    for (changed_path, auth_data) in changed_paths_and_macs {
        match auth_data {
            Value::Dict(split_values) => {
                for (split_path, split_authenticator) in split_values {
                    if let Some(split_authenticator) = split_authenticator.as_str() {
                        external_contents.set_split_pref_authenticator(
                            changed_path,
                            split_path,
                            split_authenticator,
                        );
                    }
                }
            }
            Value::String(authenticator) => {
                external_contents.set_atomic_pref_authenticator(changed_path, authenticator);
            }
            _ => {}
        }
    }
}

/// `base::DictValue::FindList` followed by `Clone`, for the reset list of the
/// dictionary. The key is not a dotted path.
fn clone_reset_list(pref_store_contents: &Dict) -> Option<List> {
    pref_store_contents
        .get(TRACKED_PREFERENCES_RESET)
        .and_then(Value::as_list)
        .cloned()
}

/// The time as `Time::ToInternalValue()` gives it, in microseconds.
fn internal_value(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// Runs `f` with a transaction on `store`, which reads and writes the
/// authenticators in `contents`, and with `contents` itself.
///
/// The authenticators are kept under the `protection` key. That entry is moved
/// out of `contents` while `f` runs, so `f` can use `contents` and the
/// transaction at once. It is moved back when `f` returns.
fn with_hash_transaction<R>(
    store: &dyn PrefHashStore,
    contents: &mut Dict,
    encryptor: Option<Arc<Encryptor>>,
    f: impl FnOnce(&mut dyn PrefHashStoreTransaction, &mut Dict) -> R,
) -> R {
    let mut storage = Dict::new();
    if let Some(protection) = contents.remove(PROTECTION_KEY) {
        storage.insert(PROTECTION_KEY.to_owned(), protection);
    }
    let result = {
        let mut hash_contents = DictionaryHashStoreContents::new(&mut storage);
        let mut transaction = store.begin_transaction(&mut hash_contents, encryptor);
        f(transaction.as_mut(), contents)
    };
    if let Some(protection) = storage.remove(PROTECTION_KEY) {
        contents.insert(PROTECTION_KEY.to_owned(), protection);
    }
    result
}

/// The C++ `DeferredSequencedTaskRunner`. Tasks posted before `start` wait,
/// and go to the task queue when `start` runs.
#[derive(Default)]
pub struct DeferredTasks {
    started: bool,
    pending: Vec<Box<dyn FnOnce()>>,
}

impl DeferredTasks {
    /// `PostTask`: runs `task` on `queue` once started.
    fn post(&mut self, queue: &TaskQueue, task: Box<dyn FnOnce()>) {
        if self.started {
            queue.post(task);
        } else {
            self.pending.push(task);
        }
    }

    /// `Start()`: posts the waiting tasks to `queue`, in order.
    fn start(&mut self, queue: &TaskQueue) {
        self.started = true;
        for task in self.pending.drain(..) {
            queue.post(task);
        }
    }
}

/// `PrefHashFilter`.
pub struct PrefHashFilter {
    /// The `WeakPtrFactory` of the C++ class. It is set by `Rc::new_cyclic`.
    self_weak: Weak<RefCell<PrefHashFilter>>,
    intercept_state: InterceptState,
    pref_hash_store: Box<dyn PrefHashStore>,
    external_validation_hash_store_pair: Option<StoreContentsPair>,
    reset_on_load_observer: Option<Rc<dyn ResetOnLoadObserver>>,
    tracked_paths: BTreeMap<String, Box<dyn TrackedPreference>>,
    /// The paths whose values changed since the last `filter_serialize_data`.
    /// Each one is a key of `tracked_paths`.
    changed_paths: BTreeSet<String>,
    /// The paths migrated during `FilterOnLoad`, such as initial preferences.
    migrated_paths: Vec<String>,
    reset_metric_recorded: bool,
    task_queue: TaskQueue,
    deferred_task_runner: DeferredTasks,
    histograms: Histograms,
    pref_service: Option<Weak<PrefService>>,
    encrypted_hashing_enabled: bool,
    encryptor: Option<Arc<Encryptor>>,
    on_deferred_revalidation_complete_for_testing: Option<Box<dyn FnOnce()>>,
    /// Callbacks left by `finalize_filter_on_load`, run once the filter is no
    /// longer borrowed.
    callbacks_after_finalize: Vec<Box<dyn FnOnce()>>,
}

/// The changes to the live PrefService that a deferred revalidation makes.
/// [`DeferredUpdates::apply`] makes them after the filter is no longer
/// borrowed, because a change of the PrefService can call back into the filter.
struct DeferredUpdates {
    pref_service: Rc<PrefService>,
    /// The preferences to set to their corrected values, or to clear.
    corrected_values: Vec<(String, Option<Value>)>,
    /// The reset list to apply, if a preference was reset. The inner `None`
    /// clears the list.
    reset_list: Option<Option<List>>,
    pref_to_write: &'static str,
    now: Time,
    on_complete: Option<Box<dyn FnOnce()>>,
}

impl DeferredUpdates {
    /// Makes the changes, in the order of the C++, and then runs the callback
    /// for testing.
    fn apply(self) {
        for (path, value) in self.corrected_values {
            match value {
                Some(value) => self.pref_service.set(&path, value),
                None => self.pref_service.clear_pref(&path),
            }
        }
        if let Some(reset_list) = self.reset_list {
            update_reset_list(Some(self.pref_service.as_ref()), reset_list);
        }
        self.pref_service
            .set_string(self.pref_to_write, &internal_value(self.now).to_string());
        if let Some(callback) = self.on_complete {
            callback();
        }
    }
}

/// `UpdateTrackedPreferencesResetListInPrefStore()`: applies the reset list to
/// the live PrefService, or clears it when `reset_list` is `None`.
///
/// # Panics
///
/// Panics outside tests if there is no PrefService (CHECK_IS_TEST).
fn update_reset_list(pref_service: Option<&PrefService>, reset_list: Option<List>) {
    let Some(pref_service) = pref_service else {
        // This path is hit by a test that reads the store before a PrefService
        // is associated with the filter.
        if !cfg!(test) {
            panic!("CHECK_IS_TEST: no PrefService is set");
        }
        return;
    };
    match reset_list {
        Some(list) => pref_service.set_list(TRACKED_PREFERENCES_RESET, list),
        None => pref_service.clear_pref(TRACKED_PREFERENCES_RESET),
    }
}

impl PrefHashFilter {
    /// Constructs a `PrefHashFilter` that tracks `tracked_preferences`, with
    /// `pref_hash_store` to check and store hashes.
    ///
    /// `reset_on_load_observer` is told when a reset happens in `FilterOnLoad`.
    /// `delegate` is told the status of each preference as it is checked. The
    /// tracked preferences keep their own clones of it.
    /// `external_validation_hash_store_pair`, when given, is used for extra
    /// validation without resets. `os_crypt`, when given, provides the
    /// encryptor for the OS-encrypted hashes, if `ENCRYPTED_PREF_HASHING` is
    /// enabled in `features`. The encryptor may arrive later.
    /// `reporting_ids_count` is the number of all reporting IDs.
    ///
    /// # Panics
    ///
    /// Panics if `reporting_ids_count` is more than 100, as the C++ `CHECK_LE`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        pref_hash_store: Box<dyn PrefHashStore>,
        external_validation_hash_store_pair: Option<StoreContentsPair>,
        tracked_preferences: &[TrackedPreferenceMetadata],
        reset_on_load_observer: Option<Rc<dyn ResetOnLoadObserver>>,
        delegate: Option<Rc<dyn TrackedPreferenceValidationDelegate>>,
        reporting_ids_count: usize,
        os_crypt: Option<&OSCryptAsync>,
        task_queue: TaskQueue,
        features: &FeatureList,
        histograms: Histograms,
    ) -> Rc<RefCell<Self>> {
        // For base::UmaHistogramExactLinear, the number of tracked histograms
        // must be 100 or below.
        assert!(
            reporting_ids_count <= 100,
            "CHECK_LE(reporting_ids_count, 100)"
        );
        debug_assert!(reporting_ids_count >= tracked_preferences.len());

        let mut tracked_paths: BTreeMap<String, Box<dyn TrackedPreference>> = BTreeMap::new();
        for metadata in tracked_preferences {
            let tracked_preference: Box<dyn TrackedPreference> = match metadata.strategy {
                TrackedPreferenceMetadata_PrefTrackingStrategy::ATOMIC => {
                    Box::new(TrackedAtomicPreference::new(
                        &metadata.name,
                        metadata.reporting_id as usize,
                        reporting_ids_count,
                        metadata.enforcement_level,
                        metadata.value_type,
                        delegate.clone(),
                        histograms.clone(),
                    ))
                }
                TrackedPreferenceMetadata_PrefTrackingStrategy::SPLIT => {
                    Box::new(TrackedSplitPreference::new(
                        &metadata.name,
                        metadata.reporting_id as usize,
                        reporting_ids_count,
                        metadata.enforcement_level,
                        metadata.value_type,
                        delegate.clone(),
                        histograms.clone(),
                    ))
                }
            };
            // The C++ insert keeps the first entry for a name.
            tracked_paths
                .entry(metadata.name.clone())
                .or_insert(tracked_preference);
        }

        let encrypted_hashing_enabled = features.is_enabled(&ENCRYPTED_PREF_HASHING);
        let filter = Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                self_weak: weak.clone(),
                intercept_state: InterceptState::new(),
                pref_hash_store,
                external_validation_hash_store_pair,
                reset_on_load_observer,
                tracked_paths,
                changed_paths: BTreeSet::new(),
                migrated_paths: Vec::new(),
                reset_metric_recorded: false,
                task_queue,
                deferred_task_runner: DeferredTasks::default(),
                histograms,
                pref_service: None,
                encrypted_hashing_enabled,
                encryptor: None,
                on_deferred_revalidation_complete_for_testing: None,
                callbacks_after_finalize: Vec::new(),
            })
        });

        if let (true, Some(os_crypt)) = (encrypted_hashing_enabled, os_crypt) {
            let weak = Rc::downgrade(&filter);
            os_crypt.get_instance(Box::new(move |encryptor| {
                if let Some(filter) = weak.upgrade() {
                    filter.borrow_mut().on_encryptor_received(encryptor);
                }
            }));
        }
        filter
    }

    /// `RegisterProfilePrefs()`.
    pub fn register_profile_prefs(registry: &PrefRegistrySyncable) {
        // See get_reset_time for why this is a string and not an int64.
        registry.register_string_pref(
            PREFERENCE_RESET_TIME,
            &Time::default().since_origin().in_micros().to_string(),
            0,
        );
        // Deprecated by crbug.com/454827188: a list of the reset preferences.
        registry.register_list_pref(TRACKED_PREFERENCES_RESET, 0);
        // A string that holds a timestamp, to trigger a flush to disk.
        registry.register_string_pref(
            SCHEDULE_TO_FLUSH_TO_DISK,
            &Time::default().since_origin().in_micros().to_string(),
            0,
        );
    }

    /// `GetResetTime()`: the time of the last reset, or a null time if none.
    ///
    /// # Panics
    ///
    /// Panics if the stored value is not an integer.
    pub fn get_reset_time(user_prefs: &PrefService) -> Time {
        // The same as PrefService::GetInt64, which is not used because the
        // value is stored as a string.
        let stored = user_prefs.get_string(PREFERENCE_RESET_TIME);
        let internal_value = match stored.parse::<i64>() {
            Ok(value) => value,
            Err(_) => panic!("the stored reset time is not an int64"),
        };
        Time::from_origin(TimeDelta::from_micros(internal_value))
    }

    /// `ClearResetTime()`.
    pub fn clear_reset_time(user_prefs: &PrefService) {
        user_prefs.clear_pref(PREFERENCE_RESET_TIME);
    }

    /// `SetResetTimeForTesting()`.
    pub fn set_reset_time_for_testing(user_prefs: &PrefService, time: Time) {
        user_prefs.set_string(PREFERENCE_RESET_TIME, &internal_value(time).to_string());
    }

    /// `SetDeprecatedPrefsForTesting()`. Sets the list for the current thread.
    pub fn set_deprecated_prefs_for_testing(deprecated_prefs: &[&str]) {
        DEPRECATED_PREFS.with(|prefs| {
            *prefs.borrow_mut() = deprecated_prefs.iter().map(|s| (*s).to_owned()).collect();
        });
    }

    /// `Initialize()`: stores the hashes of the tracked preferences in
    /// `pref_store_contents`, which the `FilterOnLoad` that follows will use.
    pub fn initialize(&mut self, pref_store_contents: &mut Dict) {
        let Self {
            pref_hash_store,
            tracked_paths,
            ..
        } = self;
        with_hash_transaction(
            pref_hash_store.as_ref(),
            pref_store_contents,
            None,
            |transaction, contents| {
                for (path, pref) in tracked_paths.iter() {
                    // The C++ calls the overload without an encryptor, since the
                    // encryptor is probably not ready yet.
                    pref.on_new_value(find_by_dotted_path(contents, path), transaction);
                }
            },
        );
    }

    /// `SetOnDeferredRevalidationCompleteForTesting()`.
    pub fn set_on_deferred_revalidation_complete_for_testing(
        &mut self,
        callback: Box<dyn FnOnce()>,
    ) {
        self.on_deferred_revalidation_complete_for_testing = Some(callback);
    }

    /// `GetOnWriteSynchronousCallbacks()`: the callbacks that keep the
    /// external store in step with the changed paths.
    fn get_on_write_synchronous_callbacks(
        &self,
        pref_store_contents: &Dict,
    ) -> OnWriteCallbackPair {
        let (Some((store, external_contents)), false) = (
            self.external_validation_hash_store_pair.as_ref(),
            self.changed_paths.is_empty(),
        ) else {
            return (None, None);
        };

        let mut changed_paths_macs = Dict::new();
        for changed_path in &self.changed_paths {
            let Some(changed_preference) = self.tracked_paths.get(changed_path) else {
                continue;
            };
            match changed_preference.get_type() {
                TrackedPreferenceType::Atomic => {
                    let new_value = find_by_dotted_path(pref_store_contents, changed_path);
                    changed_paths_macs.insert(
                        changed_path.clone(),
                        Value::String(store.compute_hmac(changed_path, new_value)),
                    );
                }
                TrackedPreferenceType::Split => {
                    let dict = find_by_dotted_path(pref_store_contents, changed_path)
                        .and_then(Value::as_dict);
                    changed_paths_macs.insert(
                        changed_path.clone(),
                        Value::Dict(store.compute_split_hmacs(changed_path, dict)),
                    );
                }
            }
        }

        debug_assert!(
            external_contents.is_copyable(),
            "External HashStoreContents must be copyable as it needs to be used off-thread"
        );
        // Both callbacks use the copy and the MACs. The pre-write callback runs
        // first, so the two share them through a RefCell.
        let shared = Rc::new(RefCell::new((
            external_contents.make_copy(),
            changed_paths_macs,
        )));
        let clear_shared = Rc::clone(&shared);
        let flush_shared = shared;
        let pre_write: Box<dyn FnOnce()> = Box::new(move || {
            let mut state = clear_shared.borrow_mut();
            let (contents, macs) = &mut *state;
            clear_from_external_store(contents.as_mut(), macs);
        });
        let post_write: Box<dyn FnOnce(bool)> = Box::new(move |write_success| {
            let mut state = flush_shared.borrow_mut();
            let (contents, macs) = &mut *state;
            flush_to_external_store(contents.as_mut(), macs, write_success);
        });
        (Some(pre_write), Some(post_write))
    }

    /// `RecordPrefValueChanges()`: the `NewValueSerialized` histogram for each
    /// changed preference.
    fn record_pref_value_changes(&self) {
        for changed_path in &self.changed_paths {
            if let Some(preference) = self.tracked_paths.get(changed_path) {
                self.histograms.record(
                    names::TRACKED_PREF_HISTOGRAM_NEW_VALUE_SERIALIZED,
                    preference.get_reporting_id() as i64,
                );
            }
        }
    }

    /// `CopyContentsForRevalidation()`: the parts of `pref_store_contents` that
    /// `deferred_encryptor_revalidation` needs.
    fn copy_contents_for_revalidation(&self, pref_store_contents: &Dict) -> Dict {
        let mut copy = Dict::new();
        for path in self.tracked_paths.keys() {
            if let Some(value) = find_by_dotted_path(pref_store_contents, path) {
                set_by_dotted_path(&mut copy, path, value.clone());
            }
        }
        DictionaryHashStoreContents::copy_contents(pref_store_contents, &mut copy);
        // The reset list uses a key that is not a dotted path, as TrackedPreference.
        if let Some(reset_list) = clone_reset_list(pref_store_contents) {
            copy.insert(
                TRACKED_PREFERENCES_RESET.to_owned(),
                Value::List(reset_list),
            );
        }
        copy
    }

    /// `MaybeRecordTrackedPreferenceResetCount()`: records the number of
    /// resets, once per filter.
    fn maybe_record_tracked_preference_reset_count(&mut self, pref_store_contents: &Dict) {
        if self.reset_metric_recorded {
            return;
        }
        let count = pref_store_contents
            .get(TRACKED_PREFERENCES_RESET)
            .and_then(Value::as_list)
            .map_or(0, Vec::len);
        self.histograms
            .record("Settings.TrackedPreferenceResets.Count", count as i64);
        self.reset_metric_recorded = true;
    }

    /// `DeferredEncryptorRevalidation()`: validates the preferences again with
    /// the encryptor. Runs after the encryptor arrived. It returns the changes
    /// to the live PrefService, which the caller makes after the borrow of the
    /// filter has ended.
    ///
    /// # Panics
    ///
    /// Panics if the encryptor or the PrefService is missing (CHECK in the C++).
    fn deferred_encryptor_revalidation(
        &mut self,
        mut pref_store_contents_at_load: Dict,
        already_reset_paths: BTreeSet<String>,
    ) -> DeferredUpdates {
        let encryptor = match self.encryptor.clone() {
            Some(encryptor) => encryptor,
            None => panic!("CHECK(encryptor_) failed"),
        };
        let pref_service = match self.pref_service.as_ref().and_then(Weak::upgrade) {
            Some(pref_service) => pref_service,
            None => panic!("the PrefService must be set before revalidation"),
        };

        // Schedule a write to disk by updating a tracked preference, so that the
        // new encrypted hashes are flushed. A reset time replaces this value.
        let mut pref_to_write: &'static str = SCHEDULE_TO_FLUSH_TO_DISK;
        let mut corrected_values: Vec<(String, Option<Value>)> = Vec::new();

        {
            let Self {
                pref_hash_store,
                tracked_paths,
                migrated_paths,
                histograms,
                ..
            } = self;
            with_hash_transaction(
                pref_hash_store.as_ref(),
                &mut pref_store_contents_at_load,
                Some(Arc::clone(&encryptor)),
                |transaction, contents| {
                    // This is the first transaction with the encryptor, so the
                    // super encrypted hash is verified here, once per load.
                    transaction.record_super_encrypted_hash_result();

                    // First pass: validate and reset any tampered preferences.
                    for (path, preference) in tracked_paths.iter() {
                        // The preferences reset by the synchronous pass are skipped.
                        if already_reset_paths.contains(path) {
                            continue;
                        }
                        let Some(pref) = pref_service.find_preference(path) else {
                            continue;
                        };
                        let value_type_at_load =
                            find_by_dotted_path(contents, path).map(ValueType::of);
                        if let Some(value_type) = value_type_at_load {
                            if value_type != pref.get_type() {
                                let histogram_name = format!(
                                    "Settings.TrackedPreferences.TypeMismatch.Combination.{}To{}",
                                    value_type_string(pref.get_type()),
                                    value_type_string(value_type),
                                );
                                histograms
                                    .record(&histogram_name, preference.get_reporting_id() as i64);
                                continue;
                            }
                        }

                        // Preferences migrated on first run were seeded without the
                        // encryptor. Their encrypted hashes are set here, so they are
                        // anchored in os_crypt. Only paths that this process seeded
                        // from initial preferences are in `migrated_paths`.
                        if migrated_paths.iter().any(|migrated| migrated == path) {
                            let value = find_by_dotted_path(contents, path);
                            preference.on_new_value_with_encryptor(
                                value,
                                transaction,
                                Some(encryptor.as_ref()),
                            );
                        }

                        if preference.enforce_and_report_with_encryptor(
                            contents,
                            transaction,
                            None,
                            Some(encryptor.as_ref()),
                        ) {
                            // The preference was invalid. The live preference gets the
                            // corrected value from the dictionary that was checked.
                            corrected_values
                                .push((path.clone(), find_by_dotted_path(contents, path).cloned()));
                            pref_to_write = PREFERENCE_RESET_TIME;
                        }
                    }
                },
            );
        }

        // If a preference was reset, the reset list changed. Persist it.
        let reset_list = (pref_to_write == PREFERENCE_RESET_TIME)
            .then(|| clone_reset_list(&pref_store_contents_at_load));

        // This is the final validation pass. Log the metric if it is not logged yet.
        self.maybe_record_tracked_preference_reset_count(&pref_store_contents_at_load);

        self.migrated_paths.clear();

        DeferredUpdates {
            pref_service,
            corrected_values,
            reset_list,
            pref_to_write,
            now: self.now(),
            on_complete: self.on_deferred_revalidation_complete_for_testing.take(),
        }
    }

    /// `base::Time::Now()`: the wall clock. The task queue has no wall clock of
    /// its own, so the time is read from the system.
    fn now(&self) -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }
}

impl InterceptablePrefFilter for PrefHashFilter {
    fn intercept_state(&mut self) -> &mut InterceptState {
        &mut self.intercept_state
    }

    /// `FinalizeFilterOnLoad()`. Runs the synchronous validation pass, and posts
    /// the encrypted validation when the feature is on. The callback is run
    /// last, as in the C++.
    fn finalize_filter_on_load(
        &mut self,
        post_filter_on_load_callback: PostFilterOnLoadCallback,
        mut pref_store_contents: Dict,
        mut prefs_altered: bool,
    ) {
        let mut reset_paths: BTreeSet<String> = BTreeSet::new();
        let mut did_reset = false;

        // The initial synchronous validation pass, without the encryptor. It
        // checks the super HMAC and each preference HMAC.
        {
            let Self {
                pref_hash_store,
                external_validation_hash_store_pair,
                tracked_paths,
                ..
            } = self;
            with_hash_transaction(
                pref_hash_store.as_ref(),
                &mut pref_store_contents,
                None,
                |transaction, contents| {
                    let mut external_transaction = external_validation_hash_store_pair
                        .as_mut()
                        .map(|(store, external_contents)| {
                            store.begin_transaction(external_contents.as_mut(), None)
                        });

                    cleanup_deprecated_tracked_preferences(contents, transaction);
                    for (path, pref) in tracked_paths.iter() {
                        // The coercion to a trait object is applied inside `Some`, so
                        // that the object lifetime is short enough for each call.
                        let external: Option<&mut dyn PrefHashStoreTransaction> =
                            match external_transaction.as_mut() {
                                Some(external) => Some(external.as_mut()),
                                None => None,
                            };
                        if pref.enforce_and_report(contents, transaction, external) {
                            did_reset = true;
                            reset_paths.insert(path.clone());
                            prefs_altered = true;
                        }
                    }
                    if transaction.stamp_super_hmac() {
                        prefs_altered = true;
                    }
                },
            );
        }

        if did_reset {
            let now = internal_value(self.now());
            set_by_dotted_path(
                &mut pref_store_contents,
                PREFERENCE_RESET_TIME,
                Value::String(now.to_string()),
            );
            self.filter_update(PREFERENCE_RESET_TIME);
            // Setting the reset time counts as a reset, so the encrypted
            // validation skips it. This avoids a double reset.
            reset_paths.insert(PREFERENCE_RESET_TIME.to_owned());
            if let Some(observer) = &self.reset_on_load_observer {
                observer.on_reset_on_load();
            }
        }
        self.reset_on_load_observer = None;

        // With encrypted hashing, the validation with the encryptor is posted.
        // It gets a copy of the parts it needs, so it sees the state at load time.
        if self.encrypted_hashing_enabled {
            let copy = self.copy_contents_for_revalidation(&pref_store_contents);
            let weak = self.self_weak.clone();
            let queue = self.task_queue.clone();
            self.deferred_task_runner.post(
                &queue,
                Box::new(move || {
                    if let Some(filter) = weak.upgrade() {
                        // The filter is borrowed only for the revalidation. The
                        // changes to the PrefService are made after it.
                        let updates = filter
                            .borrow_mut()
                            .deferred_encryptor_revalidation(copy, reset_paths);
                        updates.apply();
                    }
                }),
            );
        } else {
            // No deferred task is posted, so the validation is complete.
            self.maybe_record_tracked_preference_reset_count(&pref_store_contents);
            if let Some(callback) = self.on_deferred_revalidation_complete_for_testing.take() {
                self.callbacks_after_finalize.push(callback);
            }
        }

        // The PrefService is not set up yet, so the reset list is applied by a task.
        let weak = self.self_weak.clone();
        let reset_list = clone_reset_list(&pref_store_contents);
        self.task_queue.post(move || {
            if let Some(filter) = weak.upgrade() {
                let pref_service = filter
                    .borrow()
                    .pref_service
                    .as_ref()
                    .and_then(Weak::upgrade);
                update_reset_list(pref_service.as_deref(), reset_list);
            }
        });

        // Hands the contents back at once, so startup does not wait for the encryptor.
        post_filter_on_load_callback(pref_store_contents, prefs_altered);
    }

    /// `OnEncryptorReceived()`.
    ///
    /// # Panics
    ///
    /// Panics if encrypted hashing is off (CHECK in the C++).
    fn on_encryptor_received(&mut self, encryptor: Arc<Encryptor>) {
        assert!(
            self.encrypted_hashing_enabled,
            "CHECK(encrypted_hashing_enabled_)"
        );
        self.encryptor = Some(encryptor);
        let queue = self.task_queue.clone();
        self.deferred_task_runner.start(&queue);
    }

    /// `SetMigratedPaths()`.
    fn set_migrated_paths(&mut self, migrated_paths: &[String]) {
        self.migrated_paths = migrated_paths.to_vec();
    }

    /// `FilterUpdate()`: marks `path` as changed, if it is tracked.
    fn filter_update(&mut self, path: &str) {
        if self.tracked_paths.contains_key(path) {
            self.changed_paths.insert(path.to_owned());
        }
    }

    /// `FilterSerializeData()`. Updates the stored hashes of the changed paths
    /// before the data is written. Updating them on every change would be too
    /// slow (crbug.com/331273).
    fn filter_serialize_data(&mut self, pref_store_contents: &mut Dict) -> OnWriteCallbackPair {
        let callback_pair = self.get_on_write_synchronous_callbacks(pref_store_contents);
        if !self.changed_paths.is_empty() {
            let encryptor = self.encryptor.clone();
            let Self {
                pref_hash_store,
                external_validation_hash_store_pair,
                tracked_paths,
                changed_paths,
                ..
            } = self;
            with_hash_transaction(
                pref_hash_store.as_ref(),
                pref_store_contents,
                encryptor.clone(),
                |transaction, contents| {
                    // The external transaction is created, and then used as before.
                    let _external_transaction = external_validation_hash_store_pair.as_mut().map(
                        |(store, external_contents)| {
                            store.begin_transaction(external_contents.as_mut(), encryptor.clone())
                        },
                    );

                    let encryptor_ref = encryptor.as_deref();
                    if encryptor.is_some() {
                        // With the encryptor, every tracked preference gets an
                        // encrypted hash, for profiles created before the feature.
                        for (path, preference) in tracked_paths.iter() {
                            let value = find_by_dotted_path(contents, path);
                            preference.on_new_value_with_encryptor(
                                value,
                                transaction,
                                encryptor_ref,
                            );
                        }
                    } else {
                        // Without the encryptor, the encrypted hashes are cleared,
                        // and only the changed paths are processed.
                        for path in tracked_paths.keys() {
                            transaction.clear_encrypted_hash(path);
                        }
                        for path in changed_paths.iter() {
                            if let Some(preference) = tracked_paths.get(path) {
                                let value = find_by_dotted_path(contents, path);
                                preference.on_new_value_with_encryptor(value, transaction, None);
                            }
                        }
                    }
                },
            );
            // The loop above may have covered more than the changed paths, so the
            // metrics for the changed paths are recorded here.
            self.record_pref_value_changes();
            self.changed_paths.clear();
        }
        callback_pair
    }

    /// `OnStoreDeletionFromDisk()`: the external store is reset, and no longer
    /// written to.
    fn on_store_deletion_from_disk(&mut self) {
        if let Some((_, external_contents)) = self.external_validation_hash_store_pair.as_mut() {
            external_contents.reset();
        }
        // The store is still written even when it is marked for deletion, so the
        // external store is dropped to avoid writing to it.
        self.external_validation_hash_store_pair = None;
    }

    fn take_callbacks_after_finalize(&mut self) -> Vec<Box<dyn FnOnce()>> {
        std::mem::take(&mut self.callbacks_after_finalize)
    }

    /// `SetPrefService()`. The argument must be a `&Weak<PrefService>`, held
    /// as `&dyn Any`. `None` clears it. Any other type clears it too.
    ///
    /// # Panics
    ///
    /// Panics outside tests if a PrefService is already set (CHECK_IS_TEST).
    fn set_pref_service(&mut self, pref_service: Option<&dyn Any>) {
        if self.pref_service.is_some() && !cfg!(test) {
            panic!("CHECK_IS_TEST: the PrefService is already set");
        }
        self.pref_service = pref_service
            .and_then(|any| any.downcast_ref::<Weak<PrefService>>())
            .cloned();
    }
}

#[cfg(test)]
mod encrypted;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod ported_basic;
#[cfg(test)]
mod tests;
