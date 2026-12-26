// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/cross_user_sharing_public_key.h` and `.cc`.

/// The length of an X25519 public value in bytes (RFC 7748). This is
/// `X25519_PUBLIC_VALUE_LEN` of BoringSSL.
pub const X25519_PUBLIC_VALUE_LEN: usize = 32;

/// The public key that other users share with, as an X25519 public value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrossUserSharingPublicKey {
    public_key: [u8; X25519_PUBLIC_VALUE_LEN],
}

impl CrossUserSharingPublicKey {
    /// Imports a public key. `None` if `public_key` does not have the length of
    /// an X25519 public value.
    pub fn create_by_import(public_key: &[u8]) -> Option<Self> {
        <[u8; X25519_PUBLIC_VALUE_LEN]>::try_from(public_key)
            .ok()
            .map(|public_key| Self { public_key })
    }

    pub fn get_raw_public_key(&self) -> [u8; X25519_PUBLIC_VALUE_LEN] {
        self.public_key
    }

    /// The copy of the key. It always succeeds.
    pub fn clone_key(&self) -> Self {
        *self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_raw_cross_user_sharing_public_key_should_always_succeed() {
        let key = vec![0xDE; X25519_PUBLIC_VALUE_LEN];
        let public_key = CrossUserSharingPublicKey::create_by_import(&key);
        let Some(public_key) = public_key else {
            panic!("a key of the right length must import");
        };
        assert_eq!(key, public_key.get_raw_public_key());
    }

    #[test]
    fn create_by_import_should_fail_on_longer_keys() {
        let key = vec![0u8; X25519_PUBLIC_VALUE_LEN * 2];
        assert!(CrossUserSharingPublicKey::create_by_import(&key).is_none());
    }

    #[test]
    fn create_by_import_should_fail_on_shorter_keys() {
        let key = vec![0u8; X25519_PUBLIC_VALUE_LEN - 1];
        assert!(CrossUserSharingPublicKey::create_by_import(&key).is_none());
    }

    #[test]
    fn clone_should_always_succeed() {
        let key = vec![0xDE; X25519_PUBLIC_VALUE_LEN];
        let Some(public_key) = CrossUserSharingPublicKey::create_by_import(&key) else {
            panic!("a key of the right length must import");
        };
        let clone = public_key.clone_key();
        assert_eq!(key, public_key.get_raw_public_key());
        assert_eq!(key, clone.get_raw_public_key());
    }
}
