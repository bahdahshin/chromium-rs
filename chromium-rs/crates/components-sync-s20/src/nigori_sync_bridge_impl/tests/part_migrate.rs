// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge that migrate from the implicit passphrase
//! upon restart.

use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s5::cryptographer_impl::CryptographerImpl;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{
    can_decrypt_with, has_custom_passphrase_nigori_without_time, has_keystore_nigori,
    has_primary_key_derived_from, has_public_key_version,
};
use super::utils::{keystore_key_params_for_testing, pbkdf2_passphrase_key_params};

/// Returns a default Nigori with the key bag of the given passphrase, as the
/// implicit passphrase Nigori.
fn implicit_passphrase_specifics(
    f: &Fixture,
    password: &str,
    derivation: &super::utils::KeyParams,
) -> NigoriSpecifics {
    let temp = CryptographerImpl::from_single_key_for_testing(
        std::rc::Rc::clone(&f.lib),
        password.as_bytes(),
        &derivation.derivation_params,
    );
    NigoriSpecifics {
        encryption_keybag: Some(temp.export_encrypted_key_bag()),
        ..Default::default()
    }
}

/// `ShouldMigrateFromImplicitPassphraseToKeystoreUponRestart`: the implicit
/// passphrase is migrated to the keystore passphrase after a restart.
#[test]
fn should_migrate_from_implicit_passphrase_to_keystore_upon_restart() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let key_params = pbkdf2_passphrase_key_params("password");
    let keystore = keystore_key_params_for_testing(&raw);
    let specifics = implicit_passphrase_specifics(&f, &key_params.password, &key_params);

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().set_decryption_passphrase(&key_params.password);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );

    // Upon restart, the bridge should queue a pending local commit to migrate to
    // KEYSTORE_PASSPHRASE.
    f.processor.puts.borrow_mut().clear();
    let local_data = f.nigori_local_data();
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
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );

    // Mimic commit completion of the migration, followed by the cross-user
    // sharing key pair initialization.
    f.observer.events.borrow_mut().clear();
    f.processor.puts.borrow_mut().clear();
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    let sequence: Vec<Event> = f
        .observer
        .events
        .borrow()
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::PassphraseTypeChanged(..) | Event::CryptographerStateChanged(_)
            )
        })
        .cloned()
        .collect();
    assert_eq!(sequence.len(), 2);
    assert!(matches!(
        &sequence[0],
        Event::PassphraseTypeChanged(PassphraseType::KeystorePassphrase, t) if t.is_null()
    ));
    assert_eq!(sequence[1], Event::CryptographerStateChanged(false));
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_public_key_version(Some(e), 0))
            .count(),
        1
    );
    assert!(has_keystore_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );
    assert!(!f.bridge().get_keystore_migration_time().is_null());
    assert!(can_decrypt_with(f.cryptographer(), &lib, &key_params));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &keystore));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &keystore
    ));
}

/// `ShouldMigrateFromImplicitPassphraseToCustomPassphraseUponRestart`: the
/// implicit passphrase is migrated to a custom passphrase after a restart when
/// the encryption is for everything.
#[test]
fn should_migrate_from_implicit_passphrase_to_custom_passphrase_upon_restart() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let key_params = pbkdf2_passphrase_key_params("password");
    let keystore = keystore_key_params_for_testing(&raw);
    let mut specifics = implicit_passphrase_specifics(&f, &key_params.password, &key_params);
    specifics.encrypt_everything = Some(true);

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().set_decryption_passphrase(&key_params.password);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );

    // Upon restart, the bridge should queue a pending local commit to migrate to
    // CUSTOM_PASSPHRASE.
    f.processor.puts.borrow_mut().clear();
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_custom_passphrase_nigori_without_time(Some(e)))
            .count(),
        1
    );
    assert!(has_custom_passphrase_nigori_without_time(
        f.bridge().get_data_for_commit().as_deref()
    ));
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );

    // Mimic commit completion of the migration, followed by the cross-user
    // sharing key pair initialization.
    f.observer.events.borrow_mut().clear();
    f.processor.puts.borrow_mut().clear();
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    let sequence: Vec<Event> = f
        .observer
        .events
        .borrow()
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::PassphraseTypeChanged(..) | Event::CryptographerStateChanged(_)
            )
        })
        .cloned()
        .collect();
    assert_eq!(sequence.len(), 2);
    assert!(matches!(
        &sequence[0],
        Event::PassphraseTypeChanged(PassphraseType::CustomPassphrase, t) if t.is_null()
    ));
    assert_eq!(sequence[1], Event::CryptographerStateChanged(false));
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_public_key_version(Some(e), 0))
            .count(),
        1
    );
    assert!(has_custom_passphrase_nigori_without_time(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::CustomPassphrase
    );
    assert!(f.bridge().get_keystore_migration_time().is_null());
    assert!(can_decrypt_with(f.cryptographer(), &lib, &key_params));
    assert!(!can_decrypt_with(f.cryptographer(), &lib, &keystore));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &key_params
    ));
}
