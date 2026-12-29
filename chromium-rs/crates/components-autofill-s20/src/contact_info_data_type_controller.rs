// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/autofill/core/browser/webdata/addresses/contact_info_data_type_controller.h`
//! and `.cc`.
//!
//! The C++ class derives from `DataTypeController`. Here the base controller is
//! a field, and the overrides are methods of this type. The build is Linux, so
//! `IsContactInfoDataTypeForCustomPassphraseUsersEnabled` takes the ChromeOS
//! flag as `false`, as the C++ non-ChromeOS build does.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use components_signin_s1::account_managed_status_finder_outcome::AccountManagedStatusFinderOutcome;
use components_sync_base_2::DataType;
use components_sync_s1::base::features::{
    is_contact_info_data_type_for_custom_passphrase_users_enabled,
    SYNC_ENABLE_CONTACT_INFO_DATA_TYPE_FOR_DASHER_USERS,
};
use components_sync_s1::base::sync_mode::SyncMode;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s2::service::configure_context::ConfigureContext;
use components_sync_s9::data_type_controller::{
    DataTypeController, DataTypeLocalDataBatchUploader, DelegateRef, ModelLoadCallback,
    PreconditionContext, PreconditionState, StopCallback,
};

use crate::sync_service_handle::{ObserverRef, PreconditionObserver, SyncServiceHandle};

/// `IsContactInfoDataTypeForCustomPassphraseUsersEnabled` takes this flag. The
/// port is built for Linux, where the function returns true.
const IS_CHROMEOS: bool = false;

/// `GetPreconditionStateFromAccountManagedStatus`. Dasher users are not
/// supported, unless the feature for them is enabled.
fn get_precondition_state_from_account_managed_status(
    features: &FeatureList,
    account_managed_status: AccountManagedStatusFinderOutcome,
) -> PreconditionState {
    // If the feature is enabled, all account types are supported.
    if features.is_enabled(&SYNC_ENABLE_CONTACT_INFO_DATA_TYPE_FOR_DASHER_USERS) {
        return PreconditionState::PreconditionsMet;
    }
    match account_managed_status {
        AccountManagedStatusFinderOutcome::ConsumerGmail
        | AccountManagedStatusFinderOutcome::ConsumerWellKnown
        | AccountManagedStatusFinderOutcome::ConsumerNotWellKnown
        | AccountManagedStatusFinderOutcome::EnterpriseGoogleDotCom => {
            PreconditionState::PreconditionsMet
        }
        AccountManagedStatusFinderOutcome::Enterprise => PreconditionState::MustStopAndClearData,
        // If the account status cannot be determined (immediately), keep the data
        // to prevent redownloading once the status was determined.
        AccountManagedStatusFinderOutcome::Pending
        | AccountManagedStatusFinderOutcome::Error
        | AccountManagedStatusFinderOutcome::Timeout => PreconditionState::MustStopAndKeepData,
    }
}

/// `ContactInfoDataTypeController`: controls syncing of `CONTACT_INFO`.
pub struct ContactInfoDataTypeController<P: ?Sized + 'static> {
    /// The base `DataTypeController`.
    base: DataTypeController<P>,
    /// `sync_mode_`, set by `LoadModels`.
    sync_mode: Cell<SyncMode>,
    /// The sync service, as `sync_service_observation_` has it.
    sync_service: Rc<dyn SyncServiceHandle>,
    /// The feature state that the preconditions read.
    features: Rc<FeatureList>,
    /// The observer, which is registered with `sync_service`. Its
    /// `is_observing()` is `sync_service_observation_.IsObserving()`.
    observer: Rc<PreconditionObserver>,
    observer_ref: ObserverRef,
}

impl<P: ?Sized + 'static> ContactInfoDataTypeController<P> {
    /// `ContactInfoDataTypeController(delegate_for_full_sync_mode,
    /// delegate_for_transport_mode, sync_service, batch_uploader)`.
    ///
    /// # Panics
    ///
    /// Panics if the base controller rejects the delegates, as the C++ base
    /// controller does when there is no transport-only delegate.
    pub fn new(
        delegate_for_full_sync_mode: DelegateRef<P>,
        delegate_for_transport_mode: Option<DelegateRef<P>>,
        sync_service: Rc<dyn SyncServiceHandle>,
        batch_uploader: Option<Box<dyn DataTypeLocalDataBatchUploader>>,
        features: Rc<FeatureList>,
    ) -> Self {
        let base = DataTypeController::new(
            DataType::ContactInfo,
            delegate_for_full_sync_mode,
            delegate_for_transport_mode,
            batch_uploader,
        );
        // `sync_service_observation_.Observe(sync_service)`.
        let observer = PreconditionObserver::new(DataType::ContactInfo, sync_service.clone(), true);
        let observer_ref: ObserverRef = observer.clone();
        sync_service.add_observer(observer_ref.clone());
        Self {
            base,
            sync_mode: Cell::new(SyncMode::Full),
            sync_service,
            features,
            observer,
            observer_ref,
        }
    }

    /// The base `DataTypeController`.
    pub fn base(&self) -> &DataTypeController<P> {
        &self.base
    }

    /// `type()`.
    pub fn data_type(&self) -> DataType {
        self.base.data_type()
    }

    /// `LoadModels(configure_context, model_load_callback)`: remembers the sync
    /// mode, then calls the base controller.
    pub fn load_models(
        &self,
        configure_context: &ConfigureContext,
        model_load_callback: ModelLoadCallback,
    ) {
        self.sync_mode.set(configure_context.sync_mode);
        self.base
            .load_models(configure_context, model_load_callback);
    }

    /// `GetPreconditionState(context)`.
    pub fn get_precondition_state(&self, context: &PreconditionContext) -> PreconditionState {
        // Can happen if this gets called after `OnSyncShutdown()`: then "stop and
        // keep data" is a safe default.
        if !self.observer.is_observing() {
            return PreconditionState::MustStopAndKeepData;
        }
        // Exclude explicit passphrase users.
        if self.sync_service.is_using_explicit_passphrase()
            && !is_contact_info_data_type_for_custom_passphrase_users_enabled(
                &self.features,
                IS_CHROMEOS,
            )
        {
            return PreconditionState::MustStopAndClearData;
        }
        // Exclude Dasher accounts.
        get_precondition_state_from_account_managed_status(
            &self.features,
            context.account_managed_status,
        )
    }

    /// `Stop(fate, callback)`. In transport-only mode the storage is scoped to
    /// the Gaia account, so it is cleared whenever sync stops (other than at
    /// browser shutdown). This is specific to autofill.
    pub fn stop(&self, fate: SyncStopMetadataFate, callback: StopCallback) {
        let fate = if self.sync_mode.get() == SyncMode::TransportOnly {
            SyncStopMetadataFate::ClearMetadata
        } else {
            fate
        };
        self.base.stop(fate, callback);
    }
}

impl<P: ?Sized + 'static> Drop for ContactInfoDataTypeController<P> {
    /// The destructor of `ScopedObservation`: removes the observer if it is
    /// still observing.
    fn drop(&mut self) {
        if self.observer.is_observing() {
            self.sync_service.remove_observer(&self.observer_ref);
        }
    }
}
