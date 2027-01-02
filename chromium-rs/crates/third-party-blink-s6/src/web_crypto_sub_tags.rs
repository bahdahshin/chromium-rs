// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/bindings/modules/v8/serialization/web_crypto_sub_tags.h`.
//!
//! The tags are written to the structured-clone stream, so their numbers are
//! fixed. The C++ enums are kept as constants of the same values. The comments
//! of the header about IDs that are no longer used are kept.

/// `CryptoKeyAlgorithmTag`. ID 4 was used by RsaEs, while still behind an
/// experimental flag.
pub const AES_CBC_TAG: u32 = 1;
pub const HMAC_TAG: u32 = 2;
pub const RSA_SSA_PKCS1V1_5_TAG: u32 = 3;
pub const SHA1_TAG: u32 = 5;
pub const SHA256_TAG: u32 = 6;
pub const SHA384_TAG: u32 = 7;
pub const SHA512_TAG: u32 = 8;
pub const AES_GCM_TAG: u32 = 9;
pub const RSA_OAEP_TAG: u32 = 10;
pub const AES_CTR_TAG: u32 = 11;
pub const AES_KW_TAG: u32 = 12;
pub const RSA_PSS_TAG: u32 = 13;
pub const ECDSA_TAG: u32 = 14;
pub const ECDH_TAG: u32 = 15;
pub const HKDF_TAG: u32 = 16;
pub const PBKDF2_TAG: u32 = 17;
pub const ED25519_TAG: u32 = 18;
pub const X25519_TAG: u32 = 19;
pub const CHACHA20_POLY1305_TAG: u32 = 20;
pub const ML_DSA44_TAG: u32 = 21;
pub const ML_DSA65_TAG: u32 = 22;
pub const ML_DSA87_TAG: u32 = 23;
pub const ML_KEM768_TAG: u32 = 24;
pub const ML_KEM1024_TAG: u32 = 25;
pub const ML_KEM768_X25519_TAG: u32 = 26;

/// `NamedCurveTag`.
pub const P256_TAG: u32 = 1;
pub const P384_TAG: u32 = 2;
pub const P521_TAG: u32 = 3;

/// `CryptoKeyUsage`: bit flags. Extractability is not a usage in the
/// WebCryptoKeyUsages sense, but it fits into this bit field.
pub const EXTRACTABLE_USAGE: u32 = 1 << 0;
pub const ENCRYPT_USAGE: u32 = 1 << 1;
pub const DECRYPT_USAGE: u32 = 1 << 2;
pub const SIGN_USAGE: u32 = 1 << 3;
pub const VERIFY_USAGE: u32 = 1 << 4;
pub const DERIVE_KEY_USAGE: u32 = 1 << 5;
pub const WRAP_KEY_USAGE: u32 = 1 << 6;
pub const UNWRAP_KEY_USAGE: u32 = 1 << 7;
pub const DERIVE_BITS_USAGE: u32 = 1 << 8;
pub const ENCAPSULATE_KEY_USAGE: u32 = 1 << 9;
pub const ENCAPSULATE_BITS_USAGE: u32 = 1 << 10;
pub const DECAPSULATE_KEY_USAGE: u32 = 1 << 11;
pub const DECAPSULATE_BITS_USAGE: u32 = 1 << 12;

/// `CryptoKeySubTag`. ID 3 was used by RsaKeyTag, while still behind an
/// experimental flag. Each value fits in a byte.
pub const AES_KEY_TAG: u8 = 1;
pub const HMAC_KEY_TAG: u8 = 2;
pub const RSA_HASHED_KEY_TAG: u8 = 4;
pub const EC_KEY_TAG: u8 = 5;
pub const NO_PARAMS_KEY_TAG: u8 = 6;
pub const ED25519_KEY_TAG: u8 = 7;
pub const X25519_KEY_TAG: u8 = 8;
pub const NO_PARAMS_WITH_KEY_TYPE_KEY_TAG: u8 = 9;

/// `CryptoKeyType`.
pub const PUBLIC_KEY_TYPE: u32 = 1;
pub const PRIVATE_KEY_TYPE: u32 = 2;
pub const SECRET_KEY_TYPE: u32 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn algorithm_tags_skip_the_retired_ids() {
        assert_eq!(AES_CBC_TAG, 1);
        assert_eq!(HMAC_TAG, 2);
        assert_eq!(RSA_SSA_PKCS1V1_5_TAG, 3);
        assert_eq!(SHA1_TAG, 5);
        assert_eq!(X25519_TAG, 19);
        assert_eq!(ML_KEM768_X25519_TAG, 26);
    }

    #[test]
    fn usages_are_distinct_single_bits() {
        let all = [
            EXTRACTABLE_USAGE,
            ENCRYPT_USAGE,
            DECRYPT_USAGE,
            SIGN_USAGE,
            VERIFY_USAGE,
            DERIVE_KEY_USAGE,
            WRAP_KEY_USAGE,
            UNWRAP_KEY_USAGE,
            DERIVE_BITS_USAGE,
            ENCAPSULATE_KEY_USAGE,
            ENCAPSULATE_BITS_USAGE,
            DECAPSULATE_KEY_USAGE,
            DECAPSULATE_BITS_USAGE,
        ];
        let mut seen = 0u32;
        for bit in all {
            assert_eq!(bit.count_ones(), 1);
            assert_eq!(seen & bit, 0);
            seen |= bit;
        }
        assert_eq!(EXTRACTABLE_USAGE, 1);
        assert_eq!(DECAPSULATE_BITS_USAGE, 1 << 12);
    }

    #[test]
    fn key_sub_tags_and_curves() {
        assert_eq!(AES_KEY_TAG, 1);
        assert_eq!(RSA_HASHED_KEY_TAG, 4);
        assert_eq!(NO_PARAMS_WITH_KEY_TYPE_KEY_TAG, 9);
        assert_eq!(P256_TAG, 1);
        assert_eq!(P521_TAG, 3);
        assert_eq!(PUBLIC_KEY_TYPE, 1);
        assert_eq!(SECRET_KEY_TYPE, 3);
    }
}
