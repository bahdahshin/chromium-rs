// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/sync_feature_status_for_migrations_recorder.{h,cc}`.
//!
//! Records prefs related to the status of Sync-the-feature itself as well as
//! all data types, which is useful for data migrations that run early during
//! browser startup, before any Sync machinery is initialized.
//!
//! The C++ class is a `SyncServiceObserver`. In Rust the embedder calls
//! [`SyncFeatureStatusForMigrationsRecorder::on_state_changed`] and
//! [`SyncFeatureStatusForMigrationsRecorder::on_sync_shutdown`] from its
//! observer registration. The constructor does not register the observer.

use chromium_base::metrics::Histograms;
use chromium_base::value::Value;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s2::pref_service::PrefService;
use components_sync_base_2::data_type::DataTypeSet;
use components_sync_base_2::data_type::{
    data_type_to_histogram_suffix, data_type_to_stable_lower_case_string, protocol_types, DataType,
};
use components_sync_s3::base::pref_names::prefs::internal::{
    SYNC_DATA_TYPE_STATUS_FOR_SYNC_TO_SIGNIN_MIGRATION_PREFIX,
    SYNC_FEATURE_STATUS_FOR_SYNC_TO_SIGNIN_MIGRATION,
};
use components_sync_s6::service::sync_service::{SyncService, TransportState};

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;

/// The three calls of `SyncService` that the recorder makes. Every
/// `SyncService` implements it, through the blanket implementation below, so
/// that a test can use a fake with only these three methods.
pub trait MigrationSyncStatus {
    /// `IsSyncFeatureEnabled()`.
    fn sync_feature_enabled(&self) -> bool;
    /// `GetTransportState()`.
    fn transport_state(&self) -> TransportState;
    /// `GetActiveDataTypes()`.
    fn active_data_types(&self) -> DataTypeSet;
}

impl<S: SyncService + ?Sized> MigrationSyncStatus for S {
    fn sync_feature_enabled(&self) -> bool {
        SyncService::is_sync_feature_enabled(self)
    }
    fn transport_state(&self) -> TransportState {
        SyncService::get_transport_state(self)
    }
    fn active_data_types(&self) -> DataTypeSet {
        SyncService::get_active_data_types(self)
    }
}

/// These values are persisted to logs *and* prefs. Entries should not be
/// renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncFeatureStatusForSyncToSigninMigration {
    Undefined = 0,
    // Deprecated: DisabledOrPaused = 1,
    Initializing = 2,
    Active = 3,
    Paused = 4,
    Disabled = 5,
}

/// `kMaxValue`.
pub const SYNC_FEATURE_STATUS_FOR_SYNC_TO_SIGNIN_MIGRATION_MAX_VALUE: i32 =
    SyncFeatureStatusForSyncToSigninMigration::Disabled as i32;

/// Safely converts an int (e.g. as read from PrefService) back to an enum
/// entry, falling back to `Undefined` if the value doesn't map to any enum
/// entry. The legacy value 1 (`kDisabledOrPaused`) falls back to `Undefined`.
pub fn sync_feature_status_for_sync_to_signin_migration_from_int(
    value: i32,
) -> SyncFeatureStatusForSyncToSigninMigration {
    match value {
        0 => SyncFeatureStatusForSyncToSigninMigration::Undefined,
        2 => SyncFeatureStatusForSyncToSigninMigration::Initializing,
        3 => SyncFeatureStatusForSyncToSigninMigration::Active,
        4 => SyncFeatureStatusForSyncToSigninMigration::Paused,
        5 => SyncFeatureStatusForSyncToSigninMigration::Disabled,
        _ => SyncFeatureStatusForSyncToSigninMigration::Undefined,
    }
}

fn get_data_type_status_pref_name(data_type: DataType) -> String {
    format!(
        "{}.{}",
        SYNC_DATA_TYPE_STATUS_FOR_SYNC_TO_SIGNIN_MIGRATION_PREFIX,
        data_type_to_stable_lower_case_string(data_type)
    )
}

/// `RegisterProfilePrefs`. `PrefRegistrySimple` is a `PrefRegistry` in C++, so
/// this takes the `PrefRegistry`.
pub fn register_profile_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        SYNC_FEATURE_STATUS_FOR_SYNC_TO_SIGNIN_MIGRATION,
        Value::Int(SyncFeatureStatusForSyncToSigninMigration::Undefined as i32),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    for data_type in protocol_types().iter() {
        registry.register_preference(
            &get_data_type_status_pref_name(data_type),
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }
}

/// `GetSyncFeatureStatusForSyncToSigninMigration(prefs)`.
pub fn get_sync_feature_status_for_sync_to_signin_migration(
    prefs: &PrefService,
) -> SyncFeatureStatusForSyncToSigninMigration {
    sync_feature_status_for_sync_to_signin_migration_from_int(
        prefs.get_integer(SYNC_FEATURE_STATUS_FOR_SYNC_TO_SIGNIN_MIGRATION),
    )
}

/// `GetSyncDataTypeActiveForSyncToSigninMigration(prefs, type)`.
pub fn get_sync_data_type_active_for_sync_to_signin_migration(
    prefs: &PrefService,
    data_type: DataType,
) -> bool {
    prefs.get_boolean(&get_data_type_status_pref_name(data_type))
}

/// Records prefs for the Sync-the-feature status and the data type statuses.
pub struct SyncFeatureStatusForMigrationsRecorder<'a> {
    prefs: &'a PrefService,
}

impl<'a> SyncFeatureStatusForMigrationsRecorder<'a> {
    /// Records the metrics of the status that the prefs had before this run,
    /// then determines the status from `sync` and writes it to the prefs.
    ///
    /// `prefs` and `sync` must outlive this object, which is the caller's
    /// duty since the C++ class also keeps raw pointers to them.
    pub fn new<S: MigrationSyncStatus + ?Sized>(
        prefs: &'a PrefService,
        sync: &S,
        histograms: &Histograms,
    ) -> Self {
        let recorder = Self { prefs };

        // Record metrics on the pre-existing status.
        let old_status = get_sync_feature_status_for_sync_to_signin_migration(prefs);
        histograms.record(
            "Sync.FeatureStatusForSyncToSigninMigration",
            old_status as i64,
        );

        if old_status == SyncFeatureStatusForSyncToSigninMigration::Active {
            for data_type in protocol_types().iter() {
                let type_status = prefs.get_boolean(&get_data_type_status_pref_name(data_type));
                histograms.record(
                    &format!(
                        "Sync.DataTypeActiveForSyncToSigninMigration.{}",
                        data_type_to_histogram_suffix(data_type)
                    ),
                    i64::from(type_status),
                );
            }
        }

        // Query the initial state. This ensures that any pre-existing pref values
        // get overridden, and can't carry over into this or future runs of Chrome.
        recorder.on_state_changed(sync);
        recorder
    }

    /// `OnStateChanged(sync)`: writes the overall status and the per-data-type
    /// statuses to the prefs.
    pub fn on_state_changed<S: MigrationSyncStatus + ?Sized>(&self, sync: &S) {
        // Determine overall Sync-the-feature status and persist it to prefs.
        let status = determine_sync_feature_status(sync);
        self.prefs.set_integer(
            SYNC_FEATURE_STATUS_FOR_SYNC_TO_SIGNIN_MIGRATION,
            status as i32,
        );

        // Determine per-data-type status (which can only be true if the overall
        // feature is active) and persist to prefs.
        let feature_is_active = status == SyncFeatureStatusForSyncToSigninMigration::Active;
        let active_types = sync.active_data_types();
        for data_type in protocol_types().iter() {
            self.prefs.set_boolean(
                &get_data_type_status_pref_name(data_type),
                feature_is_active && active_types.has(data_type),
            );
        }
    }

    /// `OnSyncShutdown(sync)`. The observer removal is done by the embedder.
    pub fn on_sync_shutdown<S: MigrationSyncStatus + ?Sized>(&self, _sync: &S) {}
}

fn determine_sync_feature_status<S: MigrationSyncStatus + ?Sized>(
    sync: &S,
) -> SyncFeatureStatusForSyncToSigninMigration {
    if !sync.sync_feature_enabled() {
        return SyncFeatureStatusForSyncToSigninMigration::Disabled;
    }
    match sync.transport_state() {
        TransportState::Disabled => SyncFeatureStatusForSyncToSigninMigration::Disabled,
        TransportState::Paused => SyncFeatureStatusForSyncToSigninMigration::Paused,
        TransportState::StartDeferred
        | TransportState::Initializing
        | TransportState::PendingDesiredConfiguration
        | TransportState::Configuring => SyncFeatureStatusForSyncToSigninMigration::Initializing,
        TransportState::Active => SyncFeatureStatusForSyncToSigninMigration::Active,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::value::Dict;

    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    /// A sync service with the three calls of the recorder.
    struct FakeSync {
        feature_enabled: Cell<bool>,
        transport_state: Cell<TransportState>,
        active_types: RefCell<DataTypeSet>,
    }

    impl FakeSync {
        /// Sync-the-feature is enabled and active, with all of `types` active.
        fn new() -> Self {
            Self {
                feature_enabled: Cell::new(true),
                transport_state: Cell::new(TransportState::Active),
                active_types: RefCell::new(DataTypeSet::from_types(&[
                    DataType::Bookmarks,
                    DataType::Passwords,
                    DataType::ReadingList,
                ])),
            }
        }

        fn set_active_types(&self, types: &[DataType]) {
            *self.active_types.borrow_mut() = DataTypeSet::from_types(types);
        }
    }

    impl MigrationSyncStatus for FakeSync {
        fn sync_feature_enabled(&self) -> bool {
            self.feature_enabled.get()
        }
        fn transport_state(&self) -> TransportState {
            self.transport_state.get()
        }
        fn active_data_types(&self) -> DataTypeSet {
            *self.active_types.borrow()
        }
    }

    fn get_sync_feature_status(prefs: &PrefService) -> SyncFeatureStatusForSyncToSigninMigration {
        get_sync_feature_status_for_sync_to_signin_migration(prefs)
    }

    fn get_data_type_status(prefs: &PrefService, data_type: DataType) -> bool {
        get_sync_data_type_active_for_sync_to_signin_migration(prefs, data_type)
    }

    /// A user pref store that keeps its values in memory. It is always loaded.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for MemoryPrefStore {
        fn add_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}
        fn remove_observer(&self, _observer: &Rc<dyn PrefStoreObserver>) {}
        fn has_observers(&self) -> bool {
            false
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
        fn remove_value(&self, key: &str, _flags: u32) {
            remove_by_dotted_path(&mut self.values.borrow_mut(), key);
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
        fn report_value_changed(&self, _key: &str, _flags: u32) {}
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
        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}
        fn schedule_pending_lossy_writes(&self) {}
        fn on_store_deletion_from_disk(&self) {}
        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    fn make_prefs() -> Rc<PrefService> {
        let registry = PrefRegistry::new();
        register_profile_prefs(&registry);
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(Rc::new(registry))
    }

    #[test]
    fn all_enabled() {
        let prefs = make_prefs();
        let sync = FakeSync::new();
        let histograms = Histograms::default();
        let _recorder = SyncFeatureStatusForMigrationsRecorder::new(&prefs, &sync, &histograms);
        // The recorder should have marked everything as active.
        assert_eq!(
            get_sync_feature_status(&prefs),
            SyncFeatureStatusForSyncToSigninMigration::Active
        );
        assert!(get_data_type_status(&prefs, DataType::Bookmarks));
        assert!(get_data_type_status(&prefs, DataType::Passwords));
        assert!(get_data_type_status(&prefs, DataType::ReadingList));
    }

    #[test]
    fn no_sync_consent() {
        let prefs = make_prefs();
        let sync = FakeSync::new();
        // Sync-the-feature is disabled, but all the data types are active (in
        // transport mode).
        sync.feature_enabled.set(false);
        let histograms = Histograms::default();
        let _recorder = SyncFeatureStatusForMigrationsRecorder::new(&prefs, &sync, &histograms);
        // Everything is marked as disabled, even though the data types were active.
        assert_eq!(
            get_sync_feature_status(&prefs),
            SyncFeatureStatusForSyncToSigninMigration::Disabled
        );
        assert!(!get_data_type_status(&prefs, DataType::Bookmarks));
        assert!(!get_data_type_status(&prefs, DataType::Passwords));
        assert!(!get_data_type_status(&prefs, DataType::ReadingList));
    }

    #[test]
    fn initializing() {
        let prefs = make_prefs();
        let sync = FakeSync::new();
        sync.transport_state.set(TransportState::Initializing);
        sync.set_active_types(&[]);
        let histograms = Histograms::default();
        let _recorder = SyncFeatureStatusForMigrationsRecorder::new(&prefs, &sync, &histograms);
        assert_eq!(
            get_sync_feature_status(&prefs),
            SyncFeatureStatusForSyncToSigninMigration::Initializing
        );
        assert!(!get_data_type_status(&prefs, DataType::Bookmarks));
        assert!(!get_data_type_status(&prefs, DataType::Passwords));
        assert!(!get_data_type_status(&prefs, DataType::ReadingList));
    }

    #[test]
    fn types_disabled() {
        let prefs = make_prefs();
        let sync = FakeSync::new();
        // Bookmarks is disabled by the user, and passwords failed to start up.
        sync.set_active_types(&[DataType::ReadingList]);
        let histograms = Histograms::default();
        let _recorder = SyncFeatureStatusForMigrationsRecorder::new(&prefs, &sync, &histograms);
        assert_eq!(
            get_sync_feature_status(&prefs),
            SyncFeatureStatusForSyncToSigninMigration::Active
        );
        assert!(!get_data_type_status(&prefs, DataType::Bookmarks));
        assert!(!get_data_type_status(&prefs, DataType::Passwords));
        assert!(get_data_type_status(&prefs, DataType::ReadingList));
    }

    #[test]
    fn sync_paused() {
        let prefs = make_prefs();
        let sync = FakeSync::new();
        // Sync is paused due to an auth error.
        sync.transport_state.set(TransportState::Paused);
        sync.set_active_types(&[]);
        let histograms = Histograms::default();
        let _recorder = SyncFeatureStatusForMigrationsRecorder::new(&prefs, &sync, &histograms);
        assert_eq!(
            get_sync_feature_status(&prefs),
            SyncFeatureStatusForSyncToSigninMigration::Paused
        );
        assert!(!get_data_type_status(&prefs, DataType::Bookmarks));
        assert!(!get_data_type_status(&prefs, DataType::Passwords));
        assert!(!get_data_type_status(&prefs, DataType::ReadingList));
    }

    #[test]
    fn startup_sequence() {
        let prefs = make_prefs();
        let sync = FakeSync::new();
        // Initially, everything is enabled, but the sync service is initializing.
        sync.transport_state.set(TransportState::Initializing);
        sync.set_active_types(&[]);
        let histograms = Histograms::default();
        let recorder = SyncFeatureStatusForMigrationsRecorder::new(&prefs, &sync, &histograms);
        assert_eq!(
            get_sync_feature_status(&prefs),
            SyncFeatureStatusForSyncToSigninMigration::Initializing
        );
        assert!(!get_data_type_status(&prefs, DataType::Bookmarks));

        // The sync service moves on to "configuring". This doesn't make a difference.
        sync.transport_state.set(TransportState::Configuring);
        recorder.on_state_changed(&sync);
        assert_eq!(
            get_sync_feature_status(&prefs),
            SyncFeatureStatusForSyncToSigninMigration::Initializing
        );
        assert!(!get_data_type_status(&prefs, DataType::Bookmarks));
        assert!(!get_data_type_status(&prefs, DataType::Passwords));
        assert!(!get_data_type_status(&prefs, DataType::ReadingList));

        // Finally, the sync service becomes active.
        sync.transport_state.set(TransportState::Active);
        sync.set_active_types(&[
            DataType::Bookmarks,
            DataType::Passwords,
            DataType::ReadingList,
        ]);
        recorder.on_state_changed(&sync);
        assert_eq!(
            get_sync_feature_status(&prefs),
            SyncFeatureStatusForSyncToSigninMigration::Active
        );
        assert!(get_data_type_status(&prefs, DataType::Bookmarks));
        assert!(get_data_type_status(&prefs, DataType::Passwords));
        assert!(get_data_type_status(&prefs, DataType::ReadingList));
    }

    #[test]
    fn records_metrics_on_startup() {
        let prefs = make_prefs();
        let sync = FakeSync::new();
        // First run of Chrome: no pre-existing status is recorded in prefs yet.
        sync.transport_state.set(TransportState::Initializing);
        sync.set_active_types(&[]);

        // Once the recorder gets created, it should record the pre-existing
        // state, which is "undefined".
        let histograms = Histograms::default();
        let recorder = SyncFeatureStatusForMigrationsRecorder::new(&prefs, &sync, &histograms);
        assert_eq!(
            histograms.samples("Sync.FeatureStatusForSyncToSigninMigration"),
            vec![SyncFeatureStatusForSyncToSigninMigration::Undefined as i64]
        );
        assert!(histograms
            .samples("Sync.DataTypeActiveForSyncToSigninMigration.BOOKMARK")
            .is_empty());
        assert!(histograms
            .samples("Sync.DataTypeActiveForSyncToSigninMigration.PASSWORD")
            .is_empty());

        // Further changes at runtime have no impact on the histograms, but they
        // still get written to prefs.
        sync.transport_state.set(TransportState::Active);
        sync.set_active_types(&[
            DataType::Bookmarks,
            DataType::Passwords,
            DataType::ReadingList,
        ]);
        recorder.on_state_changed(&sync);
        assert_eq!(
            get_sync_feature_status(&prefs),
            SyncFeatureStatusForSyncToSigninMigration::Active
        );
        assert!(get_data_type_status(&prefs, DataType::Bookmarks));
        assert!(get_data_type_status(&prefs, DataType::Passwords));
        // The histograms of the recorder keep only the samples of its creation.
        assert_eq!(
            histograms.samples("Sync.FeatureStatusForSyncToSigninMigration"),
            vec![SyncFeatureStatusForSyncToSigninMigration::Undefined as i64]
        );
        assert!(histograms
            .samples("Sync.DataTypeActiveForSyncToSigninMigration.BOOKMARK")
            .is_empty());
        assert!(histograms
            .samples("Sync.DataTypeActiveForSyncToSigninMigration.PASSWORD")
            .is_empty());

        // Simulate a Chrome restart: the sync service is "initializing" again, and
        // the recorder gets re-created. The state at the end of the previous run
        // is recorded.
        sync.transport_state.set(TransportState::Initializing);
        let restart_histograms = Histograms::default();
        let _recorder =
            SyncFeatureStatusForMigrationsRecorder::new(&prefs, &sync, &restart_histograms);
        assert_eq!(
            restart_histograms.samples("Sync.FeatureStatusForSyncToSigninMigration"),
            vec![SyncFeatureStatusForSyncToSigninMigration::Active as i64]
        );
        assert_eq!(
            restart_histograms.samples("Sync.DataTypeActiveForSyncToSigninMigration.BOOKMARK"),
            vec![1]
        );
        assert_eq!(
            restart_histograms.samples("Sync.DataTypeActiveForSyncToSigninMigration.PASSWORD"),
            vec![1]
        );
    }
}
