// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_key_and_version.h` and
//! `.cc`.
//!
//! The versions are computed with wrapping arithmetic. The C++ adds and
//! subtracts `int`s, so an overflow there is not defined.

/// `TrustedVaultKeyAndVersion`: a shared key of a security domain with its
/// version (also called the key epoch on the server).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedVaultKeyAndVersion {
    /// Raw shared key bytes.
    pub key: Vec<u8>,
    /// Key version (epoch) assigned by the security domain service.
    pub version: i32,
}

impl TrustedVaultKeyAndVersion {
    /// The C++ constructor `TrustedVaultKeyAndVersion(std::vector<uint8_t>
    /// key, int version)`.
    pub fn new(key: Vec<u8>, version: i32) -> Self {
        Self { key, version }
    }
}

/// `GetTrustedVaultKeysWithVersions`: the keys with versions, given that the
/// versions are sequential and the last key has `last_key_version`. Returns
/// an empty vector for no keys.
pub fn get_trusted_vault_keys_with_versions(
    trusted_vault_keys: &[Vec<u8>],
    last_key_version: i32,
) -> Vec<TrustedVaultKeyAndVersion> {
    if trusted_vault_keys.is_empty() {
        return Vec::new();
    }
    let len = i32::try_from(trusted_vault_keys.len()).unwrap_or(i32::MAX);
    let first_key_version = last_key_version.wrapping_sub(len).wrapping_add(1);
    trusted_vault_keys
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let offset = i32::try_from(i).unwrap_or(i32::MAX);
            TrustedVaultKeyAndVersion::new(key.clone(), first_key_version.wrapping_add(offset))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality() {
        let key1 = TrustedVaultKeyAndVersion::new(vec![1, 2, 3], 5);
        let key1_copy = TrustedVaultKeyAndVersion::new(vec![1, 2, 3], 5);
        let different_key = TrustedVaultKeyAndVersion::new(vec![1, 2, 4], 5);
        let different_version = TrustedVaultKeyAndVersion::new(vec![1, 2, 3], 6);
        assert_eq!(key1, key1_copy);
        assert_ne!(key1, different_key);
        assert_ne!(key1, different_version);
    }

    #[test]
    fn get_trusted_vault_keys_with_versions_empty() {
        assert!(get_trusted_vault_keys_with_versions(&[], 10).is_empty());
        assert!(get_trusted_vault_keys_with_versions(&[], i32::MAX).is_empty());
    }

    #[test]
    fn get_trusted_vault_keys_with_versions_single_key() {
        let key = vec![1, 2, 3, 4];
        assert_eq!(
            get_trusted_vault_keys_with_versions(std::slice::from_ref(&key), 7),
            vec![TrustedVaultKeyAndVersion::new(key, 7)]
        );
    }

    #[test]
    fn get_trusted_vault_keys_with_versions_multiple_sequential_keys() {
        let keys = vec![vec![1, 2], vec![3, 4], vec![5, 6]];
        assert_eq!(
            get_trusted_vault_keys_with_versions(&keys, 12),
            vec![
                TrustedVaultKeyAndVersion::new(vec![1, 2], 10),
                TrustedVaultKeyAndVersion::new(vec![3, 4], 11),
                TrustedVaultKeyAndVersion::new(vec![5, 6], 12),
            ]
        );
    }
}
