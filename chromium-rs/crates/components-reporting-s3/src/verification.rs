// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/encryption/verification.{h,cc}`
//! (`SignatureVerifier`).
//!
//! The Ed25519 check is the library call `VerifySignature` of the C++ code.
//! It is taken as [`Primitives::ed25519_verify`] through
//! [`verify_signature`].

use std::sync::Arc;

use components_reporting_s1::status::{error, Status};
use components_services_s5::primitives::{verify_signature, Primitives, KEY_SIZE, SIGNATURE_SIZE};

/// `SignatureVerifier::VerificationKey()`: the production key that verifies
/// the data signed by the reporting server.
pub fn verification_key() -> &'static [u8] {
    &PROD_VERIFICATION_KEY
}

/// `SignatureVerifier::VerificationKeyDev()`: the development key.
pub fn verification_key_dev() -> &'static [u8] {
    &DEV_VERIFICATION_KEY
}

// Well-known public signature verification keys.
const PROD_VERIFICATION_KEY: [u8; KEY_SIZE] = [
    0x51, 0x2D, 0x53, 0xA3, 0xF5, 0xEB, 0x01, 0xCE, 0xDA, 0xFC, 0x8E, 0x79, 0xE7, 0x0F, 0xE1, 0x65,
    0xDC, 0x14, 0x86, 0x53, 0x8B, 0x97, 0x5A, 0x2D, 0x70, 0x08, 0xCB, 0xCA, 0x60, 0xC3, 0x55, 0xE6,
];
const DEV_VERIFICATION_KEY: [u8; KEY_SIZE] = [
    0xC6, 0x2C, 0x4D, 0x25, 0x9E, 0x3E, 0x99, 0xA0, 0x2E, 0x08, 0x15, 0x8C, 0x38, 0xB7, 0x6C, 0x08,
    0xDF, 0xE7, 0x6E, 0x3A, 0xD6, 0x5A, 0xC5, 0x58, 0x09, 0xE4, 0xAB, 0x89, 0x3A, 0x31, 0x53, 0x07,
];

/// `reporting::SignatureVerifier`: checks Ed25519 signatures of the messages
/// received from the server.
pub struct SignatureVerifier<P> {
    primitives: Arc<P>,
    // Ed25519 public key, which must consist of KEY_SIZE bytes.
    verification_public_key: Vec<u8>,
}

impl<P: Primitives> SignatureVerifier<P> {
    /// Creates a verifier for `verification_public_key`, with the cryptography
    /// of `primitives`.
    pub fn new(primitives: Arc<P>, verification_public_key: &[u8]) -> Self {
        Self {
            primitives,
            verification_public_key: verification_public_key.to_vec(),
        }
    }

    /// Returns an error status if `signature` does not match `message`. The
    /// signature must be `SIGNATURE_SIZE` bytes long. The sizes are checked
    /// before the signature itself.
    pub fn verify(&self, message: &[u8], signature: &[u8]) -> Status {
        let Ok(signature) = <[u8; SIGNATURE_SIZE]>::try_from(signature) else {
            return Status::new(error::FAILED_PRECONDITION, "Wrong signature size");
        };
        let Ok(key) = <[u8; KEY_SIZE]>::try_from(self.verification_public_key.as_slice()) else {
            return Status::new(error::FAILED_PRECONDITION, "Wrong public key size");
        };
        if !verify_signature(&*self.primitives, &key, message, &signature) {
            return Status::new(error::INVALID_ARGUMENT, "Verification failed");
        }
        Status::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_primitives::{fake_ed25519_public, fake_ed25519_sign, FakePrimitives};
    use crate::rand_util::random_bytes;
    use components_services_s5::primitives::NONCE_SIZE;

    const MESSAGE: &[u8] = b"ABCDEF 012345";

    struct KeyPair {
        private_key: [u8; KEY_SIZE],
        public_value: [u8; KEY_SIZE],
    }

    fn generate_key_pair() -> KeyPair {
        // Generate new pair of private key and public value.
        let mut private_key = [0u8; KEY_SIZE];
        random_bytes(&mut private_key);
        KeyPair {
            private_key,
            public_value: fake_ed25519_public(&private_key),
        }
    }

    #[test]
    fn sign_and_verify() {
        let key_pair = generate_key_pair();
        // Sign the message.
        let signature = fake_ed25519_sign(&key_pair.private_key, MESSAGE);
        // Verify the signature.
        let verifier = SignatureVerifier::new(Arc::new(FakePrimitives), &key_pair.public_value);
        let status = verifier.verify(MESSAGE, &signature);
        assert!(status.ok(), "{}", status.message());
    }

    #[test]
    fn sign_and_fail_bad_signature() {
        let key_pair = generate_key_pair();
        // Sign the message.
        let mut signature = fake_ed25519_sign(&key_pair.private_key, MESSAGE);
        // Verify the signature - wrong length.
        let verifier = SignatureVerifier::new(Arc::new(FakePrimitives), &key_pair.public_value);
        let status = verifier.verify(MESSAGE, &signature[..SIGNATURE_SIZE - 1]);
        assert_eq!(status.code(), error::FAILED_PRECONDITION);
        assert!(status.message().contains("Wrong signature size"));
        // Verify the signature - mismatch.
        signature[0] = !signature[0];
        let status = verifier.verify(MESSAGE, &signature);
        assert_eq!(status.code(), error::INVALID_ARGUMENT);
        assert!(status.message().contains("Verification failed"));
    }

    #[test]
    fn sign_and_fail_bad_public_key() {
        let mut key_pair = generate_key_pair();
        // Sign the message.
        let signature = fake_ed25519_sign(&key_pair.private_key, MESSAGE);
        // Verify the public key - wrong length.
        let verifier = SignatureVerifier::new(
            Arc::new(FakePrimitives),
            &key_pair.public_value[..KEY_SIZE - 1],
        );
        let status = verifier.verify(MESSAGE, &signature);
        assert_eq!(status.code(), error::FAILED_PRECONDITION);
        assert!(status.message().contains("Wrong public key size"));
        // Verify the public key - mismatch.
        key_pair.public_value[0] = !key_pair.public_value[0];
        let verifier2 = SignatureVerifier::new(Arc::new(FakePrimitives), &key_pair.public_value);
        let status = verifier2.verify(MESSAGE, &signature);
        assert_eq!(status.code(), error::INVALID_ARGUMENT);
        assert!(status.message().contains("Verification failed"));
    }

    const PROD_KEY_IN_TEST: [u8; 32] = [
        0x51, 0x2D, 0x53, 0xA3, 0xF5, 0xEB, 0x01, 0xCE, 0xDA, 0xFC, 0x8E, 0x79, 0xE7, 0x0F, 0xE1,
        0x65, 0xDC, 0x14, 0x86, 0x53, 0x8B, 0x97, 0x5A, 0x2D, 0x70, 0x08, 0xCB, 0xCA, 0x60, 0xC3,
        0x55, 0xE6,
    ];

    const DEV_KEY_IN_TEST: [u8; 32] = [
        0xC6, 0x2C, 0x4D, 0x25, 0x9E, 0x3E, 0x99, 0xA0, 0x2E, 0x08, 0x15, 0x8C, 0x38, 0xB7, 0x6C,
        0x08, 0xDF, 0xE7, 0x6E, 0x3A, 0xD6, 0x5A, 0xC5, 0x58, 0x09, 0xE4, 0xAB, 0x89, 0x3A, 0x31,
        0x53, 0x07,
    ];

    const DEV_DATA_TO_SIGN: [u8; 36] = [
        0x4D, 0x22, 0x5C, 0x4C, 0x74, 0x23, 0x82, 0x80, 0x58, 0xA2, 0x31, 0xA2, 0xC6, 0xE2, 0x6D,
        0xDA, 0x48, 0x82, 0x7A, 0x9C, 0xF7, 0xD0, 0x4A, 0xF2, 0xFD, 0x19, 0x03, 0x7F, 0xC5, 0x6F,
        0xBB, 0x49, 0xAF, 0x91, 0x7B, 0x74,
    ];

    const DEV_SERVER_SIGNATURE: [u8; 64] = [
        0x0C, 0xA4, 0xAF, 0xE3, 0x27, 0x06, 0xD1, 0x4F, 0x0E, 0x05, 0x44, 0x74, 0x0D, 0x4F, 0xA0,
        0x4C, 0x26, 0xB1, 0x0C, 0x44, 0x92, 0x0F, 0x96, 0xAF, 0x5A, 0x7E, 0x45, 0xED, 0x61, 0xB7,
        0x87, 0xA8, 0xA3, 0x98, 0x52, 0x97, 0x8D, 0x56, 0xA3, 0xED, 0xF7, 0x9B, 0x54, 0x17, 0x61,
        0x32, 0x6C, 0x06, 0x29, 0xBF, 0x30, 0x4E, 0x88, 0x72, 0xAB, 0xE3, 0x60, 0xDA, 0xF0, 0x37,
        0xEB, 0x56, 0x28, 0x0B,
    ];

    const PROD_DATA_TO_SIGN: [u8; 36] = [
        0xB3, 0xF9, 0xA3, 0xCC, 0xEB, 0x42, 0x88, 0x6B, 0x3F, 0x7B, 0x93, 0xC3, 0xD3, 0x61, 0x9C,
        0x45, 0xB4, 0xD7, 0x4B, 0x7B, 0x4F, 0xA7, 0x1A, 0x29, 0xE1, 0x95, 0x14, 0xA4, 0x8C, 0x21,
        0x36, 0x9F, 0x34, 0xA7, 0x4A, 0x57,
    ];

    const PROD_SERVER_SIGNATURE: [u8; 64] = [
        0x17, 0xA4, 0x18, 0xA3, 0x78, 0x7A, 0x75, 0x24, 0xD9, 0x81, 0x3D, 0x9F, 0x17, 0x28, 0x40,
        0xD8, 0xE7, 0x67, 0x88, 0x17, 0x44, 0x7C, 0xC2, 0x1A, 0xE2, 0x73, 0xAC, 0xB1, 0x0B, 0xCE,
        0x60, 0xBB, 0x30, 0x58, 0xCE, 0xF6, 0x8E, 0x33, 0xB6, 0xC6, 0x18, 0x3C, 0xA7, 0xD4, 0x38,
        0x91, 0x90, 0x2C, 0xBC, 0xB9, 0x76, 0x3C, 0xFF, 0x6F, 0x84, 0xEC, 0x2D, 0x1E, 0x73, 0x43,
        0x1B, 0x75, 0x5E, 0x0E,
    ];

    /// Accepts exactly one triple of key, message and signature. The other
    /// primitives are those of [`FakePrimitives`]. The real Ed25519 check is the
    /// library call, which this crate takes as a trait, and the tree has no
    /// Ed25519 implementation for the test.
    struct AcceptOnlyTriple {
        key: [u8; KEY_SIZE],
        message: &'static [u8],
        signature: [u8; SIGNATURE_SIZE],
    }

    impl Primitives for AcceptOnlyTriple {
        type X25519PrivateKey = <FakePrimitives as Primitives>::X25519PrivateKey;

        fn generate_x25519_private_key(&self) -> Self::X25519PrivateKey {
            FakePrimitives.generate_x25519_private_key()
        }

        fn x25519_public_value(&self, key: &Self::X25519PrivateKey) -> [u8; KEY_SIZE] {
            FakePrimitives.x25519_public_value(key)
        }

        fn x25519(
            &self,
            peer_public_value: &[u8; KEY_SIZE],
            key: &Self::X25519PrivateKey,
            shared_secret: &mut [u8; KEY_SIZE],
        ) -> bool {
            FakePrimitives.x25519(peer_public_value, key, shared_secret)
        }

        fn hkdf_sha256_empty_salt_and_info(
            &self,
            shared_secret: &[u8; KEY_SIZE],
            symmetric_key: &mut [u8; KEY_SIZE],
        ) {
            FakePrimitives.hkdf_sha256_empty_salt_and_info(shared_secret, symmetric_key)
        }

        fn chacha20_poly1305_seal(
            &self,
            key: &[u8; KEY_SIZE],
            nonce: &[u8; NONCE_SIZE],
            input: &[u8],
        ) -> Vec<u8> {
            FakePrimitives.chacha20_poly1305_seal(key, nonce, input)
        }

        fn ed25519_verify(
            &self,
            verification_key: &[u8; KEY_SIZE],
            message: &[u8],
            signature: &[u8; SIGNATURE_SIZE],
        ) -> bool {
            *verification_key == self.key && message == self.message && *signature == self.signature
        }
    }

    #[test]
    fn validate_fixed_key() {
        // The dev data is signed on the DEV server, producing the dev signature.
        assert_eq!(verification_key_dev(), &DEV_KEY_IN_TEST[..]);
        let dev_verifier = SignatureVerifier::new(
            Arc::new(AcceptOnlyTriple {
                key: DEV_KEY_IN_TEST,
                message: &DEV_DATA_TO_SIGN,
                signature: DEV_SERVER_SIGNATURE,
            }),
            verification_key_dev(),
        );
        let dev_result = dev_verifier.verify(&DEV_DATA_TO_SIGN, &DEV_SERVER_SIGNATURE);
        assert!(dev_result.ok(), "{}", dev_result.message());

        // The prod data is signed on the PROD server, producing the prod signature.
        assert_eq!(verification_key(), &PROD_KEY_IN_TEST[..]);
        let prod_verifier = SignatureVerifier::new(
            Arc::new(AcceptOnlyTriple {
                key: PROD_KEY_IN_TEST,
                message: &PROD_DATA_TO_SIGN,
                signature: PROD_SERVER_SIGNATURE,
            }),
            verification_key(),
        );
        let prod_result = prod_verifier.verify(&PROD_DATA_TO_SIGN, &PROD_SERVER_SIGNATURE);
        assert!(prod_result.ok(), "{}", prod_result.message());
    }
}
