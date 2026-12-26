// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/rejecting_authenticator.h` and `.cc`.

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_base_s1::loggable::Location;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, RejectionDetails, RejectionReason, State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;

/// `RejectingAuthenticator`: accepts one message and then rejects the
/// connection.
pub struct RejectingAuthenticator {
    base: AuthenticatorBase,
    rejection_reason: RejectionReason,
    rejection_details: RejectionDetails,
    state: State,
}

impl RejectingAuthenticator {
    /// Creates an authenticator that rejects with `rejection_reason`, and the
    /// message and location given. The C++ default argument
    /// `base::Location::Current()` is the `location` the caller passes, which
    /// is usually `from_here!()`.
    pub fn new(
        rejection_reason: RejectionReason,
        rejection_message: &str,
        rejection_location: Location,
    ) -> Self {
        Self {
            base: AuthenticatorBase::default(),
            rejection_reason,
            rejection_details: RejectionDetails::new(rejection_message, rejection_location),
            state: State::WaitingMessage,
        }
    }
}

impl Authenticator for RejectingAuthenticator {
    fn base(&self) -> &AuthenticatorBase {
        &self.base
    }

    fn credentials_type(&self) -> CredentialsType {
        CredentialsType::Unknown
    }

    fn implementing_authenticator(&self) -> &dyn Authenticator {
        self
    }

    fn state(&self) -> State {
        self.state
    }

    fn started(&self) -> bool {
        true
    }

    /// Can be called only in the rejected state. Panics otherwise, as the C++
    /// `DCHECK_EQ` does in debug builds.
    fn rejection_reason(&self) -> RejectionReason {
        debug_assert_eq!(self.state, State::Rejected);
        self.rejection_reason
    }

    fn rejection_details(&self) -> RejectionDetails {
        debug_assert_eq!(self.state, State::Rejected);
        self.rejection_details.clone()
    }

    fn process_message(
        &mut self,
        _message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        debug_assert_eq!(self.state, State::WaitingMessage);
        self.state = State::Rejected;
        resume_callback();
    }

    /// `NOTREACHED()` in C++. Panics, since this authenticator never has a
    /// message to send.
    fn get_next_message(&mut self) -> JingleAuthentication {
        unreachable!("RejectingAuthenticator::GetNextMessage is not reached")
    }

    /// `NOTREACHED()` in C++. Panics, since this authenticator never
    /// accepts.
    fn get_auth_key(&self) -> Vec<u8> {
        unreachable!("RejectingAuthenticator::GetAuthKey is not reached")
    }

    /// `NOTREACHED()` in C++. Panics, since this authenticator never
    /// accepts.
    fn get_session_policies(&self) -> Option<&SessionPolicies> {
        unreachable!("RejectingAuthenticator::GetSessionPolicies is not reached")
    }
}
