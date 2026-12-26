// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The callback that asks the user for the password of an NSS token.

/// `crypto::CryptoModuleBlockingPasswordDelegate`. NSS asks for a password
/// through this, so the answer is synchronous.
pub trait CryptoModuleBlockingPasswordDelegate {
    /// Asks for the password of `slot_name`. `retry` is true if the last password
    /// was wrong. Sets `cancelled` to true if the user cancelled, and returns
    /// the password otherwise.
    fn request_password(&self, slot_name: &str, retry: bool, cancelled: &mut bool) -> String;

    /// A pointer for the NSS `wincx` argument. It points at the delegate itself,
    /// so the delegate's type is not lost.
    fn wincx(&self) -> *const () {
        std::ptr::from_ref(self).cast::<()>()
    }
}
