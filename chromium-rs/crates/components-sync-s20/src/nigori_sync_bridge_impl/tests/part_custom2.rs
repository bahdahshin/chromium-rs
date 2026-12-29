// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The custom passphrase tests of the nigori bridge: restarts with a custom
//! passphrase Nigori, and setting a passphrase locally.

use components_sync_base_2::data_type::encryptable_user_types;
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{
    can_decrypt_with, has_bootstrap_token_key_derived_from, has_custom_passphrase_nigori,
    has_primary_key_derived_from, is_valid_custom_passphrase_bootstrap_token,
};
use super::utils::{
    build_custom_passphrase_nigori_specifics, pbkdf2_passphrase_key_params,
    scrypt_passphrase_key_params, KeyParams,
};

/// `GetCustomPassphraseKeyParams()` of the parameterized fixture.
fn passphrase_params(scrypt: bool) -> KeyParams {
    if scrypt {
        scrypt_passphrase_key_params("passphrase")
    } else {
        pbkdf2_passphrase_key_params("passphrase")
    }
}

/// `ShouldRestoreNotDecryptedCustomPassphraseNigori`: after a restart, the
/// custom passphrase Nigori waits for the passphrase.
fn should_restore_not_decrypted_custom_passphrase_nigori(scrypt: bool) {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let passphrase = passphrase_params(scrypt);
    let specifics = build_custom_passphrase_nigori_specifics(&passphrase, None);

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::CustomPassphrase
    );
    assert!(!f.cryptographer().can_encrypt());

    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_passphrase(&passphrase.password);
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseAccepted(t) if has_bootstrap_token_key_derived_from(t, &lib, &passphrase)
        )),
        1
    );
    assert!(f.cryptographer().can_encrypt());
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &passphrase
    ));
}

#[test]
fn should_restore_not_decrypted_custom_passphrase_nigori_pbkdf2() {
    should_restore_not_decrypted_custom_passphrase_nigori(false);
}

#[test]
fn should_restore_not_decrypted_custom_passphrase_nigori_scrypt() {
    should_restore_not_decrypted_custom_passphrase_nigori(true);
}

/// `ShouldRestoreDecryptedCustomPassphraseNigori`: a decrypted custom
/// passphrase Nigori is decrypted again after a restart.
fn should_restore_decrypted_custom_passphrase_nigori(scrypt: bool) {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let passphrase = passphrase_params(scrypt);
    let specifics = build_custom_passphrase_nigori_specifics(&passphrase, None);

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().set_decryption_passphrase(&passphrase.password);
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    assert!(f.cryptographer().can_encrypt());
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &passphrase
    ));
}

#[test]
fn should_restore_decrypted_custom_passphrase_nigori_pbkdf2() {
    should_restore_decrypted_custom_passphrase_nigori(false);
}

#[test]
fn should_restore_decrypted_custom_passphrase_nigori_scrypt() {
    should_restore_decrypted_custom_passphrase_nigori(true);
}

/// `ShouldPutAndNotifyObserversWhenSetEncryptionPassphrase`: setting a custom
/// passphrase puts the custom Nigori, and after the commit the observers are
/// told in order, and the cryptographer encrypts with the passphrase.
#[test]
fn should_put_and_notify_observers_when_set_encryption_passphrase() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let custom_passphrase = "passphrase";
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(
            chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics::default(
            )
        )))
        .is_none());
    assert!(!has_custom_passphrase_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());

    // Calling SetEncryptionPassphrase() triggers a commit cycle but doesn't
    // immediately expose the new state, until the commit completes.
    f.processor.puts.borrow_mut().clear();
    f.bridge().set_encryption_passphrase(custom_passphrase);
    let puts_custom = f
        .processor
        .puts
        .borrow()
        .iter()
        .filter(|e| has_custom_passphrase_nigori(Some(e)))
        .count();
    assert_eq!(puts_custom, 1);
    assert!(has_custom_passphrase_nigori(
        f.bridge().get_data_for_commit().as_deref()
    ));

    // Mimic commit completion.
    f.observer.events.borrow_mut().clear();
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    let sequence: Vec<Event> = f
        .observer
        .events
        .borrow()
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::PassphraseTypeChanged(..)
                    | Event::CryptographerStateChanged(_)
                    | Event::EncryptedTypesChanged(..)
                    | Event::PassphraseAccepted(_)
            )
        })
        .cloned()
        .collect();
    assert_eq!(sequence.len(), 4);
    match &sequence[0] {
        Event::PassphraseTypeChanged(passphrase_type, time) => {
            assert_eq!(*passphrase_type, PassphraseType::CustomPassphrase);
            assert!(!time.is_null());
        }
        other => panic!("unexpected event {other:?}"),
    }
    assert_eq!(sequence[1], Event::CryptographerStateChanged(false));
    assert_eq!(
        sequence[2],
        Event::EncryptedTypesChanged(encryptable_user_types(), true)
    );
    match &sequence[3] {
        Event::PassphraseAccepted(token) => {
            assert!(is_valid_custom_passphrase_bootstrap_token(token));
        }
        other => panic!("unexpected event {other:?}"),
    }

    assert!(has_custom_passphrase_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    let passphrase_key_params = KeyParams {
        derivation_params: f
            .bridge()
            .get_custom_passphrase_key_derivation_params_for_testing(),
        password: custom_passphrase.to_string(),
    };
    assert!(can_decrypt_with(
        f.cryptographer(),
        &lib,
        &passphrase_key_params
    ));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &passphrase_key_params
    ));
}
