// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge for a trusted vault passphrase after a
//! restart, and for the decryption keys of the trusted vault cryptographer.

use chromium_base::time::Time;
use components_sync_base_2::data_type::always_encrypted_user_types;
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{Event, Fixture};
use super::matchers::{can_decrypt_with, has_custom_passphrase_nigori};
use super::utils::{
    build_custom_passphrase_nigori_specifics, build_trusted_vault_nigori_specifics,
    pbkdf2_passphrase_key_params, trusted_vault_key_params_for_testing,
};

/// `ShouldFailOnInvalidRemoteTransitionFromTrustedVaultAfterRestart`: an invalid
/// custom passphrase update received before a restart still reports an error
/// once the passphrase is provided after the restart.
#[test]
fn should_fail_on_invalid_remote_transition_from_trusted_vault_after_restart() {
    let mut f = Fixture::new();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let custom = pbkdf2_passphrase_key_params("custom_passphrase");

    // Perform the initial sync with the trusted vault passphrase.
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );
    assert!(f.perform_initial_sync_with_nigori(specifics));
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

    // Mimic an invalid remote update with a custom passphrase that doesn't
    // contain the trusted vault key. The bridge doesn't know whether the update
    // is valid until decryption, so it is processed as a normal update.
    let new_specifics = build_custom_passphrase_nigori_specifics(&custom, None);
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(super::fixture::nigori_entity(new_specifics)))
        .is_none());

    // Mimic the browser restart.
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);

    // Once the decryption passphrase is provided, the bridge reports an error.
    f.processor.reported.borrow_mut().clear();
    f.bridge().set_decryption_passphrase(&custom.password);
    assert_eq!(f.processor.reported.borrow().len(), 1);
}

/// `ShouldNotAddDecryptionKeysToTrustedVaultCryptographer`: only the keys that
/// are in the Nigori keybag are added to the cryptographer.
#[test]
fn should_not_add_decryption_keys_to_trusted_vault_cryptographer() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let key1 = f.trusted_vault_key.clone();
    let key2 = vec![3u8, 4, 5, 6];
    let specifics =
        build_trusted_vault_nigori_specifics(std::slice::from_ref(&key1), Time::UNIX_EPOCH);

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(super::fixture::nigori_entity(specifics)))
        .is_none());
    f.bridge().notify_initial_state_to_observers();
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );
    assert!(f.bridge().has_pending_keys_for_testing());

    // Note that `key2` is not part of the Nigori specifics.
    f.bridge()
        .add_trusted_vault_decryption_keys(&[key1.clone(), key2.clone()]);
    assert!(!f.bridge().has_pending_keys_for_testing());
    let cryptographer = f.bridge().get_cryptographer_impl_for_testing();
    assert!(can_decrypt_with(
        cryptographer,
        &lib,
        &trusted_vault_key_params_for_testing(&key1)
    ));
    assert!(!can_decrypt_with(
        cryptographer,
        &lib,
        &trusted_vault_key_params_for_testing(&key2)
    ));
    assert_eq!(cryptographer.key_bag_size_for_testing(), 1);
}

/// `ShouldRestoreTrustedVaultNigori`: after a restart, the observers are told
/// the restored trusted vault state, without any key request.
#[test]
fn should_restore_trusted_vault_nigori() {
    let mut f = Fixture::new();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );
    assert!(f.perform_initial_sync_with_nigori(specifics));
    // Ensure the data is decryptable, which should be reflected in the persisted
    // state (the key shouldn't be required again after a restart).
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&trusted_vault_raw));
    assert!(!f.bridge().has_pending_keys_for_testing());

    // Mimic the browser restart.
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);

    f.observer.events.borrow_mut().clear();
    f.bridge().notify_initial_state_to_observers();
    assert!(!f.bridge().has_pending_keys_for_testing());
    assert_eq!(
        f.observer.count(&Event::EncryptedTypesChanged(
            always_encrypted_user_types(),
            false
        )),
        1
    );
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseTypeChanged(PassphraseType::TrustedVaultPassphrase, _)
        )),
        1
    );
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 0);

    // The debug info was restored.
    assert!(f
        .bridge()
        .get_trusted_vault_debug_info()
        .migration_time
        .is_some());
    assert!(f
        .bridge()
        .get_trusted_vault_debug_info()
        .key_version
        .is_some());
}
