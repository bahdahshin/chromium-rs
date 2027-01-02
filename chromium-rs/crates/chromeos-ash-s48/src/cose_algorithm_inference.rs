// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/cose_algorithm_inference.{h,cc}`.
//!
//! The C++ reads the sizes of the Ed25519 and ML-DSA signatures from the
//! BoringSSL headers `curve25519.h` and `mldsa.h`, which are not in the source
//! tree. Those sizes are therefore taken as a parameter.

use device_fido_s1::fido_constants::CoseAlgorithmIdentifier;

/// The ECDSA signature sizes of the P-256, P-384 and P-521 curves, as DER
/// encodings with the range of lengths that the encoding can take.
const ES256_MIN_SIGNATURE_BYTES: usize = 65;
const ES256_MAX_SIGNATURE_BYTES: usize = 72;
const ES384_MIN_SIGNATURE_BYTES: usize = 96;
const ES384_MAX_SIGNATURE_BYTES: usize = 104;
const ES512_MIN_SIGNATURE_BYTES: usize = 131;
const ES512_MAX_SIGNATURE_BYTES: usize = 139;

/// The RSA signature sizes for 2048, 3072 and 4096-bit keys.
const RSA2048_SIGNATURE_BYTES: usize = 256;
const RSA3072_SIGNATURE_BYTES: usize = 384;
const RSA4096_SIGNATURE_BYTES: usize = 512;

/// The signature sizes of the algorithms whose sizes come from BoringSSL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignatureSizes {
    /// `ED25519_SIGNATURE_LEN`.
    pub ed25519_signature_len: usize,
    /// `MLDSA44_SIGNATURE_BYTES`.
    pub mldsa44_signature_bytes: usize,
    /// `MLDSA65_SIGNATURE_BYTES`.
    pub mldsa65_signature_bytes: usize,
    /// `MLDSA87_SIGNATURE_BYTES`.
    pub mldsa87_signature_bytes: usize,
}

/// `InferCoseAlgorithmFromSignature`: the algorithm that produced a signature
/// of this length, judged by its size alone. Returns `None` if no algorithm
/// has a signature of this size.
///
/// The checks are made in the order of the C++: Ed25519, the ECDSA ranges,
/// the RSA sizes, then ML-DSA.
pub fn infer_cose_algorithm_from_signature(
    signature: &[u8],
    sizes: &SignatureSizes,
) -> Option<CoseAlgorithmIdentifier> {
    let size = signature.len();
    if size == sizes.ed25519_signature_len {
        return Some(CoseAlgorithmIdentifier::EdDsa);
    }
    if (ES256_MIN_SIGNATURE_BYTES..=ES256_MAX_SIGNATURE_BYTES).contains(&size) {
        return Some(CoseAlgorithmIdentifier::Es256);
    }
    if (ES384_MIN_SIGNATURE_BYTES..=ES384_MAX_SIGNATURE_BYTES).contains(&size) {
        return Some(CoseAlgorithmIdentifier::Es384);
    }
    if (ES512_MIN_SIGNATURE_BYTES..=ES512_MAX_SIGNATURE_BYTES).contains(&size) {
        return Some(CoseAlgorithmIdentifier::Es512);
    }
    if size == RSA2048_SIGNATURE_BYTES
        || size == RSA3072_SIGNATURE_BYTES
        || size == RSA4096_SIGNATURE_BYTES
    {
        return Some(CoseAlgorithmIdentifier::Rs256);
    }
    if size == sizes.mldsa44_signature_bytes {
        return Some(CoseAlgorithmIdentifier::MlDsa44);
    }
    if size == sizes.mldsa65_signature_bytes {
        return Some(CoseAlgorithmIdentifier::MlDsa65);
    }
    if size == sizes.mldsa87_signature_bytes {
        return Some(CoseAlgorithmIdentifier::MlDsa87);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sizes for the tests. They stand in for the BoringSSL values, which are
    /// not in the source tree, and are chosen distinct from the ECDSA and RSA
    /// ranges so that each check is reached.
    const TEST_SIZES: SignatureSizes = SignatureSizes {
        ed25519_signature_len: 64,
        mldsa44_signature_bytes: 2420,
        mldsa65_signature_bytes: 3309,
        mldsa87_signature_bytes: 4627,
    };

    /// A signature of each algorithm, as a stand-in for the output of
    /// `VirtualFidoDevice::PrivateKey::Sign`. The content is not used by the
    /// inference, only its length.
    fn fake_signature(len: usize) -> Vec<u8> {
        vec![0x5a; len]
    }

    #[test]
    fn real_signatures() {
        // One signature length per algorithm, and the lower and upper end of
        // each range.
        let cases = [
            (ES256_MAX_SIGNATURE_BYTES, CoseAlgorithmIdentifier::Es256),
            (ES256_MIN_SIGNATURE_BYTES, CoseAlgorithmIdentifier::Es256),
            (ES384_MAX_SIGNATURE_BYTES, CoseAlgorithmIdentifier::Es384),
            (ES384_MIN_SIGNATURE_BYTES, CoseAlgorithmIdentifier::Es384),
            (ES512_MAX_SIGNATURE_BYTES, CoseAlgorithmIdentifier::Es512),
            (ES512_MIN_SIGNATURE_BYTES, CoseAlgorithmIdentifier::Es512),
            (RSA2048_SIGNATURE_BYTES, CoseAlgorithmIdentifier::Rs256),
            (RSA3072_SIGNATURE_BYTES, CoseAlgorithmIdentifier::Rs256),
            (RSA4096_SIGNATURE_BYTES, CoseAlgorithmIdentifier::Rs256),
            (
                TEST_SIZES.ed25519_signature_len,
                CoseAlgorithmIdentifier::EdDsa,
            ),
            (
                TEST_SIZES.mldsa44_signature_bytes,
                CoseAlgorithmIdentifier::MlDsa44,
            ),
            (
                TEST_SIZES.mldsa65_signature_bytes,
                CoseAlgorithmIdentifier::MlDsa65,
            ),
            (
                TEST_SIZES.mldsa87_signature_bytes,
                CoseAlgorithmIdentifier::MlDsa87,
            ),
        ];
        for (len, algorithm) in cases {
            let signature = fake_signature(len);
            assert_eq!(
                infer_cose_algorithm_from_signature(&signature, &TEST_SIZES),
                Some(algorithm),
                "length {len}"
            );
        }
    }

    #[test]
    fn unknown_and_empty() {
        assert_eq!(infer_cose_algorithm_from_signature(&[], &TEST_SIZES), None);
        assert_eq!(
            infer_cose_algorithm_from_signature(&[0xab; 10], &TEST_SIZES),
            None
        );
    }

    #[test]
    fn sizes_between_the_ranges_are_unknown() {
        // Lengths just outside each range, which no other algorithm has.
        for len in [
            ES256_MAX_SIGNATURE_BYTES + 1,
            ES384_MAX_SIGNATURE_BYTES + 1,
            ES512_MAX_SIGNATURE_BYTES + 1,
            RSA2048_SIGNATURE_BYTES + 1,
        ] {
            let signature = fake_signature(len);
            assert_eq!(
                infer_cose_algorithm_from_signature(&signature, &TEST_SIZES),
                None,
                "length {len}"
            );
        }
    }
}
