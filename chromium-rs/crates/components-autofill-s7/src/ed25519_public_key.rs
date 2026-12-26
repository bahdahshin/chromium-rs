// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/web_package/signed_web_bundles/ed25519_public_key.h` and
//! `.cc`.
//!
//! `Create` only checks the length. The C++ file has a `static_assert` that
//! `kLength` equals BoringSSL's `ED25519_PUBLIC_KEY_LEN` from `curve25519.h`.
//! That header is not in the source tree, so the value 32 is not compared with
//! it. The port uses 32 for `kLength` only.

/// `Ed25519PublicKey::kLength`. The C++ name of the BoringSSL value is
/// `ED25519_PUBLIC_KEY_LEN`, which is not compared here.
pub const ED25519_PUBLIC_KEY_LENGTH: usize = 32;

/// `web_package::Ed25519PublicKey`.
///
/// The C++ `std::optional` is `None` only after the mojo default constructor
/// (`mojo::DefaultConstruct::Tag`), which StructTraits use before they fill in
/// the key. The port keeps that state as `None` and `bytes()` returns `None`
/// for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ed25519PublicKey {
    bytes: Option<[u8; ED25519_PUBLIC_KEY_LENGTH]>,
}

impl Ed25519PublicKey {
    /// `Ed25519PublicKey::Create(base::span<const uint8_t>)`: fails with the
    /// C++ message when `key` is not 32 bytes long.
    pub fn create(key: &[u8]) -> Result<Self, String> {
        match <[u8; ED25519_PUBLIC_KEY_LENGTH]>::try_from(key) {
            Ok(fixed) => Ok(Self::create_fixed(&fixed)),
            Err(_) => Err(format!(
                "The Ed25519 public key does not have the correct length. Expected {} \
                 bytes, but received {} bytes.",
                ED25519_PUBLIC_KEY_LENGTH,
                key.len()
            )),
        }
    }

    /// `Ed25519PublicKey::Create(base::span<const uint8_t, kLength>)`.
    pub fn create_fixed(key: &[u8; ED25519_PUBLIC_KEY_LENGTH]) -> Self {
        Self { bytes: Some(*key) }
    }

    /// `bytes()`. `None` only for a key made by
    /// [`Ed25519PublicKey::from_default_construct_tag`].
    pub fn bytes(&self) -> Option<&[u8; ED25519_PUBLIC_KEY_LENGTH]> {
        self.bytes.as_ref()
    }

    /// `explicit Ed25519PublicKey(mojo::DefaultConstruct::Tag)`, and the
    /// private default constructor that the mojo traits test uses. The key has
    /// no bytes yet.
    pub const fn from_default_construct_tag() -> Self {
        Self { bytes: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUBLIC_KEY1: [u8; 32] = [
        0x01, 0x23, 0x43, 0x43, 0x33, 0x42, 0x7A, 0x14, 0x42, 0x14, 0xa2, 0xb6, 0xc2, 0xd9, 0xf2,
        0x02, 0x03, 0x42, 0x18, 0x10, 0x12, 0x26, 0x62, 0x88, 0xf6, 0xa3, 0xa5, 0x47, 0x14, 0x69,
        0x00, 0x73,
    ];
    const PUBLIC_KEY2: [u8; 32] = [
        0x02, 0x23, 0x43, 0x43, 0x33, 0x42, 0x7A, 0x14, 0x42, 0x14, 0xa2, 0xb6, 0xc2, 0xd9, 0xf2,
        0x02, 0x03, 0x42, 0x18, 0x10, 0x12, 0x26, 0x62, 0x88, 0xf6, 0xa3, 0xa5, 0x47, 0x14, 0x69,
        0x00, 0x73,
    ];

    #[test]
    fn valid_public_key() {
        let public_key1 = Ed25519PublicKey::create(&PUBLIC_KEY1).expect("valid length");
        assert_eq!(public_key1.bytes(), Some(&PUBLIC_KEY1));
    }

    #[test]
    fn comparators() {
        let public_key1 = Ed25519PublicKey::create_fixed(&PUBLIC_KEY1);
        let public_key2 = Ed25519PublicKey::create_fixed(&PUBLIC_KEY2);
        assert!(public_key1 == public_key1);
        assert!(public_key1 != public_key2);
        assert!(!(public_key1 == public_key2));
        assert!(!(public_key1 != public_key1));
    }

    #[test]
    fn invalid_public_key() {
        let mut invalid_public_key = PUBLIC_KEY1.to_vec();
        // Make the key one byte too long.
        invalid_public_key.push(0xff);
        assert!(Ed25519PublicKey::create(&invalid_public_key).is_err());
    }

    #[test]
    fn invalid_length_message() {
        assert_eq!(
            Ed25519PublicKey::create(&[1, 2, 3]).err(),
            Some(
                "The Ed25519 public key does not have the correct length. Expected 32 \
                 bytes, but received 3 bytes."
                    .to_owned()
            )
        );
    }

    #[test]
    fn default_construct_has_no_bytes() {
        assert_eq!(Ed25519PublicKey::from_default_construct_tag().bytes(), None);
    }
}
