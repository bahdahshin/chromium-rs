// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_encryption_handler.h`.
//!
//! This is the interface. `Cryptographer`, `RequiredPassphraseVerifier` and
//! `KeystoreKeysHandler` are not ported by any crate of the tree, so they are
//! associated types. Observers are called on the sync sequence. An observer
//! keeps its own state, so the calls take `&self`, and an observer that changes
//! state uses interior mutability.

use std::rc::Weak;

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo;
use components_sync_base_2::DataTypeSet;

use crate::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use crate::base::passphrase_enums::PassphraseType;

/// `SyncEncryptionHandler::Observer`.
pub trait SyncEncryptionHandlerObserver {
    /// `RequiredPassphraseVerifier`.
    type Verifier;
    /// `Cryptographer`.
    type Cryptographer: ?Sized;

    /// Called when the user must give a valid passphrase to decrypt. `verifier`
    /// checks passphrases and bootstrap tokens against the pending keys.
    fn on_passphrase_required(&self, verifier: Box<Self::Verifier>);

    /// Called when the passphrase is accepted and now encrypts the sync data. It
    /// is called last, after the other notifications of the same event.
    /// `bootstrap_token` holds the new or decrypted Nigori keys.
    fn on_passphrase_accepted(&self, bootstrap_token: &CustomPassphraseBootstrapToken);

    /// Called when the decryption keys for `TRUSTED_VAULT_PASSPHRASE` are needed
    /// to decrypt the pending Nigori keys.
    fn on_trusted_vault_key_required(&self);

    /// Called when the keys given to `add_trusted_vault_decryption_keys` were
    /// accepted, and no keys are pending.
    fn on_trusted_vault_key_accepted(&self);

    /// Called when the decryption keys for `KEYSTORE_PASSPHRASE` are needed.
    fn on_keystore_keys_required(&self);

    /// Called when the keystore keys were accepted, and no keys are pending.
    fn on_keystore_keys_accepted(&self);

    /// Called when the encrypted types or the encrypt-everything flag changed.
    /// The encryption itself may not be complete yet.
    fn on_encrypted_types_changed(&self, encrypted_types: DataTypeSet, encrypt_everything: bool);

    /// Called when the cryptographer was updated, or the pending keys changed.
    fn on_cryptographer_state_changed(
        &self,
        cryptographer: &Self::Cryptographer,
        has_pending_keys: bool,
    );

    /// Called when the passphrase type changed. `passphrase_time` is the time
    /// the passphrase was set, and is unset for a keystore passphrase or for a
    /// passphrase that was set before the time was recorded.
    fn on_passphrase_type_changed(&self, passphrase_type: PassphraseType, passphrase_time: Time);
}

/// A non-owning reference to an observer. The handler does not keep the
/// observer alive, as the C++ raw pointer does not.
pub type SyncEncryptionHandlerObserverRef<V, C> =
    Weak<dyn SyncEncryptionHandlerObserver<Verifier = V, Cryptographer = C>>;

/// `SyncEncryptionHandler`.
pub trait SyncEncryptionHandler {
    /// `RequiredPassphraseVerifier`.
    type Verifier;
    /// `Cryptographer`.
    type Cryptographer: ?Sized;
    /// `KeystoreKeysHandler`.
    type KeystoreKeysHandler: ?Sized;

    /// `AddObserver`.
    fn add_observer(
        &mut self,
        observer: SyncEncryptionHandlerObserverRef<Self::Verifier, Self::Cryptographer>,
    );

    /// `RemoveObserver`: removes the observer that was added, by identity.
    fn remove_observer(
        &mut self,
        observer: &SyncEncryptionHandlerObserverRef<Self::Verifier, Self::Cryptographer>,
    );

    /// `NotifyInitialStateToObservers`.
    fn notify_initial_state_to_observers(&mut self);

    /// `GetEncryptedTypes`.
    fn get_encrypted_types(&mut self) -> DataTypeSet;

    /// `GetCryptographer`.
    fn get_cryptographer(&mut self) -> &Self::Cryptographer;

    /// `GetPassphraseType`.
    fn get_passphrase_type(&mut self) -> PassphraseType;

    /// `SetEncryptionPassphrase`: re-encrypts the data with `passphrase`, which
    /// must not be empty. If an explicit passphrase was set before, later
    /// requests to set one are dropped.
    fn set_encryption_passphrase(&mut self, passphrase: &str);

    /// `SetTrustedVaultEncryptionPassphrase`: moves the Nigori state from
    /// `KEYSTORE_PASSPHRASE` to `TRUSTED_VAULT_PASSPHRASE` with `key` and
    /// `version`. `done_cb` is called with `true` once committed, and with
    /// `false` when the change is ignored. `key` must not be empty, and
    /// `version` must not be negative.
    fn set_trusted_vault_encryption_passphrase(
        &mut self,
        key: &[u8],
        version: i32,
        done_cb: Box<dyn FnOnce(bool)>,
    );

    /// `SetDecryptionPassphrase`: gives the key for the existing data. It is an
    /// error to call this when no keys are pending.
    fn set_decryption_passphrase(&mut self, passphrase: &str);

    /// `SetDecryptionBootstrapToken`.
    fn set_decryption_bootstrap_token(&mut self, bootstrap_token: &CustomPassphraseBootstrapToken);

    /// `AddTrustedVaultDecryptionKeys`: new keys that may decrypt the pending
    /// Nigori keys.
    fn add_trusted_vault_decryption_keys(&mut self, keys: &[Vec<u8>]);

    /// `GetKeystoreMigrationTime`: the time when the Nigori was migrated to the
    /// keystore, or when it was initialized if that was after the migration.
    /// The null time when the migration is not complete.
    fn get_keystore_migration_time(&mut self) -> Time;

    /// `GetKeystoreKeysHandler`.
    fn get_keystore_keys_handler(&mut self) -> &mut Self::KeystoreKeysHandler;

    /// `GetTrustedVaultDebugInfo`.
    fn get_trusted_vault_debug_info(&mut self) -> &NigoriSpecifics_TrustedVaultDebugInfo;
}
