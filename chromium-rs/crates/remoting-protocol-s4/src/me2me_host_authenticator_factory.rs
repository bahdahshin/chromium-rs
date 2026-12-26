// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/me2me_host_authenticator_factory.h` and `.cc`.
//!
//! The factory creates the authenticator of each incoming connection. A
//! connection from a user who may not connect gets an authenticator that
//! rejects it.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use crypto_s2::keypair::KeyLibrary;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorFactory, RejectionReason,
};
use remoting_signaling_4::signaling_id_util::normalize_signaling_id;

use crate::host_authentication_config::HostAuthenticationConfig;
use crate::negotiating_host_authenticator::NegotiatingHostAuthenticator;
use crate::rejecting_authenticator::RejectingAuthenticator;

/// The callback that says whether an account may connect. The C++
/// `CheckAccessPermissionCallback` takes the email address.
pub type CheckAccessPermissionCallback = Rc<dyn Fn(&str) -> bool>;

/// `Me2MeHostAuthenticatorFactory`: creates the host authenticators of the
/// incoming connections of a Me2Me host.
pub struct Me2MeHostAuthenticatorFactory<L: KeyLibrary> {
    /// Used for all host authenticators.
    check_access_permission_callback: CheckAccessPermissionCallback,
    config: Box<HostAuthenticationConfig<L>>,
    /// Passed to the authenticators, which run their timers on it. The C++ uses
    /// the current sequence.
    queue: TaskQueue,
}

impl<L: KeyLibrary + 'static> Me2MeHostAuthenticatorFactory<L> {
    /// `Me2MeHostAuthenticatorFactory`.
    pub fn new(
        check_access_permission_callback: CheckAccessPermissionCallback,
        config: Box<HostAuthenticationConfig<L>>,
        queue: TaskQueue,
    ) -> Self {
        Self {
            check_access_permission_callback,
            config,
            queue,
        }
    }
}

impl<L: KeyLibrary + 'static> AuthenticatorFactory for Me2MeHostAuthenticatorFactory<L> {
    /// `CreateAuthenticator`. The C++ never returns null, so this returns
    /// `Some` every time.
    fn create_authenticator(
        &mut self,
        original_local_jid: &str,
        original_remote_jid: &str,
    ) -> Option<Box<dyn Authenticator>> {
        let local_jid = normalize_signaling_id(original_local_jid);
        let remote_jid = normalize_signaling_id(original_remote_jid);

        // Verify that the client's jid is an ASCII string, with a '/'.
        let Some((email_address, _resource)) =
            remote_jid.split_once('/').filter(|_| remote_jid.is_ascii())
        else {
            return Some(Box::new(RejectingAuthenticator::new(
                RejectionReason::InvalidCredentials,
                &format!("Rejecting incoming connection from {remote_jid}: Invalid signaling id."),
                remoting_base_s1::from_here!(),
            )));
        };
        if !(self.check_access_permission_callback)(email_address) {
            return Some(Box::new(RejectingAuthenticator::new(
                RejectionReason::InvalidCredentials,
                &format!("Permission check failed for email {email_address}."),
                remoting_base_s1::from_here!(),
            )));
        }

        if !self.config.local_cert.is_empty() && self.config.key_pair.is_some() {
            let normalized_local_jid = normalize_signaling_id(&local_jid);
            let normalized_remote_jid = normalize_signaling_id(&remote_jid);
            return Some(Box::new(NegotiatingHostAuthenticator::new(
                &normalized_local_jid,
                &normalized_remote_jid,
                Box::new((*self.config).clone()),
                self.queue.clone(),
            )));
        }
        Some(Box::new(RejectingAuthenticator::new(
            RejectionReason::InvalidCredentials,
            "Invalid HostAuthenticationConfig.",
            remoting_base_s1::from_here!(),
        )))
    }

    /// `Clone`: a factory with the same callback and a copy of the configuration.
    fn clone_factory(&self) -> Box<dyn AuthenticatorFactory> {
        Box::new(Self {
            check_access_permission_callback: self.check_access_permission_callback.clone(),
            config: Box::new((*self.config).clone()),
            queue: self.queue.clone(),
        })
    }
}
