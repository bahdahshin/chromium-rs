// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/service/google_groups_manager.h` and `.cc`.
//!
//! The C++ `base::FeatureParam` is created on the fly for a feature that is
//! known only at runtime. Here the parameter is read with
//! `FeatureList::param`, which does the same for a feature in a given
//! [`FeatureList`]. The C++ `#if BUILDFLAG(IS_CHROMEOS)` branches are selected
//! by the `is_chromeos` argument.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::value::{Dict, List, Value};
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_registry_syncable::{
    PrefRegistrySyncable, SYNCABLE_OS_PRIORITY_PREF, SYNCABLE_PRIORITY_PREF,
};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s6::service::sync_service::{SyncService, TransportState};
use components_variations_s1::google_groups_manager_prefs::{
    DOGFOOD_GROUPS_SYNC_PREF_GAIA_ID_KEY, DOGFOOD_GROUPS_SYNC_PREF_NAME,
    OS_DOGFOOD_GROUPS_SYNC_PREF_NAME,
};
use components_variations_s1::pref_names::VARIATIONS_GOOGLE_GROUPS;
use components_variations_s4::variations_seed_processor::internal::{
    GOOGLE_GROUP_FEATURE_PARAM_NAME, GOOGLE_GROUP_FEATURE_PARAM_SEPARATOR,
};

/// The observer type that the sync service keeps.
type SyncObserver = dyn SyncServiceObserver<SyncService = dyn SyncService>;

/// The sync service and the observer that this manager registered with it.
struct SyncObservation {
    service: Rc<RefCell<dyn SyncService>>,
    observer: Rc<SyncObserver>,
}

/// The state that the manager and its callbacks share.
struct Inner {
    /// `target_prefs_`: the local-state prefs that the groups are written to.
    target_prefs: Rc<PrefService>,
    /// `key_`: the key in the `target_prefs_` dictionary.
    key: String,
    /// `source_prefs_`: the profile prefs that the groups are read from.
    source_prefs: Rc<PrefService>,
    /// `google_group_ids_`: the cached groups that the profile is in.
    google_group_ids: BTreeSet<String>,
    /// The `SyncService` observation (`sync_service_observation_`).
    sync_observation: Option<SyncObservation>,
    /// Whether the platform is ChromeOS, which uses the OS-specific pref.
    is_chromeos: bool,
}

impl Inner {
    /// The dogfood groups pref of the source prefs, for this platform.
    fn groups_sync_pref_name(&self) -> &'static str {
        groups_sync_pref_name(self.is_chromeos)
    }
}

/// The name of the dogfood groups sync pref, for the given platform.
fn groups_sync_pref_name(is_chromeos: bool) -> &'static str {
    if is_chromeos {
        OS_DOGFOOD_GROUPS_SYNC_PREF_NAME
    } else {
        DOGFOOD_GROUPS_SYNC_PREF_NAME
    }
}

/// `GetGoogleGroupsParam`: the `google_groups` parameter of `feature`, or the
/// empty string.
fn get_google_groups_param(features: &FeatureList, feature: &Feature) -> String {
    features
        .param(feature, GOOGLE_GROUP_FEATURE_PARAM_NAME)
        .unwrap_or("")
        .to_owned()
}

/// `UpdateGoogleGroups()`: copies the group ids of the source prefs into the
/// target prefs, and into `google_group_ids`.
fn update_google_groups(inner: &RefCell<Inner>) {
    let (target_prefs, source_prefs, key, pref_name) = {
        let state = inner.borrow();
        (
            state.target_prefs.clone(),
            state.source_prefs.clone(),
            state.key.clone(),
            state.groups_sync_pref_name(),
        )
    };

    // Read the source list before the target is updated.
    let source_list = source_prefs.get_list(pref_name);
    let mut groups: List = Vec::new();
    let mut group_ids: Vec<String> = Vec::with_capacity(source_list.len());
    for group_value in &source_list {
        let Some(group_dict) = group_value.as_dict() else {
            continue;
        };
        let Some(group_str) = group_dict
            .get(DOGFOOD_GROUPS_SYNC_PREF_GAIA_ID_KEY)
            .and_then(Value::as_str)
        else {
            continue;
        };
        if group_str.is_empty() {
            continue;
        }
        groups.push(Value::String(group_str.to_owned()));
        group_ids.push(group_str.to_owned());
    }

    ScopedDictPrefUpdate::new(&target_prefs, VARIATIONS_GOOGLE_GROUPS).get(
        |target_dict: &mut Dict| {
            target_dict.insert(key.clone(), Value::List(groups));
        },
    );
    inner.borrow_mut().google_group_ids = group_ids.into_iter().collect();
}

/// `ClearSigninScopedState()`: clears the groups of the source prefs. The
/// pref change callback then propagates the change to the target prefs.
fn clear_signin_scoped_state(inner: &RefCell<Inner>) {
    let (source_prefs, pref_name) = {
        let state = inner.borrow();
        (state.source_prefs.clone(), state.groups_sync_pref_name())
    };
    source_prefs.clear_pref(pref_name);
}

/// `GoogleGroupsManager::OnStateChanged(sync)`: clears the signed-in state when
/// sync is disabled.
fn handle_state_changed(inner: &RefCell<Inner>, sync: &dyn SyncService) {
    match sync.get_transport_state() {
        TransportState::Disabled => clear_signin_scoped_state(inner),
        TransportState::Paused
        | TransportState::StartDeferred
        | TransportState::Initializing
        | TransportState::PendingDesiredConfiguration
        | TransportState::Configuring
        | TransportState::Active => {}
    }
}

/// The observer that the manager registers with the sync service. It holds
/// a `Weak` reference, so that the service does not keep the manager alive.
struct GoogleGroupsSyncObserver {
    inner: Weak<RefCell<Inner>>,
}

impl SyncServiceObserver for GoogleGroupsSyncObserver {
    type SyncService = dyn SyncService;

    fn on_state_changed(&self, sync: &dyn SyncService) {
        if let Some(inner) = self.inner.upgrade() {
            handle_state_changed(&inner, sync);
        }
    }

    fn on_sync_shutdown(&self, _sync: &dyn SyncService) {
        // `OnSyncShutdown` resets the observation. The sync service is in the
        // middle of its notification, so the observation is only forgotten here
        // and the service drops its observers at shutdown.
        if let Some(inner) = self.inner.upgrade() {
            inner.borrow_mut().sync_observation = None;
        }
    }
}

/// `GoogleGroupsManager`: a service that synchronizes Google group information
/// one way, from the per-profile sync data to local state.
pub struct GoogleGroupsManager {
    inner: Rc<RefCell<Inner>>,
    /// `pref_change_registrar_`: watches the source prefs.
    pref_change_registrar: PrefChangeRegistrar,
}

impl GoogleGroupsManager {
    /// `GoogleGroupsManager(target_prefs, key, source_prefs)`. `is_chromeos`
    /// selects the ChromeOS dogfood pref, as the C++ `IS_CHROMEOS` build does.
    pub fn new(
        target_prefs: Rc<PrefService>,
        key: &str,
        source_prefs: Rc<PrefService>,
        is_chromeos: bool,
    ) -> Self {
        let inner = Rc::new(RefCell::new(Inner {
            target_prefs,
            key: key.to_owned(),
            source_prefs: source_prefs.clone(),
            google_group_ids: BTreeSet::new(),
            sync_observation: None,
            is_chromeos,
        }));
        let pref_change_registrar = PrefChangeRegistrar::default();

        // Register for preference changes.
        pref_change_registrar.init(&source_prefs);
        let weak = Rc::downgrade(&inner);
        pref_change_registrar.add_closure(
            groups_sync_pref_name(is_chromeos),
            Rc::new(move || {
                if let Some(inner) = weak.upgrade() {
                    update_google_groups(&inner);
                }
            }),
        );

        // Also process the initial value.
        update_google_groups(&inner);

        Self {
            inner,
            pref_change_registrar,
        }
    }

    /// `RegisterProfilePrefs(registry)`: registers the dogfood groups sync pref
    /// as a list, with the sync priority of the platform.
    pub fn register_profile_prefs(registry: &PrefRegistrySyncable, is_chromeos: bool) {
        let flags = if is_chromeos {
            SYNCABLE_OS_PRIORITY_PREF
        } else {
            SYNCABLE_PRIORITY_PREF
        };
        registry.register_list_pref(groups_sync_pref_name(is_chromeos), flags);
    }

    /// `IsFeatureGroupControlled(feature)`: whether the study that is connected
    /// to `feature` has a non-empty `google_groups` filter.
    pub fn is_feature_group_controlled(features: &FeatureList, feature: &Feature) -> bool {
        !get_google_groups_param(features, feature).is_empty()
    }

    /// `IsFeatureEnabledForProfile(feature)`: whether `feature` is enabled, and,
    /// if its study has a `google_groups` filter, whether this profile is in one
    /// of the groups of the filter.
    pub fn is_feature_enabled_for_profile(
        &self,
        features: &FeatureList,
        feature: &Feature,
    ) -> bool {
        if !features.is_enabled(feature) {
            return false;
        }

        let google_groups_param = get_google_groups_param(features, feature);
        let group_strings: Vec<&str> = google_groups_param
            .split(GOOGLE_GROUP_FEATURE_PARAM_SEPARATOR)
            .map(trim_ascii_whitespace)
            .filter(|group| !group.is_empty())
            .collect();
        if group_strings.is_empty() {
            // No required Google Group for this experiment.
            return true;
        }

        let inner = self.inner.borrow();
        group_strings
            .iter()
            .any(|group| inner.google_group_ids.contains(*group))
    }

    /// `OnSyncServiceInitialized(sync_service)`: observes the sync service and
    /// honors its current state.
    pub fn on_sync_service_initialized(&mut self, sync_service: Rc<RefCell<dyn SyncService>>) {
        let observer: Rc<SyncObserver> = Rc::new(GoogleGroupsSyncObserver {
            inner: Rc::downgrade(&self.inner),
        });
        sync_service.borrow_mut().add_observer(observer.clone());
        self.inner.borrow_mut().sync_observation = Some(SyncObservation {
            service: sync_service.clone(),
            observer,
        });
        // Honor the initial state, in case OnStateChanged() never gets called.
        let service = sync_service.borrow();
        handle_state_changed(&self.inner, &*service);
    }

    /// `OnStateChanged(sync)`: the state of the sync service changed.
    pub fn on_state_changed(&self, sync: &dyn SyncService) {
        handle_state_changed(&self.inner, sync);
    }

    /// `OnSyncShutdown(sync)`: the sync service shut down, so the observation is
    /// forgotten, as in the observer of the sync service.
    pub fn on_sync_shutdown(&self) {
        self.inner.borrow_mut().sync_observation = None;
    }

    /// Resets the `SyncService` observation: removes the observer from the
    /// service, as `ScopedObservation::Reset()` does.
    fn reset_sync_observation(&self) {
        let observation = self.inner.borrow_mut().sync_observation.take();
        if let Some(SyncObservation { service, observer }) = observation {
            service.borrow_mut().remove_observer(&observer);
        }
    }
}

impl KeyedService for GoogleGroupsManager {
    /// `Shutdown()`: resets the sync service observation.
    fn shutdown(&mut self) {
        self.reset_sync_observation();
    }
}

impl Drop for GoogleGroupsManager {
    /// The destructor of `PrefChangeRegistrar` removes the pref observers, so
    /// that the source prefs stop calling this manager.
    fn drop(&mut self) {
        // The C++ `ScopedObservation` is destroyed before the registrar, so the
        // sync service observation is reset first.
        self.reset_sync_observation();
        self.pref_change_registrar.remove_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::ObserverList;
    use chromium_base::time::Time;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use components_signin_s5::account_info::CoreAccountInfo;
    use components_sync_base_2::{DataType, DataTypeSet};
    use components_sync_s1::engine::events::protocol_event_observer::ProtocolEventObserver;
    use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
    use components_sync_s2::engine::sync_status::SyncStatus;
    use components_sync_s2::service::sync_user_settings::SyncUserSettings;
    use components_sync_s3::service::sync_token_status::SyncTokenStatus;
    use components_sync_s5::type_status_map_for_debugging::TypeStatusMapForDebugging;
    use components_sync_s6::service::local_data_description::{DataId, LocalDataDescription};
    use components_sync_s6::service::sync_service::{
        BookmarksLimitExceededHelpClickedSource, DataTypeDownloadStatus, DisableReasonSet,
        Location, SyncSetupInProgressHandle, TriggerRefreshSource, UserActionableError,
    };
    use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
    use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
    use std::collections::{BTreeMap, HashMap};
    use std::path::PathBuf;
    use url_s2::gurl::GURL;

    const KEY: &str = "Default";
    const GROUP_CONTROLLED_FEATURE: Feature = Feature {
        name: "GroupControlledFeature",
        enabled_by_default: false,
    };
    const OTHER_FEATURE: Feature = Feature {
        name: "OtherFeature",
        enabled_by_default: false,
    };
    const SAMPLE_FEATURE: Feature = Feature {
        name: "SampleFeature",
        enabled_by_default: false,
    };

    /// An in-memory user pref store. The test helpers of `components-prefs-s2`
    /// are not public, so the store is copied here, as in `components-metrics-s1`.
    #[derive(Default)]
    struct MemoryPrefStore {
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
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }
        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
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
        fn commit_pending_write(
            &self,
            _reply_callback: Option<Box<dyn FnOnce()>>,
            _synchronous_done_callback: Option<Box<dyn FnOnce()>>,
            _task_queue: &chromium_base::task::TaskQueue,
        ) {
        }
        fn schedule_pending_lossy_writes(&self) {}
        fn on_store_deletion_from_disk(&self) {}
        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// A pref service with the preferences that `setup` registers.
    fn make_service(setup: impl FnOnce(&PrefRegistry)) -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        setup(&registry);
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    /// The target prefs: `TestingPrefServiceSimple` with the dictionary pref
    /// registered, as the C++ test does.
    fn make_target_prefs() -> Rc<PrefService> {
        make_service(|registry| {
            registry.register_preference(
                VARIATIONS_GOOGLE_GROUPS,
                Value::Dict(Dict::new()),
                0,
                RegisteredPrefType::Other,
            );
        })
    }

    /// The source prefs. The C++ test calls `RegisterProfilePrefs` on a syncable
    /// registry. Here the registry is a plain one, because the service needs an
    /// `Rc<PrefRegistry>` and a `PrefRegistrySyncable` cannot give one up. So the
    /// dogfood pref is registered with the flags of `register_profile_prefs`.
    fn make_source_prefs() -> Rc<PrefService> {
        make_service(|registry| {
            registry.register_preference(
                DOGFOOD_GROUPS_SYNC_PREF_NAME,
                Value::List(Vec::new()),
                SYNCABLE_PRIORITY_PREF,
                RegisteredPrefType::Other,
            );
        })
    }

    fn set_source_pref(source: &PrefService, groups: &[&str]) {
        let list: List = groups
            .iter()
            .map(|group| {
                let mut dict = Dict::new();
                dict.insert(
                    DOGFOOD_GROUPS_SYNC_PREF_GAIA_ID_KEY.to_owned(),
                    Value::String((*group).to_owned()),
                );
                Value::Dict(dict)
            })
            .collect();
        source.set_list(DOGFOOD_GROUPS_SYNC_PREF_NAME, list);
    }

    fn set_target_pref(target: &PrefService, groups: &[&str]) {
        let list: List = groups
            .iter()
            .map(|group| Value::String((*group).to_owned()))
            .collect();
        let mut dict = Dict::new();
        dict.insert(KEY.to_owned(), Value::List(list));
        target.set_dict(VARIATIONS_GOOGLE_GROUPS, dict);
    }

    fn check_target_pref(target: &PrefService, expected_groups: &[&str]) {
        let expected: List = expected_groups
            .iter()
            .map(|group| Value::String((*group).to_owned()))
            .collect();
        let dict = target.get_dict(VARIATIONS_GOOGLE_GROUPS);
        assert_eq!(dict.get(KEY), Some(&Value::List(expected)));
    }

    /// Feature `feature` enabled, with the `google_groups` parameter `groups`.
    fn features_with_groups(feature: &Feature, groups: &str) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(feature, true);
        features.set_param(feature, GOOGLE_GROUP_FEATURE_PARAM_NAME, groups);
        features
    }

    #[test]
    fn no_sync_groups_empty_list_written() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let _manager = GoogleGroupsManager::new(target.clone(), KEY, source, false);

        // There are no groups in the target pref.
        check_target_pref(&target, &[]);
    }

    #[test]
    fn empty_sync_groups_empty_list_written() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let _manager = GoogleGroupsManager::new(target.clone(), KEY, source.clone(), false);

        set_source_pref(&source, &[]);

        // There are no groups in the target pref.
        check_target_pref(&target, &[]);
    }

    #[test]
    fn source_sync_groups_written_to_empty_target() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let _manager = GoogleGroupsManager::new(target.clone(), KEY, source.clone(), false);

        set_source_pref(&source, &["123", "456"]);

        // The groups have been copied to the target pref.
        check_target_pref(&target, &["123", "456"]);
    }

    #[test]
    fn source_sync_groups_written_to_non_empty_target() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let _manager = GoogleGroupsManager::new(target.clone(), KEY, source.clone(), false);

        set_target_pref(&target, &["123", "456"]);

        // Now update the source prefs: one group is kept, one is deleted, and one
        // is added.
        set_source_pref(&source, &["123", "789"]);
        check_target_pref(&target, &["123", "789"]);
    }

    #[test]
    fn is_feature_group_controlled() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let _manager = GoogleGroupsManager::new(target, KEY, source, false);

        let features = features_with_groups(&GROUP_CONTROLLED_FEATURE, "1234");

        assert!(GoogleGroupsManager::is_feature_group_controlled(
            &features,
            &GROUP_CONTROLLED_FEATURE
        ));
        assert!(!GoogleGroupsManager::is_feature_group_controlled(
            &features,
            &OTHER_FEATURE
        ));
    }

    #[test]
    fn is_feature_enabled_for_profile() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let manager = GoogleGroupsManager::new(target, KEY, source.clone(), false);

        let relevant_group_id = "1234";
        let features = features_with_groups(&SAMPLE_FEATURE, relevant_group_id);

        set_source_pref(&source, &["123", "789"]);
        assert!(features.is_enabled(&SAMPLE_FEATURE));
        assert!(!manager.is_feature_enabled_for_profile(&features, &SAMPLE_FEATURE));

        set_source_pref(&source, &["123", relevant_group_id]);
        assert!(features.is_enabled(&SAMPLE_FEATURE));
        assert!(manager.is_feature_enabled_for_profile(&features, &SAMPLE_FEATURE));
    }

    #[test]
    fn is_feature_enabled_for_profile_multiple_groups() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let manager = GoogleGroupsManager::new(target, KEY, source.clone(), false);

        let relevant_group_id = "1234";
        let groups = format!("645{GOOGLE_GROUP_FEATURE_PARAM_SEPARATOR}{relevant_group_id}");
        let features = features_with_groups(&SAMPLE_FEATURE, &groups);

        set_source_pref(&source, &[relevant_group_id, "789"]);

        assert!(features.is_enabled(&SAMPLE_FEATURE));
        assert!(manager.is_feature_enabled_for_profile(&features, &SAMPLE_FEATURE));
    }

    #[test]
    fn is_feature_enabled_for_profile_for_disabled_feature() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let manager = GoogleGroupsManager::new(target, KEY, source.clone(), false);

        let relevant_group_id = "1234";
        // The parameters of a field trial that does not enable the feature: the
        // parameter is set, but the feature is not enabled.
        let mut features = FeatureList::default();
        features.set_param(
            &SAMPLE_FEATURE,
            GOOGLE_GROUP_FEATURE_PARAM_NAME,
            relevant_group_id,
        );

        set_source_pref(&source, &["123", relevant_group_id]);

        assert!(!features.is_enabled(&SAMPLE_FEATURE));
        assert!(!manager.is_feature_enabled_for_profile(&features, &SAMPLE_FEATURE));
    }

    /// The source pref is cleared: `CheckSourcePrefCleared()`.
    fn check_source_pref_cleared(source: &PrefService) {
        assert!(source.get_list(DOGFOOD_GROUPS_SYNC_PREF_NAME).is_empty());
    }

    /// `syncer::TestSyncService` as the C++ tests use it. The transport state is
    /// `Active` until `set_signed_out`, which makes it `Disabled`, as
    /// `SetSignedOut()` does. Like the C++ `SetSignedOut()`, it does not notify
    /// the observers. The methods that the tests do not call panic.
    struct FakeSyncService {
        signed_out: bool,
        observers: Vec<Rc<SyncObserver>>,
    }

    macro_rules! unused {
        ($what:literal) => {
            panic!(concat!(
                "the google groups manager tests do not call ",
                $what
            ))
        };
    }

    impl FakeSyncService {
        fn new() -> Self {
            Self {
                signed_out: false,
                observers: Vec::new(),
            }
        }

        /// `SetSignedOut()`.
        fn set_signed_out(&mut self) {
            self.signed_out = true;
        }
    }

    impl KeyedService for FakeSyncService {}

    impl SyncService for FakeSyncService {
        fn get_user_settings(&self) -> &dyn SyncUserSettings {
            unused!("get_user_settings")
        }
        fn get_user_settings_mut(&mut self) -> &mut dyn SyncUserSettings {
            unused!("get_user_settings_mut")
        }
        fn get_disable_reasons(&self) -> DisableReasonSet {
            unused!("get_disable_reasons")
        }
        fn get_transport_state(&self) -> TransportState {
            if self.signed_out {
                TransportState::Disabled
            } else {
                TransportState::Active
            }
        }
        fn get_user_actionable_error(&self) -> UserActionableError {
            unused!("get_user_actionable_error")
        }
        fn is_local_sync_enabled(&self) -> bool {
            unused!("is_local_sync_enabled")
        }
        fn get_account_info(&self) -> CoreAccountInfo {
            unused!("get_account_info")
        }
        fn has_sync_consent(&self) -> bool {
            unused!("has_sync_consent")
        }
        fn get_auth_error(&self) -> GoogleServiceAuthError {
            unused!("get_auth_error")
        }
        fn get_auth_error_time(&self) -> Time {
            unused!("get_auth_error_time")
        }
        fn has_cached_persistent_auth_error_for_metrics(&self) -> bool {
            unused!("has_cached_persistent_auth_error_for_metrics")
        }
        fn get_setup_in_progress_handle(&mut self) -> Box<SyncSetupInProgressHandle> {
            unused!("get_setup_in_progress_handle")
        }
        fn is_setup_in_progress(&self) -> bool {
            unused!("is_setup_in_progress")
        }
        fn get_preferred_data_types(&self) -> DataTypeSet {
            unused!("get_preferred_data_types")
        }
        fn get_data_types_for_transport_only_mode(&self) -> DataTypeSet {
            unused!("get_data_types_for_transport_only_mode")
        }
        fn get_active_data_types(&self) -> DataTypeSet {
            unused!("get_active_data_types")
        }
        fn get_types_with_pending_download_for_initial_sync(&self) -> DataTypeSet {
            unused!("get_types_with_pending_download_for_initial_sync")
        }
        fn get_types_with_unsynced_data(
            &self,
            _requested_types: DataTypeSet,
            _callback: Box<dyn FnOnce(HashMap<DataType, usize>)>,
        ) {
            unused!("get_types_with_unsynced_data")
        }
        fn get_local_data_descriptions(
            &mut self,
            _types: DataTypeSet,
            _callback: Box<dyn FnOnce(BTreeMap<DataType, LocalDataDescription>)>,
        ) {
            unused!("get_local_data_descriptions")
        }
        fn trigger_local_data_migration(&mut self, _types: DataTypeSet) {
            unused!("trigger_local_data_migration")
        }
        fn trigger_local_data_migration_for_items(
            &mut self,
            _items: BTreeMap<DataType, Vec<DataId>>,
        ) {
            unused!("trigger_local_data_migration_for_items")
        }
        fn acknowledge_bookmarks_limit_exceeded_error(
            &mut self,
            _source: BookmarksLimitExceededHelpClickedSource,
        ) {
            unused!("acknowledge_bookmarks_limit_exceeded_error")
        }
        fn select_type_and_migrate_local_data_items_when_active(
            &mut self,
            _data_type: DataType,
            _items: Vec<DataId>,
        ) {
            unused!("select_type_and_migrate_local_data_items_when_active")
        }
        fn get_download_status_for(&self, _data_type: DataType) -> DataTypeDownloadStatus {
            unused!("get_download_status_for")
        }
        fn get_current_device_cache_guids_for_all_gaia_ids(&self) -> BTreeSet<String> {
            unused!("get_current_device_cache_guids_for_all_gaia_ids")
        }
        fn on_data_type_requests_sync_startup(&mut self, _data_type: DataType) {
            unused!("on_data_type_requests_sync_startup")
        }
        fn trigger_refresh(&mut self, _source: TriggerRefreshSource, _types: &DataTypeSet) {
            unused!("trigger_refresh")
        }
        fn data_type_precondition_changed(&mut self, _data_type: DataType) {
            unused!("data_type_precondition_changed")
        }
        fn set_passkeys_locked(&mut self, _passkeys_locked: bool) {
            unused!("set_passkeys_locked")
        }
        fn send_explicit_passphrase_to_platform_client(&mut self) {
            unused!("send_explicit_passphrase_to_platform_client")
        }
        fn add_observer(&mut self, observer: Rc<SyncObserver>) {
            self.observers.push(observer);
        }
        fn remove_observer(&mut self, observer: &Rc<SyncObserver>) {
            self.observers.retain(|kept| !Rc::ptr_eq(kept, observer));
        }
        fn has_observer(&self, _observer: &Rc<SyncObserver>) -> bool {
            unused!("has_observer")
        }
        fn get_sync_token_status_for_debugging(&self) -> SyncTokenStatus {
            unused!("get_sync_token_status_for_debugging")
        }
        fn query_detailed_sync_status_for_debugging(&self, _result: &mut SyncStatus) -> bool {
            unused!("query_detailed_sync_status_for_debugging")
        }
        fn get_last_synced_time_for_debugging(&self) -> Time {
            unused!("get_last_synced_time_for_debugging")
        }
        fn get_last_cycle_snapshot_for_debugging(&self) -> SyncCycleSnapshot {
            unused!("get_last_cycle_snapshot_for_debugging")
        }
        fn get_type_status_map_for_debugging(&self) -> TypeStatusMapForDebugging {
            unused!("get_type_status_map_for_debugging")
        }
        fn get_entity_counts_for_debugging(&self, _callback: &mut dyn FnMut(&TypeEntitiesCount)) {
            unused!("get_entity_counts_for_debugging")
        }
        fn get_sync_service_url_for_debugging(&self) -> &GURL {
            unused!("get_sync_service_url_for_debugging")
        }
        fn get_local_sync_backend_folder_for_debugging(&self) -> PathBuf {
            unused!("get_local_sync_backend_folder_for_debugging")
        }
        fn get_unrecoverable_error_message_for_debugging(&self) -> String {
            unused!("get_unrecoverable_error_message_for_debugging")
        }
        fn get_unrecoverable_error_location_for_debugging(&self) -> Location {
            unused!("get_unrecoverable_error_location_for_debugging")
        }
        fn add_protocol_event_observer(
            &mut self,
            _observer: Rc<RefCell<dyn ProtocolEventObserver>>,
        ) {
            unused!("add_protocol_event_observer")
        }
        fn remove_protocol_event_observer(
            &mut self,
            _observer: &Rc<RefCell<dyn ProtocolEventObserver>>,
        ) {
            unused!("remove_protocol_event_observer")
        }
        fn get_all_nodes_for_debugging(&mut self, _callback: Box<dyn FnOnce(List)>) {
            unused!("get_all_nodes_for_debugging")
        }
    }

    #[test]
    fn clear_profile_prefs_not_previously_set() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let fake = Rc::new(RefCell::new(FakeSyncService::new()));
        let sync_service: Rc<RefCell<dyn SyncService>> = fake.clone();
        let mut manager = GoogleGroupsManager::new(target.clone(), KEY, source.clone(), false);
        manager.on_sync_service_initialized(sync_service.clone());

        // This just checks that ClearSigninScopedState() deals with the case where
        // the source pref was unset (i.e. is a no-op and doesn't crash).
        fake.borrow_mut().set_signed_out();
        manager.on_state_changed(&*sync_service.borrow());

        check_target_pref(&target, &[]);
    }

    #[test]
    fn clear_profile_prefs_clears_target_pref() {
        let target = make_target_prefs();
        let source = make_source_prefs();
        let fake = Rc::new(RefCell::new(FakeSyncService::new()));
        let sync_service: Rc<RefCell<dyn SyncService>> = fake.clone();
        let mut manager = GoogleGroupsManager::new(target.clone(), KEY, source.clone(), false);
        manager.on_sync_service_initialized(sync_service.clone());
        set_source_pref(&source, &["123", "456"]);
        check_target_pref(&target, &["123", "456"]);

        fake.borrow_mut().set_signed_out();
        manager.on_state_changed(&*sync_service.borrow());

        // Check the source and target prefs have been cleared.
        check_source_pref_cleared(&source);
        check_target_pref(&target, &[]);
    }
}
