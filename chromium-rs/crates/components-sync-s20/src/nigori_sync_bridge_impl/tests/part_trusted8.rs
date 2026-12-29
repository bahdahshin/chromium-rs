// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge for remote transitions from the trusted vault
//! passphrase to a custom passphrase.

use components_sync_base_2::data_type::encryptable_user_types;
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{
    can_decrypt_with, has_bootstrap_token_key_derived_from, has_custom_passphrase_nigori,
    has_primary_key_derived_from,
};
use super::utils::{
    build_custom_passphrase_nigori_specifics, build_trusted_vault_nigori_specifics,
    pbkdf2_passphrase_key_params, trusted_vault_key_params_for_testing,
};
use chromium_base::time::Time;

/// `ShouldProcessRemoteTransitionFromTrustedVaultToCustomPassphrase`: a remote
/// transition to a custom passphrase is processed, and the pending keys are
/// resolved once the passphrase is provided.
#[test]
fn should_process_remote_transition_from_trusted_vault_to_custom_passphrase() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let trusted_vault = trusted_vault_key_params_for_testing(&trusted_vault_raw);
    let custom = pbkdf2_passphrase_key_params("custom_passphrase");
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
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

    let new_specifics = build_custom_passphrase_nigori_specifics(&custom, Some(&trusted_vault));
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(new_specifics)))
        .is_none());
    assert_eq!(
        f.observer.count(&Event::EncryptedTypesChanged(
            encryptable_user_types(),
            true
        )),
        1
    );
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 1);
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseTypeChanged(PassphraseType::CustomPassphrase, t) if !t.is_null()
        )),
        1
    );
    assert!(f.bridge().has_pending_keys_for_testing());

    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_passphrase(&custom.password);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseAccepted(token)
                if has_bootstrap_token_key_derived_from(token, &lib, &custom)
        )),
        1
    );
    assert!(can_decrypt_with(f.cryptographer(), &lib, &trusted_vault));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &custom));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &custom
    ));
}

/// `ShouldFailOnInvalidRemoteTransitionFromTrustedVaultToCustomPassphrase`: a
/// custom passphrase update that does not contain the trusted vault key is only
/// detected once the passphrase is provided, and then it is a model error.
#[test]
fn should_fail_on_invalid_remote_transition_from_trusted_vault_to_custom_passphrase() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let custom = pbkdf2_passphrase_key_params("custom_passphrase");
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().notify_initial_state_to_observers();
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&trusted_vault_raw));
    assert!(!f.bridge().has_pending_keys_for_testing());

    // Mimic an intermediate remote trusted vault update that is decrypted inline
    // before the transition to the custom passphrase.
    let inline = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(inline)))
        .is_none());
    assert!(!f.bridge().has_pending_keys_for_testing());

    // The trusted vault key is not part of the new keybag.
    let new_specifics = build_custom_passphrase_nigori_specifics(&custom, None);
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(new_specifics)))
        .is_none());
    // The bridge doesn't know whether the update is valid until decryption, so
    // it is processed as a normal update.
    assert_eq!(
        f.observer.count(&Event::EncryptedTypesChanged(
            encryptable_user_types(),
            true
        )),
        1
    );
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 1);
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseTypeChanged(PassphraseType::CustomPassphrase, t) if !t.is_null()
        )),
        1
    );
    assert!(f.bridge().has_pending_keys_for_testing());

    // Once the decryption passphrase is provided, the bridge reports an error.
    f.processor.reported.borrow_mut().clear();
    f.bridge().set_decryption_passphrase(&custom.password);
    assert_eq!(f.processor.reported.borrow().len(), 1);
}
