// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge that replace the cross-user sharing key pair
//! when the passphrase is set locally.

use chromium_base::feature::FeatureList;
use components_sync_s1::base::features::SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE;
use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;

use super::fixture::Fixture;
use super::matchers::{has_custom_passphrase_nigori, has_public_key_version, nigori_of};

/// Returns the x25519 public key of the given entity's Nigori.
pub(super) fn x25519_public_key_of(
    entity: Option<&components_sync_s5::entity_data::EntityData>,
) -> Vec<u8> {
    nigori_of(entity.unwrap_or_else(|| panic!("the Nigori entity is missing")))
        .and_then(|n| n.cross_user_sharing_public_key.as_ref())
        .and_then(|k| k.x25519_public_key.clone())
        .unwrap_or_default()
}

/// Returns the x25519 public key of the last `Put()` of the processor.
fn last_put_public_key(f: &Fixture) -> Vec<u8> {
    let puts = f.processor.puts.borrow();
    x25519_public_key_of(puts.last())
}

/// `ShouldReplaceCrossUserSharingKeyPairWhenSetEncryptionPassphrase`: a local
/// custom passphrase replaces the cross-user sharing key pair, so that only the
/// new key pair remains active.
#[test]
fn should_replace_cross_user_sharing_key_pair_when_set_encryption_passphrase() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    assert!(has_public_key_version(
        f.bridge().get_data_for_debugging().as_deref(),
        0
    ));
    let initial_public_key = x25519_public_key_of(f.bridge().get_data_for_debugging().as_deref());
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

    // Set a custom passphrase and verify that the committed Nigori replaces the
    // public key at version 0.
    f.processor.puts.borrow_mut().clear();
    f.bridge().set_encryption_passphrase("custom_passphrase");
    let replaced_public_key = last_put_public_key(&f);
    assert!(!replaced_public_key.is_empty());
    assert_ne!(replaced_public_key, initial_public_key);
    assert!(has_custom_passphrase_nigori(
        f.processor.puts.borrow().last()
    ));
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_custom_passphrase_nigori(Some(e)) && has_public_key_version(Some(e), 0))
            .count(),
        1
    );

    // Complete the commit and confirm only the new key pair remains active.
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    let debugging = f.bridge().get_data_for_debugging();
    assert!(has_custom_passphrase_nigori(debugging.as_deref()));
    assert!(has_public_key_version(debugging.as_deref(), 0));
    assert_eq!(
        x25519_public_key_of(debugging.as_deref()),
        replaced_public_key
    );
    assert_eq!(
        f.bridge()
            .get_cryptographer_impl_for_testing()
            .cross_user_sharing_key_pair_size_for_metrics(),
        1
    );

    // The cryptographer holds the new key pair at version 0.
    assert_eq!(
        f.bridge()
            .get_cryptographer_impl_for_testing()
            .get_cross_user_sharing_key_pair(0)
            .get_raw_public_key(&*lib)
            .as_slice(),
        replaced_public_key.as_slice()
    );
    // Ciphertext sealed to the keystore-era key must fail decryption, while
    // ciphertext sealed to the new key must decrypt.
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

/// `ShouldNotReplaceCrossUserSharingKeyPairWhenSetEncryptionPassphraseIfDisabled`:
/// with the feature disabled, the local custom passphrase keeps the key pair.
#[test]
fn should_not_replace_cross_user_sharing_key_pair_when_set_encryption_passphrase_if_disabled() {
    let mut features = FeatureList::default();
    features.set_enabled(
        &SYNC_REPLACE_CROSS_USER_SHARING_KEY_ON_PASSPHRASE_UPGRADE,
        false,
    );
    let mut f = Fixture::with_features(features);
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let initial_public_key = x25519_public_key_of(f.bridge().get_data_for_debugging().as_deref());
    assert!(!initial_public_key.is_empty());

    f.processor.puts.borrow_mut().clear();
    f.bridge().set_encryption_passphrase("custom_passphrase");
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_custom_passphrase_nigori(Some(e))
                && has_public_key_version(Some(e), 0)
                && x25519_public_key_of(Some(e)) == initial_public_key)
            .count(),
        1
    );
    assert_eq!(last_put_public_key(&f), initial_public_key);
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    let debugging = f.bridge().get_data_for_debugging();
    assert!(has_custom_passphrase_nigori(debugging.as_deref()));
    assert!(has_public_key_version(debugging.as_deref(), 0));
    assert_eq!(
        x25519_public_key_of(debugging.as_deref()),
        initial_public_key
    );
}
