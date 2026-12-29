// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge that replace the cross-user sharing key pair
//! when the trusted vault passphrase is set locally.

use chromium_base::feature::FeatureList;
use components_sync_s1::base::features::SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE;
use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;

use super::fixture::{Event, Fixture};
use super::matchers::{
    has_public_key_version, has_public_key_version_and_value, has_trusted_vault_passphrase_nigori,
};

/// Returns the x25519 public key of the last `Put()` of the processor.
fn last_put_public_key(f: &Fixture) -> Vec<u8> {
    let puts = f.processor.puts.borrow();
    super::part_cross_user::x25519_public_key_of(puts.last())
}

/// `ShouldReplaceCrossUserSharingKeyPairWhenSetTrustedVaultPassphrase`: a local
/// trusted vault passphrase replaces the cross-user sharing key pair.
#[test]
fn should_replace_cross_user_sharing_key_pair_when_set_trusted_vault_passphrase() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    const KEY_VERSION: i32 = 1;
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    assert!(has_public_key_version(
        f.bridge().get_data_for_debugging().as_deref(),
        0
    ));
    let initial_public_key = super::part_cross_user::x25519_public_key_of(
        f.bridge().get_data_for_debugging().as_deref(),
    );
    assert!(!initial_public_key.is_empty());

    let sender = CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&*lib);
    let plaintext = b"test_message".to_vec();
    let encrypted_to_initial_key = sender
        .hpke_auth_encrypt(&*lib, &plaintext, &initial_public_key, &[])
        .expect("encryption to the initial key succeeds");
    let sender_public_key = sender.get_raw_public_key(&*lib);
    assert!(f
        .cryptographer()
        .auth_decrypt_for_cross_user_sharing(&encrypted_to_initial_key, &sender_public_key, 0)
        .is_some());

    // Transition to the trusted vault passphrase and capture the new public key.
    f.processor.puts.borrow_mut().clear();
    let key = f.trusted_vault_key.clone();
    let done = f.observer.done_callback();
    f.bridge()
        .set_trusted_vault_encryption_passphrase(&key, KEY_VERSION, done);
    let replaced_public_key = last_put_public_key(&f);
    assert!(!replaced_public_key.is_empty());
    assert_ne!(replaced_public_key, initial_public_key);
    assert!(has_trusted_vault_passphrase_nigori(
        f.processor.puts.borrow().last()
    ));
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_trusted_vault_passphrase_nigori(Some(e))
                && has_public_key_version(Some(e), 0))
            .count(),
        1
    );

    // Complete the commit and verify the new key pair is the only active one.
    f.observer.events.borrow_mut().clear();
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    assert_eq!(f.observer.count(&Event::Done(true)), 1);
    let debugging = f.bridge().get_data_for_debugging();
    assert!(has_trusted_vault_passphrase_nigori(debugging.as_deref()));
    assert!(has_public_key_version_and_value(
        debugging.as_deref(),
        0,
        &replaced_public_key
    ));
    assert_eq!(
        f.bridge()
            .get_cryptographer_impl_for_testing()
            .cross_user_sharing_key_pair_size_for_metrics(),
        1
    );
    assert_eq!(
        f.bridge()
            .get_cryptographer_impl_for_testing()
            .get_cross_user_sharing_key_pair(0)
            .get_raw_public_key(&*lib)
            .as_slice(),
        replaced_public_key.as_slice()
    );

    // Ciphertext sealed to the initial key must fail decryption, while ciphertext
    // sealed to the new key must decrypt.
    assert_eq!(
        f.cryptographer().auth_decrypt_for_cross_user_sharing(
            &encrypted_to_initial_key,
            &sender_public_key,
            0
        ),
        None
    );
    let encrypted_to_replaced_key = sender
        .hpke_auth_encrypt(&*lib, &plaintext, &replaced_public_key, &[])
        .expect("encryption to the replaced key succeeds");
    assert_eq!(
        f.cryptographer().auth_decrypt_for_cross_user_sharing(
            &encrypted_to_replaced_key,
            &sender_public_key,
            0
        ),
        Some(plaintext)
    );
}

/// `ShouldNotReplaceCrossUserSharingKeyPairWhenSetTrustedVaultPassphraseIfDisabled`:
/// with the feature disabled, the trusted vault passphrase keeps the key pair.
#[test]
fn should_not_replace_cross_user_sharing_key_pair_when_set_trusted_vault_passphrase_if_disabled() {
    let mut features = FeatureList::default();
    features.set_enabled(
        &SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE,
        false,
    );
    let mut f = Fixture::with_features(features);
    const KEY_VERSION: i32 = 1;
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let initial_public_key = super::part_cross_user::x25519_public_key_of(
        f.bridge().get_data_for_debugging().as_deref(),
    );
    assert!(!initial_public_key.is_empty());

    f.processor.puts.borrow_mut().clear();
    let key = f.trusted_vault_key.clone();
    let done = f.observer.done_callback();
    f.bridge()
        .set_trusted_vault_encryption_passphrase(&key, KEY_VERSION, done);
    assert!(has_trusted_vault_passphrase_nigori(
        f.processor.puts.borrow().last()
    ));
    assert_eq!(last_put_public_key(&f), initial_public_key);
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    assert_eq!(f.observer.count(&Event::Done(true)), 1);
    assert!(has_public_key_version_and_value(
        f.bridge().get_data_for_debugging().as_deref(),
        0,
        &initial_public_key
    ));
}
