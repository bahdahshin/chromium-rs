// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fixture of `components/sync/nigori/nigori_sync_bridge_impl_unittest.cc`:
//! `NigoriSyncBridgeImplTest`, with a processor, a storage and an observer
//! that record what the bridge does instead of gmock expectations.
//!
//! The processor and the storage state live in `Rc`s, because the C++ fixture
//! keeps them across a restart, when the bridge is built again on the same
//! processor mock and the same local data.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time};
use chromium_base::value::List;
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_InitialSyncState,
};
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof;
use chromium_proto::components::sync::protocol::nigori_local_data::NigoriLocalData;
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics;
use components_password_manager_s3::required_passphrase_verifier_impl::RequiredPassphraseVerifierImpl;
use components_sync_base_2::DataTypeSet;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::engine::sync_encryption_handler::SyncEncryptionHandlerObserver;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use components_sync_s2::model::model_error::ModelError;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::nigori::nigori_local_change_processor::{
    NigoriLocalChangeProcessor, NigoriMetadataBatch,
};
use components_sync_s3::nigori::nigori_sync_bridge::NigoriSyncBridge;
use components_sync_s4::nigori::nigori_storage::NigoriStorage;
use components_sync_s5::entity_data::EntityData;

use super::test_lib::{CountingRandom, Env, TestLib};

use crate::nigori_sync_bridge_impl::NigoriSyncBridgeImpl as Bridge;
use components_sync_s3::model::crypto::nigori::Nigori as S3Nigori;

/// The library of the fixture, which the bridge and the cryptographer share.
pub(super) type Lib = TestLib;
/// `RequiredPassphraseVerifier`, as the bridge gives it to the observers.
pub(super) type Verifier = RequiredPassphraseVerifierImpl<Lib>;
/// The bridge of the fixture.
pub(super) type TestBridge = Bridge<Lib, FakeProcessor, FakeStorage>;

/// `MockNigoriLocalChangeProcessor` and `ForwardingNigoriLocalChangeProcessor`.
/// The state is shared, because the bridge owns the processor.
#[derive(Default)]
pub(super) struct ProcessorState {
    /// `IsTrackingMetadata`, which is true by default.
    pub(super) tracking: Cell<bool>,
    /// `GetMetadata`, which by default is [`fake_metadata_batch`].
    pub(super) metadata: RefCell<Option<NigoriMetadataBatch>>,
    /// `IsEntityUnsynced`, which is false by default.
    pub(super) unsynced: Cell<bool>,
    /// The batches of `ModelReadyToSync`.
    pub(super) model_ready: RefCell<Vec<NigoriMetadataBatch>>,
    /// The entities of `Put`.
    pub(super) puts: RefCell<Vec<EntityData>>,
    /// The errors of `ReportError`.
    pub(super) reported: RefCell<Vec<ModelError>>,
}

/// The processor of the fixture. See [`ProcessorState`].
pub(super) struct FakeProcessor {
    pub(super) state: Rc<ProcessorState>,
}

/// `CreateFakeNigoriMetadataBatch`.
pub(super) fn fake_metadata_batch(
    progress_marker_token: &str,
    entity_metadata_sequence_number: i64,
) -> NigoriMetadataBatch {
    let data_type_state = DataTypeState {
        progress_marker: Some(
            chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeProgressMarker {
                token: Some(progress_marker_token.as_bytes().to_vec()),
                ..Default::default()
            },
        ),
        initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
        ..Default::default()
    };
    let entity_metadata = EntityMetadata {
        sequence_number: Some(entity_metadata_sequence_number),
        ..Default::default()
    };
    NigoriMetadataBatch {
        data_type_state,
        entity_metadata: Some(entity_metadata),
    }
}

impl NigoriLocalChangeProcessor for FakeProcessor {
    type EntityData = EntityData;
    type ActivationResponse = ();

    fn model_ready_to_sync(
        &mut self,
        _bridge: &mut dyn NigoriSyncBridge<EntityData = EntityData>,
        nigori_metadata: NigoriMetadataBatch,
    ) {
        self.state.model_ready.borrow_mut().push(nigori_metadata);
    }

    fn put(&mut self, entity_data: Box<EntityData>) {
        self.state.puts.borrow_mut().push(*entity_data);
    }

    fn is_entity_unsynced(&mut self) -> bool {
        self.state.unsynced.get()
    }

    fn get_metadata(&mut self) -> NigoriMetadataBatch {
        self.state
            .metadata
            .borrow()
            .clone()
            .unwrap_or_else(|| fake_metadata_batch("fake_token", 100))
    }

    fn report_error(&mut self, error: &ModelError) {
        self.state.reported.borrow_mut().push(error.clone());
    }

    /// The bridge never uses the controller delegate in these tests, so the
    /// weak pointer is empty.
    fn get_controller_delegate(
        &mut self,
    ) -> Weak<RefCell<dyn DataTypeControllerDelegate<ActivationResponse = ()>>> {
        let empty: Weak<RefCell<NoDelegate>> = Weak::new();
        empty
    }

    fn is_tracking_metadata(&mut self) -> bool {
        self.state.tracking.get()
    }
}

/// A controller delegate that does nothing. The processor of the fixture
/// never hands it out with a live pointer.
pub(super) struct NoDelegate;

impl DataTypeControllerDelegate for NoDelegate {
    type ActivationResponse = ();

    fn on_sync_starting(
        &mut self,
        _request: &DataTypeActivationRequest,
        _callback: Box<dyn FnOnce(Box<()>)>,
    ) {
    }

    fn on_sync_stopping(&mut self, _metadata_fate: SyncStopMetadataFate) {}

    fn get_unsynced_data_count(&mut self, _callback: Box<dyn FnOnce(usize)>) {}

    fn get_all_nodes_for_debugging(&mut self, _callback: Box<dyn FnOnce(List)>) {}

    fn get_type_entities_count_for_debugging(
        &self,
        _callback: Box<dyn FnOnce(&TypeEntitiesCount)>,
    ) {
    }

    fn record_memory_usage_and_counts_histograms(&mut self) {}

    fn clear_metadata_if_stopped(&mut self) {}

    fn report_bridge_error_for_test(&mut self) {}
}

/// The storage state, which stands for the disk. `StoreData` writes it, and
/// `RestoreData` reads it when a bridge is built. An empty local data gives no
/// data, as in the C++ fixture.
#[derive(Default)]
pub(super) struct StorageState {
    pub(super) data: RefCell<NigoriLocalData>,
    pub(super) stores: Cell<usize>,
    pub(super) clears: Cell<usize>,
}

/// The storage of the fixture. See [`StorageState`].
pub(super) struct FakeStorage {
    pub(super) state: Rc<StorageState>,
}

impl NigoriStorage for FakeStorage {
    fn store_data(&mut self, data: &NigoriLocalData) {
        self.state.stores.set(self.state.stores.get() + 1);
        *self.state.data.borrow_mut() = data.clone();
    }

    fn restore_data(&mut self) -> Option<NigoriLocalData> {
        let data = self.state.data.borrow();
        if *data == NigoriLocalData::default() {
            None
        } else {
            Some(data.clone())
        }
    }

    /// `ClearData` is a mock that does nothing else, so the data stays.
    fn clear_data(&mut self) {
        self.state.clears.set(self.state.clears.get() + 1);
    }
}

/// One call of the observer mock.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Event {
    PassphraseRequired,
    PassphraseAccepted(CustomPassphraseBootstrapToken),
    TrustedVaultKeyRequired,
    TrustedVaultKeyAccepted,
    KeystoreKeysRequired,
    KeystoreKeysAccepted,
    EncryptedTypesChanged(DataTypeSet, bool),
    /// The cryptographer is never null here, so only its pending keys are kept.
    CryptographerStateChanged(bool),
    PassphraseTypeChanged(PassphraseType, Time),
    /// A `done_cb` that the test gave to the bridge, with its result. It is
    /// recorded in the same log as the observer calls, so that the order can be
    /// checked.
    Done(bool),
}

/// `MockObserver`. The verifiers that `OnPassphraseRequired` gets are kept,
/// so that a test can call them.
#[derive(Default)]
pub(super) struct FakeObserver {
    pub(super) events: RefCell<Vec<Event>>,
    pub(super) verifiers: RefCell<Vec<Verifier>>,
}

impl FakeObserver {
    /// The events, without the cryptographer state changes, which the tests
    /// that do not care about them ignore.
    pub(super) fn events_without_crypto_state(&self) -> Vec<Event> {
        self.events
            .borrow()
            .iter()
            .filter(|event| !matches!(event, Event::CryptographerStateChanged(_)))
            .cloned()
            .collect()
    }

    /// The number of events that are equal to `event`.
    pub(super) fn count(&self, event: &Event) -> usize {
        self.events.borrow().iter().filter(|e| *e == event).count()
    }

    /// The number of events that match `predicate`.
    pub(super) fn count_where(&self, predicate: impl Fn(&Event) -> bool) -> usize {
        self.events.borrow().iter().filter(|e| predicate(e)).count()
    }

    /// A callback that records its argument as [`Event::Done`].
    pub(super) fn done_callback(self: &Rc<Self>) -> Box<dyn FnOnce(bool)> {
        let observer = Rc::clone(self);
        Box::new(move |ok| observer.push(Event::Done(ok)))
    }

    fn push(&self, event: Event) {
        self.events.borrow_mut().push(event);
    }
}

impl SyncEncryptionHandlerObserver for FakeObserver {
    type Verifier = Verifier;
    type Cryptographer = dyn Cryptographer;

    fn on_passphrase_required(&self, verifier: Box<Verifier>) {
        self.push(Event::PassphraseRequired);
        self.verifiers.borrow_mut().push(*verifier);
    }

    fn on_passphrase_accepted(&self, bootstrap_token: &CustomPassphraseBootstrapToken) {
        self.push(Event::PassphraseAccepted(bootstrap_token.clone()));
    }

    fn on_trusted_vault_key_required(&self) {
        self.push(Event::TrustedVaultKeyRequired);
    }

    fn on_trusted_vault_key_accepted(&self) {
        self.push(Event::TrustedVaultKeyAccepted);
    }

    fn on_keystore_keys_required(&self) {
        self.push(Event::KeystoreKeysRequired);
    }

    fn on_keystore_keys_accepted(&self) {
        self.push(Event::KeystoreKeysAccepted);
    }

    fn on_encrypted_types_changed(&self, encrypted_types: DataTypeSet, encrypt_everything: bool) {
        self.push(Event::EncryptedTypesChanged(
            encrypted_types,
            encrypt_everything,
        ));
    }

    fn on_cryptographer_state_changed(
        &self,
        _cryptographer: &dyn Cryptographer,
        has_pending_keys: bool,
    ) {
        self.push(Event::CryptographerStateChanged(has_pending_keys));
    }

    fn on_passphrase_type_changed(&self, passphrase_type: PassphraseType, passphrase_time: Time) {
        self.push(Event::PassphraseTypeChanged(
            passphrase_type,
            passphrase_time,
        ));
    }
}

/// `NigoriSyncBridgeImplTest`: a bridge over the fakes, and the state that the
/// fakes keep across a restart.
pub(super) struct Fixture {
    pub(super) lib: Rc<Lib>,
    pub(super) clock: TestClock,
    pub(super) histograms: Histograms,
    pub(super) features: FeatureList,
    pub(super) processor: Rc<ProcessorState>,
    pub(super) storage: Rc<StorageState>,
    pub(super) observer: Rc<FakeObserver>,
    bridge: Option<TestBridge>,
    /// `raw_keystore_key`, the key of `kRawKeystoreKey`.
    pub(super) raw_keystore_key: Vec<u8>,
    /// `kTrustedVaultKey`.
    pub(super) trusted_vault_key: Vec<u8>,
}

impl Fixture {
    /// The constructor of `NigoriSyncBridgeImplTest`: the scrypt cost is low
    /// for the tests, and the bridge is initialized without an initial sync.
    pub(super) fn new() -> Self {
        Self::with_features(FeatureList::default())
    }

    /// As [`Fixture::new`], with `features` instead of the default feature
    /// list.
    pub(super) fn with_features(features: FeatureList) -> Self {
        S3Nigori::set_use_scrypt_cost_parameter_for_testing(true);
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let env = Rc::new(Env {
            primitives: crypto_s1::reference::ReferencePrimitives,
            rng: CountingRandom::default(),
            clock: clock.clone(),
            features: features.clone(),
            histograms: histograms.clone(),
        });
        let mut fixture = Self {
            lib: Rc::new(TestLib { env }),
            clock,
            histograms,
            features,
            processor: Rc::new(ProcessorState {
                tracking: Cell::new(true),
                ..Default::default()
            }),
            storage: Rc::new(StorageState::default()),
            observer: Rc::new(FakeObserver::default()),
            bridge: None,
            raw_keystore_key: vec![0, 1, 2, 3, 4],
            trusted_vault_key: vec![2, 3, 4, 5, 6],
        };
        fixture.initialize_bridge();
        fixture
    }

    /// `InitializeBridge`: builds the bridge on the state that the storage has.
    /// The previous bridge, if any, stops observing.
    /// Sets the features that the next restart of the bridge uses. The current
    /// bridge keeps its features until it is restarted, as in the C++ fixture
    /// that changes the `ScopedFeatureList` before `MimicRestartWithLocalData()`.
    pub(super) fn set_features(&mut self, features: FeatureList) {
        self.features = features;
    }

    pub(super) fn initialize_bridge(&mut self) {
        let observer: Rc<
            dyn SyncEncryptionHandlerObserver<
                Verifier = Verifier,
                Cryptographer = dyn Cryptographer,
            >,
        > = self.observer.clone();
        if let Some(bridge) = self.bridge.as_mut() {
            bridge.remove_observer(&observer);
        }
        let mut bridge = TestBridge::new(
            FakeProcessor {
                state: Rc::clone(&self.processor),
            },
            FakeStorage {
                state: Rc::clone(&self.storage),
            },
            Rc::clone(&self.lib),
            Rc::new(self.clock.clone()) as Rc<dyn Clock>,
            Rc::new(CountingRandom::default()),
            self.features.clone(),
            self.histograms.clone(),
        );
        bridge.add_observer(&observer);
        self.bridge = Some(bridge);
    }

    /// `MimicRestartWithLocalData`: replaces the local data and builds the
    /// bridge again.
    pub(super) fn mimic_restart_with_local_data(&mut self, data: NigoriLocalData) {
        *self.storage.data.borrow_mut() = data;
        self.initialize_bridge();
    }

    /// `bridge()`.
    pub(super) fn bridge(&mut self) -> &mut TestBridge {
        self.bridge
            .as_mut()
            .unwrap_or_else(|| unreachable!("the fixture always has a bridge"))
    }

    /// `cryptographer()`: the cryptographer of the bridge.
    pub(super) fn cryptographer(&mut self) -> &dyn Cryptographer {
        self.bridge().get_cryptographer()
    }

    /// The local data of the storage, as `nigori_local_data()` gives it.
    pub(super) fn nigori_local_data(&self) -> NigoriLocalData {
        self.storage.data.borrow().clone()
    }

    /// `PerformInitialSyncWithNigori`: `SetKeystoreKeys` and then the merge
    /// of the full sync data. Returns false if one of them fails.
    pub(super) fn perform_initial_sync_with_nigori(&mut self, specifics: NigoriSpecifics) -> bool {
        let keystore_key = self.raw_keystore_key.clone();
        if !self.bridge().set_keystore_keys(&[keystore_key]) {
            return false;
        }
        let mut entity_data = EntityData::new();
        entity_data.specifics.specifics_variant = Some(
            chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Nigori(
                specifics,
            ),
        );
        self.bridge()
            .merge_full_sync_data(Some(entity_data))
            .is_none()
    }

    /// `PerformInitialSyncWithSimpleKeystoreNigori`.
    pub(super) fn perform_initial_sync_with_simple_keystore_nigori(&mut self) -> bool {
        let key = super::utils::keystore_key_params_for_testing(&self.raw_keystore_key);
        let specifics = super::utils::build_keystore_nigori_specifics(
            std::slice::from_ref(&key),
            &key,
            &key,
            &super::utils::create_new_cross_user_sharing_keys(&self.lib),
        );
        self.perform_initial_sync_with_nigori(specifics)
    }
}

impl Drop for Fixture {
    /// `~NigoriSyncBridgeImplTest`: the bridge stops observing, and the scrypt
    /// cost goes back to the default.
    fn drop(&mut self) {
        if let Some(bridge) = self.bridge.as_mut() {
            let observer: Rc<
                dyn SyncEncryptionHandlerObserver<
                    Verifier = Verifier,
                    Cryptographer = dyn Cryptographer,
                >,
            > = self.observer.clone();
            bridge.remove_observer(&observer);
        }
        S3Nigori::set_use_scrypt_cost_parameter_for_testing(false);
    }
}

/// Wraps `specifics` in the entity that `MergeFullSyncData` takes.
pub(super) fn nigori_entity(specifics: NigoriSpecifics) -> EntityData {
    let mut entity_data = EntityData::new();
    entity_data.specifics.specifics_variant =
        Some(EntitySpecifics_SpecificsVariantOneof::Nigori(specifics));
    entity_data
}
