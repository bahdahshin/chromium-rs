// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The test of the nigori bridge for debugging data while a local commit
//! conflicts with a remote update.

use chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_PassphraseType;

use super::fixture::{nigori_entity, Fixture};
use super::matchers::{has_custom_passphrase_nigori, nigori_of};
use super::utils::{build_custom_passphrase_nigori_specifics, pbkdf2_passphrase_key_params};

/// `GetDataForDebuggingShouldNotCrashOnFailingPendingCommit`: with a local
/// passphrase commit that conflicts with a remote custom passphrase update, the
/// debugging data reflects the remote state and nothing crashes.
#[test]
fn get_data_for_debugging_should_not_crash_on_failing_pending_commit() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let local_passphrase = "local_passphrase";
    let remote_passphrase = pbkdf2_passphrase_key_params("remote_passphrase");

    // 1. Queue a local commit that sets a custom passphrase.
    f.bridge().set_encryption_passphrase(local_passphrase);
    assert!(has_custom_passphrase_nigori(
        f.bridge().get_data_for_commit().as_deref()
    ));

    // 2. A remote update that also sets a custom passphrase creates a conflict
    // with the local change.
    let remote_specifics = build_custom_passphrase_nigori_specifics(&remote_passphrase, None);
    let remote_key_name = remote_specifics
        .encryption_keybag
        .as_ref()
        .and_then(|k| k.key_name.clone());
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(remote_specifics)))
        .is_none());

    // 3. The debugging data doesn't crash and reflects the remote update.
    let debugging = f.bridge().get_data_for_debugging();
    assert!(debugging.is_some());
    let specifics = debugging.as_deref().and_then(nigori_of);
    assert_eq!(
        specifics.and_then(|s| s.passphrase_type),
        Some(NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE.0)
    );
    assert_eq!(
        specifics
            .and_then(|s| s.encryption_keybag.as_ref())
            .and_then(|k| k.key_name.clone()),
        remote_key_name
    );
    assert_eq!(specifics.and_then(|s| s.encrypt_everything), Some(true));
}
