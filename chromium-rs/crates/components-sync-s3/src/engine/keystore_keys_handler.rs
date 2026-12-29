// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/keystore_keys_handler.h`.

/// `KeystoreKeysHandler`.
pub trait KeystoreKeysHandler {
    /// `NeedKeystoreKey`: whether a keystore key must be requested from the
    /// server.
    fn need_keystore_key(&self) -> bool;

    /// `SetKeystoreKeys`: sets the keystore keys that the server returned for
    /// this account. Returns false on failure.
    fn set_keystore_keys(&mut self, keys: &[Vec<u8>]) -> bool;
}
