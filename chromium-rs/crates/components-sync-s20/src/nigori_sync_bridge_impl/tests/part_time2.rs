// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! More tests of the nigori bridge for the timestamps of the custom passphrase,
//! and for the migration from the implicit passphrase with pending keys.

use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s5::cryptographer_impl::CryptographerImpl;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::has_keystore_nigori;
use super::utils::{
    build_custom_passphrase_nigori_specifics, keystore_key_params_for_testing,
    pbkdf2_passphrase_key_params,
};

/// Counts the `OnPassphraseTypeChanged()` events of the custom passphrase that
/// carry a null time.
fn count_custom_null_time_changes(f: &Fixture) -> usize {
    f.observer.count_where(|e| {
        matches!(
            e,
            Event::PassphraseTypeChanged(PassphraseType::CustomPassphrase, time) if time.is_null()
        )
    })
}

/// `ShouldTreatZeroRemoteTimestampsAsNullInUpdateLocalState`: zero timestamps in
/// a remote update are treated as null, and not persisted.
#[test]
fn should_treat_zero_remote_timestamps_as_null_in_update_local_state() {
    let mut f = Fixture::new();
    let kp = pbkdf2_passphrase_key_params("password");
    let mut specifics = build_custom_passphrase_nigori_specifics(&kp, None);
    specifics.custom_passphrase_time = Some(0);
    specifics.keystore_migration_time = Some(0);

    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert_eq!(count_custom_null_time_changes(&f), 1);
    assert!(f.bridge().get_keystore_migration_time().is_null());
    let local = f.nigori_local_data();
    let model = local.nigori_model.as_ref();
    assert!(model.and_then(|m| m.custom_passphrase_time).is_none());
    assert!(model.and_then(|m| m.keystore_migration_time).is_none());
}

/// `ShouldClearTimestampsWhenOmittedInRemoteUpdate`: timestamps omitted in a
/// remote update are cleared locally.
#[test]
fn should_clear_timestamps_when_omitted_in_remote_update() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    assert!(!f.bridge().get_keystore_migration_time().is_null());

    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    let kp = pbkdf2_passphrase_key_params("password");
    let mut specifics = build_custom_passphrase_nigori_specifics(&kp, Some(&keystore));
    specifics.keystore_migration_time = None;
    specifics.custom_passphrase_time = None;

    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(specifics)))
        .is_none());
    assert_eq!(count_custom_null_time_changes(&f), 1);
    assert!(f.bridge().get_keystore_migration_time().is_null());
    let local = f.nigori_local_data();
    let model = local.nigori_model.as_ref();
    assert!(model.and_then(|m| m.custom_passphrase_time).is_none());
    assert!(model.and_then(|m| m.keystore_migration_time).is_none());
}

/// `ShouldNotMigrateFromImplicitPassphraseUponRestartWithPendingKeys`: an
/// implicit passphrase with pending keys is not migrated after a restart.
#[test]
fn should_not_migrate_from_implicit_passphrase_upon_restart_with_pending_keys() {
    let mut f = Fixture::new();
    let kp = pbkdf2_passphrase_key_params("password");
    let raw = f.raw_keystore_key.clone();
    let temp = CryptographerImpl::from_single_key_for_testing(
        std::rc::Rc::clone(&f.lib),
        kp.password.as_bytes(),
        &kp.derivation_params,
    );
    let specifics = NigoriSpecifics {
        encryption_keybag: Some(temp.export_encrypted_key_bag()),
        ..Default::default()
    };
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert!(f.bridge().has_pending_keys_for_testing());

    f.processor.puts.borrow_mut().clear();
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    assert!(f.processor.puts.borrow().is_empty());
    assert!(!has_keystore_nigori(
        f.bridge().get_data_for_commit().as_deref()
    ));
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );
    assert!(f.bridge().has_pending_keys_for_testing());
}
