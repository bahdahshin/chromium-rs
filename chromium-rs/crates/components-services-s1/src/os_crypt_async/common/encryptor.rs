// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/os_crypt/async/common/encryptor.{h,cc}`.
//!
//! The C++ calls `crypto/` for AES-GCM, AES-CBC and random bytes. Those are
//! taken as the [`Cipher`] trait, which the caller supplies. No cryptography is
//! written in this crate.

use std::collections::BTreeMap;
use std::sync::Arc;

use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;

/// The cryptographic calls that the encryptor needs. Implementations must be
/// usable from any thread, since an [`Encryptor`] is shared between threads.
pub trait Cipher: Send + Sync {
    /// AES-256-GCM seal. Returns the ciphertext with the tag appended.
    fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8>;
    /// AES-256-GCM open. `ciphertext` has the tag at the end. Returns `None` if the
    /// tag does not match.
    fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>>;
    /// AES-128-CBC encryption with PKCS#7 padding.
    fn aes_128_cbc_encrypt(&self, key: &[u8], iv: &[u8], plaintext: &[u8]) -> Vec<u8>;
    /// AES-128-CBC decryption. Returns `None` if the padding is not valid.
    fn aes_128_cbc_decrypt(&self, key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>>;
    /// Fills `out` with random bytes (`crypto::RandBytes`).
    fn random_bytes(&self, out: &mut [u8]);
}

/// The size of the AES-GCM nonce, which is stored in front of the ciphertext.
const NONCE_LENGTH: usize = 96 / 8;

/// The IV used with AES-128-CBC. It is 16 spaces.
const FIXED_IV_FOR_AES128_CBC: [u8; 16] = [b' '; 16];

/// The key that old data was encrypted with when the real key is not known. It is
/// PBKDF2-HMAC-SHA1 with one iteration, an empty key and the salt "saltysalt".
const EMPTY_KEY_FOR_AES128_CBC: [u8; 16] = [
    0xd0, 0xd0, 0xec, 0x9c, 0x7d, 0x77, 0xd4, 0x3a, 0xc5, 0x41, 0x87, 0xfa, 0x48, 0x18, 0xd1, 0x7f,
];

/// A key with its algorithm. The algorithm is `None` only for a value made by
/// [`Key::default_construct`], which is not usable.
#[derive(PartialEq, Eq)]
pub struct Key {
    algorithm: Option<Algorithm>,
    key: Vec<u8>,
}

impl Key {
    pub const AES256_GCM_KEY_SIZE: usize = 256 / 8;
    pub const AES128_CBC_KEY_SIZE: usize = 128 / 8;

    /// `Key(span<const uint8_t>, const mojom::Algorithm&)`.
    ///
    /// # Panics
    ///
    /// Panics if `key` has the wrong length for `algorithm`. In C++ this is a
    /// `CHECK_EQ`.
    pub fn new(key: &[u8], algorithm: Algorithm) -> Self {
        match algorithm {
            Algorithm::kAES256GCM => assert_eq!(
                key.len(),
                Self::AES256_GCM_KEY_SIZE,
                "AES-256-GCM keys must be 32 bytes"
            ),
            Algorithm::kAES128CBC => assert_eq!(
                key.len(),
                Self::AES128_CBC_KEY_SIZE,
                "AES-128-CBC keys must be 16 bytes"
            ),
        }
        Self {
            algorithm: Some(algorithm),
            key: key.to_vec(),
        }
    }

    /// `Key(mojo::DefaultConstruct::Tag)`: no algorithm and no key bytes. Only
    /// serialization code makes such a value.
    pub fn default_construct() -> Self {
        Self {
            algorithm: None,
            key: Vec::new(),
        }
    }

    /// `Clone()`. Keys cannot be copied, so this is explicit.
    pub fn clone_key(&self) -> Self {
        Self {
            algorithm: self.algorithm,
            key: self.key.clone(),
        }
    }

    /// Encrypts `plaintext`. For AES-256-GCM the nonce is put at the front.
    ///
    /// # Panics
    ///
    /// Panics if the key has no algorithm.
    fn encrypt(&self, plaintext: &[u8], cipher: &dyn Cipher) -> Vec<u8> {
        let Some(algorithm) = self.algorithm else {
            panic!("Encryptor::Key::Encrypt: the key has no algorithm");
        };
        match algorithm {
            Algorithm::kAES256GCM => {
                let mut nonce = [0u8; NONCE_LENGTH];
                cipher.random_bytes(&mut nonce);
                let ciphertext = cipher.aes_256_gcm_seal(&self.key, &nonce, plaintext);
                // The nonce goes at the front of the ciphertext.
                let mut output = Vec::with_capacity(nonce.len() + ciphertext.len());
                output.extend_from_slice(&nonce);
                output.extend_from_slice(&ciphertext);
                output
            }
            Algorithm::kAES128CBC => {
                cipher.aes_128_cbc_encrypt(&self.key, &FIXED_IV_FOR_AES128_CBC, plaintext)
            }
        }
    }

    /// Decrypts `ciphertext`, which does not have the provider tag in front.
    ///
    /// # Panics
    ///
    /// Panics if the key has no algorithm.
    fn decrypt(&self, ciphertext: &[u8], cipher: &dyn Cipher) -> Option<Vec<u8>> {
        let Some(algorithm) = self.algorithm else {
            panic!("Encryptor::Key::Decrypt: the key has no algorithm");
        };
        match algorithm {
            Algorithm::kAES256GCM => {
                if ciphertext.len() < NONCE_LENGTH {
                    return None;
                }
                // The nonce is at the start of the ciphertext.
                let (nonce, data) = ciphertext.split_at(NONCE_LENGTH);
                cipher.aes_256_gcm_open(&self.key, nonce, data)
            }
            Algorithm::kAES128CBC => {
                if let Some(plaintext) =
                    cipher.aes_128_cbc_decrypt(&self.key, &FIXED_IV_FOR_AES128_CBC, ciphertext)
                {
                    return Some(plaintext);
                }
                // The key may be the empty fallback key. See crbug.com/40055416.
                cipher.aes_128_cbc_decrypt(
                    &EMPTY_KEY_FOR_AES128_CBC,
                    &FIXED_IV_FOR_AES128_CBC,
                    ciphertext,
                )
            }
        }
    }
}

/// Flags that a `decrypt` call sets. Pass them to learn more about the result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecryptFlags {
    /// Set on success when the data should be encrypted again, because the key
    /// has been rotated or a key with a better security level is available.
    pub should_reencrypt: bool,
    /// Set on failure when the key is temporarily unavailable, for example the
    /// keychain is locked. If this is not set, the data is not recoverable.
    pub temporarily_unavailable: bool,
}

/// The keys by provider tag. `None` is a key that is temporarily unavailable.
/// Tags are ordered by bytes, as `std::map<std::string>` is.
pub type KeyRing = BTreeMap<String, Option<Key>>;

/// Encrypts and decrypts data with the keys of a keyring. It is shared with
/// `Arc`, and is immutable after it is made.
///
/// Encrypted data starts with the tag of the provider that encrypted it, so
/// decryption picks the key from the data.
pub struct Encryptor {
    keys: KeyRing,
    /// The provider that encrypts new data. The empty string means encryption
    /// is not available.
    provider_for_encryption: String,
    cipher: Arc<dyn Cipher>,
}

impl Encryptor {
    /// `Encryptor(KeyRing, const std::string&)`: an encryptor with `keys`.
    /// `provider_for_encryption` is the provider that encrypts new data, and must
    /// have a key in `keys` for encryption to work.
    pub fn new(keys: KeyRing, provider_for_encryption: &str, cipher: Arc<dyn Cipher>) -> Self {
        Self {
            keys,
            provider_for_encryption: provider_for_encryption.to_owned(),
            cipher,
        }
    }

    /// `Encryptor()`: no keys, so every encryption fails.
    pub fn empty(cipher: Arc<dyn Cipher>) -> Self {
        Self::new(KeyRing::new(), "", cipher)
    }

    /// `Encryptor(mojo::DefaultConstruct::Tag)`. Same as [`Encryptor::empty`].
    pub fn default_construct(cipher: Arc<dyn Cipher>) -> Self {
        Self::empty(cipher)
    }

    /// Encrypts `data`. The result starts with the provider tag. Empty input gives
    /// empty output. Returns `None` if no key can encrypt.
    pub fn encrypt_string(&self, data: &[u8]) -> Option<Vec<u8>> {
        if data.is_empty() {
            return Some(Vec::new());
        }
        let key = self.keys.get(&self.provider_for_encryption)?.as_ref()?;
        let mut ciphertext = key.encrypt(data, self.cipher.as_ref());
        // The provider tag goes at the front.
        let mut output = self.provider_for_encryption.as_bytes().to_vec();
        output.append(&mut ciphertext);
        Some(output)
    }

    /// `EncryptString(plaintext, ciphertext)`: writes the encrypted data to
    /// `ciphertext`. Returns false, and leaves `ciphertext` alone, on failure.
    pub fn encrypt_string_to(&self, plaintext: &[u8], ciphertext: &mut Vec<u8>) -> bool {
        let Some(encrypted) = self.encrypt_string(plaintext) else {
            return false;
        };
        *ciphertext = encrypted;
        true
    }

    /// Decrypts data made by [`Encryptor::encrypt_string`]. If `flags` is given,
    /// it is set. Returns `None` on failure.
    pub fn decrypt_data(
        &self,
        data: &[u8],
        mut flags: Option<&mut DecryptFlags>,
    ) -> Option<Vec<u8>> {
        if let Some(flags) = flags.as_deref_mut() {
            flags.should_reencrypt = false;
            flags.temporarily_unavailable = false;
        }
        if data.is_empty() {
            return Some(Vec::new());
        }
        for (provider, key) in &self.keys {
            let tag = provider.as_bytes();
            if !data.starts_with(tag) {
                continue;
            }
            let Some(key) = key else {
                // The header matches a key that is temporarily unavailable.
                if let Some(flags) = flags.as_deref_mut() {
                    flags.temporarily_unavailable = true;
                }
                break;
            };
            let ciphertext = data.get(tag.len()..).unwrap_or_default();
            // A matching header with a failed decrypt means the data or the key is
            // invalid. That is a permanent failure.
            let plaintext = key.decrypt(ciphertext, self.cipher.as_ref())?;
            if let Some(flags) = flags.as_deref_mut() {
                flags.should_reencrypt = *provider != self.provider_for_encryption;
            }
            return Some(plaintext);
        }
        None
    }

    /// `DecryptString(ciphertext, plaintext, flags)`: writes the decrypted data to
    /// `plaintext`. Returns false, and leaves `plaintext` alone, on failure.
    pub fn decrypt_string(
        &self,
        ciphertext: &[u8],
        plaintext: &mut Vec<u8>,
        flags: Option<&mut DecryptFlags>,
    ) -> bool {
        let Some(decrypted) = self.decrypt_data(ciphertext, flags) else {
            return false;
        };
        *plaintext = decrypted;
        true
    }

    /// `EncryptString16`: encrypts UTF-16 text as UTF-8. Unpaired surrogates become
    /// U+FFFD, as `base::UTF16ToUTF8` does.
    pub fn encrypt_string16(&self, plaintext: &[u16], ciphertext: &mut Vec<u8>) -> bool {
        let utf8 = String::from_utf16_lossy(plaintext).into_bytes();
        self.encrypt_string_to(&utf8, ciphertext)
    }

    /// `DecryptString16`: decrypts to UTF-16. Invalid UTF-8 becomes U+FFFD.
    pub fn decrypt_string16(
        &self,
        ciphertext: &[u8],
        plaintext: &mut Vec<u16>,
        flags: Option<&mut DecryptFlags>,
    ) -> bool {
        let mut utf8 = Vec::new();
        if !self.decrypt_string(ciphertext, &mut utf8, flags) {
            return false;
        }
        *plaintext = String::from_utf8_lossy(&utf8).encode_utf16().collect();
        true
    }

    /// True if some key can encrypt new data.
    pub fn is_encryption_available(&self) -> bool {
        self.default_encryption_provider_available()
    }

    /// True if some key might decrypt data. The right key may still be missing.
    pub fn is_decryption_available(&self) -> bool {
        !self.keys.is_empty()
    }

    /// `DefaultEncryptionProviderAvailable`: true if a provider is used for
    /// encryption.
    pub fn default_encryption_provider_available(&self) -> bool {
        if self.provider_for_encryption.is_empty() {
            return false;
        }
        self.keys
            .get(&self.provider_for_encryption)
            .is_some_and(Option::is_some)
    }

    /// The provider that encrypts new data, or `None` if encryption is not
    /// available.
    pub fn provider_for_encryption(&self) -> Option<&str> {
        if self.is_encryption_available() {
            Some(self.provider_for_encryption.as_str())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os_crypt_async::common::test_support::{derive_aes256_key, test_cipher};

    /// The keyring shapes that the parameterized C++ tests run with.
    #[derive(Clone, Copy, Debug)]
    enum TestType {
        /// One key, which is the encryption provider.
        SingleKey,
        /// Two keys, with the first one the encryption provider.
        MultipleKeys,
        /// Two keys, with the second one the encryption provider.
        MultipleKeysBackwards,
    }

    const ALL_TEST_TYPES: [TestType; 3] = [
        TestType::SingleKey,
        TestType::MultipleKeys,
        TestType::MultipleKeysBackwards,
    ];

    fn random_aes256_key(cipher: &dyn Cipher) -> Key {
        let mut bytes = [0u8; Key::AES256_GCM_KEY_SIZE];
        cipher.random_bytes(&mut bytes);
        Key::new(&bytes, Algorithm::kAES256GCM)
    }

    fn derived_aes256_key(seed: &str) -> Key {
        Key::new(&derive_aes256_key(seed.as_bytes()), Algorithm::kAES256GCM)
    }

    fn encryptor_for(keys: KeyRing, provider: &str) -> Encryptor {
        Encryptor::new(keys, provider, test_cipher())
    }

    fn test_encryptor(test_type: TestType) -> Encryptor {
        let cipher = test_cipher();
        let mut keys = KeyRing::new();
        match test_type {
            TestType::SingleKey => {
                keys.insert("TEST".to_owned(), Some(random_aes256_key(cipher.as_ref())));
                Encryptor::new(keys, "TEST", cipher)
            }
            TestType::MultipleKeys => {
                keys.insert("BLAH".to_owned(), Some(random_aes256_key(cipher.as_ref())));
                keys.insert("TEST".to_owned(), Some(random_aes256_key(cipher.as_ref())));
                Encryptor::new(keys, "BLAH", cipher)
            }
            TestType::MultipleKeysBackwards => {
                keys.insert("TEST".to_owned(), Some(random_aes256_key(cipher.as_ref())));
                keys.insert("BLAH".to_owned(), Some(random_aes256_key(cipher.as_ref())));
                Encryptor::new(keys, "BLAH", cipher)
            }
        }
    }

    #[test]
    fn string_interface() {
        for test_type in ALL_TEST_TYPES {
            let encryptor = test_encryptor(test_type);
            let plaintext = b"secrets";
            let mut ciphertext = Vec::new();
            assert!(encryptor.encrypt_string_to(plaintext, &mut ciphertext));
            let mut decrypted = Vec::new();
            assert!(encryptor.decrypt_string(&ciphertext, &mut decrypted, None));
            assert_eq!(plaintext.as_slice(), decrypted.as_slice());
        }
    }

    #[test]
    fn span_interface() {
        for test_type in ALL_TEST_TYPES {
            let encryptor = test_encryptor(test_type);
            let plaintext = b"secrets";
            let ciphertext = encryptor.encrypt_string(plaintext);
            let ciphertext = ciphertext.as_deref().expect("encrypts");
            let decrypted = encryptor.decrypt_data(ciphertext, None);
            assert_eq!(Some(plaintext.to_vec()), decrypted);
        }
    }

    #[test]
    fn encrypt_string_decrypt_span() {
        for test_type in ALL_TEST_TYPES {
            let encryptor = test_encryptor(test_type);
            let plaintext = b"secrets";
            let mut ciphertext = Vec::new();
            assert!(encryptor.encrypt_string_to(plaintext, &mut ciphertext));
            let decrypted = encryptor.decrypt_data(&ciphertext, None);
            assert_eq!(Some(plaintext.to_vec()), decrypted);
        }
    }

    #[test]
    fn encrypt_span_decrypt_string() {
        for test_type in ALL_TEST_TYPES {
            let encryptor = test_encryptor(test_type);
            let plaintext = b"secrets";
            let ciphertext = encryptor.encrypt_string(plaintext).expect("encrypts");
            let mut decrypted = Vec::new();
            assert!(encryptor.decrypt_string(&ciphertext, &mut decrypted, None));
            assert_eq!(plaintext.len(), decrypted.len());
            assert_eq!(plaintext.as_slice(), decrypted.as_slice());
        }
    }

    #[test]
    fn encrypt_decrypt_string16() {
        for test_type in ALL_TEST_TYPES {
            let encryptor = test_encryptor(test_type);
            let plaintext: Vec<u16> = "secrets".encode_utf16().collect();
            let mut ciphertext = Vec::new();
            assert!(encryptor.encrypt_string16(&plaintext, &mut ciphertext));
            let mut decrypted = Vec::new();
            assert!(encryptor.decrypt_string16(&ciphertext, &mut decrypted, None));
            assert_eq!(plaintext, decrypted);
        }
    }

    #[test]
    fn encrypt_empty() {
        for test_type in ALL_TEST_TYPES {
            let encryptor = test_encryptor(test_type);
            let ciphertext = encryptor.encrypt_string(b"").expect("encrypts");
            let mut flags = DecryptFlags::default();
            let decrypted = encryptor.decrypt_data(&ciphertext, Some(&mut flags));
            assert!(!flags.should_reencrypt);
            assert_eq!(Some(Vec::new()), decrypted);
        }
    }

    // In C++ this is a Windows-only test: Linux decrypts random data without
    // failing in a special way, so the Windows check is not repeated here.
    #[test]
    fn decrypt_empty() {
        for test_type in ALL_TEST_TYPES {
            let encryptor = test_encryptor(test_type);
            let mut flags = DecryptFlags::default();
            let plaintext = encryptor.decrypt_data(&[], Some(&mut flags));
            assert!(!flags.should_reencrypt);
            assert_eq!(Some(Vec::new()), plaintext);
        }
    }

    #[test]
    fn multiple_keys() {
        let cipher = test_cipher();
        let foo_key = random_aes256_key(cipher.as_ref());
        let bar_key = random_aes256_key(cipher.as_ref());

        let mut key_ring_both = KeyRing::new();
        key_ring_both.insert("FOO".to_owned(), Some(foo_key.clone_key()));
        key_ring_both.insert("BAR".to_owned(), Some(bar_key.clone_key()));
        let foo_encryptor = encryptor_for(key_ring_both, "FOO");

        // Encrypts with the FOO key.
        let ciphertext = foo_encryptor.encrypt_string(b"secret").expect("encrypts");
        // The data starts with the FOO header.
        assert!(ciphertext.starts_with(b"FOO"));

        // Decrypting with just the FOO key succeeds.
        {
            let mut key_ring = KeyRing::new();
            key_ring.insert("FOO".to_owned(), Some(foo_key.clone_key()));
            let encryptor = encryptor_for(key_ring, "FOO");
            assert_eq!(
                Some(b"secret".to_vec()),
                encryptor.decrypt_data(&ciphertext, None)
            );
        }

        // Decrypting with just the BAR key fails.
        {
            let mut key_ring = KeyRing::new();
            key_ring.insert("BAR".to_owned(), Some(bar_key.clone_key()));
            let encryptor = encryptor_for(key_ring, "BAR");
            assert_eq!(None, encryptor.decrypt_data(&ciphertext, None));
        }

        // The order of keys in the keyring does not matter.
        {
            let mut key_ring = KeyRing::new();
            key_ring.insert("BAR".to_owned(), Some(bar_key.clone_key()));
            key_ring.insert("FOO".to_owned(), Some(foo_key.clone_key()));
            let encryptor = encryptor_for(key_ring, "FOO");
            assert_eq!(
                Some(b"secret".to_vec()),
                encryptor.decrypt_data(&ciphertext, None)
            );

            // FOO is always picked for encryption.
            let ciphertext2 = encryptor.encrypt_string(b"secret").expect("encrypts");
            assert!(ciphertext2.starts_with(b"FOO"));
        }

        // The encryption provider does not matter for decryption: only the key does.
        {
            let mut key_ring = KeyRing::new();
            key_ring.insert("BAR".to_owned(), Some(bar_key.clone_key()));
            key_ring.insert("FOO".to_owned(), Some(foo_key.clone_key()));
            let encryptor = encryptor_for(key_ring, "BAR");
            assert_eq!(
                Some(b"secret".to_vec()),
                encryptor.decrypt_data(&ciphertext, None)
            );
        }

        // An empty encryptor cannot decrypt FOO.
        {
            let encryptor = Encryptor::empty(test_cipher());
            assert_eq!(None, encryptor.decrypt_data(&ciphertext, None));
        }
    }

    #[test]
    fn short_ciphertext() {
        let cipher = test_cipher();
        let mut key_ring = KeyRing::new();
        key_ring.insert("TEST".to_owned(), Some(random_aes256_key(cipher.as_ref())));
        let encryptor = Encryptor::new(key_ring, "TEST", cipher);
        // Use the TEST prefix so that the data reaches the AES-256 decryptor.
        let mut bad_data = b"TEST".to_vec();
        // 12 is the nonce length for this algorithm.
        for _ in 0..12 * 2 {
            bad_data.push(b'a');
            assert_eq!(None, encryptor.decrypt_data(&bad_data, None));
        }
    }

    #[test]
    fn is_encryption_available() {
        {
            let cipher = test_cipher();
            let mut key_ring = KeyRing::new();
            key_ring.insert("TEST".to_owned(), Some(random_aes256_key(cipher.as_ref())));
            let encryptor = Encryptor::new(key_ring, "TEST", cipher);
            assert!(encryptor.is_encryption_available());
            assert!(encryptor.is_decryption_available());
        }
        {
            let cipher = test_cipher();
            let mut key_ring = KeyRing::new();
            key_ring.insert("TEST".to_owned(), Some(random_aes256_key(cipher.as_ref())));
            let encryptor = Encryptor::new(key_ring, "BLAH", cipher);
            assert!(!encryptor.is_encryption_available());
            // Decryption is available for data encrypted with the TEST key, but
            // encryption is not, since there is no BLAH key.
            assert!(encryptor.is_decryption_available());
        }
    }

    #[test]
    fn decrypt_flags() {
        let mut ciphertext = Vec::new();
        {
            let mut key_ring = KeyRing::new();
            key_ring.insert("TEST".to_owned(), Some(derived_aes256_key("TEST")));
            let encryptor = encryptor_for(key_ring, "TEST");
            assert!(encryptor.encrypt_string_to(b"secrets", &mut ciphertext));
            let mut flags = DecryptFlags::default();
            let mut plaintext = Vec::new();
            assert!(encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
            assert!(!flags.should_reencrypt);
        }
        {
            let mut key_ring = KeyRing::new();
            key_ring.insert("BLAH".to_owned(), Some(derived_aes256_key("BLAH")));
            key_ring.insert("TEST".to_owned(), Some(derived_aes256_key("TEST")));
            let encryptor = encryptor_for(key_ring, "BLAH");
            let mut flags = DecryptFlags::default();
            let mut plaintext = Vec::new();
            assert!(encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
            assert!(flags.should_reencrypt);
        }
    }

    #[test]
    fn key_availability() {
        // Encrypt some data using the TEST key.
        let mut ciphertext = Vec::new();
        {
            let mut key_ring = KeyRing::new();
            key_ring.insert("TEST".to_owned(), Some(derived_aes256_key("TEST")));
            let encryptor = encryptor_for(key_ring, "TEST");
            assert!(encryptor.encrypt_string_to(b"secrets", &mut ciphertext));
        }
        {
            // A key named TEST that is not the same key: a permanent failure, since
            // a provider that cannot recover a key makes a new one.
            let mut key_ring = KeyRing::new();
            key_ring.insert("TEST".to_owned(), Some(derived_aes256_key("NOTTEST")));
            let encryptor = encryptor_for(key_ring, "TEST");
            let mut flags = DecryptFlags::default();
            let mut plaintext = Vec::new();
            assert!(!encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
            assert!(!flags.temporarily_unavailable);
        }
        {
            // No TEST key at all is also a permanent failure. Providers signal a
            // temporary failure with the proper API.
            let mut key_ring = KeyRing::new();
            key_ring.insert("BLAH".to_owned(), Some(derived_aes256_key("BLAH")));
            let encryptor = encryptor_for(key_ring, "BLAH");
            let mut flags = DecryptFlags::default();
            let mut plaintext = Vec::new();
            assert!(!encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
            assert!(!flags.temporarily_unavailable);
        }
    }

    #[test]
    fn provider_for_encryption() {
        {
            let empty = Encryptor::empty(test_cipher());
            assert!(!empty.is_encryption_available());
            assert_eq!(empty.provider_for_encryption(), None);
        }
        {
            let mut key_ring = KeyRing::new();
            key_ring.insert("v20".to_owned(), None);
            let unavailable = encryptor_for(key_ring, "v20");
            assert!(!unavailable.is_encryption_available());
            assert_eq!(unavailable.provider_for_encryption(), None);
        }
        {
            let mut key_ring = KeyRing::new();
            key_ring.insert("v20".to_owned(), Some(derived_aes256_key("v20")));
            let encryptor = encryptor_for(key_ring, "v20");
            assert!(encryptor.is_encryption_available());
            assert_eq!(encryptor.provider_for_encryption(), Some("v20"));
        }
    }

    #[test]
    fn key_round_trip_keeps_key_bytes() {
        // In place of the Mojo round trip: a clone has the same algorithm and bytes.
        let cipher = test_cipher();
        let key = random_aes256_key(cipher.as_ref());
        assert!(key.clone_key() == key);
        assert!(Key::default_construct() != key);
    }
}
