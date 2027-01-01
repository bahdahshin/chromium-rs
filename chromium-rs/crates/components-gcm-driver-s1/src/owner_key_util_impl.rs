// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ownership/owner_key_util_impl.h` and `.cc`.
//!
//! The NSS calls (`PK11_GenerateKeyPair`, `FindNSSKeyFromPublicKeyInfoInSlot`
//! and `SECKEY_GetPrivateKeyType`) need NSS, which is not in the tree. They are
//! the trait [`NssKeyOps`], which the caller supplies. The logic around them
//! (the key size and exponent, and the RSA check of a found key) is in
//! [`OwnerKeyUtilImpl`].

use std::path::PathBuf;

use components_page_content_annotations_s1::owner_key_util::{OwnerKeyUtil, PublicKey};

/// The RSA modulus size of the owner key, in bits.
pub const KEY_SIZE_IN_BITS: u16 = 2048;

/// The RSA public exponent of the owner key: 65537.
pub const RSA_PUBLIC_EXPONENT: u64 = 65537;

/// The NSS calls that the owner key code makes. NSS is not in the tree, so the
/// caller supplies them.
pub trait NssKeyOps {
    /// `PK11SlotInfo`.
    type Slot;
    /// `SECKEYPrivateKey`, as held by `crypto::ScopedSECKEYPrivateKey`.
    type Key: Send + Sync + 'static;

    /// `PK11_GenerateKeyPair(slot, CKM_RSA_PKCS_KEY_PAIR_GEN, &param, ...)` with
    /// `param.keySizeInBits` and `param.pe`, as permanent and sensitive keys.
    /// Returns the private key, or `None` on failure. The public key is not
    /// returned, as the C++ code drops it.
    fn generate_rsa_key_pair(
        &self,
        slot: &Self::Slot,
        key_size_in_bits: u16,
        public_exponent: u64,
    ) -> Option<Self::Key>;

    /// `crypto::FindNSSKeyFromPublicKeyInfoInSlot(key, slot)`: the private key
    /// that belongs to the DER public key info `public_key_info`, if it is in
    /// `slot`.
    fn find_private_key_from_public_key_info(
        &self,
        public_key_info: &[u8],
        slot: &Self::Slot,
    ) -> Option<Self::Key>;

    /// Whether `SECKEY_GetPrivateKeyType(key)` is `rsaKey`.
    fn is_rsa_private_key(&self, key: &Self::Key) -> bool;
}

/// Reads and checks the owner public key file, and creates owner key pairs
/// through the NSS calls `N`.
#[derive(Debug)]
pub struct OwnerKeyUtilImpl<N: NssKeyOps> {
    /// The file that holds the public key.
    public_key_file: PathBuf,
    /// The NSS calls.
    nss: N,
}

impl<N: NssKeyOps> OwnerKeyUtilImpl<N> {
    /// `OwnerKeyUtilImpl(public_key_file)`, with the NSS calls `nss`.
    pub fn new(public_key_file: PathBuf, nss: N) -> Self {
        Self {
            public_key_file,
            nss,
        }
    }
}

impl<N: NssKeyOps> OwnerKeyUtil for OwnerKeyUtilImpl<N> {
    type Slot = N::Slot;
    type Key = N::Key;

    /// `ImportPublicKey()`. Returns `None` if the file is missing, empty, too
    /// big for NSS (over `i32::MAX` bytes), or cannot be read in full.
    fn import_public_key(&self) -> Option<PublicKey> {
        let file_size = std::fs::metadata(&self.public_key_file).ok()?.len();
        if file_size > i32::MAX as u64 {
            return None;
        }
        if file_size == 0 {
            return None;
        }
        let key_data = std::fs::read(&self.public_key_file).ok()?;
        if key_data.len() as u64 != file_size {
            return None;
        }
        Some(PublicKey::new(true, key_data))
    }

    /// `GenerateKeyPair(slot)`: a 2048-bit RSA key pair with exponent 65537,
    /// through the NSS calls. The C++ `DCHECK(slot)` is not needed: `slot` is a
    /// reference.
    fn generate_key_pair(&self, slot: &Self::Slot) -> Option<Self::Key> {
        self.nss
            .generate_rsa_key_pair(slot, KEY_SIZE_IN_BITS, RSA_PUBLIC_EXPONENT)
    }

    /// `FindPrivateKeyInSlot(key, slot)`: the private key for `key` in `slot`,
    /// if it is an RSA key. The C++ null check of `slot` is not needed: `slot`
    /// is a reference.
    fn find_private_key_in_slot(&self, key: &[u8], slot: &Self::Slot) -> Option<Self::Key> {
        let private_key = self.nss.find_private_key_from_public_key_info(key, slot)?;
        if !self.nss.is_rsa_private_key(&private_key) {
            return None;
        }
        Some(private_key)
    }

    /// `IsPublicKeyPresent()`: `base::PathExists` on the key file.
    fn is_public_key_present(&self) -> bool {
        self.public_key_file.exists()
    }
}

#[cfg(test)]
mod tests;
