// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/autofill/core/browser/payments/autofill_wallet_data_type_controller.h`
//! and `.cc`.
//!
//! The C++ class derives from `DataTypeController`. Here the base controller is
//! a field, and the overrides are methods of this type that shadow the base
//! methods. Callers that need the base controller use [`AutofillWalletDataTypeController::base`].

use std::rc::Rc;

use components_autofill_s5::autofill_prefs::AUTOFILL_CREDIT_CARD_ENABLED;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_sync_base_2::DataType;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s9::data_type_controller::{
    DataTypeController, DelegateRef, PreconditionContext, PreconditionState, StopCallback,
};

use crate::sync_service_handle::{ObserverRef, PreconditionObserver, SyncServiceHandle};

/// `AutofillWalletDataTypeController`: controls syncing of
/// `AUTOFILL_WALLET_DATA`, `AUTOFILL_WALLET_METADATA`, `AUTOFILL_WALLET_USAGE`
/// and `AUTOFILL_WALLET_CREDENTIAL`.
pub struct AutofillWalletDataTypeController<P: ?Sized + 'static> {
    /// The base `DataTypeController`.
    base: DataTypeController<P>,
    /// `pref_service_`.
    pref_service: Rc<PrefService>,
    /// `sync_service_`.
    sync_service: Rc<dyn SyncServiceHandle>,
    /// `pref_registrar_`.
    pref_registrar: PrefChangeRegistrar,
    /// The `SyncServiceObserver` of this controller, which is registered with
    /// `sync_service_`.
    observer_ref: ObserverRef,
}

impl<P: ?Sized + 'static> AutofillWalletDataTypeController<P> {
    /// `AutofillWalletDataTypeController(type, delegate_for_full_sync_mode,
    /// delegate_for_transport_mode, pref_service, sync_service)`.
    ///
    /// # Panics
    ///
    /// Panics if `data_type` is not one of the four wallet types, as the C++
    /// `CHECK` does, or if the base controller rejects the delegates.
    pub fn new(
        data_type: DataType,
        delegate_for_full_sync_mode: DelegateRef<P>,
        delegate_for_transport_mode: Option<DelegateRef<P>>,
        pref_service: Rc<PrefService>,
        sync_service: Rc<dyn SyncServiceHandle>,
    ) -> Self {
        let base = DataTypeController::new(
            data_type,
            delegate_for_full_sync_mode,
            delegate_for_transport_mode,
            None,
        );
        assert!(
            matches!(
                data_type,
                DataType::AutofillWalletCredential
                    | DataType::AutofillWalletData
                    | DataType::AutofillWalletMetadata
                    | DataType::AutofillWalletUsage
            ),
            "AutofillWalletDataTypeController does not control this data type"
        );
        let pref_registrar = PrefChangeRegistrar::default();
        pref_registrar.init(&pref_service);
        // `SubscribeToPrefChanges()`: a change of the pref asks the sync service
        // to re-evaluate the preconditions of this type.
        let pref_sync_service = sync_service.clone();
        pref_registrar.add(
            AUTOFILL_CREDIT_CARD_ENABLED,
            Rc::new(move |_pref_name: &str| {
                pref_sync_service.data_type_precondition_changed(data_type);
            }),
        );
        // The wallet controller's `OnSyncShutdown` does nothing, so the
        // observation is not forgotten at shutdown.
        let observer_ref: ObserverRef =
            PreconditionObserver::new(data_type, sync_service.clone(), false);
        sync_service.add_observer(observer_ref.clone());
        Self {
            base,
            pref_service,
            sync_service,
            pref_registrar,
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

    /// `Stop(fate, callback)`. Wallet data is cleared when sync stops, whatever
    /// the fate is: the base controller gets `CLEAR_METADATA`.
    pub fn stop(&self, _fate: SyncStopMetadataFate, callback: StopCallback) {
        self.base
            .stop(SyncStopMetadataFate::ClearMetadata, callback);
    }

    /// `GetPreconditionState(context)`: the type runs while the credit card
    /// autofill pref is on.
    pub fn get_precondition_state(&self, _context: &PreconditionContext) -> PreconditionState {
        if self.pref_service.get_boolean(AUTOFILL_CREDIT_CARD_ENABLED) {
            PreconditionState::PreconditionsMet
        } else {
            PreconditionState::MustStopAndClearData
        }
    }
}

impl<P: ?Sized + 'static> Drop for AutofillWalletDataTypeController<P> {
    /// `~AutofillWalletDataTypeController()`: `sync_service_->RemoveObserver(this)`.
    /// Then the registrar is reset, which is what its destructor does in C++
    /// when the member is destroyed.
    fn drop(&mut self) {
        self.sync_service.remove_observer(&self.observer_ref);
        self.pref_registrar.reset();
    }
}
