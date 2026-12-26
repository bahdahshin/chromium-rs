// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/authenticator.h` and `.cc`.
//!
//! The C++ `Authenticator` is an abstract class with data members. Here it is a
//! trait, and the data that all implementations share is in
//! [`AuthenticatorBase`], which each implementation holds. An implementation
//! that chains to an underlying authenticator must be in an `Rc`, so that the
//! underlying one can hold a `Weak` to it.

use std::cell::RefCell;
use std::rc::Rc;

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_base_s1::loggable::Location;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_protocol_s1::credentials_type::CredentialsType;

/// `Authenticator::CreateBaseAuthenticatorCallback`: creates a base SPAKE2
/// authenticator for a shared secret and an initial state.
pub type CreateBaseAuthenticatorCallback =
    Rc<dyn Fn(&str, State) -> Option<Box<dyn Authenticator>>>;

/// `Authenticator::State`.
///
/// Allowed transitions. When `process_message` is called:
/// `WaitingMessage` to `MessageReady`, `Accepted`, `Rejected` or
/// `ProcessingMessage`. After asynchronous processing finishes:
/// `ProcessingMessage` to `MessageReady`, `Accepted` or `Rejected`. When
/// `get_next_message` is called: `MessageReady` to `WaitingMessage` or
/// `Accepted`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Waiting for the next message from the peer.
    WaitingMessage,
    /// Next message is ready to be sent to the peer.
    MessageReady,
    /// Session is authenticated successfully.
    Accepted,
    /// Session is rejected.
    Rejected,
    /// Asynchronously processing the last message from the peer.
    ProcessingMessage,
}

/// `Authenticator::RejectionReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectionReason {
    /// The account credentials were not valid (i.e. incorrect PIN).
    InvalidCredentials,
    /// The client JID was not valid (i.e. violated a policy or was malformed).
    InvalidAccountId,
    /// Session was rejected by the user (i.e. via the confirmation dialog).
    RejectedByUser,
    /// Multiple, valid connection requests were received for the same session.
    TooManyConnections,
    /// The client is not authorized to connect to this device due to a policy
    /// defined by the third party auth service. No denial reason was given.
    AuthzPolicyCheckFailed,
    /// The client is not authorized to connect to this device based on their
    /// current location due to a policy defined by the third party auth service.
    LocationAuthzPolicyCheckFailed,
    /// The remote user is not authorized to access this machine. This is a
    /// generic authz error and is not related to third-party auth.
    UnauthorizedAccount,
    /// Reauthorization failed because of a policy defined by the third party
    /// auth service no longer permits the connection.
    ReauthzPolicyCheckFailed,
    /// Failed to find an authentication method that is supported by both the
    /// host and the client.
    NoCommonAuthMethod,
    /// A local network issue has prevented the remote connection.
    NetworkFailure,
    /// The authenticator is not in a valid state.
    InvalidState,
    /// The peer has sent an invalid message. E.g. fields are missing in the
    /// message.
    InvalidArgument,
    /// Generic error used when something goes wrong establishing a session.
    UnexpectedError,
}

/// `Authenticator::RejectionDetails`: why authentication was rejected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RejectionDetails {
    /// A free-form human-readable string that describes the reason for the
    /// rejection.
    pub message: String,
    /// Where the error occurs in the code. `None` is the null location that a
    /// default-constructed object has in C++.
    pub location: Option<Location>,
}

/// Creates a [`RejectionDetails`] with the location of the macro call. This is
/// the default argument `base::Location::Current()` of the C++ constructor.
#[macro_export]
macro_rules! rejection_details {
    ($message:expr) => {
        $crate::protocol::authenticator::RejectionDetails::new(
            $message,
            remoting_base_s1::from_here!(),
        )
    };
}

impl RejectionDetails {
    /// Creates a `RejectionDetails` with a message and the location where the
    /// error occurs. Use [`rejection_details!`] to take the location of the call.
    pub fn new(message: &str, location: Location) -> Self {
        Self {
            message: message.to_string(),
            location: Some(location),
        }
    }

    /// Returns whether the `RejectionDetails` is null, that is, there is no
    /// location and no message.
    pub fn is_null(&self) -> bool {
        self.location.is_none() && self.message.is_empty()
    }
}

/// The data that every `Authenticator` shares: the callback that tells the
/// owner that the state changed after the session was accepted.
#[derive(Default)]
pub struct AuthenticatorBase {
    on_state_change_after_accepted: RefCell<Option<Rc<dyn Fn()>>>,
}

impl AuthenticatorBase {
    /// Returns a clone of the callback, so that it can run without a borrow.
    fn state_change_callback(&self) -> Option<Rc<dyn Fn()>> {
        self.on_state_change_after_accepted.borrow().clone()
    }
}

/// `Authenticator`: an abstract interface for authentication protocol
/// implementations. The client and the host call their authenticators and
/// deliver the messages they generate, until authentication succeeds.
///
/// An authenticator may exchange several messages before the session is
/// authenticated. Each message is carried in a session description (in
/// session-initiate and session-accept) or in a session-info message.
pub trait Authenticator {
    /// The shared data of this authenticator.
    fn base(&self) -> &AuthenticatorBase;

    /// Returns the credentials type of the authenticator.
    fn credentials_type(&self) -> CredentialsType;

    /// Returns the authenticator that implements `credentials_type()`. Usually
    /// this is `self`, but it may be an underlying authenticator when this one
    /// is a wrapper that negotiates. An authenticator that uses other
    /// authenticators internally still returns itself if it implements a
    /// credentials type that they don't implement.
    fn implementing_authenticator(&self) -> &dyn Authenticator;

    /// Returns the current state of the authenticator.
    fn state(&self) -> State;

    /// Returns whether authentication has started. The host uses this to start
    /// the back-off that stops a client from guessing the PIN by sending many
    /// requests.
    fn started(&self) -> bool;

    /// Returns the rejection reason. Can be called only when in the rejected
    /// state.
    fn rejection_reason(&self) -> RejectionReason;

    /// Returns the rejection details, or a null value if there are none. Can be
    /// called only when in the rejected state.
    fn rejection_details(&self) -> RejectionDetails;

    /// Called in response to a message received from the peer. Should only be
    /// called in the waiting state. `resume_callback` runs when processing is
    /// finished. The implementation guarantees that it does not run after the
    /// authenticator is destroyed.
    fn process_message(
        &mut self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    );

    /// Called in the message-ready state. Returns the next authentication
    /// message that needs to be sent to the peer.
    fn get_next_message(&mut self) -> JingleAuthentication;

    /// Returns the auth key received as the result of the authentication
    /// handshake. The key is binary. It is a copy, since the key can belong to an
    /// authenticator inside this one.
    fn get_auth_key(&self) -> Vec<u8>;

    /// Returns the session policies, or `None` if none are specified. Must be
    /// called in the accepted state.
    fn get_session_policies(&self) -> Option<&SessionPolicies>;

    /// Sets the callback that runs if `state()` changes from `Accepted` to
    /// something else, because the authenticator needs a reauthentication or
    /// reauthorization, or rejects the connection after it was established.
    fn set_state_change_after_accepted_callback(
        &self,
        on_state_change_after_accepted: Rc<dyn Fn()>,
    ) {
        *self.base().on_state_change_after_accepted.borrow_mut() =
            Some(on_state_change_after_accepted);
    }

    /// `NotifyStateChangeAfterAccepted()`, a protected virtual method in C++.
    /// Runs the callback. The C++ logs a warning when there is no callback. The
    /// port does not log.
    fn notify_state_change_after_accepted(&self) {
        if let Some(callback) = self.base().state_change_callback() {
            callback();
        }
    }
}

/// `Authenticator::ChainStateChangeAfterAcceptedWithUnderlying`: makes every
/// call of `underlying.notify_state_change_after_accepted()` also notify `this`.
///
/// `this` must outlive `underlying`. The underlying authenticator holds only a
/// `Weak` to `this`.
pub fn chain_state_change_after_accepted_with_underlying<T: Authenticator + 'static>(
    this: &Rc<T>,
    underlying: &dyn Authenticator,
) {
    let weak = Rc::downgrade(this);
    underlying.set_state_change_after_accepted_callback(Rc::new(move || {
        if let Some(this) = weak.upgrade() {
            this.notify_state_change_after_accepted();
        }
    }));
}

/// `AuthenticatorFactory`: creates the authenticators for new sessions.
pub trait AuthenticatorFactory {
    /// Called when a session-initiate stanza is received, to create the
    /// authenticator of the new session. `first_message` decides the type of
    /// authenticator, so the caller then calls `process_message` with it. Returns
    /// `None` if the first message is not valid, and the session must be
    /// rejected.
    fn create_authenticator(
        &mut self,
        local_jid: &str,
        remote_jid: &str,
    ) -> Option<Box<dyn Authenticator>>;

    /// Returns a copy of this factory.
    fn clone_factory(&self) -> Box<dyn AuthenticatorFactory>;
}
