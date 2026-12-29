// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/nigori/required_passphrase_verifier_impl.h` and
//! `.cc`: checks a passphrase or a bootstrap token against the pending keys.
//!
//! As in [`crate::keystore_keys_cryptographer`], the keys are made by a
//! [`NigoriFactory`] that the caller supplies, since the C++ `Nigori` takes a
//! `NigoriPassKey` that this crate cannot make.

use std::rc::Rc;

use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s3::engine::required_passphrase_verifier::RequiredPassphraseVerifier;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s4::nigori::nigori_key_bag::{Nigori, NigoriFactory};

/// `RequiredPassphraseVerifierImpl`.
pub struct RequiredPassphraseVerifierImpl<F: NigoriFactory> {
    /// `derivation_params_`: how the passphrase derives its key.
    derivation_params: KeyDerivationParams,
    /// `pending_keys_`: the encrypted data that must decrypt with the key.
    pending_keys: EncryptedData,
    /// `allow_bootstrap_token_`: when false, a bootstrap token is never valid.
    allow_bootstrap_token: bool,
    /// The factory that makes the keys. Shared, so that `clone_verifier` can
    /// copy the verifier without copying the factory.
    factory: Rc<F>,
}

impl<F: NigoriFactory> RequiredPassphraseVerifierImpl<F> {
    /// `RequiredPassphraseVerifierImpl(derivation_params, pending_keys,
    /// allow_bootstrap_token)`. If `allow_bootstrap_token` is false,
    /// [`RequiredPassphraseVerifier::is_valid_decryption_bootstrap_token`]
    /// always returns false.
    pub fn new(
        factory: Rc<F>,
        derivation_params: KeyDerivationParams,
        pending_keys: EncryptedData,
        allow_bootstrap_token: bool,
    ) -> Self {
        Self {
            derivation_params,
            pending_keys,
            allow_bootstrap_token,
            factory,
        }
    }

    /// The pending blob, which is empty when it is not set.
    fn blob(&self) -> &str {
        self.pending_keys.blob.as_deref().unwrap_or("")
    }
}

impl<F: NigoriFactory + 'static> RequiredPassphraseVerifier for RequiredPassphraseVerifierImpl<F> {
    /// `IsValidDecryptionPassphrase`.
    ///
    /// # Panics
    ///
    /// Panics if the key cannot be derived, as the C++ `CHECK` does.
    fn is_valid_decryption_passphrase(&mut self, passphrase: &str) -> bool {
        if passphrase.is_empty() || self.blob().is_empty() {
            return false;
        }
        let Some(nigori) = self
            .factory
            .create_by_derivation(&self.derivation_params, passphrase.as_bytes())
        else {
            panic!("the passphrase key could not be derived");
        };
        let mut plaintext = Vec::new();
        nigori.decrypt(self.blob(), &mut plaintext)
    }

    /// `IsValidDecryptionBootstrapToken`.
    fn is_valid_decryption_bootstrap_token(
        &mut self,
        bootstrap_token: &CustomPassphraseBootstrapToken,
    ) -> bool {
        if !self.allow_bootstrap_token || bootstrap_token.is_empty() || self.blob().is_empty() {
            return false;
        }
        let proto = bootstrap_token.to_proto();
        let Some(nigori) = self.factory.create_by_import(
            proto.encryption_key.as_deref().unwrap_or(&[]),
            proto.mac_key.as_deref().unwrap_or(&[]),
        ) else {
            return false;
        };
        let mut plaintext = Vec::new();
        nigori.decrypt(self.blob(), &mut plaintext)
    }

    /// `Clone()`: a copy of the verifier, with the same factory.
    fn clone_verifier(&self) -> Box<dyn RequiredPassphraseVerifier> {
        Box::new(Self {
            derivation_params: self.derivation_params.clone(),
            pending_keys: self.pending_keys.clone(),
            allow_bootstrap_token: self.allow_bootstrap_token,
            factory: self.factory.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keystore_keys_cryptographer::test_support::TestFactory;
    use chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey;

    /// Pending keys that decrypt with the key derived from `passphrase`.
    fn pending_keys_for(factory: &TestFactory, passphrase: &[u8]) -> EncryptedData {
        let Some(nigori) =
            factory.create_by_derivation(&KeyDerivationParams::create_for_pbkdf2(), passphrase)
        else {
            panic!("the key of the test passphrase could not be derived");
        };
        EncryptedData {
            blob: Some(nigori.encrypt(b"pending keys")),
            ..Default::default()
        }
    }

    #[test]
    fn is_valid_decryption_passphrase_checks_the_pending_keys() {
        let factory = Rc::new(TestFactory::new());
        let pending = pending_keys_for(&factory, b"correct passphrase");
        let mut verifier = RequiredPassphraseVerifierImpl::new(
            factory.clone(),
            KeyDerivationParams::create_for_pbkdf2(),
            pending,
            true,
        );
        assert!(verifier.is_valid_decryption_passphrase("correct passphrase"));
        assert!(!verifier.is_valid_decryption_passphrase("wrong passphrase"));
        assert!(!verifier.is_valid_decryption_passphrase(""));
    }

    #[test]
    fn empty_pending_keys_are_never_valid() {
        let factory = Rc::new(TestFactory::new());
        let mut verifier = RequiredPassphraseVerifierImpl::new(
            factory,
            KeyDerivationParams::create_for_pbkdf2(),
            EncryptedData::default(),
            true,
        );
        assert!(!verifier.is_valid_decryption_passphrase("any passphrase"));
    }

    #[test]
    fn bootstrap_token_is_refused_when_not_allowed() {
        let factory = Rc::new(TestFactory::new());
        let pending = pending_keys_for(&factory, b"correct passphrase");
        let mut verifier = RequiredPassphraseVerifierImpl::new(
            factory,
            KeyDerivationParams::create_for_pbkdf2(),
            pending,
            false,
        );
        let token = CustomPassphraseBootstrapToken::from_proto(NigoriKey::default());
        assert!(!verifier.is_valid_decryption_bootstrap_token(&token));
    }

    #[test]
    fn clone_verifier_checks_the_same_pending_keys() {
        let factory = Rc::new(TestFactory::new());
        let pending = pending_keys_for(&factory, b"correct passphrase");
        let verifier = RequiredPassphraseVerifierImpl::new(
            factory,
            KeyDerivationParams::create_for_pbkdf2(),
            pending,
            true,
        );
        let mut copy = verifier.clone_verifier();
        assert!(copy.is_valid_decryption_passphrase("correct passphrase"));
        assert!(!copy.is_valid_decryption_passphrase("wrong passphrase"));
    }
}
