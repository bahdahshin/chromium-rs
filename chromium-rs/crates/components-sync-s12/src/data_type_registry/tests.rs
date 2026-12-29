// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/data_type_registry_unittest.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState;
use components_sync_base_2::data_type::DataTypeSet;
use components_sync_base_2::DataType;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s1::engine::data_type_connector::DataTypeConnector;
use components_sync_s1::engine::sync_encryption_handler::{
    SyncEncryptionHandler, SyncEncryptionHandlerObserverRef,
};
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::engine::keystore_keys_handler::KeystoreKeysHandler;
use components_sync_s3::engine::nudge_handler::NudgeHandler;
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;
use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;

use super::{DataTypeRegistry, EncryptionHandler};
use crate::data_type_worker::WorkerDataTypeProcessor;
use crate::test_support::{
    fake_processor, make_initial_data_type_state, test_histograms, MockNudgeHandler,
    NoKeysCryptographer, UnusedPrimitives,
};

/// A registry for a test, with the nudge handler that counts the nudges.
fn make_registry() -> (Rc<RefCell<DataTypeRegistry>>, Rc<RefCell<MockNudgeHandler>>) {
    let nudge_handler = Rc::new(RefCell::new(MockNudgeHandler::default()));
    let (histograms, clock) = test_histograms();
    let registry = DataTypeRegistry::new(
        Rc::clone(&nudge_handler) as Rc<RefCell<dyn NudgeHandler>>,
        Arc::new(CancelationSignal::new()),
        Rc::new(NoKeysCryptographer),
        Rc::new(UnusedPrimitives),
        DataTypeSet::default(),
        PassphraseType::ImplicitPassphrase,
        histograms,
        clock,
    );
    (registry, nudge_handler)
}

/// `MakeDataTypeActivationResponse`.
fn make_activation_response(
    state: chromium_proto::components::sync::protocol::data_type_state::DataTypeState,
) -> Box<DataTypeActivationResponse<WorkerDataTypeProcessor>> {
    Box::new(DataTypeActivationResponse {
        data_type_state: state,
        type_processor: Some(fake_processor()),
        skip_engine_connection: false,
    })
}

/// A set with the given types.
fn set_of(types: &[DataType]) -> DataTypeSet {
    let mut set = DataTypeSet::default();
    for data_type in types {
        set.put(*data_type);
    }
    set
}

#[test]
fn connect_data_types() {
    let (registry, _nudges) = make_registry();
    assert!(registry.borrow().get_connected_types() == DataTypeSet::default());

    registry.borrow_mut().connect_data_type(
        DataType::Themes,
        make_activation_response(make_initial_data_type_state(DataType::Themes)),
    );
    assert_eq!(
        registry.borrow().get_connected_types(),
        set_of(&[DataType::Themes])
    );

    registry.borrow_mut().connect_data_type(
        DataType::Sessions,
        make_activation_response(make_initial_data_type_state(DataType::Sessions)),
    );
    assert_eq!(
        registry.borrow().get_connected_types(),
        set_of(&[DataType::Themes, DataType::Sessions])
    );

    registry.borrow_mut().disconnect_data_type(DataType::Themes);
    assert_eq!(
        registry.borrow().get_connected_types(),
        set_of(&[DataType::Sessions])
    );
    // Dropping the registry disconnects the Sessions worker.
}

#[test]
fn get_initial_sync_ended_types() {
    let (registry, _nudges) = make_registry();

    // Themes has finished its initial sync.
    let mut themes_state = make_initial_data_type_state(DataType::Themes);
    themes_state.initial_sync_state = Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE);
    registry
        .borrow_mut()
        .connect_data_type(DataType::Themes, make_activation_response(themes_state));

    // Sessions has not finished its initial sync.
    registry.borrow_mut().connect_data_type(
        DataType::Sessions,
        make_activation_response(make_initial_data_type_state(DataType::Sessions)),
    );

    assert_eq!(
        registry.borrow().get_initial_sync_ended_types(),
        set_of(&[DataType::Themes])
    );
}

/// A sync encryption handler that only keeps its observers. The registry does
/// not call the other methods, which panic if they are called.
#[derive(Default)]
struct ObserverOnlyHandler {
    observers: Vec<
        SyncEncryptionHandlerObserverRef<Box<dyn RequiredPassphraseVerifier>, dyn Cryptographer>,
    >,
}

impl SyncEncryptionHandler for ObserverOnlyHandler {
    type Verifier = Box<dyn RequiredPassphraseVerifier>;
    type Cryptographer = dyn Cryptographer;
    type KeystoreKeysHandler = dyn KeystoreKeysHandler;

    fn add_observer(
        &mut self,
        observer: SyncEncryptionHandlerObserverRef<Self::Verifier, Self::Cryptographer>,
    ) {
        self.observers.push(observer);
    }

    fn remove_observer(
        &mut self,
        observer: &SyncEncryptionHandlerObserverRef<Self::Verifier, Self::Cryptographer>,
    ) {
        self.observers.retain(|kept| !Weak::ptr_eq(kept, observer));
    }

    fn notify_initial_state_to_observers(&mut self) {
        unreachable!("the registry tests do not notify the observers")
    }

    fn get_encrypted_types(&mut self) -> DataTypeSet {
        unreachable!("the registry reads the encrypted types from the notifications")
    }

    fn get_cryptographer(&mut self) -> &Self::Cryptographer {
        unreachable!("the registry gets its cryptographer from its owner")
    }

    fn get_passphrase_type(&mut self) -> PassphraseType {
        unreachable!("the registry reads the passphrase type from the notifications")
    }

    fn set_encryption_passphrase(&mut self, _passphrase: &str) {
        unreachable!("the registry tests do not set passphrases")
    }

    fn set_trusted_vault_encryption_passphrase(
        &mut self,
        _key: &[u8],
        _version: i32,
        _done_cb: Box<dyn FnOnce(bool)>,
    ) {
        unreachable!("the registry tests do not set passphrases")
    }

    fn set_decryption_passphrase(&mut self, _passphrase: &str) {
        unreachable!("the registry tests do not set passphrases")
    }

    fn set_decryption_bootstrap_token(
        &mut self,
        _bootstrap_token: &CustomPassphraseBootstrapToken,
    ) {
        unreachable!("the registry tests do not set passphrases")
    }

    fn add_trusted_vault_decryption_keys(&mut self, _keys: &[Vec<u8>]) {
        unreachable!("the registry tests do not add keys")
    }

    fn get_keystore_migration_time(&mut self) -> Time {
        unreachable!("the registry tests do not read the migration time")
    }

    fn get_keystore_keys_handler(&mut self) -> &mut Self::KeystoreKeysHandler {
        unreachable!("the registry gets its keystore keys handler from its owner")
    }

    fn get_trusted_vault_debug_info(
        &mut self,
    ) -> &chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo
    {
        unreachable!("the registry tests do not read the debug info")
    }
}

#[test]
fn dropping_registry_removes_it_from_encryption_handler() {
    let (registry, _nudges) = make_registry();
    let handler = Rc::new(RefCell::new(ObserverOnlyHandler::default()));
    let shared: Rc<RefCell<EncryptionHandler>> = Rc::clone(&handler) as _;
    registry
        .borrow_mut()
        .observe_encryption_handler(Rc::clone(&shared));
    assert_eq!(handler.borrow().observers.len(), 1);

    drop(registry);
    assert!(handler.borrow().observers.is_empty());
}

#[test]
fn stopping_observation_removes_registry_from_encryption_handler() {
    let (registry, _nudges) = make_registry();
    let handler = Rc::new(RefCell::new(ObserverOnlyHandler::default()));
    let shared: Rc<RefCell<EncryptionHandler>> = Rc::clone(&handler) as _;
    registry
        .borrow_mut()
        .observe_encryption_handler(Rc::clone(&shared));
    registry.borrow_mut().stop_observing_encryption_handler();
    assert!(handler.borrow().observers.is_empty());
    // The registry is still usable after it stopped observing.
    assert!(registry.borrow().get_connected_types() == DataTypeSet::default());
}
