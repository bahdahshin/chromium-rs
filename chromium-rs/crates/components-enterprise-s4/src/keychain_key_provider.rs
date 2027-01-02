// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/os_crypt/async/browser/keychain_key_provider.h`: the
//! key provider for the macOS and iOS Keychain. The header has no `.cc`: the
//! methods are defined in `keychain_key_provider.mm`, which is not in this
//! slice. The methods are the trait `KeyProvider`, which the implementation
//! provides.
//!
//! The Keychain itself (`crypto::apple::KeychainV2`) is not in any crate, so it
//! is the trait [`KeychainV2`] here, with the calls that the class makes.

use std::rc::Rc;

/// `crypto::apple::KeychainV2`: the Keychain calls of the provider. The calls
/// that the `.mm` makes are not in this slice, so the trait has no methods yet.
pub trait KeychainV2 {}

/// `os_crypt_async::KeychainKeyProvider`.
pub struct KeychainKeyProvider {
    /// The Keychain for tests. `None` in production.
    keychain_for_testing: Option<Rc<dyn KeychainV2>>,
    key_tag: String,
    pbkdf2_salt: Vec<u8>,
}

impl KeychainKeyProvider {
    /// The default constructor: no key tag and no salt.
    pub fn new() -> Self {
        Self {
            keychain_for_testing: None,
            key_tag: String::new(),
            pbkdf2_salt: Vec::new(),
        }
    }

    /// The constructor with a key tag and a PBKDF2 salt.
    pub fn with_key_tag_and_salt(key_tag: String, pbkdf2_salt: &[u8]) -> Self {
        Self {
            keychain_for_testing: None,
            key_tag,
            pbkdf2_salt: pbkdf2_salt.to_vec(),
        }
    }

    /// The constructor for tests, with a fake Keychain.
    pub fn with_keychain_for_testing(keychain: Rc<dyn KeychainV2>) -> Self {
        Self {
            keychain_for_testing: Some(keychain),
            key_tag: String::new(),
            pbkdf2_salt: Vec::new(),
        }
    }

    /// The constructor for tests, with a fake Keychain, a key tag and a salt.
    pub fn with_keychain_key_tag_and_salt(
        keychain: Rc<dyn KeychainV2>,
        key_tag: String,
        pbkdf2_salt: &[u8],
    ) -> Self {
        Self {
            keychain_for_testing: Some(keychain),
            key_tag,
            pbkdf2_salt: pbkdf2_salt.to_vec(),
        }
    }

    pub fn key_tag(&self) -> &str {
        &self.key_tag
    }

    pub fn pbkdf2_salt(&self) -> &[u8] {
        &self.pbkdf2_salt
    }

    pub fn keychain_for_testing(&self) -> Option<&Rc<dyn KeychainV2>> {
        self.keychain_for_testing.as_ref()
    }
}

impl Default for KeychainKeyProvider {
    fn default() -> Self {
        Self::new()
    }
}
