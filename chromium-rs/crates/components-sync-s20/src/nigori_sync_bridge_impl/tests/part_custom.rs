// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The custom passphrase tests of the nigori bridge: decryption with the
//! passphrase and with the bootstrap token, for PBKDF2 and scrypt.

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::nigori_specifics::{
    NigoriSpecifics, NigoriSpecifics_PassphraseType,
};
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;
use components_sync_s5::cryptographer_impl::CryptographerImpl;

use super::fixture::{nigori_entity, Event, Fixture};
use super::matchers::{
    can_decrypt_with, has_bootstrap_token_key_derived_from, has_primary_key_derived_from,
    make_bootstrap_token,
};
use super::utils::{
    build_custom_passphrase_nigori_specifics, pbkdf2_passphrase_key_params,
    scrypt_passphrase_key_params, KeyParams,
};

/// `GetCustomPassphraseKeyParams()` of the parameterized fixture.
fn passphrase_params(scrypt: bool) -> KeyParams {
    if scrypt {
        scrypt_passphrase_key_params("passphrase")
    } else {
        pbkdf2_passphrase_key_params("passphrase")
    }
}

/// `ShouldDecryptWithCustomPassphraseAndUpdatePrimaryKey`.
fn should_decrypt_with_custom_passphrase_and_update_primary_key(scrypt: bool) {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let old = pbkdf2_passphrase_key_params("old_key");
    let passphrase = passphrase_params(scrypt);
    let specifics = build_custom_passphrase_nigori_specifics(&passphrase, Some(&old));

    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert_eq!(f.observer.verifiers.borrow().len(), 1);
    assert!(
        f.observer.verifiers.borrow_mut()[0].is_valid_decryption_passphrase(&passphrase.password)
    );

    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_passphrase(&passphrase.password);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    let accepted = f.observer.events.borrow().iter().find_map(|e| match e {
        Event::PassphraseAccepted(token) => Some(token.clone()),
        _ => None,
    });
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseAccepted(_))),
        1
    );
    let accepted = accepted.unwrap_or_default();
    assert!(has_bootstrap_token_key_derived_from(
        &accepted,
        &lib,
        &passphrase
    ));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &old));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &passphrase));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &passphrase
    ));
}

#[test]
fn should_decrypt_with_custom_passphrase_and_update_primary_key_pbkdf2() {
    should_decrypt_with_custom_passphrase_and_update_primary_key(false);
}

#[test]
fn should_decrypt_with_custom_passphrase_and_update_primary_key_scrypt() {
    should_decrypt_with_custom_passphrase_and_update_primary_key(true);
}

/// `ShouldDecryptWithBootstrapTokenInCustomPassphraseMode`: the verifier of the
/// custom passphrase accepts the bootstrap token, which unlocks the pending keys.
fn should_decrypt_with_bootstrap_token_in_custom_passphrase_mode(scrypt: bool) {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let old = pbkdf2_passphrase_key_params("old_key");
    let passphrase = passphrase_params(scrypt);
    let token = make_bootstrap_token(&lib, &passphrase);
    let specifics = build_custom_passphrase_nigori_specifics(&passphrase, Some(&old));

    // Merge a custom passphrase Nigori; the verifier should accept the
    // bootstrap token.
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert_eq!(f.observer.verifiers.borrow().len(), 1);
    {
        let mut verifiers = f.observer.verifiers.borrow_mut();
        assert!(verifiers[0].is_valid_decryption_passphrase(&passphrase.password));
        assert!(verifiers[0].is_valid_decryption_bootstrap_token(&token));
    }

    // Decrypting via the bootstrap token should unlock pending keys.
    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_bootstrap_token(&token);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    let accepted = f.observer.events.borrow().iter().find_map(|e| match e {
        Event::PassphraseAccepted(t) => Some(t.clone()),
        _ => None,
    });
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseAccepted(_))),
        1
    );
    assert!(accepted
        .as_ref()
        .is_some_and(|t| has_bootstrap_token_key_derived_from(t, &lib, &passphrase)));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &old));
    assert!(can_decrypt_with(f.cryptographer(), &lib, &passphrase));
    assert!(has_primary_key_derived_from(
        f.cryptographer(),
        &lib,
        &passphrase
    ));
}

#[test]
fn should_decrypt_with_bootstrap_token_in_custom_passphrase_mode_pbkdf2() {
    should_decrypt_with_bootstrap_token_in_custom_passphrase_mode(false);
}

#[test]
fn should_decrypt_with_bootstrap_token_in_custom_passphrase_mode_scrypt() {
    should_decrypt_with_bootstrap_token_in_custom_passphrase_mode(true);
}

/// `ShouldDecryptWithBootstrapTokenInFrozenImplicitPassphraseMode`: a frozen
/// implicit passphrase is unlocked by its bootstrap token.
#[test]
fn should_decrypt_with_bootstrap_token_in_frozen_implicit_passphrase_mode() {
    let mut f = Fixture::new();
    let lib = std::rc::Rc::clone(&f.lib);
    let raw = f.raw_keystore_key.clone();
    let key = pbkdf2_passphrase_key_params("frozen_password");
    let token = make_bootstrap_token(&lib, &key);
    let temp = CryptographerImpl::from_single_key_for_testing(
        std::rc::Rc::clone(&lib),
        key.password.as_bytes(),
        &key.derivation_params,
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

    // Merge the frozen implicit passphrase Nigori; the verifier should accept
    // the bootstrap token.
    assert!(f.bridge().set_keystore_keys(&[raw]));
    assert!(f
        .bridge()
        .merge_full_sync_data(Some(nigori_entity(specifics)))
        .is_none());
    assert_eq!(f.observer.verifiers.borrow().len(), 1);
    {
        let mut verifiers = f.observer.verifiers.borrow_mut();
        assert!(verifiers[0].is_valid_decryption_passphrase(&key.password));
        assert!(verifiers[0].is_valid_decryption_bootstrap_token(&token));
    }

    // Decrypting via the bootstrap token should unlock pending keys.
    f.observer.events.borrow_mut().clear();
    f.bridge().set_decryption_bootstrap_token(&token);
    assert_eq!(
        f.observer.count(&Event::CryptographerStateChanged(false)),
        1
    );
    let accepted = f.observer.events.borrow().iter().find_map(|e| match e {
        Event::PassphraseAccepted(t) => Some(t.clone()),
        _ => None,
    });
    assert_eq!(
        f.observer
            .count_where(|e| matches!(e, Event::PassphraseAccepted(_))),
        1
    );
    assert!(accepted
        .as_ref()
        .is_some_and(|t| has_bootstrap_token_key_derived_from(t, &lib, &key)));
    assert!(!f.bridge().has_pending_keys_for_testing());
    assert!(has_primary_key_derived_from(f.cryptographer(), &lib, &key));
}
