// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/it2me_host_authenticator_factory.{h,cc}`: the
//! factory of the host authenticators of an It2Me (remote assistance) session.
//!
//! Each authenticator wraps a negotiating host authenticator in a
//! [`ValidatingAuthenticator`], which asks the validation callback whether the
//! connection is allowed.
//!
//! Differences from the C++:
//!
//! - The C++ constructor takes the local certificate and the key pair, and keeps
//!   copies of them next to the configuration. The copies are only used to build
//!   the configuration, so only the configuration is kept.
//! - The C++ moves the validation callback into the first authenticator, so a
//!   second authenticator gets a null callback. A null callback is not allowed by
//!   the validating authenticator, and crashes when it is run. The port keeps
//!   that: the second authenticator gets a callback that panics when it is run.
//! - The C++ takes the current sequence for the negotiating authenticator, and
//!   the port takes the task queue in the constructor.
//! - The C++ `Clone()` is `NOTIMPLEMENTED()` and returns null. The trait returns
//!   a factory, so the port returns one that creates no authenticator, which
//!   makes the caller reject the session as it would with a null factory.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use crypto_s2::keypair::KeyLibrary;
use remoting_base_s1::rsa_key_pair::RsaKeyPair;
use remoting_base_s3::session_authz_service_client_factory::SessionAuthzServiceClientFactory;
use remoting_host_s9::protocol::authenticator::{Authenticator, AuthenticatorFactory};
use remoting_protocol_s4::host_authentication_config::HostAuthenticationConfig;
use remoting_protocol_s4::negotiating_host_authenticator::NegotiatingHostAuthenticator;
use remoting_protocol_s4::spake2_authenticator::Spake2Backend;
use storage_browser_s3::validating_authenticator::{
    ResultCallback, ValidatingAuthenticator, ValidationCallback,
};

/// `It2MeHostAuthenticatorFactory`: creates the host authenticators of an It2Me
/// session.
pub struct It2MeHostAuthenticatorFactory<L: KeyLibrary> {
    /// `auth_config_`: the configuration that every authenticator copies.
    auth_config: HostAuthenticationConfig<L>,
    /// `validation_callback_`. The first authenticator takes it, as the C++
    /// moves it. `None` after that.
    validation_callback: Option<ValidationCallback>,
    /// The queue that the authenticators run their timers on.
    queue: TaskQueue,
}

impl<L: KeyLibrary + 'static> It2MeHostAuthenticatorFactory<L> {
    /// `It2MeHostAuthenticatorFactory(local_cert, key_pair, callback)`.
    /// `spake2_backend` is the SPAKE2 implementation that the configuration
    /// needs. `queue` is the queue of the authenticators.
    pub fn new(
        local_cert: &str,
        key_pair: Option<Rc<RsaKeyPair<L>>>,
        validation_callback: ValidationCallback,
        spake2_backend: Rc<dyn Spake2Backend>,
        queue: TaskQueue,
    ) -> Self {
        Self {
            auth_config: HostAuthenticationConfig::new(local_cert, key_pair, spake2_backend),
            validation_callback: Some(validation_callback),
            queue,
        }
    }

    /// `AddSharedSecretAuth(std::string_view access_code_hash)`.
    pub fn add_shared_secret_auth(&mut self, access_code_hash: &str) {
        self.auth_config.add_shared_secret_auth(access_code_hash);
    }

    /// `AddSessionAuthzAuth(scoped_refptr<SessionAuthzServiceClientFactory>)`.
    pub fn add_session_authz_auth(&mut self, factory: Rc<dyn SessionAuthzServiceClientFactory>) {
        self.auth_config.add_session_authz_auth(factory);
    }
}

impl<L: KeyLibrary + 'static> AuthenticatorFactory for It2MeHostAuthenticatorFactory<L> {
    /// `CreateAuthenticator(local_jid, remote_jid)`. The C++ never returns null,
    /// so this returns `Some` every time.
    fn create_authenticator(
        &mut self,
        local_jid: &str,
        remote_jid: &str,
    ) -> Option<Box<dyn Authenticator>> {
        let authenticator = NegotiatingHostAuthenticator::new(
            local_jid,
            remote_jid,
            Box::new(self.auth_config.clone()),
            self.queue.clone(),
        );
        let validation_callback = self
            .validation_callback
            .take()
            .unwrap_or_else(null_validation_callback);
        Some(Box::new(ValidatingAuthenticator::new(
            remote_jid,
            validation_callback,
            Box::new(authenticator),
        )))
    }

    /// `Clone()`. Not implemented in C++, which returns null. See the module
    /// documentation.
    fn clone_factory(&self) -> Box<dyn AuthenticatorFactory> {
        Box::new(NullAuthenticatorFactory)
    }
}

/// The callback that a moved-from `validation_callback_` stands for. Running a
/// null `base::RepeatingCallback` is a crash in C++, so this panics.
fn null_validation_callback() -> ValidationCallback {
    Rc::new(|_: &str, _: ResultCallback| {
        panic!("The validation callback was already moved to an earlier authenticator.")
    })
}

/// The factory that `Clone()` returns in place of the null of C++. It creates no
/// authenticator.
struct NullAuthenticatorFactory;

impl AuthenticatorFactory for NullAuthenticatorFactory {
    fn create_authenticator(
        &mut self,
        _local_jid: &str,
        _remote_jid: &str,
    ) -> Option<Box<dyn Authenticator>> {
        None
    }

    fn clone_factory(&self) -> Box<dyn AuthenticatorFactory> {
        Box::new(NullAuthenticatorFactory)
    }
}
