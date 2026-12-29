// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/data_type_registry.h` and `.cc`.
//!
//! The registry is shared as `Rc<RefCell<DataTypeRegistry>>`, and the
//! encryption observer is a separate object that holds a `Weak` to it. The
//! C++ registry is the observer itself. Its methods borrow the registry only
//! for reading, so an observer call during a registry call is a caller bug.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};
use components_sync_base_2::data_type::{protocol_types, DataTypeSet};
use components_sync_base_2::DataType;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s1::engine::data_type_connector::DataTypeConnector;
use components_sync_s1::engine::sync_encryption_handler::{
    SyncEncryptionHandler, SyncEncryptionHandlerObserver, SyncEncryptionHandlerObserverRef,
};
use components_sync_s2::engine::update_handler::UpdateHandler;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::engine::keystore_keys_handler::KeystoreKeysHandler;
use components_sync_s3::engine::nudge_handler::NudgeHandler;
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;
use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

use crate::data_type_worker::{DataTypeWorker, WorkerDataTypeProcessor, WorkerRef};

/// `UpdateHandlerMap`: the update handler of each connected type. The workers
/// are shared, and each one is both an update handler and a commit contributor.
pub type UpdateHandlerMap = BTreeMap<DataType, WorkerRef>;

/// `CommitContributorMap`: the commit contributor of each connected type.
pub type CommitContributorMap = BTreeMap<DataType, WorkerRef>;

/// The sync encryption handler that a [`DataTypeRegistry`] observes, with the
/// associated types of its observers.
pub type EncryptionHandler = dyn SyncEncryptionHandler<
    Verifier = Box<dyn RequiredPassphraseVerifier>,
    Cryptographer = dyn Cryptographer,
    KeystoreKeysHandler = dyn KeystoreKeysHandler,
>;

/// The registration of a [`DataTypeRegistry`] as an observer of the sync
/// encryption handler. It keeps the observer alive, and remembers the weak
/// reference that was added, so that it can be removed again by identity.
struct EncryptionObservation {
    /// The handler that the observer was added to.
    handler: Rc<RefCell<EncryptionHandler>>,
    /// The observer, held here so that the weak reference stays valid.
    _observer: Rc<
        dyn SyncEncryptionHandlerObserver<
            Verifier = Box<dyn RequiredPassphraseVerifier>,
            Cryptographer = dyn Cryptographer,
        >,
    >,
    /// The reference that was given to `add_observer`.
    observer_ref:
        SyncEncryptionHandlerObserverRef<Box<dyn RequiredPassphraseVerifier>, dyn Cryptographer>,
}

/// `DataTypeRegistry`: the workers of the connected data types, and the maps
/// from each type to its update handler and commit contributor.
pub struct DataTypeRegistry {
    /// The shared handle of this registry, for [`DataTypeRegistry::as_weak_ptr`].
    weak_self: Weak<RefCell<DataTypeRegistry>>,
    /// `connected_data_type_workers_`.
    connected_data_type_workers: Vec<WorkerRef>,
    /// `update_handler_map_`.
    update_handler_map: UpdateHandlerMap,
    /// `commit_contributor_map_`.
    commit_contributor_map: CommitContributorMap,
    /// `nudge_handler_`. Not owned by the registry in C++, shared here.
    nudge_handler: Rc<RefCell<dyn NudgeHandler>>,
    /// `cancelation_signal_`, passed to each worker.
    cancelation_signal: Arc<CancelationSignal>,
    /// The cryptographer of the sync encryption handler. The C++ reads it from
    /// the handler, which owns it. Here the owner shares it.
    cryptographer: Rc<dyn Cryptographer>,
    /// The SHA-1 primitives for the client tag hashes, passed to each worker.
    primitives: Rc<dyn ObsoletePrimitives>,
    /// The clock of the workers.
    clock: Rc<dyn Clock>,
    /// The histograms of the workers.
    histograms: Histograms,
    /// The encrypted types. The C++ asks the handler, so this mirrors the
    /// notifications of [`DataTypeRegistryObserver`].
    encrypted_types: Cell<DataTypeSet>,
    /// The passphrase type. The C++ asks the handler, so this mirrors the
    /// notifications of [`DataTypeRegistryObserver`].
    passphrase_type: Cell<PassphraseType>,
    /// The keystore keys handler of the sync encryption handler. The C++ asks
    /// the handler, which the registry does not own, so the owner sets it with
    /// [`DataTypeRegistry::set_keystore_keys_handler`].
    keystore_keys_handler: Option<Rc<RefCell<dyn KeystoreKeysHandler>>>,
    /// The sync encryption handler that this registry observes, if the owner
    /// gave one. Removed again when the registry is dropped.
    encryption_observation: Option<EncryptionObservation>,
}

impl DataTypeRegistry {
    /// `DataTypeRegistry(...)`. The registry does not register itself as an
    /// observer of the sync encryption handler: the owner registers a
    /// [`DataTypeRegistryObserver`] for it.
    ///
    /// `encrypted_types` and `passphrase_type` are the handler's values at the
    /// time of the call.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        nudge_handler: Rc<RefCell<dyn NudgeHandler>>,
        cancelation_signal: Arc<CancelationSignal>,
        cryptographer: Rc<dyn Cryptographer>,
        primitives: Rc<dyn ObsoletePrimitives>,
        encrypted_types: DataTypeSet,
        passphrase_type: PassphraseType,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                weak_self: weak.clone(),
                connected_data_type_workers: Vec::new(),
                update_handler_map: BTreeMap::new(),
                commit_contributor_map: BTreeMap::new(),
                nudge_handler,
                cancelation_signal,
                cryptographer,
                primitives,
                clock,
                histograms,
                encrypted_types: Cell::new(encrypted_types),
                passphrase_type: Cell::new(passphrase_type),
                keystore_keys_handler: None,
                encryption_observation: None,
            })
        })
    }

    /// `GetConnectedTypes`: the types that have a worker. For each of them, a
    /// worker propagates changes between the server and the processor.
    pub fn get_connected_types(&self) -> DataTypeSet {
        let mut types = DataTypeSet::default();
        for worker in &self.connected_data_type_workers {
            types.put(worker.borrow().get_data_type());
        }
        types
    }

    /// `GetInitialSyncEndedTypes`: the types whose initial sync is downloaded
    /// and applied.
    pub fn get_initial_sync_ended_types(&self) -> DataTypeSet {
        let mut result = DataTypeSet::default();
        for (data_type, update_handler) in &self.update_handler_map {
            if update_handler.borrow().is_initial_sync_ended() {
                result.put(*data_type);
            }
        }
        result
    }

    /// `GetUpdateHandler`: the update handler of `data_type`, if it is connected.
    pub fn get_update_handler(&self, data_type: DataType) -> Option<WorkerRef> {
        self.update_handler_map.get(&data_type).cloned()
    }

    /// `GetMutableUpdateHandler`. The same as [`Self::get_update_handler`]: the
    /// handler is shared, so there is no separate mutable access.
    pub fn get_mutable_update_handler(&mut self, data_type: DataType) -> Option<WorkerRef> {
        self.get_update_handler(data_type)
    }

    /// `update_handler_map()`.
    pub fn update_handler_map(&self) -> &UpdateHandlerMap {
        &self.update_handler_map
    }

    /// `commit_contributor_map()`.
    pub fn commit_contributor_map(&self) -> &CommitContributorMap {
        &self.commit_contributor_map
    }

    /// `HasUnsyncedItems`: whether any worker has local changes.
    pub fn has_unsynced_items(&self) -> bool {
        self.connected_data_type_workers
            .iter()
            .any(|worker| worker.borrow().has_local_changes())
    }

    /// Gives the registry the keystore keys handler of the sync encryption
    /// handler. Until the owner does this, [`DataTypeRegistry::keystore_keys_handler`]
    /// returns `None`.
    pub fn set_keystore_keys_handler(&mut self, handler: Rc<RefCell<dyn KeystoreKeysHandler>>) {
        self.keystore_keys_handler = Some(handler);
    }

    /// `keystore_keys_handler`: the keystore keys handler that the owner gave.
    /// The C++ returns the handler of the sync encryption handler, which is
    /// `None` here until the owner sets it.
    pub fn keystore_keys_handler(&self) -> Option<Rc<RefCell<dyn KeystoreKeysHandler>>> {
        self.keystore_keys_handler.clone()
    }

    /// Makes this registry an observer of `handler`, the sync encryption handler
    /// of the owner. This is the C++ `AddObserver` that the registry makes in its
    /// constructor. An earlier handler is stopped first.
    ///
    /// # Panics
    ///
    /// Panics if `handler` is borrowed when this is called.
    pub fn observe_encryption_handler(&mut self, handler: Rc<RefCell<EncryptionHandler>>) {
        self.stop_observing_encryption_handler();
        let observer: Rc<
            dyn SyncEncryptionHandlerObserver<
                Verifier = Box<dyn RequiredPassphraseVerifier>,
                Cryptographer = dyn Cryptographer,
            >,
        > = Rc::new(self.observer());
        let observer_ref = Rc::downgrade(&observer);
        handler.borrow_mut().add_observer(observer_ref.clone());
        self.encryption_observation = Some(EncryptionObservation {
            handler,
            _observer: observer,
            observer_ref,
        });
    }

    /// Removes this registry from the observers of the sync encryption handler
    /// that it observes, if any. This is what the C++ destructor does.
    ///
    /// # Panics
    ///
    /// Panics if the handler is borrowed when this is called.
    pub fn stop_observing_encryption_handler(&mut self) {
        if let Some(observation) = self.encryption_observation.take() {
            observation
                .handler
                .borrow_mut()
                .remove_observer(&observation.observer_ref);
        }
    }

    /// `GetConnectedDataTypeWorkersForTest`.
    pub fn get_connected_data_type_workers_for_test(&self) -> &[WorkerRef] {
        &self.connected_data_type_workers
    }

    /// `AsWeakPtr`: a weak handle to this registry, as a connector.
    pub fn as_weak_ptr(&self) -> Weak<RefCell<DataTypeRegistry>> {
        self.weak_self.clone()
    }

    /// The observer that the owner registers with the sync encryption handler.
    pub fn observer(&self) -> DataTypeRegistryObserver {
        DataTypeRegistryObserver {
            registry: self.weak_self.clone(),
        }
    }

    /// `OnEncryptedTypesChanged`. Enables encryption on each connected worker of
    /// an encrypted type. It does not support disabling encryption without
    /// reconnecting the type, which recreates its worker.
    fn on_encrypted_types_changed(&self, encrypted_types: DataTypeSet, encrypt_everything: bool) {
        // The `encrypt_everything` flag is not used by the registry.
        let _ = encrypt_everything;
        self.encrypted_types.set(encrypted_types);
        for worker in &self.connected_data_type_workers {
            let data_type = worker.borrow().get_data_type();
            if encrypted_types.has(data_type) {
                // A no-op if the type is already encrypted.
                worker.borrow_mut().enable_encryption();
            }
        }
    }

    /// `OnCryptographerStateChanged`.
    fn on_cryptographer_state_changed(&self) {
        for worker in &self.connected_data_type_workers {
            worker.borrow_mut().on_cryptographer_change();
        }
    }

    /// `OnPassphraseTypeChanged`.
    fn on_passphrase_type_changed(&self, passphrase_type: PassphraseType) {
        self.passphrase_type.set(passphrase_type);
        for worker in &self.connected_data_type_workers {
            worker.borrow_mut().update_passphrase_type(passphrase_type);
        }
    }
}

impl DataTypeConnector for DataTypeRegistry {
    type ActivationResponse = DataTypeActivationResponse<WorkerDataTypeProcessor>;

    /// `ConnectDataType`: creates the worker of `data_type`, and connects it to
    /// the processor of the activation response.
    ///
    /// # Panics
    ///
    /// Panics if the activation response has no processor, which the C++
    /// DCHECKs.
    fn connect_data_type(
        &mut self,
        data_type: DataType,
        activation_response: Box<Self::ActivationResponse>,
    ) {
        debug_assert!(protocol_types().has(data_type));
        debug_assert!(!self.update_handler_map.contains_key(&data_type));
        debug_assert!(!self.commit_contributor_map.contains_key(&data_type));
        let mut activation_response = activation_response;
        debug_assert!(!activation_response.skip_engine_connection);
        // The C++ DCHECKs the processor. The Rust panics in every build, since
        // a worker without its processor is never connected.
        let Some(type_processor) = activation_response.type_processor.take() else {
            panic!("ConnectDataType needs an activation response with a processor");
        };

        let worker = DataTypeWorker::new(
            data_type,
            &activation_response.data_type_state,
            Rc::clone(&self.cryptographer),
            Rc::clone(&self.primitives),
            self.encrypted_types.get().has(data_type),
            self.passphrase_type.get(),
            Rc::clone(&self.nudge_handler),
            Arc::clone(&self.cancelation_signal),
            self.histograms.clone(),
            Rc::clone(&self.clock),
        );

        // Keep the worker, and the maps of its handler and contributor.
        self.connected_data_type_workers.push(Rc::clone(&worker));
        self.update_handler_map
            .insert(data_type, Rc::clone(&worker));
        self.commit_contributor_map
            .insert(data_type, Rc::clone(&worker));
        worker.borrow_mut().connect_sync(type_processor);
    }

    /// `DisconnectDataType`: removes the worker of `data_type`, if there is one.
    fn disconnect_data_type(&mut self, data_type: DataType) {
        if !self.update_handler_map.contains_key(&data_type) {
            // The type is not connected: nothing to do.
            return;
        }
        debug_assert!(protocol_types().has(data_type));
        debug_assert!(self.commit_contributor_map.contains_key(&data_type));
        self.update_handler_map.remove(&data_type);
        self.commit_contributor_map.remove(&data_type);
        // Dropping the last handle of a worker disconnects its processor.
        self.connected_data_type_workers
            .retain(|worker| worker.borrow().get_data_type() != data_type);
    }
}

impl Drop for DataTypeRegistry {
    /// `~DataTypeRegistry`: removes the registry from the observers of the sync
    /// encryption handler. If the handler is borrowed at this point, the
    /// registration stays, and its weak reference no longer upgrades, so the
    /// observer does nothing.
    fn drop(&mut self) {
        if let Some(observation) = self.encryption_observation.take() {
            if let Ok(mut handler) = observation.handler.try_borrow_mut() {
                handler.remove_observer(&observation.observer_ref);
            }
        }
    }
}

/// The encryption observer of a [`DataTypeRegistry`]. It holds the registry
/// weakly, as the sync encryption handler holds its observers.
pub struct DataTypeRegistryObserver {
    registry: Weak<RefCell<DataTypeRegistry>>,
}

impl SyncEncryptionHandlerObserver for DataTypeRegistryObserver {
    type Verifier = Box<dyn RequiredPassphraseVerifier>;
    type Cryptographer = dyn Cryptographer;

    /// `OnPassphraseRequired`: the registry does not use the verifier.
    fn on_passphrase_required(&self, verifier: Box<Self::Verifier>) {
        drop(verifier);
    }

    /// `OnPassphraseAccepted`. Nothing to do.
    fn on_passphrase_accepted(&self, _bootstrap_token: &CustomPassphraseBootstrapToken) {}

    /// `OnTrustedVaultKeyRequired`. Nothing to do.
    fn on_trusted_vault_key_required(&self) {}

    /// `OnTrustedVaultKeyAccepted`. Nothing to do.
    fn on_trusted_vault_key_accepted(&self) {}

    /// `OnKeystoreKeysRequired`. Nothing to do.
    fn on_keystore_keys_required(&self) {}

    /// `OnKeystoreKeysAccepted`. Nothing to do.
    fn on_keystore_keys_accepted(&self) {}

    fn on_encrypted_types_changed(&self, encrypted_types: DataTypeSet, encrypt_everything: bool) {
        if let Some(registry) = self.registry.upgrade() {
            registry
                .borrow()
                .on_encrypted_types_changed(encrypted_types, encrypt_everything);
        }
    }

    fn on_cryptographer_state_changed(
        &self,
        _cryptographer: &dyn Cryptographer,
        _has_pending_keys: bool,
    ) {
        if let Some(registry) = self.registry.upgrade() {
            registry.borrow().on_cryptographer_state_changed();
        }
    }

    fn on_passphrase_type_changed(&self, passphrase_type: PassphraseType, _passphrase_time: Time) {
        if let Some(registry) = self.registry.upgrade() {
            registry
                .borrow()
                .on_passphrase_type_changed(passphrase_type);
        }
    }
}

#[cfg(test)]
mod tests;
