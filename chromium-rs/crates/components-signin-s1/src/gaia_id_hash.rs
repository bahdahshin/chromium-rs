// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/base/gaia_id_hash.h` and `gaia_id_hash.cc`.

use chromium_base::strings::{base64_decode, base64_encode};
use crypto_s1::hash::{sha256, SHA256_SIZE};
use crypto_s1::primitives::Primitives;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// The SHA-256 hash of a Gaia ID, so that the ID itself is not stored.
///
/// The C++ `AbslHashValue` is replaced by the derived `Hash`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GaiaIdHash {
    gaia_id_hash: Vec<u8>,
}

impl GaiaIdHash {
    /// `FromGaiaId`. The hash is computed by `primitives`, since the SHA-256
    /// implementation is not in this crate.
    pub fn from_gaia_id(primitives: &dyn Primitives, gaia_id: &GaiaId) -> GaiaIdHash {
        GaiaIdHash::from_binary(sha256(primitives, gaia_id.as_str().as_bytes()).to_vec())
    }

    /// `FromBinary`. The result is invalid unless the input has the size of a
    /// SHA-256 digest.
    pub fn from_binary(gaia_id_hash: Vec<u8>) -> GaiaIdHash {
        GaiaIdHash { gaia_id_hash }
    }

    /// `FromBase64`. If the input is not well-formed Base64, the result is an
    /// invalid hash with no bytes, as in C++.
    pub fn from_base64(gaia_id_base64_hash: &str) -> GaiaIdHash {
        GaiaIdHash::from_binary(base64_decode(gaia_id_base64_hash).unwrap_or_default())
    }

    /// `ToBinary`.
    pub fn to_binary(&self) -> Vec<u8> {
        self.gaia_id_hash.clone()
    }

    /// `ToBase64`.
    pub fn to_base64(&self) -> String {
        base64_encode(&self.gaia_id_hash)
    }

    /// `IsValid`.
    pub fn is_valid(&self) -> bool {
        self.gaia_id_hash.len() == SHA256_SIZE
    }
}

#[cfg(test)]
mod tests {
    use crypto_s1::hash::HashKind;
    use crypto_s1::primitives::{HashState, HmacState};

    use super::*;

    /// SHA-256 of `user_gaia_id`, computed with `sha256sum`. The C++ test computes
    /// it with `crypto::hash::Sha256`.
    const SHA256_OF_USER_GAIA_ID: [u8; SHA256_SIZE] = [
        0x5a, 0x61, 0xfa, 0xca, 0x06, 0x1e, 0x3b, 0x3c, 0xa9, 0x2c, 0x71, 0x62, 0x35, 0x1c, 0x20,
        0x90, 0x75, 0x70, 0xf3, 0x2c, 0xbf, 0x27, 0xb9, 0x06, 0x7d, 0x00, 0x75, 0xc4, 0xfd, 0x1e,
        0xf3, 0x3c,
    ];

    /// The input of the test: the only SHA-256 input that these tests hash.
    const USER_GAIA_ID: &[u8] = b"user_gaia_id";

    /// A `Primitives` that answers SHA-256 of `user_gaia_id` only. The other
    /// operations are not used by these tests, so they panic if called.
    struct OnlyGaiaIdSha256;

    #[derive(Clone)]
    struct Sha256State {
        data: Vec<u8>,
    }

    impl HashState for Sha256State {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            assert_eq!(
                self.data, USER_GAIA_ID,
                "this fake only knows the hash of the test input"
            );
            SHA256_OF_USER_GAIA_ID.to_vec()
        }

        fn digest_size(&self) -> usize {
            SHA256_SIZE
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(self.clone())
        }
    }

    impl Primitives for OnlyGaiaIdSha256 {
        fn hash_start(&self, kind: HashKind) -> Box<dyn HashState> {
            assert_eq!(kind, HashKind::Sha256);
            Box::new(Sha256State { data: Vec::new() })
        }

        fn hmac_start(&self, _kind: HashKind, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }

        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _out: &mut [u8],
        ) -> bool {
            panic!("HKDF is not used by these tests")
        }

        fn pbkdf2_hmac_sha1(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _iterations: u32,
            _out: &mut [u8],
        ) -> bool {
            panic!("PBKDF2 is not used by these tests")
        }

        fn scrypt(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _params: &crypto_s1::kdf::ScryptParams,
            _out: &mut [u8],
        ) -> bool {
            panic!("scrypt is not used by these tests")
        }

        fn aes_cbc_encrypt(&self, _key: &[u8], _iv: &[u8; 16], _plaintext: &[u8]) -> Vec<u8> {
            panic!("AES is not used by these tests")
        }

        fn aes_cbc_decrypt(
            &self,
            _key: &[u8],
            _iv: &[u8; 16],
            _ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            panic!("AES is not used by these tests")
        }

        fn aes_ctr(
            &self,
            _key: &[u8],
            _counter: &[u8; 16],
            _input: &[u8],
            _output: &mut [u8],
        ) -> bool {
            panic!("AES is not used by these tests")
        }

        fn clear_errors(&self) {}
    }

    fn user_gaia_id() -> GaiaId {
        GaiaId::new("user_gaia_id".to_string())
    }

    #[test]
    fn should_be_deterministic() {
        let gaia_id = user_gaia_id();
        let gaia_id_hash1 = GaiaIdHash::from_gaia_id(&OnlyGaiaIdSha256, &gaia_id);
        let gaia_id_hash2 = GaiaIdHash::from_gaia_id(&OnlyGaiaIdSha256, &gaia_id);
        assert_eq!(gaia_id_hash1.to_binary(), gaia_id_hash2.to_binary());
        assert_eq!(gaia_id_hash1.to_base64(), gaia_id_hash2.to_base64());
        assert_eq!(gaia_id_hash1, gaia_id_hash2);
    }

    #[test]
    fn should_hash() {
        let gaia_id = user_gaia_id();
        let expected_hash = SHA256_OF_USER_GAIA_ID.to_vec();
        let expected_base64 = base64_encode(&expected_hash);

        let hash = GaiaIdHash::from_gaia_id(&OnlyGaiaIdSha256, &gaia_id);
        assert_eq!(expected_hash, hash.to_binary());
        assert_eq!(expected_base64, hash.to_base64());
    }

    #[test]
    fn should_base64_encode_decode() {
        let gaia_id = user_gaia_id();
        let hash1 = GaiaIdHash::from_gaia_id(&OnlyGaiaIdSha256, &gaia_id);
        let hash2 = GaiaIdHash::from_base64(&hash1.to_base64());
        assert_eq!(hash1, hash2);
    }

    #[test]
    fn should_be_invalid() {
        // Hash must be of length crypto::hash::kSha256Size.
        let hash1 = GaiaIdHash::from_binary(b"too_short_hash".to_vec());
        assert!(!hash1.is_valid());

        let hash2 = GaiaIdHash::from_base64("invalid_base64");
        assert!(!hash2.is_valid());
    }
}
