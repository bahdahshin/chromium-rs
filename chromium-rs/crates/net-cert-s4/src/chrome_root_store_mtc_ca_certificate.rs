// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/chrome_root_store_mtc_ca_certificate.h`.
//!
//! The C++ header is header-only, so that `net/tools/signer_set_tool` can use
//! it. It needs BoringSSL's `pki` library to encode the certificate. That is
//! not in any crate, so the encoder is a trait the caller supplies. The
//! serial number range and the algorithm mapping are ported here.

/// `kChromeRootStoreMtcCaMinSerial`: the smallest serial number of a Chrome
/// Root Store MTC CA certificate.
pub const CHROME_ROOT_STORE_MTC_CA_MIN_SERIAL: u64 = 1 << 48;

/// `kChromeRootStoreMtcCaMaxSerial`: the largest serial number, which is the
/// widest range allowed by draft-ietf-plants-merkle-tree-certs-07, Section 5.5.
pub const CHROME_ROOT_STORE_MTC_CA_MAX_SERIAL: u64 = u64::MAX;

/// `bssl::SignatureAlgorithm`, the algorithms that an MTC CA can use. Only the
/// three ML-DSA algorithms are produced by
/// [`signer_signature_algorithm_to_bssl_signature_algorithm`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BsslSignatureAlgorithm {
    Mldsa44,
    Mldsa65,
    Mldsa87,
}

/// The values of the `chrome_root_store::SignatureAlgorithm` proto enum that
/// are mapped. The proto runtime is not in this crate, so the caller provides
/// the enum with these three values, and any other value.
pub trait ProtoSignatureAlgorithm: Copy + PartialEq {
    /// `SIGNATURE_ALGORITHM_ML_DSA44`.
    const ML_DSA44: Self;
    /// `SIGNATURE_ALGORITHM_ML_DSA65`.
    const ML_DSA65: Self;
    /// `SIGNATURE_ALGORITHM_ML_DSA87`.
    const ML_DSA87: Self;
}

/// `SignerSignatureAlgorithmToBsslSignatureAlgorithm`: maps a proto signature
/// algorithm to a BoringSSL one, or `None` if it is not supported.
pub fn signer_signature_algorithm_to_bssl_signature_algorithm<P: ProtoSignatureAlgorithm>(
    signature_algorithm: P,
) -> Option<BsslSignatureAlgorithm> {
    if signature_algorithm == P::ML_DSA44 {
        Some(BsslSignatureAlgorithm::Mldsa44)
    } else if signature_algorithm == P::ML_DSA65 {
        Some(BsslSignatureAlgorithm::Mldsa65)
    } else if signature_algorithm == P::ML_DSA87 {
        Some(BsslSignatureAlgorithm::Mldsa87)
    } else {
        None
    }
}

/// The BoringSSL call `bssl::EncodeMtcCaCertificate`, which the caller
/// supplies. It returns the DER certificate, or `None` on error.
pub trait MtcCaCertificateEncoder {
    /// Encodes an MTC CA certificate. `ca_id` is the DER relative OID,
    /// `ca_key` is a DER SubjectPublicKeyInfo.
    fn encode_mtc_ca_certificate(
        &self,
        ca_id: &[u8],
        ca_signature_algorithm: BsslSignatureAlgorithm,
        ca_key: &[u8],
        min_serial: u64,
        max_serial: u64,
    ) -> Option<Vec<u8>>;
}

/// `EncodeChromeRootStoreMtcCaCertificate`: the Chrome Root Store MTC CA
/// certificate for the given CA. The serial number range is always the fixed
/// one, so the certificate depends only on the ID, algorithm and key.
pub fn encode_chrome_root_store_mtc_ca_certificate<E: MtcCaCertificateEncoder>(
    encoder: &E,
    ca_id: &[u8],
    ca_signature_algorithm: BsslSignatureAlgorithm,
    ca_key: &[u8],
) -> Option<Vec<u8>> {
    encoder.encode_mtc_ca_certificate(
        ca_id,
        ca_signature_algorithm,
        ca_key,
        CHROME_ROOT_STORE_MTC_CA_MIN_SERIAL,
        CHROME_ROOT_STORE_MTC_CA_MAX_SERIAL,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Proto {
        Unspecified,
        MlDsa44,
        MlDsa65,
        MlDsa87,
    }

    impl ProtoSignatureAlgorithm for Proto {
        const ML_DSA44: Self = Proto::MlDsa44;
        const ML_DSA65: Self = Proto::MlDsa65;
        const ML_DSA87: Self = Proto::MlDsa87;
    }

    struct Recorder;

    impl MtcCaCertificateEncoder for Recorder {
        fn encode_mtc_ca_certificate(
            &self,
            ca_id: &[u8],
            ca_signature_algorithm: BsslSignatureAlgorithm,
            ca_key: &[u8],
            min_serial: u64,
            max_serial: u64,
        ) -> Option<Vec<u8>> {
            let mut out = ca_id.to_vec();
            out.push(ca_signature_algorithm as u8);
            out.extend_from_slice(ca_key);
            out.extend_from_slice(&min_serial.to_be_bytes());
            out.extend_from_slice(&max_serial.to_be_bytes());
            Some(out)
        }
    }

    #[test]
    fn maps_ml_dsa_algorithms() {
        assert_eq!(
            Some(BsslSignatureAlgorithm::Mldsa44),
            signer_signature_algorithm_to_bssl_signature_algorithm(Proto::MlDsa44)
        );
        assert_eq!(
            Some(BsslSignatureAlgorithm::Mldsa65),
            signer_signature_algorithm_to_bssl_signature_algorithm(Proto::MlDsa65)
        );
        assert_eq!(
            Some(BsslSignatureAlgorithm::Mldsa87),
            signer_signature_algorithm_to_bssl_signature_algorithm(Proto::MlDsa87)
        );
        assert_eq!(
            None,
            signer_signature_algorithm_to_bssl_signature_algorithm(Proto::Unspecified)
        );
    }

    #[test]
    fn serial_range_is_fixed() {
        assert_eq!(1u64 << 48, CHROME_ROOT_STORE_MTC_CA_MIN_SERIAL);
        assert_eq!(u64::MAX, CHROME_ROOT_STORE_MTC_CA_MAX_SERIAL);
        let cert = encode_chrome_root_store_mtc_ca_certificate(
            &Recorder,
            &[0x2b],
            BsslSignatureAlgorithm::Mldsa44,
            &[9],
        );
        let mut expected = vec![0x2b, 0, 9];
        expected.extend_from_slice(&(1u64 << 48).to_be_bytes());
        expected.extend_from_slice(&u64::MAX.to_be_bytes());
        assert_eq!(Some(expected), cert);
    }
}
