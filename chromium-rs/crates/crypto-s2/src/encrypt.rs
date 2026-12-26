// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto/encrypt.h` and `crypto/encrypt.cc`: one-shot RSA-OAEP encryption.

use crate::keypair::{KeyId, KeyLibrary, PrivateKey, PublicKey};
use crate::{check, check_bool};

/// `SHA_DIGEST_LENGTH`: the size of a SHA-1 digest, which OAEP uses twice.
const SHA_DIGEST_LENGTH: usize = 20;

/// `crypto::encrypt::EncryptionKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncryptionKind {
    /// Deprecated; do not add new uses of SHA-1 without talking to the owners.
    RsaOaepSha1,
}

/// `crypto::encrypt::Encrypt`.
///
/// # Panics
///
/// Panics if the library cannot encrypt, for example if the message is too long.
pub fn encrypt<L: KeyLibrary>(
    lib: &L,
    kind: EncryptionKind,
    key: &PublicKey<L::Key>,
    plaintext: &[u8],
) -> Vec<u8> {
    match kind {
        EncryptionKind::RsaOaepSha1 => check(
            lib.rsa_oaep_sha1_encrypt(key.key(), plaintext),
            "EVP_PKEY_encrypt",
        ),
    }
}

/// `crypto::encrypt::Decrypt`. Returns `None` if decryption fails.
///
/// # Panics
///
/// Panics if `key` is not an RSA key. The C++ code CHECKs `EVP_PKEY_decrypt_init`,
/// which fails for other key types.
pub fn decrypt<L: KeyLibrary>(
    lib: &L,
    kind: EncryptionKind,
    key: &PrivateKey<L::Key>,
    ciphertext: &[u8],
) -> Option<Vec<u8>> {
    match kind {
        EncryptionKind::RsaOaepSha1 => {
            check_bool(
                lib.key_id(key.key()) == KeyId::Rsa,
                "CHECK(EVP_PKEY_decrypt_init)",
            );
            lib.rsa_oaep_sha1_decrypt(key.key(), ciphertext)
        }
    }
}

/// `crypto::encrypt::GetCiphertextSize` for a public key: the modulus size.
pub fn get_ciphertext_size_public<L: KeyLibrary>(lib: &L, key: &PublicKey<L::Key>) -> usize {
    lib.key_size(key.key())
}

/// `crypto::encrypt::GetCiphertextSize` for a private key: the modulus size.
pub fn get_ciphertext_size_private<L: KeyLibrary>(lib: &L, key: &PrivateKey<L::Key>) -> usize {
    lib.key_size(key.key())
}

/// `crypto::encrypt::GetMaxPlaintextSize` for a public key.
///
/// The subtraction wraps, as the C++ `size_t` arithmetic does, so a key too
/// small for OAEP gives a very large result.
pub fn get_max_plaintext_size_public<L: KeyLibrary>(
    lib: &L,
    kind: EncryptionKind,
    key: &PublicKey<L::Key>,
) -> usize {
    match kind {
        EncryptionKind::RsaOaepSha1 => get_ciphertext_size_public(lib, key)
            .wrapping_sub(2)
            .wrapping_sub(2 * SHA_DIGEST_LENGTH),
    }
}

/// `crypto::encrypt::GetMaxPlaintextSize` for a private key.
///
/// The subtraction wraps, as the C++ `size_t` arithmetic does.
pub fn get_max_plaintext_size_private<L: KeyLibrary>(
    lib: &L,
    kind: EncryptionKind,
    key: &PrivateKey<L::Key>,
) -> usize {
    match kind {
        EncryptionKind::RsaOaepSha1 => get_ciphertext_size_private(lib, key)
            .wrapping_sub(2)
            .wrapping_sub(2 * SHA_DIGEST_LENGTH),
    }
}

#[cfg(test)]
mod tests;
