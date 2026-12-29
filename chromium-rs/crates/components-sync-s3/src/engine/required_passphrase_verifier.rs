// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/required_passphrase_verifier.h`.

use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;

/// `RequiredPassphraseVerifier`: checks whether a passphrase or a bootstrap
/// token decrypts the pending keys.
pub trait RequiredPassphraseVerifier {
    /// `IsValidDecryptionPassphrase`.
    fn is_valid_decryption_passphrase(&mut self, passphrase: &str) -> bool;

    /// `IsValidDecryptionBootstrapToken`.
    fn is_valid_decryption_bootstrap_token(
        &mut self,
        bootstrap_token: &CustomPassphraseBootstrapToken,
    ) -> bool;

    /// `Clone`: a deep copy of the verifier, for several observers.
    fn clone_verifier(&self) -> Box<dyn RequiredPassphraseVerifier>;
}
