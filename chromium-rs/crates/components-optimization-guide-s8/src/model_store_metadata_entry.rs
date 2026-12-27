// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/optimization_guide/core/delivery/model_store_metadata_entry.h`
//! and `.cc`.
//!
//! The metadata lives in the local state prefs. C++ hands out pointers into the
//! dictionary of the pref store. Here a read-only view is a copy of the
//! dictionary, and an updater changes the dictionary through
//! `ScopedDictPrefUpdate`, which looks the entry up again for each change.
//!
//! The C++ `base::Time::Now()` is the `now` of a [`Clock`]. `CityHash64`, which
//! `base::FastHash` uses, is passed in as a function: it is third-party code.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::string_to_int;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::optimization_guide::proto::models::{
    ModelCacheKey, OptimizationTarget,
};
use chromium_proto::wire::EnumType;
use components_optimization_guide_s2::model_enums::PredictionModelStoreModelRemovalReason;
use components_optimization_guide_s2::model_util::{
    file_path_to_string, get_model_cache_key_hash, is_prediction_model_version_in_kill_switch,
    record_prediction_model_store_model_removal_version_histogram,
};
use components_optimization_guide_s4::prefs::localstate;
use components_optimization_guide_s6::optimization_guide_features::get_prediction_model_versions_in_kill_switch;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{
    file_path_to_value, time_to_value, value_to_file_path, value_to_time,
};

/// The `--purge-model-and-features-store` switch.
const PURGE_MODEL_AND_FEATURES_STORE_SWITCH: &str = "purge-model-and-features-store";

// Key names for the metadata entries.
const KEY_MODEL_BASE_DIR: &str = "mbd";
const KEY_VERSION: &str = "v";
const KEY_EXPIRY_TIME: &str = "et";
const KEY_KEEP_BEYOND_VALID_DURATION: &str = "kbvd";

/// `ModelStoreMetadataEntry::kDefaultStoredModelValidDuration`: 30 days.
pub const DEFAULT_STORED_MODEL_VALID_DURATION: TimeDelta = TimeDelta::from_days(30);

/// `ShouldPurgeModelAndFeaturesStoreOnStartup`. The C++ reads the command line
/// of the current process. Here the caller passes that command line.
pub fn should_purge_model_and_features_store_on_startup(command_line: &CommandLine) -> bool {
    command_line.has_switch(PURGE_MODEL_AND_FEATURES_STORE_SWITCH)
}

/// `AsKey`: uses an optimization target as (part of) a dictionary key.
fn as_key(optimization_target: OptimizationTarget) -> String {
    optimization_target.0.to_string()
}

/// `ParseOptimizationTarget`: `None` unless the key is a number that names a
/// valid optimization target.
fn parse_optimization_target(optimization_target_str: &str) -> Option<OptimizationTarget> {
    let number: i32 = string_to_int(optimization_target_str)?;
    // `proto::OptimizationTarget_IsValid`.
    let target = OptimizationTarget(number);
    if !target.is_valid() {
        return None;
    }
    Some(target)
}

/// `ClientCacheKey`: the hash of a client side model cache key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientCacheKey {
    pub hexhash: String,
}

impl ClientCacheKey {
    /// `ClientCacheKey::FromLocale`. `city_hash64` is `base::FastHash`, which
    /// the caller supplies.
    pub fn from_locale(locale: &str, city_hash64: &dyn Fn(&[u8]) -> u64) -> Self {
        let key = ModelCacheKey {
            locale: Some(locale.to_string()),
            ..Default::default()
        };
        Self {
            hexhash: get_model_cache_key_hash(&key, city_hash64),
        }
    }
}

/// A read-only view of the metadata in prefs about a model on disk.
#[derive(Clone, Debug, Default)]
pub struct ModelStoreMetadataEntry {
    /// The root metadata entry for this model.
    metadata_entry: Dict,
}

impl ModelStoreMetadataEntry {
    /// `ModelStoreMetadataEntry(const base::DictValue*)`. Takes a copy of the
    /// dictionary.
    pub fn new(metadata_entry: Dict) -> Self {
        Self { metadata_entry }
    }

    /// `GetModelBaseDir`: the directory with the model files, its additional
    /// files and the model info files.
    pub fn get_model_base_dir(&self) -> Option<PathBuf> {
        self.metadata_entry
            .get(KEY_MODEL_BASE_DIR)
            .and_then(value_to_file_path)
    }

    /// `GetVersion`. `None` if the version is missing or is not a number.
    pub fn get_version(&self) -> Option<i64> {
        let version_str = self.metadata_entry.get(KEY_VERSION)?.as_str()?;
        string_to_int::<i64>(version_str)
    }

    /// `GetExpiryTime`, with `now` in place of `base::Time::Now()`. Without a
    /// stored expiry time, the model expires after the default duration.
    pub fn get_expiry_time_at(&self, now: Time) -> Time {
        self.metadata_entry
            .get(KEY_EXPIRY_TIME)
            .and_then(value_to_time)
            .unwrap_or(now + DEFAULT_STORED_MODEL_VALID_DURATION)
    }

    /// `GetExpiryTime` with the time of `clock`.
    pub fn get_expiry_time(&self, clock: &dyn Clock) -> Time {
        self.get_expiry_time_at(clock.now())
    }

    /// `GetKeepBeyondValidDuration`.
    pub fn get_keep_beyond_valid_duration(&self) -> bool {
        self.metadata_entry
            .get(KEY_KEEP_BEYOND_VALID_DURATION)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
}

/// The pref updater for [`ModelStoreMetadataEntry`].
pub struct ModelStoreMetadataEntryUpdater<'a> {
    pref_updater: ScopedDictPrefUpdate<'a>,
    /// The key of the optimization target in the store.
    target_key: String,
    /// The key of the entry under the optimization target.
    server_key_hash: String,
}

impl<'a> ModelStoreMetadataEntryUpdater<'a> {
    /// `ModelStoreMetadataEntryUpdater`. Returns the metadata entry in the
    /// store, creating it if it does not exist.
    pub fn new(
        local_state: &'a PrefService,
        optimization_target: OptimizationTarget,
        server_key_hash: &str,
    ) -> Self {
        let mut pref_updater =
            ScopedDictPrefUpdate::new(local_state, localstate::K_MODEL_STORE_METADATA);
        let target_key = as_key(optimization_target);
        let server_key_hash = server_key_hash.to_string();
        // Creates the two dictionaries, as `EnsureDict` does.
        pref_updater.get(|root| {
            ensure_dict_with(root, &target_key, |target| {
                ensure_dict_with(target, &server_key_hash, |_| ())
            })
        });
        Self {
            pref_updater,
            target_key,
            server_key_hash,
        }
    }

    /// Runs `f` on the entry in the store. The entry is created if it is not
    /// there, as `EnsureDict` does.
    fn with_entry<R>(&mut self, f: impl FnOnce(&mut Dict) -> R) -> R {
        let target_key = &self.target_key;
        let server_key_hash = &self.server_key_hash;
        self.pref_updater.get(|root| {
            ensure_dict_with(root, target_key, |target| {
                ensure_dict_with(target, server_key_hash, f)
            })
        })
    }

    /// `entry()`: a read-only view of the entry.
    pub fn entry(&mut self) -> ModelStoreMetadataEntry {
        self.with_entry(|entry| ModelStoreMetadataEntry::new(entry.clone()))
    }

    /// `SetModelBaseDir`. A path that is not UTF-8 is not stored, since a
    /// stored string must be UTF-8.
    pub fn set_model_base_dir(&mut self, model_base_dir: &Path) {
        if let Some(value) = file_path_to_value(model_base_dir) {
            self.with_entry(|entry| {
                entry.insert(KEY_MODEL_BASE_DIR.to_string(), value);
            });
        }
    }

    /// `SetVersion`.
    pub fn set_version(&mut self, version: i64) {
        self.with_entry(|entry| {
            entry.insert(KEY_VERSION.to_string(), Value::String(version.to_string()));
        });
    }

    /// `SetKeepBeyondValidDuration`.
    pub fn set_keep_beyond_valid_duration(&mut self, keep_beyond_valid_duration: bool) {
        self.with_entry(|entry| {
            entry.insert(
                KEY_KEEP_BEYOND_VALID_DURATION.to_string(),
                Value::Bool(keep_beyond_valid_duration),
            );
        });
    }

    /// `SetExpiryTime`.
    pub fn set_expiry_time(&mut self, expiry_time: Time) {
        self.with_entry(|entry| {
            entry.insert(KEY_EXPIRY_TIME.to_string(), time_to_value(expiry_time));
        });
    }

    /// `ClearMetadata`.
    pub fn clear_metadata(&mut self) {
        self.with_entry(|entry| entry.clear());
    }
}

/// `base::Value::Dict::EnsureDict`, with `f` run on the dictionary at `key`.
/// A value that is not a dictionary is replaced by an empty one, and the
/// dictionary is created if the key is missing.
fn ensure_dict_with<R>(dict: &mut Dict, key: &str, f: impl FnOnce(&mut Dict) -> R) -> R {
    let slot = dict.entry(key.to_string()).or_insert(Value::Null);
    match slot {
        Value::Dict(inner) => f(inner),
        _ => {
            let mut inner = Dict::new();
            let result = f(&mut inner);
            *slot = Value::Dict(inner);
            result
        }
    }
}

/// A ledger that tracks what models should be stored on disk.
pub struct ModelStoreLedger<'a> {
    local_state: &'a PrefService,
    /// `base::FastHash` of the serialized cache key.
    city_hash64: &'a dyn Fn(&[u8]) -> u64,
}

impl<'a> ModelStoreLedger<'a> {
    /// `ModelStoreLedger(PrefService&)`.
    pub fn new(local_state: &'a PrefService, city_hash64: &'a dyn Fn(&[u8]) -> u64) -> Self {
        Self {
            local_state,
            city_hash64,
        }
    }

    /// `GetServerModelCacheKeyHash`: the hash of the server returned
    /// ModelCacheKey for `client_model_cache_key`, from the local state. Falls
    /// back to the client key if there is no mapping.
    fn get_server_model_cache_key_hash(
        &self,
        optimization_target: OptimizationTarget,
        client_model_cache_key: &ClientCacheKey,
    ) -> String {
        let mapping = self
            .local_state
            .get_value(localstate::K_MODEL_CACHE_KEY_MAPPING);
        let key = format!(
            "{}{}",
            as_key(optimization_target),
            client_model_cache_key.hexhash
        );
        match mapping.as_dict().and_then(|dict| dict.get(&key)) {
            Some(Value::String(server_hash)) => server_hash.clone(),
            _ => client_model_cache_key.hexhash.clone(),
        }
    }

    /// `GetEntryIfExists`.
    pub fn get_entry_if_exists(
        &self,
        optimization_target: OptimizationTarget,
        model_cache_key: &ClientCacheKey,
    ) -> Option<ModelStoreMetadataEntry> {
        let store = self
            .local_state
            .get_value(localstate::K_MODEL_STORE_METADATA);
        let metadata_target = store
            .as_dict()?
            .get(&as_key(optimization_target))?
            .as_dict()?;
        let server_hash =
            self.get_server_model_cache_key_hash(optimization_target, model_cache_key);
        let metadata_entry = metadata_target.get(&server_hash)?.as_dict()?;
        Some(ModelStoreMetadataEntry::new(metadata_entry.clone()))
    }

    /// `GetValidModelDirs`: the model base dirs of all the entries that are in
    /// the store. The set is ordered as `PathBuf` orders paths.
    pub fn get_valid_model_dirs(&self) -> BTreeSet<PathBuf> {
        let mut valid_model_dirs = BTreeSet::new();
        let store = self
            .local_state
            .get_value(localstate::K_MODEL_STORE_METADATA);
        let Some(targets) = store.as_dict() else {
            return valid_model_dirs;
        };
        for (target_key, target_value) in targets {
            let Some(target_dict) = target_value.as_dict() else {
                continue;
            };
            if parse_optimization_target(target_key).is_none() {
                continue;
            }
            for entry_value in target_dict.values() {
                let Some(entry) = entry_value.as_dict() else {
                    continue;
                };
                let metadata = ModelStoreMetadataEntry::new(entry.clone());
                if let Some(model_base_dir) = metadata.get_model_base_dir() {
                    valid_model_dirs.insert(model_base_dir);
                }
            }
        }
        valid_model_dirs
    }

    /// `UpdateEntry`: a scoped updater for one model's entry. Creates the
    /// entry if it does not exist.
    pub fn update_entry(
        &self,
        optimization_target: OptimizationTarget,
        model_cache_key: &ClientCacheKey,
    ) -> ModelStoreMetadataEntryUpdater<'a> {
        let server_hash =
            self.get_server_model_cache_key_hash(optimization_target, model_cache_key);
        ModelStoreMetadataEntryUpdater::new(self.local_state, optimization_target, &server_hash)
    }

    /// `UpdateModelCacheKeyMapping`: maps `client_model_cache_key` to the hash
    /// of `server_model_cache_key` for `optimization_target`.
    pub fn update_model_cache_key_mapping(
        &self,
        optimization_target: OptimizationTarget,
        client_model_cache_key: &ClientCacheKey,
        server_model_cache_key: &ModelCacheKey,
    ) {
        let server_hash = get_model_cache_key_hash(server_model_cache_key, self.city_hash64);
        let mut updater =
            ScopedDictPrefUpdate::new(self.local_state, localstate::K_MODEL_CACHE_KEY_MAPPING);
        let key = format!(
            "{}{}",
            as_key(optimization_target),
            client_model_cache_key.hexhash
        );
        updater.get(|dict| {
            dict.insert(key, Value::String(server_hash));
        });
    }

    /// `PurgeAllInactiveMetadata`: removes the entries that are considered
    /// inactive, and returns the model dirs of the removed entries.
    ///
    /// The C++ reads the kill switch from the global feature list, and the
    /// startup purge from the command line. Here the caller passes the feature
    /// list, `purge_on_startup` (see [`should_purge_model_and_features_store_on_startup`])
    /// and the clock. A model is removed when it has expired, unless it is kept
    /// beyond its valid duration, or when its version is in the kill switch.
    pub fn purge_all_inactive_metadata(
        &self,
        feature_list: &FeatureList,
        purge_on_startup: bool,
        clock: &dyn Clock,
        histograms: &Histograms,
    ) -> Vec<PathBuf> {
        let killswitch_model_versions = get_prediction_model_versions_in_kill_switch(feature_list);
        let now = clock.now();
        let mut updater =
            ScopedDictPrefUpdate::new(self.local_state, localstate::K_MODEL_STORE_METADATA);
        updater.get(|root| {
            let mut entries_to_remove: Vec<(String, String)> = Vec::new();
            let mut inactive_model_dirs: Vec<PathBuf> = Vec::new();
            let target_keys: Vec<String> = root.keys().cloned().collect();
            for target_key in target_keys {
                let Some(Value::Dict(target_dict)) = root.get(&target_key) else {
                    continue;
                };
                let Some(optimization_target) = parse_optimization_target(&target_key) else {
                    continue;
                };
                for (server_hash, entry_value) in target_dict {
                    let Some(entry) = entry_value.as_dict() else {
                        continue;
                    };
                    let mut should_remove_model = purge_on_startup;
                    let metadata = ModelStoreMetadataEntry::new(entry.clone());

                    // Check if the model expired.
                    if !should_remove_model
                        && !metadata.get_keep_beyond_valid_duration()
                        && metadata.get_expiry_time_at(now) <= now
                    {
                        should_remove_model = true;
                        record_prediction_model_store_model_removal_version_histogram(
                            histograms,
                            optimization_target,
                            PredictionModelStoreModelRemovalReason::ModelExpired,
                        );
                    }
                    if let Some(version) = metadata.get_version() {
                        if !should_remove_model
                            && is_prediction_model_version_in_kill_switch(
                                &killswitch_model_versions,
                                optimization_target,
                                version,
                            )
                        {
                            should_remove_model = true;
                            record_prediction_model_store_model_removal_version_histogram(
                                histograms,
                                optimization_target,
                                PredictionModelStoreModelRemovalReason::ModelInKillSwitchList,
                            );
                        }
                    }

                    if should_remove_model {
                        if let Some(base_model_dir) = metadata.get_model_base_dir() {
                            inactive_model_dirs.push(base_model_dir);
                        }
                        entries_to_remove.push((target_key.clone(), server_hash.clone()));
                    }
                }
                // As in C++, the removals of every target so far are applied
                // here, and the list is not cleared.
                for (entry_target, entry_hash) in &entries_to_remove {
                    if let Some(Value::Dict(target)) = root.get_mut(entry_target) {
                        target.remove(entry_hash);
                    }
                }
            }
            inactive_model_dirs
        })
    }

    /// `AddPathToDelete`: records that `path` should be deleted on the next
    /// restart.
    pub fn add_path_to_delete(&self, path: &Path) {
        let mut updater =
            ScopedDictPrefUpdate::new(self.local_state, localstate::K_STORE_FILE_PATHS_TO_DELETE);
        updater.get(|dict| {
            dict.insert(file_path_to_string(path), Value::Bool(true));
        });
    }

    /// `GetPathsToDelete`: the deferred deletions. The keys are paths, and the
    /// values do not matter.
    pub fn get_paths_to_delete(&self) -> Dict {
        match self
            .local_state
            .get_value(localstate::K_STORE_FILE_PATHS_TO_DELETE)
        {
            Value::Dict(dict) => dict,
            _ => Dict::new(),
        }
    }

    /// `RemovePathToDelete`.
    pub fn remove_path_to_delete(&self, path: &Path) {
        let mut updater =
            ScopedDictPrefUpdate::new(self.local_state, localstate::K_STORE_FILE_PATHS_TO_DELETE);
        updater.get(|dict| {
            dict.remove(&file_path_to_string(path));
        });
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromium_base::feature::FeatureList;
    use chromium_base::time::TestClock;
    use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget as Target;
    use components_optimization_guide_s6::optimization_guide_features::OPTIMIZATION_GUIDE_PREDICTION_MODEL_KILLSWITCH;
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s2::pref_service::PrefService;

    use crate::test_pref_store::make_service;

    use super::*;

    const TARGET_FOO: Target = Target::OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD;
    const TARGET_BAR: Target = Target::OPTIMIZATION_TARGET_MODEL_VALIDATION;
    const LOCALE_FOO: &str = "foo";
    const LOCALE_BAR: &str = "bar";

    /// A stand-in for `base::FastHash`. The tests only need the same hash for
    /// the same input, not the CityHash values.
    fn fnv1a(data: &[u8]) -> u64 {
        data.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }

    fn create_model_cache_key(locale: &str) -> ModelCacheKey {
        ModelCacheKey {
            locale: Some(locale.to_string()),
            ..Default::default()
        }
    }

    fn model_dir(target: &str, key: &str) -> PathBuf {
        Path::new(target).join(key)
    }

    /// The prefs of `register_local_state_prefs` that the ledger uses. The
    /// registry of a service is a `PrefRegistry`, not a `PrefRegistrySimple`.
    fn register_local_state_prefs(registry: &PrefRegistry) {
        for name in [
            localstate::K_MODEL_STORE_METADATA,
            localstate::K_MODEL_CACHE_KEY_MAPPING,
            localstate::K_STORE_FILE_PATHS_TO_DELETE,
        ] {
            registry.register_preference(
                name,
                Value::Dict(Dict::new()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        }
    }

    struct Fixture {
        service: Rc<PrefService>,
        clock: TestClock,
        histograms: Histograms,
    }

    impl Fixture {
        /// `ModelStoreMetadataEntryTest::SetUp`: registers the local state prefs.
        fn new() -> Self {
            let (service, _store) = make_service(register_local_state_prefs);
            Self {
                service,
                clock: TestClock::default(),
                histograms: Histograms::default(),
            }
        }

        fn ledger(&self) -> ModelStoreLedger<'_> {
            ModelStoreLedger::new(&self.service, &fnv1a)
        }

        fn client_key(locale: &str) -> ClientCacheKey {
            ClientCacheKey::from_locale(locale, &fnv1a)
        }
    }

    #[test]
    fn purge_all_metadata() {
        let f = Fixture::new();
        let ledger = f.ledger();
        let client_cache_key_foo = Fixture::client_key(LOCALE_FOO);
        let client_cache_key_bar = Fixture::client_key(LOCALE_BAR);
        let server_cache_key_foo = create_model_cache_key(LOCALE_FOO);
        let server_cache_key_bar = create_model_cache_key(LOCALE_BAR);

        ledger.update_model_cache_key_mapping(
            TARGET_FOO,
            &client_cache_key_foo,
            &server_cache_key_foo,
        );
        ledger.update_model_cache_key_mapping(
            TARGET_FOO,
            &client_cache_key_bar,
            &server_cache_key_bar,
        );
        let expired_time = f.clock.now() - TimeDelta::from_hours(1);
        {
            let mut updater = ledger.update_entry(TARGET_FOO, &client_cache_key_foo);
            updater.set_model_base_dir(&model_dir("opt_target_foo", "model_cache_key_foo"));
            updater.set_expiry_time(expired_time);
        }
        {
            let mut updater = ledger.update_entry(TARGET_BAR, &client_cache_key_foo);
            updater.set_model_base_dir(&model_dir("opt_target_bar", "model_cache_key_foo"));
            updater.set_expiry_time(expired_time);
        }
        {
            let mut updater = ledger.update_entry(TARGET_FOO, &client_cache_key_bar);
            updater.set_model_base_dir(&model_dir("opt_target_foo", "model_cache_key_bar"));
            updater.set_expiry_time(expired_time);
        }
        {
            let mut updater = ledger.update_entry(TARGET_BAR, &client_cache_key_bar);
            updater.set_model_base_dir(&model_dir("opt_target_bar", "model_cache_key_bar"));
            updater.set_expiry_time(expired_time);
        }
        assert_eq!(
            ledger.get_valid_model_dirs(),
            BTreeSet::from([
                model_dir("opt_target_foo", "model_cache_key_foo"),
                model_dir("opt_target_foo", "model_cache_key_bar"),
                model_dir("opt_target_bar", "model_cache_key_foo"),
                model_dir("opt_target_bar", "model_cache_key_bar"),
            ])
        );

        ledger.purge_all_inactive_metadata(&FeatureList::default(), false, &f.clock, &f.histograms);

        // All entries should be purged.
        assert!(ledger
            .get_entry_if_exists(TARGET_FOO, &client_cache_key_foo)
            .is_none());
        assert!(ledger
            .get_entry_if_exists(TARGET_BAR, &client_cache_key_foo)
            .is_none());
        assert!(ledger
            .get_entry_if_exists(TARGET_FOO, &client_cache_key_bar)
            .is_none());
        assert!(ledger
            .get_entry_if_exists(TARGET_BAR, &client_cache_key_bar)
            .is_none());
        assert!(ledger.get_valid_model_dirs().is_empty());
    }

    #[test]
    fn purge_expired_metadata() {
        let f = Fixture::new();
        let ledger = f.ledger();
        let client_cache_key_foo = Fixture::client_key(LOCALE_FOO);
        let client_cache_key_bar = Fixture::client_key(LOCALE_BAR);
        let server_cache_key_foo = create_model_cache_key(LOCALE_FOO);
        let server_cache_key_bar = create_model_cache_key(LOCALE_BAR);

        ledger.update_model_cache_key_mapping(
            TARGET_FOO,
            &client_cache_key_foo,
            &server_cache_key_foo,
        );
        ledger.update_model_cache_key_mapping(
            TARGET_FOO,
            &client_cache_key_bar,
            &server_cache_key_bar,
        );
        let now = f.clock.now();
        let expired_time = now - TimeDelta::from_hours(1);
        let future_time = now + TimeDelta::from_hours(1);
        {
            let mut updater = ledger.update_entry(TARGET_FOO, &client_cache_key_foo);
            updater.set_model_base_dir(&model_dir("opt_target_foo", "model_cache_key_foo"));
            updater.set_expiry_time(future_time);
        }
        {
            let mut updater = ledger.update_entry(TARGET_BAR, &client_cache_key_foo);
            updater.set_model_base_dir(&model_dir("opt_target_bar", "model_cache_key_foo"));
            updater.set_expiry_time(future_time);
        }
        {
            let mut updater = ledger.update_entry(TARGET_FOO, &client_cache_key_bar);
            updater.set_model_base_dir(&model_dir("opt_target_foo", "model_cache_key_bar"));
            updater.set_expiry_time(expired_time);
        }
        {
            let mut updater = ledger.update_entry(TARGET_BAR, &client_cache_key_bar);
            updater.set_model_base_dir(&model_dir("opt_target_bar", "model_cache_key_bar"));
            updater.set_expiry_time(expired_time);
        }
        assert_eq!(
            ledger.get_valid_model_dirs(),
            BTreeSet::from([
                model_dir("opt_target_foo", "model_cache_key_foo"),
                model_dir("opt_target_foo", "model_cache_key_bar"),
                model_dir("opt_target_bar", "model_cache_key_foo"),
                model_dir("opt_target_bar", "model_cache_key_bar"),
            ])
        );

        ledger.purge_all_inactive_metadata(&FeatureList::default(), false, &f.clock, &f.histograms);

        // Only expired entries will be purged.
        assert!(ledger
            .get_entry_if_exists(TARGET_FOO, &client_cache_key_foo)
            .is_some());
        assert!(ledger
            .get_entry_if_exists(TARGET_BAR, &client_cache_key_foo)
            .is_some());
        assert!(ledger
            .get_entry_if_exists(TARGET_FOO, &client_cache_key_bar)
            .is_none());
        assert!(ledger
            .get_entry_if_exists(TARGET_BAR, &client_cache_key_bar)
            .is_none());
        assert_eq!(
            ledger.get_valid_model_dirs(),
            BTreeSet::from([
                model_dir("opt_target_foo", "model_cache_key_foo"),
                model_dir("opt_target_bar", "model_cache_key_foo"),
            ])
        );
    }

    #[test]
    fn purge_metadata_in_kill_switch() {
        let f = Fixture::new();
        let ledger = f.ledger();
        let client_cache_key_foo = Fixture::client_key(LOCALE_FOO);
        let client_cache_key_bar = Fixture::client_key(LOCALE_BAR);
        let mut feature_list = FeatureList::default();
        feature_list.set_enabled(&OPTIMIZATION_GUIDE_PREDICTION_MODEL_KILLSWITCH, true);
        feature_list.set_param(
            &OPTIMIZATION_GUIDE_PREDICTION_MODEL_KILLSWITCH,
            "OPTIMIZATION_TARGET_PAINFUL_PAGE_LOAD",
            "5",
        );

        let server_cache_key_foo = create_model_cache_key(LOCALE_FOO);
        let server_cache_key_bar = create_model_cache_key(LOCALE_BAR);
        ledger.update_model_cache_key_mapping(
            TARGET_FOO,
            &client_cache_key_foo,
            &server_cache_key_foo,
        );
        ledger.update_model_cache_key_mapping(
            TARGET_FOO,
            &client_cache_key_bar,
            &server_cache_key_bar,
        );

        {
            let mut updater = ledger.update_entry(TARGET_FOO, &client_cache_key_foo);
            updater.set_model_base_dir(&model_dir("opt_target_foo", "model_cache_key_foo"));
            updater.set_version(5);
        }
        {
            let mut updater = ledger.update_entry(TARGET_FOO, &client_cache_key_bar);
            updater.set_model_base_dir(&model_dir("opt_target_foo", "model_cache_key_bar"));
            updater.set_version(6);
        }
        {
            let mut updater = ledger.update_entry(TARGET_BAR, &client_cache_key_foo);
            updater.set_model_base_dir(&model_dir("opt_target_foo", "model_cache_key_foo"));
        }

        ledger.purge_all_inactive_metadata(&feature_list, false, &f.clock, &f.histograms);
        assert!(ledger
            .get_entry_if_exists(TARGET_FOO, &client_cache_key_foo)
            .is_none());
        assert!(ledger
            .get_entry_if_exists(TARGET_FOO, &client_cache_key_bar)
            .is_some());
        assert!(ledger
            .get_entry_if_exists(TARGET_BAR, &client_cache_key_foo)
            .is_some());
    }
}
