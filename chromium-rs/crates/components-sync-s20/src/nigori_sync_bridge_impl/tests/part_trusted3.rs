// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge that set a trusted vault passphrase locally,
//! with and without a restart.

use chromium_proto::components::sync::protocol::nigori_specifics::{
    NigoriSpecifics_TrustedVaultDebugInfo, TrustedVaultAutoUpgradeExperimentGroup,
};
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{
    can_decrypt_with, has_primary_key_derived_from, has_trusted_vault_passphrase_nigori,
    has_trusted_vault_passphrase_nigori_with_key_version,
};
use super::utils::{
    build_keystore_nigori_specifics, keystore_key_params_for_testing,
    trusted_vault_key_params_for_testing,
};
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;

/// `ShouldSetTrustedVaultEncryptionPassphraseLocally`: the trusted vault
/// passphrase is put, and `done_cb` runs only after the commit completes.
#[test]
fn should_set_trusted_vault_encryption_passphrase_locally() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    const KEY_VERSION: i32 = 1;
    let keystore = keystore_key_params_for_testing(&raw);
    let trusted_vault = trusted_vault_key_params_for_testing(&trusted_vault_raw);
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
    f.bridge().notify_initial_state_to_observers();
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );

    // Transition to the trusted vault passphrase. `done_cb` must not run until
    // the commit is acknowledged.
    f.processor.puts.borrow_mut().clear();
    f.observer.events.borrow_mut().clear();
    let done = f.observer.done_callback();
    f.bridge()
        .set_trusted_vault_encryption_passphrase(&trusted_vault_raw, KEY_VERSION, done);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_trusted_vault_passphrase_nigori(Some(e)))
            .count(),
        1
    );
    assert!(has_trusted_vault_passphrase_nigori(
        f.bridge().get_data_for_commit().as_deref()
    ));
    assert_eq!(f.observer.count(&Event::Done(true)), 0);

    // Mimic commit completion. `OnPassphraseTypeChanged()` and
    // `OnCryptographerStateChanged()` must fire before `done_cb`.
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
                    | Event::Done(_)
            )
        })
        .cloned()
        .collect();
    assert_eq!(sequence.len(), 3);
    assert!(matches!(
        &sequence[0],
        Event::PassphraseTypeChanged(PassphraseType::TrustedVaultPassphrase, t) if t.is_null()
    ));
    assert_eq!(sequence[1], Event::CryptographerStateChanged(false));
    assert_eq!(sequence[2], Event::Done(true));
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::EncryptedTypesChanged(..))),
        0
    );
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyAccepted), 0);

    assert!(has_trusted_vault_passphrase_nigori_with_key_version(
        f.bridge().get_data_for_debugging().as_deref(),
        KEY_VERSION
    ));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &trusted_vault
    ));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &trusted_vault));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &keystore));
}

/// `ShouldSetTrustedVaultEncryptionPassphraseLocallyAfterRestartAndPersist`: the
/// transition works after a restart, the cohort of the experiment is kept, and
/// the trusted vault Nigori is restored after a second restart.
#[test]
fn should_set_trusted_vault_encryption_passphrase_locally_after_restart_and_persist() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    const KEY_VERSION: i32 = 3;
    const COHORT: i32 = 42;
    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let trusted_vault = trusted_vault_key_params_for_testing(&trusted_vault_raw);
    let mut keystore_specifics = build_keystore_nigori_specifics(
        std::slice::from_ref(&keystore),
        &keystore,
        &keystore,
        &CrossUserSharingKeys::create_empty(),
    );
    keystore_specifics.trusted_vault_debug_info = Some(NigoriSpecifics_TrustedVaultDebugInfo {
        auto_upgrade_experiment_group: Some(TrustedVaultAutoUpgradeExperimentGroup {
            cohort: Some(COHORT),
            r#type: Some(
                chromium_proto::components::sync::protocol::nigori_specifics::TrustedVaultAutoUpgradeExperimentGroup_Type::TREATMENT,
            ),
            ..Default::default()
        }),
        ..Default::default()
    });
    assert!(f.perform_initial_sync_with_nigori(keystore_specifics));

    // Restart while still in KEYSTORE_PASSPHRASE. Commit the startup
    // cross-user-sharing key initialization before the transition.
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );

    f.processor.puts.borrow_mut().clear();
    let done = f.observer.done_callback();
    f.bridge()
        .set_trusted_vault_encryption_passphrase(&trusted_vault_raw, KEY_VERSION, done);
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_trusted_vault_passphrase_nigori_with_key_version(Some(e), KEY_VERSION))
            .count(),
        1
    );
    f.observer.events.borrow_mut().clear();
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    assert_eq!(f.observer.count(&Event::Done(true)), 1);
    assert!(has_trusted_vault_passphrase_nigori_with_key_version(
        f.bridge().get_data_for_debugging().as_deref(),
        KEY_VERSION
    ));
    let debug_info = f.bridge().get_trusted_vault_debug_info().clone();
    assert_eq!(
        debug_info
            .auto_upgrade_experiment_group
            .as_ref()
            .and_then(|g| g.cohort),
        Some(COHORT)
    );

    // Restart again after the transition and verify the local state is valid
    // and restored without pending keys.
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );
    assert!(!f.bridge().has_pending_keys_for_testing());
    let debug_info = f.bridge().get_trusted_vault_debug_info().clone();
    assert!(debug_info.migration_time.is_some());
    assert_eq!(debug_info.key_version, Some(KEY_VERSION));
    assert_eq!(
        debug_info
            .auto_upgrade_experiment_group
            .as_ref()
            .and_then(|g| g.cohort),
        Some(COHORT)
    );
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &trusted_vault
    ));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &trusted_vault));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &keystore));
}
