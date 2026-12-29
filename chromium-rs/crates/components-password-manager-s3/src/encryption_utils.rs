// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/leak_detection/encryption_utils.{h,cc}`.
//!
//! The hashes and the scrypt KDF are taken from `crypto-s1` through its
//! `Primitives` trait, which the caller supplies. The elliptic-curve
//! commutative cipher (`private_join_and_compute`) is not in the tree, so it is
//! taken as the trait [`CommutativeCipherLibrary`].

use crypto_s1::kdf::{scrypt, ScryptParams};
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash_string;
use crypto_s1::subtle_passkey::SubtlePassKey;

/// `kUsernameHashPrefixLength`: the number of bits kept by [`bucketize_username`].
pub const USERNAME_HASH_PREFIX_LENGTH: usize = 26;

/// The salt of `HashUsername`. It must match the server-side constant.
const USERNAME_SALT: [u8; 32] = [
    0xC4, 0x94, 0xA3, 0x95, 0xF8, 0xC0, 0xE2, 0x3E, 0xA9, 0x23, 0x04, 0x78, 0x70, 0x2C, 0x72, 0x18,
    0x56, 0x54, 0x99, 0xB3, 0xE9, 0x21, 0x18, 0x6C, 0x21, 0x1A, 0x01, 0x22, 0x3C, 0x45, 0x4A, 0xFA,
];

/// The salt of `ScryptHashUsernameAndPassword`. It must match the server-side
/// constant.
const PASSWORD_HASH_SALT: [u8; 32] = [
    0x30, 0x76, 0x2A, 0xD2, 0x3F, 0x7B, 0xA1, 0x9B, 0xF8, 0xE3, 0x42, 0xFC, 0xA1, 0xA7, 0x8D, 0x06,
    0xE6, 0x6B, 0xE4, 0xDB, 0xB8, 0x4F, 0x81, 0x53, 0xC5, 0x03, 0xC8, 0xDB, 0xBD, 0xDE, 0xA5, 0x20,
];

const HASH_KEY_LENGTH: usize = 32;

/// The parameters of `ScryptHashUsernameAndPassword`.
const SCRYPT_PARAMS: ScryptParams = ScryptParams {
    // Scrypt requires this to be a power of 2.
    cost: 1 << 12,
    block_size: 8,
    parallelization: 1,
    max_memory_bytes: 1024 * 1024 * 32,
};

/// `MakeCryptoPassKey`.
pub fn make_crypto_pass_key() -> SubtlePassKey {
    SubtlePassKey::new()
}

/// `ECCommutativeCipher` with `NID_X9_62_prime256v1` and `SHA256`, from the
/// `private_join_and_compute` library. The library is not in the tree. An
/// implementation computes the curve operations and the hash to the curve.
pub trait CommutativeCipher {
    /// `Encrypt`. `None` when the library fails.
    fn encrypt(&self, plaintext: &[u8]) -> Option<Vec<u8>>;
    /// `ReEncrypt`. `None` when the library fails.
    fn re_encrypt(&self, already_encrypted: &[u8]) -> Option<Vec<u8>>;
    /// `Decrypt`. `None` when the library fails.
    fn decrypt(&self, ciphertext: &[u8]) -> Option<Vec<u8>>;
    /// `GetPrivateKeyBytes`.
    fn private_key_bytes(&self) -> Vec<u8>;
}

/// The factory of [`CommutativeCipher`]s.
pub trait CommutativeCipherLibrary {
    /// `ECCommutativeCipher::CreateWithNewKey`. `None` when the library fails.
    fn create_with_new_key(&self) -> Option<Box<dyn CommutativeCipher>>;
    /// `ECCommutativeCipher::CreateFromKey`. `None` when the library fails.
    fn create_from_key(&self, key: &[u8]) -> Option<Box<dyn CommutativeCipher>>;
}

/// `CanonicalizeUsername` for a UTF-8 string. Only the ASCII letters are
/// lowercased. The result is the username without the mail host, and without
/// dots.
pub fn canonicalize_username(username: &str) -> String {
    let lower = username.to_ascii_lowercase();
    // `find_last_of('@')` is `npos` when there is no '@', and then the whole
    // string is kept.
    let user = match lower.rfind('@') {
        Some(at) => &lower[..at],
        None => lower.as_str(),
    };
    user.chars().filter(|&c| c != '.').collect()
}

/// `CanonicalizeUsername` for UTF-16 code units. Only the ASCII letters are
/// lowercased.
pub fn canonicalize_username_utf16(username: &[u16]) -> Vec<u16> {
    let lower: Vec<u16> = username
        .iter()
        .map(|&unit| match u8::try_from(unit) {
            Ok(byte) if byte.is_ascii_uppercase() => u16::from(byte.to_ascii_lowercase()),
            _ => unit,
        })
        .collect();
    let user = match lower.iter().rposition(|&unit| unit == u16::from(b'@')) {
        Some(at) => &lower[..at],
        None => &lower[..],
    };
    user.iter()
        .copied()
        .filter(|&unit| unit != u16::from(b'.'))
        .collect()
}

/// `HashUsername`: SHA-256 of the canonicalized username and the salt.
///
/// The argument must already be canonicalized. This is checked in debug
/// builds, as the C++ `DCHECK` does.
pub fn hash_username(primitives: &dyn Primitives, canonicalized_username: &str) -> Vec<u8> {
    debug_assert_eq!(
        canonicalized_username.to_ascii_lowercase(),
        canonicalized_username
    );
    let mut text = canonicalized_username.as_bytes().to_vec();
    text.extend_from_slice(&USERNAME_SALT);
    sha256_hash_string(primitives, &text)
}

/// `BucketizeUsername`: the first 26 bits of `HashUsername`, as 4 bytes. The
/// bits after the 26th are cleared.
pub fn bucketize_username(primitives: &dyn Primitives, canonicalized_username: &str) -> Vec<u8> {
    // The number of bytes that store `kUsernameHashPrefixLength` bits.
    const PREFIX_BYTES: usize = USERNAME_HASH_PREFIX_LENGTH.div_ceil(8);
    // The number of bits of the last byte that are kept, and the mask for them.
    const PREFIX_REMAINDER: usize = USERNAME_HASH_PREFIX_LENGTH % 8;
    const PREFIX_MASK: u8 = (((1u32 << PREFIX_REMAINDER) - 1) << (8 - PREFIX_REMAINDER)) as u8;

    debug_assert_eq!(
        canonicalized_username.to_ascii_lowercase(),
        canonicalized_username
    );
    let mut prefix: Vec<u8> = hash_username(primitives, canonicalized_username)
        .into_iter()
        .take(PREFIX_BYTES)
        .collect();
    if PREFIX_REMAINDER != 0 {
        if let Some(last) = prefix.last_mut() {
            *last &= PREFIX_MASK;
        }
    }
    prefix
}

/// `ScryptHashUsernameAndPassword`: 32 bytes of scrypt over the username and
/// password, with the username and a salt.
///
/// # Panics
///
/// Panics if the scrypt primitive fails, as the C++ `Scrypt` call does.
pub fn scrypt_hash_username_and_password(
    primitives: &dyn Primitives,
    canonicalized_username: &str,
    password: &str,
) -> Vec<u8> {
    debug_assert_eq!(
        canonicalized_username.to_ascii_lowercase(),
        canonicalized_username
    );
    let mut username_password = canonicalized_username.as_bytes().to_vec();
    username_password.extend_from_slice(password.as_bytes());
    let mut salt = canonicalized_username.as_bytes().to_vec();
    salt.extend_from_slice(&PASSWORD_HASH_SALT);

    let mut result = vec![0u8; HASH_KEY_LENGTH];
    scrypt(
        primitives,
        &SCRYPT_PARAMS,
        &username_password,
        &salt,
        &mut result,
        make_crypto_pass_key(),
    );
    result
}

/// `CipherEncrypt`. Encrypts with a new key and stores the key in `key`. The
/// key is changed only on success.
pub fn cipher_encrypt(
    library: &dyn CommutativeCipherLibrary,
    plaintext: &[u8],
    key: &mut Vec<u8>,
) -> Option<Vec<u8>> {
    let cipher = library.create_with_new_key()?;
    let result = cipher.encrypt(plaintext)?;
    *key = cipher.private_key_bytes();
    Some(result)
}

/// `CipherEncryptWithKey`.
pub fn cipher_encrypt_with_key(
    library: &dyn CommutativeCipherLibrary,
    plaintext: &[u8],
    key: &[u8],
) -> Option<Vec<u8>> {
    let cipher = library.create_from_key(key)?;
    cipher.encrypt(plaintext)
}

/// `CipherReEncrypt`. Encrypts the already encrypted data with a new key and
/// stores the key in `key`. The key is changed only on success.
pub fn cipher_re_encrypt(
    library: &dyn CommutativeCipherLibrary,
    already_encrypted: &[u8],
    key: &mut Vec<u8>,
) -> Option<Vec<u8>> {
    let cipher = library.create_with_new_key()?;
    let result = cipher.re_encrypt(already_encrypted)?;
    *key = cipher.private_key_bytes();
    Some(result)
}

/// `CipherDecrypt`.
pub fn cipher_decrypt(
    library: &dyn CommutativeCipherLibrary,
    ciphertext: &[u8],
    key: &[u8],
) -> Option<Vec<u8>> {
    let cipher = library.create_from_key(key)?;
    cipher.decrypt(ciphertext)
}

/// `CreateNewKey`.
pub fn create_new_key(library: &dyn CommutativeCipherLibrary) -> Option<Vec<u8>> {
    let cipher = library.create_with_new_key()?;
    Some(cipher.private_key_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    #[test]
    fn canonicalize_username_test() {
        // Ignore capitalization and mail hosts.
        assert_eq!(canonicalize_username("test"), "test");
        assert_eq!(canonicalize_username("Test"), "test");
        assert_eq!(canonicalize_username("TEST"), "test");
        assert_eq!(canonicalize_username("test@mail.com"), "test");
        assert_eq!(canonicalize_username("TeSt@MaIl.cOm"), "test");
        assert_eq!(canonicalize_username("TEST@MAIL.COM"), "test");
        // Strip off dots.
        assert_eq!(canonicalize_username("foo.bar@COM"), "foobar");
        // Keep all but the last '@' sign.
        assert_eq!(canonicalize_username("te@st@mail.com"), "te@st");
    }

    #[test]
    fn canonicalize_username_utf16_test() {
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(
            canonicalize_username_utf16(&units("TeSt@MaIl.cOm")),
            units("test")
        );
        assert_eq!(
            canonicalize_username_utf16(&units("foo.bar@COM")),
            units("foobar")
        );
        assert_eq!(
            canonicalize_username_utf16(&units("te@st@mail.com")),
            units("te@st")
        );
        // Non-ASCII letters are not lowercased, as ToLowerASCII does.
        assert_eq!(canonicalize_username_utf16(&units("Ü.x")), units("Üx"));
    }

    #[test]
    fn hash_username_test() {
        // Same test case as used by the server-side implementation:
        // go/passwords-leak-test
        let expected: [u8; 32] = [
            0x3D, 0x70, 0xD3, 0x7B, 0xFC, 0x1A, 0x3D, 0x81, 0x45, 0xE6, 0xC7, 0xA3, 0xA4, 0xD7,
            0x92, 0x76, 0x61, 0xC1, 0xE8, 0xDF, 0x82, 0xBD, 0x0C, 0x9F, 0x61, 0x9A, 0xA3, 0xC9,
            0x96, 0xEC, 0x4C, 0xB3,
        ];
        assert_eq!(hash_username(&ReferencePrimitives, "jonsnow"), expected);
    }

    #[test]
    fn bucketize_username_test() {
        assert_eq!(
            bucketize_username(&ReferencePrimitives, "jonsnow"),
            vec![0x3D, 0x70, 0xD3, 0x40]
        );
    }

    #[test]
    fn scrypt_hash_username_and_password_test() {
        // The expected result was obtained by running the Java implementation
        // of the hash.
        let expected: [u8; 32] = [
            0x99, 0x7E, 0xF6, 0x76, 0x07, 0x4C, 0xCD, 0xB4, 0xC8, 0xAE, 0xDA, 0x1F, 0x72, 0x3D,
            0xF9, 0x67, 0x4C, 0x5B, 0x34, 0xCC, 0x2F, 0xEA, 0x6B, 0x4D, 0x76, 0x7B, 0xF2, 0x83,
            0x85, 0x55, 0x73, 0xFD,
        ];
        assert_eq!(
            scrypt_hash_username_and_password(&ReferencePrimitives, "user", "password123"),
            expected
        );
    }
}
