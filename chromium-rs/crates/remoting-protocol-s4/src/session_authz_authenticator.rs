// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/session_authz_authenticator.h` and `.cc`.
//!
//! The class implements the host side of SessionAuthz. It asks the service for
//! a host token, verifies the session token that the client sends, and then
//! hands the SPAKE2 exchange to an underlying authenticator. Once the exchange
//! is accepted, it starts reauthorizing the session.
//!
//! The authenticator is a handle, and its state is shared with the service
//! callbacks and the reauthorizer through a `Weak`, as the C++ uses weak
//! pointers. The service client is shared, since the reauthorizer uses it too.
//! Where the C++ returns a reference to a string or to the policies, this port
//! returns a copy or a reference into a cell that is set once.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_base_s3::session_authz_service::{
    GenerateHostTokenResponseStruct, VerifySessionTokenResponseStruct,
};
use remoting_base_s3::session_authz_service_client::{
    GenerateHostTokenCallback, SessionAuthzServiceClient, VerifySessionTokenCallback,
};
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, CreateBaseAuthenticatorCallback, RejectionDetails,
    RejectionReason, State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;

use crate::child::process_message_in_slot;
use crate::session_authz_reauthorizer::SessionAuthzReauthorizer;

/// The state of the SessionAuthz exchange. The C++ `SessionAuthzState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionAuthzState {
    NotStarted,
    /// A request was made to call GenerateHostToken on SessionAuthz, and the
    /// response is pending.
    GeneratingHostToken,
    /// The response for GenerateHostToken has been received, and is ready to be
    /// sent to the client.
    ReadyToSendHostToken,
    /// Waiting for the client to send the session token.
    WaitingForSessionToken,
    /// A request was made to call VerifySessionToken on SessionAuthz, with the
    /// session token sent by the client, and the response is pending.
    VerifyingSessionToken,
    /// The shared secret has been returned by the VerifySessionToken call. The
    /// rest of the authentication process is now handed over to the underlying
    /// authenticator.
    SharedSecretFetched,
    /// An error has occurred when trying to fetch the shared secret. An error
    /// in the underlying authenticator leaves this state `SharedSecretFetched`,
    /// with the underlying authenticator rejected.
    Failed,
}

/// The state that the callbacks of the service reach.
struct Shared {
    base: AuthenticatorBase,
    credentials_type: CredentialsType,
    /// Shared with the reauthorizer, which reauthorizes through the same client.
    service_client: Rc<RefCell<Box<dyn SessionAuthzServiceClient>>>,
    create_base_authenticator_callback: CreateBaseAuthenticatorCallback,
    /// The sequence that runs the reauthorizer's timers.
    queue: TaskQueue,
    /// `underlying_`. It is a cell of its own, so that it can be taken out for
    /// a call (see [`process_message_in_slot`]).
    underlying: RefCell<Option<Box<dyn Authenticator>>>,
    /// `session_policies_`: set once, when the session token is verified.
    session_policies: OnceCell<Option<SessionPolicies>>,
    inner: RefCell<Inner>,
}

struct Inner {
    verify_token_response: Option<VerifySessionTokenResponseStruct>,
    reauthorizer: Option<SessionAuthzReauthorizer>,
    session_authz_state: SessionAuthzState,
    /// The rejection reason specific to fetching the shared secret from
    /// SessionAuthz.
    session_authz_rejection_reason: RejectionReason,
    rejection_details: RejectionDetails,
    session_id: String,
    host_token: String,
}

/// `SessionAuthzAuthenticator`: the host leg of the SessionAuthz mechanism. It
/// handles only the initial authorization. The reauthorization between sessions
/// is the job of [`SessionAuthzReauthorizer`]. Clones are handles to the same
/// authenticator.
#[derive(Clone)]
pub struct SessionAuthzAuthenticator {
    shared: Rc<Shared>,
}

/// `ToRejectionReason`: maps the status of a SessionAuthz call to a rejection
/// reason. `permission_denied_reason` is the reason for a permission denial.
fn to_rejection_reason(
    status_code: Code,
    permission_denied_reason: RejectionReason,
) -> RejectionReason {
    match status_code {
        Code::PERMISSION_DENIED => permission_denied_reason,
        Code::UNAUTHENTICATED => RejectionReason::InvalidCredentials,
        Code::RESOURCE_EXHAUSTED => RejectionReason::TooManyConnections,
        Code::NETWORK_ERROR => RejectionReason::NetworkFailure,
        _ => RejectionReason::UnexpectedError,
    }
}

/// The status of a SessionAuthz callback that reports success without a
/// response, which is an internal error here.
fn missing_response_status(action_name: &str) -> HttpStatus {
    HttpStatus::new(
        Code::INTERNAL,
        format!("{action_name} returned no response"),
    )
}

impl SessionAuthzAuthenticator {
    /// Creates an authenticator. `credentials_type` must be the Cloud or the
    /// Corp SessionAuthz type. The C++ takes the client by `unique_ptr`; here it
    /// is shared with the reauthorizer. `queue` runs the reauthorizer's timers.
    pub fn new(
        credentials_type: CredentialsType,
        service_client: Rc<RefCell<Box<dyn SessionAuthzServiceClient>>>,
        create_base_authenticator_callback: CreateBaseAuthenticatorCallback,
        queue: TaskQueue,
    ) -> Self {
        debug_assert!(
            credentials_type == CredentialsType::CloudSessionAuthz
                || credentials_type == CredentialsType::CorpSessionAuthz
        );
        Self {
            shared: Rc::new(Shared {
                base: AuthenticatorBase::default(),
                credentials_type,
                service_client,
                create_base_authenticator_callback,
                queue,
                underlying: RefCell::new(None),
                session_policies: OnceCell::new(),
                inner: RefCell::new(Inner {
                    verify_token_response: None,
                    reauthorizer: None,
                    session_authz_state: SessionAuthzState::NotStarted,
                    session_authz_rejection_reason: RejectionReason::UnexpectedError,
                    rejection_details: RejectionDetails::default(),
                    session_id: String::new(),
                    host_token: String::new(),
                }),
            }),
        }
    }

    /// Starts the authenticator. It is not in the `MessageReady` state until
    /// `resume_callback` runs.
    pub fn start(&self, resume_callback: Box<dyn FnOnce()>) {
        self.generate_host_token(resume_callback);
    }

    /// The reauthorizer, if there is one. The C++ returns a pointer.
    pub fn reauthorizer(&self) -> Option<SessionAuthzReauthorizer> {
        self.shared.inner.borrow().reauthorizer.clone()
    }

    /// The session ID that SessionAuthz generated. Empty unless the
    /// GenerateHostToken call succeeded. The C++ returns a reference.
    pub fn session_id(&self) -> String {
        self.shared.inner.borrow().session_id.clone()
    }

    /// The host token that SessionAuthz returned. Empty unless the
    /// GenerateHostToken call succeeded. The C++ returns a reference.
    pub fn host_token(&self) -> String {
        self.shared.inner.borrow().host_token.clone()
    }

    /// `SetReauthorizerForTesting`.
    pub fn set_reauthorizer_for_testing(&self, reauthorizer: SessionAuthzReauthorizer) {
        self.shared.inner.borrow_mut().reauthorizer = Some(reauthorizer);
    }

    /// `SetSessionIdForTesting`.
    pub fn set_session_id_for_testing(&self, session_id: &str) {
        self.shared.inner.borrow_mut().session_id = session_id.to_string();
    }

    /// `SetHostTokenForTesting`.
    pub fn set_host_token_for_testing(&self, host_token: &str) {
        self.shared.inner.borrow_mut().host_token = host_token.to_string();
    }

    /// `GenerateHostToken`.
    fn generate_host_token(&self, resume_callback: Box<dyn FnOnce()>) {
        self.shared.inner.borrow_mut().session_authz_state = SessionAuthzState::GeneratingHostToken;
        // The C++ uses `base::Unretained(this)`, since the client cancels its
        // requests when it is destroyed. Here the callback holds a weak pointer,
        // and does nothing once the state is gone.
        let weak = Rc::downgrade(&self.shared);
        let callback: GenerateHostTokenCallback = Box::new(move |status, response| {
            if let Some(shared) = weak.upgrade() {
                shared.on_host_token_generated(resume_callback, &status, response);
            }
        });
        self.shared
            .service_client
            .borrow_mut()
            .generate_host_token(callback);
    }

    /// The `VerifySessionToken` call for the session token of `message`.
    fn verify_session_token(
        &self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        self.shared.inner.borrow_mut().session_authz_state =
            SessionAuthzState::VerifyingSessionToken;
        let weak = Rc::downgrade(&self.shared);
        let session_token = message.session_authz_session_token.clone();
        let message = message.clone();
        let callback: VerifySessionTokenCallback = Box::new(move |status, response| {
            if let Some(shared) = weak.upgrade() {
                shared.on_verified_session_token(&message, resume_callback, &status, response);
            }
        });
        self.shared
            .service_client
            .borrow_mut()
            .verify_session_token(&session_token, callback);
    }
}

impl Shared {
    /// `OnHostTokenGenerated`.
    fn on_host_token_generated(
        self: &Rc<Self>,
        resume_callback: Box<dyn FnOnce()>,
        status: &HttpStatus,
        response: Option<GenerateHostTokenResponseStruct>,
    ) {
        let status = if status.ok() && response.is_none() {
            missing_response_status("GenerateHostToken")
        } else {
            status.clone()
        };
        if !status.ok() {
            self.handle_session_authz_error("GenerateHostToken", &status);
            resume_callback();
            return;
        }
        if let Some(response) = response {
            let mut inner = self.inner.borrow_mut();
            inner.session_id = response.session_id;
            inner.host_token = response.host_token;
            inner.session_authz_state = SessionAuthzState::ReadyToSendHostToken;
        }
        resume_callback();
    }

    /// `OnVerifiedSessionToken`.
    fn on_verified_session_token(
        self: &Rc<Self>,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
        status: &HttpStatus,
        response: Option<VerifySessionTokenResponseStruct>,
    ) {
        let status = if status.ok() && response.is_none() {
            missing_response_status("VerifySessionToken")
        } else {
            status.clone()
        };
        if !status.ok() {
            self.handle_session_authz_error("VerifySessionToken", &status);
            resume_callback();
            return;
        }
        let Some(response) = response else {
            resume_callback();
            return;
        };
        let expected_session_id = self.inner.borrow().session_id.clone();
        if response.session_id != expected_session_id {
            let mut inner = self.inner.borrow_mut();
            inner.session_authz_state = SessionAuthzState::Failed;
            inner.session_authz_rejection_reason = RejectionReason::InvalidAccountId;
            inner.rejection_details = RejectionDetails::new(
                &format!(
                    "Session token verification failed. Expected session ID: {}, actual: {}",
                    expected_session_id, response.session_id
                ),
                remoting_base_s1::from_here!(),
            );
            drop(inner);
            resume_callback();
            return;
        }

        self.inner.borrow_mut().session_authz_state = SessionAuthzState::SharedSecretFetched;
        // The other side already started the SPAKE authentication.
        let underlying = (self.create_base_authenticator_callback)(
            &response.shared_secret,
            State::WaitingMessage,
        );
        let Some(underlying) = underlying else {
            // Without an underlying authenticator, the port fails.
            let mut inner = self.inner.borrow_mut();
            inner.session_authz_state = SessionAuthzState::Failed;
            inner.session_authz_rejection_reason = RejectionReason::UnexpectedError;
            inner.rejection_details = RejectionDetails::new(
                "Failed to create the underlying authenticator.",
                remoting_base_s1::from_here!(),
            );
            drop(inner);
            resume_callback();
            return;
        };
        // Set once, as the C++ assigns it once.
        let _ = self.session_policies.set(response.session_policies.clone());
        *self.underlying.borrow_mut() = Some(underlying);
        self.inner.borrow_mut().verify_token_response = Some(response);

        // The C++ runs the resume callback before it starts the reauthorizer.
        process_message_in_slot(&self.underlying, message, resume_callback);
        self.start_reauthorizer_if_necessary();
    }

    /// `HandleSessionAuthzError`.
    fn handle_session_authz_error(&self, action_name: &str, status: &HttpStatus) {
        debug_assert!(!status.ok());
        let mut inner = self.inner.borrow_mut();
        inner.rejection_details = RejectionDetails::new(
            &format!(
                "SessionAuthz {} error, code: {}, message: {}",
                action_name,
                status.error_code().0,
                status.error_message()
            ),
            remoting_base_s1::from_here!(),
        );
        inner.session_authz_state = SessionAuthzState::Failed;
        inner.session_authz_rejection_reason =
            to_rejection_reason(status.error_code(), RejectionReason::AuthzPolicyCheckFailed);
    }

    /// `StartReauthorizerIfNecessary`.
    fn start_reauthorizer_if_necessary(self: &Rc<Self>) {
        if self.inner.borrow().reauthorizer.is_some() {
            return;
        }
        let accepted = self
            .underlying
            .borrow()
            .as_ref()
            .is_some_and(|underlying| underlying.state() == State::Accepted);
        if !accepted {
            return;
        }

        let reauth_info = {
            let inner = self.inner.borrow();
            inner.verify_token_response.as_ref().map(|response| {
                (
                    response.session_reauth_token.clone(),
                    response.session_reauth_token_lifetime,
                    response.session_id.clone(),
                )
            })
        };
        let Some((session_reauth_token, lifetime, session_id)) = reauth_info else {
            return;
        };

        if session_reauth_token.is_empty() {
            // Reauthorization is optional for Cloud hosts but required for Corp.
            if self.credentials_type == CredentialsType::CloudSessionAuthz {
                // The C++ logs that reauthorization is not required.
                return;
            }
            {
                let mut inner = self.inner.borrow_mut();
                inner.session_authz_state = SessionAuthzState::Failed;
                inner.session_authz_rejection_reason = RejectionReason::UnexpectedError;
                inner.rejection_details = RejectionDetails::new(
                    &format!(
                        "VerifySessionTokenResponse for session id '{}' is missing a session reauth token.",
                        inner.session_id
                    ),
                    remoting_base_s1::from_here!(),
                );
            }
            self.notify_after_accepted();
            return;
        }

        let weak = Rc::downgrade(self);
        let reauthorizer = SessionAuthzReauthorizer::new(
            self.service_client.clone(),
            &session_id,
            &session_reauth_token,
            lifetime,
            Box::new(move |error_code, details| {
                if let Some(shared) = weak.upgrade() {
                    shared.on_reauthorization_failed(error_code, details);
                }
            }),
            self.queue.clone(),
        );
        reauthorizer.start();
        {
            let mut inner = self.inner.borrow_mut();
            inner.reauthorizer = Some(reauthorizer);
            inner.verify_token_response = None;
        }
    }

    /// `OnReauthorizationFailed`.
    fn on_reauthorization_failed(self: &Rc<Self>, error_code: Code, details: RejectionDetails) {
        let reauthorizer = {
            let mut inner = self.inner.borrow_mut();
            inner.session_authz_state = SessionAuthzState::Failed;
            inner.session_authz_rejection_reason =
                to_rejection_reason(error_code, RejectionReason::ReauthzPolicyCheckFailed);
            inner.rejection_details = details;
            inner.reauthorizer.take()
        };
        // Dropped after the borrow, since dropping may run code.
        drop(reauthorizer);
        self.notify_after_accepted();
    }

    /// `NotifyStateChangeAfterAccepted`, through a handle.
    fn notify_after_accepted(self: &Rc<Self>) {
        SessionAuthzAuthenticator {
            shared: self.clone(),
        }
        .notify_state_change_after_accepted();
    }
}

impl Authenticator for SessionAuthzAuthenticator {
    fn base(&self) -> &AuthenticatorBase {
        &self.shared.base
    }

    fn credentials_type(&self) -> CredentialsType {
        self.shared.credentials_type
    }

    fn implementing_authenticator(&self) -> &dyn Authenticator {
        self
    }

    fn state(&self) -> State {
        let session_authz_state = self.shared.inner.borrow().session_authz_state;
        match session_authz_state {
            SessionAuthzState::NotStarted | SessionAuthzState::WaitingForSessionToken => {
                State::WaitingMessage
            }
            SessionAuthzState::GeneratingHostToken | SessionAuthzState::VerifyingSessionToken => {
                State::ProcessingMessage
            }
            SessionAuthzState::ReadyToSendHostToken => State::MessageReady,
            // The underlying authenticator is out of its slot while it runs a
            // call (see `process_message_in_slot`). Its state is not readable
            // then, and an authenticator that is processing a message reports
            // `ProcessingMessage`.
            SessionAuthzState::SharedSecretFetched => self
                .shared
                .underlying
                .borrow()
                .as_ref()
                .map_or(State::ProcessingMessage, |underlying| underlying.state()),
            SessionAuthzState::Failed => State::Rejected,
        }
    }

    fn started(&self) -> bool {
        self.shared.inner.borrow().session_authz_state != SessionAuthzState::NotStarted
    }

    /// Can be called only in the rejected state. Panics otherwise, as the C++
    /// `DCHECK_EQ` does in debug builds.
    fn rejection_reason(&self) -> RejectionReason {
        debug_assert_eq!(self.state(), State::Rejected);
        let inner = self.shared.inner.borrow();
        if inner.session_authz_state == SessionAuthzState::Failed {
            return inner.session_authz_rejection_reason;
        }
        drop(inner);
        self.shared
            .underlying
            .borrow()
            .as_ref()
            .map_or(RejectionReason::UnexpectedError, |underlying| {
                underlying.rejection_reason()
            })
    }

    fn rejection_details(&self) -> RejectionDetails {
        debug_assert_eq!(self.state(), State::Rejected);
        let inner = self.shared.inner.borrow();
        if inner.session_authz_state == SessionAuthzState::Failed {
            return inner.rejection_details.clone();
        }
        drop(inner);
        self.shared
            .underlying
            .borrow()
            .as_ref()
            .map_or_else(RejectionDetails::default, |underlying| {
                underlying.rejection_details()
            })
    }

    fn process_message(
        &mut self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        let session_authz_state = self.shared.inner.borrow().session_authz_state;
        match session_authz_state {
            SessionAuthzState::WaitingForSessionToken => {
                self.verify_session_token(message, resume_callback);
            }
            SessionAuthzState::SharedSecretFetched => {
                process_message_in_slot(&self.shared.underlying, message, resume_callback);
                self.shared.start_reauthorizer_if_necessary();
            }
            _ => unreachable!("Unexpected SessionAuthz state: {session_authz_state:?}"),
        }
    }

    fn get_next_message(&mut self) -> JingleAuthentication {
        let mut message = JingleAuthentication::default();
        let mut underlying_sent = false;
        // The child is taken out of its cell for the call, as in
        // `process_message_in_slot`, so that the child cannot reach a cell that
        // is still borrowed.
        let taken = {
            let mut slot = self.shared.underlying.borrow_mut();
            if slot
                .as_ref()
                .is_some_and(|underlying| underlying.state() == State::MessageReady)
            {
                slot.take()
            } else {
                None
            }
        };
        if let Some(mut underlying) = taken {
            message = underlying.get_next_message();
            underlying_sent = true;
            *self.shared.underlying.borrow_mut() = Some(underlying);
        }
        if underlying_sent {
            self.shared.start_reauthorizer_if_necessary();
        }
        let mut inner = self.shared.inner.borrow_mut();
        if inner.session_authz_state == SessionAuthzState::ReadyToSendHostToken {
            debug_assert!(!inner.host_token.is_empty());
            message.session_authz_host_token = inner.host_token.clone();
            inner.session_authz_state = SessionAuthzState::WaitingForSessionToken;
        }
        message
    }

    /// The key of the underlying authenticator. Can be called only in the
    /// accepted state.
    fn get_auth_key(&self) -> Vec<u8> {
        debug_assert_eq!(self.state(), State::Accepted);
        self.shared
            .underlying
            .borrow()
            .as_ref()
            .map_or_else(Vec::new, |underlying| underlying.get_auth_key())
    }

    fn get_session_policies(&self) -> Option<&SessionPolicies> {
        debug_assert_eq!(self.state(), State::Accepted);
        self.shared.session_policies.get().and_then(Option::as_ref)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromium_base::time::{TimeDelta, TimeTicks};
    use net_http_s1::http_status_code::HttpStatusCode;
    use remoting_base_s1::session_policies::SessionPolicies;
    use remoting_base_s3::session_authz_service::{
        GenerateHostTokenResponseStruct, VerifySessionTokenResponseStruct,
    };
    use remoting_base_s3::session_authz_service_client::ReauthorizeHostCallback;

    use super::*;
    use crate::spake2_authenticator::tests::backend;
    use crate::spake2_authenticator::Spake2Authenticator;

    const FAKE_HOST_TOKEN: &str = "fake_host_token";
    const FAKE_SESSION_ID: &str = "fake_session_id";
    const FAKE_SESSION_TOKEN: &str = "fake_session_token";
    const FAKE_SHARED_SECRET: &str = "fake_shared_secret";
    const FAKE_SESSION_REAUTH_TOKEN: &str = "fake_session_reauth_token";
    const HOST_ID: &str = "alice@gmail.com/123";
    const CLIENT_ID: &str = "alice@gmail.com/abc";
    /// The C++ fixture reads a certificate from the source tree. The port only
    /// passes the certificate along, so any text exercises the same path.
    const HOST_CERT: &str = "stand-in host certificate";

    fn fake_session_reauth_token_lifetime() -> TimeDelta {
        TimeDelta::from_minutes(5)
    }

    fn ok_status() -> HttpStatus {
        HttpStatus::new(Code::OK, String::new())
    }

    type GenerateReply = Box<dyn FnOnce(GenerateHostTokenCallback)>;
    type VerifyReply = Box<dyn FnOnce(&str, VerifySessionTokenCallback)>;
    type ReauthorizeReply = Box<dyn FnOnce(ReauthorizeHostCallback)>;

    /// The replies that the fake service gives, one per call (`WillOnce`), and
    /// the calls that it received.
    #[derive(Default)]
    struct ServiceState {
        generate: Option<GenerateReply>,
        verify: Option<VerifyReply>,
        reauthorize: Option<ReauthorizeReply>,
        verified_tokens: Vec<String>,
        reauthorized: Vec<(String, String)>,
    }

    /// The fake of `MockSessionAuthzServiceClient`. A test sets one reply for
    /// each call that it expects. A call without a reply fails the test, as an
    /// unexpected mock call does. Clones share the state.
    #[derive(Clone, Default)]
    struct FakeServiceClient {
        state: Rc<RefCell<ServiceState>>,
    }

    impl FakeServiceClient {
        fn expect_generate(&self, reply: GenerateReply) {
            self.state.borrow_mut().generate = Some(reply);
        }

        fn expect_verify(&self, reply: VerifyReply) {
            self.state.borrow_mut().verify = Some(reply);
        }

        fn expect_reauthorize(&self, reply: ReauthorizeReply) {
            self.state.borrow_mut().reauthorize = Some(reply);
        }

        fn verified_tokens(&self) -> Vec<String> {
            self.state.borrow().verified_tokens.clone()
        }

        fn reauthorized(&self) -> Vec<(String, String)> {
            self.state.borrow().reauthorized.clone()
        }
    }

    impl SessionAuthzServiceClient for FakeServiceClient {
        fn generate_host_token(&mut self, callback: GenerateHostTokenCallback) {
            let reply = self.state.borrow_mut().generate.take();
            let reply = reply.unwrap_or_else(|| panic!("unexpected GenerateHostToken call"));
            reply(callback);
        }

        fn verify_session_token(
            &mut self,
            session_token: &str,
            callback: VerifySessionTokenCallback,
        ) {
            let reply = {
                let mut state = self.state.borrow_mut();
                state.verified_tokens.push(session_token.to_string());
                state.verify.take()
            };
            let reply = reply.unwrap_or_else(|| panic!("unexpected VerifySessionToken call"));
            reply(session_token, callback);
        }

        fn reauthorize_host(
            &mut self,
            session_reauth_token: &str,
            session_id: &str,
            _token_expire_time: TimeTicks,
            callback: ReauthorizeHostCallback,
        ) {
            let reply = {
                let mut state = self.state.borrow_mut();
                state
                    .reauthorized
                    .push((session_reauth_token.to_string(), session_id.to_string()));
                state.reauthorize.take()
            };
            let reply = reply.unwrap_or_else(|| panic!("unexpected ReauthorizeHost call"));
            reply(callback);
        }
    }

    fn respond_generate_host_token() -> GenerateReply {
        Box::new(|callback: GenerateHostTokenCallback| {
            callback(
                ok_status(),
                Some(GenerateHostTokenResponseStruct {
                    host_token: FAKE_HOST_TOKEN.to_string(),
                    session_id: FAKE_SESSION_ID.to_string(),
                }),
            )
        })
    }

    fn respond_verify_session_token(
        session_id: &str,
        shared_secret: &str,
        session_policies: Option<SessionPolicies>,
    ) -> VerifyReply {
        let response = VerifySessionTokenResponseStruct {
            session_id: session_id.to_string(),
            shared_secret: shared_secret.to_string(),
            session_reauth_token: FAKE_SESSION_REAUTH_TOKEN.to_string(),
            session_reauth_token_lifetime: fake_session_reauth_token_lifetime(),
            session_policies,
        };
        Box::new(move |_token: &str, callback: VerifySessionTokenCallback| {
            callback(ok_status(), Some(response))
        })
    }

    fn respond_verify_session_token_without_reauth_fields() -> VerifyReply {
        let response = VerifySessionTokenResponseStruct {
            session_id: FAKE_SESSION_ID.to_string(),
            shared_secret: FAKE_SHARED_SECRET.to_string(),
            session_reauth_token: String::new(),
            session_reauth_token_lifetime: TimeDelta::ZERO,
            session_policies: None,
        };
        Box::new(move |_token: &str, callback: VerifySessionTokenCallback| {
            callback(ok_status(), Some(response))
        })
    }

    /// A fake client authenticator, the `FakeClientAuthenticator` of the C++
    /// test. Clones share the state. Its FAILED state is never reached by the
    /// tests, so the port does not write it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FakeClientState {
        WaitingForHostToken,
        ReadyToSendSessionToken,
        Authorized,
    }

    /// The authenticator in a slot. A call on it takes it out of the slot, see
    /// [`process_message_in_slot`].
    type Slot = Rc<RefCell<Option<Box<dyn Authenticator>>>>;

    fn slot_of(authenticator: Box<dyn Authenticator>) -> Slot {
        Rc::new(RefCell::new(Some(authenticator)))
    }

    /// The state of the authenticator in `slot`. An empty slot means that the
    /// authenticator is in a call, and it is then processing a message.
    fn state_in(slot: &Slot) -> State {
        slot.borrow()
            .as_ref()
            .map_or(State::ProcessingMessage, |authenticator| {
                authenticator.state()
            })
    }

    fn started_in(slot: &Slot) -> bool {
        slot.borrow()
            .as_ref()
            .is_some_and(|authenticator| authenticator.started())
    }

    struct FakeClientShared {
        base: AuthenticatorBase,
        credentials_type: CredentialsType,
        create_base_authenticator_callback: CreateBaseAuthenticatorCallback,
        session_authz_state: Cell<FakeClientState>,
        host_token: RefCell<String>,
        underlying: Slot,
        underlying_authenticator_message_suppressed: Cell<bool>,
    }

    #[derive(Clone)]
    struct FakeClientAuthenticator {
        shared: Rc<FakeClientShared>,
    }

    impl FakeClientAuthenticator {
        fn new(
            create_base_authenticator_callback: CreateBaseAuthenticatorCallback,
            credentials_type: CredentialsType,
        ) -> Self {
            Self {
                shared: Rc::new(FakeClientShared {
                    base: AuthenticatorBase::default(),
                    credentials_type,
                    create_base_authenticator_callback,
                    session_authz_state: Cell::new(FakeClientState::WaitingForHostToken),
                    host_token: RefCell::new(String::new()),
                    underlying: Rc::new(RefCell::new(None)),
                    underlying_authenticator_message_suppressed: Cell::new(false),
                }),
            }
        }

        fn host_token(&self) -> String {
            self.shared.host_token.borrow().clone()
        }

        /// Simulates an invalid message from the underlying authenticator.
        fn set_underlying_authenticator_message_suppressed(&self, suppressed: bool) {
            self.shared
                .underlying_authenticator_message_suppressed
                .set(suppressed);
        }
    }

    impl Authenticator for FakeClientAuthenticator {
        fn base(&self) -> &AuthenticatorBase {
            &self.shared.base
        }

        fn credentials_type(&self) -> CredentialsType {
            self.shared.credentials_type
        }

        fn implementing_authenticator(&self) -> &dyn Authenticator {
            self
        }

        fn state(&self) -> State {
            match self.shared.session_authz_state.get() {
                FakeClientState::ReadyToSendSessionToken => State::MessageReady,
                FakeClientState::WaitingForHostToken => State::WaitingMessage,
                FakeClientState::Authorized => state_in(&self.shared.underlying),
            }
        }

        fn started(&self) -> bool {
            self.shared.session_authz_state.get() != FakeClientState::WaitingForHostToken
        }

        fn rejection_reason(&self) -> RejectionReason {
            self.shared
                .underlying
                .borrow()
                .as_ref()
                .map_or(RejectionReason::UnexpectedError, |underlying| {
                    underlying.rejection_reason()
                })
        }

        fn rejection_details(&self) -> RejectionDetails {
            self.shared
                .underlying
                .borrow()
                .as_ref()
                .filter(|underlying| underlying.state() == State::Rejected)
                .map_or_else(RejectionDetails::default, |underlying| {
                    underlying.rejection_details()
                })
        }

        fn process_message(
            &mut self,
            message: &JingleAuthentication,
            resume_callback: Box<dyn FnOnce()>,
        ) {
            match self.shared.session_authz_state.get() {
                FakeClientState::WaitingForHostToken => {
                    *self.shared.host_token.borrow_mut() = message.session_authz_host_token.clone();
                    assert!(!self.shared.host_token.borrow().is_empty());
                    self.shared
                        .session_authz_state
                        .set(FakeClientState::ReadyToSendSessionToken);
                    let underlying = (self.shared.create_base_authenticator_callback)(
                        FAKE_SHARED_SECRET,
                        State::MessageReady,
                    );
                    *self.shared.underlying.borrow_mut() = underlying;
                    resume_callback();
                }
                FakeClientState::Authorized => {
                    process_message_in_slot(&self.shared.underlying, message, resume_callback);
                }
                FakeClientState::ReadyToSendSessionToken => {
                    panic!("ProcessMessage while the session token is pending")
                }
            }
        }

        fn get_next_message(&mut self) -> JingleAuthentication {
            assert_eq!(self.state(), State::MessageReady);
            let mut message = JingleAuthentication::default();
            {
                let mut underlying = self.shared.underlying.borrow_mut();
                if let Some(underlying) = underlying.as_mut() {
                    if underlying.state() == State::MessageReady {
                        let sent = underlying.get_next_message();
                        if !self
                            .shared
                            .underlying_authenticator_message_suppressed
                            .get()
                        {
                            message = sent;
                        }
                    }
                }
            }
            if self.shared.session_authz_state.get() == FakeClientState::ReadyToSendSessionToken {
                message.session_authz_session_token = FAKE_SESSION_TOKEN.to_string();
                self.shared
                    .session_authz_state
                    .set(FakeClientState::Authorized);
            }
            message
        }

        fn get_auth_key(&self) -> Vec<u8> {
            panic!("the SPAKE2 key is binary and cannot be returned as &str")
        }

        fn get_session_policies(&self) -> Option<&SessionPolicies> {
            None
        }
    }

    type ProcessReply = Box<dyn FnOnce(&JingleAuthentication, Box<dyn FnOnce()>)>;
    type NextMessageReply = Box<dyn FnOnce() -> JingleAuthentication>;

    struct MockShared {
        base: AuthenticatorBase,
        /// Shared with the replies, which set the state.
        state: Rc<Cell<State>>,
        process: RefCell<VecDeque<ProcessReply>>,
        next_message: RefCell<VecDeque<NextMessageReply>>,
    }

    /// The mock of `MockAuthenticator` (the C++ `NiceMock`). Each call takes
    /// the next reply. Clones share the state.
    #[derive(Clone)]
    struct MockAuthenticator {
        shared: Rc<MockShared>,
    }

    impl MockAuthenticator {
        fn new(state: State) -> Self {
            Self {
                shared: Rc::new(MockShared {
                    base: AuthenticatorBase::default(),
                    state: Rc::new(Cell::new(state)),
                    process: RefCell::new(VecDeque::new()),
                    next_message: RefCell::new(VecDeque::new()),
                }),
            }
        }

        fn set_state(&self, state: State) {
            self.shared.state.set(state);
        }

        fn state_cell(&self) -> Rc<Cell<State>> {
            self.shared.state.clone()
        }

        fn expect_process(&self, reply: ProcessReply) {
            self.shared.process.borrow_mut().push_back(reply);
        }

        fn expect_get_next_message(&self, reply: NextMessageReply) {
            self.shared.next_message.borrow_mut().push_back(reply);
        }

        /// The factory of the underlying authenticator. It returns this mock.
        fn as_factory(&self) -> CreateBaseAuthenticatorCallback {
            let mock = self.clone();
            Rc::new(move |_secret: &str, _state: State| {
                Some(Box::new(mock.clone()) as Box<dyn Authenticator>)
            })
        }
    }

    impl Authenticator for MockAuthenticator {
        fn base(&self) -> &AuthenticatorBase {
            &self.shared.base
        }

        fn credentials_type(&self) -> CredentialsType {
            CredentialsType::CorpSessionAuthz
        }

        fn implementing_authenticator(&self) -> &dyn Authenticator {
            self
        }

        fn state(&self) -> State {
            self.shared.state.get()
        }

        fn started(&self) -> bool {
            false
        }

        fn rejection_reason(&self) -> RejectionReason {
            RejectionReason::InvalidCredentials
        }

        fn rejection_details(&self) -> RejectionDetails {
            RejectionDetails::default()
        }

        fn process_message(
            &mut self,
            message: &JingleAuthentication,
            resume_callback: Box<dyn FnOnce()>,
        ) {
            let reply = self.shared.process.borrow_mut().pop_front();
            let reply = reply.unwrap_or_else(|| panic!("unexpected ProcessMessage call"));
            reply(message, resume_callback);
        }

        /// A mock without a reply returns an empty message, as a default
        /// action does.
        fn get_next_message(&mut self) -> JingleAuthentication {
            let reply = self.shared.next_message.borrow_mut().pop_front();
            reply.map_or_else(JingleAuthentication::default, |reply| reply())
        }

        fn get_auth_key(&self) -> Vec<u8> {
            panic!("the mock has no key")
        }

        fn get_session_policies(&self) -> Option<&SessionPolicies> {
            None
        }
    }

    fn service_client(
        service: &FakeServiceClient,
    ) -> Rc<RefCell<Box<dyn SessionAuthzServiceClient>>> {
        Rc::new(RefCell::new(
            Box::new(service.clone()) as Box<dyn SessionAuthzServiceClient>
        ))
    }

    /// The host factory: a SPAKE2 host with the stand-in certificate.
    fn spake2_host_factory() -> CreateBaseAuthenticatorCallback {
        let backend = backend();
        Rc::new(move |secret: &str, state: State| {
            Some(Box::new(Spake2Authenticator::create_for_host(
                HOST_ID,
                CLIENT_ID,
                HOST_CERT,
                secret,
                state,
                backend.clone(),
            )) as Box<dyn Authenticator>)
        })
    }

    /// The client factory: a SPAKE2 client.
    fn spake2_client_factory() -> CreateBaseAuthenticatorCallback {
        let backend = backend();
        Rc::new(move |secret: &str, state: State| {
            Some(Box::new(Spake2Authenticator::create_for_client(
                CLIENT_ID,
                HOST_ID,
                secret,
                state,
                backend.clone(),
            )) as Box<dyn Authenticator>)
        })
    }

    /// `ContinueAuthExchangeWith`: sends the next message from `sender` to
    /// `receiver`, and continues from the receiver's resume callback until the
    /// authentication completes.
    fn continue_auth_exchange(
        sender: Slot,
        receiver: Slot,
        sender_started: bool,
        receiver_started: bool,
    ) {
        let sender_state = state_in(&sender);
        if matches!(sender_state, State::Accepted | State::Rejected) {
            return;
        }
        if receiver_started {
            assert!(started_in(&receiver));
        }
        if sender_started {
            assert!(started_in(&sender));
        }
        assert_ne!(sender_state, State::WaitingMessage);
        assert_eq!(sender_state, State::MessageReady);
        let message = sender
            .borrow_mut()
            .as_mut()
            .expect("the sender is in a call")
            .get_next_message();
        assert!(!message.is_empty());
        assert_ne!(state_in(&sender), State::MessageReady);
        assert_eq!(state_in(&receiver), State::WaitingMessage);
        let next_sender_started = started_in(&receiver);
        let next_receiver_started = started_in(&sender);
        let (next_sender, next_receiver) = (receiver.clone(), sender.clone());
        process_message_in_slot(
            &receiver,
            &message,
            Box::new(move || {
                continue_auth_exchange(
                    next_sender,
                    next_receiver,
                    next_sender_started,
                    next_receiver_started,
                )
            }),
        );
    }

    /// The configured host and client, and the exchange between them, as the
    /// C++ `SessionAuthzAuthenticatorTest` fixture has them.
    struct Fixture {
        queue: TaskQueue,
        service: FakeServiceClient,
        host: SessionAuthzAuthenticator,
        client: FakeClientAuthenticator,
        host_slot: Slot,
        client_slot: Slot,
    }

    impl Fixture {
        fn new(credentials_type: CredentialsType) -> Self {
            let queue = TaskQueue::default();
            let service = FakeServiceClient::default();
            let host = SessionAuthzAuthenticator::new(
                credentials_type,
                service_client(&service),
                spake2_host_factory(),
                queue.clone(),
            );
            let client = FakeClientAuthenticator::new(spake2_client_factory(), credentials_type);
            let host_slot = slot_of(Box::new(host.clone()));
            let client_slot = slot_of(Box::new(client.clone()));
            Self {
                queue,
                service,
                host,
                client,
                host_slot,
                client_slot,
            }
        }

        /// `StartAuthExchange`. The test has set the expectations for the
        /// GenerateHostToken and VerifySessionToken calls.
        fn start_auth_exchange(&self) {
            let resumed = Rc::new(Cell::new(false));
            let flag = resumed.clone();
            self.host.start(Box::new(move || flag.set(true)));
            assert!(resumed.get(), "the start did not resume");
            self.run_host_initiated_auth_exchange();
        }

        /// `RunHostInitiatedAuthExchange`.
        fn run_host_initiated_auth_exchange(&self) {
            let host_started = started_in(&self.host_slot);
            let client_started = started_in(&self.client_slot);
            continue_auth_exchange(
                self.host_slot.clone(),
                self.client_slot.clone(),
                host_started,
                client_started,
            );
        }
    }

    fn permission_denied() -> HttpStatus {
        HttpStatus::new(Code::PERMISSION_DENIED, "Permission denied".to_string())
    }

    #[test]
    fn successful_auth() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        fx.service.expect_generate(respond_generate_host_token());
        fx.service.expect_verify(respond_verify_session_token(
            FAKE_SESSION_ID,
            FAKE_SHARED_SECRET,
            None,
        ));
        fx.start_auth_exchange();
        assert_eq!(fx.host.state(), State::Accepted);
        assert_eq!(fx.client.state(), State::Accepted);
        assert_eq!(fx.client.host_token(), FAKE_HOST_TOKEN);
        assert_eq!(
            fx.service.verified_tokens(),
            [FAKE_SESSION_TOKEN.to_string()]
        );
    }

    #[test]
    fn authenticated_without_session_policies_get_session_policies_returns_none() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        fx.service.expect_generate(respond_generate_host_token());
        fx.service.expect_verify(respond_verify_session_token(
            FAKE_SESSION_ID,
            FAKE_SHARED_SECRET,
            None,
        ));
        fx.start_auth_exchange();
        assert_eq!(fx.host.state(), State::Accepted);
        assert!(fx.host.get_session_policies().is_none());
    }

    #[test]
    fn authenticated_with_session_policies_get_session_policies_returns_policies() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        let policies = SessionPolicies {
            maximum_session_duration: Some(TimeDelta::from_hours(10)),
            curtain_required: Some(true),
            ..Default::default()
        };
        fx.service.expect_generate(respond_generate_host_token());
        fx.service.expect_verify(respond_verify_session_token(
            FAKE_SESSION_ID,
            FAKE_SHARED_SECRET,
            Some(policies.clone()),
        ));
        fx.start_auth_exchange();
        assert_eq!(fx.host.state(), State::Accepted);
        assert_eq!(fx.host.get_session_policies(), Some(&policies));
    }

    #[test]
    fn generate_host_token_rpc_error_rejected() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        let captured: Rc<RefCell<Option<GenerateHostTokenCallback>>> = Rc::new(RefCell::new(None));
        let slot = captured.clone();
        fx.service
            .expect_generate(Box::new(move |callback: GenerateHostTokenCallback| {
                *slot.borrow_mut() = Some(callback);
            }));
        let resumed = Rc::new(Cell::new(0));
        let count = resumed.clone();
        fx.host.start(Box::new(move || count.set(count.get() + 1)));
        assert_eq!(resumed.get(), 0);
        assert_eq!(fx.host.state(), State::ProcessingMessage);
        let callback = captured
            .borrow_mut()
            .take()
            .expect("GenerateHostToken was called");
        callback(permission_denied(), None);
        assert_eq!(resumed.get(), 1);
        assert_eq!(fx.host.state(), State::Rejected);
        assert_eq!(
            fx.host.rejection_reason(),
            RejectionReason::AuthzPolicyCheckFailed
        );
    }

    #[test]
    fn verify_session_token_rpc_error_rejected() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        let captured: Rc<RefCell<Option<VerifySessionTokenCallback>>> = Rc::new(RefCell::new(None));
        let slot = captured.clone();
        fx.service.expect_generate(respond_generate_host_token());
        fx.service.expect_verify(Box::new(
            move |_token: &str, callback: VerifySessionTokenCallback| {
                *slot.borrow_mut() = Some(callback);
            },
        ));
        fx.start_auth_exchange();
        assert_eq!(fx.host.state(), State::ProcessingMessage);
        let callback = captured
            .borrow_mut()
            .take()
            .expect("VerifySessionToken was called");
        callback(permission_denied(), None);
        assert_eq!(fx.host.state(), State::Rejected);
        assert_eq!(
            fx.host.rejection_reason(),
            RejectionReason::AuthzPolicyCheckFailed
        );
    }

    #[test]
    fn verify_session_token_session_id_mismatch_rejected() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        fx.service.expect_generate(respond_generate_host_token());
        fx.service.expect_verify(respond_verify_session_token(
            "mismatched_session_id",
            FAKE_SHARED_SECRET,
            None,
        ));
        fx.start_auth_exchange();
        assert_eq!(fx.host.state(), State::Rejected);
        assert_eq!(
            fx.host.rejection_reason(),
            RejectionReason::InvalidAccountId
        );
    }

    #[test]
    fn underlying_authenticator_invalid_incoming_message_rejected() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        fx.client
            .set_underlying_authenticator_message_suppressed(true);
        fx.service.expect_generate(respond_generate_host_token());
        fx.service.expect_verify(respond_verify_session_token(
            FAKE_SESSION_ID,
            FAKE_SHARED_SECRET,
            None,
        ));
        fx.start_auth_exchange();
        assert_eq!(fx.host.state(), State::Rejected);
        assert_eq!(fx.host.rejection_reason(), RejectionReason::InvalidArgument);
    }

    #[test]
    fn underlying_authenticator_mismatched_shared_secret_not_accepted() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        fx.service.expect_generate(respond_generate_host_token());
        fx.service.expect_verify(respond_verify_session_token(
            FAKE_SESSION_ID,
            "mismatched_shared_secret",
            None,
        ));
        fx.start_auth_exchange();
        // With the mismatched shared secret, the underlying authenticator just
        // believes the client has not sent enough data to complete the key
        // exchange.
        assert_ne!(fx.host.state(), State::Accepted);
    }

    #[test]
    fn session_reauth_token_not_present_allowed_for_cloud_host() {
        let fx = Fixture::new(CredentialsType::CloudSessionAuthz);
        fx.service.expect_generate(respond_generate_host_token());
        fx.service
            .expect_verify(respond_verify_session_token_without_reauth_fields());
        fx.start_auth_exchange();
        assert_eq!(fx.host.state(), State::Accepted);
    }

    #[test]
    fn session_reauth_token_not_present_not_allowed_for_corp_host() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        fx.service.expect_generate(respond_generate_host_token());
        fx.service
            .expect_verify(respond_verify_session_token_without_reauth_fields());
        fx.start_auth_exchange();
        assert_eq!(fx.host.state(), State::Rejected);
        assert_eq!(fx.host.rejection_reason(), RejectionReason::UnexpectedError);
    }

    #[test]
    fn reauthorization_failed_rejected() {
        let fx = Fixture::new(CredentialsType::CorpSessionAuthz);
        fx.service.expect_generate(respond_generate_host_token());
        fx.service.expect_verify(respond_verify_session_token(
            FAKE_SESSION_ID,
            FAKE_SHARED_SECRET,
            None,
        ));
        let notified = Rc::new(Cell::new(0));
        let count = notified.clone();
        fx.host
            .set_state_change_after_accepted_callback(Rc::new(move || count.set(count.get() + 1)));
        fx.start_auth_exchange();
        assert_eq!(fx.host.state(), State::Accepted);
        assert_eq!(fx.client.state(), State::Accepted);
        assert_eq!(notified.get(), 0);

        fx.service
            .expect_reauthorize(Box::new(|callback: ReauthorizeHostCallback| {
                callback(
                    HttpStatus::from_http_status_code(HttpStatusCode::HTTP_FORBIDDEN),
                    None,
                )
            }));
        fx.queue
            .fast_forward_by(fake_session_reauth_token_lifetime());
        assert_eq!(
            fx.service.reauthorized(),
            [(
                FAKE_SESSION_REAUTH_TOKEN.to_string(),
                FAKE_SESSION_ID.to_string()
            )]
        );
        assert_eq!(notified.get(), 1);
        assert_eq!(fx.host.state(), State::Rejected);
        assert_eq!(
            fx.host.rejection_reason(),
            RejectionReason::ReauthzPolicyCheckFailed
        );
    }

    /// A host with the mock as its underlying authenticator, for the teardown
    /// tests. `holder` is the only owner of the host, so the callbacks can
    /// destroy it.
    fn host_with_mock(
        service: &FakeServiceClient,
        mock: &MockAuthenticator,
        queue: &TaskQueue,
    ) -> SessionAuthzAuthenticator {
        SessionAuthzAuthenticator::new(
            CredentialsType::CorpSessionAuthz,
            service_client(service),
            mock.as_factory(),
            queue.clone(),
        )
    }

    /// Destroys the host that `holder` owns, as the C++ `host->reset()` does.
    fn reset_host(holder: &Rc<RefCell<Option<SessionAuthzAuthenticator>>>) {
        let taken = holder.borrow_mut().take();
        drop(taken);
    }

    /// Starts `host` in the teardown tests, and asserts that it resumed.
    fn start_host(host: &SessionAuthzAuthenticator) {
        let resumed = Rc::new(Cell::new(false));
        let flag = resumed.clone();
        host.start(Box::new(move || flag.set(true)));
        assert!(resumed.get(), "the start did not resume");
    }

    fn session_token_message() -> JingleAuthentication {
        JingleAuthentication {
            session_authz_session_token: FAKE_SESSION_TOKEN.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn underlying_authenticator_invalid_incoming_message_synchronous_teardown() {
        let queue = TaskQueue::default();
        let service = FakeServiceClient::default();
        service.expect_generate(respond_generate_host_token());
        service.expect_verify(respond_verify_session_token(
            FAKE_SESSION_ID,
            FAKE_SHARED_SECRET,
            None,
        ));
        // The underlying authenticator runs its callback synchronously, and the
        // callback destroys the host.
        let mock = MockAuthenticator::new(State::Rejected);
        mock.expect_process(Box::new(
            |_message: &JingleAuthentication, callback: Box<dyn FnOnce()>| callback(),
        ));
        let host = host_with_mock(&service, &mock, &queue);
        let holder = Rc::new(RefCell::new(Some(host.clone())));
        start_host(&host);
        // Transition to the state that waits for the session token.
        let _ = host.clone().get_next_message();

        let mut sender = host.clone();
        let destroy = holder.clone();
        sender.process_message(
            &session_token_message(),
            Box::new(move || reset_host(&destroy)),
        );
        assert!(holder.borrow().is_none());
    }

    #[test]
    fn underlying_authenticator_subsequent_message_synchronous_teardown() {
        let queue = TaskQueue::default();
        let service = FakeServiceClient::default();
        service.expect_generate(respond_generate_host_token());
        service.expect_verify(respond_verify_session_token(
            FAKE_SESSION_ID,
            FAKE_SHARED_SECRET,
            None,
        ));
        let mock = MockAuthenticator::new(State::WaitingMessage);
        // The first message triggers VerifySessionToken, which triggers the
        // underlying ProcessMessage. The second is the subsequent message.
        for _ in 0..2 {
            mock.expect_process(Box::new(
                |_message: &JingleAuthentication, callback: Box<dyn FnOnce()>| callback(),
            ));
        }
        let host = host_with_mock(&service, &mock, &queue);
        let holder = Rc::new(RefCell::new(Some(host.clone())));
        start_host(&host);
        let _ = host.clone().get_next_message();

        let mut sender = host.clone();
        sender.process_message(&session_token_message(), Box::new(|| {}));

        let destroy = holder.clone();
        sender.process_message(
            &session_token_message(),
            Box::new(move || reset_host(&destroy)),
        );
        assert!(holder.borrow().is_none());
    }

    #[test]
    fn get_next_message_synchronous_teardown() {
        let queue = TaskQueue::default();
        let service = FakeServiceClient::default();
        service.expect_generate(respond_generate_host_token());
        service.expect_verify(respond_verify_session_token_without_reauth_fields());
        let mock = MockAuthenticator::new(State::WaitingMessage);
        mock.expect_process(Box::new(
            |_message: &JingleAuthentication, callback: Box<dyn FnOnce()>| callback(),
        ));
        let host = host_with_mock(&service, &mock, &queue);
        let holder = Rc::new(RefCell::new(Some(host.clone())));
        start_host(&host);
        // Transition to the state that waits for the session token. The first
        // GetNextMessage only returns the host token.
        let _ = host.clone().get_next_message();

        let mut sender = host.clone();
        sender.process_message(&session_token_message(), Box::new(|| {}));

        // The underlying authenticator is now message-ready, and its next
        // message makes it accepted.
        mock.set_state(State::MessageReady);
        let accepted = mock.state_cell();
        mock.expect_get_next_message(Box::new(move || {
            accepted.set(State::Accepted);
            JingleAuthentication::default()
        }));
        // The state change callback destroys the host.
        let destroy = holder.clone();
        host.set_state_change_after_accepted_callback(Rc::new(move || reset_host(&destroy)));
        let _ = sender.get_next_message();
        assert!(holder.borrow().is_none());
    }
}
