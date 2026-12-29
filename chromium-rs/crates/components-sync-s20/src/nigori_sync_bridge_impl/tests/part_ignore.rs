// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge that ignore invalid local data after a restart.

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState;
use chromium_proto::components::sync::protocol::nigori_local_data::NigoriLocalData;
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_PassphraseType;

use super::fixture::Fixture;
use super::utils::{build_custom_passphrase_nigori_specifics, pbkdf2_passphrase_key_params};
use components_sync_s3::nigori::nigori_local_change_processor::NigoriMetadataBatch;

/// Restarts with the given local data, and checks that the bridge ignored it:
/// the processor is told about an empty metadata batch, and the initial sync can
/// be performed again.
fn assert_restart_ignores_local_data(f: &mut Fixture, local_data: NigoriLocalData) {
    f.processor.model_ready.borrow_mut().clear();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(
        f.processor.model_ready.borrow().last().cloned(),
        Some(NigoriMetadataBatch::default())
    );
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
}

/// `ShouldIgnoreLocalDataWithoutInitialSyncDone`: a corrupted (empty) initial
/// sync state makes the bridge drop the local data.
#[test]
fn should_ignore_local_data_without_initial_sync_done() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let mut local_data = f.nigori_local_data();
    if let Some(state) = local_data.data_type_state.as_mut() {
        state.initial_sync_state = None;
    }
    assert_restart_ignores_local_data(&mut f, local_data);
}

/// `ShouldIgnoreLocalDataWithUnknownPassphraseWithoutKeystoreKeys`: the unknown
/// passphrase type is only valid with the keystore keys present.
#[test]
fn should_ignore_local_data_with_unknown_passphrase_without_keystore_keys() {
    let mut f = Fixture::new();
    let local_data = NigoriLocalData {
        data_type_state: Some(DataTypeState {
            initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_restart_ignores_local_data(&mut f, local_data);
}

/// `ShouldIgnoreLocalDataWithUnknownPassphraseAndEncryptionKeys`: an unknown
/// passphrase type with encryption keys is corrupted data.
#[test]
fn should_ignore_local_data_with_unknown_passphrase_and_encryption_keys() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let mut local_data = f.nigori_local_data();
    assert!(local_data
        .nigori_model
        .as_ref()
        .is_some_and(|m| !m.keystore_key.is_empty()));
    assert!(local_data
        .nigori_model
        .as_ref()
        .and_then(|m| m.cryptographer_data.as_ref())
        .and_then(|c| c.key_bag.as_ref())
        .is_some_and(|k| !k.key.is_empty()));
    if let Some(model) = local_data.nigori_model.as_mut() {
        model.passphrase_type = Some(NigoriSpecifics_PassphraseType::UNKNOWN);
    }
    assert_restart_ignores_local_data(&mut f, local_data);
}

/// `ShouldIgnoreLocalDataWithCustomPassphraseWithoutKeyDerivationParams`: a
/// custom passphrase without the key derivation parameters is corrupted data.
#[test]
fn should_ignore_local_data_with_custom_passphrase_without_key_derivation_params() {
    let mut f = Fixture::new();
    let custom = pbkdf2_passphrase_key_params("passphrase");
    assert!(
        f.perform_initial_sync_with_nigori(build_custom_passphrase_nigori_specifics(&custom, None))
    );
    let mut local_data = f.nigori_local_data();
    if let Some(model) = local_data.nigori_model.as_mut() {
        model.custom_passphrase_key_derivation_params = None;
    }
    assert_restart_ignores_local_data(&mut f, local_data);
}

/// `ShouldIgnoreLocalDataWithRealPassphraseTypeWithoutEncryptionKeys`: a real
/// passphrase type without the cryptographer data is corrupted data.
#[test]
fn should_ignore_local_data_with_real_passphrase_type_without_encryption_keys() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let mut local_data = f.nigori_local_data();
    if let Some(model) = local_data.nigori_model.as_mut() {
        model.cryptographer_data = None;
    }
    assert_restart_ignores_local_data(&mut f, local_data);
}

/// `ShouldIgnoreLocalDataWithEncryptionKeysWithoutPrimaryKeyName`: a key bag
/// without the primary key name is legacy or corrupted data.
#[test]
fn should_ignore_local_data_with_encryption_keys_without_primary_key_name() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let mut local_data = f.nigori_local_data();
    if let Some(data) = local_data
        .nigori_model
        .as_mut()
        .and_then(|m| m.cryptographer_data.as_mut())
    {
        data.primary_key_name = None;
    }
    assert_restart_ignores_local_data(&mut f, local_data);
}
