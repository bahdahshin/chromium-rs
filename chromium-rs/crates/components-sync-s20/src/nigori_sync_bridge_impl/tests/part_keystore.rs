// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The keystore tests of the nigori bridge: the default Nigori, and the
//! pending keys that wait for the keystore keys.

use chromium_proto::components::sync::protocol::nigori_specifics::{
    NigoriSpecifics, NigoriSpecifics_PassphraseType,
};
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{
    can_decrypt_with, has_keystore_nigori, has_primary_key_derived_from, make_bootstrap_token,
};
use super::utils::{build_keystore_nigori_specifics, keystore_key_params_for_testing};

/// `ShouldPutAndMakeCryptographerReadyOnDefaultNigori`: the default Nigori
/// gets keystore keys, is put to the processor, and exposes the keystore state.
#[test]
fn should_put_and_make_cryptographer_ready_on_default_nigori() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let ks = keystore_key_params_for_testing(&raw);
    assert!(f.bridge().set_keystore_keys(&[raw]));

    // Calling MergeFullSyncData() triggers a commit cycle but doesn't
    // immediately expose the new state, until the commit completes.
    let default_entity = nigori_entity(NigoriSpecifics::default());
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(default_entity))
        .is_none());
    let puts = f.processor.puts.borrow();
    assert_eq!(
        puts.iter().filter(|e| has_keystore_nigori(Some(e))).count(),
        1
    );
    drop(puts);

    let commit = f.bridge().get_data_for_commit();
    assert!(has_keystore_nigori(commit.as_deref()));
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    let debugging = f.bridge().get_data_for_debugging();
    assert!(has_keystore_nigori(debugging.as_deref()));
    assert!(!f.bridge().get_keystore_migration_time().is_null());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );
    assert!(can_decrypt_with(f.cryptographer(), &lib, &ks));
    assert!(has_primary_key_derived_from(f.cryptographer(), &lib, &ks));
}

/// `ShouldNotTriggerKeystoreInitializationForCorruptedCustomPassphrase`: a
/// custom passphrase Nigori without `encryption_keybag` is an error, and no
/// keystore initialization is put.
#[test]
fn should_not_trigger_keystore_initialization_for_corrupted_custom_passphrase() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));

    let specifics = NigoriSpecifics {
        passphrase_type: Some(NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE.0),
        ..Default::default()
    };
    // There should be no commits, and a model error should be reported,
    // because there is no `encryption_keybag`.
    let error = f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)));
    assert!(error.is_some());
    assert!(f.processor.puts.borrow().is_empty());
}

/// `ShouldDecryptPendingKeysInKeystoreMode`: neither the decryptor token nor
/// the key bag can be decrypted until the keystore keys arrive.
#[test]
fn should_decrypt_pending_keys_in_keystore_mode() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let ks = keystore_key_params_for_testing(&raw);
    let specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&ks),
        &ks,
        &ks,
        &components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys::create_empty(),
    );

    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 1);
    assert_eq!(f.observer.count(&Event::KeystoreKeysRequired), 1);
    assert!(!f.cryptographer().can_encrypt());

    f.observer.events.borrow_mut().clear();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert_eq!(f.observer.count(&Event::KeystoreKeysAccepted), 1);
    assert!(can_decrypt_with(f.cryptographer(), &lib, &ks));
    assert!(has_primary_key_derived_from(f.cryptographer(), &lib, &ks));
}

/// `ShouldNotDecryptPendingKeysWithPassphraseInKeystoreMode`: in keystore mode,
/// a passphrase or a bootstrap token does not unlock the pending keys. Only the
/// keystore keys do.
#[test]
fn should_not_decrypt_pending_keys_with_passphrase_in_keystore_mode() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let ks = keystore_key_params_for_testing(&raw);
    let passphrase = super::utils::pbkdf2_passphrase_key_params("passphrase");
    let specifics = build_keystore_nigori_specifics(
        &[ks.clone(), passphrase.clone()],
        &passphrase,
        &ks,
        &components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys::create_empty(),
    );

    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(f.bridge().has_pending_keys_for_testing());
    assert!(!f.cryptographer().can_encrypt());
    assert_eq!(f.observer.count(&Event::PassphraseRequired), 0);
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 1);
    assert_eq!(f.observer.count(&Event::KeystoreKeysRequired), 1);

    // Attempting to decrypt with passphrase or bootstrap token in keystore mode
    // should not unlock the pending keys.
    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_passphrase(&passphrase.password);
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseAccepted(_))),
        0
    );
    assert_eq!(f.observer.count(&Event::KeystoreKeysRequired), 1);
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::CryptographerStateChanged(_))),
        0
    );
    assert!(f.bridge().has_pending_keys_for_testing());
    assert!(!f.cryptographer().can_encrypt());

    f.observer.events.borrow_mut().clear();
    let token = make_bootstrap_token(&lib, &passphrase);
    f.bridge().set_decryption_bootstrap_token(&token);
    assert_eq!(f.observer.count(&Event::KeystoreKeysRequired), 1);
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::CryptographerStateChanged(_))),
        0
    );
    assert!(f.bridge().has_pending_keys_for_testing());
    assert!(!f.cryptographer().can_encrypt());

    // Providing the keystore keys should decrypt the pending keys via
    // `keystore_decryptor_token`.
    f.observer.events.borrow_mut().clear();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert_eq!(f.observer.count(&Event::KeystoreKeysAccepted), 1);
    assert!(!f.bridge().has_pending_keys_for_testing());
    assert!(!f.bridge().need_keystore_key());
    assert!(can_decrypt_with(f.cryptographer(), &lib, &ks));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &passphrase));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &passphrase
    ));
}
