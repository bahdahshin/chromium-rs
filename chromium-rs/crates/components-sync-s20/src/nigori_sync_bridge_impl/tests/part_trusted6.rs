// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge where a local trusted vault passphrase is
//! pending while the remote state changes.

use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::has_trusted_vault_passphrase_nigori_with_key_version;
use super::utils::{
    build_custom_passphrase_nigori_specifics, build_keystore_nigori_specifics,
    keystore_key_params_for_testing, pbkdf2_passphrase_key_params,
};
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;

/// `ShouldReapplyLocalSetTrustedVaultEncryptionPassphraseUponRemoteKeystoreRotation`:
/// a local transition that is still uncommitted is re-applied on top of a remote
/// keystore rotation, and completes after the commit.
#[test]
fn should_reapply_local_set_trusted_vault_encryption_passphrase_upon_remote_keystore_rotation() {
    let mut f = Fixture::new();
    const KEY_VERSION: i32 = 1;
    let raw1 = f.raw_keystore_key.clone();
    let raw2 = vec![9u8, 8, 7, 6];
    let key1 = keystore_key_params_for_testing(&raw1);
    let key2 = keystore_key_params_for_testing(&raw2);
    let trusted_vault_raw = f.trusted_vault_key.clone();

    assert!(f.bridge().set_keystore_keys(&[raw1.clone(), raw2.clone()]));
    let initial = build_keystore_nigori_specifics(
        std::slice::from_ref(&key1),
        &key1,
        &key1,
        &CrossUserSharingKeys::create_empty(),
    );
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(initial)))
        .is_none());

    // Queue the local transition to trusted vault while the commit is not yet
    // acknowledged.
    f.processor.puts.borrow_mut().clear();
    f.observer.events.borrow_mut().clear();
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
    assert_eq!(f.observer.count_where(|e| matches!(e, Event::Done(_))), 0);

    // Before the commit finishes, a remote keystore rotation arrives. The
    // pending local transition should be re-applied on top of it.
    let rotated = build_keystore_nigori_specifics(
        &[key1.clone(), key2.clone()],
        &key2,
        &key2,
        &CrossUserSharingKeys::create_empty(),
    );
    f.processor.puts.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(rotated)))
        .is_none());
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_trusted_vault_passphrase_nigori_with_key_version(Some(e), KEY_VERSION))
            .count(),
        1
    );
    assert_eq!(f.observer.count_where(|e| matches!(e, Event::Done(_))), 0);

    // Now the commit completes.
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    assert_eq!(f.observer.count(&Event::Done(true)), 1);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );
    let trusted_vault = super::utils::trusted_vault_key_params_for_testing(&trusted_vault_raw);
    let lib = std::rc::Rc::clone(&f.lib);
    assert!(super::matchers::has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &trusted_vault
    ));
    assert!(super::matchers::can_decrypt_with(
        f.cryptographer(),
        &lib,
        &trusted_vault
    ));
    assert!(super::matchers::can_decrypt_with(
        f.cryptographer(),
        &lib,
        &key1
    ));
    assert!(super::matchers::can_decrypt_with(
        f.cryptographer(),
        &lib,
        &key2
    ));
}

/// `ShouldAbortLocalSetTrustedVaultEncryptionPassphraseUponRemoteCustomPassphrase`:
/// a remote transition to a custom passphrase supersedes the pending local
/// trusted vault transition, which then fails without a new commit.
#[test]
fn should_abort_local_set_trusted_vault_encryption_passphrase_upon_remote_custom_passphrase() {
    let mut f = Fixture::new();
    const KEY_VERSION: i32 = 1;
    let trusted_vault_raw = f.trusted_vault_key.clone();
    let keystore = keystore_key_params_for_testing(&f.raw_keystore_key);
    let custom = pbkdf2_passphrase_key_params("custom_passphrase");
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());

    f.processor.puts.borrow_mut().clear();
    f.observer.events.borrow_mut().clear();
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
    assert_eq!(f.observer.count_where(|e| matches!(e, Event::Done(_))), 0);

    // A remote transition to a custom passphrase supersedes the pending local
    // transition, invoking `done_cb` with `false` without a new `Put()`.
    let custom_specifics = build_custom_passphrase_nigori_specifics(&custom, Some(&keystore));
    f.processor.puts.borrow_mut().clear();
    assert!(f
        .bridge()
        .apply_incremental_sync_changes(Some(nigori_entity(custom_specifics)))
        .is_none());
    assert!(f.processor.puts.borrow().is_empty());
    assert_eq!(f.observer.count(&Event::Done(false)), 1);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::CustomPassphrase
    );
}

/// `ShouldNotInvokeCallbackUponBridgeDestruction`: a pending local transition
/// is dropped without running the callback when the bridge is destroyed.
#[test]
fn should_not_invoke_callback_upon_bridge_destruction() {
    let mut f = Fixture::new();
    const KEY_VERSION: i32 = 1;
    let trusted_vault_raw = f.trusted_vault_key.clone();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());

    f.processor.puts.borrow_mut().clear();
    f.observer.events.borrow_mut().clear();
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

    // Destroying the bridge (via restart) while the local commit is still in
    // flight drops the request without invoking the callback. The C++
    // expectation covers the whole test, so the events since the call count.
    assert_eq!(f.observer.count_where(|e| matches!(e, Event::Done(_))), 0);
    let local_data = f.nigori_local_data();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(f.observer.count_where(|e| matches!(e, Event::Done(_))), 0);
}
