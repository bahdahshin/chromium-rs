// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The keystore and trusted vault tests of the nigori bridge that follow the
//! pending keys tests: the corrupted and the missing keystore decryptor.

use chromium_base::time::Time;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{
    can_decrypt_with, has_primary_key_derived_from, make_bootstrap_token, make_nigori, nigori_of,
};
use super::utils::{
    build_keystore_nigori_specifics, build_trusted_vault_nigori_specifics,
    keystore_key_params_for_testing, pbkdf2_passphrase_key_params, scrypt_passphrase_key_params,
    trusted_vault_key_params_for_testing, KeyParams,
};
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;
use components_sync_s4::nigori::nigori_key_bag::Nigori;

/// `GetCustomPassphraseKeyParams()` of the parameterized fixture.
fn custom_passphrase_key_params(scrypt: bool) -> KeyParams {
    if scrypt {
        scrypt_passphrase_key_params("passphrase")
    } else {
        pbkdf2_passphrase_key_params("passphrase")
    }
}

/// `ShouldNotAcceptBootstrapTokenForKeystoreNigori`: the bootstrap token of the
/// passphrase does not unlock a keystore Nigori, also after a restart.
fn should_not_accept_bootstrap_token_for_keystore_nigori(scrypt: bool) {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let keystore = keystore_key_params_for_testing(&raw);
    let passphrase = custom_passphrase_key_params(scrypt);
    // Build a keystore Nigori whose `encryption_keybag` is encrypted with
    // `passphrase`, while `keystore_decryptor_token` is encrypted with an
    // unknown key, so keystore decryption does not succeed.
    let unknown = keystore_key_params_for_testing(&[0x11u8; 32]);
    let specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&passphrase),
        &passphrase,
        &unknown,
        &CrossUserSharingKeys::create_empty(),
    );

    assert!(f.bridge().set_keystore_keys(&[raw]));
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(f.bridge().has_pending_keys_for_testing());
    assert_eq!(f.observer.count(&Event::PassphraseRequired), 0);
    assert_eq!(f.observer.count(&Event::KeystoreKeysRequired), 1);

    // Attempting to unlock via bootstrap token must be rejected.
    f.observer.events.borrow_mut().clear();
    let token = make_bootstrap_token(&lib, &passphrase);
    f.bridge().set_decryption_bootstrap_token(&token);
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseAccepted(_))),
        0
    );
    assert_eq!(f.observer.count(&Event::KeystoreKeysRequired), 1);
    assert!(f.bridge().has_pending_keys_for_testing());
    assert!(!f.cryptographer().can_encrypt());

    // Restarting the bridge must not trigger any local commit or re-encrypt
    // the key into `keystore_decryptor_token`.
    f.processor.puts.borrow_mut().clear();
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    assert!(f.processor.puts.borrow().is_empty());
    assert!(f.bridge().has_pending_keys_for_testing());
    assert!(!f.cryptographer().can_encrypt());
    let debugging = f.bridge().get_data_for_debugging();
    let key_name = debugging
        .as_deref()
        .and_then(nigori_of)
        .and_then(|nigori| nigori.keystore_decryptor_token.as_ref())
        .and_then(|token| token.key_name.clone())
        .unwrap_or_default();
    let keystore_key_name = make_nigori(&lib, &keystore)
        .map(|n| n.get_key_name())
        .unwrap_or_default();
    assert_ne!(key_name, keystore_key_name);
}

#[test]
fn should_not_accept_bootstrap_token_for_keystore_nigori_pbkdf2() {
    should_not_accept_bootstrap_token_for_keystore_nigori(false);
}

#[test]
fn should_not_accept_bootstrap_token_for_keystore_nigori_scrypt() {
    should_not_accept_bootstrap_token_for_keystore_nigori(true);
}

/// `ShouldIgnorePassphraseAndBootstrapTokenInTrustedVaultMode`: in trusted vault
/// mode, neither a passphrase nor a bootstrap token unlocks the pending keys.
#[test]
fn should_ignore_passphrase_and_bootstrap_token_in_trusted_vault_mode() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let trusted_vault = trusted_vault_key_params_for_testing(&trusted_vault_raw);
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );

    assert!(f.bridge().set_keystore_keys(&[raw]));
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(f.bridge().has_pending_keys_for_testing());
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 1);

    f.observer.events.borrow_mut().clear();
    f.bridge()
        .set_decryption_passphrase(&trusted_vault.password);
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseAccepted(_))),
        0
    );
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 1);
    assert!(f.bridge().has_pending_keys_for_testing());
    assert!(!f.cryptographer().can_encrypt());

    f.observer.events.borrow_mut().clear();
    let token = make_bootstrap_token(&f.lib, &trusted_vault);
    f.bridge().set_decryption_bootstrap_token(&token);
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 1);
    assert!(f.bridge().has_pending_keys_for_testing());
    assert!(!f.cryptographer().can_encrypt());
}

/// `ShouldDecryptKeystoreNigoriWithCorruptedKeystoreDecryptor`: the key bag is
/// decryptable with the keystore keys, so the corrupted decryptor token does
/// not matter.
#[test]
fn should_decrypt_keystore_nigori_with_corrupted_keystore_decryptor() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let keystore = keystore_key_params_for_testing(&raw);
    // `keystore_decryptor_token` will be undecryptable.
    let specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &pbkdf2_passphrase_key_params("wrong_key"),
        &CrossUserSharingKeys::create_empty(),
    );

    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.observer.events.borrow_mut().clear();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert_eq!(f.observer.count(&Event::KeystoreKeysAccepted), 1);
    assert!(can_decrypt_with(f.cryptographer(), &lib, &keystore));
    assert!(!f.bridge().need_keystore_key());
}

/// `ShouldDecryptKeystoreNigoriWithoutKeystoreDecryptorToken`: without the
/// decryptor token, the keystore keys are what unlocks the Nigori.
#[test]
fn should_decrypt_keystore_nigori_without_keystore_decryptor_token() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let keystore = keystore_key_params_for_testing(&raw);
    let mut specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &CrossUserSharingKeys::create_empty(),
    );
    specifics.keystore_decryptor_token = None;

    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert_eq!(f.observer.count(&Event::PassphraseRequired), 0);
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 1);
    assert_eq!(f.observer.count(&Event::KeystoreKeysRequired), 1);
    assert!(f.bridge().need_keystore_key());
    assert!(f.bridge().get_data_for_debugging().is_some());

    f.observer.events.borrow_mut().clear();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert_eq!(f.observer.count(&Event::KeystoreKeysAccepted), 1);
    assert!(can_decrypt_with(f.cryptographer(), &lib, &keystore));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &keystore
    ));
    assert!(!f.bridge().need_keystore_key());
}
