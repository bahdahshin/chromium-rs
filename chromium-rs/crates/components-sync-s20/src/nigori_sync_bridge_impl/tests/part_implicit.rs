// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge with the implicit passphrase disallowed.

use chromium_base::feature::FeatureList;
use chromium_proto::components::sync::protocol::nigori_specifics::{
    NigoriSpecifics, NigoriSpecifics_PassphraseType,
};
use components_sync_s1::base::features::SYNC_DISALLOW_IMPLICIT_PASSPHRASE;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s2::model::model_error::ModelErrorType;
use components_sync_s3::nigori::nigori_local_change_processor::NigoriMetadataBatch;
use components_sync_s5::cryptographer_impl::CryptographerImpl;

use super::fixture::{nigori_entity, Fixture};
use super::matchers::has_keystore_nigori;
use super::utils::pbkdf2_passphrase_key_params;

/// Returns features with the disallowed implicit passphrase enabled.
fn disallow_implicit_passphrase() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&SYNC_DISALLOW_IMPLICIT_PASSPHRASE, true);
    features
}

/// Returns a Nigori whose keybag is encrypted with the given passphrase, and
/// whose passphrase type is set as given.
fn implicit_specifics(
    f: &Fixture,
    kp: &super::utils::KeyParams,
    passphrase_type: Option<i32>,
) -> NigoriSpecifics {
    let temp = CryptographerImpl::from_single_key_for_testing(
        std::rc::Rc::clone(&f.lib),
        kp.password.as_bytes(),
        &kp.derivation_params,
    );
    NigoriSpecifics {
        encryption_keybag: Some(temp.export_encrypted_key_bag()),
        passphrase_type,
        ..Default::default()
    }
}

/// `ShouldFailOnImplicitPassphraseNigoriWithUnsetTypeDuringInitialSync`: an
/// unset passphrase type, with a keybag, is invalid during the initial sync.
#[test]
fn should_fail_on_implicit_passphrase_nigori_with_unset_type_during_initial_sync() {
    let mut f = Fixture::with_features(disallow_implicit_passphrase());
    let kp = pbkdf2_passphrase_key_params("password");
    let specifics = implicit_specifics(&f, &kp, None);
    let raw = f.raw_keystore_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    f.processor.puts.borrow_mut().clear();
    let error = f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)));
    assert_eq!(
        error.map(|e| e.type_()),
        Some(ModelErrorType::NigoriInvalidSpecifics)
    );
    assert!(f.processor.puts.borrow().is_empty());
}

/// `ShouldFailOnImplicitPassphraseNigoriDuringInitialSync`: an explicit implicit
/// passphrase type is invalid during the initial sync.
#[test]
fn should_fail_on_implicit_passphrase_nigori_during_initial_sync() {
    let mut f = Fixture::with_features(disallow_implicit_passphrase());
    let kp = pbkdf2_passphrase_key_params("password");
    let specifics = implicit_specifics(
        &f,
        &kp,
        Some(NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE.0),
    );
    let raw = f.raw_keystore_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    f.processor.puts.borrow_mut().clear();
    let error = f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)));
    assert_eq!(
        error.map(|e| e.type_()),
        Some(ModelErrorType::NigoriInvalidSpecifics)
    );
    assert!(f.processor.puts.borrow().is_empty());
}

/// `ShouldFailOnImplicitPassphraseNigoriDuringIncrementalSync`: an implicit
/// passphrase Nigori is invalid during the incremental sync.
#[test]
fn should_fail_on_implicit_passphrase_nigori_during_incremental_sync() {
    let mut f = Fixture::with_features(disallow_implicit_passphrase());
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let kp = pbkdf2_passphrase_key_params("password");
    let specifics = implicit_specifics(
        &f,
        &kp,
        Some(NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE.0),
    );
    let error = f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(specifics)));
    assert_eq!(
        error.map(|e| e.type_()),
        Some(ModelErrorType::NigoriInvalidSpecifics)
    );
}

/// `ShouldIgnoreLocalDataWithImplicitPassphrase`: the persisted implicit
/// passphrase data is ignored after a restart with the disallowed implicit
/// passphrase, and the bridge is ready for a fresh initial sync.
#[test]
fn should_ignore_local_data_with_implicit_passphrase() {
    let mut f = Fixture::new();
    let kp = pbkdf2_passphrase_key_params("password");
    let specifics = implicit_specifics(&f, &kp, None);
    let raw = f.raw_keystore_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().set_decryption_passphrase(&kp.password);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );
    let implicit_local_data = f.nigori_local_data();
    assert!(implicit_local_data
        .nigori_model
        .as_ref()
        .is_some_and(|m| !m.keystore_key.is_empty()));
    assert_eq!(
        implicit_local_data
            .nigori_model
            .as_ref()
            .and_then(|m| m.passphrase_type),
        Some(NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE)
    );

    // Upon restart with the disallowed implicit passphrase, the bridge ignores
    // the persisted implicit passphrase data.
    f.set_features(disallow_implicit_passphrase());
    f.processor.model_ready.borrow_mut().clear();
    f.mimic_restart_with_local_data(implicit_local_data);
    assert_eq!(
        f.processor.model_ready.borrow().last().cloned(),
        Some(NigoriMetadataBatch::default())
    );
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );
}

/// `ShouldInitializeKeystoreNigoriWhenImplicitPassphraseDisallowed`: with the
/// disallowed implicit passphrase, the default Nigori is initialized as the
/// keystore Nigori.
#[test]
fn should_initialize_keystore_nigori_when_implicit_passphrase_disallowed() {
    let mut f = Fixture::with_features(disallow_implicit_passphrase());
    let raw = f.raw_keystore_key.clone();
    assert!(f.bridge().set_keystore_keys(&[raw]));
    f.processor.puts.borrow_mut().clear();
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(NigoriSpecifics::default())))
        .is_none());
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

    // Mimic the commit completion.
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );
}
