// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/nigori/pending_local_nigori_commit.{h,cc}`.
//!
//! A [`PendingLocalNigoriCommit`] is a local change to the Nigori state that
//! waits for the server to ack it. The C++ class is an interface with five
//! implementations in an anonymous namespace. Here the interface is the trait
//! [`PendingLocalNigoriCommit`], and the five implementations are private
//! structs. The static factories of the C++ class are the free functions
//! [`for_set_custom_passphrase`], [`for_set_trusted_vault_passphrase`],
//! [`for_keystore_initialization`],
//! [`for_cross_user_sharing_public_private_key_initializer`] and
//! [`for_implicit_passphrase_migration`].
//!
//! The C++ code reads the global `base::FeatureList` and `base::Time::Now()`.
//! Here the feature list is passed to [`PendingLocalNigoriCommit::try_apply`],
//! and the clock is given to the factory functions. The scrypt salt and the
//! new key pairs are random: the caller gives the random source, and the key
//! pairs use the key library `L`.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::strings::base64_encode;
use chromium_base::time::{Clock, Time};
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_PassphraseType;
use components_password_manager_s3::sync_encryption_handler_observer_list::SyncEncryptionHandlerObserverList;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::features::SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::base::time::time_to_proto_time;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s3::model::crypto::nigori::Nigori;
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;
use components_sync_s4::nigori::cross_user_sharing_public_key::CrossUserSharingPublicKey;
use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;
use components_sync_s4::nigori::nigori_key_bag::NigoriFactory;
use crypto_s2::hpke::HpkeLibrary;
use crypto_s2::keypair::KeyLibrary;
use third_party_api::crypto::SecureRandom;

use crate::nigori::nigori_state::NigoriState;

/// The observers that a commit notifies. `dyn Cryptographer` is the
/// `syncer::Cryptographer` base class of the C++ code.
pub type CommitObserverList<V> = SyncEncryptionHandlerObserverList<V, dyn Cryptographer>;

/// The key pair of the key library `L`.
type KeyPair<L> = CrossUserSharingPublicPrivateKeyPair<<L as KeyLibrary>::Key>;

/// `syncer::PendingLocalNigoriCommit`: an intended local change to the Nigori
/// state that is pending a commit to the sync server. `V` is the verifier type
/// of the observers.
pub trait PendingLocalNigoriCommit<L: NigoriFactory + HpkeLibrary + 'static, V> {
    /// Attempts to modify `state` to reflect the intended commit. Returns true
    /// if the change was applied (which may include the no-op case) or false if
    /// it no longer applies (leading to `on_failure`). `features` is the feature
    /// list that the C++ code reads from `base::FeatureList`.
    fn try_apply(&self, state: &mut NigoriState<L>, features: &FeatureList) -> bool;

    /// Invoked when the commit has been successfully acked by the server.
    fn on_success(&mut self, state: &NigoriState<L>, observer_list: &CommitObserverList<V>);

    /// Invoked when the change no longer applies or was aborted for a different
    /// reason (e.g. sync disabled).
    fn on_failure(&mut self, observer_list: &CommitObserverList<V>);
}

/// `InitNewOrFixCorruptedKeyPair`. Populates a new key pair with a version 0 to
/// `state`, or replaces the existing key pair with the current key version.
/// This does not affect key pairs with other versions.
fn init_new_or_fix_corrupted_key_pair<L: NigoriFactory + HpkeLibrary + 'static>(
    lib: &L,
    cross_user_sharing_key_pair: &KeyPair<L>,
    state: &mut NigoriState<L>,
) {
    assert!(state.needs_generate_cross_user_sharing_key_pair());

    // Keep the existing version in case if the key pair is corrupted.
    let version = state.cross_user_sharing_key_pair_version.unwrap_or(0);

    state.cross_user_sharing_public_key = CrossUserSharingPublicKey::create_by_import(
        &cross_user_sharing_key_pair.get_raw_public_key(lib),
    );
    state.cross_user_sharing_key_pair_version = Some(version);
    let key_pair = CrossUserSharingPublicPrivateKeyPair::from_raw_private_key(
        lib,
        &cross_user_sharing_key_pair.get_raw_private_key(),
    );
    state
        .cryptographer
        .set_cross_user_sharing_key_pair(key_pair, version);
    state
        .cryptographer
        .select_primary_cross_user_sharing_key(version);
}

/// `ReplaceCrossUserSharingKeyPair`. Drops all existing cross-user sharing key
/// pairs and installs `cross_user_sharing_key_pair` at the current key version
/// (or 0 if unset), keeping version compatibility with older clients (before
/// M161) that do not populate `sender_key_version`.
fn replace_cross_user_sharing_key_pair<L: NigoriFactory + HpkeLibrary + 'static>(
    lib: &L,
    cross_user_sharing_key_pair: &KeyPair<L>,
    state: &mut NigoriState<L>,
) {
    state.cross_user_sharing_public_key = None;
    state
        .cryptographer
        .replace_cross_user_sharing_keys(CrossUserSharingKeys::create_empty());
    init_new_or_fix_corrupted_key_pair(lib, cross_user_sharing_key_pair, state);
}

/// The cryptographer of `state`, as the observers see it.
fn cryptographer_of<'a, L: NigoriFactory + HpkeLibrary + 'static>(
    state: &'a NigoriState<L>,
) -> &'a (dyn Cryptographer + 'static) {
    &state.cryptographer
}

/// `CustomPassphraseSetter`.
struct CustomPassphraseSetter<L: NigoriFactory + HpkeLibrary + 'static> {
    lib: Rc<L>,
    clock: Rc<dyn Clock>,
    passphrase: Vec<u8>,
    key_derivation_params: KeyDerivationParams,
    cross_user_sharing_public_private_key_pair: KeyPair<L>,
}

impl<L: NigoriFactory + HpkeLibrary + 'static, V> PendingLocalNigoriCommit<L, V>
    for CustomPassphraseSetter<L>
{
    fn try_apply(&self, state: &mut NigoriState<L>, features: &FeatureList) -> bool {
        if state.pending_keys.is_some() {
            return false;
        }

        match state.passphrase_type {
            NigoriSpecifics_PassphraseType::UNKNOWN => return false,
            NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE
            | NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE => {
                // Attempt to set the explicit passphrase when one was already
                // set. It is possible if new NigoriSpecifics arrived during the
                // passphrase setup.
                return false;
            }
            NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE
            | NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
            | NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE => {}
            // The C++ switch has no default: other values go on.
            _ => {}
        }

        state
            .cryptographer
            .rotate_primary_key_by_derivation(&self.passphrase, &self.key_derivation_params);
        state.pending_keystore_decryptor_token = None;
        state.passphrase_type = NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE;
        state.custom_passphrase_key_derivation_params = Some(self.key_derivation_params.clone());
        state.encrypt_everything = true;
        state.custom_passphrase_time = self.clock.now();

        if features.is_enabled(&SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE) {
            replace_cross_user_sharing_key_pair(
                self.lib.as_ref(),
                &self.cross_user_sharing_public_private_key_pair,
                state,
            );
        }

        true
    }

    fn on_success(&mut self, state: &NigoriState<L>, observer_list: &CommitObserverList<V>) {
        debug_assert!(state.pending_keys.is_none());

        observer_list.notify_passphrase_type_changed(
            PassphraseType::CustomPassphrase,
            state.custom_passphrase_time,
        );
        observer_list.notify_cryptographer_state_changed(
            cryptographer_of(state),
            /*has_pending_keys=*/ false,
        );
        observer_list.notify_encrypted_types_changed(
            state.get_encrypted_types(),
            /*encrypt_everything=*/ true,
        );
        let token =
            CustomPassphraseBootstrapToken::from_proto(state.cryptographer.export_primary_key());
        observer_list.notify_passphrase_accepted(&token);
    }

    fn on_failure(&mut self, _observer_list: &CommitObserverList<V>) {}
}

/// `TrustedVaultPassphraseSetter`.
struct TrustedVaultPassphraseSetter<L: NigoriFactory + HpkeLibrary + 'static> {
    lib: Rc<L>,
    key: Vec<u8>,
    version: i32,
    /// Taken when the commit is acked or fails, as the C++ code moves its
    /// `done_cb_`. Never empty before that.
    done_cb: Option<Box<dyn FnOnce(bool)>>,
    creation_time: Time,
    cross_user_sharing_public_private_key_pair: KeyPair<L>,
}

impl<L: NigoriFactory + HpkeLibrary + 'static, V> PendingLocalNigoriCommit<L, V>
    for TrustedVaultPassphraseSetter<L>
{
    fn try_apply(&self, state: &mut NigoriState<L>, features: &FeatureList) -> bool {
        if state.pending_keys.is_some() {
            return false;
        }

        match state.passphrase_type {
            NigoriSpecifics_PassphraseType::UNKNOWN
            | NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE
            | NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE
            | NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE
            | NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE => return false,
            NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE => {}
            // The C++ switch has no default: other values go on.
            _ => {}
        }

        state.cryptographer.rotate_primary_key_by_derivation(
            base64_encode(&self.key).as_bytes(),
            &KeyDerivationParams::create_for_pbkdf2(),
        );
        state.pending_keystore_decryptor_token = None;
        state.passphrase_type = NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE;
        state.custom_passphrase_time = Time::default();

        state.trusted_vault_debug_info.migration_time =
            Some(time_to_proto_time(self.creation_time));
        state.trusted_vault_debug_info.key_version = Some(self.version);

        if features.is_enabled(&SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE) {
            replace_cross_user_sharing_key_pair(
                self.lib.as_ref(),
                &self.cross_user_sharing_public_private_key_pair,
                state,
            );
        }

        true
    }

    fn on_success(&mut self, state: &NigoriState<L>, observer_list: &CommitObserverList<V>) {
        assert!(state.pending_keys.is_none());

        observer_list.notify_passphrase_type_changed(
            PassphraseType::TrustedVaultPassphrase,
            /*passphrase_time=*/ Time::default(),
        );
        observer_list.notify_cryptographer_state_changed(
            cryptographer_of(state),
            /*has_pending_keys=*/ false,
        );
        assert!(self.done_cb.is_some());
        if let Some(done_cb) = self.done_cb.take() {
            done_cb(true);
        }
    }

    fn on_failure(&mut self, _observer_list: &CommitObserverList<V>) {
        assert!(self.done_cb.is_some());
        if let Some(done_cb) = self.done_cb.take() {
            done_cb(false);
        }
    }
}

/// `KeystoreInitializer`.
struct KeystoreInitializer<L: NigoriFactory + HpkeLibrary + 'static> {
    lib: Rc<L>,
    clock: Rc<dyn Clock>,
    cross_user_sharing_public_private_key_pair: Option<KeyPair<L>>,
}

impl<L: NigoriFactory + HpkeLibrary + 'static, V> PendingLocalNigoriCommit<L, V>
    for KeystoreInitializer<L>
{
    fn try_apply(&self, state: &mut NigoriState<L>, _features: &FeatureList) -> bool {
        debug_assert!(!state.keystore_keys_cryptographer.is_empty());
        if state.passphrase_type != NigoriSpecifics_PassphraseType::UNKNOWN {
            return false;
        }

        assert!(state.cryptographer.try_follow_remote_key_rotation(
            state.keystore_keys_cryptographer.get_keystore_keybag(),
            state.keystore_keys_cryptographer.last_keystore_key_name(),
            /*enforce_key_continuity=*/ false,
        ));
        state.passphrase_type = NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE;
        state.keystore_migration_time = self.clock.now();

        if let Some(key_pair) = &self.cross_user_sharing_public_private_key_pair {
            init_new_or_fix_corrupted_key_pair(self.lib.as_ref(), key_pair, state);
        }
        true
    }

    fn on_success(&mut self, state: &NigoriState<L>, observer_list: &CommitObserverList<V>) {
        // Note: `passphrase_time` isn't populated for keystore passphrase.
        observer_list.notify_passphrase_type_changed(
            PassphraseType::KeystorePassphrase,
            /*passphrase_time=*/ Time::default(),
        );
        observer_list.notify_cryptographer_state_changed(
            cryptographer_of(state),
            /*has_pending_keys=*/ false,
        );
    }

    fn on_failure(&mut self, _observer_list: &CommitObserverList<V>) {}
}

/// `CrossUserSharingPublicPrivateKeyInitializer`.
struct CrossUserSharingPublicPrivateKeyInitializer<L: NigoriFactory + HpkeLibrary + 'static> {
    lib: Rc<L>,
    cross_user_sharing_public_private_key_pair: KeyPair<L>,
}

impl<L: NigoriFactory + HpkeLibrary + 'static, V> PendingLocalNigoriCommit<L, V>
    for CrossUserSharingPublicPrivateKeyInitializer<L>
{
    fn try_apply(&self, state: &mut NigoriState<L>, _features: &FeatureList) -> bool {
        if !state.needs_generate_cross_user_sharing_key_pair() {
            return false;
        }

        init_new_or_fix_corrupted_key_pair(
            self.lib.as_ref(),
            &self.cross_user_sharing_public_private_key_pair,
            state,
        );
        true
    }

    fn on_success(&mut self, state: &NigoriState<L>, observer_list: &CommitObserverList<V>) {
        observer_list.notify_cryptographer_state_changed(
            cryptographer_of(state),
            /*has_pending_keys=*/ false,
        );
    }

    fn on_failure(&mut self, _observer_list: &CommitObserverList<V>) {}
}

/// `ImplicitPassphraseMigrator`.
struct ImplicitPassphraseMigrator {
    clock: Rc<dyn Clock>,
}

impl<L: NigoriFactory + HpkeLibrary + 'static, V> PendingLocalNigoriCommit<L, V>
    for ImplicitPassphraseMigrator
{
    fn try_apply(&self, state: &mut NigoriState<L>, features: &FeatureList) -> bool {
        if !state.needs_implicit_passphrase_migration(features) {
            return false;
        }

        if state.encrypt_everything {
            state.passphrase_type = NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE;
            state.custom_passphrase_key_derivation_params =
                Some(KeyDerivationParams::create_for_pbkdf2());
            // Leave `custom_passphrase_time` unset rather than the current time
            // because this is an automatic migration and the timestamp is
            // surfaced in UI as when the user set their passphrase.
            state.custom_passphrase_time = Time::default();
            state.keystore_migration_time = Time::default();
        } else {
            assert!(!state.keystore_keys_cryptographer.is_empty());
            assert!(state.cryptographer.try_follow_remote_key_rotation(
                state.keystore_keys_cryptographer.get_keystore_keybag(),
                state.keystore_keys_cryptographer.last_keystore_key_name(),
                /*enforce_key_continuity=*/ false,
            ));
            state.passphrase_type = NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE;
            state.keystore_migration_time = self.clock.now();
            state.custom_passphrase_time = Time::default();
        }

        true
    }

    fn on_success(&mut self, state: &NigoriState<L>, observer_list: &CommitObserverList<V>) {
        debug_assert!(state.pending_keys.is_none());

        if state.passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE {
            observer_list.notify_passphrase_type_changed(
                PassphraseType::CustomPassphrase,
                state.custom_passphrase_time,
            );
        } else {
            debug_assert_eq!(
                state.passphrase_type,
                NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
            );
            // Note: `passphrase_time` isn't populated for keystore passphrase.
            observer_list.notify_passphrase_type_changed(
                PassphraseType::KeystorePassphrase,
                /*passphrase_time=*/ Time::default(),
            );
        }
        observer_list.notify_cryptographer_state_changed(
            cryptographer_of(state),
            /*has_pending_keys=*/ false,
        );
    }

    fn on_failure(&mut self, _observer_list: &CommitObserverList<V>) {}
}

/// `PendingLocalNigoriCommit::ForSetCustomPassphrase`. The scrypt salt and the
/// key pair are made now, as the C++ constructor makes them.
pub fn for_set_custom_passphrase<L, V>(
    lib: Rc<L>,
    clock: Rc<dyn Clock>,
    rng: &dyn SecureRandom,
    passphrase: &[u8],
) -> Box<dyn PendingLocalNigoriCommit<L, V>>
where
    L: NigoriFactory + HpkeLibrary + 'static,
    V: 'static,
{
    let salt = Nigori::generate_scrypt_salt(rng);
    let cross_user_sharing_public_private_key_pair =
        CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(lib.as_ref());
    Box::new(CustomPassphraseSetter {
        lib,
        clock,
        passphrase: passphrase.to_vec(),
        key_derivation_params: KeyDerivationParams::create_for_scrypt(&salt),
        cross_user_sharing_public_private_key_pair,
    })
}

/// `PendingLocalNigoriCommit::ForSetTrustedVaultPassphrase`.
///
/// # Panics
///
/// Panics if `key` is empty or `version` is negative, as the C++ `CHECK`s do.
/// `done_cb` cannot be null here: the C++ `CHECK(done_cb_)` is therefore not
/// needed.
pub fn for_set_trusted_vault_passphrase<L, V>(
    lib: Rc<L>,
    clock: Rc<dyn Clock>,
    key: &[u8],
    version: i32,
    done_cb: Box<dyn FnOnce(bool)>,
) -> Box<dyn PendingLocalNigoriCommit<L, V>>
where
    L: NigoriFactory + HpkeLibrary + 'static,
    V: 'static,
{
    assert!(!key.is_empty());
    assert!(version >= 0);
    let creation_time = clock.now();
    let cross_user_sharing_public_private_key_pair =
        CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(lib.as_ref());
    Box::new(TrustedVaultPassphraseSetter {
        lib,
        key: key.to_vec(),
        version,
        done_cb: Some(done_cb),
        creation_time,
        cross_user_sharing_public_private_key_pair,
    })
}

/// `PendingLocalNigoriCommit::ForKeystoreInitialization`.
pub fn for_keystore_initialization<L, V>(
    lib: Rc<L>,
    clock: Rc<dyn Clock>,
) -> Box<dyn PendingLocalNigoriCommit<L, V>>
where
    L: NigoriFactory + HpkeLibrary + 'static,
    V: 'static,
{
    let cross_user_sharing_public_private_key_pair =
        CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(lib.as_ref());
    Box::new(KeystoreInitializer {
        lib,
        clock,
        cross_user_sharing_public_private_key_pair: Some(
            cross_user_sharing_public_private_key_pair,
        ),
    })
}

/// `PendingLocalNigoriCommit::ForCrossUserSharingPublicPrivateKeyInitializer`.
pub fn for_cross_user_sharing_public_private_key_initializer<L, V>(
    lib: Rc<L>,
) -> Box<dyn PendingLocalNigoriCommit<L, V>>
where
    L: NigoriFactory + HpkeLibrary + 'static,
    V: 'static,
{
    let cross_user_sharing_public_private_key_pair =
        CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(lib.as_ref());
    Box::new(CrossUserSharingPublicPrivateKeyInitializer {
        lib,
        cross_user_sharing_public_private_key_pair,
    })
}

/// `PendingLocalNigoriCommit::ForImplicitPassphraseMigration`.
pub fn for_implicit_passphrase_migration<L, V>(
    clock: Rc<dyn Clock>,
) -> Box<dyn PendingLocalNigoriCommit<L, V>>
where
    L: NigoriFactory + HpkeLibrary + 'static,
    V: 'static,
{
    Box::new(ImplicitPassphraseMigrator { clock })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::time::TestClock;
    use chromium_proto::components::sync::protocol::encryption::EncryptedData;
    use components_password_manager_s3::keystore_keys_cryptographer::KeystoreKeysCryptographer;
    use components_sync_s1::base::features::{
        SYNC_DISALLOW_IMPLICIT_PASSPHRASE, SYNC_MIGRATE_FROM_IMPLICIT_PASSPHRASE,
    };
    use components_sync_s1::base::passphrase_enums::KeyDerivationMethod;

    use super::*;
    use crate::nigori::nigori_state::tests::{new_lib, TestLib};

    /// A random source that counts up, so that the tests are repeatable.
    #[derive(Default)]
    struct CountingRandom(Cell<u8>);

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out {
                let next = self.0.get().wrapping_add(1);
                self.0.set(next);
                *byte = next;
            }
        }
    }

    /// The result that a recording callback stores: none, or the success.
    type CallbackResult = Rc<Cell<Option<bool>>>;

    /// The done callback of a trusted vault commit. It records the result.
    fn recording_callback() -> (CallbackResult, Box<dyn FnOnce(bool)>) {
        let result = Rc::new(Cell::new(None));
        let sink = result.clone();
        (result, Box::new(move |success| sink.set(Some(success))))
    }

    /// A state with a primary encryption key, so that it can encrypt.
    fn state_with_key(lib: &Rc<TestLib>) -> NigoriState<TestLib> {
        let mut state = NigoriState::new(lib.clone());
        state.cryptographer.rotate_primary_key_by_derivation(
            b"passphrase",
            &KeyDerivationParams::create_for_pbkdf2(),
        );
        state
    }

    fn observers() -> CommitObserverList<()> {
        SyncEncryptionHandlerObserverList::new()
    }

    #[test]
    fn custom_passphrase_does_not_apply_to_unknown_passphrase_type() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let commit = for_set_custom_passphrase::<TestLib, ()>(
            lib.clone(),
            clock,
            &CountingRandom::default(),
            b"passphrase",
        );
        let mut state = NigoriState::new(lib);

        assert!(!commit.try_apply(&mut state, &FeatureList::default()));
        assert_eq!(
            state.passphrase_type,
            NigoriSpecifics_PassphraseType::UNKNOWN
        );
    }

    #[test]
    fn custom_passphrase_applies_to_keystore_state_with_scrypt_salt() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let now = Time::from_time_t(1_000_000);
        clock.set_now(now);
        let commit = for_set_custom_passphrase::<TestLib, ()>(
            lib.clone(),
            clock,
            &CountingRandom::default(),
            b"passphrase",
        );
        let mut state = state_with_key(&lib);
        state.passphrase_type = NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE;
        let mut features = FeatureList::default();
        features.set_enabled(
            &SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE,
            false,
        );

        assert!(commit.try_apply(&mut state, &features));

        assert_eq!(
            state.passphrase_type,
            NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE
        );
        assert!(state.encrypt_everything);
        assert_eq!(state.custom_passphrase_time, now);
        let params = state
            .custom_passphrase_key_derivation_params
            .as_ref()
            .expect("the params are set");
        assert_eq!(params.method(), KeyDerivationMethod::Scrypt8192_8_11);
        assert_eq!(params.scrypt_salt().len(), 32);
        assert_eq!(state.cross_user_sharing_public_key, None);
    }

    #[test]
    fn custom_passphrase_replaces_cross_user_sharing_key_pair_when_enabled() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let commit = for_set_custom_passphrase::<TestLib, ()>(
            lib.clone(),
            clock,
            &CountingRandom::default(),
            b"passphrase",
        );
        let mut state = state_with_key(&lib);
        state.passphrase_type = NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE;
        let mut features = FeatureList::default();
        features.set_enabled(
            &SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE,
            true,
        );

        assert!(commit.try_apply(&mut state, &features));

        assert!(state.cross_user_sharing_public_key.is_some());
        assert_eq!(state.cross_user_sharing_key_pair_version, Some(0));
    }

    #[test]
    fn custom_passphrase_does_not_apply_with_pending_keys() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let commit = for_set_custom_passphrase::<TestLib, ()>(
            lib.clone(),
            clock,
            &CountingRandom::default(),
            b"passphrase",
        );
        let mut state = state_with_key(&lib);
        state.passphrase_type = NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE;
        state.pending_keys = Some(EncryptedData::default());

        assert!(!commit.try_apply(&mut state, &FeatureList::default()));
        assert_eq!(
            state.passphrase_type,
            NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE
        );
    }

    #[test]
    fn custom_passphrase_does_not_apply_when_a_passphrase_was_already_set() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let commit = for_set_custom_passphrase::<TestLib, ()>(
            lib.clone(),
            clock,
            &CountingRandom::default(),
            b"passphrase",
        );
        let mut state = state_with_key(&lib);
        state.passphrase_type = NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE;

        assert!(!commit.try_apply(&mut state, &FeatureList::default()));
    }

    #[test]
    fn trusted_vault_passphrase_applies_and_calls_back_with_success() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let now = Time::from_time_t(2_000_000);
        clock.set_now(now);
        let (result, done_cb) = recording_callback();
        let mut commit = for_set_trusted_vault_passphrase::<TestLib, ()>(
            lib.clone(),
            clock,
            &[1, 2, 3],
            3,
            done_cb,
        );
        let mut state = state_with_key(&lib);
        state.passphrase_type = NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE;
        let mut features = FeatureList::default();
        features.set_enabled(
            &SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE,
            false,
        );

        assert!(commit.try_apply(&mut state, &features));

        assert_eq!(
            state.passphrase_type,
            NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE
        );
        assert_eq!(state.custom_passphrase_time, Time::default());
        assert_eq!(
            state.trusted_vault_debug_info.migration_time,
            Some(time_to_proto_time(now))
        );
        assert_eq!(state.trusted_vault_debug_info.key_version, Some(3));
        assert_eq!(result.get(), None);

        commit.on_success(&state, &observers());

        assert_eq!(result.get(), Some(true));
    }

    #[test]
    fn trusted_vault_passphrase_does_not_apply_to_unknown_state_and_fails_back() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let (result, done_cb) = recording_callback();
        let mut commit =
            for_set_trusted_vault_passphrase::<TestLib, ()>(lib.clone(), clock, &[7], 0, done_cb);
        let mut state = state_with_key(&lib);

        assert!(!commit.try_apply(&mut state, &FeatureList::default()));
        assert_eq!(
            state.passphrase_type,
            NigoriSpecifics_PassphraseType::UNKNOWN
        );

        commit.on_failure(&observers());

        assert_eq!(result.get(), Some(false));
    }

    #[test]
    fn trusted_vault_passphrase_keeps_null_time_and_calls_back_once() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let (result, done_cb) = recording_callback();
        let mut commit =
            for_set_trusted_vault_passphrase::<TestLib, ()>(lib.clone(), clock, &[9], 1, done_cb);
        let mut state = state_with_key(&lib);
        state.passphrase_type = NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE;
        let mut features = FeatureList::default();
        features.set_enabled(
            &SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE,
            false,
        );
        assert!(commit.try_apply(&mut state, &features));

        commit.on_success(&state, &observers());
        assert_eq!(result.get(), Some(true));
    }

    #[test]
    #[should_panic]
    fn trusted_vault_passphrase_checks_that_the_callback_runs_once() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let (_result, done_cb) = recording_callback();
        let mut commit =
            for_set_trusted_vault_passphrase::<TestLib, ()>(lib.clone(), clock, &[9], 1, done_cb);
        let state = state_with_key(&lib);
        commit.on_failure(&observers());
        // The callback is taken: the C++ CHECK(done_cb_) fails here.
        commit.on_success(&state, &observers());
    }

    #[test]
    fn cross_user_sharing_initializer_adds_a_key_pair_once() {
        let lib = new_lib();
        let mut state = state_with_key(&lib);
        let commit =
            for_cross_user_sharing_public_private_key_initializer::<TestLib, ()>(lib.clone());

        assert!(commit.try_apply(&mut state, &FeatureList::default()));

        assert_eq!(state.cross_user_sharing_key_pair_version, Some(0));
        assert!(state.cross_user_sharing_public_key.is_some());
        assert!(!commit.try_apply(&mut state, &FeatureList::default()));
    }

    #[test]
    fn cross_user_sharing_initializer_does_not_apply_without_a_primary_key() {
        let lib = new_lib();
        let mut state = NigoriState::new(lib.clone());
        let commit =
            for_cross_user_sharing_public_private_key_initializer::<TestLib, ()>(lib.clone());

        assert!(!commit.try_apply(&mut state, &FeatureList::default()));
        assert_eq!(state.cross_user_sharing_key_pair_version, None);
    }

    #[test]
    fn implicit_passphrase_migration_to_custom_passphrase_when_encrypting_everything() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        clock.set_now(Time::from_time_t(3_000_000));
        let commit = for_implicit_passphrase_migration::<TestLib, ()>(clock);
        let mut state = state_with_key(&lib);
        state.passphrase_type = NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE;
        state.encrypt_everything = true;
        let mut features = FeatureList::default();
        features.set_enabled(&SYNC_DISALLOW_IMPLICIT_PASSPHRASE, false);
        features.set_enabled(&SYNC_MIGRATE_FROM_IMPLICIT_PASSPHRASE, true);

        assert!(commit.try_apply(&mut state, &features));

        assert_eq!(
            state.passphrase_type,
            NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE
        );
        assert_eq!(
            state.custom_passphrase_key_derivation_params,
            Some(KeyDerivationParams::create_for_pbkdf2())
        );
        assert_eq!(state.custom_passphrase_time, Time::default());
        assert_eq!(state.keystore_migration_time, Time::default());
    }

    #[test]
    fn implicit_passphrase_migration_does_not_apply_when_disabled_by_feature() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let commit = for_implicit_passphrase_migration::<TestLib, ()>(clock);
        let mut state = state_with_key(&lib);
        state.passphrase_type = NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE;
        state.encrypt_everything = true;
        let mut features = FeatureList::default();
        features.set_enabled(&SYNC_DISALLOW_IMPLICIT_PASSPHRASE, true);
        features.set_enabled(&SYNC_MIGRATE_FROM_IMPLICIT_PASSPHRASE, true);

        assert!(!commit.try_apply(&mut state, &features));
        assert_eq!(
            state.passphrase_type,
            NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE
        );
    }

    #[test]
    fn keystore_initializer_does_not_apply_to_a_known_passphrase_type() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let commit = for_keystore_initialization::<TestLib, ()>(lib.clone(), clock);
        let mut state = NigoriState::new(lib.clone());
        state.passphrase_type = NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE;
        // The C++ DCHECK needs keystore keys to be there.
        state.keystore_keys_cryptographer =
            KeystoreKeysCryptographer::from_keystore_keys(&*lib, &[vec![1; 16]]);

        assert!(!commit.try_apply(&mut state, &FeatureList::default()));
    }

    #[test]
    fn on_success_and_on_failure_of_passphrase_free_commits_send_no_callback() {
        let lib = new_lib();
        let clock = Rc::new(TestClock::default());
        let mut commit = for_keystore_initialization::<TestLib, ()>(lib, clock);
        let state = NigoriState::<TestLib>::new(new_lib());

        commit.on_success(&state, &observers());
        commit.on_failure(&observers());
    }
}
