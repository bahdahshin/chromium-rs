// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/os_crypt/async/browser/dpapi_key_provider.{h,cc}`.
//!
//! The C++ file calls the Windows functions `CryptUnprotectData` and reads the
//! key from `PrefService`. Neither exists here. `DpapiUnprotect` stands for
//! `CryptUnprotectData`, and `LocalStatePrefs` for the two `PrefService` calls
//! that the provider makes. The caller supplies both. The steps around them
//! are the same as in the C++.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::strings::base64_decode;
use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
use components_prefs_s2::pref_service::PrefService;
use components_services_s1::os_crypt_async::browser::key_provider::{
    KeyCallback, KeyError, KeyProvider,
};
use components_services_s1::os_crypt_async::common::encryptor::Key;

/// The pref that holds the base64 of the key that OSCrypt stored. Equal to the
/// pref name of `os_crypt_win.cc`.
const OS_CRYPT_ENCRYPTED_KEY_PREF_NAME: &str = "os_crypt.encrypted_key";

/// The tag of the key. Data encrypted with this key carries it.
const KEY_TAG: &str = "v10";

/// The prefix of a key encrypted with DPAPI. Equal to `kDPAPIKeyPrefix` of
/// `os_crypt_win.cc`.
const DPAPI_KEY_PREFIX: &[u8] = b"DPAPI";

/// The histogram of the status of each key request.
const STATUS_HISTOGRAM: &str = "OSCrypt.DPAPIProvider.Status";

/// `CryptUnprotectData`: decrypts data that the current user's DPAPI protected.
pub trait DpapiUnprotect {
    /// The plaintext, or `None` if DPAPI fails to decrypt `ciphertext`.
    fn unprotect_data(&self, ciphertext: &[u8]) -> Option<Vec<u8>>;
}

/// The two `PrefService` calls that the provider makes on the local state.
pub trait LocalStatePrefs {
    /// `PrefService::HasPrefPath`. True only if the pref has a value set.
    fn has_pref_path(&self, path: &str) -> bool;
    /// `PrefService::GetString`.
    fn get_string(&self, path: &str) -> String;
}

impl LocalStatePrefs for PrefService {
    fn has_pref_path(&self, path: &str) -> bool {
        PrefService::has_pref_path(self, path)
    }

    fn get_string(&self, path: &str) -> String {
        PrefService::get_string(self, path)
    }
}

/// `DPAPIKeyProvider::KeyStatus`. The values are logged, so they must not be
/// renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStatus {
    Success = 0,
    KeyNotFound = 1,
    KeyDecodeFailure = 2,
    KeyTooShort = 3,
    InvalidKeyHeader = 4,
    DpapiDecryptFailure = 5,
    InvalidKeyLength = 6,
}

/// The highest value of `KeyStatus`: `kMaxValue`.
pub const KEY_STATUS_MAX_VALUE: i64 = KeyStatus::InvalidKeyLength as i64;

/// Provides forwards and backwards compatibility with OSCrypt's built-in DPAPI
/// support on Windows. The key is the one that OSCrypt stored, encrypted with
/// DPAPI.
pub struct DPAPIKeyProvider<P: LocalStatePrefs, D: DpapiUnprotect> {
    local_state: Rc<P>,
    dpapi: D,
    histograms: Histograms,
}

impl<P: LocalStatePrefs, D: DpapiUnprotect> DPAPIKeyProvider<P, D> {
    /// `DPAPIKeyProvider(PrefService* local_state)`. `histograms` receives the
    /// `OSCrypt.DPAPIProvider.Status` samples.
    pub fn new(local_state: Rc<P>, dpapi: D, histograms: Histograms) -> Self {
        Self {
            local_state,
            dpapi,
            histograms,
        }
    }

    /// `DPAPIKeyProvider::GetKeyInternal`.
    fn get_key_internal(&self) -> Result<Key, KeyStatus> {
        if !self
            .local_state
            .has_pref_path(OS_CRYPT_ENCRYPTED_KEY_PREF_NAME)
        {
            return Err(KeyStatus::KeyNotFound);
        }

        let base64_encrypted_key = self
            .local_state
            .get_string(OS_CRYPT_ENCRYPTED_KEY_PREF_NAME);

        let decoded = base64_decode(&base64_encrypted_key).ok_or(KeyStatus::KeyDecodeFailure)?;

        if decoded.len() < DPAPI_KEY_PREFIX.len() {
            return Err(KeyStatus::KeyTooShort);
        }

        if decoded[..DPAPI_KEY_PREFIX.len()] != *DPAPI_KEY_PREFIX {
            return Err(KeyStatus::InvalidKeyHeader);
        }

        let encrypted_key_data = &decoded[DPAPI_KEY_PREFIX.len()..];

        let decrypted_key = self
            .dpapi
            .unprotect_data(encrypted_key_data)
            .ok_or(KeyStatus::DpapiDecryptFailure)?;

        if decrypted_key.len() != Key::AES256_GCM_KEY_SIZE {
            return Err(KeyStatus::InvalidKeyLength);
        }

        Ok(Key::new(&decrypted_key, Algorithm::kAES256GCM))
    }
}

impl<P: LocalStatePrefs, D: DpapiUnprotect> KeyProvider for DPAPIKeyProvider<P, D> {
    /// `DPAPIKeyProvider::GetKey`. The callback runs before this returns.
    fn get_key(&self, callback: KeyCallback) {
        let result = self.get_key_internal();

        self.histograms.record(
            STATUS_HISTOGRAM,
            result.as_ref().err().copied().unwrap_or(KeyStatus::Success) as i64,
        );

        match result {
            Ok(key) => callback(KEY_TAG.to_string(), Ok(key)),
            Err(status) => {
                let error = match status {
                    KeyStatus::DpapiDecryptFailure => KeyError::TemporarilyUnavailable,
                    // The C++ has NOTREACHED() for kSuccess here: an error is never
                    // kSuccess, so this arm is not taken.
                    KeyStatus::Success => KeyError::PermanentlyUnavailable,
                    KeyStatus::KeyNotFound
                    | KeyStatus::KeyDecodeFailure
                    | KeyStatus::KeyTooShort
                    | KeyStatus::InvalidKeyHeader
                    | KeyStatus::InvalidKeyLength => KeyError::PermanentlyUnavailable,
                };
                callback(KEY_TAG.to_string(), Err(error));
            }
        }
    }

    /// `DPAPIKeyProvider::UseForEncryption`.
    fn use_for_encryption(&self) -> bool {
        true
    }
}

#[cfg(test)]
#[path = "dpapi_key_provider_tests.rs"]
mod tests;
