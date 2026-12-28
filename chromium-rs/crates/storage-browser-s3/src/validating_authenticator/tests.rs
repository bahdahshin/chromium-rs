// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `validating_authenticator_unittest.cc`. The C++ test uses a
//! `MockAuthenticator`. Here `FakeAuthenticator` returns the states that a test
//! scripts, and its `process_message` resumes at once, as the
//! `RunOnceCallback<1>()` of the C++ test does.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, RejectionDetails, RejectionReason, State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;

use super::{ResultCallback, ValidatingAuthenticator, ValidationCallback, ValidationResult};

const REMOTE_TEST_JID: &str = "ficticious_jid_for_testing";

/// The state of a fake authenticator, shared with the test.
struct FakeState {
    /// The values of `state()` in order. After them, `default_state` is returned.
    queued_states: RefCell<VecDeque<State>>,
    default_state: Cell<State>,
    rejection_reason: Cell<RejectionReason>,
    /// The message that `get_next_message` returns. Empty by default.
    next_message: RefCell<JingleAuthentication>,
    process_message_calls: Cell<usize>,
    get_next_message_calls: Cell<usize>,
    /// The callback that the wrapper set with
    /// `set_state_change_after_accepted_callback`.
    on_state_change_after_accepted: RefCell<Option<Rc<dyn Fn()>>>,
}

impl FakeState {
    fn new() -> Self {
        Self {
            queued_states: RefCell::new(VecDeque::new()),
            default_state: Cell::new(State::WaitingMessage),
            rejection_reason: Cell::new(RejectionReason::InvalidCredentials),
            next_message: RefCell::new(JingleAuthentication::default()),
            process_message_calls: Cell::new(0),
            get_next_message_calls: Cell::new(0),
            on_state_change_after_accepted: RefCell::new(None),
        }
    }

    /// `NotifyStateChangeAfterAccepted()` of the C++ mock: runs the callback.
    fn notify_state_change_after_accepted(&self) {
        let callback = self.on_state_change_after_accepted.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// `MockAuthenticator`. `process_message` resumes at once.
struct FakeAuthenticator {
    base: AuthenticatorBase,
    fake: Rc<FakeState>,
}

impl Authenticator for FakeAuthenticator {
    fn base(&self) -> &AuthenticatorBase {
        &self.base
    }

    fn credentials_type(&self) -> CredentialsType {
        CredentialsType::SharedSecret
    }

    fn implementing_authenticator(&self) -> &dyn Authenticator {
        self
    }

    fn state(&self) -> State {
        self.fake
            .queued_states
            .borrow_mut()
            .pop_front()
            .unwrap_or(self.fake.default_state.get())
    }

    fn started(&self) -> bool {
        true
    }

    fn rejection_reason(&self) -> RejectionReason {
        self.fake.rejection_reason.get()
    }

    fn rejection_details(&self) -> RejectionDetails {
        RejectionDetails::default()
    }

    fn process_message(
        &mut self,
        _message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        self.fake
            .process_message_calls
            .set(self.fake.process_message_calls.get() + 1);
        resume_callback();
    }

    fn get_next_message(&mut self) -> JingleAuthentication {
        self.fake
            .get_next_message_calls
            .set(self.fake.get_next_message_calls.get() + 1);
        self.fake.next_message.borrow().clone()
    }

    fn get_auth_key(&self) -> Vec<u8> {
        Vec::new()
    }

    fn set_state_change_after_accepted_callback(&self, callback: Rc<dyn Fn()>) {
        *self.fake.on_state_change_after_accepted.borrow_mut() = Some(callback);
    }

    fn get_session_policies(&self) -> Option<&SessionPolicies> {
        None
    }
}

struct Fixture {
    fake: Rc<FakeState>,
    validating: ValidatingAuthenticator,
    /// `validate_complete_called_`.
    validate_complete_called: Rc<Cell<bool>>,
    /// `validation_result_`.
    validation_result: Rc<Cell<ValidationResult>>,
}

impl Fixture {
    fn new() -> Self {
        let fake = Rc::new(FakeState::new());
        let validate_complete_called = Rc::new(Cell::new(false));
        let validation_result = Rc::new(Cell::new(ValidationResult::Success));
        let called = Rc::clone(&validate_complete_called);
        let result = Rc::clone(&validation_result);
        let validation_callback: ValidationCallback =
            Rc::new(move |remote_jid: &str, callback: ResultCallback| {
                assert_eq!(remote_jid, REMOTE_TEST_JID);
                called.set(true);
                callback(result.get());
            });
        let authenticator = FakeAuthenticator {
            base: AuthenticatorBase::default(),
            fake: Rc::clone(&fake),
        };
        let validating = ValidatingAuthenticator::new(
            REMOTE_TEST_JID,
            validation_callback,
            Box::new(authenticator),
        );
        Self {
            fake,
            validating,
            validate_complete_called,
            validation_result,
        }
    }

    /// `SendMessageAndWaitForCallback`: processes a message, and checks that the
    /// resume ran.
    fn send_message_and_wait_for_callback(&mut self) {
        let resumed = Rc::new(Cell::new(false));
        let flag = Rc::clone(&resumed);
        self.validating.process_message(
            &JingleAuthentication::default(),
            Box::new(move || flag.set(true)),
        );
        assert!(resumed.get());
    }
}

#[test]
fn valid_connection_single_message() {
    let mut fixture = Fixture::new();
    fixture.fake.default_state.set(State::Accepted);
    fixture.send_message_and_wait_for_callback();
    assert_eq!(fixture.fake.process_message_calls.get(), 1);
    assert!(fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Accepted);
}

#[test]
fn valid_connection_two_messages() {
    let mut fixture = Fixture::new();
    // The first message leaves the authenticator waiting for a second one.
    fixture.fake.default_state.set(State::MessageReady);
    fixture.send_message_and_wait_for_callback();
    assert_eq!(fixture.fake.process_message_calls.get(), 1);
    assert!(!fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::MessageReady);

    // Retrieve the message for the client, which resets the state.
    // The C++ expectation is set after the first message, so the call that
    // `update_state` made is not counted.
    fixture.fake.default_state.set(State::WaitingMessage);
    fixture.fake.get_next_message_calls.set(0);
    let _ = fixture.validating.get_next_message();
    assert_eq!(fixture.fake.get_next_message_calls.get(), 1);
    assert_eq!(fixture.validating.state(), State::WaitingMessage);

    // The second message is accepted.
    fixture.fake.default_state.set(State::Accepted);
    fixture.send_message_and_wait_for_callback();
    assert_eq!(fixture.fake.process_message_calls.get(), 2);
    assert!(fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Accepted);
}

#[test]
fn valid_connection_send_before_accept() {
    // The authenticator sends a message before it moves to ACCEPTED.
    let mut fixture = Fixture::new();
    fixture
        .fake
        .queued_states
        .borrow_mut()
        .extend([State::MessageReady]);
    fixture.fake.default_state.set(State::Accepted);
    let message = JingleAuthentication {
        spake_message: vec![1],
        ..JingleAuthentication::default()
    };
    *fixture.fake.next_message.borrow_mut() = message;
    fixture.send_message_and_wait_for_callback();
    assert!(fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::MessageReady);

    // Retrieve the message, which resets the state.
    let _ = fixture.validating.get_next_message();
    assert_eq!(fixture.validating.state(), State::Accepted);
}

#[test]
fn valid_connection_error_invalid_credentials() {
    let mut fixture = Fixture::new();
    fixture.fake.default_state.set(State::Accepted);
    fixture
        .validation_result
        .set(ValidationResult::ErrorInvalidCredentials);
    fixture.send_message_and_wait_for_callback();
    assert!(fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Rejected);
    assert_eq!(
        fixture.validating.rejection_reason(),
        RejectionReason::InvalidCredentials
    );
}

#[test]
fn valid_connection_error_rejected_by_user() {
    let mut fixture = Fixture::new();
    fixture.fake.default_state.set(State::Accepted);
    fixture
        .validation_result
        .set(ValidationResult::ErrorRejectedByUser);
    fixture.send_message_and_wait_for_callback();
    assert!(fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Rejected);
    assert_eq!(
        fixture.validating.rejection_reason(),
        RejectionReason::RejectedByUser
    );
}

#[test]
fn valid_connection_message_waiting_error_rejected_by_user() {
    let mut fixture = Fixture::new();
    fixture
        .fake
        .queued_states
        .borrow_mut()
        .extend([State::MessageReady]);
    fixture.fake.default_state.set(State::Accepted);
    *fixture.fake.next_message.borrow_mut() = JingleAuthentication {
        spake_message: vec![1],
        ..JingleAuthentication::default()
    };
    fixture
        .validation_result
        .set(ValidationResult::ErrorRejectedByUser);
    fixture.send_message_and_wait_for_callback();
    assert!(fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Rejected);
    assert_eq!(
        fixture.validating.rejection_reason(),
        RejectionReason::RejectedByUser
    );
}

#[test]
fn valid_connection_error_too_many_connections() {
    let mut fixture = Fixture::new();
    fixture.fake.default_state.set(State::Accepted);
    fixture
        .validation_result
        .set(ValidationResult::ErrorTooManyConnections);
    fixture.send_message_and_wait_for_callback();
    assert!(fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Rejected);
    assert_eq!(
        fixture.validating.rejection_reason(),
        RejectionReason::TooManyConnections
    );
}

/// Each of the validation errors maps to its rejection reason, and the other
/// two cases of the C++ switch too.
#[test]
fn validation_errors_map_to_rejection_reasons() {
    let cases = [
        (
            ValidationResult::ErrorInvalidAccount,
            RejectionReason::InvalidAccountId,
        ),
        (
            ValidationResult::ErrorUnauthorizedAccount,
            RejectionReason::UnauthorizedAccount,
        ),
    ];
    for (result, reason) in cases {
        let mut fixture = Fixture::new();
        fixture.fake.default_state.set(State::Accepted);
        fixture.validation_result.set(result);
        fixture.send_message_and_wait_for_callback();
        assert_eq!(fixture.validating.state(), State::Rejected);
        assert_eq!(fixture.validating.rejection_reason(), reason);
    }
}

#[test]
fn invalid_connection_invalid_credentials() {
    let mut fixture = Fixture::new();
    fixture.fake.default_state.set(State::Rejected);
    fixture
        .fake
        .rejection_reason
        .set(RejectionReason::InvalidCredentials);
    // The validation callback is not called for invalid connections.
    fixture.send_message_and_wait_for_callback();
    assert!(!fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Rejected);
    assert_eq!(
        fixture.validating.rejection_reason(),
        RejectionReason::InvalidCredentials
    );
}

#[test]
fn invalid_connection_invalid_account() {
    let mut fixture = Fixture::new();
    fixture.fake.default_state.set(State::Rejected);
    fixture
        .fake
        .rejection_reason
        .set(RejectionReason::InvalidAccountId);
    fixture.send_message_and_wait_for_callback();
    assert!(!fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Rejected);
    assert_eq!(
        fixture.validating.rejection_reason(),
        RejectionReason::InvalidAccountId
    );
}

#[test]
fn invalid_connection_invalid_state() {
    let mut fixture = Fixture::new();
    fixture.fake.default_state.set(State::Rejected);
    fixture
        .fake
        .rejection_reason
        .set(RejectionReason::InvalidState);
    fixture.send_message_and_wait_for_callback();
    assert!(!fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Rejected);
    assert_eq!(
        fixture.validating.rejection_reason(),
        RejectionReason::InvalidState
    );
}

#[test]
fn state_change_after_accepted_propagated() {
    let mut fixture = Fixture::new();
    let notified = Rc::new(Cell::new(0));
    let counter = Rc::clone(&notified);
    fixture
        .validating
        .set_state_change_after_accepted_callback(Rc::new(move || counter.set(counter.get() + 1)));
    fixture.fake.default_state.set(State::Accepted);
    fixture.send_message_and_wait_for_callback();
    assert_eq!(fixture.validating.state(), State::Accepted);

    // The wrapped authenticator is rejected after it was accepted.
    fixture
        .fake
        .queued_states
        .borrow_mut()
        .extend([State::Rejected]);
    fixture
        .fake
        .rejection_reason
        .set(RejectionReason::ReauthzPolicyCheckFailed);
    fixture.fake.notify_state_change_after_accepted();
    assert_eq!(notified.get(), 1);
    assert_eq!(fixture.validating.state(), State::Rejected);
    assert_eq!(
        fixture.validating.rejection_reason(),
        RejectionReason::ReauthzPolicyCheckFailed
    );
}

/// Not in the C++ test: a state change of the wrapped authenticator, which is not
/// accepted at the time, updates the wrapper without a validation.
#[test]
fn state_change_of_wrapped_authenticator_does_not_validate() {
    let mut fixture = Fixture::new();
    fixture.fake.default_state.set(State::Accepted);
    fixture.send_message_and_wait_for_callback();
    assert!(fixture.validate_complete_called.get());
    fixture.validate_complete_called.set(false);
    fixture
        .fake
        .queued_states
        .borrow_mut()
        .extend([State::Rejected]);
    fixture
        .fake
        .rejection_reason
        .set(RejectionReason::InvalidState);
    fixture.fake.notify_state_change_after_accepted();
    assert!(!fixture.validate_complete_called.get());
    assert_eq!(fixture.validating.state(), State::Rejected);
    assert_eq!(
        fixture.validating.rejection_reason(),
        RejectionReason::InvalidState
    );
}
