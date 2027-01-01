// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/os_crypt/async/browser/posix_key_provider.h` and `.cc`.

use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
use components_services_s1::os_crypt_async::browser::key_provider::{KeyCallback, KeyProvider};
use components_services_s1::os_crypt_async::common::encryptor::Key;

/// `kEncryptionTag`.
const ENCRYPTION_TAG: &str = "v10";

/// `kV10Key`: the fixed AES-128 key of the posix (non-keyring) provider.
const V10_KEY: [u8; 16] = [
    0xfd, 0x62, 0x1f, 0xe5, 0xa2, 0xb4, 0x02, 0x53, 0x9d, 0xfa, 0x14, 0x7c, 0xa9, 0x27, 0x27, 0x78,
];

/// `os_crypt_async::PosixKeyProvider`: always gives the same fixed key.
#[derive(Debug, Default)]
pub struct PosixKeyProvider;

impl PosixKeyProvider {
    /// `PosixKeyProvider()`.
    pub fn new() -> Self {
        Self
    }
}

impl KeyProvider for PosixKeyProvider {
    /// `GetKey`: gives the `v10` tag and the fixed AES-128-CBC key to `callback`.
    fn get_key(&self, callback: KeyCallback) {
        let key = Key::new(&V10_KEY, Algorithm::kAES128CBC);
        callback(ENCRYPTION_TAG.to_string(), Ok(key));
    }

    /// `UseForEncryption`: always true.
    fn use_for_encryption(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn get_key_gives_v10_tag_and_key() {
        let provider = PosixKeyProvider::new();
        let seen: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let seen_in_callback = Rc::clone(&seen);
        provider.get_key(Box::new(move |tag, key| {
            assert!(key.is_ok());
            *seen_in_callback.borrow_mut() = Some(tag);
        }));
        assert_eq!(seen.borrow().as_deref(), Some("v10"));
    }

    #[test]
    fn used_for_encryption() {
        assert!(PosixKeyProvider::new().use_for_encryption());
    }
}
