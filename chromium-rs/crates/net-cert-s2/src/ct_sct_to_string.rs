// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/ct_sct_to_string.h` and `net/cert/ct_sct_to_string.cc`.
//!
//! `SignatureSchemeToString` asks BoringSSL for the name of a signature scheme
//! (`SSL_get_signature_algorithm_name`). BoringSSL is not a dependency of this
//! crate, so the caller supplies that name through [`SignatureAlgorithmNames`].

use net_ssl_s1::sct_status_flags::SctVerifyStatus;

use crate::signed_certificate_timestamp::Origin;

/// `SSL_SIGN_RSA_PKCS1_SHA256`.
pub const SSL_SIGN_RSA_PKCS1_SHA256: u16 = 0x0401;
/// `SSL_SIGN_ECDSA_SECP256R1_SHA256`.
pub const SSL_SIGN_ECDSA_SECP256R1_SHA256: u16 = 0x0403;
/// `SSL_SIGN_ECDSA_SECP384R1_SHA384`.
pub const SSL_SIGN_ECDSA_SECP384R1_SHA384: u16 = 0x0503;

/// The part of BoringSSL that [`signature_scheme_to_string`] calls.
pub trait SignatureAlgorithmNames {
    /// The name of `signature_scheme`, as `SSL_get_signature_algorithm_name`
    /// with `include_curve` set to `include_curve`. `None` if BoringSSL has no
    /// name for the scheme.
    fn signature_algorithm_name(
        &self,
        signature_scheme: u16,
        include_curve: bool,
    ) -> Option<String>;
}

/// The hash algorithm of a signature scheme, `HashAlgorithmToString`.
pub fn hash_algorithm_to_string(signature_scheme: u16) -> &'static str {
    match signature_scheme {
        SSL_SIGN_RSA_PKCS1_SHA256 | SSL_SIGN_ECDSA_SECP256R1_SHA256 => "SHA-256",
        _ => "Unknown",
    }
}

/// The signature algorithm of a signature scheme, `SignatureAlgorithmToString`.
pub fn signature_algorithm_to_string(signature_scheme: u16) -> &'static str {
    match signature_scheme {
        SSL_SIGN_RSA_PKCS1_SHA256 => "RSA",
        SSL_SIGN_ECDSA_SECP256R1_SHA256 => "ECDSA",
        _ => "Unknown",
    }
}

/// The name of a signature scheme, `SignatureSchemeToString`. Without a name
/// from BoringSSL it is the scheme in hex, such as `0x0403`.
pub fn signature_scheme_to_string(
    names: &dyn SignatureAlgorithmNames,
    signature_scheme: u16,
) -> String {
    match names.signature_algorithm_name(signature_scheme, false) {
        Some(name) => name,
        None => format!("0x{signature_scheme:04x}"),
    }
}

/// The text of an SCT origin, `OriginToString`.
pub fn origin_to_string(origin: Origin) -> &'static str {
    match origin {
        Origin::SCT_EMBEDDED => "Embedded in certificate",
        Origin::SCT_FROM_TLS_EXTENSION => "TLS extension",
        Origin::SCT_FROM_OCSP_RESPONSE => "OCSP",
        // C++ reaches NOTREACHED() for SCT_ORIGIN_MAX and then returns "Unknown".
        // Any other value also gives "Unknown".
        _ => "Unknown",
    }
}

/// The text of an SCT verification status, `StatusToString`.
pub fn status_to_string(status: SctVerifyStatus) -> &'static str {
    match status {
        SctVerifyStatus::LogUnknown => "From unknown log",
        SctVerifyStatus::InvalidSignature => "Invalid signature",
        SctVerifyStatus::Ok => "Verified",
        SctVerifyStatus::None => "None",
        SctVerifyStatus::InvalidTimestamp => "Invalid timestamp",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Names;

    struct NoNames;

    impl SignatureAlgorithmNames for NoNames {
        fn signature_algorithm_name(&self, _scheme: u16, _include_curve: bool) -> Option<String> {
            None
        }
    }

    impl SignatureAlgorithmNames for Names {
        fn signature_algorithm_name(&self, scheme: u16, include_curve: bool) -> Option<String> {
            // The name is only known for one scheme. It depends on include_curve.
            if scheme == SSL_SIGN_ECDSA_SECP256R1_SHA256 {
                Some(if include_curve {
                    "ecdsa_secp256r1_sha256".to_string()
                } else {
                    "ecdsa_sha256".to_string()
                })
            } else {
                None
            }
        }
    }

    #[test]
    fn hash_and_signature_names() {
        assert_eq!(
            hash_algorithm_to_string(SSL_SIGN_RSA_PKCS1_SHA256),
            "SHA-256"
        );
        assert_eq!(
            hash_algorithm_to_string(SSL_SIGN_ECDSA_SECP256R1_SHA256),
            "SHA-256"
        );
        assert_eq!(hash_algorithm_to_string(0x0501), "Unknown");
        assert_eq!(
            signature_algorithm_to_string(SSL_SIGN_RSA_PKCS1_SHA256),
            "RSA"
        );
        assert_eq!(
            signature_algorithm_to_string(SSL_SIGN_ECDSA_SECP256R1_SHA256),
            "ECDSA"
        );
        assert_eq!(signature_algorithm_to_string(0x0000), "Unknown");
    }

    #[test]
    fn scheme_name_uses_boringssl_or_hex() {
        assert_eq!(
            signature_scheme_to_string(&Names, SSL_SIGN_ECDSA_SECP256R1_SHA256),
            "ecdsa_sha256"
        );
        assert_eq!(signature_scheme_to_string(&Names, 0x0401), "0x0401");
        assert_eq!(signature_scheme_to_string(&Names, 0x0a0b), "0x0a0b");
    }

    #[test]
    fn scheme_without_name_is_hex() {
        // Without a name, as for the all-zero and the all-one scheme.
        assert_eq!(signature_scheme_to_string(&NoNames, 0x0000), "0x0000");
        assert_eq!(signature_scheme_to_string(&NoNames, 0xffff), "0xffff");
    }

    #[test]
    fn hash_and_signature_unknown_for_other_schemes() {
        for scheme in [0x0000, SSL_SIGN_ECDSA_SECP384R1_SHA384, 0x0904, 0xffff] {
            assert_eq!(hash_algorithm_to_string(scheme), "Unknown");
            assert_eq!(signature_algorithm_to_string(scheme), "Unknown");
        }
    }

    #[test]
    fn origin_names() {
        assert_eq!(
            origin_to_string(Origin::SCT_EMBEDDED),
            "Embedded in certificate"
        );
        assert_eq!(
            origin_to_string(Origin::SCT_FROM_TLS_EXTENSION),
            "TLS extension"
        );
        assert_eq!(origin_to_string(Origin::SCT_FROM_OCSP_RESPONSE), "OCSP");
        assert_eq!(origin_to_string(Origin::SCT_ORIGIN_MAX), "Unknown");
        assert_eq!(origin_to_string(Origin(-1)), "Unknown");
    }

    #[test]
    fn status_names() {
        assert_eq!(
            status_to_string(SctVerifyStatus::LogUnknown),
            "From unknown log"
        );
        assert_eq!(
            status_to_string(SctVerifyStatus::InvalidSignature),
            "Invalid signature"
        );
        assert_eq!(status_to_string(SctVerifyStatus::Ok), "Verified");
        assert_eq!(status_to_string(SctVerifyStatus::None), "None");
        assert_eq!(
            status_to_string(SctVerifyStatus::InvalidTimestamp),
            "Invalid timestamp"
        );
    }
}
