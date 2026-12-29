// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The trusted vault tests of the nigori bridge, and the restart of a Nigori
//! that was not initialized before.

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState;
use components_password_manager_s3::keystore_keys_cryptographer::KeystoreKeysCryptographer;
use components_sync_base_2::data_type::always_encrypted_user_types;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s6::nigori::nigori_state::NigoriState;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{can_decrypt_with, has_keystore_nigori, has_primary_key_derived_from};
use super::utils::{build_trusted_vault_nigori_specifics, keystore_key_params_for_testing};

/// `ShouldInitializeKeystoreNigoriWhenLoadedFromStorage`: a stored keystore
/// state without initialized specifics makes the bridge commit the keystore
/// Nigori again on start.
#[test]
fn should_initialize_keystore_nigori_when_loaded_from_storage() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    // Prepare local data with keystore keys, but without initialized specifics.
    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    let mut uninitialized = NigoriState::new(std::rc::Rc::clone(&lib));
    uninitialized.keystore_keys_cryptographer = KeystoreKeysCryptographer::from_keystore_keys(
        &*lib,
        &[keystore.password.as_bytes().to_vec()],
    );
    let local_data =
        chromium_proto::components::sync::protocol::nigori_local_data::NigoriLocalData {
            data_type_state: Some(
                chromium_proto::components::sync::protocol::data_type_state::DataTypeState {
                    initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
                    ..Default::default()
                },
            ),
            nigori_model: Some(
                uninitialized
                    .to_local_proto()
                    .unwrap_or_else(|_| panic!("the keystore keys are text")),
            ),
            ..Default::default()
        };

    // Upon startup the bridge should attempt to commit the keystore Nigori again.
    f.processor.puts.borrow_mut().clear();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_keystore_nigori(Some(e)))
            .count(),
        1
    );
    assert!(has_keystore_nigori(
        f.bridge().get_data_for_commit().as_deref()
    ));

    // Mimic commit completion.
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    assert!(has_keystore_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert!(!f.bridge().get_keystore_migration_time().is_null());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );
    assert!(can_decrypt_with(f.cryptographer(), &lib, &keystore));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &keystore
    ));
}

/// `ShouldRequireUserActionIfInitiallyUsingTrustedVault`: the initial sync with
/// a trusted vault Nigori waits for the trusted vault keys.
#[test]
fn should_require_user_action_if_initially_using_trusted_vault() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );

    // The C++ expectation that forbids this call is set before
    // `SetKeystoreKeys`, so it covers its calls too.
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert_eq!(f.observer.count(&Event::PassphraseRequired), 0);
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    // The current implementation issues redundant notifications.
    f.bridge().notify_initial_state_to_observers();

    assert_eq!(f.observer.count(&Event::PassphraseRequired), 0);
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 2);
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseTypeChanged(PassphraseType::TrustedVaultPassphrase, t) if t.is_null()
        )),
        2
    );
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 2);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );
    assert_eq!(
        f.bridge().get_encrypted_types(),
        always_encrypted_user_types()
    );
    assert!(f.bridge().has_pending_keys_for_testing());

    f.observer.events.borrow_mut().clear();
    f.bridge()
        .add_trusted_vault_decryption_keys(&[trusted_vault_raw]);
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyAccepted), 1);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert!(!f.bridge().has_pending_keys_for_testing());
}

/// `ShouldProcessRemoteTransitionFromKeystoreToTrustedVault`: a remote update
/// from keystore to trusted vault waits for the trusted vault keys, and records
/// the migration only after they arrive.
#[test]
fn should_process_remote_transition_from_keystore_to_trusted_vault() {
    let mut f = Fixture::new();
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    // Passing the default Nigori to MergeFullSyncData() leads to the
    // instantiation of the keystore Nigori.
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(
            chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics::default(
            )
        )))
        .is_none());
    f.bridge().notify_initial_state_to_observers();
    assert!(f
        .bridge()
        .get_trusted_vault_debug_info()
        .migration_time
        .is_none());
    assert!(f
        .bridge()
        .get_trusted_vault_debug_info()
        .key_version
        .is_none());

    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(specifics)))
        .is_none());
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::EncryptedTypesChanged(..))),
        0
    );
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 1);
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseTypeChanged(PassphraseType::TrustedVaultPassphrase, t) if t.is_null()
        )),
        1
    );
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 1);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );
    assert_eq!(
        f.bridge().get_encrypted_types(),
        always_encrypted_user_types()
    );
    assert!(f.bridge().has_pending_keys_for_testing());

    f.observer.events.borrow_mut().clear();
    f.bridge()
        .add_trusted_vault_decryption_keys(&[trusted_vault_raw]);
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyAccepted), 1);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    assert!(!f.bridge().has_pending_keys_for_testing());
    assert!(f
        .bridge()
        .get_trusted_vault_debug_info()
        .migration_time
        .is_some());
    assert!(f
        .bridge()
        .get_trusted_vault_debug_info()
        .key_version
        .is_some());
    // The C++ expectation that forbids this call covers the whole test.
    assert_eq!(f.observer.count(&Event::PassphraseRequired), 0);
}
