// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/encryption/primitives.{h,cc}`.
//!
//! The C++ file calls BoringSSL (`crypto::kex`, `crypto::kdf`, `crypto::aead`,
//! `crypto::sign`). The cryptography is not written here: each call is a method
//! of the [`Primitives`] trait, which the caller supplies.

/// `kKeySize`: the size of an X25519 key, an Ed25519 public key and a symmetric key.
pub const KEY_SIZE: usize = 32;
/// `kNonceSize`: the nonce of ChaCha20-Poly1305.
pub const NONCE_SIZE: usize = 12;
/// `kAeadTagSize`: the tag of ChaCha20-Poly1305.
pub const AEAD_TAG_SIZE: usize = 16;
/// `kSignatureSize`: an Ed25519 signature.
pub const SIGNATURE_SIZE: usize = 64;

/// The cryptographic calls of the C++ file.
pub trait Primitives {
    /// The private key of an X25519 exchange.
    type X25519PrivateKey;

    /// `crypto::keypair::PrivateKey::GenerateX25519()`.
    fn generate_x25519_private_key(&self) -> Self::X25519PrivateKey;

    /// `PrivateKey::ToX25519PublicKey()`: the public value of `key`.
    fn x25519_public_value(&self, key: &Self::X25519PrivateKey) -> [u8; KEY_SIZE];

    /// `crypto::kex::X25519(peer_key, key, shared_secret)`: returns whether the
    /// exchange succeeded and writes the shared secret when it did.
    fn x25519(
        &self,
        peer_public_value: &[u8; KEY_SIZE],
        key: &Self::X25519PrivateKey,
        shared_secret: &mut [u8; KEY_SIZE],
    ) -> bool;

    /// `crypto::kdf::Hkdf(kSha256, shared_secret, {}, {}, symmetric_key)`: HKDF
    /// with SHA-256, an empty salt and an empty info.
    fn hkdf_sha256_empty_salt_and_info(
        &self,
        shared_secret: &[u8; KEY_SIZE],
        symmetric_key: &mut [u8; KEY_SIZE],
    );

    /// `crypto::aead::Seal(CHACHA20_POLY1305, key, input, nonce, {})`: the
    /// ciphertext with its tag, without the nonce.
    fn chacha20_poly1305_seal(
        &self,
        key: &[u8; KEY_SIZE],
        nonce: &[u8; NONCE_SIZE],
        input: &[u8],
    ) -> Vec<u8>;

    /// `crypto::sign::Verify(ED25519, key, message, signature)`.
    fn ed25519_verify(
        &self,
        verification_key: &[u8; KEY_SIZE],
        message: &[u8],
        signature: &[u8; SIGNATURE_SIZE],
    ) -> bool;
}

/// `ComputeSharedSecret`: makes an X25519 key, writes its public value to
/// `generated_public_value`, and writes the shared secret with the peer to
/// `shared_secret`. Returns whether the exchange succeeded.
pub fn compute_shared_secret<P: Primitives + ?Sized>(
    primitives: &P,
    peer_public_value: &[u8; KEY_SIZE],
    shared_secret: &mut [u8; KEY_SIZE],
    generated_public_value: &mut [u8; KEY_SIZE],
) -> bool {
    let key = primitives.generate_x25519_private_key();
    *generated_public_value = primitives.x25519_public_value(&key);
    primitives.x25519(peer_public_value, &key, shared_secret)
}

/// `ProduceSymmetricKey`: derives the symmetric key from the shared secret.
pub fn produce_symmetric_key<P: Primitives + ?Sized>(
    primitives: &P,
    shared_secret: &[u8; KEY_SIZE],
    symmetric_key: &mut [u8; KEY_SIZE],
) {
    primitives.hkdf_sha256_empty_salt_and_info(shared_secret, symmetric_key);
}

/// `PerformSymmetricEncryption`: encrypts `input_data` with a zero nonce, and
/// writes the nonce followed by the ciphertext to `output_data`. Always
/// succeeds.
pub fn perform_symmetric_encryption<P: Primitives + ?Sized>(
    primitives: &P,
    key: &[u8; KEY_SIZE],
    input_data: &[u8],
    output_data: &mut Vec<u8>,
) -> bool {
    let nonce = [0u8; NONCE_SIZE];
    let ciphertext = primitives.chacha20_poly1305_seal(key, &nonce, input_data);
    let mut output = Vec::with_capacity(NONCE_SIZE + ciphertext.len());
    output.extend_from_slice(&nonce);
    output.extend_from_slice(&ciphertext);
    *output_data = output;
    true
}

/// `VerifySignature`: checks an Ed25519 signature of `message`.
pub fn verify_signature<P: Primitives + ?Sized>(
    primitives: &P,
    verification_key: &[u8; KEY_SIZE],
    message: &[u8],
    signature: &[u8; SIGNATURE_SIZE],
) -> bool {
    primitives.ed25519_verify(verification_key, message, signature)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the calls, and gives fixed values.
    #[derive(Default)]
    struct FakePrimitives {
        calls: RefCell<Vec<&'static str>>,
        exchange_succeeds: bool,
    }

    impl Primitives for FakePrimitives {
        type X25519PrivateKey = u8;

        fn generate_x25519_private_key(&self) -> u8 {
            self.calls.borrow_mut().push("generate");
            7
        }

        fn x25519_public_value(&self, key: &u8) -> [u8; KEY_SIZE] {
            self.calls.borrow_mut().push("public");
            [*key; KEY_SIZE]
        }

        fn x25519(
            &self,
            peer_public_value: &[u8; KEY_SIZE],
            key: &u8,
            shared_secret: &mut [u8; KEY_SIZE],
        ) -> bool {
            self.calls.borrow_mut().push("x25519");
            for (out, (peer, own)) in shared_secret
                .iter_mut()
                .zip(peer_public_value.iter().zip(std::iter::repeat(key)))
            {
                *out = peer ^ own;
            }
            self.exchange_succeeds
        }

        fn hkdf_sha256_empty_salt_and_info(
            &self,
            shared_secret: &[u8; KEY_SIZE],
            symmetric_key: &mut [u8; KEY_SIZE],
        ) {
            self.calls.borrow_mut().push("hkdf");
            *symmetric_key = *shared_secret;
            symmetric_key[0] = symmetric_key[0].wrapping_add(1);
        }

        fn chacha20_poly1305_seal(
            &self,
            key: &[u8; KEY_SIZE],
            nonce: &[u8; NONCE_SIZE],
            input: &[u8],
        ) -> Vec<u8> {
            self.calls.borrow_mut().push("seal");
            assert_eq!(*nonce, [0u8; NONCE_SIZE]);
            let mut out: Vec<u8> = input.iter().map(|b| b ^ key[0]).collect();
            out.extend_from_slice(&[0xee; AEAD_TAG_SIZE]);
            out
        }

        fn ed25519_verify(
            &self,
            verification_key: &[u8; KEY_SIZE],
            message: &[u8],
            signature: &[u8; SIGNATURE_SIZE],
        ) -> bool {
            self.calls.borrow_mut().push("verify");
            verification_key[0] == message.len() as u8 && signature[0] == 1
        }
    }

    #[test]
    fn compute_shared_secret_writes_the_public_value_and_secret() {
        let primitives = FakePrimitives {
            exchange_succeeds: true,
            ..Default::default()
        };
        let peer = [0x0f; KEY_SIZE];
        let mut shared = [0u8; KEY_SIZE];
        let mut generated = [0u8; KEY_SIZE];
        assert!(compute_shared_secret(
            &primitives,
            &peer,
            &mut shared,
            &mut generated
        ));
        assert_eq!(generated, [7u8; KEY_SIZE]);
        assert_eq!(shared, [0x0f ^ 7u8; KEY_SIZE]);
        assert_eq!(
            *primitives.calls.borrow(),
            vec!["generate", "public", "x25519"]
        );
    }

    #[test]
    fn compute_shared_secret_reports_a_failed_exchange() {
        let primitives = FakePrimitives::default();
        let peer = [1u8; KEY_SIZE];
        let mut shared = [0u8; KEY_SIZE];
        let mut generated = [0u8; KEY_SIZE];
        assert!(!compute_shared_secret(
            &primitives,
            &peer,
            &mut shared,
            &mut generated
        ));
        // The public value is still written, as in C++.
        assert_eq!(generated, [7u8; KEY_SIZE]);
    }

    #[test]
    fn produce_symmetric_key_uses_hkdf() {
        let primitives = FakePrimitives::default();
        let shared = [5u8; KEY_SIZE];
        let mut key = [0u8; KEY_SIZE];
        produce_symmetric_key(&primitives, &shared, &mut key);
        assert_eq!(key[0], 6);
        assert_eq!(key[1..], [5u8; KEY_SIZE - 1]);
        assert_eq!(*primitives.calls.borrow(), vec!["hkdf"]);
    }

    #[test]
    fn encryption_output_is_the_nonce_then_the_ciphertext() {
        let primitives = FakePrimitives::default();
        let key = [3u8; KEY_SIZE];
        let mut output = vec![0xff];
        assert!(perform_symmetric_encryption(
            &primitives,
            &key,
            b"abc",
            &mut output
        ));
        assert_eq!(output.len(), NONCE_SIZE + 3 + AEAD_TAG_SIZE);
        assert_eq!(&output[..NONCE_SIZE], &[0u8; NONCE_SIZE]);
        assert_eq!(
            &output[NONCE_SIZE..NONCE_SIZE + 3],
            &[b'a' ^ 3, b'b' ^ 3, b'c' ^ 3]
        );
        assert_eq!(&output[NONCE_SIZE + 3..], &[0xee; AEAD_TAG_SIZE]);
    }

    #[test]
    fn encryption_of_empty_input_is_the_nonce_and_tag() {
        let primitives = FakePrimitives::default();
        let mut output = Vec::new();
        assert!(perform_symmetric_encryption(
            &primitives,
            &[0u8; KEY_SIZE],
            b"",
            &mut output
        ));
        assert_eq!(output.len(), NONCE_SIZE + AEAD_TAG_SIZE);
    }

    #[test]
    fn verify_signature_passes_the_arguments_through() {
        let primitives = FakePrimitives::default();
        let mut key = [0u8; KEY_SIZE];
        key[0] = 3;
        let mut signature = [0u8; SIGNATURE_SIZE];
        signature[0] = 1;
        assert!(verify_signature(&primitives, &key, b"abc", &signature));
        assert!(!verify_signature(&primitives, &key, b"ab", &signature));
        signature[0] = 0;
        assert!(!verify_signature(&primitives, &key, b"abc", &signature));
    }
}
