// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/host_authentication_config.h` and `.cc`.
//!
//! The C++ struct holds reference-counted pointers. Here they are `Rc`s, and
//! the key pair is generic over the key library of `remoting-base-s1`. The
//! configuration also holds the SPAKE2 backend, which the C++ reaches through
//! BoringSSL and the `crypto::` helpers: the C++ struct does not have this
//! field, because the authenticators call those functions directly.

use std::rc::Rc;

use crypto_s2::keypair::KeyLibrary;
use remoting_base_s1::authentication_method::AuthenticationMethod;
use remoting_base_s1::rsa_key_pair::RsaKeyPair;
use remoting_base_s3::session_authz_service_client_factory::SessionAuthzServiceClientFactory;
use remoting_protocol_s1::pairing_registry::PairingRegistry;

use crate::spake2_authenticator::Spake2Backend;

/// `HostAuthenticationConfig`: the configuration of host authentication. The
/// list of supported methods changes with the fields that are set. See the
/// comments on the fields.
pub struct HostAuthenticationConfig<L: KeyLibrary> {
    pub local_cert: String,
    pub key_pair: Option<Rc<RsaKeyPair<L>>>,

    /// Used for SessionAuthz authentication.
    pub session_authz_client_factory: Option<Rc<dyn SessionAuthzServiceClientFactory>>,

    /// Used for pairing authentication.
    pub pairing_registry: Option<Rc<PairingRegistry>>,

    /// Used for shared secret authentication.
    pub shared_secret_hash: String,

    /// The SPAKE2 and HMAC implementations of the authenticators.
    pub spake2_backend: Rc<dyn Spake2Backend>,
}

impl<L: KeyLibrary> HostAuthenticationConfig<L> {
    /// Creates a configuration with no authentication method. The C++
    /// constructor takes `local_cert` and `key_pair`; the SPAKE2 backend is
    /// added here.
    pub fn new(
        local_cert: &str,
        key_pair: Option<Rc<RsaKeyPair<L>>>,
        spake2_backend: Rc<dyn Spake2Backend>,
    ) -> Self {
        Self {
            local_cert: local_cert.to_string(),
            key_pair,
            session_authz_client_factory: None,
            pairing_registry: None,
            shared_secret_hash: String::new(),
            spake2_backend,
        }
    }

    /// `AddSessionAuthzAuth`.
    pub fn add_session_authz_auth(&mut self, factory: Rc<dyn SessionAuthzServiceClientFactory>) {
        self.session_authz_client_factory = Some(factory);
    }

    /// `AddPairingAuth`. Note that pairing auth does not work without a shared
    /// secret hash, so `add_shared_secret_auth` must also be called for
    /// [`Self::get_supported_methods`] to return the paired method.
    pub fn add_pairing_auth(&mut self, registry: Rc<PairingRegistry>) {
        self.pairing_registry = Some(registry);
    }

    /// `AddSharedSecretAuth`.
    pub fn add_shared_secret_auth(&mut self, hash: &str) {
        self.shared_secret_hash = hash.to_string();
    }

    /// `GetSupportedMethods`. The order of the returned methods is not
    /// significant. The first method that the client also supports is used.
    pub fn get_supported_methods(&self) -> Vec<AuthenticationMethod> {
        let mut methods = Vec::new();
        if let Some(factory) = &self.session_authz_client_factory {
            methods.push(factory.method());
        }
        if !self.shared_secret_hash.is_empty() {
            // Pairing auth requires a non-empty shared secret hash.
            if self.pairing_registry.is_some() {
                methods.push(AuthenticationMethod::PairedSpake2Curve25519);
            }
            methods.push(AuthenticationMethod::SharedSecretSpake2Curve25519);
        }
        methods
    }
}

// `Clone` is written by hand, since a derive would require `L: Clone`. The C++
// copy constructor copies the same pointers.
impl<L: KeyLibrary> Clone for HostAuthenticationConfig<L> {
    fn clone(&self) -> Self {
        Self {
            local_cert: self.local_cert.clone(),
            key_pair: self.key_pair.clone(),
            session_authz_client_factory: self.session_authz_client_factory.clone(),
            pairing_registry: self.pairing_registry.clone(),
            shared_secret_hash: self.shared_secret_hash.clone(),
            spake2_backend: self.spake2_backend.clone(),
        }
    }
}
