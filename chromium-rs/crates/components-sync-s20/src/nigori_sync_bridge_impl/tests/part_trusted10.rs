// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The test of the nigori bridge for restoring a trusted vault Nigori that
//! still has pending keys.

use chromium_base::time::Time;
use components_sync_base_2::data_type::always_encrypted_user_types;
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{Event, Fixture};
use super::utils::build_trusted_vault_nigori_specifics;

/// `ShouldRestoreTrustedVaultNigoriWithPendingKeys`: a restored trusted vault
/// Nigori without the key reports that the key is required, and the key then
/// clears the pending state.
#[test]
fn should_restore_trusted_vault_nigori_with_pending_keys() {
    let mut f = Fixture::new();
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let specifics = build_trusted_vault_nigori_specifics(
        std::slice::from_ref(&trusted_vault_raw),
        Time::UNIX_EPOCH,
    );
    assert!(f.perform_initial_sync_with_nigori(specifics));

    // Mimic the browser restart.
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);

    // The bridge notifies the observers about the restored state, which still
    // requires the trusted vault key.
    f.observer.events.borrow_mut().clear();
    f.bridge().notify_initial_state_to_observers();
    assert_eq!(
        f.observer.count(&Event::EncryptedTypesChanged(
            always_encrypted_user_types(),
            false
        )),
        1
    );
    assert_eq!(f.observer.count(&Event::CryptographerStateChanged(true)), 1);
    assert_eq!(
        f.observer.count_where(|e| matches!(
            e,
            Event::PassphraseTypeChanged(PassphraseType::TrustedVaultPassphrase, _)
        )),
        1
    );
    assert_eq!(f.observer.count(&Event::TrustedVaultKeyRequired), 1);

    // The bridge accepts the trusted vault key.
    f.observer.events.borrow_mut().clear();
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&trusted_vault_raw));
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
}
