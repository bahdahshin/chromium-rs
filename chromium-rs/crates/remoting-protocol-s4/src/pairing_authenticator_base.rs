// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/pairing_authenticator_base.h` and `.cc`.
//!
//! The pairing authenticator builds on a SPAKE2 authenticator. A paired client
//! sends its first message with the paired secret. If the exchange fails with
//! the paired secret, or the host does not know the client, the exchange starts
//! again with the PIN, and the message carries an error that tells the peer to
//! do the same.
//!
//! The C++ class has a pure virtual `CreateSpakeAuthenticatorWithPin`, which the
//! host overrides. Here it is a callback that the constructor takes. It creates
//! the SPAKE2 authenticator for the PIN in the given state. The client's
//! asynchronous PIN prompt is not part of this port.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, RejectionDetails, RejectionReason, State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;

use crate::child::process_message_in_slot;

/// The state that the handles of one pairing authenticator share.
pub(crate) struct PairingShared {
    base: AuthenticatorBase,
    /// `CreateSpakeAuthenticatorWithPin`: creates the SPAKE2 authenticator for
    /// the PIN in the given state.
    create_spake_authenticator_with_pin: Rc<dyn Fn(State) -> Option<Box<dyn Authenticator>>>,
    /// `error_message_`: a non-fatal error for the peer. It is sent once.
    error_message: RefCell<String>,
    /// `spake2_authenticator_`. Empty while a call on it runs.
    spake2_authenticator: RefCell<Option<Box<dyn Authenticator>>>,
    /// `using_paired_secret_`.
    using_paired_secret: Cell<bool>,
}

/// A handle to the protocol state of a pairing authenticator. Clones share the
/// state.
#[derive(Clone)]
pub struct PairingAuthenticatorBase {
    shared: Rc<PairingShared>,
}

/// A handle that does not keep the state alive.
#[derive(Clone)]
pub(crate) struct WeakPairingAuthenticatorBase {
    shared: Weak<PairingShared>,
}

impl WeakPairingAuthenticatorBase {
    /// Returns a handle, if the state is still alive.
    pub(crate) fn upgrade(&self) -> Option<PairingAuthenticatorBase> {
        self.shared
            .upgrade()
            .map(|shared| PairingAuthenticatorBase { shared })
    }
}

/// Whether the message reports a pairing error (`HasErrorMessage`).
fn has_error_message(message: &JingleAuthentication) -> bool {
    !message.pairing_error.is_empty()
}

impl PairingAuthenticatorBase {
    /// `PairingAuthenticatorBase()`, with the `CreateSpakeAuthenticatorWithPin`
    /// that the derived class implements.
    pub fn new(
        create_spake_authenticator_with_pin: Rc<dyn Fn(State) -> Option<Box<dyn Authenticator>>>,
    ) -> Self {
        Self {
            shared: Rc::new(PairingShared {
                base: AuthenticatorBase::default(),
                create_spake_authenticator_with_pin,
                error_message: RefCell::new(String::new()),
                spake2_authenticator: RefCell::new(None),
                using_paired_secret: Cell::new(false),
            }),
        }
    }

    /// Returns a handle that does not keep the state alive.
    pub(crate) fn downgrade(&self) -> WeakPairingAuthenticatorBase {
        WeakPairingAuthenticatorBase {
            shared: Rc::downgrade(&self.shared),
        }
    }

    /// The shared data of the `Authenticator` trait.
    pub fn base(&self) -> &AuthenticatorBase {
        &self.shared.base
    }

    /// `credentials_type`: always `Paired`.
    pub fn credentials_type(&self) -> CredentialsType {
        CredentialsType::Paired
    }

    /// `state`. The SPAKE2 state. While the SPAKE2 authenticator runs a call it
    /// is out of its slot, and the state is `ProcessingMessage`.
    pub fn state(&self) -> State {
        self.shared
            .spake2_authenticator
            .borrow()
            .as_ref()
            .map_or(State::ProcessingMessage, |authenticator| {
                authenticator.state()
            })
    }

    /// `started`: whether the SPAKE2 authenticator has started. False when there
    /// is none, or while it runs a call.
    pub fn started(&self) -> bool {
        self.shared
            .spake2_authenticator
            .borrow()
            .as_ref()
            .is_some_and(|authenticator| authenticator.started())
    }

    /// `rejection_reason`.
    pub fn rejection_reason(&self) -> RejectionReason {
        self.shared
            .spake2_authenticator
            .borrow()
            .as_ref()
            .map_or(RejectionReason::InvalidState, |authenticator| {
                authenticator.rejection_reason()
            })
    }

    /// `rejection_details`: the SPAKE2 details if they are set, else the error
    /// message.
    pub fn rejection_details(&self) -> RejectionDetails {
        {
            let spake2 = self.shared.spake2_authenticator.borrow();
            if let Some(authenticator) = spake2.as_ref() {
                if authenticator.state() == State::Rejected {
                    let spake2_details = authenticator.rejection_details();
                    if !spake2_details.is_null() {
                        return spake2_details;
                    }
                }
            }
        }
        let message = self.shared.error_message.borrow().clone();
        remoting_host_s9::rejection_details!(&message)
    }

    /// `GetAuthKey`: the key of the SPAKE2 authenticator. Empty when there is no
    /// such authenticator.
    pub fn auth_key(&self) -> Vec<u8> {
        self.shared
            .spake2_authenticator
            .borrow()
            .as_ref()
            .map_or_else(Vec::new, |authenticator| authenticator.get_auth_key())
    }

    /// `GetSessionPolicies`: always `None`.
    pub fn session_policies(&self) -> Option<&SessionPolicies> {
        None
    }

    /// Whether `spake2_authenticator_` is set. False while a call on it runs.
    pub(crate) fn has_spake2_authenticator(&self) -> bool {
        self.shared.spake2_authenticator.borrow().is_some()
    }

    /// Replaces `spake2_authenticator_`.
    pub(crate) fn set_spake2_authenticator(&self, authenticator: Option<Box<dyn Authenticator>>) {
        *self.shared.spake2_authenticator.borrow_mut() = authenticator;
    }

    /// Sets `error_message_`.
    pub(crate) fn set_error_message(&self, message: &str) {
        *self.shared.error_message.borrow_mut() = message.to_string();
    }

    /// Sets `using_paired_secret_`.
    pub(crate) fn set_using_paired_secret(&self, using_paired_secret: bool) {
        self.shared.using_paired_secret.set(using_paired_secret);
    }

    /// `CreateSpakeAuthenticatorWithPin`: creates the SPAKE2 authenticator for
    /// the PIN, then runs `resume_callback`.
    pub(crate) fn create_spake_authenticator_with_pin(
        &self,
        initial_state: State,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        let authenticator = (self.shared.create_spake_authenticator_with_pin)(initial_state);
        self.set_spake2_authenticator(authenticator);
        resume_callback();
    }

    /// `ProcessMessage`. If pairing failed and the paired secret was used, the
    /// exchange starts again with the PIN. Otherwise the message goes to the
    /// SPAKE2 authenticator, and the failure is checked when it finishes.
    pub fn process_message(
        &self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        // If pairing failed, and we haven't already done so, try again with the PIN.
        if self.shared.using_paired_secret.get() && has_error_message(message) {
            self.shared.using_paired_secret.set(false);
            self.set_spake2_authenticator(None);
            let weak = self.downgrade();
            let message = message.clone();
            self.create_spake_authenticator_with_pin(
                State::WaitingMessage,
                Box::new(move || {
                    if let Some(base) = weak.upgrade() {
                        base.process_message(&message, resume_callback);
                    }
                }),
            );
            return;
        }

        // Pass the message to the SPAKE2 authenticator, but check for a failed
        // exchange when the paired secret is in use.
        let weak = self.downgrade();
        process_message_in_slot(
            &self.shared.spake2_authenticator,
            message,
            Box::new(move || {
                if let Some(base) = weak.upgrade() {
                    base.check_for_failed_spake_exchange(resume_callback);
                }
            }),
        );
    }

    /// `GetNextMessage`: the next message of the SPAKE2 authenticator, with the
    /// error message, if there is one.
    pub fn get_next_message(&self) -> JingleAuthentication {
        let mut result = self
            .shared
            .spake2_authenticator
            .borrow_mut()
            .as_mut()
            .map_or_else(JingleAuthentication::default, |authenticator| {
                authenticator.get_next_message()
            });
        self.maybe_add_error_message(&mut result);
        result
    }

    /// `MaybeAddErrorMessage`: sends the error message once.
    fn maybe_add_error_message(&self, message: &mut JingleAuthentication) {
        let mut error_message = self.shared.error_message.borrow_mut();
        if !error_message.is_empty() {
            message.pairing_error = std::mem::take(&mut *error_message);
        }
    }

    /// `CheckForFailedSpakeExchange`. If the exchange was rejected for invalid
    /// credentials, and those were the paired secret, the exchange starts again
    /// with the PIN, and the peer is told why. Otherwise `resume_callback` runs.
    fn check_for_failed_spake_exchange(&self, resume_callback: Box<dyn FnOnce()>) {
        // If the SPAKE exchange failed due to invalid credentials, and those
        // credentials were the paired secret, then notify the peer that the
        // PIN-less connection failed and retry using the PIN.
        let failed_with_paired_secret = {
            let spake2 = self.shared.spake2_authenticator.borrow();
            spake2.as_ref().is_some_and(|authenticator| {
                authenticator.state() == State::Rejected
                    && authenticator.rejection_reason() == RejectionReason::InvalidCredentials
            })
        } && self.shared.using_paired_secret.get();
        if !failed_with_paired_secret {
            resume_callback();
            return;
        }
        self.shared.using_paired_secret.set(false);
        self.set_error_message("invalid-shared-secret");
        self.set_spake2_authenticator(None);
        self.create_spake_authenticator_with_pin(State::MessageReady, resume_callback);
    }
}
