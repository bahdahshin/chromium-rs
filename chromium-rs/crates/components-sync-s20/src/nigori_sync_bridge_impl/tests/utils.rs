// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/test/nigori_test_utils.{h,cc}`: the builders of the Nigori
//! specifics that the nigori bridge tests use.

use std::rc::Rc;

use chromium_base::strings::base64_encode;
use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::nigori_specifics::{
    CrossUserSharingPublicKey as CrossUserSharingPublicKeyProto, EncryptionKeys, NigoriSpecifics,
    NigoriSpecifics_KeyDerivationMethod, NigoriSpecifics_PassphraseType,
};
use chromium_proto::wire::Message;
use components_sync_s1::base::time::time_to_proto_time;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;
use components_sync_s4::nigori::cross_user_sharing_public_key::CrossUserSharingPublicKey;
use components_sync_s4::nigori::nigori_key_bag::NigoriKeyBag;
use components_sync_s5::cryptographer_impl::CryptographerImpl;

use super::test_lib::{FakeKey, TestLib};

/// `base::Time::Now()` of the C++ helpers. Only the value matters, so it is a
/// fixed time that is not null.
fn time_now() -> Time {
    Time::from_time_t(1_700_000_000)
}

/// `KeyParamsForTesting`: the derivation parameters and the password.
#[derive(Clone, Debug)]
pub(super) struct KeyParams {
    pub(super) derivation_params: KeyDerivationParams,
    pub(super) password: String,
}

/// `KeystoreKeyParamsForTesting`: PBKDF2 with the base64 of `raw_key` as the
/// password. `TrustedVaultKeyParamsForTesting` is the same.
pub(super) fn keystore_key_params_for_testing(raw_key: &[u8]) -> KeyParams {
    pbkdf2_passphrase_key_params(&base64_encode(raw_key))
}

/// `TrustedVaultKeyParamsForTesting`.
pub(super) fn trusted_vault_key_params_for_testing(raw_key: &[u8]) -> KeyParams {
    keystore_key_params_for_testing(raw_key)
}

/// `Pbkdf2PassphraseKeyParamsForTesting`.
pub(super) fn pbkdf2_passphrase_key_params(passphrase: &str) -> KeyParams {
    KeyParams {
        derivation_params: KeyDerivationParams::create_for_pbkdf2(),
        password: passphrase.to_string(),
    }
}

/// `ScryptPassphraseKeyParamsForTesting`: scrypt with the passphrase as the
/// salt.
pub(super) fn scrypt_passphrase_key_params(passphrase: &str) -> KeyParams {
    KeyParams {
        derivation_params: KeyDerivationParams::create_for_scrypt(passphrase.as_bytes()),
        password: passphrase.to_string(),
    }
}

/// `Message`'s serialization, as `SerializeAsString`.
pub(super) fn serialize<M: Message>(message: &M) -> Vec<u8> {
    let mut out = Vec::new();
    message.encode_to(&mut out);
    out
}

/// `CrossUserSharingKeysToPublicKeyProto`.
pub(super) fn cross_user_sharing_keys_to_public_key_proto(
    keys: &CrossUserSharingKeys<FakeKey>,
    key_version: u32,
    lib: &TestLib,
) -> CrossUserSharingPublicKeyProto {
    let raw_public_key = keys.get_key_pair(key_version).get_raw_public_key(lib);
    CrossUserSharingPublicKeyProto {
        x25519_public_key: Some(raw_public_key.to_vec()),
        version: Some(i32::try_from(key_version).unwrap_or(i32::MAX)),
        ..Default::default()
    }
}

/// `PublicKeyToProto`.
fn public_key_to_proto(
    public_key: &CrossUserSharingPublicKey,
    key_pair_version: u32,
) -> CrossUserSharingPublicKeyProto {
    CrossUserSharingPublicKeyProto {
        x25519_public_key: Some(public_key.get_raw_public_key().to_vec()),
        version: Some(i32::try_from(key_pair_version).unwrap_or(i32::MAX)),
        ..Default::default()
    }
}

/// `BuildKeystoreNigoriSpecifics`. `keybag_keys_params` must be non-empty.
pub(super) fn build_keystore_nigori_specifics(
    keybag_keys_params: &[KeyParams],
    keystore_decryptor_params: &KeyParams,
    keystore_key_params: &KeyParams,
    cross_user_sharing_keys: &CrossUserSharingKeys<FakeKey>,
) -> NigoriSpecifics {
    let lib = Rc::new(TestLib::default());
    let mut specifics = NigoriSpecifics::default();
    let cryptographer = CryptographerImpl::from_single_key_for_testing(
        Rc::clone(&lib),
        keystore_decryptor_params.password.as_bytes(),
        &keystore_decryptor_params.derivation_params,
    );
    let mut encryption_keybag = NigoriKeyBag::create_empty();
    for key_params in keybag_keys_params {
        encryption_keybag.add_key(
            &*lib,
            &key_params.derivation_params,
            key_params.password.as_bytes(),
        );
    }
    let keys_for_encryption = EncryptionKeys {
        key: encryption_keybag.to_proto().key,
        cross_user_sharing_private_key: cross_user_sharing_keys.to_proto().private_key,
        ..Default::default()
    };
    let mut keybag = EncryptedData::default();
    assert!(cryptographer.encrypt(&keys_for_encryption, &mut keybag));
    specifics.encryption_keybag = Some(keybag);

    let serialized_keystore_decryptor = serialize(&cryptographer.export_primary_key());
    let keystore_cryptographer = CryptographerImpl::from_single_key_for_testing(
        Rc::clone(&lib),
        keystore_key_params.password.as_bytes(),
        &keystore_key_params.derivation_params,
    );
    let mut token = EncryptedData::default();
    assert!(keystore_cryptographer.encrypt_string(&serialized_keystore_decryptor, &mut token));
    specifics.keystore_decryptor_token = Some(token);

    if cross_user_sharing_keys.has_key_pair(0) {
        specifics.cross_user_sharing_public_key = Some(
            cross_user_sharing_keys_to_public_key_proto(cross_user_sharing_keys, 0, &lib),
        );
    }
    specifics.passphrase_type = Some(NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE.0);
    specifics.keystore_migration_time = Some(time_to_proto_time(time_now()));
    specifics
}

/// `BuildKeystoreNigoriSpecificsWithCrossUserSharingKeys`.
pub(super) fn build_keystore_nigori_specifics_with_cross_user_sharing_keys(
    keybag_keys_params: &[KeyParams],
    keystore_decryptor_params: &KeyParams,
    keystore_key_params: &KeyParams,
    cross_user_sharing_keys: &CrossUserSharingKeys<FakeKey>,
    cross_user_sharing_public_key: &CrossUserSharingPublicKey,
    cross_user_sharing_public_key_version: u32,
) -> NigoriSpecifics {
    let mut specifics = build_keystore_nigori_specifics(
        keybag_keys_params,
        keystore_decryptor_params,
        keystore_key_params,
        cross_user_sharing_keys,
    );
    specifics.cross_user_sharing_public_key = Some(public_key_to_proto(
        cross_user_sharing_public_key,
        cross_user_sharing_public_key_version,
    ));
    specifics
}

/// `BuildTrustedVaultNigoriSpecifics`.
pub(super) fn build_trusted_vault_nigori_specifics(
    trusted_vault_keys: &[Vec<u8>],
    migration_time: Time,
) -> NigoriSpecifics {
    let lib = Rc::new(TestLib::default());
    let mut specifics = NigoriSpecifics {
        passphrase_type: Some(NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE.0),
        keybag_is_frozen: Some(true),
        ..Default::default()
    };
    let mut cryptographer = CryptographerImpl::create_empty(Rc::clone(&lib));
    for trusted_vault_key in trusted_vault_keys {
        cryptographer.rotate_primary_key_by_derivation(
            base64_encode(trusted_vault_key).as_bytes(),
            &KeyDerivationParams::create_for_pbkdf2(),
        );
    }
    specifics.trusted_vault_debug_info = Some(
        chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo {
            migration_time: Some(time_to_proto_time(migration_time)),
            key_version: Some(2),
            ..Default::default()
        },
    );
    specifics.encryption_keybag = Some(cryptographer.export_encrypted_key_bag());
    specifics
}

/// `BuildCustomPassphraseNigoriSpecifics`. If `old_key_params` is given, the
/// key bag also has the key derived from it.
pub(super) fn build_custom_passphrase_nigori_specifics(
    passphrase_key_params: &KeyParams,
    old_key_params: Option<&KeyParams>,
) -> NigoriSpecifics {
    let lib = Rc::new(TestLib::default());
    let method = passphrase_key_params.derivation_params.method();
    let mut nigori = NigoriSpecifics {
        keybag_is_frozen: Some(true),
        keystore_migration_time: Some(1),
        custom_passphrase_time: Some(2),
        encrypt_everything: Some(true),
        passphrase_type: Some(NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE.0),
        custom_passphrase_key_derivation_method: Some(encode_method(method).0),
        ..Default::default()
    };
    if method == components_sync_s1::base::passphrase_enums::KeyDerivationMethod::Scrypt8192_8_11 {
        nigori.custom_passphrase_key_derivation_salt = Some(base64_encode(
            passphrase_key_params.derivation_params.scrypt_salt(),
        ));
    }
    let mut cryptographer = CryptographerImpl::create_empty(Rc::clone(&lib));
    if let Some(old) = old_key_params {
        cryptographer
            .rotate_primary_key_by_derivation(old.password.as_bytes(), &old.derivation_params);
    }
    cryptographer.rotate_primary_key_by_derivation(
        passphrase_key_params.password.as_bytes(),
        &passphrase_key_params.derivation_params,
    );
    nigori.encryption_keybag = Some(cryptographer.export_encrypted_key_bag());
    nigori
}

/// `EnumKeyDerivationMethodToProto`.
fn encode_method(
    method: components_sync_s1::base::passphrase_enums::KeyDerivationMethod,
) -> NigoriSpecifics_KeyDerivationMethod {
    match method {
        components_sync_s1::base::passphrase_enums::KeyDerivationMethod::Pbkdf2HmacSha1_1003 => {
            NigoriSpecifics_KeyDerivationMethod::PBKDF2_HMAC_SHA1_1003
        }
        components_sync_s1::base::passphrase_enums::KeyDerivationMethod::Scrypt8192_8_11 => {
            NigoriSpecifics_KeyDerivationMethod::SCRYPT_8192_8_11
        }
    }
}

/// `CreateNewCrossUserSharingKeys`: cross-user sharing keys with a new key pair
/// of version 0.
pub(super) fn create_new_cross_user_sharing_keys(
    lib: &TestLib,
) -> components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys<FakeKey> {
    let mut keys =
        components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys::create_empty();
    keys.set_key_pair(
        components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(lib),
        0,
    );
    keys
}
