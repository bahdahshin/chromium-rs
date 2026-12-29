// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_private_key.h` and `net/ssl/ssl_private_key.cc`.
//!
//! `SSLPrivateKey` is an interface for a key that signs with a TLS signature
//! algorithm, such as a key on a smart card. The key itself is not in this
//! process. The C++ class is reference counted and thread safe. Here it is
//! shared as `Arc<dyn SSLPrivateKey>`.
//!
//! The BoringSSL constants (`EVP_PKEY_*` and `SSL_SIGN_*`) are defined here
//! with the values from BoringSSL. The BoringSSL headers are not in this
//! source tree. The ML-DSA values could not be confirmed from this source tree; see the notes on each constant.

use net_base_s2::net_error_list::Error;

/// `EVP_PKEY_RSA`: `NID_rsaEncryption`.
pub const EVP_PKEY_RSA: i32 = 6;
/// `EVP_PKEY_EC`: `NID_X9_62_id_ecPublicKey`.
pub const EVP_PKEY_EC: i32 = 408;
/// `EVP_PKEY_ED25519`: `NID_ED25519`.
pub const EVP_PKEY_ED25519: i32 = 1087;
/// `EVP_PKEY_ML_DSA_44`. Not confirmed: the source tree does not define the NID.
pub const EVP_PKEY_ML_DSA_44: i32 = 1455;
/// `EVP_PKEY_ML_DSA_65`. Not confirmed: the source tree does not define the NID.
pub const EVP_PKEY_ML_DSA_65: i32 = 1456;
/// `EVP_PKEY_ML_DSA_87`. Not confirmed: the source tree does not define the NID.
pub const EVP_PKEY_ML_DSA_87: i32 = 1457;

/// `SSL_SIGN_RSA_PKCS1_SHA1`.
pub const SSL_SIGN_RSA_PKCS1_SHA1: u16 = 0x0201;
/// `SSL_SIGN_RSA_PKCS1_SHA256`.
pub const SSL_SIGN_RSA_PKCS1_SHA256: u16 = 0x0401;
/// `SSL_SIGN_RSA_PKCS1_SHA384`.
pub const SSL_SIGN_RSA_PKCS1_SHA384: u16 = 0x0501;
/// `SSL_SIGN_RSA_PKCS1_SHA512`.
pub const SSL_SIGN_RSA_PKCS1_SHA512: u16 = 0x0601;
/// `SSL_SIGN_ECDSA_SHA1`.
pub const SSL_SIGN_ECDSA_SHA1: u16 = 0x0203;
/// `SSL_SIGN_ECDSA_SECP256R1_SHA256`.
pub const SSL_SIGN_ECDSA_SECP256R1_SHA256: u16 = 0x0403;
/// `SSL_SIGN_ECDSA_SECP384R1_SHA384`.
pub const SSL_SIGN_ECDSA_SECP384R1_SHA384: u16 = 0x0503;
/// `SSL_SIGN_ECDSA_SECP521R1_SHA512`.
pub const SSL_SIGN_ECDSA_SECP521R1_SHA512: u16 = 0x0603;
/// `SSL_SIGN_RSA_PSS_SHA256`: the RSAE variant.
pub const SSL_SIGN_RSA_PSS_SHA256: u16 = 0x0804;
/// `SSL_SIGN_RSA_PSS_SHA384`: the RSAE variant.
pub const SSL_SIGN_RSA_PSS_SHA384: u16 = 0x0805;
/// `SSL_SIGN_RSA_PSS_SHA512`: the RSAE variant.
pub const SSL_SIGN_RSA_PSS_SHA512: u16 = 0x0806;
/// `SSL_SIGN_ED25519`.
pub const SSL_SIGN_ED25519: u16 = 0x0807;
/// `SSL_SIGN_ML_DSA_44`. The source tree uses the name only (net/cert, net/socket) and does
/// not define the code point. The value is the one in the IANA TLS SignatureScheme registry
/// for draft-ietf-tls-mldsa. It is not confirmed in this tree.
pub const SSL_SIGN_ML_DSA_44: u16 = 0x0904;
/// `SSL_SIGN_ML_DSA_65`. The source tree uses the name only (net/cert, net/socket) and does
/// not define the code point. The value is the one in the IANA TLS SignatureScheme registry
/// for draft-ietf-tls-mldsa. It is not confirmed in this tree.
pub const SSL_SIGN_ML_DSA_65: u16 = 0x0905;
/// `SSL_SIGN_ML_DSA_87`. The source tree uses the name only (net/cert, net/socket) and does
/// not define the code point. The value is the one in the IANA TLS SignatureScheme registry
/// for draft-ietf-tls-mldsa. It is not confirmed in this tree.
pub const SSL_SIGN_ML_DSA_87: u16 = 0x0906;

/// The callback of `SSLPrivateKey::Sign`. It gets an error, and the signature.
/// The signature is empty when the error is not `OK`.
pub type SignCallback = Box<dyn FnOnce(Error, &[u8])>;

/// `net::SSLPrivateKey`: a key that signs TLS handshakes.
pub trait SSLPrivateKey {
    /// A human-readable name of the provider of this key, for debugging. It is
    /// the empty string if there is none.
    fn get_provider_name(&self) -> String;

    /// The signature algorithms the key supports, in decreasing preference for
    /// TLS 1.2 and later. An empty list means the key supports no usable
    /// algorithm, and client authentication fails with
    /// `ERR_SSL_CLIENT_AUTH_NO_COMMON_ALGORITHMS`.
    fn get_algorithm_preferences(&self) -> Vec<u16>;

    /// Signs `input`, an unhashed message, with `algorithm`. The callback runs
    /// with `OK` and a non-empty signature, or with an error. `OK` with an
    /// empty signature is invalid, and is treated as
    /// `ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED`.
    fn sign(&self, algorithm: u16, input: &[u8], callback: SignCallback);
}

/// `SSLPrivateKey::DefaultAlgorithmPreferences`: the default algorithms for a
/// key of `key_type`, which is an `EVP_PKEY_*` constant. For `EVP_PKEY_RSA`,
/// `supports_pss` adds the PSS algorithms.
///
/// The C++ code calls `NOTREACHED` for any other type, because callers do not
/// pass types they cannot support. This port returns an empty list for them.
pub fn default_algorithm_preferences(key_type: i32, supports_pss: bool) -> Vec<u16> {
    match key_type {
        EVP_PKEY_RSA => {
            if supports_pss {
                // Only SHA-1 if the server supports no other hashes, but
                // otherwise prefer smaller SHA-2 hashes. PSS comes last, so the
                // more conservative option is used first.
                vec![
                    SSL_SIGN_RSA_PKCS1_SHA256,
                    SSL_SIGN_RSA_PKCS1_SHA384,
                    SSL_SIGN_RSA_PKCS1_SHA512,
                    SSL_SIGN_RSA_PKCS1_SHA1,
                    SSL_SIGN_RSA_PSS_SHA256,
                    SSL_SIGN_RSA_PSS_SHA384,
                    SSL_SIGN_RSA_PSS_SHA512,
                ]
            } else {
                vec![
                    SSL_SIGN_RSA_PKCS1_SHA256,
                    SSL_SIGN_RSA_PKCS1_SHA384,
                    SSL_SIGN_RSA_PKCS1_SHA512,
                    SSL_SIGN_RSA_PKCS1_SHA1,
                ]
            }
        }
        EVP_PKEY_EC => vec![
            SSL_SIGN_ECDSA_SECP256R1_SHA256,
            SSL_SIGN_ECDSA_SECP384R1_SHA384,
            SSL_SIGN_ECDSA_SECP521R1_SHA512,
            SSL_SIGN_ECDSA_SHA1,
        ],
        EVP_PKEY_ED25519 => vec![SSL_SIGN_ED25519],
        EVP_PKEY_ML_DSA_44 => vec![SSL_SIGN_ML_DSA_44],
        EVP_PKEY_ML_DSA_65 => vec![SSL_SIGN_ML_DSA_65],
        EVP_PKEY_ML_DSA_87 => vec![SSL_SIGN_ML_DSA_87],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rsa_without_pss() {
        assert_eq!(
            vec![
                SSL_SIGN_RSA_PKCS1_SHA256,
                SSL_SIGN_RSA_PKCS1_SHA384,
                SSL_SIGN_RSA_PKCS1_SHA512,
                SSL_SIGN_RSA_PKCS1_SHA1,
            ],
            default_algorithm_preferences(EVP_PKEY_RSA, false)
        );
    }

    #[test]
    fn rsa_with_pss_puts_pss_last() {
        let prefs = default_algorithm_preferences(EVP_PKEY_RSA, true);
        assert_eq!(7, prefs.len());
        assert_eq!(SSL_SIGN_RSA_PKCS1_SHA1, prefs[3]);
        assert_eq!(SSL_SIGN_RSA_PSS_SHA256, prefs[4]);
        assert_eq!(SSL_SIGN_RSA_PSS_SHA512, prefs[6]);
    }

    #[test]
    fn ec_and_eddsa() {
        assert_eq!(
            vec![
                SSL_SIGN_ECDSA_SECP256R1_SHA256,
                SSL_SIGN_ECDSA_SECP384R1_SHA384,
                SSL_SIGN_ECDSA_SECP521R1_SHA512,
                SSL_SIGN_ECDSA_SHA1,
            ],
            default_algorithm_preferences(EVP_PKEY_EC, false)
        );
        assert_eq!(
            vec![SSL_SIGN_ED25519],
            default_algorithm_preferences(EVP_PKEY_ED25519, true)
        );
    }

    #[test]
    fn unknown_type_has_no_preferences() {
        assert!(default_algorithm_preferences(0, false).is_empty());
    }
}
