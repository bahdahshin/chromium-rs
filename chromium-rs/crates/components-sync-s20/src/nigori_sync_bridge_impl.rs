// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/nigori/nigori_sync_bridge_impl.{h,cc}`.
//!
//! [`NigoriSyncBridgeImpl`] is the USS implementation of
//! `SyncEncryptionHandler`. It holds the Nigori state, applies the local and
//! remote changes, and sends the local changes through a
//! [`NigoriLocalChangeProcessor`].
//!
//! ## Differences from the C++ code
//!
//! - The C++ class reads the global `base::FeatureList`, `base::Time::Now()`
//!   and the global random source. Here they are passed to the constructor:
//!   `features`, `clock` and `rng`.
//! - The processor is shared through an `Rc<RefCell<P>>`. The processor gets
//!   the bridge as a `&mut dyn NigoriSyncBridge` in
//!   [`NigoriLocalChangeProcessor::model_ready_to_sync`], while the bridge owns
//!   the processor, so the bridge cannot lend the processor to itself. The
//!   processor is not borrowed while the bridge is lent to it.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported. The bridge is used
//!   through `&mut self`, so the calls are in one place at a time.
//! - The local proto cannot hold keystore keys that are not UTF-8, as
//!   described in `nigori_state`. Then the local data is not written, and
//!   `StoreData` is not called for that change.
//! - The histograms go to a [`Histograms`] that is passed in.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::time::{Clock, Time};
use chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState;
use chromium_proto::components::sync::protocol::nigori_local_data::{NigoriLocalData, NigoriModel};
use chromium_proto::components::sync::protocol::nigori_specifics::{
    CrossUserSharingPublicKey as CrossUserSharingPublicKeyProto, EncryptionKeys, NigoriSpecifics,
    NigoriSpecifics_KeyDerivationMethod, NigoriSpecifics_PassphraseType,
};
use chromium_proto::wire::Message;
use components_password_manager_s3::keystore_keys_cryptographer::KeystoreKeysCryptographer;
use components_password_manager_s3::required_passphrase_verifier_impl::RequiredPassphraseVerifierImpl;
use components_password_manager_s3::sync_encryption_handler_observer_list::SyncEncryptionHandlerObserverList;
use components_sync_base_2::DataTypeSet;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::deletion_origin::Location;
use components_sync_s1::base::features::SYNC_DISALLOW_IMPLICIT_PASSPHRASE;
use components_sync_s1::base::passphrase_enums::{
    proto_key_derivation_method_to_enum, proto_passphrase_int32_to_enum,
    proto_passphrase_int32_to_proto_enum, KeyDerivationMethod, PassphraseType,
};
use components_sync_s1::base::time::proto_time_to_time;
use components_sync_s2::model::model_error::{ModelError, ModelErrorType};
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::engine::keystore_keys_handler::KeystoreKeysHandler;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;
use components_sync_s4::nigori::cross_user_sharing_public_key::CrossUserSharingPublicKey;
use components_sync_s4::nigori::nigori_key_bag::{NigoriFactory, NigoriKeyBag};
use components_sync_s4::nigori::nigori_storage::NigoriStorage;
use components_sync_s5::cryptographer_impl::CryptographerImpl;
use components_sync_s5::entity_data::EntityData;
use components_sync_s6::nigori::nigori_state::NigoriState;
use components_sync_s6::nigori::pending_local_nigori_commit::{
    for_cross_user_sharing_public_private_key_initializer, for_implicit_passphrase_migration,
    for_keystore_initialization, for_set_custom_passphrase, for_set_trusted_vault_passphrase,
    PendingLocalNigoriCommit,
};
use crypto_s2::hpke::HpkeLibrary;
use third_party_api::crypto::SecureRandom;

use components_sync_s3::nigori::nigori_local_change_processor::{
    NigoriLocalChangeProcessor, NigoriMetadataBatch,
};
use components_sync_s3::nigori::nigori_sync_bridge::NigoriSyncBridge;

/// `kNigoriNonUniqueName`: the name of the Nigori entity.
const NIGORI_NON_UNIQUE_NAME: &str = "Nigori";

/// `FROM_HERE`: the location of the code that makes an error.
macro_rules! from_here {
    () => {
        Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    };
}

/// The verifier that the bridge gives to observers, and the cryptographer type.
type Verifier<L> = RequiredPassphraseVerifierImpl<L>;
/// The local commits that wait for the server.
type PendingCommit<L> = Box<dyn PendingLocalNigoriCommit<L, Verifier<L>>>;

/// `KeyDerivationMethodStateForMetrics`: the values of the
/// `SyncCustomPassphraseKeyDerivationMethodState` histogram. Do not re-order or
/// delete these values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyDerivationMethodStateForMetrics {
    NotSet = 0,
    PBKDF2HmacSha1_1003 = 2,
    Scrypt8192_8_11 = 3,
}

impl KeyDerivationMethodStateForMetrics {
    fn as_i64(self) -> i64 {
        self as i64
    }
}

/// `GetKeyDerivationMethodStateForMetrics`.
fn get_key_derivation_method_state_for_metrics(
    key_derivation_params: Option<&KeyDerivationParams>,
) -> KeyDerivationMethodStateForMetrics {
    match key_derivation_params {
        None => KeyDerivationMethodStateForMetrics::NotSet,
        Some(params) => match params.method() {
            KeyDerivationMethod::Pbkdf2HmacSha1_1003 => {
                KeyDerivationMethodStateForMetrics::PBKDF2HmacSha1_1003
            }
            KeyDerivationMethod::Scrypt8192_8_11 => {
                KeyDerivationMethodStateForMetrics::Scrypt8192_8_11
            }
        },
    }
}

/// `GetScryptSaltFromSpecifics`. The salt is validated before this is called.
fn get_scrypt_salt_from_specifics(specifics: &NigoriSpecifics) -> Vec<u8> {
    debug_assert_eq!(
        specifics.custom_passphrase_key_derivation_method(),
        NigoriSpecifics_KeyDerivationMethod::SCRYPT_8192_8_11.0
    );
    let decoded = base64_decode(specifics.custom_passphrase_key_derivation_salt());
    debug_assert!(decoded.is_some());
    decoded.unwrap_or_default()
}

/// `GetKeyDerivationParamsFromSpecifics`. The specifics are validated before
/// this is called.
fn get_key_derivation_params_from_specifics(specifics: &NigoriSpecifics) -> KeyDerivationParams {
    let key_derivation_method =
        proto_key_derivation_method_to_enum(specifics.custom_passphrase_key_derivation_method());
    debug_assert!(key_derivation_method.is_some());
    match key_derivation_method {
        Some(KeyDerivationMethod::Scrypt8192_8_11) => {
            KeyDerivationParams::create_for_scrypt(&get_scrypt_salt_from_specifics(specifics))
        }
        Some(KeyDerivationMethod::Pbkdf2HmacSha1_1003) | None => {
            KeyDerivationParams::create_for_pbkdf2()
        }
    }
}

/// `Base64EncodeKeys`: the keys are base64 encoded before the Nigori keys are
/// derived from them, because the PBKDF2 implementations of the other platforms
/// assume UTF-8 keys.
fn base64_encode_keys(keys: &[Vec<u8>]) -> Vec<String> {
    keys.iter().map(|key| base64_encode(key)).collect()
}

/// `SpecificsHasValidKeyDerivationParams`.
fn specifics_has_valid_key_derivation_params(specifics: &NigoriSpecifics) -> bool {
    let key_derivation_method =
        proto_key_derivation_method_to_enum(specifics.custom_passphrase_key_derivation_method());
    match key_derivation_method {
        None => false,
        Some(KeyDerivationMethod::Pbkdf2HmacSha1_1003) => true,
        Some(KeyDerivationMethod::Scrypt8192_8_11) => {
            if !specifics.has_custom_passphrase_key_derivation_salt() {
                return false;
            }
            base64_decode(specifics.custom_passphrase_key_derivation_salt()).is_some()
        }
    }
}

/// `IsValidNigoriSpecifics`. Validates `specifics` assuming it is not the default
/// specifics that a client receives in its first sync.
fn is_valid_nigori_specifics(specifics: &NigoriSpecifics, features: &FeatureList) -> bool {
    if specifics.encryption_keybag().blob().is_empty() {
        return false;
    }
    let passphrase_type =
        proto_passphrase_int32_to_proto_enum(specifics.passphrase_type(), features);
    if passphrase_type == NigoriSpecifics_PassphraseType::UNKNOWN {
        return false;
    }
    if passphrase_type == NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE
        || passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
    {
        return true;
    }
    if passphrase_type == NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE {
        return true;
    }
    if passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE
        && !specifics_has_valid_key_derivation_params(specifics)
    {
        return false;
    }
    // CUSTOM_PASSPHRASE falls through to FROZEN_IMPLICIT_PASSPHRASE.
    if !specifics.encrypt_everything() {
        return false;
    }
    true
}

/// `IsValidPassphraseTransition`.
fn is_valid_passphrase_transition(
    old_passphrase_type: NigoriSpecifics_PassphraseType,
    new_passphrase_type: NigoriSpecifics_PassphraseType,
) -> bool {
    // The new type is assumed to be valid.
    debug_assert_ne!(new_passphrase_type, NigoriSpecifics_PassphraseType::UNKNOWN);

    if old_passphrase_type == new_passphrase_type {
        return true;
    }
    if old_passphrase_type == NigoriSpecifics_PassphraseType::UNKNOWN
        || old_passphrase_type == NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE
    {
        // An UNKNOWN type happens only before the local state is synced, or
        // after a sync with the default specifics, so any valid type is accepted.
        return true;
    }
    if old_passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE {
        return new_passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE
            || new_passphrase_type == NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE;
    }
    if old_passphrase_type == NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE {
        // No client code causes this transition, but it is a valid one.
        return new_passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE;
    }
    if old_passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE {
        return false;
    }
    if old_passphrase_type == NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE {
        return new_passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE;
    }
    false
}

/// `UpdatePassphraseType`. Updates `current_type` if needed. Returns true if its
/// value was changed.
fn update_passphrase_type(
    new_type: NigoriSpecifics_PassphraseType,
    current_type: &mut NigoriSpecifics_PassphraseType,
) -> bool {
    debug_assert!(is_valid_passphrase_transition(*current_type, new_type));
    if *current_type == new_type {
        return false;
    }
    *current_type = new_type;
    true
}

/// `ShouldEnforceKeyContinuity`: whether a newly decrypted remote keybag must
/// contain the previously known primary encryption key. It is true for the
/// transitions that start from a trusted vault or an explicit passphrase.
fn should_enforce_key_continuity(new_passphrase_type: NigoriSpecifics_PassphraseType) -> bool {
    if new_passphrase_type == NigoriSpecifics_PassphraseType::UNKNOWN {
        // C++ `NOTREACHED()`.
        debug_assert!(false, "UNKNOWN passphrase type");
        return false;
    }
    if new_passphrase_type == NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE
        || new_passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
    {
        return false;
    }
    true
}

/// `IsValidEncryptedTypesTransition`. Relaxing the encryption requirements is
/// not supported.
fn is_valid_encrypted_types_transition(
    old_encrypt_everything: bool,
    specifics: &NigoriSpecifics,
) -> bool {
    specifics.encrypt_everything() || !old_encrypt_everything
}

/// `IsUserEnteredPassphraseType`.
fn is_user_entered_passphrase_type(passphrase_type: NigoriSpecifics_PassphraseType) -> bool {
    if passphrase_type == NigoriSpecifics_PassphraseType::UNKNOWN
        || passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
        || passphrase_type == NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE
    {
        return false;
    }
    true
}

/// `IsValidLocalData`: whether the data read from storage can be restored.
fn is_valid_local_data<L: NigoriFactory + HpkeLibrary>(
    local_data: &NigoriLocalData,
    lib: &L,
    features: &FeatureList,
) -> bool {
    let data_type_state = local_data.data_type_state.clone().unwrap_or_default();
    if data_type_state.initial_sync_state() != DataTypeState_InitialSyncState::INITIAL_SYNC_DONE {
        // `local_data` should not be stored before initial sync is done.
        return false;
    }

    let nigori_model = local_data.nigori_model.clone().unwrap_or_default();

    if !CryptographerImpl::<L>::is_local_proto_valid(lib, nigori_model.cryptographer_data()) {
        return false;
    }

    if nigori_model.has_pending_keystore_decryptor_token()
        && (!nigori_model.has_pending_keys()
            || nigori_model.passphrase_type()
                != NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE)
    {
        return false;
    }

    let key_bag_size = nigori_model.cryptographer_data().key_bag().key.len();
    let has_pending_keys = nigori_model.has_pending_keys();
    match nigori_model.passphrase_type() {
        // The only legit way to persist UNKNOWN is to not complete keystore
        // initialization upon initial sync: the keystore keys are available and
        // no encryption keys have been populated yet.
        NigoriSpecifics_PassphraseType::UNKNOWN => {
            !nigori_model.keystore_key.is_empty() && key_bag_size == 0 && !has_pending_keys
        }
        NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE => {
            if features.is_enabled(&SYNC_DISALLOW_IMPLICIT_PASSPHRASE) {
                return false;
            }
            key_bag_size > 0 || has_pending_keys
        }
        NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE => {
            // A custom passphrase Nigori should have a key derivation method.
            if nigori_model
                .custom_passphrase_key_derivation_params()
                .custom_passphrase_key_derivation_method()
                == NigoriSpecifics_KeyDerivationMethod::UNSPECIFIED
            {
                return false;
            }
            // Falls through to the explicit passphrase types below.
            key_bag_size > 0 || has_pending_keys
        }
        NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE
        | NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE
        | NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE => {
            // With a real passphrase type, encryption keys must always be present
            // (either decrypted or pending decryption).
            key_bag_size > 0 || has_pending_keys
        }
        // C++ `NOTREACHED()`: a value this version does not know.
        _ => false,
    }
}

/// `PublicKeyFromProto`.
fn public_key_from_proto(
    public_key: &CrossUserSharingPublicKeyProto,
) -> Option<CrossUserSharingPublicKey> {
    if !public_key.has_version() {
        return None;
    }
    CrossUserSharingPublicKey::create_by_import(public_key.x25519_public_key())
}

/// The bridge. See the module documentation.
pub struct NigoriSyncBridgeImpl<L, P, S>
where
    L: NigoriFactory + HpkeLibrary + 'static,
    P: NigoriLocalChangeProcessor<EntityData = EntityData, ActivationResponse = ()>,
    S: NigoriStorage,
{
    lib: Rc<L>,
    clock: Rc<dyn Clock>,
    rng: Rc<dyn SecureRandom>,
    features: FeatureList,
    histograms: Histograms,
    /// `processor_`. See the module documentation for why it is shared.
    processor: Rc<RefCell<P>>,
    /// `storage_`.
    storage: S,
    /// `state_`.
    state: NigoriState<L>,
    /// `pending_local_commit_queue_`.
    pending_local_commit_queue: VecDeque<PendingCommit<L>>,
    /// `observer_list_`.
    observer_list: SyncEncryptionHandlerObserverList<Verifier<L>, dyn Cryptographer>,
}

impl<L, P, S> NigoriSyncBridgeImpl<L, P, S>
where
    L: NigoriFactory + HpkeLibrary + 'static,
    P: NigoriLocalChangeProcessor<EntityData = EntityData, ActivationResponse = ()>,
    S: NigoriStorage,
{
    /// Creates the bridge and restores the state that the storage has. The
    /// processor gets the bridge in `model_ready_to_sync`.
    pub fn new(
        processor: P,
        storage: S,
        lib: Rc<L>,
        clock: Rc<dyn Clock>,
        rng: Rc<dyn SecureRandom>,
        features: FeatureList,
        histograms: Histograms,
    ) -> Self {
        let processor = Rc::new(RefCell::new(processor));
        let storage = storage;
        let state = NigoriState::new(Rc::clone(&lib));
        let mut bridge = Self {
            lib: Rc::clone(&lib),
            clock,
            rng,
            features,
            histograms,
            processor: Rc::clone(&processor),
            storage,
            state,
            pending_local_commit_queue: VecDeque::new(),
            observer_list: SyncEncryptionHandlerObserverList::new(),
        };

        let deserialized_data = bridge.storage.restore_data();
        let valid_data = deserialized_data
            .filter(|data| is_valid_local_data(data, &*bridge.lib, &bridge.features));
        let Some(deserialized_data) = valid_data else {
            // We either have no Nigori node stored locally or it was corrupted.
            bridge.processor_model_ready(NigoriMetadataBatch::default());
            return bridge;
        };

        // Restore the metadata.
        let metadata_batch = NigoriMetadataBatch {
            data_type_state: deserialized_data
                .data_type_state
                .clone()
                .unwrap_or_default(),
            entity_metadata: deserialized_data.entity_metadata.clone(),
        };
        bridge.processor_model_ready(metadata_batch);

        if !bridge.processor.borrow_mut().is_tracking_metadata() {
            // The processor dropped the metadata (for example after a validation
            // failure), so the data is not restored.
            return bridge;
        }

        // Restore the data.
        let nigori_model = deserialized_data.nigori_model.clone().unwrap_or_default();
        bridge.state = NigoriState::create_from_local_proto(Rc::clone(&lib), &nigori_model);

        if bridge.state.passphrase_type == NigoriSpecifics_PassphraseType::UNKNOWN {
            // Keystore initialization was not completed before the restart, so
            // trigger it again.
            debug_assert!(!bridge.state.keystore_keys_cryptographer.is_empty());
            bridge.queue_pending_local_commit(for_keystore_initialization(
                Rc::clone(&lib),
                Rc::clone(&bridge.clock),
            ));
        }

        if bridge
            .state
            .needs_implicit_passphrase_migration(&bridge.features)
        {
            bridge.queue_pending_local_commit(for_implicit_passphrase_migration(Rc::clone(
                &bridge.clock,
            )));
        }

        if bridge.state.needs_generate_cross_user_sharing_key_pair() {
            bridge.queue_pending_local_commit(
                for_cross_user_sharing_public_private_key_initializer(Rc::clone(&lib)),
            );
        }

        bridge
    }

    /// Calls `ModelReadyToSync` on the processor, with the bridge as the bridge.
    fn processor_model_ready(&mut self, metadata_batch: NigoriMetadataBatch) {
        let processor = Rc::clone(&self.processor);
        processor
            .borrow_mut()
            .model_ready_to_sync(self, metadata_batch);
    }

    /// `AddObserver`. The observer is held weakly.
    pub fn add_observer(
        &mut self,
        observer: &Rc<
            dyn components_sync_s1::engine::sync_encryption_handler::SyncEncryptionHandlerObserver<
                Verifier = Verifier<L>,
                Cryptographer = dyn Cryptographer,
            >,
        >,
    ) {
        self.observer_list.add_observer(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(
        &mut self,
        observer: &Rc<
            dyn components_sync_s1::engine::sync_encryption_handler::SyncEncryptionHandlerObserver<
                Verifier = Verifier<L>,
                Cryptographer = dyn Cryptographer,
            >,
        >,
    ) {
        self.observer_list.remove_observer(observer);
    }

    /// `NotifyInitialStateToObservers`.
    pub fn notify_initial_state_to_observers(&mut self) {
        // The whole bridge state is exposed, because it can differ from the
        // default after a restore, or after the first sync cycle.
        self.observer_list.notify_encrypted_types_changed(
            self.state.get_encrypted_types(),
            self.state.encrypt_everything,
        );
        self.observer_list.notify_cryptographer_state_changed(
            &self.state.cryptographer,
            self.state.pending_keys.is_some(),
        );

        self.maybe_notify_of_pending_keys();

        if self.state.passphrase_type != NigoriSpecifics_PassphraseType::UNKNOWN {
            // An UNKNOWN type is not initialized yet, so it is not exposed.
            let enum_passphrase_type =
                proto_passphrase_int32_to_enum(self.state.passphrase_type.0, &self.features)
                    .unwrap_or(PassphraseType::ImplicitPassphrase);
            self.observer_list.notify_passphrase_type_changed(
                enum_passphrase_type,
                self.get_explicit_passphrase_time(),
            );
            self.histograms
                .record("Sync.PassphraseType", enum_passphrase_type as i64);
        }
        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE {
            self.histograms.record(
                "Sync.Crypto.CustomPassphraseKeyDerivationMethodStateOnStartup",
                get_key_derivation_method_state_for_metrics(
                    self.state.custom_passphrase_key_derivation_params.as_ref(),
                )
                .as_i64(),
            );
        }
        self.histograms.record(
            "Sync.CryptographerReady",
            i64::from(self.state.cryptographer.can_encrypt()),
        );
        self.histograms.record(
            "Sync.CryptographerPendingKeys",
            i64::from(self.state.pending_keys.is_some()),
        );
        if self.state.pending_keys.is_some()
            && self.state.passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
        {
            // Either the keystore decryptor cannot be decrypted with the available
            // keystore keys, or it does not match the keybag's key. Otherwise the
            // keystore key is missing.
            self.histograms.record(
                "Sync.KeystoreDecryptionFailed",
                i64::from(!self.state.keystore_keys_cryptographer.is_empty()),
            );
        }
    }

    /// `GetEncryptedTypes`.
    pub fn get_encrypted_types(&self) -> DataTypeSet {
        self.state.get_encrypted_types()
    }

    /// `GetCryptographer`.
    pub fn get_cryptographer(&self) -> &CryptographerImpl<L> {
        &self.state.cryptographer
    }

    /// `GetPassphraseType`.
    pub fn get_passphrase_type(&self) -> PassphraseType {
        proto_passphrase_int32_to_enum(self.state.passphrase_type.0, &self.features)
            .unwrap_or(PassphraseType::ImplicitPassphrase)
    }

    /// `SetEncryptionPassphrase`.
    pub fn set_encryption_passphrase(&mut self, passphrase: &str) {
        let commit = for_set_custom_passphrase::<L, Verifier<L>>(
            Rc::clone(&self.lib),
            Rc::clone(&self.clock),
            &*self.rng,
            passphrase.as_bytes(),
        );
        self.queue_pending_local_commit(commit);
    }

    /// `SetTrustedVaultEncryptionPassphrase`.
    pub fn set_trusted_vault_encryption_passphrase(
        &mut self,
        key: &[u8],
        version: i32,
        done_cb: Box<dyn FnOnce(bool)>,
    ) {
        let commit = for_set_trusted_vault_passphrase::<L, Verifier<L>>(
            Rc::clone(&self.lib),
            Rc::clone(&self.clock),
            key,
            version,
            done_cb,
        );
        self.queue_pending_local_commit(commit);
    }

    /// `SetDecryptionPassphrase`.
    pub fn set_decryption_passphrase(&mut self, passphrase: &str) {
        if passphrase.is_empty() {
            return;
        }
        let mut tmp_key_bag = NigoriKeyBag::create_empty();
        tmp_key_bag.add_key(
            &*self.lib,
            &self.get_key_derivation_params_for_pending_keys(),
            passphrase.as_bytes(),
        );
        self.set_explicit_passphrase_decryption_key_bag(&tmp_key_bag);
    }

    /// `SetDecryptionBootstrapToken`.
    pub fn set_decryption_bootstrap_token(
        &mut self,
        bootstrap_token: &CustomPassphraseBootstrapToken,
    ) {
        if bootstrap_token.is_empty() {
            return;
        }
        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE {
            // Re-notify the observers if the pending keys are still set, in case
            // they cleared their pending state before this call arrived.
            self.maybe_notify_of_pending_keys();
            return;
        }
        let mut tmp_key_bag = NigoriKeyBag::create_empty();
        tmp_key_bag.add_key_from_proto(&*self.lib, bootstrap_token.to_proto());
        self.set_explicit_passphrase_decryption_key_bag(&tmp_key_bag);
    }

    /// `SetExplicitPassphraseDecryptionKeyBag`.
    fn set_explicit_passphrase_decryption_key_bag(&mut self, key_bag: &NigoriKeyBag<L::Nigori>) {
        if self.state.pending_keys.is_none() {
            return;
        }
        if !is_user_entered_passphrase_type(self.state.passphrase_type) {
            // Re-notify the observers in case they cleared their pending state
            // before this call arrived.
            self.maybe_notify_of_pending_keys();
            return;
        }

        if let Some(error) = self.try_decrypt_pending_keys_with(key_bag) {
            self.processor.borrow_mut().report_error(&error);
            return;
        }

        if self.state.pending_keys.is_some() {
            // The pending keys could have changed between the passphrase request
            // and this call.
            self.maybe_notify_of_pending_keys();
            return;
        }

        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE {
            debug_assert!(self.state.custom_passphrase_key_derivation_params.is_some());
            self.histograms.record(
                "Sync.Crypto.CustomPassphraseKeyDerivationMethodOnSuccessfulDecryption",
                get_key_derivation_method_state_for_metrics(
                    self.state.custom_passphrase_key_derivation_params.as_ref(),
                )
                .as_i64(),
            );
        }

        self.store_data();
        self.observer_list.notify_cryptographer_state_changed(
            &self.state.cryptographer,
            self.state.pending_keys.is_some(),
        );
        let token = CustomPassphraseBootstrapToken::from_proto(
            self.state.cryptographer.export_primary_key(),
        );
        self.observer_list.notify_passphrase_accepted(&token);
    }

    /// `AddTrustedVaultDecryptionKeys`. Invalid or partly invalid input is
    /// ignored, since this API is exposed outside the sync code.
    pub fn add_trusted_vault_decryption_keys(&mut self, keys: &[Vec<u8>]) {
        if self.state.passphrase_type != NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE
            || self.state.pending_keys.is_none()
            || keys.is_empty()
        {
            return;
        }

        let encoded_keys = base64_encode_keys(keys);
        let mut tmp_key_bag = NigoriKeyBag::create_empty();
        for encoded_key in &encoded_keys {
            tmp_key_bag.add_key(
                &*self.lib,
                &self.get_key_derivation_params_for_pending_keys(),
                encoded_key.as_bytes(),
            );
        }

        if let Some(error) = self.try_decrypt_pending_keys_with(&tmp_key_bag) {
            self.processor.borrow_mut().report_error(&error);
            return;
        }

        if self.state.pending_keys.is_some() {
            return;
        }

        self.store_data();
        self.observer_list.notify_cryptographer_state_changed(
            &self.state.cryptographer,
            self.state.pending_keys.is_some(),
        );
        self.observer_list.notify_trusted_vault_key_accepted();
    }

    /// `GetKeystoreMigrationTime`.
    pub fn get_keystore_migration_time(&self) -> Time {
        self.state.keystore_migration_time
    }

    /// `GetKeystoreKeysHandler`. The bridge is its own keystore keys handler.
    pub fn get_keystore_keys_handler(&mut self) -> &mut dyn KeystoreKeysHandler {
        self
    }

    /// `GetTrustedVaultDebugInfo`.
    pub fn get_trusted_vault_debug_info(
        &self,
    ) -> &chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo{
        &self.state.trusted_vault_debug_info
    }

    /// `GetCryptographerImplForTesting`.
    pub fn get_cryptographer_impl_for_testing(&self) -> &CryptographerImpl<L> {
        &self.state.cryptographer
    }

    /// `HasPendingKeysForTesting`.
    pub fn has_pending_keys_for_testing(&self) -> bool {
        self.state.pending_keys.is_some()
    }

    /// `GetCustomPassphraseKeyDerivationParamsForTesting`. PBKDF2 when the state
    /// has no custom passphrase parameters.
    pub fn get_custom_passphrase_key_derivation_params_for_testing(&self) -> KeyDerivationParams {
        self.state
            .custom_passphrase_key_derivation_params
            .clone()
            .unwrap_or_else(KeyDerivationParams::create_for_pbkdf2)
    }

    /// `NeedKeystoreKey`. Asks the server for keystore keys during the first sync,
    /// or when the remote keybag could not be decrypted because a keystore key is
    /// missing. In a key rotation the server sends the updated keystore keys.
    pub fn need_keystore_key(&self) -> bool {
        self.state.keystore_keys_cryptographer.is_empty()
            || (self.state.passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
                && self.state.pending_keys.is_some())
    }

    /// `SetKeystoreKeys`.
    pub fn set_keystore_keys(&mut self, keys: &[Vec<u8>]) -> bool {
        let Some(last_key) = keys.last() else {
            return false;
        };
        if last_key.is_empty() {
            return false;
        }

        let encoded_keys = base64_encode_keys(keys);
        let encoded_bytes: Vec<Vec<u8>> =
            encoded_keys.into_iter().map(String::into_bytes).collect();
        self.state.keystore_keys_cryptographer =
            KeystoreKeysCryptographer::from_keystore_keys(&*self.lib, &encoded_bytes);

        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
            && self.state.pending_keys.is_some()
        {
            // The new keystore keys could resolve the pending state in keystore
            // mode.
            let key_bag = self.build_decryption_key_bag_for_remote_keybag();
            if let Some(error) = self.try_decrypt_pending_keys_with(&key_bag) {
                self.processor.borrow_mut().report_error(&error);
                return false;
            }

            if self.state.pending_keys.is_none() {
                self.observer_list.notify_cryptographer_state_changed(
                    &self.state.cryptographer,
                    self.state.pending_keys.is_some(),
                );
                self.observer_list.notify_keystore_keys_accepted();
            }
        }

        // The keys are not persisted here: the Nigori node arrives right after
        // this call, and the data is persisted by `UpdateLocalState()`.
        true
    }

    /// `ApplyDisableSyncChanges`.
    pub fn apply_disable_sync_changes(&mut self) {
        self.storage.clear_data();
        self.state.keystore_keys_cryptographer = KeystoreKeysCryptographer::create_empty();
        self.state.cryptographer.clear_all_keys();
        self.state.pending_keys = None;
        self.state.pending_keystore_decryptor_token = None;
        self.state.passphrase_type = NigoriSpecifics_PassphraseType::UNKNOWN;
        self.state.encrypt_everything = false;
        self.state.custom_passphrase_time = Time::default();
        self.state.keystore_migration_time = Time::default();
        self.state.custom_passphrase_key_derivation_params = None;
        self.state.trusted_vault_debug_info = Default::default();
        self.state.cross_user_sharing_public_key = None;
        self.state.cross_user_sharing_key_pair_version = None;

        self.observer_list
            .notify_cryptographer_state_changed(&self.state.cryptographer, false);
        self.observer_list
            .notify_encrypted_types_changed(self.state.get_encrypted_types(), false);
    }

    /// `MergeFullSyncData`.
    pub fn merge_full_sync_data(&mut self, data: Option<EntityData>) -> Option<ModelError> {
        let Some(data) = data else {
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::NigoriEmptyEntityDataDuringInitialSync,
            ));
        };
        debug_assert!(data.specifics.has_nigori());

        let specifics = data.specifics.nigori();
        if specifics.passphrase_type() != NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE.0
            || !specifics.encryption_keybag().blob().is_empty()
        {
            // A regular Nigori.
            // The C++ code has a to-do (crbug.com/40267990) to generate a new key pair after
            // the initial sync.
            return self.update_local_state(specifics);
        }
        // The keystore keys were requested with NeedKeystoreKey(), and they are
        // required to initialize the default keystore Nigori.
        if self.state.keystore_keys_cryptographer.is_empty() {
            // The C++ code has a to-do (crbug.com/40253261) to relax this for initialization.
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::NigoriMissingKeystoreKeysDuringInitialSync,
            ));
        }
        // The Nigori is uninitialized, so it is initialized as the default
        // keystore Nigori.
        self.queue_pending_local_commit(for_keystore_initialization(
            Rc::clone(&self.lib),
            Rc::clone(&self.clock),
        ));
        None
    }

    /// `ApplyIncrementalSyncChanges`.
    pub fn apply_incremental_sync_changes(
        &mut self,
        data: Option<EntityData>,
    ) -> Option<ModelError> {
        if let Some(data) = data {
            debug_assert!(data.specifics.has_nigori());
            let specifics = data.specifics.nigori().clone();
            return self.update_local_state(&specifics);
        }

        let is_entity_unsynced = self.processor.borrow_mut().is_entity_unsynced();
        if !self.pending_local_commit_queue.is_empty() && !is_entity_unsynced {
            // The first element of the queue committed successfully.
            let success = match self.pending_local_commit_queue.front() {
                Some(commit) => commit.try_apply(&mut self.state, &self.features),
                None => false,
            };
            debug_assert!(success);
            if let Some(commit) = self.pending_local_commit_queue.front_mut() {
                commit.on_success(&self.state, &self.observer_list);
            }
            self.pending_local_commit_queue.pop_front();

            // Advance to the next applicable local change, and call Put().
            self.put_next_applicable_pending_local_commit();
        }

        // Empty `data` means a metadata-only change, such as a local commit
        // completing, so the state is persisted.
        self.store_data();
        None
    }

    /// `GetDataForCommit`.
    pub fn get_data_for_commit(&mut self) -> Option<Box<EntityData>> {
        let entity_data = self.get_data_impl(true);
        // C++ `CHECK(IsValidNigoriSpecifics(...))`.
        assert!(is_valid_nigori_specifics(
            entity_data.specifics.nigori(),
            &self.features
        ));
        Some(entity_data)
    }

    /// `GetDataForDebugging`.
    pub fn get_data_for_debugging(&mut self) -> Option<Box<EntityData>> {
        Some(self.get_data_impl(false))
    }

    /// `UpdateLocalState`.
    fn update_local_state(&mut self, specifics: &NigoriSpecifics) -> Option<ModelError> {
        if !is_valid_nigori_specifics(specifics, &self.features) {
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::NigoriInvalidSpecifics,
            ));
        }

        let new_passphrase_type =
            proto_passphrase_int32_to_proto_enum(specifics.passphrase_type(), &self.features);
        debug_assert_ne!(new_passphrase_type, NigoriSpecifics_PassphraseType::UNKNOWN);

        if !is_valid_passphrase_transition(self.state.passphrase_type, new_passphrase_type) {
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::NigoriInvalidPassphraseTransition,
            ));
        }
        if !is_valid_encrypted_types_transition(self.state.encrypt_everything, specifics) {
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::NigoriInvalidEncryptedTypesTransition,
            ));
        }

        let had_pending_keys_before_update = self.state.pending_keys.is_some();
        let encrypted_types_before_update = self.state.get_encrypted_types();

        self.state.encrypt_everything = specifics.encrypt_everything();

        let passphrase_type_changed =
            update_passphrase_type(new_passphrase_type, &mut self.state.passphrase_type);
        debug_assert_ne!(
            self.state.passphrase_type,
            NigoriSpecifics_PassphraseType::UNKNOWN
        );

        // 0 (the Unix epoch) is an unset time, because older clients could store
        // and commit the epoch for an unset timestamp.
        self.state.custom_passphrase_time = if specifics.custom_passphrase_time() != 0 {
            proto_time_to_time(specifics.custom_passphrase_time())
        } else {
            Time::default()
        };
        self.state.keystore_migration_time = if specifics.keystore_migration_time() != 0 {
            proto_time_to_time(specifics.keystore_migration_time())
        } else {
            Time::default()
        };

        self.state.trusted_vault_debug_info = specifics.trusted_vault_debug_info().clone();

        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE {
            self.state.custom_passphrase_key_derivation_params =
                Some(get_key_derivation_params_from_specifics(specifics));
        }

        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
            && specifics.has_keystore_decryptor_token()
            && !specifics.keystore_decryptor_token().blob().is_empty()
        {
            self.state.pending_keystore_decryptor_token =
                Some(specifics.keystore_decryptor_token().clone());
        } else {
            self.state.pending_keystore_decryptor_token = None;
        }

        let decryption_key_bag_for_remote_update =
            self.build_decryption_key_bag_for_remote_keybag();

        // The incoming keys become pending, so that `try_decrypt_pending_keys_with`
        // processes them. If the keybag cannot be decrypted now, it stays pending
        // until the passphrase arrives.
        self.state.pending_keys = Some(specifics.encryption_keybag().clone());
        self.state.cryptographer.invalidate_primary_encryption_key();

        if specifics.has_cross_user_sharing_public_key() {
            // The remote update wins over the local state.
            self.state.cross_user_sharing_key_pair_version = None;
            self.state.cross_user_sharing_public_key =
                public_key_from_proto(specifics.cross_user_sharing_public_key());
            if self.state.cross_user_sharing_public_key.is_some() {
                self.state.cross_user_sharing_key_pair_version =
                    Some(specifics.cross_user_sharing_public_key().version() as u32);
            }
        }

        if let Some(error) =
            self.try_decrypt_pending_keys_with(&decryption_key_bag_for_remote_update)
        {
            return Some(error);
        }

        if passphrase_type_changed {
            self.observer_list.notify_passphrase_type_changed(
                proto_passphrase_int32_to_enum(self.state.passphrase_type.0, &self.features)
                    .unwrap_or(PassphraseType::ImplicitPassphrase),
                self.get_explicit_passphrase_time(),
            );
        }

        if encrypted_types_before_update != self.state.get_encrypted_types() {
            self.observer_list.notify_encrypted_types_changed(
                self.state.get_encrypted_types(),
                self.state.encrypt_everything,
            );
        }

        self.observer_list.notify_cryptographer_state_changed(
            &self.state.cryptographer,
            self.state.pending_keys.is_some(),
        );

        if self.state.pending_keys.is_none() && had_pending_keys_before_update {
            // The guard of `build_decryption_key_bag_for_remote_keybag` guarantees
            // this.
            debug_assert_eq!(
                self.state.passphrase_type,
                NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
            );
            // The keystore keys are accepted in every case, even when the
            // passphrase-required notification came before this update.
            self.observer_list.notify_keystore_keys_accepted();
        }

        self.maybe_notify_of_pending_keys();

        // There might be pending local commits, so try to apply them on top of the
        // new state.
        self.put_next_applicable_pending_local_commit();

        self.store_data();

        None
    }

    /// `BuildDecryptionKeyBagForRemoteKeybag`.
    fn build_decryption_key_bag_for_remote_keybag(&self) -> NigoriKeyBag<L::Nigori> {
        let mut decryption_key_bag = NigoriKeyBag::create_empty();

        if let Some(token) = self.state.pending_keystore_decryptor_token.as_ref() {
            debug_assert_eq!(
                self.state.passphrase_type,
                NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
            );
            if let Some(keystore_decryptor_key) = self
                .state
                .keystore_keys_cryptographer
                .decrypt_keystore_decryptor_token(token)
            {
                // `pending_keystore_decryptor_token` is cleared once `pending_keys`
                // is decrypted.
                decryption_key_bag.add_key_from_proto(&*self.lib, &keystore_decryptor_key);
            }
        }

        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE {
            // Decryption with the keystore keys directly is allowed as well. This
            // supports a future case where the keystore decryptor token is not
            // passed.
            decryption_key_bag.add_all_unknown_keys_from(
                &*self.lib,
                self.state.keystore_keys_cryptographer.get_keystore_keybag(),
            );
        }

        if self.state.cryptographer.can_encrypt() {
            decryption_key_bag
                .add_key_from_proto(&*self.lib, &self.state.cryptographer.export_primary_key());
        }

        decryption_key_bag
    }

    /// `TryDecryptPendingKeysWith`. Decrypts the pending keys with `key_bag`. If
    /// that works, the new keys go to the cryptographer and the primary key is
    /// updated, and the pending keys are cleared. Returns an error for a protocol
    /// violation. If `key_bag` cannot decrypt the pending keys, they stay pending
    /// and there is no error.
    fn try_decrypt_pending_keys_with(
        &mut self,
        key_bag: &NigoriKeyBag<L::Nigori>,
    ) -> Option<ModelError> {
        debug_assert!(self.state.pending_keys.is_some());
        debug_assert!(self
            .state
            .cryptographer
            .get_primary_encryption_key_name()
            .is_empty());

        let pending_keys = self.state.pending_keys.clone()?;

        let mut decrypted_pending_keys_bytes = Vec::new();
        if !key_bag.decrypt(&pending_keys, &mut decrypted_pending_keys_bytes) {
            return None;
        }

        let Ok(decrypted_pending_keys) = EncryptionKeys::decode(&decrypted_pending_keys_bytes)
        else {
            return None;
        };

        let new_primary_key_name = pending_keys.key_name().to_string();
        debug_assert!(key_bag.has_key(&new_primary_key_name));

        let mut new_key_bag = NigoriKeyBag::create_empty();
        for key in &decrypted_pending_keys.key {
            new_key_bag.add_key_from_proto(&*self.lib, key);
        }

        if !new_key_bag.has_key(&new_primary_key_name) {
            // A protocol violation.
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::NigoriMissingNewPrimaryKeyInKeybag,
            ));
        }

        if !self.state.cryptographer.try_follow_remote_key_rotation(
            &new_key_bag,
            &new_primary_key_name,
            should_enforce_key_continuity(self.state.passphrase_type),
        ) {
            // A protocol violation.
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::NigoriMissingLastPrimaryKeyInKeybag,
            ));
        }

        let mut new_cross_user_sharing_keys = CrossUserSharingKeys::create_empty();
        for key_pair in &decrypted_pending_keys.cross_user_sharing_private_key {
            new_cross_user_sharing_keys.add_key_pair_from_proto(&*self.lib, key_pair);
        }

        match self.state.cross_user_sharing_key_pair_version {
            Some(version) if new_cross_user_sharing_keys.has_key_pair(version) => {
                // The keys from the server replace the existing ones, so the server
                // wins a conflict. This happens when an older client was upgraded
                // and generated a new key pair without knowing the previous one.
                self.state
                    .cryptographer
                    .replace_cross_user_sharing_keys(new_cross_user_sharing_keys);
                self.state
                    .cryptographer
                    .select_primary_cross_user_sharing_key(version);
            }
            Some(_) => {
                // The keybag misses the last cross-user-sharing private key. The
                // version is reset, so that the key pair is recreated and committed
                // on the next startup.
                self.state.cross_user_sharing_key_pair_version = None;
                self.state.cross_user_sharing_public_key = None;
                self.state
                    .cryptographer
                    .replace_cross_user_sharing_keys(CrossUserSharingKeys::create_empty());
            }
            None => {
                self.state
                    .cryptographer
                    .replace_cross_user_sharing_keys(CrossUserSharingKeys::create_empty());
            }
        }

        self.state.pending_keys = None;
        self.state.pending_keystore_decryptor_token = None;

        None
    }

    /// `GetExplicitPassphraseTime`.
    fn get_explicit_passphrase_time(&self) -> Time {
        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE
        {
            return self.state.keystore_migration_time;
        }
        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE {
            return self.state.custom_passphrase_time;
        }
        Time::default()
    }

    /// `GetKeyDerivationParamsForPendingKeys`. The passphrase type must be an
    /// explicit passphrase, and the custom passphrase must have its parameters.
    fn get_key_derivation_params_for_pending_keys(&self) -> KeyDerivationParams {
        if self.state.passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE {
            // C++ `CHECK(state_.custom_passphrase_key_derivation_params)`.
            assert!(self.state.custom_passphrase_key_derivation_params.is_some());
            return self
                .state
                .custom_passphrase_key_derivation_params
                .clone()
                .unwrap_or_else(KeyDerivationParams::create_for_pbkdf2);
        }
        KeyDerivationParams::create_for_pbkdf2()
    }

    /// `MaybeNotifyOfPendingKeys`. If there are pending keys, notifies the
    /// observers that the passphrase, the keystore keys or the trusted vault key is
    /// required, depending on the passphrase type.
    fn maybe_notify_of_pending_keys(&self) {
        let Some(pending_keys) = self.state.pending_keys.as_ref() else {
            return;
        };

        match self.state.passphrase_type {
            NigoriSpecifics_PassphraseType::UNKNOWN => {}
            NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE
            | NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE
            | NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE => {
                let allow_bootstrap_token = self.state.passphrase_type
                    != NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE;
                let key_derivation_params = self.get_key_derivation_params_for_pending_keys();
                let pending_keys = pending_keys.clone();
                self.observer_list.notify_passphrase_required(|| {
                    RequiredPassphraseVerifierImpl::new(
                        Rc::clone(&self.lib),
                        key_derivation_params.clone(),
                        pending_keys.clone(),
                        allow_bootstrap_token,
                    )
                });
            }
            NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE => {
                self.observer_list.notify_keystore_keys_required();
            }
            NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE => {
                self.observer_list.notify_trusted_vault_key_required();
            }
            _ => {}
        }
    }

    /// `SerializeAsNigoriLocalData`. Returns `None` when the state cannot be
    /// written (see the module documentation).
    fn serialize_as_nigori_local_data(&mut self) -> Option<NigoriLocalData> {
        let mut output = NigoriLocalData::default();

        // The metadata.
        let metadata_batch = self.processor.borrow_mut().get_metadata();
        output.data_type_state = Some(metadata_batch.data_type_state);
        output.entity_metadata = metadata_batch.entity_metadata;

        // The data.
        let nigori_model: NigoriModel = self.state.to_local_proto().ok()?;
        output.nigori_model = Some(nigori_model);
        Some(output)
    }

    /// Writes the serialized state to the storage. A state that cannot be
    /// serialized is not written.
    fn store_data(&mut self) {
        if let Some(data) = self.serialize_as_nigori_local_data() {
            self.storage.store_data(&data);
        }
    }

    /// `QueuePendingLocalCommit`.
    fn queue_pending_local_commit(&mut self, local_commit: PendingCommit<L>) {
        // C++ `CHECK(processor_->IsTrackingMetadata())`.
        assert!(self.processor.borrow_mut().is_tracking_metadata());

        self.pending_local_commit_queue.push_back(local_commit);

        if self.pending_local_commit_queue.len() == 1 {
            // A new commit at the front must be checked: it either applies and is
            // put, or it fails at once.
            self.put_next_applicable_pending_local_commit();
        }
    }

    /// `PutNextApplicablePendingLocalCommit`. Processes the queue in order, so
    /// that the commits that do not apply fail, until the first applicable one.
    /// That one is put.
    fn put_next_applicable_pending_local_commit(&mut self) {
        while !self.pending_local_commit_queue.is_empty() {
            let mut tmp_state = self.state.clone_state();
            let applies = match self.pending_local_commit_queue.front() {
                Some(commit) => commit.try_apply(&mut tmp_state, &self.features),
                None => false,
            };
            if applies {
                // This commit applies cleanly.
                if let Some(data) = self.get_data_for_commit() {
                    self.processor.borrow_mut().put(data);
                }
                break;
            }

            // The local change does not apply.
            if let Some(commit) = self.pending_local_commit_queue.front_mut() {
                commit.on_failure(&self.observer_list);
            }
            self.pending_local_commit_queue.pop_front();
        }
    }

    /// `GetDataImpl`.
    fn get_data_impl(&mut self, is_for_commit: bool) -> Box<EntityData> {
        let mut state_to_report = self.state.clone_state();
        if let Some(commit) = self.pending_local_commit_queue.front() {
            let success = commit.try_apply(&mut state_to_report, &self.features);
            if is_for_commit {
                assert!(success, "a pending local commit does not apply for commit");
            } else if !success {
                // The C++ code logs an error here.
            }
        }

        let mut entity_data = Box::new(EntityData::new());
        entity_data.specifics.specifics_variant = Some(
            chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Nigori(
                state_to_report.to_specifics_proto(),
            ),
        );
        entity_data.name = NIGORI_NON_UNIQUE_NAME.to_string();
        entity_data
    }
}

// The SyncEncryptionHandler, KeystoreKeysHandler and NigoriSyncBridge
// implementations of the bridge follow.

impl<L, P, S> KeystoreKeysHandler for NigoriSyncBridgeImpl<L, P, S>
where
    L: NigoriFactory + HpkeLibrary + 'static,
    P: NigoriLocalChangeProcessor<EntityData = EntityData, ActivationResponse = ()>,
    S: NigoriStorage,
{
    fn need_keystore_key(&self) -> bool {
        NigoriSyncBridgeImpl::need_keystore_key(self)
    }

    fn set_keystore_keys(&mut self, keys: &[Vec<u8>]) -> bool {
        NigoriSyncBridgeImpl::set_keystore_keys(self, keys)
    }
}

impl<L, P, S> NigoriSyncBridge for NigoriSyncBridgeImpl<L, P, S>
where
    L: NigoriFactory + HpkeLibrary + 'static,
    P: NigoriLocalChangeProcessor<EntityData = EntityData, ActivationResponse = ()>,
    S: NigoriStorage,
{
    type EntityData = EntityData;

    fn merge_full_sync_data(&mut self, data: Option<EntityData>) -> Option<ModelError> {
        NigoriSyncBridgeImpl::merge_full_sync_data(self, data)
    }

    fn apply_incremental_sync_changes(&mut self, data: Option<EntityData>) -> Option<ModelError> {
        NigoriSyncBridgeImpl::apply_incremental_sync_changes(self, data)
    }

    fn get_data_for_commit(&mut self) -> Option<Box<EntityData>> {
        NigoriSyncBridgeImpl::get_data_for_commit(self)
    }

    fn get_data_for_debugging(&mut self) -> Option<Box<EntityData>> {
        NigoriSyncBridgeImpl::get_data_for_debugging(self)
    }

    fn apply_disable_sync_changes(&mut self) {
        NigoriSyncBridgeImpl::apply_disable_sync_changes(self)
    }
}

#[cfg(test)]
mod tests;
