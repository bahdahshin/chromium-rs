// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The encrypted symmetric key that protects the metadata of a Nearby Share
//! certificate, with the salt that was used to encrypt it.

/// `kNearbyShareNumBytesMetadataEncryptionKeySalt` from
/// `chrome/browser/nearby_sharing/certificates/constants.h`.
pub const NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY_SALT: usize = 2;

/// `kNearbyShareNumBytesMetadataEncryptionKey` from the same header.
pub const NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY: usize = 14;

/// Holds the encrypted symmetric key, the key used to encrypt user and device
/// metadata, and the salt used to encrypt the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NearbyShareEncryptedMetadataKey {
    salt: [u8; NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY_SALT],
    encrypted_key: [u8; NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY],
}

impl NearbyShareEncryptedMetadataKey {
    /// Copies the salt and the encrypted key.
    pub fn new(
        salt: &[u8; NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY_SALT],
        encrypted_key: &[u8; NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY],
    ) -> Self {
        Self {
            salt: *salt,
            encrypted_key: *encrypted_key,
        }
    }

    /// The salt that was used to encrypt the key.
    pub fn salt(&self) -> &[u8; NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY_SALT] {
        &self.salt
    }

    /// The encrypted metadata key.
    pub fn encrypted_key(&self) -> &[u8; NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY] {
        &self.encrypted_key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_the_cpp_constants() {
        assert_eq!(NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY_SALT, 2);
        assert_eq!(NEARBY_SHARE_NUM_BYTES_METADATA_ENCRYPTION_KEY, 14);
    }

    #[test]
    fn stores_and_returns_salt_and_key() {
        let salt = [1_u8, 2];
        let key = [7_u8; 14];
        let metadata_key = NearbyShareEncryptedMetadataKey::new(&salt, &key);
        assert_eq!(metadata_key.salt(), &[1, 2]);
        assert_eq!(metadata_key.encrypted_key(), &key);
    }

    #[test]
    fn copies_are_equal_and_independent() {
        let salt = [9_u8, 8];
        let key = [3_u8; 14];
        let original = NearbyShareEncryptedMetadataKey::new(&salt, &key);
        let copy = original;
        assert_eq!(original, copy);
        assert_eq!(copy.salt(), &[9, 8]);
    }
}
