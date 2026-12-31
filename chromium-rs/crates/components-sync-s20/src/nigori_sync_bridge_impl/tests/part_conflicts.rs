// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge for conflicting updates, and for restoring
//! the metadata and the keystore Nigori after a restart.

use components_sync_base_2::data_type::encryptable_user_types;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;

use super::fixture::{
    fake_metadata_batch as fake_metadata_batch_for_tests, nigori_entity, Event, Fixture,
};
use super::matchers::{
    can_decrypt_with, has_custom_passphrase_nigori, has_primary_key_derived_from,
    is_valid_custom_passphrase_bootstrap_token,
};
use super::utils::{
    build_custom_passphrase_nigori_specifics, build_keystore_nigori_specifics,
    keystore_key_params_for_testing, pbkdf2_passphrase_key_params, KeyParams,
};

/// `ShouldSetCustomPassphraseAfterConflictingUpdates`: a pending local custom
/// passphrase is applied on top of a conflicting remote keystore update.
#[test]
fn should_set_custom_passphrase_after_conflicting_updates() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    // Start with simple keystore Nigori.
    let raw_key1 = f.raw_keystore_key.clone();
    let key1 = keystore_key_params_for_testing(&raw_key1);
    let simple = build_keystore_nigori_specifics(
        std::slice::from_ref(&key1),
        &key1,
        &key1,
        &CrossUserSharingKeys::create_empty(),
    );
    f.bridge()
        .set_keystore_keys(std::slice::from_ref(&raw_key1));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(simple)))
        .is_none());

    // Set up custom passphrase locally, but don't emulate commit completion.
    let custom_passphrase = "custom_passphrase";
    f.bridge().set_encryption_passphrase(custom_passphrase);

    // Emulate conflict with rotated keystore Nigori.
    let raw_key2 = vec![5u8, 6, 7, 8];
    let key2 = keystore_key_params_for_testing(&raw_key2);
    let rotated = build_keystore_nigori_specifics(
        &[key1.clone(), key2.clone()],
        &key2,
        &key2,
        &CrossUserSharingKeys::create_empty(),
    );
    f.bridge().set_keystore_keys(&[raw_key1, raw_key2]);

    // Verify that custom passphrase is set on top of the rotated entity.
    f.processor.puts.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(rotated)))
        .is_none());
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_custom_passphrase_nigori(Some(e)))
            .count(),
        1
    );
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
    assert!(can_decrypt_with(f.cryptographer(), &lib, &key1));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &key2));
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

/// `ShouldNotAllowCustomPassphraseChange`: a custom passphrase cannot be
/// replaced by `SetEncryptionPassphrase`.
#[test]
fn should_not_allow_custom_passphrase_change() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let specifics =
        build_custom_passphrase_nigori_specifics(&pbkdf2_passphrase_key_params("passphrase"), None);
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());

    f.observer.events.borrow_mut().clear();
    f.bridge().set_encryption_passphrase("new_passphrase");
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseAccepted(_))),
        0
    );
}

/// `ShouldRestoreMetadata`: the metadata that the processor has is stored, and
/// it is given back to the processor when the bridge starts again.
#[test]
fn should_restore_metadata() {
    let mut f = Fixture::new();
    // Provide some custom metadata to verify that we store it.
    let token = "progress_token";
    let sequence_number = 105;
    *f.processor.metadata.borrow_mut() =
        Some(fake_metadata_batch_for_tests(token, sequence_number));

    // Mimic initial sync, this should store metadata in the local data.
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());

    // Mimic browser restart and ensure that metadata was restored and passed to
    // the processor in ModelReadyToSync().
    f.processor.model_ready.borrow_mut().clear();
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    let expected = fake_metadata_batch_for_tests(token, sequence_number);
    assert_eq!(
        f.processor
            .model_ready
            .borrow()
            .iter()
            .filter(|batch| **batch == expected)
            .count(),
        1
    );
}

/// `ShouldRestoreKeystoreNigori`: the cryptographer state is restored after a
/// restart.
#[test]
fn should_restore_keystore_nigori() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());

    // Mimic the browser restart.
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);

    // Verify that we restored the cryptographer state.
    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    assert!(can_decrypt_with(f.cryptographer(), &lib, &keystore));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &keystore
    ));
}
