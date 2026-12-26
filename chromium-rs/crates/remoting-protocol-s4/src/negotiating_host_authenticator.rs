// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/negotiating_host_authenticator.h` and `.cc`.
//!
//! The host picks the authentication method. The first message of the client
//! names the methods that it supports, or the method that it prefers. The host
//! then creates the authenticator of that method, and hands the messages to it.
//!
//! `implementing_authenticator` returns this authenticator. The C++ returns the
//! implementing authenticator of the current method, which is a reference into
//! the current authenticator. The trait cannot return it, since that
//! authenticator is kept in a cell.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use crypto_s2::keypair::KeyLibrary;
use remoting_base_s1::authentication_method::AuthenticationMethod;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_base_s3::session_authz_service_client::SessionAuthzServiceClient;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, CreateBaseAuthenticatorCallback, RejectionDetails,
    RejectionReason, State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;

use crate::host_authentication_config::HostAuthenticationConfig;
use crate::negotiating_authenticator_base::{
    NegotiatingAuthenticatorBase, WeakNegotiatingAuthenticatorBase,
};
use crate::pairing_host_authenticator::PairingHostAuthenticator;
use crate::session_authz_authenticator::SessionAuthzAuthenticator;
use crate::spake2_authenticator::{Spake2Authenticator, Spake2Backend};

/// The state that the handles of one negotiating host share.
struct HostShared<L: KeyLibrary> {
    base: NegotiatingAuthenticatorBase,
    /// Runs the timers of the SessionAuthz authenticator. The C++ uses the
    /// current sequence.
    queue: TaskQueue,
    local_id: String,
    remote_id: String,
    /// `client_id_`: from the pairing info of the first message.
    client_id: RefCell<String>,
    config: Box<HostAuthenticationConfig<L>>,
}

/// `NegotiatingHostAuthenticator`: the host side of the negotiation. Clones are
/// handles to the same authenticator.
pub struct NegotiatingHostAuthenticator<L: KeyLibrary> {
    shared: Rc<HostShared<L>>,
}

impl<L: KeyLibrary> Clone for NegotiatingHostAuthenticator<L> {
    fn clone(&self) -> Self {
        Self {
            shared: self.shared.clone(),
        }
    }
}

/// A host authenticator for a SPAKE2 exchange: `Spake2Authenticator::CreateForHost`
/// with the local and remote IDs and the certificate bound, as the C++
/// `base::BindRepeating` binds them.
fn spake2_host_factory(
    local_id: &str,
    remote_id: &str,
    local_cert: &str,
    backend: Rc<dyn Spake2Backend>,
) -> CreateBaseAuthenticatorCallback {
    let local_id = local_id.to_string();
    let remote_id = remote_id.to_string();
    let local_cert = local_cert.to_string();
    Rc::new(move |secret: &str, state: State| {
        Some(Box::new(Spake2Authenticator::create_for_host(
            &local_id,
            &remote_id,
            &local_cert,
            secret,
            state,
            backend.clone(),
        )) as Box<dyn Authenticator>)
    })
}

impl<L: KeyLibrary + 'static> NegotiatingHostAuthenticator<L> {
    /// `NegotiatingHostAuthenticator`. The supported methods are those of the
    /// configuration. `queue` runs the timers of the SessionAuthz authenticator.
    pub fn new(
        local_id: &str,
        remote_id: &str,
        config: Box<HostAuthenticationConfig<L>>,
        queue: TaskQueue,
    ) -> Self {
        let base = NegotiatingAuthenticatorBase::new(State::WaitingMessage);
        base.set_methods(config.get_supported_methods());
        debug_assert!(!base.methods().is_empty());
        Self {
            shared: Rc::new(HostShared {
                base,
                queue,
                local_id: local_id.to_string(),
                remote_id: remote_id.to_string(),
                client_id: RefCell::new(String::new()),
                config,
            }),
        }
    }

    /// `ProcessMessage`. Picks the method when the host has not picked one, and
    /// processes the message with the authenticator of the method.
    fn process_message_impl(
        &self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        let base = &self.shared.base;
        debug_assert_eq!(base.state(), State::WaitingMessage);
        base.set_state(State::ProcessingMessage);
        if let Some(pairing_info) = &message.pairing_info {
            *self.shared.client_id.borrow_mut() = pairing_info.client_id.clone();
        }

        let mut method = message.method.unwrap_or(AuthenticationMethod::Invalid);
        let current_method = base.current_method();
        if current_method != AuthenticationMethod::Invalid && method != current_method {
            base.reject(
                RejectionReason::InvalidState,
                remoting_host_s9::rejection_details!(
                    "The host has already chosen an authentication method. The client cannot change it."
                ),
            );
            resume_callback();
            return;
        }

        let methods = base.methods();
        // If the client did not specify a preferred auth method, or specified an
        // unknown or unsupported method, then select the first known method from
        // the supported-methods attribute.
        if method == AuthenticationMethod::Invalid || !methods.contains(&method) {
            method = AuthenticationMethod::Invalid;
            if message.supported_methods.is_empty() {
                base.reject(
                    RejectionReason::InvalidArgument,
                    remoting_host_s9::rejection_details!(
                        "Message contains neither the 'method' nor the 'supported-methods' attributes."
                    ),
                );
                resume_callback();
                return;
            }
            // Find the first mutually-supported method in the client's list of
            // supported-methods.
            if let Some(common) = message
                .supported_methods
                .iter()
                .copied()
                .find(|value| methods.contains(value))
            {
                method = common;
            }
            if method == AuthenticationMethod::Invalid {
                base.reject(
                    RejectionReason::NoCommonAuthMethod,
                    remoting_host_s9::rejection_details!(
                        "No common authentication method found between client and host."
                    ),
                );
                resume_callback();
                return;
            }
            // Drop the current message because we've chosen a different method.
            base.set_current_method(method);
            let weak: WeakNegotiatingAuthenticatorBase = base.downgrade();
            self.create_authenticator(
                State::MessageReady,
                Box::new(move || {
                    if let Some(base) = weak.upgrade() {
                        base.update_state(resume_callback);
                    }
                }),
            );
            return;
        }

        // If the client specified a supported method, and the host hasn't chosen a
        // method yet, use the client's preferred method and process the message.
        if current_method == AuthenticationMethod::Invalid {
            base.set_current_method(method);
            // Copy the message, since the authenticator may process it asynchronously.
            let message = message.clone();
            let weak = base.downgrade();
            self.create_authenticator(
                State::WaitingMessage,
                Box::new(move || {
                    if let Some(base) = weak.upgrade() {
                        base.process_message_internal(&message, resume_callback);
                    }
                }),
            );
            return;
        }

        // If the client is using the host's current method, just process the message.
        base.process_message_internal(message, resume_callback);
    }

    /// `CreateAuthenticator`: creates the authenticator of the current method,
    /// and stores it. `resume_callback` runs when it is created, or when the
    /// method starts. The C++ `switch` has no default, and the port rejects a
    /// method that it does not know.
    fn create_authenticator(
        &self,
        preferred_initial_state: State,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        let base = &self.shared.base;
        let config = &self.shared.config;
        let local_id = &self.shared.local_id;
        let remote_id = &self.shared.remote_id;
        let create_base = || {
            spake2_host_factory(
                local_id,
                remote_id,
                &config.local_cert,
                config.spake2_backend.clone(),
            )
        };
        match base.current_method() {
            AuthenticationMethod::CloudSessionAuthzSpake2Curve25519 => self.create_session_authz(
                CredentialsType::CloudSessionAuthz,
                create_base(),
                resume_callback,
            ),
            AuthenticationMethod::CorpSessionAuthzSpake2Curve25519 => self.create_session_authz(
                CredentialsType::CorpSessionAuthz,
                create_base(),
                resume_callback,
            ),
            AuthenticationMethod::PairedSpake2Curve25519 => {
                let Some(registry) = config.pairing_registry.clone() else {
                    // The method is only offered when the registry is set.
                    base.reject(
                        RejectionReason::UnexpectedError,
                        remoting_host_s9::rejection_details!(
                            "Pairing authentication has no pairing registry."
                        ),
                    );
                    resume_callback();
                    return;
                };
                let pairing = PairingHostAuthenticator::new(
                    registry,
                    create_base(),
                    &config.shared_secret_hash,
                );
                base.set_current_authenticator(Some(Box::new(pairing.clone())));
                let client_id = self.shared.client_id.borrow().clone();
                pairing.initialize(&client_id, preferred_initial_state, resume_callback);
            }
            AuthenticationMethod::SharedSecretSpake2Curve25519 => {
                let authenticator = Spake2Authenticator::create_for_host(
                    local_id,
                    remote_id,
                    &config.local_cert,
                    &config.shared_secret_hash,
                    preferred_initial_state,
                    config.spake2_backend.clone(),
                );
                base.set_current_authenticator(Some(Box::new(authenticator)));
                resume_callback();
            }
            AuthenticationMethod::Invalid => {
                base.reject(
                    RejectionReason::UnexpectedError,
                    remoting_host_s9::rejection_details!("Unsupported authentication method."),
                );
                resume_callback();
                return;
            }
        }
        base.chain_to_current_authenticator();
    }

    /// Creates the SessionAuthz authenticator, and starts it. The C++ takes the
    /// client from the factory of the configuration, which the method needs.
    fn create_session_authz(
        &self,
        credentials_type: CredentialsType,
        create_base: CreateBaseAuthenticatorCallback,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        let base = &self.shared.base;
        let Some(factory) = self.shared.config.session_authz_client_factory.clone() else {
            // The method is only offered when the factory is set.
            base.reject(
                RejectionReason::UnexpectedError,
                remoting_host_s9::rejection_details!(
                    "SessionAuthz authentication has no service client factory."
                ),
            );
            resume_callback();
            return;
        };
        let client: Box<dyn SessionAuthzServiceClient> = factory.create();
        let authenticator = SessionAuthzAuthenticator::new(
            credentials_type,
            Rc::new(RefCell::new(client)),
            create_base,
            self.shared.queue.clone(),
        );
        base.set_current_authenticator(Some(Box::new(authenticator.clone())));
        authenticator.start(resume_callback);
    }
}

impl<L: KeyLibrary + 'static> Authenticator for NegotiatingHostAuthenticator<L> {
    fn base(&self) -> &AuthenticatorBase {
        self.shared.base.base()
    }

    fn credentials_type(&self) -> CredentialsType {
        self.shared.base.credentials_type()
    }

    fn implementing_authenticator(&self) -> &dyn Authenticator {
        self
    }

    fn state(&self) -> State {
        self.shared.base.state()
    }

    fn started(&self) -> bool {
        self.shared.base.started()
    }

    fn rejection_reason(&self) -> RejectionReason {
        self.shared.base.rejection_reason()
    }

    fn rejection_details(&self) -> RejectionDetails {
        self.shared.base.rejection_details()
    }

    fn process_message(
        &mut self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        self.process_message_impl(message, resume_callback);
    }

    fn get_next_message(&mut self) -> JingleAuthentication {
        self.shared.base.get_next_message_internal()
    }

    fn get_auth_key(&self) -> Vec<u8> {
        self.shared.base.auth_key()
    }

    fn get_session_policies(&self) -> Option<&SessionPolicies> {
        self.shared.base.session_policies()
    }

    fn set_state_change_after_accepted_callback(
        &self,
        on_state_change_after_accepted: Rc<dyn Fn()>,
    ) {
        self.shared
            .base
            .set_state_change_after_accepted_callback(on_state_change_after_accepted);
    }

    fn notify_state_change_after_accepted(&self) {
        self.shared.base.notify_state_change_after_accepted();
    }
}
