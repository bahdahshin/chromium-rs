// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge where a trusted vault passphrase cannot be
//! set locally: from a custom passphrase, and while keys are pending.

use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{nigori_entity, Event, Fixture};
use super::utils::{
    build_custom_passphrase_nigori_specifics, build_keystore_nigori_specifics,
    keystore_key_params_for_testing, pbkdf2_passphrase_key_params,
};
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;

/// `ShouldFailToSetTrustedVaultEncryptionPassphraseFromCustom`: a custom
/// passphrase cannot be replaced by a trusted vault passphrase.
#[test]
fn should_fail_to_set_trusted_vault_encryption_passphrase_from_custom() {
    let mut f = Fixture::new();
    const KEY_VERSION: i32 = 1;
    let raw = f.raw_keystore_key.clone();
    let custom = pbkdf2_passphrase_key_params("custom_passphrase");
    let specifics = build_custom_passphrase_nigori_specifics(&custom, None);

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().notify_initial_state_to_observers();

    // Decrypt it to clear the pending keys.
    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_passphrase(&custom.password);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseAccepted(_))),
        1
    );
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::CustomPassphrase
    );
    assert!(!f.bridge().has_pending_keys_for_testing());

    f.processor.puts.borrow_mut().clear();
    f.observer.events.borrow_mut().clear();
    let done = f.observer.done_callback();
    let key = f.trusted_vault_key.clone();
    f.bridge()
        .set_trusted_vault_encryption_passphrase(&key, KEY_VERSION, done);
    assert!(f.processor.puts.borrow().is_empty());
    assert_eq!(f.observer.count(&Event::Done(false)), 1);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::CustomPassphrase
    );
}

/// `ShouldFailToSetTrustedVaultEncryptionPassphraseIfPendingKeysPresent`: with
/// pending keystore keys, the trusted vault passphrase is refused and nothing
/// changes.
#[test]
fn should_fail_to_set_trusted_vault_encryption_passphrase_if_pending_keys_present() {
    let mut f = Fixture::new();
    const KEY_VERSION: i32 = 1;
    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    // Merge keystore Nigori specifics without setting the keystore keys first.
    let specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &CrossUserSharingKeys::create_empty(),
    );
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(f.bridge().has_pending_keys_for_testing());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );

    f.processor.puts.borrow_mut().clear();
    f.observer.events.borrow_mut().clear();
    let done = f.observer.done_callback();
    let key = f.trusted_vault_key.clone();
    f.bridge()
        .set_trusted_vault_encryption_passphrase(&key, KEY_VERSION, done);
    // The bridge still has pending keys, and the passphrase type is unchanged.
    assert!(f.processor.puts.borrow().is_empty());
    assert_eq!(f.observer.count(&Event::Done(false)), 1);
    assert!(f.bridge().has_pending_keys_for_testing());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );
}
