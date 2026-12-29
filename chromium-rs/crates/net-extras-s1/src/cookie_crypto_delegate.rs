// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::CookieCryptoDelegate` from `net/extras/sqlite/cookie_crypto_delegate.h`.
//!
//! The delegate encrypts the values of cookies that are stored on disk. The
//! encryption itself is supplied by the platform, so this is only the
//! interface.

/// `net::CookieCryptoDelegate`: encrypts and decrypts cookie values.
pub trait CookieCryptoDelegate {
    /// `Init`. The delegate is set up, and `callback` runs once it is ready.
    /// `encrypt_string` and `decrypt_string` may only be called after the
    /// callback has run. The callback runs either before `init` returns, or
    /// later on the same sequence. `init` may be called more than once, and
    /// each call gets its own callback.
    fn init(&mut self, callback: Box<dyn FnOnce()>);

    /// `EncryptString`. It stores the encryption of `plaintext` in
    /// `ciphertext`, and returns whether the encryption succeeded. It must only
    /// be called after the callback of `init` has run.
    fn encrypt_string(&mut self, plaintext: &[u8], ciphertext: &mut Vec<u8>) -> bool;

    /// `DecryptString`. It stores the decryption of `ciphertext` in `plaintext`,
    /// and returns whether the decryption succeeded. It must only be called
    /// after the callback of `init` has run.
    fn decrypt_string(&mut self, ciphertext: &[u8], plaintext: &mut Vec<u8>) -> bool;
}
