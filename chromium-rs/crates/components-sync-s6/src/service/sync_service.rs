// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/sync_service.{h,cc}`.
//!
//! [`SyncService`] is the interface of the sync service. The C++ class has
//! only pure virtual methods, apart from the few that call them. Those few are
//! default methods of the trait. The C++ `KeyedService` base is the supertrait
//! [`KeyedService`].
//!
//! The C++ `GetUserSettings()` has a const and a non-const overload. The
//! const one is [`SyncService::get_user_settings`] and the other one is
//! [`SyncService::get_user_settings_mut`].
//!
//! The Android part of the header (`GetJavaObject` and
//! `SetInvalidationsForSessionsEnabled`) is not ported.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_base::value::List;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::engine::events::protocol_event_observer::ProtocolEventObserver;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::engine::sync_status::SyncStatus;
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s2::service::sync_user_settings::SyncUserSettings;
use components_sync_s3::service::sync_token_status::SyncTokenStatus;
use components_sync_s5::type_status_map_for_debugging::TypeStatusMapForDebugging;
use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use url_s2::gurl::GURL;

use crate::service::local_data_description::{DataId, LocalDataDescription};

/// Whether the build is for ChromeOS. The C++ `#if BUILDFLAG(IS_CHROMEOS)`
/// check in `CanSyncFeatureStart` is compiled in only for that build. The
/// ChromeOS build sets this to true.
pub const IS_CHROMEOS: bool = false;

/// `SyncService::DisableReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DisableReason {
    EnterprisePolicy = 0,
    NotSignedIn = 1,
    UnrecoverableError = 2,
}

/// `SyncService::DisableReasonSet`: a `base::EnumSet<DisableReason>`, a set of
/// the bits of the reasons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisableReasonSet(u32);

impl DisableReasonSet {
    /// The empty set.
    pub fn new() -> Self {
        Self(0)
    }

    /// `EnumSet::Has`.
    pub fn has(&self, reason: DisableReason) -> bool {
        self.0 & (1 << reason as u32) != 0
    }

    /// `EnumSet::empty`.
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// `EnumSet::Put`.
    pub fn put(&mut self, reason: DisableReason) {
        self.0 |= 1 << reason as u32;
    }

    /// `EnumSet::Remove`.
    pub fn remove(&mut self, reason: DisableReason) {
        self.0 &= !(1 << reason as u32);
    }
}

impl FromIterator<DisableReason> for DisableReasonSet {
    fn from_iter<I: IntoIterator<Item = DisableReason>>(iter: I) -> Self {
        let mut set = Self::new();
        for reason in iter {
            set.put(reason);
        }
        set
    }
}

/// `SyncService::TransportState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportState {
    Disabled,
    Paused,
    StartDeferred,
    Initializing,
    PendingDesiredConfiguration,
    Configuring,
    Active,
}

/// `SyncService::UserActionableError`, with the values of the Linux and
/// ChromeOS builds. The values of Android and iOS are not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UserActionableError {
    None = 0,
    SignInNeedsUpdate = 1,
    NeedsPassphrase = 2,
    NeedsTrustedVaultKeyForPasswords = 3,
    NeedsTrustedVaultKeyForEverything = 4,
    TrustedVaultRecoverabilityDegradedForPasswords = 5,
    TrustedVaultRecoverabilityDegradedForEverything = 6,
    NeedsSettingsConfirmation = 7,
    UnrecoverableError = 8,
    NeedsClientUpgrade = 10,
    BookmarksLimitExceeded = 11,
    PasskeysLocked = 13,
}

impl UserActionableError {
    /// `kMaxValue` of the Linux build.
    pub const MAX_VALUE: Self = Self::PasskeysLocked;
}

/// `SyncService::DataTypeDownloadStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataTypeDownloadStatus {
    WaitingForUpdates = 0,
    UpToDate = 1,
    Error = 2,
}

/// `SyncService::BookmarksLimitExceededHelpClickedSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarksLimitExceededHelpClickedSource {
    Settings = 0,
    SyncErrorMessage = 1,
    ProfileMenu = 2,
    IdentityErrorInfoPill = 3,
    AccountMenu = 4,
}

impl BookmarksLimitExceededHelpClickedSource {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AccountMenu;
}

/// `SyncService::TriggerRefreshSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerRefreshSource {
    Unknown = 0,
    BrowserTabsModelProvider = 1,
    AndroidSyncServiceBridge = 2,
    SyncInvalidationsService = 3,
    LocalSync = 4,
    SyncInternals = 5,
    ForeignSessionHelper = 6,
}

impl TriggerRefreshSource {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ForeignSessionHelper;
}

/// `base::Location`: the place in the source code of a call. No crate has the
/// class, so it has the three fields that the C++ class keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Location {
    pub file_name: &'static str,
    pub function_name: &'static str,
    pub line_number: i32,
}

/// `syncer::SyncSetupInProgressHandle`: while it lives, the setup of sync is
/// in progress. Dropping it runs the callback that the owner gave.
pub struct SyncSetupInProgressHandle {
    on_destroy: Option<Box<dyn FnOnce()>>,
}

impl SyncSetupInProgressHandle {
    /// The C++ constructor, which takes the callback to run on destruction.
    pub fn new(on_destroy: Box<dyn FnOnce()>) -> Self {
        Self {
            on_destroy: Some(on_destroy),
        }
    }
}

impl Drop for SyncSetupInProgressHandle {
    /// `~SyncSetupInProgressHandle`: runs the callback.
    fn drop(&mut self) {
        if let Some(on_destroy) = self.on_destroy.take() {
            on_destroy();
        }
    }
}

/// `syncer::SyncService`: the interface of the sync service. The observers
/// are held as `Rc`, as the C++ observers are raw pointers that the caller
/// keeps alive.
pub trait SyncService: KeyedService {
    /// `SyncService::GetUserSettings()`, the const overload.
    fn get_user_settings(&self) -> &dyn SyncUserSettings;

    /// `SyncService::GetUserSettings()`, the non-const overload.
    fn get_user_settings_mut(&mut self) -> &mut dyn SyncUserSettings;

    fn get_disable_reasons(&self) -> DisableReasonSet;

    /// `SyncService::HasDisableReason`.
    fn has_disable_reason(&self, reason: DisableReason) -> bool {
        self.get_disable_reasons().has(reason)
    }

    fn get_transport_state(&self) -> TransportState;

    fn get_user_actionable_error(&self) -> UserActionableError;

    fn is_local_sync_enabled(&self) -> bool;

    fn get_account_info(&self) -> CoreAccountInfo;

    fn has_sync_consent(&self) -> bool;

    /// `SyncService::HasCompletedSyncCycle`.
    fn has_completed_sync_cycle(&self) -> bool {
        self.get_last_cycle_snapshot_for_debugging()
            .is_initialized()
    }

    fn get_auth_error(&self) -> GoogleServiceAuthError;

    fn get_auth_error_time(&self) -> Time;

    fn has_cached_persistent_auth_error_for_metrics(&self) -> bool;

    /// `SyncService::IsSyncFeatureEnabled`.
    fn is_sync_feature_enabled(&self) -> bool {
        // Note: IsInitialSyncFeatureSetupComplete() shouldn't usually be true if
        // we don't have a primary account, but it could happen if the account
        // changes from primary to secondary.
        self.can_sync_feature_start()
            && self
                .get_user_settings()
                .is_initial_sync_feature_setup_complete()
    }

    /// `SyncService::HasUnrecoverableError`.
    fn has_unrecoverable_error(&self) -> bool {
        self.has_disable_reason(DisableReason::UnrecoverableError)
    }

    /// `SyncService::IsEngineInitialized`.
    fn is_engine_initialized(&self) -> bool {
        match self.get_transport_state() {
            TransportState::Disabled
            | TransportState::Paused
            | TransportState::StartDeferred
            | TransportState::Initializing => false,
            TransportState::PendingDesiredConfiguration
            | TransportState::Configuring
            | TransportState::Active => true,
        }
    }

    /// `SyncService::CanSyncFeatureStart`.
    fn can_sync_feature_start(&self) -> bool {
        self.get_disable_reasons().is_empty()
            && !(IS_CHROMEOS
                && self
                    .get_user_settings()
                    .is_sync_feature_disabled_via_dashboard())
            && self.has_sync_consent()
    }

    /// `SyncService::IsSyncFeatureActive`.
    fn is_sync_feature_active(&self) -> bool {
        if !self.is_sync_feature_enabled() {
            return false;
        }
        match self.get_transport_state() {
            TransportState::Disabled
            | TransportState::Paused
            | TransportState::StartDeferred
            | TransportState::Initializing
            | TransportState::PendingDesiredConfiguration => false,
            TransportState::Configuring | TransportState::Active => true,
        }
    }

    #[must_use]
    fn get_setup_in_progress_handle(&mut self) -> Box<SyncSetupInProgressHandle>;

    fn is_setup_in_progress(&self) -> bool;

    fn get_preferred_data_types(&self) -> DataTypeSet;

    fn get_data_types_for_transport_only_mode(&self) -> DataTypeSet;

    fn get_active_data_types(&self) -> DataTypeSet;

    fn get_types_with_pending_download_for_initial_sync(&self) -> DataTypeSet;

    /// `GetTypesWithUnsyncedData`. The callback gets the count of unsynced
    /// items of each type. The C++ `flat_hash_map` is a `HashMap` here.
    fn get_types_with_unsynced_data(
        &self,
        requested_types: DataTypeSet,
        callback: Box<dyn FnOnce(HashMap<DataType, usize>)>,
    );

    fn get_local_data_descriptions(
        &mut self,
        types: DataTypeSet,
        callback: Box<dyn FnOnce(BTreeMap<DataType, LocalDataDescription>)>,
    );

    fn trigger_local_data_migration(&mut self, types: DataTypeSet);

    fn trigger_local_data_migration_for_items(&mut self, items: BTreeMap<DataType, Vec<DataId>>);

    fn acknowledge_bookmarks_limit_exceeded_error(
        &mut self,
        source: BookmarksLimitExceededHelpClickedSource,
    );

    fn select_type_and_migrate_local_data_items_when_active(
        &mut self,
        data_type: DataType,
        items: Vec<DataId>,
    );

    fn get_download_status_for(&self, data_type: DataType) -> DataTypeDownloadStatus;

    /// `GetCurrentDeviceCacheGuidsForAllGaiaIds`. The C++ `flat_set` is sorted,
    /// so it is a `BTreeSet` here.
    fn get_current_device_cache_guids_for_all_gaia_ids(&self) -> BTreeSet<String>;

    fn on_data_type_requests_sync_startup(&mut self, data_type: DataType);

    fn trigger_refresh(&mut self, source: TriggerRefreshSource, types: &DataTypeSet);

    fn data_type_precondition_changed(&mut self, data_type: DataType);

    fn set_passkeys_locked(&mut self, passkeys_locked: bool);

    fn send_explicit_passphrase_to_platform_client(&mut self);

    fn add_observer(
        &mut self,
        observer: Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    );

    fn remove_observer(
        &mut self,
        observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    );

    fn has_observer(
        &self,
        observer: &Rc<dyn SyncServiceObserver<SyncService = dyn SyncService>>,
    ) -> bool;

    fn get_sync_token_status_for_debugging(&self) -> SyncTokenStatus;

    /// `QueryDetailedSyncStatusForDebugging`: writes the status into `result`.
    fn query_detailed_sync_status_for_debugging(&self, result: &mut SyncStatus) -> bool;

    fn get_last_synced_time_for_debugging(&self) -> Time;

    fn get_last_cycle_snapshot_for_debugging(&self) -> SyncCycleSnapshot;

    fn get_type_status_map_for_debugging(&self) -> TypeStatusMapForDebugging;

    /// `GetEntityCountsForDebugging`: the callback gets the count of each type.
    fn get_entity_counts_for_debugging(&self, callback: &mut dyn FnMut(&TypeEntitiesCount));

    fn get_sync_service_url_for_debugging(&self) -> &GURL;

    fn get_local_sync_backend_folder_for_debugging(&self) -> PathBuf;

    fn get_unrecoverable_error_message_for_debugging(&self) -> String;

    fn get_unrecoverable_error_location_for_debugging(&self) -> Location;

    fn add_protocol_event_observer(&mut self, observer: Rc<RefCell<dyn ProtocolEventObserver>>);

    fn remove_protocol_event_observer(&mut self, observer: &Rc<RefCell<dyn ProtocolEventObserver>>);

    /// `GetAllNodesForDebugging`: the callback gets the list of all nodes.
    fn get_all_nodes_for_debugging(&mut self, callback: Box<dyn FnOnce(List)>);
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn disable_reason_set_puts_has_and_removes_reasons() {
        let mut set = DisableReasonSet::new();
        assert!(set.is_empty());
        assert!(!set.has(DisableReason::NotSignedIn));

        set.put(DisableReason::NotSignedIn);
        set.put(DisableReason::UnrecoverableError);
        assert!(!set.is_empty());
        assert!(set.has(DisableReason::NotSignedIn));
        assert!(set.has(DisableReason::UnrecoverableError));
        assert!(!set.has(DisableReason::EnterprisePolicy));

        set.remove(DisableReason::NotSignedIn);
        assert!(!set.has(DisableReason::NotSignedIn));
        assert!(set.has(DisableReason::UnrecoverableError));
    }

    #[test]
    fn disable_reason_set_collects_reasons() {
        let set: DisableReasonSet = [DisableReason::EnterprisePolicy].into_iter().collect();
        assert_eq!(set, {
            let mut expected = DisableReasonSet::new();
            expected.put(DisableReason::EnterprisePolicy);
            expected
        });
    }

    #[test]
    fn setup_in_progress_handle_runs_its_callback_once_when_dropped() {
        let calls = Rc::new(Cell::new(0));
        let sink = calls.clone();
        let handle = SyncSetupInProgressHandle::new(Box::new(move || sink.set(sink.get() + 1)));
        assert_eq!(calls.get(), 0);
        drop(handle);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn max_values_are_the_last_values_of_the_linux_build() {
        assert_eq!(
            UserActionableError::MAX_VALUE,
            UserActionableError::PasskeysLocked
        );
        assert_eq!(UserActionableError::PasskeysLocked as i32, 13);
        assert_eq!(BookmarksLimitExceededHelpClickedSource::MAX_VALUE as i32, 4);
        assert_eq!(TriggerRefreshSource::MAX_VALUE as i32, 6);
    }

    #[test]
    fn engine_states_are_in_the_order_of_the_header() {
        assert_eq!(TransportState::Disabled as u8, 0);
        assert_eq!(TransportState::Active as u8, 6);
    }
}
