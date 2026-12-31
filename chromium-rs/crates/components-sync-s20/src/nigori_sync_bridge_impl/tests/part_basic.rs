// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The first tests of the nigori bridge: the initial state, and the keys that
//! the remote Nigori node brings for the implicit passphrase and the keystore.

use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics;
use components_sync_base_2::data_type::always_encrypted_user_types;
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;
use components_sync_s4::nigori::cross_user_sharing_public_key::CrossUserSharingPublicKey;
use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;
use components_sync_s5::cryptographer_impl::CryptographerImpl;

use super::fixture::{nigori_entity, Event, Fixture};
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;

use super::matchers::{
    can_decrypt_with, has_bootstrap_token_key_derived_from, has_primary_key_derived_from,
    has_public_key_version_and_value, make_bootstrap_token,
};
use super::test_lib::FakeKey;
use super::utils::{
    build_keystore_nigori_specifics, build_keystore_nigori_specifics_with_cross_user_sharing_keys,
    keystore_key_params_for_testing, pbkdf2_passphrase_key_params, KeyParams,
};

/// The specifics of a nigori node that carries the key bag of `passphrase`.
fn implicit_passphrase_specifics(kp: &KeyParams) -> NigoriSpecifics {
    let temp = CryptographerImpl::from_single_key_for_testing(
        std::rc::Rc::new(super::test_lib::TestLib::default()),
        kp.password.as_bytes(),
        &kp.derivation_params,
    );
    NigoriSpecifics {
        encryption_keybag: Some(temp.export_encrypted_key_bag()),
        ..Default::default()
    }
}

#[test]
fn should_notify_observers_on_init() {
    let mut f = Fixture::new();
    f.bridge().notify_initial_state_to_observers();
    assert_eq!(
        f.observer.count(&Event::EncryptedTypesChanged(
            always_encrypted_user_types(),
            false
        )),
        1
    );
}

/// `ShouldAcceptKeysFromImplicitPassphraseNigori`: the pending keys of the
/// implicit passphrase are unlocked by the passphrase.
#[test]
fn should_accept_keys_from_implicit_passphrase_nigori() {
    let mut f = Fixture::new();
    let kp = pbkdf2_passphrase_key_params("password");
    let specifics = implicit_passphrase_specifics(&kp);

    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 1);
    assert_eq!(f.observer.verifiers.borrow().len(), 1);
    assert!(f.observer.verifiers.borrow_mut()[0].is_valid_decryption_passphrase(&kp.password));

    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_passphrase(&kp.password);
    let lib = std::rc::Rc::clone(&f.lib);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    let accepted: Vec<_> = f
        .observer
        .events
        .borrow()
        .iter()
        .filter_map(|e| match e {
            Event::PassphraseAccepted(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(accepted.len(), 1);
    assert!(has_bootstrap_token_key_derived_from(
        &accepted[0],
        &lib,
        &kp
    ));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &kp));
    assert!(has_primary_key_derived_from(f.cryptographer(), &lib, &kp));
}

/// `ShouldNotAcceptBootstrapTokenForImplicitPassphrase`: the verifier of the
/// implicit passphrase declines a bootstrap token, and accepts the passphrase.
#[test]
fn should_not_accept_bootstrap_token_for_implicit_passphrase() {
    let mut f = Fixture::new();
    let kp = pbkdf2_passphrase_key_params("password");
    let lib = std::rc::Rc::clone(&f.lib);
    let token = make_bootstrap_token(&lib, &kp);
    let specifics = implicit_passphrase_specifics(&kp);

    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(f.bridge().has_pending_keys_for_testing());

    // Attempting to unlock via bootstrap token must be rejected.
    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_bootstrap_token(&token);
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseAccepted(_))),
        0
    );
    assert!(f.bridge().has_pending_keys_for_testing());
    assert!(!f.cryptographer().can_encrypt());

    // Both verifiers were given out: each accepts the passphrase, and
    // declines the bootstrap token.
    let mut verifiers = f.observer.verifiers.borrow_mut();
    assert_eq!(verifiers.len(), 2);
    for verifier in verifiers.iter_mut() {
        assert!(verifier.is_valid_decryption_passphrase(&kp.password));
        assert!(!verifier.is_valid_decryption_bootstrap_token(&token));
    }
    drop(verifiers);

    // Interactive passphrase entry should still unlock IMPLICIT_PASSPHRASE.
    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_passphrase(&kp.password);
    assert!(!f.bridge().has_pending_keys_for_testing());
    let events = f.observer.events_without_crypto_state();
    assert_eq!(events.len(), 1);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert!(has_bootstrap_token_key_derived_from(
        match &events[0] {
            Event::PassphraseAccepted(t) => t,
            other => panic!("unexpected event {other:?}"),
        },
        &lib,
        &kp
    ));
    assert!(has_primary_key_derived_from(f.cryptographer(), &lib, &kp));
}

/// `ShouldAcceptKeysFromKeystoreNigoriAndNotifyObservers`: the simplest keystore
/// Nigori, with one keystore key that is the decryptor and the encryption key.
#[test]
fn should_accept_keys_from_keystore_nigori_and_notify_observers() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let ks = keystore_key_params_for_testing(&raw);
    let specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&ks),
        &ks,
        &ks,
        &CrossUserSharingKeys::create_empty(),
    );

    // The C++ expectations that forbid these calls are set before
    // `SetKeystoreKeys`, so they cover its calls too.
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseRequired | Event::TrustedVaultKeyRequired
        )),
        0
    );
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    // The current implementation issues a redundant notification.
    f.bridge().notify_initial_state_to_observers();
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        2
    );
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseRequired | Event::TrustedVaultKeyRequired
        )),
        0
    );

    assert!(!f.bridge().get_keystore_migration_time().is_null());
    let lib = std::rc::Rc::clone(&f.lib);
    assert!(can_decrypt_with(f.cryptographer(), &lib, &ks));
    assert!(has_primary_key_derived_from(f.cryptographer(), &lib, &ks));
}

/// `ShouldAcceptKeysFromKeystoreNigoriWithCrossUserSharingKeysAndNotifyObservers`:
/// the keystore Nigori also has the cross-user sharing key pair, which the
/// cryptographer and the debugging data both get.
#[test]
fn should_accept_keys_from_keystore_nigori_with_cross_user_sharing_keys_and_notify_observers() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let ks = keystore_key_params_for_testing(&raw);
    let lib = std::rc::Rc::clone(&f.lib);
    let mut cross_user_sharing_keys = CrossUserSharingKeys::create_empty();
    let key_pair = CrossUserSharingPublicPrivateKeyPair::<FakeKey>::generate_new_key_pair(&*lib);
    let raw_private_key = key_pair.get_raw_private_key();
    let raw_public_key = key_pair.get_raw_public_key(&*lib);
    const KEY_VERSION: u32 = 0;
    cross_user_sharing_keys.set_key_pair(key_pair, KEY_VERSION);
    let public_key = CrossUserSharingPublicKey::create_by_import(&raw_public_key)
        .unwrap_or_else(|| panic!("the public key is 32 bytes"));
    let specifics = build_keystore_nigori_specifics_with_cross_user_sharing_keys(
        std::slice::from_ref(&ks),
        &ks,
        &ks,
        &cross_user_sharing_keys,
        &public_key,
        KEY_VERSION,
    );

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseRequired | Event::TrustedVaultKeyRequired
        )),
        0
    );
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().notify_initial_state_to_observers();
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        2
    );

    let debugging = f.bridge().get_data_for_debugging();
    assert!(has_public_key_version_and_value(
        debugging.as_deref(),
        KEY_VERSION,
        &raw_public_key
    ));

    let cryptographer_impl: &CryptographerImpl<_> = f.bridge().get_cryptographer_impl_for_testing();
    let pair_in_cryptographer = cryptographer_impl.get_cross_user_sharing_key_pair(KEY_VERSION);
    assert_eq!(pair_in_cryptographer.get_raw_private_key(), raw_private_key);
    assert_eq!(
        pair_in_cryptographer.get_raw_public_key(&*lib),
        raw_public_key
    );
    assert!(can_decrypt_with(f.cryptographer(), &lib, &ks));
    assert!(has_primary_key_derived_from(f.cryptographer(), &lib, &ks));
}

/// `ShouldAcceptKeysFromRotatedKeystoreNigori`: the cryptographer decrypts with
/// every keystore key, and the current one is the primary key.
#[test]
fn should_accept_keys_from_rotated_keystore_nigori() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw_old = vec![5u8, 6, 7, 8];
    let old = keystore_key_params_for_testing(&raw_old);
    let raw_current = f.raw_keystore_key.clone();
    let current = keystore_key_params_for_testing(&raw_current);
    let specifics = build_keystore_nigori_specifics(
        &[old.clone(), current.clone()],
        &current,
        &current,
        &CrossUserSharingKeys::create_empty(),
    );

    assert!(f.bridge().set_keystore_keys(&[raw_old, raw_current]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(can_decrypt_with(f.cryptographer(), &lib, &old));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &current));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &current
    ));
}

/// `ShouldAcceptKeysFromBackwardCompatibleKeystoreNigori`: the decryptor token
/// is encrypted with the Gaia key, which is then the primary key.
#[test]
fn should_accept_keys_from_backward_compatible_keystore_nigori() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let gaia = pbkdf2_passphrase_key_params("gaia_key");
    let raw = f.raw_keystore_key.clone();
    let ks = keystore_key_params_for_testing(&raw);
    let specifics = build_keystore_nigori_specifics(
        &[gaia.clone(), ks.clone()],
        &gaia,
        &ks,
        &CrossUserSharingKeys::create_empty(),
    );

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(can_decrypt_with(f.cryptographer(), &lib, &gaia));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &ks));
    assert!(has_primary_key_derived_from(f.cryptographer(), &lib, &gaia));
}

/// `ShouldAcceptOldKeysFromBackwardCompatibleKeystoreNigori`: the old keys of
/// the key bag are decrypted, and the current passphrase key is the primary.
#[test]
fn should_accept_old_keys_from_backward_compatible_keystore_nigori() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let old = pbkdf2_passphrase_key_params("old_key");
    let current = pbkdf2_passphrase_key_params("current_key");
    let raw = f.raw_keystore_key.clone();
    let ks = keystore_key_params_for_testing(&raw);
    let all = [old.clone(), current.clone(), ks.clone()];
    let specifics =
        build_keystore_nigori_specifics(&all, &current, &ks, &CrossUserSharingKeys::create_empty());

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    for key_params in &all {
        assert!(can_decrypt_with(f.cryptographer(), &lib, key_params));
    }
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &current
    ));
}
