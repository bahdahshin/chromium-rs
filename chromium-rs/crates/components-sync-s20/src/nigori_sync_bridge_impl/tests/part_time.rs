// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge for the timestamps of the custom passphrase.

use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s5::cryptographer_impl::CryptographerImpl;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::has_custom_passphrase_nigori_without_time;
use super::utils::{build_custom_passphrase_nigori_specifics, pbkdf2_passphrase_key_params};

/// Returns the custom passphrase Nigori without the timestamps.
fn custom_passphrase_specifics_without_time(kp: &super::utils::KeyParams) -> NigoriSpecifics {
    let mut specifics = build_custom_passphrase_nigori_specifics(kp, None);
    specifics.custom_passphrase_time = None;
    specifics.keystore_migration_time = None;
    specifics
}

/// Counts the `OnPassphraseTypeChanged()` events of the given type that carry a
/// null time.
fn count_null_time_passphrase_changes(f: &Fixture, passphrase_type: PassphraseType) -> usize {
    f.observer.count_where(|e| {
        matches!(
            e,
            Event::PassphraseTypeChanged(t, time) if *t == passphrase_type && time.is_null()
        )
    })
}

/// `ShouldPreserveNullTimestampsWhenRestoringCustomPassphraseNigori`: the null
/// timestamps of a custom passphrase Nigori are kept when it is restored.
#[test]
fn should_preserve_null_timestamps_when_restoring_custom_passphrase_nigori() {
    let mut f = Fixture::new();
    let kp = pbkdf2_passphrase_key_params("password");
    let specifics = custom_passphrase_specifics_without_time(&kp);
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().set_decryption_passphrase(&kp.password);

    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    f.observer.events.borrow_mut().clear();
    f.bridge().notify_initial_state_to_observers();
    assert_eq!(
        count_null_time_passphrase_changes(&f, PassphraseType::CustomPassphrase),
        1
    );
    assert!(f.bridge().get_keystore_migration_time().is_null());
    assert!(has_custom_passphrase_nigori_without_time(
        f.bridge().get_data_for_debugging().as_deref()
    ));
}

/// `ShouldIgnoreZeroOrUnsetCustomPassphraseTimeOnRemoteTransition`: the zero
/// timestamps persisted by older versions are treated as null, and a remote
/// transition without a time keeps the timestamps unset.
#[test]
fn should_ignore_zero_or_unset_custom_passphrase_time_on_remote_transition() {
    let mut f = Fixture::new();
    let kp = pbkdf2_passphrase_key_params("password");
    let temp = CryptographerImpl::from_single_key_for_testing(
        std::rc::Rc::clone(&f.lib),
        kp.password.as_bytes(),
        &kp.derivation_params,
    );
    let implicit = NigoriSpecifics {
        encryption_keybag: Some(temp.export_encrypted_key_bag()),
        encrypt_everything: Some(true),
        ..Default::default()
    };
    let raw = f.raw_keystore_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(implicit)))
        .is_none());
    f.bridge().set_decryption_passphrase(&kp.password);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );

    // Simulate the legacy local data that older versions wrote with zeros for
    // unset timestamps.
    let mut legacy = f.nigori_local_data();
    if let Some(model) = legacy.nigori_model.as_mut() {
        model.custom_passphrase_time = Some(0);
        model.keystore_migration_time = Some(0);
    }
    f.mimic_restart_with_local_data(legacy);

    // Mimic a remote transition to CUSTOM_PASSPHRASE without the time set.
    let mut custom = custom_passphrase_specifics_without_time(&kp);
    custom.encryption_keybag = Some(temp.export_encrypted_key_bag());
    custom.keybag_is_frozen = Some(true);
    custom.encrypt_everything = Some(true);
    f.observer.events.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(custom)))
        .is_none());
    assert_eq!(
        count_null_time_passphrase_changes(&f, PassphraseType::CustomPassphrase),
        1
    );
    assert!(has_custom_passphrase_nigori_without_time(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert!(f.bridge().get_keystore_migration_time().is_null());
    let local = f.nigori_local_data();
    let model = local.nigori_model.as_ref();
    assert!(model.and_then(|m| m.custom_passphrase_time).is_none());
    assert!(model.and_then(|m| m.keystore_migration_time).is_none());
}
