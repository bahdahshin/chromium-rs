// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge that clear the obsolete cross-user sharing keys
//! upon a remote update.

use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;

use super::fixture::{nigori_entity, Fixture};
use super::matchers::{has_public_key_version, nigori_of};
use super::utils::{
    build_keystore_nigori_specifics, create_new_cross_user_sharing_keys,
    keystore_key_params_for_testing,
};

/// Returns the x25519 public key of the Nigori of the given entity, if any.
fn has_x25519_public_key(entity: Option<&components_sync_s5::entity_data::EntityData>) -> bool {
    nigori_of(entity.unwrap_or_else(|| panic!("the Nigori entity is missing")))
        .and_then(|n| n.cross_user_sharing_public_key.as_ref())
        .is_some()
}

/// Checks that the cryptographer has no cross-user sharing key pair left, and
/// that the peer key cannot be used.
fn assert_cross_user_sharing_keys_cleared(
    f: &mut Fixture,
    peer: &CrossUserSharingPublicPrivateKeyPair<super::test_lib::FakeKey>,
    encrypted_to_initial_key: &[u8],
) {
    let lib = std::rc::Rc::clone(&f.lib);
    assert_eq!(
        f.bridge()
            .get_cryptographer_impl_for_testing()
            .cross_user_sharing_key_pair_size_for_metrics(),
        0
    );
    let plaintext = b"test_message";
    assert!(f
        .cryptographer()
        .auth_encrypt_for_cross_user_sharing(plaintext, &peer.get_raw_public_key(&*lib))
        .is_none());
    assert!(f
        .cryptographer()
        .auth_decrypt_for_cross_user_sharing(
            encrypted_to_initial_key,
            &peer.get_raw_public_key(&*lib),
            0
        )
        .is_none());
}

/// `ShouldClearObsoleteCrossUserSharingKeysWhenMissingFromRemoteKeybag`: a
/// remote Nigori without cross-user sharing keys clears the local ones.
#[test]
fn should_clear_obsolete_cross_user_sharing_keys_when_missing_from_remote_keybag() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    assert!(has_public_key_version(
        f.bridge().get_data_for_debugging().as_deref(),
        0
    ));
    assert_eq!(
        f.bridge()
            .get_cryptographer_impl_for_testing()
            .cross_user_sharing_key_pair_size_for_metrics(),
        1
    );
    let peer = CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&*lib);
    let initial_public_key = super::part_cross_user::x25519_public_key_of(
        f.bridge().get_data_for_debugging().as_deref(),
    );
    assert!(!initial_public_key.is_empty());
    let encrypted_to_initial_key = peer
        .hpke_auth_encrypt(&*lib, b"test_message", &initial_public_key, &[])
        .expect("encryption to the initial key succeeds");
    let plaintext = b"test_message".to_vec();
    assert!(f
        .cryptographer()
        .auth_encrypt_for_cross_user_sharing(&plaintext, &peer.get_raw_public_key(&*lib))
        .is_some());

    // Apply a remote Nigori whose decrypted keybag omits the cross-user sharing
    // private keys.
    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    let remote = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys::create_empty(),
    );
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(remote)))
        .is_none());
    assert!(!has_x25519_public_key(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert_cross_user_sharing_keys_cleared(&mut f, &peer, &encrypted_to_initial_key);
}

/// `ShouldClearObsoleteCrossUserSharingKeysWhenRemotePublicKeyMalformed`: a remote
/// Nigori with a malformed public key clears the local cross-user sharing keys.
#[test]
fn should_clear_obsolete_cross_user_sharing_keys_when_remote_public_key_malformed() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    assert_eq!(
        f.bridge()
            .get_cryptographer_impl_for_testing()
            .cross_user_sharing_key_pair_size_for_metrics(),
        1
    );
    let peer = CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&*lib);
    let initial_public_key = super::part_cross_user::x25519_public_key_of(
        f.bridge().get_data_for_debugging().as_deref(),
    );
    assert!(!initial_public_key.is_empty());
    let encrypted_to_initial_key = peer
        .hpke_auth_encrypt(&*lib, b"test_message", &initial_public_key, &[])
        .expect("encryption to the initial key succeeds");

    // Apply a remote Nigori with a malformed public key (invalid X25519 key
    // length), which leaves the key pair version unset.
    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    let mut remote = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &create_new_cross_user_sharing_keys(&lib),
    );
    let mut public_key = remote
        .cross_user_sharing_public_key
        .take()
        .unwrap_or_default();
    public_key.version = Some(0);
    public_key.x25519_public_key = Some(b"invalid_key_length".to_vec());
    remote.cross_user_sharing_public_key = Some(public_key);
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(remote)))
        .is_none());
    assert!(!has_x25519_public_key(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert_cross_user_sharing_keys_cleared(&mut f, &peer, &encrypted_to_initial_key);
}
