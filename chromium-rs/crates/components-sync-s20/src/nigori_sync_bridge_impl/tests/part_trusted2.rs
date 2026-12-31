// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The trusted vault tests of the nigori bridge: remote key rotation, and the
//! local transition from a trusted vault to a custom passphrase.

use chromium_base::time::Time;
use components_sync_base_2::data_type::encryptable_user_types;
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{has_custom_passphrase_nigori, is_valid_custom_passphrase_bootstrap_token};
use super::utils::build_trusted_vault_nigori_specifics;

/// `ShouldProcessRemoteKeyRotationForTrustedVault`: a rotated trusted vault
/// key bag needs the new key, and the old key is no longer enough.
#[test]
fn should_process_remote_key_rotation_for_trusted_vault() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let rotated_raw = vec![7u8, 8, 9, 10];
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().notify_initial_state_to_observers();
    assert!(f.bridge().has_pending_keys_for_testing());
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&trusted_vault_raw));
    assert!(!f.bridge().has_pending_keys_for_testing());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );

    // Mimic remote key rotation.
    let rotated = build_trusted_vault_nigori_specifics(
        &[trusted_vault_raw.clone(), rotated_raw.clone()],
        Time::UNIX_EPOCH,
    );
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(rotated)))
        .is_none());
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::EncryptedTypesChanged(..))),
        0
    );
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseTypeChanged(..))),
        0
    );
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 1);
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 1);
    assert!(f.bridge().has_pending_keys_for_testing());

    f.observer.events.borrow_mut().clear();
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&rotated_raw));
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyAccepted), 1);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert!(!f.bridge().has_pending_keys_for_testing());
    // The C++ expectation that forbids this call covers the whole test.
    assert_eq!(f.observer.count(&Event::PassphraseRequired), 0);
}

/// `ShouldFailOnInvalidRemoteKeyRotationForTrustedVault`: a rotated key bag that
/// leaves out the key that was in use is an error once the new key arrives.
#[test]
fn should_fail_on_invalid_remote_key_rotation_for_trusted_vault() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let rotated_raw = vec![7u8, 8, 9, 10];
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().notify_initial_state_to_observers();
    assert!(f.bridge().has_pending_keys_for_testing());
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&trusted_vault_raw));
    assert!(!f.bridge().has_pending_keys_for_testing());

    // Mimic an intermediate remote trusted vault update that can be decrypted
    // inline using the existing cryptographer keys.
    let inline_decryptable = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(inline_decryptable)))
        .is_none());
    assert!(!f.bridge().has_pending_keys_for_testing());

    // Mimic an invalid remote key rotation whose keybag omits the trusted vault key.
    let invalid_rotated =
        build_trusted_vault_nigori_specifics(std::slice::from_ref(&rotated_raw), Time::UNIX_EPOCH);
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(invalid_rotated)))
        .is_none());
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 1);
    assert!(f.bridge().has_pending_keys_for_testing());

    // Once the new decryption key is provided, the bridge should report a model
    // error, because the trusted vault key is missing from the rotated keybag.
    f.processor.reported.borrow_mut().clear();
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&rotated_raw));
    assert_eq!(f.processor.reported.borrow().len(), 1);
}

/// `ShouldTransitionLocallyFromTrustedVaultToCustomPassphrase`: a local custom
/// passphrase replaces the trusted vault one, and the commit completion tells
/// the observers in order.
#[test]
fn should_transition_locally_from_trusted_vault_to_custom_passphrase() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let custom_passphrase = "custom_passphrase";
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().notify_initial_state_to_observers();
    assert!(f.bridge().has_pending_keys_for_testing());
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&trusted_vault_raw));
    assert!(!f.bridge().has_pending_keys_for_testing());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );
    assert!(!has_custom_passphrase_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));

    // Calling SetEncryptionPassphrase() triggers a commit cycle but doesn't
    // immediately expose the new state, until the commit completes.
    f.processor.puts.borrow_mut().clear();
    f.bridge().set_encryption_passphrase(custom_passphrase);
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
        Event::PassphraseTypeChanged(PassphraseType::CustomPassphrase, time) => {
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
}
