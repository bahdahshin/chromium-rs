// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/device_identity/chromeos/token_encryptor.{h,cc}`.
//!
//! The encryption is the one the C++ uses: AES-256-CTR with a key that PBKDF2
//! derives from the system salt. The encryption itself comes from
//! `crypto-s1`'s [`Primitives`] trait, and the random bytes come from a
//! [`SecureRandom`]. Neither is written here.
//!
//! The C++ `base::SysInfo::IsRunningOnChromeOS()` check is a [`SysInfo`] trait
//! here. Outside ChromeOS the encryptor does nothing and returns its input.
//!
//! The C++ strings hold bytes, so the functions take and return `&[u8]` and
//! `Vec<u8>`. The encrypted values are hex text, and they are bytes too.

use std::rc::Rc;

use crypto_s1::primitives::Primitives;
use third_party_api::crypto::SecureRandom;

/// The PBKDF2 iteration count of the key derivation.
const PBKDF2_ITERATIONS: u32 = 1000;
/// The size of the derived AES-256 key.
const DERIVED_KEY_SIZE: usize = 32;
/// The size of the counter (nonce) of AES-CTR.
const NONCE_SIZE: usize = 16;

/// `base::SysInfo::IsRunningOnChromeOS()`.
pub trait SysInfo {
    /// Returns true if the system is ChromeOS.
    fn is_running_on_chrome_os(&self) -> bool;
}

/// `ash::TokenEncryptor`: encrypts and decrypts tokens with the system salt.
///
/// Neither method provides confidentiality: the salt is stored in the clear.
/// The "weak" methods use a counter that is the salt itself, so they give the
/// same encoding for the same token. The functions of the C++ interface are
/// these methods.
pub trait TokenEncryptor {
    /// `EncryptWithSystemSalt(token)`: encrypts `token` with a random counter.
    /// The result is the hex counter followed by the hex ciphertext.
    fn encrypt_with_system_salt(&self, token: &[u8]) -> Vec<u8>;

    /// `DecryptWithSystemSalt(encrypted_token_hex)`. Returns an empty value if
    /// the input is corrupt.
    fn decrypt_with_system_salt(&self, encrypted_token_hex: &[u8]) -> Vec<u8>;

    /// `WeakEncryptWithSystemSalt(token)`. Kept only for tests: `is_test` must
    /// be true, as the C++ `CHECK_IS_TEST()` requires.
    ///
    /// # Panics
    ///
    /// Panics if `is_test` is false.
    fn weak_encrypt_with_system_salt(&self, token: &[u8], is_test: bool) -> Vec<u8>;

    /// `WeakDecryptWithSystemSalt(encrypted_token_hex)`. Returns an empty value
    /// if the input is corrupt.
    fn weak_decrypt_with_system_salt(&self, encrypted_token_hex: &[u8]) -> Vec<u8>;
}

/// `ash::CryptohomeTokenEncryptor`: the encryptor that the production code uses,
/// keyed by the system salt of the cryptohome daemon.
pub struct CryptohomeTokenEncryptor {
    primitives: Rc<dyn Primitives>,
    random: Rc<dyn SecureRandom>,
    sys_info: Rc<dyn SysInfo>,
    key: [u8; DERIVED_KEY_SIZE],
    nonce: [u8; NONCE_SIZE],
}

/// Lower-case hex of `bytes`, as `base::HexEncodeLower` gives.
fn hex_encode_lower(bytes: &[u8]) -> Vec<u8> {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = Vec::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)]);
        out.push(DIGITS[usize::from(byte & 0x0f)]);
    }
    out
}

/// `base::HexStringToBytes`: an even number of hex digits, in either case.
/// The empty text is valid, and gives no bytes.
fn hex_decode(text: &[u8]) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    text.chunks_exact(2)
        .map(|pair| {
            let high = char::from(pair[0]).to_digit(16)?;
            let low = char::from(pair[1]).to_digit(16)?;
            u8::try_from(high * 16 + low).ok()
        })
        .collect()
}

impl CryptohomeTokenEncryptor {
    /// `CryptohomeTokenEncryptor(system_salt)`.
    ///
    /// # Panics
    ///
    /// Panics if `system_salt` is shorter than 16 bytes. The C++ constructor
    /// checks that the salt is not empty, and then takes its first 16 bytes
    /// with a check that fails for a shorter salt.
    pub fn new(
        system_salt: &[u8],
        primitives: Rc<dyn Primitives>,
        random: Rc<dyn SecureRandom>,
        sys_info: Rc<dyn SysInfo>,
    ) -> Self {
        assert!(
            !system_salt.is_empty(),
            "CryptohomeTokenEncryptor: empty system salt"
        );
        assert!(
            system_salt.len() >= NONCE_SIZE,
            "CryptohomeTokenEncryptor: system salt shorter than the counter"
        );
        let mut key = [0u8; DERIVED_KEY_SIZE];
        // The C++ helper takes the salt as password and as salt. Its result is
        // not checked: it only fails for invalid sizes, which are fixed here.
        let derived =
            primitives.pbkdf2_hmac_sha1(system_salt, system_salt, PBKDF2_ITERATIONS, &mut key);
        assert!(derived, "PBKDF2-HMAC-SHA1 failed for fixed sizes");
        let mut nonce = [0u8; NONCE_SIZE];
        nonce.copy_from_slice(&system_salt[..NONCE_SIZE]);
        Self {
            primitives,
            random,
            sys_info,
            key,
            nonce,
        }
    }

    /// AES-256-CTR of `input` with `counter`. The sizes are valid, so the
    /// primitive does not fail.
    fn aes_ctr(&self, counter: &[u8; NONCE_SIZE], input: &[u8]) -> Vec<u8> {
        let mut output = vec![0u8; input.len()];
        let done = self
            .primitives
            .aes_ctr(&self.key, counter, input, &mut output);
        assert!(done, "AES-CTR failed for a fixed key size");
        output
    }

    fn on_chrome_os(&self) -> bool {
        self.sys_info.is_running_on_chrome_os()
    }
}

impl TokenEncryptor for CryptohomeTokenEncryptor {
    fn encrypt_with_system_salt(&self, token: &[u8]) -> Vec<u8> {
        // Token encryption is not done while debugging.
        if !self.on_chrome_os() {
            return token.to_vec();
        }

        let mut nonce = [0u8; NONCE_SIZE];
        self.random.fill(&mut nonce);
        let ciphertext = self.aes_ctr(&nonce, token);

        // The nonce (counter) and the encrypted data, both hex-encoded.
        let mut out = hex_encode_lower(&nonce);
        out.extend(hex_encode_lower(&ciphertext));
        out
    }

    fn decrypt_with_system_salt(&self, encrypted_token_hex: &[u8]) -> Vec<u8> {
        // Token encryption is not done while debugging.
        if !self.on_chrome_os() {
            return encrypted_token_hex.to_vec();
        }

        // Convert the token from hex to bytes, and split the counter off its start.
        let Some(encrypted_token) = hex_decode(encrypted_token_hex) else {
            // "Corrupt encrypted token found."
            return Vec::new();
        };
        if encrypted_token.len() < NONCE_SIZE {
            // "Corrupt encrypted token found, too short."
            return Vec::new();
        }
        let mut nonce = [0u8; NONCE_SIZE];
        nonce.copy_from_slice(&encrypted_token[..NONCE_SIZE]);
        self.aes_ctr(&nonce, &encrypted_token[NONCE_SIZE..])
    }

    fn weak_encrypt_with_system_salt(&self, token: &[u8], is_test: bool) -> Vec<u8> {
        // Only tests should ever use this.
        assert!(is_test, "WeakEncryptWithSystemSalt outside of tests");

        // Token encryption is not done while debugging.
        if !self.on_chrome_os() {
            return token.to_vec();
        }

        hex_encode_lower(&self.aes_ctr(&self.nonce, token))
    }

    fn weak_decrypt_with_system_salt(&self, encrypted_token_hex: &[u8]) -> Vec<u8> {
        // Token encryption is not done while debugging.
        if !self.on_chrome_os() {
            return encrypted_token_hex.to_vec();
        }

        let Some(encrypted_token) = hex_decode(encrypted_token_hex) else {
            // "Corrupt encrypted token found."
            return Vec::new();
        };
        self.aes_ctr(&self.nonce, &encrypted_token)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use crypto_s1::reference::ReferencePrimitives;

    use super::*;

    /// A salt that is obviously not random, of a normal length and not all zeros.
    fn salt_for_testing() -> Vec<u8> {
        (0..16u8)
            .map(|i| 7u8.wrapping_mul(i).wrapping_add(1))
            .collect()
    }

    /// `base::test::ScopedRunningOnChromeOS`: the system is ChromeOS.
    struct OnChromeOs;

    impl SysInfo for OnChromeOs {
        fn is_running_on_chrome_os(&self) -> bool {
            true
        }
    }

    /// Not ChromeOS: the encryptor does nothing.
    struct NotChromeOs;

    impl SysInfo for NotChromeOs {
        fn is_running_on_chrome_os(&self) -> bool {
            false
        }
    }

    /// A random source that counts up, so that each nonce is different.
    struct CountingRandom {
        next: Cell<u8>,
    }

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out {
                let value = self.next.get();
                self.next.set(value.wrapping_add(1));
                *byte = value;
            }
        }
    }

    fn encryptor(sys_info: Rc<dyn SysInfo>) -> CryptohomeTokenEncryptor {
        CryptohomeTokenEncryptor::new(
            &salt_for_testing(),
            Rc::new(ReferencePrimitives),
            Rc::new(CountingRandom { next: Cell::new(0) }),
            sys_info,
        )
    }

    #[test]
    fn test_round_trip() {
        let token_encryptor = encryptor(Rc::new(OnChromeOs));

        let token_a = b"1234567890".to_vec();
        let token_b = b"abcdef".to_vec();

        let encrypted_a = token_encryptor.encrypt_with_system_salt(&token_a);
        let encrypted_b = token_encryptor.encrypt_with_system_salt(&token_b);
        assert_ne!(encrypted_a, token_a);
        assert_ne!(encrypted_b, token_b);

        let decrypted_a = token_encryptor.decrypt_with_system_salt(&encrypted_a);
        let decrypted_b = token_encryptor.decrypt_with_system_salt(&encrypted_b);
        assert_eq!(decrypted_a, token_a);
        assert_eq!(decrypted_b, token_b);
    }

    #[test]
    fn test_round_trip_for_weak_encryption() {
        let token_encryptor = encryptor(Rc::new(OnChromeOs));

        let token_a = b"1234567890".to_vec();
        let token_b = b"abcdef".to_vec();

        let encrypted_a = token_encryptor.weak_encrypt_with_system_salt(&token_a, true);
        let encrypted_b = token_encryptor.weak_encrypt_with_system_salt(&token_b, true);
        assert_ne!(encrypted_a, token_a);
        assert_ne!(encrypted_b, token_b);

        let decrypted_a = token_encryptor.weak_decrypt_with_system_salt(&encrypted_a);
        let decrypted_b = token_encryptor.weak_decrypt_with_system_salt(&encrypted_b);
        assert_eq!(decrypted_a, token_a);
        assert_eq!(decrypted_b, token_b);
    }

    #[test]
    #[should_panic(expected = "outside of tests")]
    fn weak_encrypt_outside_of_tests_panics() {
        let token_encryptor = encryptor(Rc::new(OnChromeOs));
        let _ = token_encryptor.weak_encrypt_with_system_salt(b"token", false);
    }

    /// The encryptor doesn't actually do any encryption when running outside of
    /// ChromeOS. Test that this is what actually happens.
    #[test]
    fn test_noop_outside_of_chrome_os() {
        let token_encryptor = encryptor(Rc::new(NotChromeOs));

        let token_a = b"1234567890".to_vec();
        let token_b = b"abcdef".to_vec();

        let encrypted_a = token_encryptor.encrypt_with_system_salt(&token_a);
        let encrypted_b = token_encryptor.encrypt_with_system_salt(&token_b);
        assert_eq!(encrypted_a, token_a);
        assert_eq!(encrypted_b, token_b);

        let decrypted_a = token_encryptor.decrypt_with_system_salt(&encrypted_a);
        let decrypted_b = token_encryptor.decrypt_with_system_salt(&encrypted_b);
        assert_eq!(decrypted_a, token_a);
        assert_eq!(decrypted_b, token_b);
    }

    #[test]
    fn corrupt_input_decrypts_to_nothing() {
        let token_encryptor = encryptor(Rc::new(OnChromeOs));
        // Not hex.
        assert!(token_encryptor.decrypt_with_system_salt(b"zz").is_empty());
        // Odd length.
        assert!(token_encryptor.decrypt_with_system_salt(b"abc").is_empty());
        // Shorter than the counter.
        assert!(token_encryptor.decrypt_with_system_salt(b"0011").is_empty());
        assert!(token_encryptor
            .weak_decrypt_with_system_salt(b"0g")
            .is_empty());
    }
}
