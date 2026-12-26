// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_crypto.h` and `.cc`.
//!
//! The wrapped keys, the member proofs and the rotation proofs. The primitives
//! are those of [`SecureBoxCrypto`], the same as in [`crate::securebox`].

use crate::securebox::{
    secure_box_symmetric_decrypt, secure_box_symmetric_encrypt, AeadAlgorithm, SecureBoxCrypto,
    SecureBoxPrivateKey, SecureBoxPublicKey,
};

/// `kHMACDigestLength`.
const HMAC_DIGEST_LENGTH: usize = 32;
/// `kWrappedKeyHeader`: the header of a wrapped trusted vault key.
const WRAPPED_KEY_HEADER: &[u8] = b"V1 shared_key";
/// `kProductKeyIvSize`.
const PRODUCT_KEY_IV_SIZE: usize = 12;

/// `GetProductKeyAeadAlgorithm`: the AES-GCM algorithm for a domain key, by
/// its length. Unsupported lengths and all-zero keys (which include the
/// constant trusted vault key) give `None`.
fn get_product_key_aead_algorithm(domain_key: &[u8]) -> Option<AeadAlgorithm> {
    let is_aes_128 = domain_key.len() == AeadAlgorithm::Aes128Gcm.key_size();
    let is_aes_256 = domain_key.len() == AeadAlgorithm::Aes256Gcm.key_size();
    if (!is_aes_128 && !is_aes_256) || domain_key.iter().all(|&byte| byte == 0) {
        return None;
    }
    Some(if is_aes_128 {
        AeadAlgorithm::Aes128Gcm
    } else {
        AeadAlgorithm::Aes256Gcm
    })
}

/// `DecryptTrustedVaultWrappedKey`. `None` if decryption fails.
pub fn decrypt_trusted_vault_wrapped_key<C: SecureBoxCrypto>(
    private_key: &SecureBoxPrivateKey<C>,
    wrapped_key: &[u8],
) -> Option<Vec<u8>> {
    private_key.decrypt(&[], WRAPPED_KEY_HEADER, wrapped_key)
}

/// `ComputeTrustedVaultWrappedKey`.
pub fn compute_trusted_vault_wrapped_key<C: SecureBoxCrypto>(
    public_key: &SecureBoxPublicKey<C>,
    trusted_vault_key: &[u8],
) -> Vec<u8> {
    public_key.encrypt(&[], WRAPPED_KEY_HEADER, trusted_vault_key)
}

/// `ComputeMemberProof`: the HMAC-SHA256 of the public key, keyed by the
/// trusted vault key.
pub fn compute_member_proof<C: SecureBoxCrypto>(
    key: &SecureBoxPublicKey<C>,
    trusted_vault_key: &[u8],
) -> [u8; 32] {
    C::hmac_sha256(trusted_vault_key, &key.export_to_bytes())
}

/// `VerifyMemberProof`. `false` if the proof does not have the HMAC length.
pub fn verify_member_proof<C: SecureBoxCrypto>(
    key: &SecureBoxPublicKey<C>,
    trusted_vault_key: &[u8],
    member_proof: &[u8],
) -> bool {
    // `to_fixed_extent<kHMACDigestLength>()`: any other length fails.
    let Ok(proof) = <&[u8; HMAC_DIGEST_LENGTH]>::try_from(member_proof) else {
        return false;
    };
    C::hmac_sha256_verify(trusted_vault_key, &key.export_to_bytes(), proof)
}

/// `ComputeRotationProof`. The constant payload is added because of
/// crbug.com/192545331, and to stay consistent with the rotation proof on
/// other platforms. The payload is irrelevant for validating the proof.
pub fn compute_rotation_proof<C: SecureBoxCrypto>(
    trusted_vault_key: &[u8],
    prev_trusted_vault_key: &[u8],
) -> Vec<u8> {
    const PAYLOAD: [u8; 1] = [0x00];
    secure_box_symmetric_encrypt::<C>(prev_trusted_vault_key, trusted_vault_key, &PAYLOAD)
}

/// `VerifyRotationProof`.
pub fn verify_rotation_proof<C: SecureBoxCrypto>(
    trusted_vault_key: &[u8],
    prev_trusted_vault_key: &[u8],
    rotation_proof: &[u8],
) -> bool {
    secure_box_symmetric_decrypt::<C>(prev_trusted_vault_key, trusted_vault_key, rotation_proof)
        .is_some()
}

/// `WrapProductKey`: `[12-byte IV || ciphertext || 16-byte tag]`, with a
/// random IV and no additional data. `None` for an empty product key or a
/// domain key that is not AES-128 or AES-256 or is all zero.
pub fn wrap_product_key<C: SecureBoxCrypto>(
    domain_key: &[u8],
    product_key: &[u8],
) -> Option<Vec<u8>> {
    if product_key.is_empty() {
        return None;
    }
    let algorithm = get_product_key_aead_algorithm(domain_key)?;
    let iv = C::random_bytes(PRODUCT_KEY_IV_SIZE);
    let ciphertext = C::aead_seal(algorithm, domain_key, product_key, &iv, &[]);
    let mut wrapped = Vec::with_capacity(iv.len() + ciphertext.len());
    wrapped.extend_from_slice(&iv);
    wrapped.extend_from_slice(&ciphertext);
    Some(wrapped)
}

/// `UnwrapProductKey`. `None` if the input is too short, the domain key is not
/// usable, the authentication fails, or the product key is empty.
pub fn unwrap_product_key<C: SecureBoxCrypto>(
    domain_key: &[u8],
    wrapped_product_key: &[u8],
) -> Option<Vec<u8>> {
    if wrapped_product_key.len() <= PRODUCT_KEY_IV_SIZE {
        return None;
    }
    let algorithm = get_product_key_aead_algorithm(domain_key)?;
    let (iv, ciphertext) = wrapped_product_key.split_at(PRODUCT_KEY_IV_SIZE);
    let plaintext = C::aead_open(algorithm, domain_key, ciphertext, iv, &[])?;
    if plaintext.is_empty() {
        return None;
    }
    Some(plaintext)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::securebox::SecureBoxKeyPair;
    use crate::test_support::FakeCrypto;
    use components_trusted_vault_s1::standalone_trusted_vault_server_constants::get_constant_trusted_vault_key;

    type Keys = SecureBoxKeyPair<FakeCrypto>;

    /// The scalar of the C++ `kEncodedPrivateKey`.
    const ENCODED_PRIVATE_KEY: [u8; 32] = [
        0x49, 0xe0, 0x52, 0x29, 0x3c, 0x29, 0xb5, 0xa5, 0x0b, 0x00, 0x13, 0xee, 0xc9, 0xd0, 0x30,
        0xac, 0x2a, 0xd7, 0x0a, 0x42, 0xfe, 0x09, 0x3b, 0xe0, 0x84, 0x26, 0x46, 0x47, 0xcb, 0x04,
        0xe1, 0x6f,
    ];

    fn make_test_key_pair() -> Keys {
        let Some(key_pair) = Keys::create_by_private_key_import(&ENCODED_PRIVATE_KEY) else {
            panic!("the test scalar does not import");
        };
        key_pair
    }

    #[test]
    fn should_handle_decryption_failure() {
        let key_pair = make_test_key_pair();
        assert_eq!(
            decrypt_trusted_vault_wrapped_key(key_pair.private_key(), &[1, 2, 3, 4]),
            None
        );
    }

    #[test]
    fn should_encrypt_and_decrypt_wrapped_key() {
        let trusted_vault_key = vec![1, 2, 3, 4];
        let key_pair = make_test_key_pair();

        let wrapped = compute_trusted_vault_wrapped_key(key_pair.public_key(), &trusted_vault_key);
        let decrypted = decrypt_trusted_vault_wrapped_key(key_pair.private_key(), &wrapped);
        assert_eq!(decrypted, Some(trusted_vault_key));
    }

    #[test]
    fn should_compute_and_verify_member_proof() {
        let key_pair = make_test_key_pair();
        let trusted_vault_key = [1u8, 2, 3, 4];

        let proof = compute_member_proof(key_pair.public_key(), &trusted_vault_key);
        assert!(verify_member_proof(
            key_pair.public_key(),
            &trusted_vault_key,
            &proof
        ));
    }

    #[test]
    fn should_detect_incorrect_member_proof() {
        let key_pair = make_test_key_pair();
        let correct_trusted_vault_key = [1u8, 2, 3, 4];
        let incorrect_trusted_vault_key = [1u8, 2, 3, 5];

        let proof = compute_member_proof(key_pair.public_key(), &incorrect_trusted_vault_key);
        assert!(!verify_member_proof(
            key_pair.public_key(),
            &correct_trusted_vault_key,
            &proof
        ));
    }

    #[test]
    fn verify_member_proof_rejects_wrong_length() {
        let key_pair = make_test_key_pair();
        let trusted_vault_key = [1u8, 2, 3, 4];
        let proof = compute_member_proof(key_pair.public_key(), &trusted_vault_key);
        assert!(!verify_member_proof(
            key_pair.public_key(),
            &trusted_vault_key,
            &proof[..31]
        ));
    }

    #[test]
    fn should_compute_and_verify_rotation_proof() {
        let trusted_vault_key = vec![1, 2, 3, 4];
        let prev_trusted_vault_key = vec![1, 2, 3, 5];

        let proof =
            compute_rotation_proof::<FakeCrypto>(&trusted_vault_key, &prev_trusted_vault_key);
        assert!(verify_rotation_proof::<FakeCrypto>(
            &trusted_vault_key,
            &prev_trusted_vault_key,
            &proof
        ));
    }

    #[test]
    fn should_detect_incorrect_rotation_proof() {
        let trusted_vault_key = vec![1, 2, 3, 4];
        let prev_trusted_vault_key = vec![1, 2, 3, 5];
        let incorrect_trusted_vault_key = vec![1, 2, 3, 6];

        let proof =
            compute_rotation_proof::<FakeCrypto>(&trusted_vault_key, &incorrect_trusted_vault_key);
        assert!(!verify_rotation_proof::<FakeCrypto>(
            &trusted_vault_key,
            &prev_trusted_vault_key,
            &proof
        ));
    }

    #[test]
    fn should_wrap_and_unwrap_product_key_with_aes256_gcm() {
        let domain_key = vec![0x42u8; 32];
        let product_key = vec![0x7au8; 32];

        let wrapped_1 = wrap_product_key::<FakeCrypto>(&domain_key, &product_key);
        let wrapped_2 = wrap_product_key::<FakeCrypto>(&domain_key, &product_key);
        let (Some(wrapped_1), Some(wrapped_2)) = (wrapped_1, wrapped_2) else {
            panic!("wrapping failed");
        };

        // 12-byte IV + 32-byte ciphertext + 16-byte GCM tag.
        assert_eq!(wrapped_1.len(), 12 + 32 + 16);
        // Random IV must yield distinct ciphertexts.
        assert_ne!(wrapped_1, wrapped_2);
        assert_eq!(
            unwrap_product_key::<FakeCrypto>(&domain_key, &wrapped_1),
            Some(product_key.clone())
        );
        assert_eq!(
            unwrap_product_key::<FakeCrypto>(&domain_key, &wrapped_2),
            Some(product_key)
        );
    }

    #[test]
    fn should_wrap_and_unwrap_product_key_with_aes128_gcm() {
        let domain_key = vec![0x11u8; 16];
        let product_key = vec![0x99u8; 32];

        let Some(wrapped) = wrap_product_key::<FakeCrypto>(&domain_key, &product_key) else {
            panic!("wrapping failed");
        };
        assert_eq!(wrapped.len(), 12 + 32 + 16);
        assert_eq!(
            unwrap_product_key::<FakeCrypto>(&domain_key, &wrapped),
            Some(product_key)
        );
    }

    #[test]
    fn should_reject_invalid_product_key_wrap_inputs() {
        let valid_domain_key = vec![0x42u8; 32];
        let valid_product_key = vec![0x7au8; 32];

        // Empty product key.
        assert_eq!(wrap_product_key::<FakeCrypto>(&valid_domain_key, &[]), None);
        // Constant (16-byte all-zero) and 32-byte all-zero domain keys.
        assert_eq!(
            wrap_product_key::<FakeCrypto>(&get_constant_trusted_vault_key(), &valid_product_key),
            None
        );
        assert_eq!(
            wrap_product_key::<FakeCrypto>(&[0u8; 32], &valid_product_key),
            None
        );
        // Unsupported domain key sizes (empty, 15, 24, 33 bytes).
        assert_eq!(
            wrap_product_key::<FakeCrypto>(&[], &valid_product_key),
            None
        );
        assert_eq!(
            wrap_product_key::<FakeCrypto>(&[1u8; 15], &valid_product_key),
            None
        );
        assert_eq!(
            wrap_product_key::<FakeCrypto>(&[1u8; 24], &valid_product_key),
            None
        );
        assert_eq!(
            wrap_product_key::<FakeCrypto>(&[1u8; 33], &valid_product_key),
            None
        );
    }

    #[test]
    fn should_reject_invalid_product_key_unwrap_inputs() {
        let domain_key = vec![0x42u8; 32];
        let other_domain_key = vec![0x43u8; 32];
        let product_key = vec![0x7au8; 32];
        let Some(wrapped) = wrap_product_key::<FakeCrypto>(&domain_key, &product_key) else {
            panic!("wrapping failed");
        };

        // Wrong domain key.
        assert_eq!(
            unwrap_product_key::<FakeCrypto>(&other_domain_key, &wrapped),
            None
        );
        // Constant / all-zero / wrong-size domain key.
        assert_eq!(
            unwrap_product_key::<FakeCrypto>(&get_constant_trusted_vault_key(), &wrapped),
            None
        );
        assert_eq!(unwrap_product_key::<FakeCrypto>(&[0u8; 32], &wrapped), None);
        assert_eq!(unwrap_product_key::<FakeCrypto>(&[1u8; 24], &wrapped), None);
        // Too short (IV only or shorter).
        assert_eq!(unwrap_product_key::<FakeCrypto>(&domain_key, &[]), None);
        assert_eq!(
            unwrap_product_key::<FakeCrypto>(&domain_key, &[1u8; 12]),
            None
        );
        assert_eq!(
            unwrap_product_key::<FakeCrypto>(&domain_key, &[1u8; 28]),
            None
        );
        // Tampered IV, ciphertext, and tag.
        for idx in [0, 15, wrapped.len() - 1] {
            let mut tampered = wrapped.clone();
            tampered[idx] ^= 0x01;
            assert_eq!(
                unwrap_product_key::<FakeCrypto>(&domain_key, &tampered),
                None
            );
        }
        // A valid AEAD wrapping of an empty plaintext must be rejected.
        let iv = [1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let empty_ciphertext =
            FakeCrypto::aead_seal(AeadAlgorithm::Aes256Gcm, &domain_key, &[], &iv, &[]);
        let mut wrapped_empty = iv.to_vec();
        wrapped_empty.extend_from_slice(&empty_ciphertext);
        assert_eq!(
            unwrap_product_key::<FakeCrypto>(&domain_key, &wrapped_empty),
            None
        );
    }
}
