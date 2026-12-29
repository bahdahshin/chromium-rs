// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The passphrase tests of the nigori bridge: wrong passphrases, custom
//! passphrase transitions, invalid updates, and what disabling sync clears.

use chromium_proto::components::sync::protocol::nigori_specifics::{
    NigoriSpecifics, NigoriSpecifics_PassphraseType,
};
use components_sync_base_2::data_type::encryptable_user_types;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;
use components_sync_s4::nigori::cross_user_sharing_public_key::CrossUserSharingPublicKey;
use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;
use components_sync_s4::nigori::nigori_key_bag::NigoriKeyBag;
use components_sync_s5::cryptographer_impl::CryptographerImpl;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{can_decrypt_with, has_keystore_nigori, has_primary_key_derived_from};
use super::utils::{
    build_custom_passphrase_nigori_specifics, build_keystore_nigori_specifics,
    keystore_key_params_for_testing, pbkdf2_passphrase_key_params,
};

/// `ShouldNotifyWhenDecryptionWithPassphraseFailed`: a wrong passphrase in
/// keystore mode asks for the keystore keys again, and adds no key.
#[test]
fn should_notify_when_decryption_with_passphrase_failed() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let keystore = keystore_key_params_for_testing(&raw);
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

    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_passphrase("wrong_passphrase");
    assert_eq!(f.observer.count(&Event::KeystoreKeysRequired), 1);
    assert_eq!(
        f.bridge()
            .get_cryptographer_impl_for_testing()
            .key_bag_size_for_testing(),
        0
    );
}

/// `ShouldNotSetEncryptionPassphraseWithPendingKeys`: a passphrase cannot be
/// set while keystore keys are pending. The Nigori stays a keystore one.
#[test]
fn should_not_set_encryption_passphrase_with_pending_keys() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let keystore = keystore_key_params_for_testing(&raw);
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

    f.bridge().set_encryption_passphrase("passphrase");
    f.bridge().set_keystore_keys(&[raw]);
    assert!(has_keystore_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &keystore));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &keystore
    ));
}

/// `ShouldNotifyWhenSyncedWithCustomPassphraseNigori`: the initial sync with a
/// custom passphrase Nigori announces the state, and waits for the passphrase.
#[test]
fn should_notify_when_synced_with_custom_passphrase_nigori() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let passphrase = pbkdf2_passphrase_key_params("passphrase");
    let specifics = build_custom_passphrase_nigori_specifics(&passphrase, None);

    // The C++ expectation that forbids this call is set before
    // `SetKeystoreKeys`, so it covers its calls too.
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 0);
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    // The current implementation issues redundant notifications.
    f.bridge().notify_initial_state_to_observers();

    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 0);
    assert_eq!(
        f.observer.count(&Event::EncryptedTypesChanged(
            encryptable_user_types(),
            true
        )),
        2
    );
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 2);
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseTypeChanged(PassphraseType::CustomPassphrase, t) if !t.is_null()
        )),
        2
    );
    assert!(f.bridge().has_pending_keys_for_testing());
}

/// `ShouldTransitToCustomPassphrase`: a keystore Nigori that gets a custom
/// passphrase Nigori remotely, with the same notifications.
#[test]
fn should_transit_to_custom_passphrase() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    // Passing the default Nigori to MergeFullSyncData() leads to the
    // instantiation of the keystore Nigori.
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(NigoriSpecifics::default())))
        .is_none());

    let passphrase = pbkdf2_passphrase_key_params("passphrase");
    let new_specifics = build_custom_passphrase_nigori_specifics(&passphrase, None);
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
}

/// `ShouldFailOnUnknownPassphrase`: an unknown passphrase type with a key bag is
/// an error, and the local Nigori is not overwritten.
#[test]
fn should_fail_on_unknown_passphrase() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let specifics = NigoriSpecifics {
        encryption_keybag: Some(
            chromium_proto::components::sync::protocol::encryption::EncryptedData {
                blob: Some("data".to_string()),
                ..Default::default()
            },
        ),
        passphrase_type: Some(NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE.0 + 1),
        ..Default::default()
    };

    assert!(f.bridge().set_keystore_keys(&[raw]));
    f.observer.events.borrow_mut().clear();
    assert_eq!(f.processor.puts.borrow().len(), 0);
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_some());
    assert!(f.processor.puts.borrow().is_empty());
}

/// `ShouldFailOnCustomPassphraseUpdateWithMissingKeybagDecryptionKey`: the key
/// bag is encrypted with the passphrase, but it does not have the passphrase
/// key, so the update is an error.
#[test]
fn should_fail_on_custom_passphrase_update_with_missing_keybag_decryption_key() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let old = pbkdf2_passphrase_key_params("old_key");
    let passphrase = pbkdf2_passphrase_key_params("passphrase");
    let mut specifics = build_custom_passphrase_nigori_specifics(&passphrase, Some(&old));

    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics.clone())))
        .is_none());
    f.bridge().set_decryption_passphrase(&passphrase.password);

    // Emulate `encryption_keybag` corruption: it will contain only the key
    // derived from `old`, but will be encrypted with the key derived from
    // `passphrase`.
    let passphrase_cryptographer = CryptographerImpl::from_single_key_for_testing(
        std::rc::Rc::clone(&lib),
        passphrase.password.as_bytes(),
        &passphrase.derivation_params,
    );
    let mut old_key_bag = NigoriKeyBag::create_empty();
    old_key_bag.add_key(&*lib, &old.derivation_params, old.password.as_bytes());
    let mut keybag =
        chromium_proto::components::sync::protocol::encryption::EncryptedData::default();
    assert!(passphrase_cryptographer.encrypt(&old_key_bag.to_proto(), &mut keybag));
    specifics.encryption_keybag = Some(keybag);

    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(specifics)))
        .is_some());
}

/// `ShouldFailOnInvalidKeystoreDecryption`: keystore keys that do not decrypt
/// the key bag are reported as an error, and `SetKeystoreKeys` fails.
#[test]
fn should_fail_on_invalid_keystore_decryption() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let keystore = keystore_key_params_for_testing(&raw);
    // Don't put `keystore` in the key bag, so the encryption key bag is not
    // valid. A fake key goes in, because the key bag must not be empty.
    let specifics = build_keystore_nigori_specifics(
        &[pbkdf2_passphrase_key_params("fake_key")],
        &keystore,
        &keystore,
        &CrossUserSharingKeys::create_empty(),
    );
    // Call SetKeystoreKeys() after MergeFullSyncData() to trigger decryption
    // upon receiving the keystore keys.
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(!f.bridge().set_keystore_keys(&[raw]));
    assert_eq!(f.processor.reported.borrow().len(), 1);
}

/// `ShouldClearDataWhenSyncDisabled`: disabling sync clears the storage, and
/// the cryptographer cannot encrypt any more.
#[test]
fn should_clear_data_when_sync_disabled() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let keystore = keystore_key_params_for_testing(&raw);
    let specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &CrossUserSharingKeys::create_empty(),
    );
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(f.cryptographer().can_encrypt());

    let clears_before = f.storage.clears.get();
    f.bridge().apply_disable_sync_changes();
    assert_eq!(f.storage.clears.get(), clears_before + 1);
    assert!(!f.cryptographer().can_encrypt());
}

/// `ShouldClearCrossUserSharingKeysWhenSyncDisabled`: after sync is disabled,
/// the cross-user sharing keys are gone, and so is encryption for sharing.
#[test]
fn should_clear_cross_user_sharing_keys_when_sync_disabled() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let keystore = keystore_key_params_for_testing(&raw);
    let mut cross_user_sharing_keys = CrossUserSharingKeys::create_empty();
    let key_pair = CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&*lib);
    let raw_public_key = key_pair.get_raw_public_key(&*lib);
    const KEY_VERSION: u32 = 0;
    cross_user_sharing_keys.set_key_pair(key_pair, KEY_VERSION);
    let public_key = CrossUserSharingPublicKey::create_by_import(&raw_public_key)
        .unwrap_or_else(|| panic!("the public key is 32 bytes"));
    let specifics = super::utils::build_keystore_nigori_specifics_with_cross_user_sharing_keys(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &cross_user_sharing_keys,
        &public_key,
        KEY_VERSION,
    );
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(f.cryptographer().can_encrypt());

    // Encryption should succeed since a primary key exists.
    let peer_key_pair = CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&*lib);
    let peer_public = peer_key_pair.get_raw_public_key(&*lib);
    assert!(f
        .cryptographer()
        .auth_encrypt_for_cross_user_sharing(b"hello world", &peer_public)
        .is_some());

    let clears_before = f.storage.clears.get();
    f.bridge().apply_disable_sync_changes();
    assert_eq!(f.storage.clears.get(), clears_before + 1);
    assert!(!f.cryptographer().can_encrypt());
    assert!(f
        .cryptographer()
        .auth_encrypt_for_cross_user_sharing(b"hello world", &peer_public)
        .is_none());
}
