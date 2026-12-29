// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/web_package/signed_web_bundles/ecdsa_p256_public_key.h`
//! and `.cc`.
//!
//! The C++ `Create` asks `crypto::keypair::PublicKey::FromEcP256Point` whether
//! the 33 bytes are a point on the curve. That is BoringSSL arithmetic, so it
//! is the trait [`EcP256PointLibrary`], which the caller supplies.

use std::fmt;

/// `crypto::keypair::PublicKey::FromEcP256Point`, as far as this file uses it:
/// whether the bytes are a compressed P-256 point.
pub trait EcP256PointLibrary {
    /// Returns true if `bytes` parse as an EC P-256 point.
    // The name is the C++ name, which other code looks for.
    #[allow(clippy::wrong_self_convention)]
    fn from_ec_p256_point(&self, bytes: &[u8]) -> bool;
}

/// `web_package::EcdsaP256PublicKey`.
///
/// The C++ `std::optional` is `None` only after the mojo default constructor.
/// See [`EcdsaP256PublicKey::from_default_construct_tag`]. The port keeps that
/// state as `None`, and `bytes()` returns `None` for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EcdsaP256PublicKey {
    bytes: Option<[u8; EcdsaP256PublicKey::LENGTH]>,
}

/// The error of `EcdsaP256PublicKey::Create`: the message of the C++
/// `base::unexpected`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcdsaP256CreateError(pub String);

impl fmt::Display for EcdsaP256CreateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl EcdsaP256PublicKey {
    /// `kLength`: the length of the compressed public key.
    pub const LENGTH: usize = 33;

    /// `EcdsaP256PublicKey::Create`. Attempts to parse the bytes as an ECDSA
    /// public key. Returns an instance of this class on success, and an error
    /// message on failure.
    pub fn create(
        library: &impl EcP256PointLibrary,
        bytes: &[u8],
    ) -> Result<Self, EcdsaP256CreateError> {
        if bytes.len() != Self::LENGTH {
            return Err(EcdsaP256CreateError(format!(
                "The ECDSA P-256 public key does not have the correct length. Expected {} \
                 bytes, but received {} bytes.",
                Self::LENGTH,
                bytes.len()
            )));
        }
        if !library.from_ec_p256_point(bytes) {
            return Err(EcdsaP256CreateError(
                "Unable to parse a valid ECDSA P-256 key from the given bytes.".to_owned(),
            ));
        }
        let mut key = [0u8; Self::LENGTH];
        key.copy_from_slice(bytes);
        Ok(Self { bytes: Some(key) })
    }

    /// `bytes()`. `None` only for a key made by
    /// [`EcdsaP256PublicKey::from_default_construct_tag`].
    pub fn bytes(&self) -> Option<&[u8; Self::LENGTH]> {
        self.bytes.as_ref()
    }

    /// `explicit EcdsaP256PublicKey(mojo::DefaultConstruct::Tag)`. The key has
    /// no bytes yet.
    pub const fn from_default_construct_tag() -> Self {
        Self { bytes: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stands in for BoringSSL's point check. It accepts the prefixes 0x02 and
    /// 0x03, as a compressed point must have, and nothing else. It does not
    /// check that the x coordinate is on the curve.
    struct PrefixOnlyPointCheck;

    impl EcP256PointLibrary for PrefixOnlyPointCheck {
        fn from_ec_p256_point(&self, bytes: &[u8]) -> bool {
            matches!(bytes.first(), Some(0x02 | 0x03))
        }
    }

    const ECDSA_P256_PUBLIC_KEY: [u8; 33] = [
        0x03, 0x42, 0x06, 0xc0, 0x35, 0xe5, 0x87, 0x9f, 0xdd, 0x31, 0x51, 0x95, 0x44, 0xfd, 0x8d,
        0x6c, 0x1b, 0xe9, 0x99, 0x11, 0xe8, 0x40, 0x5b, 0xae, 0x6a, 0x36, 0x1b, 0xf5, 0x17, 0x12,
        0xa1, 0x17, 0xe3,
    ];
    const INVALID_SHORT_PUBLIC_KEY: [u8; 32] = [
        0x04, 0x42, 0x06, 0xc0, 0x35, 0xe5, 0x87, 0x9f, 0xdd, 0x31, 0x51, 0x95, 0x44, 0xfd, 0x8d,
        0x6c, 0x1b, 0xe9, 0x99, 0x11, 0xe8, 0x40, 0x5b, 0xae, 0x6a, 0x36, 0x1b, 0xf5, 0x17, 0x12,
        0xa1, 0x17,
    ];
    const INVALID_PUBLIC_KEY: [u8; 33] = [
        0x04, 0x42, 0x06, 0xc0, 0x35, 0xe5, 0x87, 0x9f, 0xdd, 0x31, 0x51, 0x95, 0x44, 0xfd, 0x8d,
        0x6c, 0x1b, 0xe9, 0x99, 0x11, 0xe8, 0x40, 0x5b, 0xae, 0x6a, 0x36, 0x1b, 0xf5, 0x17, 0x12,
        0xa1, 0x17, 0xe3,
    ];

    #[test]
    fn create() {
        let key = EcdsaP256PublicKey::create(&PrefixOnlyPointCheck, &ECDSA_P256_PUBLIC_KEY)
            .expect("valid key");
        assert_eq!(key.bytes(), Some(&ECDSA_P256_PUBLIC_KEY));
        assert_eq!(
            EcdsaP256PublicKey::create(&PrefixOnlyPointCheck, &INVALID_SHORT_PUBLIC_KEY),
            Err(EcdsaP256CreateError(
                "The ECDSA P-256 public key does not have the correct length. Expected 33 \
                 bytes, but received 32 bytes."
                    .to_owned()
            ))
        );
        assert_eq!(
            EcdsaP256PublicKey::create(&PrefixOnlyPointCheck, &INVALID_PUBLIC_KEY),
            Err(EcdsaP256CreateError(
                "Unable to parse a valid ECDSA P-256 key from the given bytes.".to_owned()
            ))
        );
    }

    #[test]
    fn default_construct_has_no_bytes() {
        assert_eq!(
            EcdsaP256PublicKey::from_default_construct_tag().bytes(),
            None
        );
    }
}
