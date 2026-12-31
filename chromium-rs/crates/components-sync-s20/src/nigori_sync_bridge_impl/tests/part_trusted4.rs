// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of the nigori bridge where a trusted vault passphrase cannot be
//! set locally: from the implicit passphrases, from a trusted vault, and from a
//! custom passphrase.

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::nigori_specifics::{
    NigoriSpecifics, NigoriSpecifics_PassphraseType,
};
use components_sync_s1::base::passphrase_enums::PassphraseType;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::has_primary_key_derived_from;
use super::utils::{
    build_trusted_vault_nigori_specifics, pbkdf2_passphrase_key_params,
    trusted_vault_key_params_for_testing,
};
use components_sync_s5::cryptographer_impl::CryptographerImpl;

/// `ShouldFailToSetTrustedVaultEncryptionPassphraseFromImplicit`: the implicit
/// passphrase cannot be replaced by a trusted vault passphrase, and `done_cb`
/// gets `false`.
#[test]
fn should_fail_to_set_trusted_vault_encryption_passphrase_from_implicit() {
    let mut f = Fixture::new();
    const KEY_VERSION: i32 = 1;
    let lib = std::rc::Rc::clone(&f.lib);
    let implicit = pbkdf2_passphrase_key_params("implicit_password");
    let temp = CryptographerImpl::from_single_key_for_testing(
        std::rc::Rc::clone(&lib),
        implicit.password.as_bytes(),
        &implicit.derivation_params,
    );
    let specifics = NigoriSpecifics {
        encryption_keybag: Some(temp.export_encrypted_key_bag()),
        ..Default::default()
    };
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().set_decryption_passphrase(&implicit.password);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );
    assert!(!f.bridge().has_pending_keys_for_testing());

    // Transition to the trusted vault passphrase from the implicit passphrase
    // should fail and invoke `done_cb` with `false`.
    f.processor.puts.borrow_mut().clear();
    f.observer.events.borrow_mut().clear();
    let done = f.observer.done_callback();
    let key = f.trusted_vault_key.clone();
    f.bridge()
        .set_trusted_vault_encryption_passphrase(&key, KEY_VERSION, done);
    assert!(f.processor.puts.borrow().is_empty());
    assert_eq!(f.observer.count(&Event::Done(false)), 1);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::ImplicitPassphrase
    );
}

/// `ShouldFailToSetTrustedVaultEncryptionPassphraseFromFrozenImplicit`: the same
/// for a frozen implicit passphrase.
#[test]
fn should_fail_to_set_trusted_vault_encryption_passphrase_from_frozen_implicit() {
    let mut f = Fixture::new();
    const KEY_VERSION: i32 = 1;
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let frozen = pbkdf2_passphrase_key_params("frozen_implicit_password");
    let temp = CryptographerImpl::from_single_key_for_testing(
        std::rc::Rc::clone(&lib),
        frozen.password.as_bytes(),
        &frozen.derivation_params,
    );
    let specifics = NigoriSpecifics {
        encryption_keybag: Some(temp.export_encrypted_key_bag()),
        passphrase_type: Some(NigoriSpecifics_PassphraseType::FROZEN_IMPLICIT_PASSPHRASE.0),
        encrypt_everything: Some(true),
        keybag_is_frozen: Some(true),
        keystore_migration_time: Some(components_sync_s1::base::time::time_to_proto_time(
            Time::from_time_t(1_700_000_000),
        )),
        ..Default::default()
    };
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge().set_decryption_passphrase(&frozen.password);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::FrozenImplicitPassphrase
    );
    assert!(!f.bridge().has_pending_keys_for_testing());

    f.processor.puts.borrow_mut().clear();
    f.observer.events.borrow_mut().clear();
    let done = f.observer.done_callback();
    let key = f.trusted_vault_key.clone();
    f.bridge()
        .set_trusted_vault_encryption_passphrase(&key, KEY_VERSION, done);
    assert!(f.processor.puts.borrow().is_empty());
    assert_eq!(f.observer.count(&Event::Done(false)), 1);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::FrozenImplicitPassphrase
    );
}

/// `ShouldFailToSetTrustedVaultEncryptionPassphraseFromTrustedVault`: a trusted
/// vault passphrase cannot be replaced locally, and the key version stays.
#[test]
fn should_fail_to_set_trusted_vault_encryption_passphrase_from_trusted_vault() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let initial_key = vec![1u8, 2, 3];
    let new_key = vec![4u8, 5, 6];
    const INITIAL_KEY_VERSION: i32 = 1;
    const NEW_KEY_VERSION: i32 = 2;
    let initial = trusted_vault_key_params_for_testing(&initial_key);
    let mut specifics =
        build_trusted_vault_nigori_specifics(std::slice::from_ref(&initial_key), Time::UNIX_EPOCH);
    if let Some(info) = specifics.trusted_vault_debug_info.as_mut() {
        info.key_version = Some(INITIAL_KEY_VERSION);
    }

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    f.bridge()
        .add_trusted_vault_decryption_keys(std::slice::from_ref(&initial_key));
    assert!(!f.bridge().has_pending_keys_for_testing());
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );

    f.processor.puts.borrow_mut().clear();
    f.observer.events.borrow_mut().clear();
    let done = f.observer.done_callback();
    f.bridge()
        .set_trusted_vault_encryption_passphrase(&new_key, NEW_KEY_VERSION, done);
    assert!(f.processor.puts.borrow().is_empty());
    assert_eq!(f.observer.count(&Event::Done(false)), 1);
    assert_eq!(
        f.bridge().get_passphrase_type(),
        PassphraseType::TrustedVaultPassphrase
    );
    assert_eq!(
        f.bridge().get_trusted_vault_debug_info().key_version,
        Some(INITIAL_KEY_VERSION)
    );
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &initial
    ));
}
