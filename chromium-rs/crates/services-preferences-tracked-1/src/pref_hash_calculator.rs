// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/pref_hash_calculator.h` and `.cc`.
//!
//! The HMAC and the SHA-256 come from `crypto_s1::primitives::Primitives`,
//! which the caller supplies. The Windows-only checks (`IS_WIN` in C++) are
//! not ported.

use chromium_base::strings::{base64_decode, base64_encode, hex_decode, hex_encode};
use chromium_base::value::{Dict, Value};
use components_services_s1::os_crypt_async::common::encryptor::{DecryptFlags, Encryptor};
use crypto_s1::hash::{HashKind, Hasher, SHA256_SIZE};
use crypto_s1::hmac::{HmacSigner, HmacVerifier};
use crypto_s1::primitives::Primitives;
use crypto_s1::secure_util::secure_mem_equal;
use std::rc::Rc;

/// Removes the empty lists and dictionaries from `dict`, recursively. An
/// entry that becomes empty after its own entries are removed is removed too.
fn remove_empty_value_dict_entries(dict: &mut Dict) {
    let keys: Vec<String> = dict.keys().cloned().collect();
    for key in keys {
        let remove = match dict.get_mut(&key) {
            Some(Value::List(list)) => {
                remove_empty_value_list_entries(list);
                list.is_empty()
            }
            Some(Value::Dict(sub_dict)) => {
                remove_empty_value_dict_entries(sub_dict);
                sub_dict.is_empty()
            }
            _ => false,
        };
        if remove {
            dict.remove(&key);
        }
    }
}

/// Removes the empty lists and dictionaries from `list`, recursively.
fn remove_empty_value_list_entries(list: &mut Vec<Value>) {
    list.retain_mut(|item| match item {
        Value::List(sub_list) => {
            remove_empty_value_list_entries(sub_list);
            !sub_list.is_empty()
        }
        Value::Dict(sub_dict) => {
            remove_empty_value_dict_entries(sub_dict);
            !sub_dict.is_empty()
        }
        _ => true,
    });
}

/// `ValueAsString(const DictValue*)`: the JSON of `dict` without its empty
/// entries. An absent dictionary gives an empty string.
fn value_as_string_dict(dict: Option<&Dict>) -> String {
    let Some(dict) = dict else {
        return String::new();
    };
    let mut dict = dict.clone();
    remove_empty_value_dict_entries(&mut dict);
    Value::Dict(dict).to_json()
}

/// `ValueAsString(const Value*)`. An absent value gives an empty string.
fn value_as_string(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    match value {
        Value::Dict(dict) => value_as_string_dict(Some(dict)),
        other => other.to_json(),
    }
}

/// `PrefHashCalculator`.
pub struct PrefHashCalculator {
    seed: String,
    device_id: String,
    primitives: Rc<dyn Primitives>,
}

/// The result of validating a stored hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationResult {
    InvalidHmac,
    ValidHmac,
    ValidEncrypted,
    /// The encrypted hash was decrypted but does not match the value, or it is
    /// malformed. This is treated as tampering.
    InvalidEncrypted,
    /// Only returned on Windows, which is not ported.
    WeakHashEncrypted,
    /// The encrypted hash could not be decrypted with the current key, e.g.
    /// because the OS key was rotated or recreated. This indicates key loss
    /// rather than tampering of the value.
    UndecryptableEncrypted,
    /// The key that the encrypted hash was encrypted with is unavailable, as
    /// reported by os_crypt. This indicates key loss rather than tampering.
    UnavailableEncrypted,
}

impl PrefHashCalculator {
    /// `IsKeyLoss`: true if `result` means the encrypted hash could not be
    /// decrypted because its key is unavailable or has changed.
    pub fn is_key_loss(result: ValidationResult) -> bool {
        matches!(
            result,
            ValidationResult::UndecryptableEncrypted | ValidationResult::UnavailableEncrypted
        )
    }

    /// Constructs a calculator with `seed` and `device_id`. The same values
    /// must be used to validate hashes that were generated. `device_id` may be
    /// empty.
    pub fn new(seed: &str, device_id: &str, primitives: Rc<dyn Primitives>) -> Self {
        Self {
            seed: seed.to_owned(),
            device_id: device_id.to_owned(),
            primitives,
        }
    }

    /// Calculates an HMAC for the preference `path` and `value`. `value` may be
    /// `None` if the preference has no value.
    pub fn calculate_hmac(&self, path: &str, value: Option<&Value>) -> String {
        self.hmac_sign(path, &value_as_string(value))
    }

    /// Calculates an HMAC for the preference `path` and the dictionary `dict`.
    pub fn calculate_hmac_dict(&self, path: &str, dict: Option<&Dict>) -> String {
        self.hmac_sign(path, &value_as_string_dict(dict))
    }

    /// Validates the HMAC `digest_string` of the preference `path` and `value`.
    pub fn validate_hmac(
        &self,
        path: &str,
        value: Option<&Value>,
        digest_string: &str,
    ) -> ValidationResult {
        self.validate_hmac_str(path, &value_as_string(value), digest_string)
    }

    /// Validates the HMAC `digest_string` of the preference `path` and the
    /// dictionary `dict`.
    pub fn validate_hmac_dict(
        &self,
        path: &str,
        dict: Option<&Dict>,
        digest_string: &str,
    ) -> ValidationResult {
        self.validate_hmac_str(path, &value_as_string_dict(dict), digest_string)
    }

    /// `ValidateHmac(path, value_as_string, digest_string)`.
    fn validate_hmac_str(
        &self,
        path: &str,
        value_as_string: &str,
        digest_string: &str,
    ) -> ValidationResult {
        if self.hmac_verify(path, value_as_string, digest_string) {
            return ValidationResult::ValidHmac;
        }
        // The enterprise check that accepts any HMAC is Windows only.
        ValidationResult::InvalidHmac
    }

    /// Calculates the OS-encrypted SHA-256 hash of `path` and `value`, in
    /// Base64. Returns `None` if encryption fails.
    pub fn calculate_encrypted_hash(
        &self,
        path: &str,
        value: Option<&Value>,
        encryptor: &Encryptor,
    ) -> Option<String> {
        let hash = self.hash(path, &value_as_string(value));
        encryptor
            .encrypt_string(&hash)
            .map(|encrypted| base64_encode(&encrypted))
    }

    /// Calculates the OS-encrypted SHA-256 hash of `path` and the dictionary
    /// `dict`, in Base64. Returns `None` if encryption fails.
    pub fn calculate_encrypted_hash_dict(
        &self,
        path: &str,
        dict: Option<&Dict>,
        encryptor: &Encryptor,
    ) -> Option<String> {
        let hash = self.hash(path, &value_as_string_dict(dict));
        encryptor
            .encrypt_string(&hash)
            .map(|encrypted| base64_encode(&encrypted))
    }

    /// Validates the Base64 OS-encrypted SHA-256 `stored_encrypted_hash_base64`
    /// of `path` and `value`.
    pub fn validate_encrypted_hash(
        &self,
        path: &str,
        value: Option<&Value>,
        stored_encrypted_hash_base64: &str,
        encryptor: &Encryptor,
    ) -> ValidationResult {
        let encrypted_hash = match base64_decode(stored_encrypted_hash_base64) {
            Some(bytes) if !bytes.is_empty() => bytes,
            // Malformed authenticators are never produced by Chrome and are
            // treated as tampering.
            _ => return ValidationResult::InvalidEncrypted,
        };
        let mut flags = DecryptFlags::default();
        let Some(decrypted_hash) = encryptor.decrypt_data(&encrypted_hash, Some(&mut flags)) else {
            // The key is not available, or it is not the current key. Without
            // the key the stored hash can not be compared to the value.
            return if flags.temporarily_unavailable {
                ValidationResult::UnavailableEncrypted
            } else {
                ValidationResult::UndecryptableEncrypted
            };
        };
        // Encrypted hashes always wrap a raw SHA-256 digest. Decrypting with the
        // wrong key using a cipher without authentication can occasionally pass
        // the padding check and yield garbage, which will almost never be exactly
        // the size of a digest. Treat that as a decryption failure.
        if decrypted_hash.len() != SHA256_SIZE {
            return ValidationResult::UndecryptableEncrypted;
        }
        // The weak ciphertext check (kRejectWeakCiphertext) is Windows only.
        let expected_hash = self.hash(path, &value_as_string(value));
        if secure_mem_equal(&decrypted_hash, &expected_hash) {
            ValidationResult::ValidEncrypted
        } else {
            ValidationResult::InvalidEncrypted
        }
    }

    /// HMAC of `device_id`, `path` and `value` with the key `seed`, as
    /// uppercase hex.
    fn hmac_sign(&self, path: &str, value: &str) -> String {
        let mut signer = HmacSigner::new(
            self.primitives.as_ref(),
            HashKind::Sha256,
            self.seed.as_bytes(),
        );
        signer.update(self.device_id.as_bytes());
        signer.update(path.as_bytes());
        signer.update(value.as_bytes());
        hex_encode(&signer.finish())
    }

    /// Checks `sig_hex` against the HMAC of `path` and `value`. The signature
    /// must be exactly one SHA-256 digest in hex, in either case.
    #[must_use]
    fn hmac_verify(&self, path: &str, value: &str, sig_hex: &str) -> bool {
        let Some(sig) = hex_decode(sig_hex) else {
            return false;
        };
        if sig.len() != SHA256_SIZE {
            return false;
        }
        let mut verifier = HmacVerifier::new(
            self.primitives.as_ref(),
            HashKind::Sha256,
            self.seed.as_bytes(),
        );
        verifier.update(self.device_id.as_bytes());
        verifier.update(path.as_bytes());
        verifier.update(value.as_bytes());
        verifier.finish(&sig)
    }

    /// SHA-256 of `seed`, `path` and `value`, as the raw digest bytes.
    fn hash(&self, path: &str, value: &str) -> Vec<u8> {
        let mut hasher = Hasher::new(self.primitives.as_ref(), HashKind::Sha256);
        hasher.update(self.seed.as_bytes());
        hasher.update(path.as_bytes());
        hasher.update(value.as_bytes());
        let mut digest = [0u8; SHA256_SIZE];
        hasher.finish(&mut digest);
        digest.to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::metrics::Histograms;
    use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
    use components_services_s1::os_crypt_async::browser::key_provider::{
        KeyCallback, KeyError, KeyProvider,
    };
    use components_services_s1::os_crypt_async::browser::os_crypt_async::{
        OSCryptAsync, Precedence,
    };
    use components_services_s1::os_crypt_async::common::encryptor::{Cipher, Key, KeyRing};
    use crypto_s1::reference::{digest, hmac, Alg, ReferencePrimitives};
    use crypto_s1::secure_util::secure_mem_equal;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    const SEED: &str = "test_seed_for_calculator";
    const DEVICE_ID: &str = "test_device_id_calc";
    const TAG_LEN: usize = 16;
    const BLOCK_LEN: usize = 32;

    /// A stand-in for AES-256-GCM, for the tests only. It is NOT cryptography:
    /// a keystream from SHA-256 and a truncated HMAC-SHA-256 tag. It has the
    /// properties that the encryptor relies on: a wrong key, nonce or tag fails
    /// to open, and random bytes differ between calls.
    struct FakeCipher;

    static RANDOM_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn xor_keystream(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        for (index, chunk) in data.chunks(BLOCK_LEN).enumerate() {
            let mut input = Vec::new();
            input.extend_from_slice(key);
            input.extend_from_slice(nonce);
            input.extend_from_slice(&(index as u64).to_le_bytes());
            let stream = digest(Alg::Sha256, &input);
            out.extend(chunk.iter().zip(stream.iter()).map(|(a, b)| a ^ b));
        }
        out
    }

    fn fake_tag(key: &[u8], nonce: &[u8], body: &[u8]) -> Vec<u8> {
        let mut input = Vec::new();
        input.extend_from_slice(nonce);
        input.extend_from_slice(body);
        hmac(Alg::Sha256, key, &input)[..TAG_LEN].to_vec()
    }

    impl Cipher for FakeCipher {
        fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
            let mut out = xor_keystream(key, nonce, plaintext);
            let tag = fake_tag(key, nonce, &out);
            out.extend_from_slice(&tag);
            out
        }

        fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
            let split = ciphertext.len().checked_sub(TAG_LEN)?;
            let (body, tag) = ciphertext.split_at(split);
            if !secure_mem_equal(tag, &fake_tag(key, nonce, body)) {
                return None;
            }
            Some(xor_keystream(key, nonce, body))
        }

        fn aes_128_cbc_encrypt(&self, _key: &[u8], _iv: &[u8], _plaintext: &[u8]) -> Vec<u8> {
            Vec::new()
        }

        fn aes_128_cbc_decrypt(
            &self,
            _key: &[u8],
            _iv: &[u8],
            _ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            None
        }

        fn random_bytes(&self, out: &mut [u8]) {
            for chunk in out.chunks_mut(BLOCK_LEN) {
                let n = RANDOM_COUNTER.fetch_add(1, Ordering::Relaxed);
                let block = digest(Alg::Sha256, &n.to_le_bytes());
                chunk.copy_from_slice(&block[..chunk.len()]);
            }
        }
    }

    fn random_key(cipher: &FakeCipher) -> Key {
        let mut bytes = vec![0u8; Key::AES256_GCM_KEY_SIZE];
        cipher.random_bytes(&mut bytes);
        Key::new(&bytes, Algorithm::kAES256GCM)
    }

    /// `GetTestEncryptorForTesting`: two random keys. The first one is used for
    /// encryption, under the prefix "k1".
    fn test_encryptor() -> Arc<Encryptor> {
        let cipher = FakeCipher;
        let mut keys: KeyRing = KeyRing::new();
        keys.insert("k1".to_owned(), Some(random_key(&cipher)));
        keys.insert("k2".to_owned(), Some(random_key(&cipher)));
        Arc::new(Encryptor::new(keys, "k1", Arc::new(FakeCipher)))
    }

    /// `GetTestEncryptorWithoutKeysForTesting`.
    fn test_encryptor_without_keys() -> Arc<Encryptor> {
        Arc::new(Encryptor::empty(Arc::new(FakeCipher)))
    }

    fn calculator() -> PrefHashCalculator {
        PrefHashCalculator::new(SEED, DEVICE_ID, Rc::new(ReferencePrimitives))
    }

    fn calc_with(seed: &str, device_id: &str) -> PrefHashCalculator {
        PrefHashCalculator::new(seed, device_id, Rc::new(ReferencePrimitives))
    }

    fn dict_of(pairs: Vec<(&str, Value)>) -> Dict {
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }

    /// `TestKeyProvider`: a key derived from its tag, which is returned with
    /// the tag. The key is not random, which is enough for these tests.
    struct TestKeyProvider {
        tag: String,
        use_for_encryption: bool,
    }

    impl KeyProvider for TestKeyProvider {
        fn get_key(&self, callback: KeyCallback) {
            let bytes = digest(Alg::Sha256, self.tag.as_bytes());
            callback(
                self.tag.clone(),
                Ok(Key::new(&bytes, Algorithm::kAES256GCM)),
            );
        }

        fn use_for_encryption(&self) -> bool {
            self.use_for_encryption
        }
    }

    /// A key provider whose key is temporarily unavailable.
    struct UnavailableKeyProvider {
        tag: String,
    }

    impl KeyProvider for UnavailableKeyProvider {
        fn get_key(&self, callback: KeyCallback) {
            callback(self.tag.clone(), Err(KeyError::TemporarilyUnavailable));
        }

        fn use_for_encryption(&self) -> bool {
            false
        }
    }

    fn get_encryptor(providers: Vec<(Precedence, Box<dyn KeyProvider>)>) -> Arc<Encryptor> {
        let os_crypt = OSCryptAsync::new(providers, Arc::new(FakeCipher), Histograms::default());
        let slot: Rc<RefCell<Option<Arc<Encryptor>>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        os_crypt.get_instance(Box::new(move |encryptor| {
            *sink.borrow_mut() = Some(encryptor);
        }));
        let encryptor = slot.borrow_mut().take();
        encryptor.expect("get_instance must answer")
    }

    #[test]
    fn test_current_algorithm() {
        let string_value_1 = Value::String("string value 1".to_owned());
        let string_value_2 = Value::String("string value 2".to_owned());
        let dictionary_value_1 = Value::Dict(dict_of(vec![
            ("int value", Value::Int(1)),
            ("nested empty map", Value::Dict(Dict::new())),
        ]));
        let dictionary_value_1_equivalent =
            Value::Dict(dict_of(vec![("int value", Value::Int(1))]));
        let dictionary_value_2 = Value::Dict(dict_of(vec![("int value", Value::Int(2))]));

        let calc1 = calc_with("seed1", "deviceid");
        let calc1_dup = calc_with("seed1", "deviceid");
        let calc2 = calc_with("seed2", "deviceid");
        let calc3 = calc_with("seed1", "deviceid2");

        // Two calculators with same seed produce same HMAC.
        assert_eq!(
            calc1.calculate_hmac("pref_path", Some(&string_value_1)),
            calc1_dup.calculate_hmac("pref_path", Some(&string_value_1))
        );
        assert_eq!(
            calc1_dup.validate_hmac(
                "pref_path",
                Some(&string_value_1),
                &calc1.calculate_hmac("pref_path", Some(&string_value_1))
            ),
            ValidationResult::ValidHmac
        );

        // Different seeds, different HMACs.
        assert_ne!(
            calc1.calculate_hmac("pref_path", Some(&string_value_1)),
            calc2.calculate_hmac("pref_path", Some(&string_value_1))
        );
        assert_eq!(
            calc2.validate_hmac(
                "pref_path",
                Some(&string_value_1),
                &calc1.calculate_hmac("pref_path", Some(&string_value_1))
            ),
            ValidationResult::InvalidHmac
        );

        // Different device IDs, different HMACs.
        assert_ne!(
            calc1.calculate_hmac("pref_path", Some(&string_value_1)),
            calc3.calculate_hmac("pref_path", Some(&string_value_1))
        );

        // Different values, different HMACs.
        assert_ne!(
            calc1.calculate_hmac("pref_path", Some(&string_value_1)),
            calc1.calculate_hmac("pref_path", Some(&string_value_2))
        );

        // Different paths, different HMACs.
        assert_ne!(
            calc1.calculate_hmac("pref_path", Some(&string_value_1)),
            calc1.calculate_hmac("pref_path_2", Some(&string_value_1))
        );

        // Works for dictionaries.
        assert_eq!(
            calc1.calculate_hmac("pref_path", Some(&dictionary_value_1)),
            calc1.calculate_hmac("pref_path", Some(&dictionary_value_1))
        );
        assert_ne!(
            calc1.calculate_hmac("pref_path", Some(&dictionary_value_1)),
            calc1.calculate_hmac("pref_path", Some(&dictionary_value_2))
        );

        // Empty dictionary children are pruned.
        assert_eq!(
            calc1.calculate_hmac("pref_path", Some(&dictionary_value_1)),
            calc1.calculate_hmac("pref_path", Some(&dictionary_value_1_equivalent))
        );

        // NULL value is supported.
        assert!(!calc1.calculate_hmac("pref_path", None).is_empty());
    }

    #[test]
    fn catch_hash_changes() {
        const SEED_FIXED: &str = "0123456789ABCDEF0123456789ABCDEF";
        const DEVICE_FIXED: &str = "test_device_id1";
        let calc = || calc_with(SEED_FIXED, DEVICE_FIXED);

        let null_value = Value::Null;
        let bool_value = Value::Bool(false);
        let int_value = Value::Int(1234567890);
        let double_value = Value::Double(123.0987654321);
        let string_value = Value::String("testing with special chars:\n<>{}:^^@#$\\/".to_owned());

        // For legacy reasons, pruning of empty lists and dictionaries, and of
        // nested empty ones, is part of the HMAC algorithm.
        let nested_empty_dict = dict_of(vec![
            ("a", Value::Dict(Dict::new())),
            ("b", Value::List(Vec::new())),
        ]);
        let nested_empty_list = vec![
            Value::Dict(Dict::new()),
            Value::List(Vec::new()),
            Value::Dict(nested_empty_dict.clone()),
        ];
        let dict_value = Value::Dict(dict_of(vec![
            ("a", Value::String("foo".to_owned())),
            ("d", Value::List(Vec::new())),
            ("b", Value::Dict(Dict::new())),
            ("c", Value::String("baz".to_owned())),
            ("e", Value::Dict(nested_empty_dict)),
            ("f", Value::List(nested_empty_list)),
        ]));
        let list_value = Value::List(vec![Value::Bool(true), Value::Int(100), Value::Double(1.0)]);

        // Every value type independently.
        assert_eq!(
            calc().validate_hmac(
                "pref.path",
                Some(&null_value),
                "82A9F3BBC7F9FF84C76B033C854E79EEB162783FA7B3E99FF9372FA8E12C44F7"
            ),
            ValidationResult::ValidHmac
        );
        assert_eq!(
            calc().validate_hmac(
                "pref.path",
                Some(&bool_value),
                "A520D8F43EA307B0063736DC9358C330539D0A29417580514C8B9862632C4CCC"
            ),
            ValidationResult::ValidHmac
        );
        assert_eq!(
            calc().validate_hmac(
                "pref.path",
                Some(&int_value),
                "8D60DA1F10BF5AA29819D2D66D7CCEF9AABC5DA93C11A0D2BD21078D63D83682"
            ),
            ValidationResult::ValidHmac
        );
        assert_eq!(
            calc().validate_hmac(
                "pref.path",
                Some(&double_value),
                "C9D94772516125BEEDAE68C109D44BC529E719EE020614E894CC7FB4098C545D"
            ),
            ValidationResult::ValidHmac
        );
        assert_eq!(
            calc().validate_hmac(
                "pref.path",
                Some(&string_value),
                "05ACCBD3B05C45C36CD06190F63EC577112311929D8380E26E5F13182EB68318"
            ),
            ValidationResult::ValidHmac
        );
        assert_eq!(
            calc().validate_hmac(
                "pref.path",
                Some(&dict_value),
                "7A84DCC710D796C771F789A4DA82C952095AA956B6F1667EE42D0A19ECAA3C4A"
            ),
            ValidationResult::ValidHmac
        );
        assert_eq!(
            calc().validate_hmac(
                "pref.path",
                Some(&list_value),
                "8D5A25972DF5AE20D041C780E7CA54E40F614AD53513A0724EE8D62D4F992740"
            ),
            ValidationResult::ValidHmac
        );

        // Every value type together in one dictionary.
        let everything = Value::Dict(dict_of(vec![
            ("null", null_value),
            ("bool", bool_value),
            ("int", int_value),
            ("double", double_value),
            ("string", string_value),
            ("list", list_value),
            ("dict", dict_value),
        ]));
        assert_eq!(
            calc().validate_hmac(
                "pref.path",
                Some(&everything),
                "B97D09BE7005693574DCBDD03D8D9E44FB51F4008B73FB56A49A9FA671A1999B"
            ),
            ValidationResult::ValidHmac
        );
    }

    #[test]
    fn calculate_encrypted_hash() {
        let encryptor = test_encryptor();
        let calc = calculator();
        let value_int = Value::Int(987);
        let value_str = Value::String("encrypt me".to_owned());
        let value_dict = Value::Dict(dict_of(vec![("key", Value::String("value".to_owned()))]));

        let hash1 = calc.calculate_encrypted_hash("p.int", Some(&value_int), &encryptor);
        let hash2 = calc.calculate_encrypted_hash("p.str", Some(&value_str), &encryptor);
        let hash1_again = calc.calculate_encrypted_hash("p.int", Some(&value_int), &encryptor);
        let hash_dict = calc.calculate_encrypted_hash("p.dict", Some(&value_dict), &encryptor);
        let hash_dict_ptr = calc.calculate_encrypted_hash_dict(
            "p.dict",
            match &value_dict {
                Value::Dict(dict) => Some(dict),
                _ => None,
            },
            &encryptor,
        );
        let hash_null = calc.calculate_encrypted_hash("p.null", None, &encryptor);

        let (
            Some(hash1),
            Some(hash2),
            Some(hash1_again),
            Some(hash_dict),
            Some(hash_dict_ptr),
            Some(hash_null),
        ) = (
            hash1,
            hash2,
            hash1_again,
            hash_dict,
            hash_dict_ptr,
            hash_null,
        )
        else {
            panic!("every hash must be made");
        };
        assert!(!hash1.is_empty());
        assert!(base64_decode(&hash1).is_some());
        assert!(!hash2.is_empty());
        assert!(!hash_dict.is_empty());
        assert!(!hash_null.is_empty());

        // Different inputs produce different encrypted hashes.
        assert_ne!(hash1, hash2);
        assert_ne!(hash1, hash1_again);
        assert_ne!(hash_dict, hash_dict_ptr);
    }

    #[test]
    fn validate_encrypted_hash() {
        let encryptor = test_encryptor();
        let calc = calculator();
        let value_int = Value::Int(555);
        let value_other_int = Value::Int(999);
        let path = "p.validate";

        let Some(valid_hash) = calc.calculate_encrypted_hash(path, Some(&value_int), &encryptor)
        else {
            panic!("hash must be made");
        };
        let Some(null_hash) = calc.calculate_encrypted_hash("p.null", None, &encryptor) else {
            panic!("hash must be made");
        };

        // Correct value, path and hash.
        assert_eq!(
            calc.validate_encrypted_hash(path, Some(&value_int), &valid_hash, &encryptor),
            ValidationResult::ValidEncrypted
        );
        // Correct path and hash, different value.
        assert_eq!(
            calc.validate_encrypted_hash(path, Some(&value_other_int), &valid_hash, &encryptor),
            ValidationResult::InvalidEncrypted
        );
        // Correct value and hash, different path.
        assert_eq!(
            calc.validate_encrypted_hash("p.wrong", Some(&value_int), &valid_hash, &encryptor),
            ValidationResult::InvalidEncrypted
        );
        // Stored hash that is not Base64.
        assert_eq!(
            calc.validate_encrypted_hash(path, Some(&value_int), "this is not base64!", &encryptor),
            ValidationResult::InvalidEncrypted
        );
        // Null value.
        assert_eq!(
            calc.validate_encrypted_hash("p.null", None, &null_hash, &encryptor),
            ValidationResult::ValidEncrypted
        );
        // Null expected, int provided.
        assert_eq!(
            calc.validate_encrypted_hash("p.null", Some(&value_int), &null_hash, &encryptor),
            ValidationResult::InvalidEncrypted
        );
        // Int expected, null provided.
        assert_eq!(
            calc.validate_encrypted_hash(path, None, &valid_hash, &encryptor),
            ValidationResult::InvalidEncrypted
        );
        // Empty stored hash: malformed, treated as tampering.
        assert_eq!(
            calc.validate_encrypted_hash(path, Some(&value_int), "", &encryptor),
            ValidationResult::InvalidEncrypted
        );
    }

    #[test]
    fn validate_encrypted_hash_undecryptable() {
        let encryptor = test_encryptor();
        let calc = calculator();
        let value = Value::String("value".to_owned());
        let path = "p.key_loss";
        let Some(encrypted_hash) = calc.calculate_encrypted_hash(path, Some(&value), &encryptor)
        else {
            panic!("hash must be made");
        };

        // Same key name, different key.
        let rotated = test_encryptor();
        assert_eq!(
            calc.validate_encrypted_hash(path, Some(&value), &encrypted_hash, &rotated),
            ValidationResult::UndecryptableEncrypted
        );

        // No keys at all.
        let empty = test_encryptor_without_keys();
        assert_eq!(
            calc.validate_encrypted_hash(path, Some(&value), &encrypted_hash, &empty),
            ValidationResult::UndecryptableEncrypted
        );

        // Ciphertext with a corrupted authentication tag.
        let Some(mut corrupted) = base64_decode(&encrypted_hash) else {
            panic!("stored hash must be Base64");
        };
        let Some(last) = corrupted.last_mut() else {
            panic!("ciphertext must not be empty");
        };
        *last ^= 1;
        assert_eq!(
            calc.validate_encrypted_hash(
                path,
                Some(&value),
                &base64_encode(&corrupted),
                &encryptor
            ),
            ValidationResult::UndecryptableEncrypted
        );

        assert!(PrefHashCalculator::is_key_loss(
            ValidationResult::UndecryptableEncrypted
        ));
        assert!(PrefHashCalculator::is_key_loss(
            ValidationResult::UnavailableEncrypted
        ));
        assert!(!PrefHashCalculator::is_key_loss(
            ValidationResult::InvalidEncrypted
        ));
        assert!(!PrefHashCalculator::is_key_loss(
            ValidationResult::WeakHashEncrypted
        ));
        assert!(!PrefHashCalculator::is_key_loss(
            ValidationResult::ValidEncrypted
        ));
    }

    #[test]
    fn validate_encrypted_hash_decrypts_to_wrong_size() {
        let encryptor = test_encryptor();
        let calc = calculator();
        let value = Value::String("value".to_owned());
        // Decrypts to data that is not the size of a hash.
        let Some(ciphertext) = encryptor.encrypt_string(b"not a sha256 digest") else {
            panic!("encryption must work");
        };
        assert_eq!(
            calc.validate_encrypted_hash(
                "p.size",
                Some(&value),
                &base64_encode(&ciphertext),
                &encryptor
            ),
            ValidationResult::UndecryptableEncrypted
        );
    }

    #[test]
    fn validate_encrypted_hash_unavailable() {
        let calc = calculator();
        let value = Value::String("value".to_owned());
        let path = "p.unavailable";

        let providers: Vec<(Precedence, Box<dyn KeyProvider>)> = vec![(
            10,
            Box::new(TestKeyProvider {
                tag: "v10".to_owned(),
                use_for_encryption: true,
            }),
        )];
        let v10_encryptor = get_encryptor(providers);
        let Some(encrypted_hash) =
            calc.calculate_encrypted_hash(path, Some(&value), &v10_encryptor)
        else {
            panic!("hash must be made");
        };

        // "v10" is now unavailable and "v11" is used for encryption.
        let providers: Vec<(Precedence, Box<dyn KeyProvider>)> = vec![
            (
                10,
                Box::new(UnavailableKeyProvider {
                    tag: "v10".to_owned(),
                }),
            ),
            (
                15,
                Box::new(TestKeyProvider {
                    tag: "v11".to_owned(),
                    use_for_encryption: true,
                }),
            ),
        ];
        let v11_encryptor = get_encryptor(providers);
        assert_eq!(
            calc.validate_encrypted_hash(path, Some(&value), &encrypted_hash, &v11_encryptor),
            ValidationResult::UnavailableEncrypted
        );
    }

    #[test]
    fn encrypted_hash_values_are_stable() {
        let encryptor = test_encryptor();
        let calc = calculator();
        let dict = Value::Dict(dict_of(vec![("key", Value::String("value".to_owned()))]));
        let Some(encrypted_hash) = calc.calculate_encrypted_hash("p.dict", Some(&dict), &encryptor)
        else {
            panic!("hash must be made");
        };
        // The random key and nonce make the ciphertext differ between runs, so
        // decrypt it and compare the hash bytes.
        let Some(encrypted) = base64_decode(&encrypted_hash) else {
            panic!("stored hash must be Base64");
        };
        let Some(decrypted) = encryptor.decrypt_data(&encrypted, None) else {
            panic!("hash must decrypt");
        };
        const EXPECTED_HASH: [u8; 32] = [
            0xd9, 0x01, 0x6e, 0x93, 0x04, 0x0a, 0xfc, 0xcb, 0x86, 0x87, 0x90, 0x31, 0x93, 0xc5,
            0x67, 0xdc, 0xdf, 0xad, 0x49, 0x36, 0x14, 0xee, 0xad, 0xd0, 0x48, 0x34, 0x81, 0x52,
            0x8c, 0xfc, 0x1b, 0x0e,
        ];
        assert_eq!(decrypted, EXPECTED_HASH);
    }
}
