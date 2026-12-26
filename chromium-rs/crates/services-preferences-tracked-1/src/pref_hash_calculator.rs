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
