// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The gmock matchers of the nigori bridge tests, as plain functions.

use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof;
use chromium_proto::components::sync::protocol::nigori_specifics::{
    NigoriKey, NigoriSpecifics, NigoriSpecifics_KeyDerivationMethod, NigoriSpecifics_PassphraseType,
};
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s4::nigori::nigori_key_bag::{Nigori, NigoriFactory};
use components_sync_s5::entity_data::EntityData;

use super::test_lib::{TestLib, TestNigori};
use super::utils::KeyParams;

/// `MakeNigoriKey`: the key that `kp` derives.
pub(super) fn make_nigori(lib: &TestLib, kp: &KeyParams) -> Option<TestNigori> {
    lib.create_by_derivation(&kp.derivation_params, kp.password.as_bytes())
}

/// `MakeBootstrapToken`.
pub(super) fn make_bootstrap_token(
    lib: &TestLib,
    kp: &KeyParams,
) -> CustomPassphraseBootstrapToken {
    let nigori = make_nigori(lib, kp);
    let (encryption_key, mac_key) = nigori.map(|n| n.export_keys()).unwrap_or_default();
    CustomPassphraseBootstrapToken::from_proto(NigoriKey {
        encryption_key: Some(encryption_key),
        mac_key: Some(mac_key),
        ..Default::default()
    })
}

/// `HasBootstrapTokenKeyDerivedFrom`.
pub(super) fn has_bootstrap_token_key_derived_from(
    token: &CustomPassphraseBootstrapToken,
    lib: &TestLib,
    kp: &KeyParams,
) -> bool {
    if token.is_empty() {
        return false;
    }
    let Some(nigori) = make_nigori(lib, kp) else {
        return false;
    };
    let (encryption_key, mac_key) = nigori.export_keys();
    let given = token.to_proto();
    given.encryption_key.as_deref() == Some(encryption_key.as_slice())
        && given.mac_key.as_deref() == Some(mac_key.as_slice())
}

/// `CanDecryptWith`: the cryptographer decrypts a value that `kp` encrypts.
pub(super) fn can_decrypt_with(
    cryptographer: &dyn Cryptographer,
    lib: &TestLib,
    kp: &KeyParams,
) -> bool {
    let Some(nigori) = make_nigori(lib, kp) else {
        return false;
    };
    let encrypted = EncryptedData {
        key_name: Some(nigori.get_key_name()),
        blob: Some(nigori.encrypt(b"test")),
        ..Default::default()
    };
    if !cryptographer.can_decrypt(&encrypted) {
        return false;
    }
    let mut decrypted = Vec::new();
    cryptographer.decrypt_to_bytes(&encrypted, &mut decrypted) && decrypted == b"test"
}

/// `HasPrimaryKeyDerivedFrom`.
pub(super) fn has_primary_key_derived_from(
    cryptographer: &dyn Cryptographer,
    lib: &TestLib,
    kp: &KeyParams,
) -> bool {
    make_nigori(lib, kp)
        .is_some_and(|n| cryptographer.get_primary_encryption_key_name() == n.get_key_name())
}

/// The Nigori specifics of an entity, if it is one.
pub(super) fn nigori_of(entity: &EntityData) -> Option<&NigoriSpecifics> {
    match &entity.specifics.specifics_variant {
        Some(EntitySpecifics_SpecificsVariantOneof::Nigori(nigori)) => Some(nigori),
        _ => None,
    }
}

/// Whether `key` has a non-empty blob.
fn has_blob(key: &Option<EncryptedData>) -> bool {
    key.as_ref()
        .and_then(|k| k.blob.as_deref())
        .is_some_and(|blob| !blob.is_empty())
}

/// `HasKeystoreNigori`.
pub(super) fn has_keystore_nigori(entity: Option<&EntityData>) -> bool {
    let Some(nigori) = entity.and_then(nigori_of) else {
        return false;
    };
    nigori.passphrase_type == Some(NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE.0)
        && has_blob(&nigori.encryption_keybag)
        && has_blob(&nigori.keystore_decryptor_token)
        && nigori.keybag_is_frozen == Some(true)
        && nigori.keystore_migration_time.is_some()
}

/// `HasCustomPassphraseNigori`.
pub(super) fn has_custom_passphrase_nigori(entity: Option<&EntityData>) -> bool {
    let Some(nigori) = entity.and_then(nigori_of) else {
        return false;
    };
    nigori.passphrase_type == Some(NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE.0)
        && has_blob(&nigori.encryption_keybag)
        && nigori.keystore_decryptor_token.is_none()
        && nigori.encrypt_everything == Some(true)
        && nigori.keybag_is_frozen == Some(true)
        && nigori.custom_passphrase_time.is_some()
        && nigori.custom_passphrase_key_derivation_method.is_some()
}

/// `HasCustomPassphraseNigoriWithoutTime`.
pub(super) fn has_custom_passphrase_nigori_without_time(entity: Option<&EntityData>) -> bool {
    let Some(nigori) = entity.and_then(nigori_of) else {
        return false;
    };
    nigori.passphrase_type == Some(NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE.0)
        && has_blob(&nigori.encryption_keybag)
        && nigori.keystore_decryptor_token.is_none()
        && nigori.encrypt_everything == Some(true)
        && nigori.keybag_is_frozen == Some(true)
        && nigori.custom_passphrase_time.is_none()
        && nigori.keystore_migration_time.is_none()
        && nigori.custom_passphrase_key_derivation_method
            == Some(NigoriSpecifics_KeyDerivationMethod::PBKDF2_HMAC_SHA1_1003.0)
}

/// `HasTrustedVaultPassphraseNigori`, with the key version when it is given.
fn has_trusted_vault_passphrase_nigori_impl(
    entity: Option<&EntityData>,
    key_version: Option<i32>,
) -> bool {
    let Some(nigori) = entity.and_then(nigori_of) else {
        return false;
    };
    let debug_info_ok = nigori
        .trusted_vault_debug_info
        .as_ref()
        .is_some_and(|info| {
            info.migration_time.is_some()
                && info.key_version.is_some()
                && key_version.is_none_or(|v| info.key_version == Some(v))
        });
    nigori.passphrase_type == Some(NigoriSpecifics_PassphraseType::TRUSTED_VAULT_PASSPHRASE.0)
        && has_blob(&nigori.encryption_keybag)
        && nigori.keystore_decryptor_token.is_none()
        && nigori.encrypt_everything != Some(true)
        && nigori.keybag_is_frozen == Some(true)
        && nigori.custom_passphrase_time.is_none()
        && nigori.custom_passphrase_key_derivation_method.is_none()
        && nigori.custom_passphrase_key_derivation_salt.is_none()
        && debug_info_ok
}

/// `HasTrustedVaultPassphraseNigori`.
pub(super) fn has_trusted_vault_passphrase_nigori(entity: Option<&EntityData>) -> bool {
    has_trusted_vault_passphrase_nigori_impl(entity, None)
}

/// `HasTrustedVaultPassphraseNigoriWithKeyVersion`.
pub(super) fn has_trusted_vault_passphrase_nigori_with_key_version(
    entity: Option<&EntityData>,
    key_version: i32,
) -> bool {
    has_trusted_vault_passphrase_nigori_impl(entity, Some(key_version))
}

/// `HasPublicKeyVersion`.
pub(super) fn has_public_key_version(entity: Option<&EntityData>, key_version: u32) -> bool {
    entity.and_then(nigori_of).is_some_and(|nigori| {
        nigori
            .cross_user_sharing_public_key
            .as_ref()
            .is_some_and(|key| key.version == Some(key_version as i32))
    })
}

/// `HasPublicKeyVersionAndValue`.
pub(super) fn has_public_key_version_and_value(
    entity: Option<&EntityData>,
    key_version: u32,
    value: &[u8],
) -> bool {
    entity.and_then(nigori_of).is_some_and(|nigori| {
        nigori
            .cross_user_sharing_public_key
            .as_ref()
            .is_some_and(|key| {
                key.version == Some(key_version as i32)
                    && key.x25519_public_key.as_deref() == Some(value)
            })
    })
}

/// `IsValidCustomPassphraseBootstrapToken`.
pub(super) fn is_valid_custom_passphrase_bootstrap_token(
    token: &CustomPassphraseBootstrapToken,
) -> bool {
    if token.is_empty() {
        return false;
    }
    let proto = token.to_proto();
    proto.encryption_key.as_ref().is_some_and(|k| !k.is_empty())
        && proto.mac_key.as_ref().is_some_and(|k| !k.is_empty())
}
