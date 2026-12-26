// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/cryptographer_impl.h` and `.cc`.
//!
//! The C++ class holds the key bag, the cross user sharing keys and the
//! primary keys, and it reads the BoringSSL functions through globals. Here the
//! class is generic over the library `L`, which is both the Nigori key factory
//! ([`NigoriFactory`]) and the key and HPKE library ([`HpkeLibrary`]). The
//! library is shared by [`Rc`], because the [`Cryptographer`] methods that
//! decrypt across users need it, and the methods of the C++ class do not take
//! it as an argument. Methods that make keys take the library as an argument,
//! as `KeystoreKeysCryptographer` in `components-password-manager-s3` does.
//!
//! The C++ `CHECK` calls are `assert!`, and the C++ `DCHECK` calls are
//! `debug_assert!`.

use std::rc::Rc;

use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::nigori_local_data::CryptographerData;
use chromium_proto::components::sync::protocol::nigori_specifics::{EncryptionKeys, NigoriKey};
use components_sync_s3::engine::cryptographer::{CrossUserSharingAuthEncryptedData, Cryptographer};
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;
use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;
use components_sync_s4::nigori::nigori_key_bag::{NigoriFactory, NigoriKeyBag};
use crypto_s2::hpke::HpkeLibrary;
use crypto_s2::keypair::KeyLibrary;

/// The keys of the user that encrypt and decrypt sync data.
///
/// The keybag holds all known keys, and the primary encryption key is in the
/// keybag whenever the keybag is not empty. The primary key can be invalidated
/// temporarily, while pending keys wait for decryption.
pub struct CryptographerImpl<L>
where
    L: NigoriFactory + HpkeLibrary,
{
    /// The library that makes and uses the keys.
    lib: Rc<L>,
    /// `key_bag_`: the keys we know about.
    key_bag: NigoriKeyBag<L::Nigori>,
    /// `primary_encryption_key_name_`. Empty if and only if `key_bag` is empty.
    /// Otherwise it names a key of `key_bag`.
    primary_encryption_key_name: String,
    /// `primary_encryption_key_invalidated_`.
    primary_encryption_key_invalidated: bool,
    /// `primary_cross_user_sharing_key_version_`: the version of the key pair
    /// that encrypts for cross user sharing.
    primary_cross_user_sharing_key_version: Option<u32>,
    /// `cross_user_sharing_keys_`: the cross user sharing key pairs we know.
    cross_user_sharing_keys: CrossUserSharingKeys<<L as KeyLibrary>::Key>,
}

impl<L> CryptographerImpl<L>
where
    L: NigoriFactory + HpkeLibrary,
{
    fn new(
        lib: Rc<L>,
        key_bag: NigoriKeyBag<L::Nigori>,
        primary_encryption_key_name: String,
        primary_encryption_key_invalidated: bool,
        cross_user_sharing_keys: CrossUserSharingKeys<<L as KeyLibrary>::Key>,
        primary_cross_user_sharing_key_version: Option<u32>,
    ) -> Self {
        if primary_encryption_key_name.is_empty() {
            assert_eq!(key_bag.size(), 0);
        } else {
            assert!(key_bag.has_key(&primary_encryption_key_name));
        }
        Self {
            lib,
            key_bag,
            primary_encryption_key_name,
            primary_encryption_key_invalidated,
            primary_cross_user_sharing_key_version,
            cross_user_sharing_keys,
        }
    }

    /// `CryptographerImpl::CreateEmpty`.
    pub fn create_empty(lib: Rc<L>) -> Self {
        Self::new(
            lib,
            NigoriKeyBag::create_empty(),
            String::new(),
            false,
            CrossUserSharingKeys::create_empty(),
            None,
        )
    }

    /// `CryptographerImpl::FromSingleKeyForTesting`. The C++ default derivation
    /// parameters are `KeyDerivationParams::CreateForPbkdf2()`, which the caller
    /// passes here.
    ///
    /// # Panics
    ///
    /// Panics if the key cannot be derived, as the C++ `CHECK` does.
    pub fn from_single_key_for_testing(
        lib: Rc<L>,
        passphrase: &[u8],
        derivation_params: &KeyDerivationParams,
    ) -> Self {
        let mut cryptographer = Self::create_empty(lib);
        let key_name =
            cryptographer.rotate_primary_key_by_derivation(passphrase, derivation_params);
        assert!(!key_name.is_empty());
        cryptographer
    }

    /// `CryptographerImpl::FromLocalProto`. Returns `None` if `proto` is not
    /// valid (see [`CryptographerImpl::is_local_proto_valid`]).
    pub fn from_local_proto(
        lib: Rc<L>,
        proto: &CryptographerData,
        primary_encryption_key_invalidated: bool,
    ) -> Option<Self> {
        if !Self::is_local_proto_valid(&lib, proto) {
            return None;
        }
        let key_bag = NigoriKeyBag::create_from_proto(&*lib, proto.key_bag());
        let cross_user_sharing_keys =
            CrossUserSharingKeys::create_from_proto(&*lib, proto.cross_user_sharing_keys());
        Some(Self::new(
            lib,
            key_bag,
            proto.primary_key_name().to_string(),
            primary_encryption_key_invalidated,
            cross_user_sharing_keys,
            None,
        ))
    }

    /// `CryptographerImpl::IsLocalProtoValid`. `proto` is valid if its primary
    /// key is in its keybag, or if it has no primary key and no keys.
    pub fn is_local_proto_valid(lib: &L, proto: &CryptographerData) -> bool {
        if proto.primary_key_name().is_empty() {
            return proto.key_bag().key.is_empty();
        }
        NigoriKeyBag::create_from_proto(lib, proto.key_bag()).has_key(proto.primary_key_name())
    }

    /// `CryptographerImpl::ToLocalProto`: the full state, for local storage.
    pub fn to_local_proto(&self) -> CryptographerData {
        CryptographerData {
            key_bag: Some(self.key_bag.to_proto()),
            primary_key_name: Some(self.primary_encryption_key_name.clone()),
            cross_user_sharing_keys: Some(self.cross_user_sharing_keys.to_proto()),
            ..Default::default()
        }
    }

    /// `CryptographerImpl::ExportEncryptedKeyBag`: the keys, encrypted with the
    /// primary key, for the sync protocol.
    ///
    /// # Panics
    ///
    /// Panics if the cryptographer cannot encrypt, as the C++ `CHECK` does.
    pub fn export_encrypted_key_bag(&self) -> EncryptedData {
        assert!(self.can_encrypt());

        let keys_for_encryption = EncryptionKeys {
            key: self.key_bag.to_proto().key,
            cross_user_sharing_private_key: self.cross_user_sharing_keys.to_proto().private_key,
            ..Default::default()
        };

        let mut encrypted = EncryptedData::default();
        let success = Cryptographer::encrypt(self, &keys_for_encryption, &mut encrypted);
        assert!(success);
        encrypted
    }

    /// `CryptographerImpl::RotatePrimaryKeyByDerivation`. Derives a key from
    /// `passphrase`, adds it, and makes it the primary key. Returns its name. A
    /// key that is already known is selected again.
    ///
    /// # Panics
    ///
    /// Panics if the key cannot be made, as the C++ `CHECK` does.
    pub fn rotate_primary_key_by_derivation(
        &mut self,
        passphrase: &[u8],
        derivation_params: &KeyDerivationParams,
    ) -> String {
        let key_name = self
            .key_bag
            .add_key(&*self.lib, derivation_params, passphrase);
        assert!(!key_name.is_empty());
        self.select_primary_encryption_key(&key_name);
        key_name
    }

    /// `CryptographerImpl::SetCrossUserSharingKeyPair`. Replaces any key pair of
    /// `version`.
    pub fn set_cross_user_sharing_key_pair(
        &mut self,
        key_pair: CrossUserSharingPublicPrivateKeyPair<<L as KeyLibrary>::Key>,
        version: u32,
    ) {
        self.cross_user_sharing_keys.set_key_pair(key_pair, version);
    }

    /// `CryptographerImpl::EmplaceKeysFrom`: adds the keys of `key_bag` that
    /// are not known. Does not change the primary key.
    fn emplace_keys_from(&mut self, key_bag: &NigoriKeyBag<L::Nigori>) {
        self.key_bag.add_all_unknown_keys_from(&*self.lib, key_bag);
    }

    /// `CryptographerImpl::TryFollowRemoteKeyRotation`. Adds the keys of
    /// `new_key_bag` and selects `new_primary_key_name`. If
    /// `enforce_key_continuity` is true and there was a primary key, the new
    /// keybag must have it too, and otherwise nothing changes and this returns
    /// false.
    ///
    /// # Panics
    ///
    /// Panics if `new_primary_key_name` is empty, or is not in `new_key_bag`, as
    /// the C++ `CHECK` does.
    #[must_use]
    pub fn try_follow_remote_key_rotation(
        &mut self,
        new_key_bag: &NigoriKeyBag<L::Nigori>,
        new_primary_key_name: &str,
        enforce_key_continuity: bool,
    ) -> bool {
        assert!(!new_primary_key_name.is_empty());
        assert!(new_key_bag.has_key(new_primary_key_name));
        if enforce_key_continuity
            && !self.primary_encryption_key_name.is_empty()
            && !new_key_bag.has_key(&self.primary_encryption_key_name)
        {
            return false;
        }
        self.emplace_keys_from(new_key_bag);
        self.select_primary_encryption_key(new_primary_key_name);
        true
    }

    /// `CryptographerImpl::ReplaceCrossUserSharingKeys`. Drops the key pairs
    /// and the selected version.
    pub fn replace_cross_user_sharing_keys(
        &mut self,
        keys: CrossUserSharingKeys<<L as KeyLibrary>::Key>,
    ) {
        self.cross_user_sharing_keys = keys;
        self.primary_cross_user_sharing_key_version = None;
    }

    /// `CryptographerImpl::SelectPrimaryEncryptionKey`. If the primary key was
    /// invalidated, this makes it valid again.
    fn select_primary_encryption_key(&mut self, key_name: &str) {
        debug_assert!(!key_name.is_empty());
        debug_assert!(self.key_bag.has_key(key_name));
        self.primary_encryption_key_name = key_name.to_string();
        self.primary_encryption_key_invalidated = false;
    }

    /// `CryptographerImpl::InvalidatePrimaryEncryptionKey`. The name of the
    /// primary key is kept.
    pub fn invalidate_primary_encryption_key(&mut self) {
        self.primary_encryption_key_invalidated = true;
    }

    /// `CryptographerImpl::ClearAllKeys`: the cryptographer becomes the one of
    /// [`CryptographerImpl::create_empty`].
    pub fn clear_all_keys(&mut self) {
        self.primary_encryption_key_name.clear();
        self.primary_encryption_key_invalidated = false;
        self.key_bag = NigoriKeyBag::create_empty();
        self.primary_cross_user_sharing_key_version = None;
        self.cross_user_sharing_keys = CrossUserSharingKeys::create_empty();
    }

    /// `CryptographerImpl::HasKey`.
    pub fn has_key(&self, key_name: &str) -> bool {
        self.key_bag.has_key(key_name)
    }

    /// `CryptographerImpl::HasCrossUserSharingKeyPair`.
    pub fn has_cross_user_sharing_key_pair(&self, key_pair_version: u32) -> bool {
        self.cross_user_sharing_keys.has_key_pair(key_pair_version)
    }

    /// `CryptographerImpl::CrossUserSharingKeyPairSizeForMetrics`.
    pub fn cross_user_sharing_key_pair_size_for_metrics(&self) -> usize {
        self.cross_user_sharing_keys.size()
    }

    /// `CryptographerImpl::GetCrossUserSharingKeyPair`.
    ///
    /// # Panics
    ///
    /// Panics if there is no key pair of `version`, as the C++ `CHECK` does.
    pub fn get_cross_user_sharing_key_pair(
        &self,
        version: u32,
    ) -> &CrossUserSharingPublicPrivateKeyPair<<L as KeyLibrary>::Key> {
        self.cross_user_sharing_keys.get_key_pair(version)
    }

    /// `CryptographerImpl::SelectPrimaryCrossUserSharingKey`.
    pub fn select_primary_cross_user_sharing_key(&mut self, version: u32) {
        self.primary_cross_user_sharing_key_version = Some(version);
    }

    /// `CryptographerImpl::ExportPrimaryKey`: the primary key, as it is
    /// exported.
    ///
    /// # Panics
    ///
    /// Panics if the cryptographer cannot encrypt, as the C++ `DCHECK` requires.
    pub fn export_primary_key(&self) -> NigoriKey {
        debug_assert!(self.can_encrypt());
        self.key_bag.export_key(&self.primary_encryption_key_name)
    }

    /// `CryptographerImpl::KeyBagSizeForTesting`.
    pub fn key_bag_size_for_testing(&self) -> usize {
        self.key_bag.size()
    }
}

impl<L> Clone for CryptographerImpl<L>
where
    L: NigoriFactory + HpkeLibrary,
{
    /// `CryptographerImpl::Clone`. Each key is made again from the library.
    fn clone(&self) -> Self {
        Self {
            lib: self.lib.clone(),
            key_bag: self.key_bag.clone_bag(&*self.lib),
            primary_encryption_key_name: self.primary_encryption_key_name.clone(),
            primary_encryption_key_invalidated: self.primary_encryption_key_invalidated,
            primary_cross_user_sharing_key_version: self.primary_cross_user_sharing_key_version,
            cross_user_sharing_keys: self.cross_user_sharing_keys.clone_keys(&*self.lib),
        }
    }
}

impl<L> Cryptographer for CryptographerImpl<L>
where
    L: NigoriFactory + HpkeLibrary,
{
    fn can_encrypt(&self) -> bool {
        !self.primary_encryption_key_invalidated && !self.primary_encryption_key_name.is_empty()
    }

    fn can_decrypt(&self, encrypted: &EncryptedData) -> bool {
        self.key_bag.has_key(encrypted.key_name())
    }

    fn get_primary_encryption_key_name(&self) -> String {
        if self.primary_encryption_key_invalidated {
            return String::new();
        }
        self.primary_encryption_key_name.clone()
    }

    fn encrypt_string(&self, decrypted: &[u8], encrypted: &mut EncryptedData) -> bool {
        *encrypted = EncryptedData::default();
        if !self.can_encrypt() {
            return false;
        }
        *encrypted = self
            .key_bag
            .encrypt_with_key(&self.primary_encryption_key_name, decrypted);
        true
    }

    fn decrypt_to_bytes(&self, encrypted: &EncryptedData, decrypted: &mut Vec<u8>) -> bool {
        self.key_bag.decrypt(encrypted, decrypted)
    }

    fn auth_encrypt_for_cross_user_sharing(
        &self,
        plaintext: &[u8],
        recipient_public_key: &[u8],
    ) -> Option<CrossUserSharingAuthEncryptedData> {
        // The C++ code logs why the key pair is not available (VLOG(1)).
        let version = self.primary_cross_user_sharing_key_version?;
        if !self.cross_user_sharing_keys.has_key_pair(version) {
            return None;
        }
        let encryption_key_pair = self.cross_user_sharing_keys.get_key_pair(version);
        let encrypted_data = encryption_key_pair.hpke_auth_encrypt(
            &*self.lib,
            plaintext,
            recipient_public_key,
            &[],
        )?;
        Some(CrossUserSharingAuthEncryptedData::new(
            encrypted_data,
            version,
        ))
    }

    fn auth_decrypt_for_cross_user_sharing(
        &self,
        encrypted_data: &[u8],
        sender_public_key: &[u8],
        recipient_key_version: u32,
    ) -> Option<Vec<u8>> {
        if !self
            .cross_user_sharing_keys
            .has_key_pair(recipient_key_version)
        {
            return None;
        }
        let decryption_key_pair = self
            .cross_user_sharing_keys
            .get_key_pair(recipient_key_version);
        decryption_key_pair.hpke_auth_decrypt(&*self.lib, encrypted_data, sender_public_key, &[])
    }
}

#[cfg(test)]
mod tests;
