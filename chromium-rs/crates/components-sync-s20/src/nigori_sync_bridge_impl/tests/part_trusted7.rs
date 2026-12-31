// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge for remote transitions out of the trusted
//! vault passphrase.

use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::has_custom_passphrase_nigori;
use super::utils::{
    build_keystore_nigori_specifics, build_trusted_vault_nigori_specifics,
    keystore_key_params_for_testing, pbkdf2_passphrase_key_params,
    trusted_vault_key_params_for_testing,
};
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;

/// `ShouldFailOnRemoteTransitionFromTrustedVaultToKeystore`: a remote transition
/// from trusted vault to keystore is a model error.
#[test]
fn should_fail_on_remote_transition_from_trusted_vault_to_keystore() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let trusted_vault = trusted_vault_key_params_for_testing(&trusted_vault_raw);
    let keystore = keystore_key_params_for_testing(&raw);
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        chromium_base::time::Time::UNIX_EPOCH,
    );

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().notify_initial_state_to_observers();
    assert!(f.bridge().has_pending_keys_for_testing());
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&trusted_vault_raw));
    assert!(!f.bridge().has_pending_keys_for_testing());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );
    assert!(!has_custom_passphrase_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));

    let keystore_specifics = build_keystore_nigori_specifics(
        &[trusted_vault.clone(), keystore.clone()],
        &keystore,
        &keystore,
        &CrossUserSharingKeys::create_empty(),
    );
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(keystore_specifics)))
        .is_some());
}

/// `ShouldNotifyKeystoreKeysAcceptedUponRemoteFullKeystoreMigration`: a remote
/// update that re-encrypts the keystore decryptor token with a known key makes
/// the pending keystore keys accepted.
#[test]
fn should_notify_keystore_keys_accepted_upon_remote_full_keystore_migration() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let passphrase = pbkdf2_passphrase_key_params("passphrase");
    let keystore = keystore_key_params_for_testing(&raw);
    let wrong = keystore_key_params_for_testing(&[0x11u8; 32]);

    // Start in the half-migrated state: KEYSTORE_PASSPHRASE but pending keys.
    // The keybag is encrypted with the implicit passphrase, and the token is
    // encrypted with an unknown (e.g. rotated) keystore key.
    let initial = build_keystore_nigori_specifics(
        &[keystore.clone(), passphrase.clone()],
        &passphrase,
        &wrong,
        &CrossUserSharingKeys::create_empty(),
    );
    assert!(f.bridge().set_keystore_keys(&[raw]));
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(initial)))
        .is_none());
    assert_eq!(f.observer.count(&Event::KeystoreKeysRequired), 1);
    assert!(f.bridge().has_pending_keys_for_testing());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );

    // Remote update with full keystore migration: the token is now encrypted
    // with a known keystore key, and the keybag is decryptable with it.
    let migrated = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &CrossUserSharingKeys::create_empty(),
    );
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(migrated)))
        .is_none());
    assert_eq!(f.observer.count(&Event::KeystoreKeysAccepted), 1);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert!(!f.bridge().has_pending_keys_for_testing());
}
