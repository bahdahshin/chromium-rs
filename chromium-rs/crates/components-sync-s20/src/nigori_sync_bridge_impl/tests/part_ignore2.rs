// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! More tests of the nigori bridge that ignore invalid local data after a
//! restart.

use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_PassphraseType;
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{fake_metadata_batch, Fixture};
use components_sync_s3::nigori::nigori_local_change_processor::NigoriMetadataBatch;

/// `ShouldIgnoreLocalDataWithUnknownPassphraseAndPendingKeys`: an unknown
/// passphrase type with pending keys and no cryptographer data is corrupted.
#[test]
fn should_ignore_local_data_with_unknown_passphrase_and_pending_keys() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let mut local_data = f.nigori_local_data();
    assert!(local_data
        .nigori_model
        .as_ref()
        .is_some_and(|m| !m.keystore_key.is_empty()));
    if let Some(model) = local_data.nigori_model.as_mut() {
        model.passphrase_type = Some(NigoriSpecifics_PassphraseType::UNKNOWN);
        model.cryptographer_data = None;
        let mut pending = model.pending_keys.take().unwrap_or_default();
        pending.blob = Some("pending".to_string());
        model.pending_keys = Some(pending);
    }
    f.processor.model_ready.borrow_mut().clear();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(
        f.processor.model_ready.borrow().last().cloned(),
        Some(NigoriMetadataBatch::default())
    );
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
}

/// `ShouldIgnoreLocalDataWithPendingKeystoreDecryptorTokenWithoutPendingKeys`: a
/// pending keystore decryptor token without pending keys is corrupted data.
#[test]
fn should_ignore_local_data_with_pending_keystore_decryptor_token_without_pending_keys() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let mut local_data = f.nigori_local_data();
    if let Some(model) = local_data.nigori_model.as_mut() {
        assert!(model.pending_keys.is_none());
        let mut token = model
            .pending_keystore_decryptor_token
            .take()
            .unwrap_or_default();
        token.blob = Some("token".to_string());
        model.pending_keystore_decryptor_token = Some(token);
    }
    f.processor.model_ready.borrow_mut().clear();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(
        f.processor.model_ready.borrow().last().cloned(),
        Some(NigoriMetadataBatch::default())
    );
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
}

/// `ShouldIgnoreLocalDataIfProcessorNotTrackingMetadata`: when the processor
/// reports that it doesn't track the metadata, the local data is dropped.
#[test]
fn should_ignore_local_data_if_processor_not_tracking_metadata() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let local_data = f.nigori_local_data();
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::KeystorePassphrase
    );

    // Mimic the browser restart, while the processor reports that it doesn't
    // track the metadata, which means the metadata is corrupted.
    f.processor.tracking.set(false);
    f.processor.model_ready.borrow_mut().clear();
    f.mimic_restart_with_local_data(local_data);
    f.processor.tracking.set(true);
    // The processor is told about the metadata that it had.
    assert_eq!(
        f.processor
            .model_ready
            .borrow()
            .iter()
            .filter(|batch| **batch == fake_metadata_batch("fake_token", 100))
            .count(),
        1
    );
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
}
