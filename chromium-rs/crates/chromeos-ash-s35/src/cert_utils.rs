// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/challenge_response/cert_utils.h`
//! and `cert_utils.cc`.
//!
//! Gets the public key and the signature algorithms of a challenge-response
//! key from a certificate.

use chromeos_ash_s3::challenge_response_key::{ChallengeResponseKey, SignatureAlgorithm};
use net_cert_s2::asn1_util::extract_spki_from_der_cert;
use net_ssl_s1::x509_certificate::X509Certificate;

/// `SSL_SIGN_RSA_PKCS1_SHA1` of BoringSSL. The value is the TLS signature
/// scheme code, the same as in the other crates of the port.
const SSL_SIGN_RSA_PKCS1_SHA1: u16 = 0x0201;
/// `SSL_SIGN_RSA_PKCS1_SHA256`.
const SSL_SIGN_RSA_PKCS1_SHA256: u16 = 0x0401;
/// `SSL_SIGN_RSA_PKCS1_SHA384`.
const SSL_SIGN_RSA_PKCS1_SHA384: u16 = 0x0501;
/// `SSL_SIGN_RSA_PKCS1_SHA512`.
const SSL_SIGN_RSA_PKCS1_SHA512: u16 = 0x0601;

/// `GetChallengeResponseKeyAlgorithmFromSsl`: the challenge-response algorithm
/// of an SSL signature algorithm. `None` for an algorithm that
/// `ChallengeResponseKey` does not support.
pub fn get_challenge_response_key_algorithm_from_ssl(
    ssl_algorithm: u16,
) -> Option<SignatureAlgorithm> {
    match ssl_algorithm {
        SSL_SIGN_RSA_PKCS1_SHA1 => Some(SignatureAlgorithm::RsassaPkcs1V15Sha1),
        SSL_SIGN_RSA_PKCS1_SHA256 => Some(SignatureAlgorithm::RsassaPkcs1V15Sha256),
        SSL_SIGN_RSA_PKCS1_SHA384 => Some(SignatureAlgorithm::RsassaPkcs1V15Sha384),
        SSL_SIGN_RSA_PKCS1_SHA512 => Some(SignatureAlgorithm::RsassaPkcs1V15Sha512),
        // This algorithm is unsupported by ChallengeResponseKey.
        _ => None,
    }
}

/// `GetSubjectPublicKeyInfo`: the DER-encoded Subject Public Key Info of the
/// certificate. `None` when it cannot be extracted, or is empty.
fn get_subject_public_key_info(certificate: &dyn X509Certificate) -> Option<Vec<u8>> {
    let spki = extract_spki_from_der_cert(certificate.cert_buffer().bytes())?;
    if spki.is_empty() {
        return None;
    }
    Some(spki.to_vec())
}

/// `ExtractChallengeResponseKeyFromCert`: sets the public key and the signature
/// algorithms of `challenge_response_key` from `certificate`. Returns false,
/// and leaves the key as it is, when there are no algorithms or the public key
/// cannot be extracted.
pub fn extract_challenge_response_key_from_cert(
    certificate: &dyn X509Certificate,
    signature_algorithms: &[SignatureAlgorithm],
    challenge_response_key: &mut ChallengeResponseKey,
) -> bool {
    if signature_algorithms.is_empty() {
        // The C++ logs with LOG(ERROR).
        return false;
    }
    let Some(spki_der) = get_subject_public_key_info(certificate) else {
        // The C++ logs with LOG(ERROR).
        return false;
    };
    challenge_response_key.public_key_spki_der = spki_der;
    challenge_response_key.signature_algorithms = signature_algorithms.to_vec();
    true
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chromium_base::time::Time;
    use crypto_s1::reference::{digest, Alg};
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, X509Certificate};

    use super::*;

    /// The DER bytes of `net/data/ssl/certificates/nist.der`, which the C++ test
    /// loads with `net::ImportCertFromFile`.
    const NIST_DER: &[u8] = include_bytes!("../testdata/nist.der");

    /// `kNistSPKIHash`: the SHA-1 of the Subject Public Key Info of nist.der.
    const NIST_SPKI_HASH: [u8; 20] = [
        0x15, 0x60, 0xde, 0x65, 0x4e, 0x03, 0x9f, 0xd0, 0x08, 0x82, 0xa9, 0x6a, 0xc4, 0x65, 0x8e,
        0x6f, 0x92, 0x06, 0x84, 0x35,
    ];

    #[derive(Debug)]
    struct DerBuffer(&'static [u8]);

    impl CryptoBuffer for DerBuffer {
        fn bytes(&self) -> &[u8] {
            self.0
        }
    }

    /// A certificate that keeps only its DER bytes. The extraction reads nothing
    /// else.
    #[derive(Debug)]
    struct DerCertificate {
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        name: CertPrincipal,
    }

    impl DerCertificate {
        fn new(der: &'static [u8]) -> Self {
            Self {
                buffers: vec![Arc::new(DerBuffer(der))],
                name: CertPrincipal::default(),
            }
        }
    }

    impl X509Certificate for DerCertificate {
        fn serial_number(&self) -> &[u8] {
            &[]
        }
        fn subject(&self) -> &CertPrincipal {
            &self.name
        }
        fn issuer(&self) -> &CertPrincipal {
            &self.name
        }
        fn valid_start(&self) -> Time {
            Time::default()
        }
        fn valid_expiry(&self) -> Time {
            Time::default()
        }
        fn signature_algorithm(&self) -> Option<net_ssl_s1::x509_certificate::SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, _time: Time) {}
        fn set_valid_expiry_for_testing(&mut self, _time: Time) {}
        fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
            &self.buffers[0]
        }
        fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
            &self.buffers
        }
        fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
            self.cert_buffer().bytes() == other.cert_buffer().bytes()
        }
        fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
            self.equals_excluding_chain(other)
        }
        fn has_expired(&self) -> bool {
            false
        }
        fn verify_name_match(&self, _hostname: &str) -> bool {
            false
        }
    }

    #[test]
    fn success() {
        let certificate = DerCertificate::new(NIST_DER);
        let signature_algorithms = vec![
            SignatureAlgorithm::RsassaPkcs1V15Sha512,
            SignatureAlgorithm::RsassaPkcs1V15Sha256,
        ];

        let mut challenge_response_key = ChallengeResponseKey::default();
        assert!(extract_challenge_response_key_from_cert(
            &certificate,
            &signature_algorithms,
            &mut challenge_response_key
        ));

        assert_eq!(
            digest(Alg::Sha1, &challenge_response_key.public_key_spki_der),
            NIST_SPKI_HASH.to_vec()
        );
        assert_eq!(
            challenge_response_key.signature_algorithms,
            signature_algorithms
        );
    }

    #[test]
    fn empty_algorithms_failure() {
        let certificate = DerCertificate::new(NIST_DER);
        let mut challenge_response_key = ChallengeResponseKey::default();
        assert!(!extract_challenge_response_key_from_cert(
            &certificate,
            &[],
            &mut challenge_response_key
        ));
    }
}
