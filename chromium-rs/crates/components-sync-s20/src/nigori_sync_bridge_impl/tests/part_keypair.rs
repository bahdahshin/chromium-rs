// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge for the cross-user sharing public-private key
//! pair of the keystore Nigori.

use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;

use super::fixture::{nigori_entity, Fixture};
use super::matchers::{
    has_keystore_nigori, has_public_key_version, has_public_key_version_and_value, nigori_of,
};
use super::utils::{
    build_custom_passphrase_nigori_specifics, build_keystore_nigori_specifics,
    keystore_key_params_for_testing, pbkdf2_passphrase_key_params,
};

/// Returns the public key value of the last `Put()` of the processor.
fn last_put_public_key_value(f: &Fixture) -> Option<Vec<u8>> {
    f.processor
        .puts
        .borrow()
        .last()
        .and_then(|e| nigori_of(e))
        .and_then(|n| n.cross_user_sharing_public_key.as_ref())
        .and_then(|k| k.x25519_public_key.clone())
}

/// `ShouldInitKeystoreNigoriWithKeyPair`: the initial keystore Nigori includes an
/// initialized public-private key pair, which is consistent between the
/// processor and the bridge.
#[test]
fn should_init_keystore_nigori_with_key_pair() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    f.processor.puts.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(Default::default())))
        .is_none());
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_public_key_version(Some(e), 0))
            .count(),
        1
    );
    let key_value = last_put_public_key_value(&f).unwrap_or_default();
    assert!(has_keystore_nigori(
        f.bridge().get_data_for_commit().as_deref()
    ));
    assert!(has_public_key_version_and_value(
        f.bridge().get_data_for_commit().as_deref(),
        0,
        &key_value
    ));

    // Mimic commit completion.
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    assert!(has_keystore_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert!(has_public_key_version_and_value(
        f.bridge().get_data_for_debugging().as_deref(),
        0,
        &key_value
    ));
    assert!(!f.bridge().get_keystore_migration_time().is_null());
}

/// `ShouldFailOnDifferentKeyInitializingKeystoreNigoriWithKeyPair`: a remote
/// custom passphrase Nigori replaces the keystore Nigori and its key pair.
#[test]
fn should_fail_on_different_key_initializing_keystore_nigori_with_key_pair() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    f.processor.puts.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(Default::default())))
        .is_none());
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_public_key_version(Some(e), 0))
            .count(),
        1
    );
    let key_value = last_put_public_key_value(&f).unwrap_or_default();
    assert!(has_public_key_version_and_value(
        f.bridge().get_data_for_commit().as_deref(),
        0,
        &key_value
    ));

    let custom = pbkdf2_passphrase_key_params("passphrase");
    let specifics = build_custom_passphrase_nigori_specifics(&custom, None);
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(specifics)))
        .is_none());
    assert!(!has_keystore_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert!(!has_public_key_version(
        f.bridge().get_data_for_debugging().as_deref(),
        0
    ));
}

/// `ShouldInitKeyPairForExistingNigori`: an existing keystore Nigori without a
/// key pair gets one after a restart.
#[test]
fn should_init_key_pair_for_existing_nigori() {
    let mut f = Fixture::new();
    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    let specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &CrossUserSharingKeys::create_empty(),
    );
    assert!(f.perform_initial_sync_with_nigori(specifics));
    assert!(!has_public_key_version(
        f.bridge().get_data_for_debugging().as_deref(),
        0
    ));

    // Mimic the browser restart.
    f.processor.puts.borrow_mut().clear();
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_public_key_version(Some(e), 0))
            .count(),
        1
    );
    let key_value = last_put_public_key_value(&f).unwrap_or_default();

    // Mimic commit completion.
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    assert!(has_keystore_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert!(has_public_key_version_and_value(
        f.bridge().get_data_for_debugging().as_deref(),
        0,
        &key_value
    ));
}

/// `ShouldFailOnDifferentNigoriKeyInitializingKeyPairForExistingNigori`: after a
/// restart, a conflicting custom passphrase Nigori means no key pair is
/// committed, because the bridge can't decrypt the custom passphrase Nigori.
#[test]
fn should_fail_on_different_nigori_key_initializing_key_pair_for_existing_nigori() {
    let mut f = Fixture::new();
    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    let specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &CrossUserSharingKeys::create_empty(),
    );
    assert!(f.perform_initial_sync_with_nigori(specifics));
    assert!(!has_public_key_version(
        f.bridge().get_data_for_debugging().as_deref(),
        0
    ));

    // Mimic the browser restart.
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);

    // Mimic an unsuccessful commit due to a conflict.
    let custom = pbkdf2_passphrase_key_params("passphrase");
    let new_specifics = build_custom_passphrase_nigori_specifics(&custom, None);
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(new_specifics)))
        .is_none());
    assert!(!has_keystore_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));

    // The bridge should not attempt to commit a cross-user sharing key anymore.
    assert!(!has_public_key_version(
        f.bridge().get_data_for_commit().as_deref(),
        0
    ));
}
