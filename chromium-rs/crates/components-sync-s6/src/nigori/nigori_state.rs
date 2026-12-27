// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/nigori/nigori_state.h` and `.cc`.
//!
//! `NigoriState` is the complete Nigori state of a client: the cryptographer,
//! the keystore keys, the passphrase, and the cross user sharing key. It is
//! converted to the local proto that is stored on disk and to the specifics
//! proto that is sent to the server.
//!
//! The C++ class has a default constructor that creates empty cryptographers
//! without any input. Here the state keeps `Rc<L>`, the key library that
//! derives and imports keys, so the constructors take it.
//!
//! ## Binary data in `string` fields
//!
//! The C++ local proto declares `keystore_key` and the scrypt salt of
//! `CustomPassphraseKeyDerivationParams` as `string`, but holds binary keys in
//! them. The Rust `chromium-proto` maps a proto `string` to `String`, and its
//! decoder rejects bytes that are not UTF-8. So a keystore key or a salt that is
//! not UTF-8 cannot be written to the local proto: [`NigoriState::to_local_proto`]
//! returns [`BinaryDataNotRepresentable`] for it, and the state is not
//! written. Keystore keys that are read back from the local proto are UTF-8 only.
//! The specifics proto stores the salt base64 encoded, so it is always
//! representable.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::strings::base64_encode;
use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::nigori_local_data::{
    CustomPassphraseKeyDerivationParams, NigoriModel,
};
use chromium_proto::components::sync::protocol::nigori_specifics::{
    CrossUserSharingPublicKey as CrossUserSharingPublicKeyProto, NigoriSpecifics,
    NigoriSpecifics_KeyDerivationMethod, NigoriSpecifics_PassphraseType,
    NigoriSpecifics_TrustedVaultDebugInfo,
};
use components_password_manager_s3::keystore_keys_cryptographer::KeystoreKeysCryptographer;
use components_sync_base_2::data_type::{
    always_encrypted_user_types, encryptable_user_types, get_specifics_field_number_from_data_type,
    DataTypeSet,
};
use components_sync_s1::base::features::{
    SYNC_DISALLOW_IMPLICIT_PASSPHRASE, SYNC_MIGRATE_FROM_IMPLICIT_PASSPHRASE,
};
use components_sync_s1::base::passphrase_enums::{
    enum_key_derivation_method_to_proto, KeyDerivationMethod,
};
use components_sync_s1::base::time::{proto_time_to_time, time_to_proto_time};
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s4::nigori::cross_user_sharing_public_key::CrossUserSharingPublicKey;
use components_sync_s4::nigori::nigori_key_bag::NigoriFactory;
use components_sync_s5::cryptographer_impl::CryptographerImpl;
use crypto_s2::hpke::HpkeLibrary;

/// A keystore key or a scrypt salt has bytes that a proto `string` cannot hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BinaryDataNotRepresentable;

impl std::fmt::Display for BinaryDataNotRepresentable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("binary data that is not UTF-8 cannot be stored in a proto string")
    }
}

impl std::error::Error for BinaryDataNotRepresentable {}

/// `NigoriState`.
pub struct NigoriState<L: NigoriFactory + HpkeLibrary> {
    lib: Rc<L>,

    /// Contains the primary encryption key and the cross user sharing keys.
    /// Never null. Named `cryptographer` in C++.
    pub cryptographer: CryptographerImpl<L>,

    /// Pending keys represent a remote update that contained a keybag that
    /// cannot be decrypted (e.g. user needs to enter a custom passphrase). If
    /// pending keys are present, `cryptographer` does not have a primary
    /// encryption key set and instead the should-be primary encryption key is
    /// determined by the key in `pending_keys`.
    pub pending_keys: Option<EncryptedData>,

    pub passphrase_type: NigoriSpecifics_PassphraseType,

    /// Null if unset.
    pub keystore_migration_time: Time,

    /// Null if unset.
    pub custom_passphrase_time: Time,

    /// The key derivation params for the custom passphrase. Set if and only if
    /// `passphrase_type` is CUSTOM_PASSPHRASE; otherwise the key derivation is
    /// always PBKDF2.
    pub custom_passphrase_key_derivation_params: Option<KeyDerivationParams>,

    pub encrypt_everything: bool,

    /// Contains the keystore keys. Uses the last keystore key as the encryption
    /// key. Serialized as keystore keys, which must be encrypted with OSCrypt
    /// before they are persisted.
    pub keystore_keys_cryptographer: KeystoreKeysCryptographer<L::Nigori>,

    /// `keystore_decryptor_token` from NigoriSpecifics, kept while it cannot be
    /// decrypted because the keystore keys are not available yet. Set only for
    /// the keystore Nigori.
    pub pending_keystore_decryptor_token: Option<EncryptedData>,

    /// Debug-only fields for passphrase type TRUSTED_VAULT_PASSPHRASE.
    pub trusted_vault_debug_info: NigoriSpecifics_TrustedVaultDebugInfo,

    /// The current cross user sharing public key.
    pub cross_user_sharing_public_key: Option<CrossUserSharingPublicKey>,

    /// The version of the current cross user sharing public key.
    pub cross_user_sharing_key_pair_version: Option<u32>,
}

/// `NigoriState::kInitialPassphraseType`.
pub const INITIAL_PASSPHRASE_TYPE: NigoriSpecifics_PassphraseType =
    NigoriSpecifics_PassphraseType::UNKNOWN;

/// `NigoriState::kInitialEncryptEverything`.
pub const INITIAL_ENCRYPT_EVERYTHING: bool = false;

fn custom_passphrase_key_derivation_params_to_proto(
    params: &KeyDerivationParams,
) -> Result<CustomPassphraseKeyDerivationParams, BinaryDataNotRepresentable> {
    let salt = if params.method() == KeyDerivationMethod::Scrypt8192_8_11 {
        let salt =
            std::str::from_utf8(params.scrypt_salt()).map_err(|_| BinaryDataNotRepresentable)?;
        Some(salt.to_string())
    } else {
        None
    };
    Ok(CustomPassphraseKeyDerivationParams {
        custom_passphrase_key_derivation_method: Some(enum_key_derivation_method_to_proto(
            params.method(),
        )),
        custom_passphrase_key_derivation_salt: salt,
        ..Default::default()
    })
}

fn custom_passphrase_key_derivation_params_from_proto(
    proto: &CustomPassphraseKeyDerivationParams,
) -> KeyDerivationParams {
    match proto.custom_passphrase_key_derivation_method() {
        NigoriSpecifics_KeyDerivationMethod::SCRYPT_8192_8_11 => {
            let salt = proto
                .custom_passphrase_key_derivation_salt
                .as_deref()
                .unwrap_or("");
            KeyDerivationParams::create_for_scrypt(salt.as_bytes())
        }
        // UNSPECIFIED, PBKDF2_HMAC_SHA1_1003, and any method that this version
        // does not know. The C++ code hits NOTREACHED() for an unknown method;
        // this port derives with PBKDF2 instead.
        _ => KeyDerivationParams::create_for_pbkdf2(),
    }
}

fn update_specifics_from_key_derivation_params(
    params: &KeyDerivationParams,
    specifics: &mut NigoriSpecifics,
) {
    specifics.custom_passphrase_key_derivation_method =
        Some(enum_key_derivation_method_to_proto(params.method()).0);
    if params.method() == KeyDerivationMethod::Scrypt8192_8_11 {
        // The salt is persisted in Nigori base64 encoded.
        specifics.custom_passphrase_key_derivation_salt = Some(base64_encode(params.scrypt_salt()));
    }
}

fn public_key_from_proto(
    public_key: &CrossUserSharingPublicKeyProto,
) -> Option<CrossUserSharingPublicKey> {
    public_key.version?;
    let key = public_key.x25519_public_key.clone().unwrap_or_default();
    CrossUserSharingPublicKey::create_by_import(&key)
}

fn public_key_to_proto(
    public_key: &CrossUserSharingPublicKey,
    key_pair_version: u32,
) -> CrossUserSharingPublicKeyProto {
    CrossUserSharingPublicKeyProto {
        x25519_public_key: Some(public_key.get_raw_public_key().to_vec()),
        // The same bits as the uint32 of the C++ proto.
        version: Some(key_pair_version as i32),
        ..Default::default()
    }
}

impl<L: NigoriFactory + HpkeLibrary> NigoriState<L> {
    /// The default state of the C++ constructor, with empty cryptographers.
    pub fn new(lib: Rc<L>) -> Self {
        let cryptographer = CryptographerImpl::create_empty(lib.clone());
        Self {
            lib,
            cryptographer,
            pending_keys: None,
            passphrase_type: INITIAL_PASSPHRASE_TYPE,
            keystore_migration_time: Time::default(),
            custom_passphrase_time: Time::default(),
            custom_passphrase_key_derivation_params: None,
            encrypt_everything: INITIAL_ENCRYPT_EVERYTHING,
            keystore_keys_cryptographer: KeystoreKeysCryptographer::create_empty(),
            pending_keystore_decryptor_token: None,
            trusted_vault_debug_info: NigoriSpecifics_TrustedVaultDebugInfo::default(),
            cross_user_sharing_public_key: None,
            cross_user_sharing_key_pair_version: None,
        }
    }

    /// `NigoriState::CreateFromLocalProto`: deserialization from the proto that
    /// is stored on disk.
    ///
    /// # Panics
    ///
    /// Panics if the cryptographer data is not valid, as the C++ `CHECK` does.
    pub fn create_from_local_proto(lib: Rc<L>, proto: &NigoriModel) -> Self {
        let cryptographer = CryptographerImpl::from_local_proto(
            lib.clone(),
            proto.cryptographer_data(),
            proto.has_pending_keys(),
        );
        let Some(mut cryptographer) = cryptographer else {
            panic!("the cryptographer data is not valid");
        };

        let mut state = Self::new(lib.clone());
        state.pending_keys = proto.pending_keys.clone();
        state.passphrase_type = proto.passphrase_type();
        // Treat 0 (Unix epoch) as unset to also heal local protos persisted by
        // older versions, which converted unset fields to
        // `base::Time::UnixEpoch()` and wrote them back as 0.
        if proto.keystore_migration_time() != 0 {
            state.keystore_migration_time = proto_time_to_time(proto.keystore_migration_time());
        }
        if proto.custom_passphrase_time() != 0 {
            state.custom_passphrase_time = proto_time_to_time(proto.custom_passphrase_time());
        }
        if let Some(params) = &proto.custom_passphrase_key_derivation_params {
            state.custom_passphrase_key_derivation_params =
                Some(custom_passphrase_key_derivation_params_from_proto(params));
        }
        state.encrypt_everything = proto.encrypt_everything();
        state.keystore_keys_cryptographer = KeystoreKeysCryptographer::from_keystore_keys(
            &*lib,
            &proto
                .keystore_key
                .iter()
                .map(|key| key.as_bytes().to_vec())
                .collect::<Vec<_>>(),
        );
        state.pending_keystore_decryptor_token = proto.pending_keystore_decryptor_token.clone();
        state.trusted_vault_debug_info = proto.trusted_vault_debug_info().clone();
        if let Some(public_key) = &proto.cross_user_sharing_public_key {
            state.cross_user_sharing_public_key = public_key_from_proto(public_key);
            if state.cross_user_sharing_public_key.is_some() {
                let version = public_key.version.unwrap_or(0) as u32;
                state.cross_user_sharing_key_pair_version = Some(version);
                cryptographer.select_primary_cross_user_sharing_key(version);
            }
        }
        state.cryptographer = cryptographer;
        state
    }

    /// `NigoriState::ToLocalProto`: serialization to the proto that is stored on
    /// disk.
    pub fn to_local_proto(&self) -> Result<NigoriModel, BinaryDataNotRepresentable> {
        let mut proto = NigoriModel {
            cryptographer_data: Some(self.cryptographer.to_local_proto()),
            pending_keys: self.pending_keys.clone(),
            passphrase_type: Some(self.passphrase_type),
            ..Default::default()
        };
        if !self.keystore_migration_time.is_null() {
            proto.keystore_migration_time = Some(time_to_proto_time(self.keystore_migration_time));
        }
        if !self.custom_passphrase_time.is_null() {
            proto.custom_passphrase_time = Some(time_to_proto_time(self.custom_passphrase_time));
        }
        if let Some(params) = &self.custom_passphrase_key_derivation_params {
            proto.custom_passphrase_key_derivation_params =
                Some(custom_passphrase_key_derivation_params_to_proto(params)?);
        }
        proto.encrypt_everything = Some(self.encrypt_everything);

        let encrypted_types = if self.encrypt_everything {
            encryptable_user_types()
        } else {
            always_encrypted_user_types()
        };
        for data_type in encrypted_types.iter() {
            if let Some(field_number) = get_specifics_field_number_from_data_type(data_type) {
                proto
                    .encrypted_types_specifics_field_number
                    .push(field_number);
            }
        }
        for keystore_key in self.keystore_keys_cryptographer.keystore_keys() {
            let key = std::str::from_utf8(keystore_key).map_err(|_| BinaryDataNotRepresentable)?;
            proto.keystore_key.push(key.to_string());
        }
        proto.pending_keystore_decryptor_token = self.pending_keystore_decryptor_token.clone();
        proto.trusted_vault_debug_info = Some(self.trusted_vault_debug_info.clone());
        if let (Some(public_key), Some(version)) = (
            &self.cross_user_sharing_public_key,
            self.cross_user_sharing_key_pair_version,
        ) {
            proto.cross_user_sharing_public_key = Some(public_key_to_proto(public_key, version));
        }
        Ok(proto)
    }

    /// `NigoriState::ToSpecificsProto`: serialization to the proto that is sent
    /// to the server.
    pub fn to_specifics_proto(&self) -> NigoriSpecifics {
        let mut specifics = NigoriSpecifics::default();
        if self.cryptographer.can_encrypt() {
            specifics.encryption_keybag = Some(self.cryptographer.export_encrypted_key_bag());
        } else if let Some(pending_keys) = &self.pending_keys {
            // This case is reachable only from the bridge's
            // GetDataForDebugging(), since currently commit is never issued
            // while the bridge has pending keys.
            specifics.encryption_keybag = Some(pending_keys.clone());
        } else {
            // The client received empty NigoriSpecifics and is unable to
            // initialize them (e.g. there are no keystore keys).
            return specifics;
        }

        specifics.keybag_is_frozen = Some(true);
        specifics.encrypt_everything = Some(self.encrypt_everything);
        specifics.passphrase_type = Some(self.passphrase_type.0);
        if self.passphrase_type == NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE {
            debug_assert!(self.custom_passphrase_key_derivation_params.is_some());
            if let Some(params) = &self.custom_passphrase_key_derivation_params {
                update_specifics_from_key_derivation_params(params, &mut specifics);
            }
        }
        if self.passphrase_type == NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE {
            if let Some(token) = &self.pending_keystore_decryptor_token {
                debug_assert!(self.pending_keys.is_some());
                specifics.keystore_decryptor_token = Some(token.clone());
            } else if self.pending_keys.is_none() {
                // The absence of `pending_keys` is required to backfill
                // `keystore_decryptor_token`, because otherwise the primary
                // encryption key is invalidated and `export_primary_key()`
                // cannot be called.
                specifics.keystore_decryptor_token = self
                    .keystore_keys_cryptographer
                    .encrypt_keystore_decryptor_token(&self.cryptographer.export_primary_key());
            }
        }
        if !self.keystore_migration_time.is_null() {
            specifics.keystore_migration_time =
                Some(time_to_proto_time(self.keystore_migration_time));
        }
        if !self.custom_passphrase_time.is_null() {
            specifics.custom_passphrase_time =
                Some(time_to_proto_time(self.custom_passphrase_time));
        }
        specifics.trusted_vault_debug_info = Some(self.trusted_vault_debug_info.clone());
        if let (Some(public_key), Some(version)) = (
            &self.cross_user_sharing_public_key,
            self.cross_user_sharing_key_pair_version,
        ) {
            specifics.cross_user_sharing_public_key =
                Some(public_key_to_proto(public_key, version));
        }
        specifics
    }

    /// `NigoriState::Clone()`: a deep copy.
    pub fn clone_state(&self) -> Self {
        Self {
            lib: self.lib.clone(),
            cryptographer: self.cryptographer.clone(),
            pending_keys: self.pending_keys.clone(),
            passphrase_type: self.passphrase_type,
            keystore_migration_time: self.keystore_migration_time,
            custom_passphrase_time: self.custom_passphrase_time,
            custom_passphrase_key_derivation_params: self
                .custom_passphrase_key_derivation_params
                .clone(),
            encrypt_everything: self.encrypt_everything,
            keystore_keys_cryptographer: self
                .keystore_keys_cryptographer
                .clone_with_factory(&*self.lib),
            pending_keystore_decryptor_token: self.pending_keystore_decryptor_token.clone(),
            trusted_vault_debug_info: self.trusted_vault_debug_info.clone(),
            cross_user_sharing_public_key: self
                .cross_user_sharing_public_key
                .as_ref()
                .map(|key| key.clone_key()),
            cross_user_sharing_key_pair_version: self.cross_user_sharing_key_pair_version,
        }
    }

    /// The data types whose specifics are encrypted in this state.
    pub fn get_encrypted_types(&self) -> DataTypeSet {
        if !self.encrypt_everything {
            always_encrypted_user_types()
        } else {
            encryptable_user_types()
        }
    }

    /// Whether a new cross user sharing key pair must be generated and committed.
    ///
    /// # Panics
    ///
    /// Panics if there is a public key but no key pair version (see
    /// `is_valid_key_pair_state`).
    pub fn needs_generate_cross_user_sharing_key_pair(&self) -> bool {
        if self.pending_keys.is_some() || !self.cryptographer.can_encrypt() {
            // The state of the key pair is unknown while there are pending keys.
            // A cryptographer that is not ready yet is not checked either.
            return false;
        }
        // Generate a new key pair if there is no public key in the local state.
        // This also covers a client that was just upgraded from a version that
        // did not know key pairs.
        if self.cross_user_sharing_public_key.is_none() {
            return true;
        }
        !self.is_valid_key_pair_state()
    }

    /// Whether the implicit passphrase must be migrated. `features` is the
    /// feature list that the C++ code reads with `base::FeatureList::IsEnabled`.
    pub fn needs_implicit_passphrase_migration(&self, features: &FeatureList) -> bool {
        if self.passphrase_type != NigoriSpecifics_PassphraseType::IMPLICIT_PASSPHRASE
            || self.pending_keys.is_some()
            || !self.cryptographer.can_encrypt()
        {
            return false;
        }
        if !self.encrypt_everything && self.keystore_keys_cryptographer.is_empty() {
            return false;
        }
        !features.is_enabled(&SYNC_DISALLOW_IMPLICIT_PASSPHRASE)
            && features.is_enabled(&SYNC_MIGRATE_FROM_IMPLICIT_PASSPHRASE)
    }

    /// `IsValidKeyPairState` in the C++ file.
    ///
    /// # Panics
    ///
    /// Panics if there is a public key but no key pair version, as the C++
    /// `CHECK` does.
    fn is_valid_key_pair_state(&self) -> bool {
        if self.pending_keys.is_some() {
            // Pending keys are not decrypted yet, so the key pair cannot be
            // checked. This is a valid state.
            return true;
        }
        let Some(public_key) = &self.cross_user_sharing_public_key else {
            // The public key is not initialized.
            return false;
        };
        // The key version is guaranteed by `create_from_local_proto`.
        let Some(version) = self.cross_user_sharing_key_pair_version else {
            panic!("the cross user sharing public key has no key pair version");
        };
        if !self.cryptographer.has_cross_user_sharing_key_pair(version) {
            // The private key does not exist for the current public key version.
            return false;
        }
        let key_pair = self.cryptographer.get_cross_user_sharing_key_pair(version);
        // If the public key does not match the private key, a new key pair must
        // be generated and committed. Other clients then apply the new state.
        // This also covers a key pair that is corrupted on the server.
        key_pair.get_raw_public_key(&*self.lib) == public_key.get_raw_public_key()
    }
}

#[cfg(test)]
pub(crate) mod tests;
