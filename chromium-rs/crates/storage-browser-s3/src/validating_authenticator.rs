// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/validating_authenticator.h` and `.cc`.
//!
//! The validating authenticator wraps an authenticator. When the wrapped one is
//! accepted, a validation callback decides whether the connection is allowed.
//!
//! The C++ class is a `Authenticator` with a `WeakPtr` to itself. The wrapped
//! authenticator is kept in a `RefCell`, so that its callbacks can reach it, and
//! is taken out of the cell while one of its calls runs, as in
//! `remoting-protocol-s4`. A resume that comes during the call is run after the
//! authenticator is back in the cell.
//!
//! Differences from the C++:
//!
//! - `implementing_authenticator()` returns this authenticator. The C++ returns
//!   the implementing authenticator of the wrapped one. The wrapped one is in
//!   the cell, and a reference cannot be returned out of a `RefCell` without a
//!   guard that the trait does not allow.
//! - `get_session_policies()` copies the policies of the wrapped authenticator
//!   the first time they are present, and returns that copy after that.
//! - The C++ `GetNextMessage` checks whether it was destroyed by the wrapped
//!   authenticator's call. Here `&mut self` makes that impossible.
//! - The state change callback is kept here as well. The callback of
//!   `remoting-host-s9`'s `AuthenticatorBase` is private to that crate, so the
//!   wrapper cannot run it from its own override.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, RejectionDetails, RejectionReason, State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;

/// `ValidatingAuthenticator::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationResult {
    Success,
    ErrorInvalidCredentials,
    ErrorInvalidAccount,
    ErrorRejectedByUser,
    ErrorTooManyConnections,
    ErrorUnauthorizedAccount,
}

/// `ValidatingAuthenticator::ResultCallback`.
pub type ResultCallback = Box<dyn FnOnce(ValidationResult)>;

/// `ValidatingAuthenticator::ValidationCallback`: asks for the validation of the
/// remote JID, and calls the result callback with the result.
pub type ValidationCallback = Rc<dyn Fn(&str, ResultCallback)>;

/// The state that the wrapped authenticator's callbacks reach.
struct Shared {
    /// The base of the wrapper. Its state change callback stays unset, see the
    /// module documentation.
    base: AuthenticatorBase,
    /// `remote_jid_`.
    remote_jid: String,
    /// `validation_callback_`.
    validation_callback: ValidationCallback,
    /// `state_`.
    state: Cell<State>,
    /// `rejection_reason_`.
    rejection_reason: Cell<RejectionReason>,
    /// `rejection_details_`.
    rejection_details: RefCell<RejectionDetails>,
    /// `current_authenticator_`. Empty while a call on it runs.
    current_authenticator: RefCell<Option<Box<dyn Authenticator>>>,
    /// `pending_auth_message_`.
    pending_auth_message: RefCell<Option<JingleAuthentication>>,
    /// The callback of the owner: `set_state_change_after_accepted_callback`.
    on_state_change_after_accepted: RefCell<Option<Rc<dyn Fn()>>>,
}

/// `ValidatingAuthenticator`: an authenticator that validates the connection
/// after the wrapped authenticator accepts it.
pub struct ValidatingAuthenticator {
    shared: Rc<Shared>,
    /// A copy of the session policies, made when they are first present.
    session_policies: OnceCell<Option<SessionPolicies>>,
}

/// Calls `f` on the wrapped authenticator, if it is in the cell. The
/// authenticator is out of the cell while `f` runs, so a call back into this
/// wrapper finds no authenticator and does not borrow the cell twice.
fn with_current<R>(shared: &Shared, f: impl FnOnce(&mut dyn Authenticator) -> R) -> Option<R> {
    let mut child = shared.current_authenticator.borrow_mut().take()?;
    let result = f(child.as_mut());
    *shared.current_authenticator.borrow_mut() = Some(child);
    Some(result)
}

/// Calls `process_message` on the authenticator in `slot`, then runs `resume`.
/// The authenticator is out of the slot during the call. A resume that comes
/// during the call runs after the authenticator is back in the slot. If the slot
/// is empty, `resume` runs at once.
///
/// This is `process_message_in_slot` of `remoting-protocol-s4`, which is
/// `pub(crate)` there, so the function is written again here.
fn process_message_in_slot(
    slot: &RefCell<Option<Box<dyn Authenticator>>>,
    message: &JingleAuthentication,
    resume: Box<dyn FnOnce()>,
) {
    let taken = slot.borrow_mut().take();
    let Some(mut child) = taken else {
        resume();
        return;
    };
    let call = Rc::new(ChildCall {
        resume: RefCell::new(Some(resume)),
        in_call: Cell::new(true),
        resumed_in_call: Cell::new(false),
    });
    let for_child = Rc::clone(&call);
    child.process_message(
        message,
        Box::new(move || {
            if for_child.in_call.get() {
                for_child.resumed_in_call.set(true);
            } else {
                for_child.run_resume();
            }
        }),
    );
    call.in_call.set(false);
    *slot.borrow_mut() = Some(child);
    if call.resumed_in_call.get() {
        call.run_resume();
    }
}

/// The state of one call of [`process_message_in_slot`].
struct ChildCall {
    resume: RefCell<Option<Box<dyn FnOnce()>>>,
    in_call: Cell<bool>,
    resumed_in_call: Cell<bool>,
}

impl ChildCall {
    /// Runs the resume callback, once. The borrow ends before it runs.
    fn run_resume(&self) {
        let resume = self.resume.borrow_mut().take();
        if let Some(resume) = resume {
            resume();
        }
    }
}

/// `UpdateState`: copies the state of the wrapped authenticator, fetches its
/// next message when it has one, and validates the connection when it is
/// accepted. Then `resume` runs, unless the validation is pending.
fn update_state(shared: &Rc<Shared>, resume: Box<dyn FnOnce()>) {
    debug_assert_eq!(shared.state.get(), State::ProcessingMessage);
    // Update the current state before running `resume`.
    let mut state = with_current(shared, |current| current.state()).unwrap_or(State::Rejected);
    shared.state.set(state);
    if state == State::Rejected {
        if let Some((reason, details)) = with_current(shared, |current| {
            (current.rejection_reason(), current.rejection_details())
        }) {
            shared.rejection_reason.set(reason);
            *shared.rejection_details.borrow_mut() = details;
        }
    } else if state == State::MessageReady {
        debug_assert!(shared.pending_auth_message.borrow().is_none());
        if let Some(message) = with_current(shared, |current| current.get_next_message()) {
            // Only pre-fetch the message if it contains data. This keeps the
            // state WAITING_MESSAGE or ACCEPTED when no data is being sent.
            if !message.is_empty() {
                *shared.pending_auth_message.borrow_mut() = Some(message);
            }
        }
        state = with_current(shared, |current| current.state()).unwrap_or(State::Rejected);
        shared.state.set(state);
    }

    if state == State::Accepted {
        shared.state.set(State::ProcessingMessage);
        let weak: Weak<Shared> = Rc::downgrade(shared);
        let validation_callback = Rc::clone(&shared.validation_callback);
        let remote_jid = shared.remote_jid.clone();
        validation_callback(
            &remote_jid,
            Box::new(move |result| {
                if let Some(shared) = weak.upgrade() {
                    on_validate_complete(&shared, resume, result);
                }
            }),
        );
    } else {
        resume();
    }
}

/// `OnValidateComplete`: sets the state from the validation result, and then
/// runs `callback`.
fn on_validate_complete(
    shared: &Rc<Shared>,
    callback: Box<dyn FnOnce()>,
    result: ValidationResult,
) {
    let reason = match result {
        ValidationResult::Success => {
            shared.state.set(State::Accepted);
            callback();
            return;
        }
        ValidationResult::ErrorInvalidCredentials => RejectionReason::InvalidCredentials,
        ValidationResult::ErrorInvalidAccount => RejectionReason::InvalidAccountId,
        ValidationResult::ErrorTooManyConnections => RejectionReason::TooManyConnections,
        ValidationResult::ErrorRejectedByUser => RejectionReason::RejectedByUser,
        ValidationResult::ErrorUnauthorizedAccount => RejectionReason::UnauthorizedAccount,
    };
    shared.rejection_reason.set(reason);
    shared.state.set(State::Rejected);
    *shared.rejection_details.borrow_mut() = RejectionDetails {
        message: "Validation failed.".to_owned(),
        location: None,
    };
    // Clear the pending message, so that the signal strategy generates a new
    // SESSION_REJECT message in response to this state change.
    *shared.pending_auth_message.borrow_mut() = None;
    callback();
}

/// `NotifyStateChangeAfterAccepted`, of the wrapper: copies the state of the
/// wrapped authenticator, then runs the owner's callback.
fn notify_state_change_after_accepted(shared: &Shared) {
    let state = with_current(shared, |current| current.state());
    if let Some(state) = state {
        shared.state.set(state);
        if state == State::Rejected {
            if let Some((reason, details)) = with_current(shared, |current| {
                (current.rejection_reason(), current.rejection_details())
            }) {
                shared.rejection_reason.set(reason);
                *shared.rejection_details.borrow_mut() = details;
            }
        }
    }
    let callback = shared.on_state_change_after_accepted.borrow().clone();
    if let Some(callback) = callback {
        callback();
    }
}

impl ValidatingAuthenticator {
    /// `ValidatingAuthenticator(remote_jid, validation_callback, current)`.
    pub fn new(
        remote_jid: &str,
        validation_callback: ValidationCallback,
        current_authenticator: Box<dyn Authenticator>,
    ) -> Self {
        debug_assert!(!remote_jid.is_empty());
        let shared = Rc::new(Shared {
            base: AuthenticatorBase::default(),
            remote_jid: remote_jid.to_owned(),
            validation_callback,
            state: Cell::new(State::WaitingMessage),
            rejection_reason: Cell::new(RejectionReason::InvalidCredentials),
            rejection_details: RefCell::new(RejectionDetails::default()),
            current_authenticator: RefCell::new(Some(current_authenticator)),
            pending_auth_message: RefCell::new(None),
            on_state_change_after_accepted: RefCell::new(None),
        });
        // `ChainStateChangeAfterAcceptedWithUnderlying(*current_authenticator_)`.
        let weak = Rc::downgrade(&shared);
        let chain: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(shared) = weak.upgrade() {
                notify_state_change_after_accepted(&shared);
            }
        });
        if let Some(current) = shared.current_authenticator.borrow().as_ref() {
            current.set_state_change_after_accepted_callback(chain);
        }
        Self {
            shared,
            session_policies: OnceCell::new(),
        }
    }
}

impl Authenticator for ValidatingAuthenticator {
    fn base(&self) -> &AuthenticatorBase {
        &self.shared.base
    }

    /// `credentials_type()`: the type of the wrapped authenticator. Unknown while
    /// one of its calls runs.
    fn credentials_type(&self) -> CredentialsType {
        with_current(&self.shared, |current| current.credentials_type())
            .unwrap_or(CredentialsType::Unknown)
    }

    /// `implementing_authenticator()`: this authenticator. See the module
    /// documentation.
    fn implementing_authenticator(&self) -> &dyn Authenticator {
        self
    }

    /// `state()`: MESSAGE_READY while a message is pending.
    fn state(&self) -> State {
        if self.shared.pending_auth_message.borrow().is_some() {
            State::MessageReady
        } else {
            self.shared.state.get()
        }
    }

    /// `started()` of the wrapped authenticator. False while one of its calls
    /// runs.
    fn started(&self) -> bool {
        with_current(&self.shared, |current| current.started()).unwrap_or(false)
    }

    fn rejection_reason(&self) -> RejectionReason {
        self.shared.rejection_reason.get()
    }

    fn rejection_details(&self) -> RejectionDetails {
        self.shared.rejection_details.borrow().clone()
    }

    /// `ProcessMessage`: the message goes to the wrapped authenticator, and
    /// `resume_callback` runs after the validation, when there is one.
    fn process_message(
        &mut self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        debug_assert_eq!(self.shared.state.get(), State::WaitingMessage);
        self.shared.state.set(State::ProcessingMessage);
        let weak = Rc::downgrade(&self.shared);
        process_message_in_slot(
            &self.shared.current_authenticator,
            message,
            Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    update_state(&shared, resume_callback);
                }
            }),
        );
    }

    /// `GetNextMessage`: the pending message, or the next message of the wrapped
    /// authenticator.
    fn get_next_message(&mut self) -> JingleAuthentication {
        let pending = self.shared.pending_auth_message.borrow_mut().take();
        if let Some(message) = pending {
            debug_assert!(matches!(
                self.shared.state.get(),
                State::Accepted | State::WaitingMessage
            ));
            self.shared.state.set(
                with_current(&self.shared, |current| current.state()).unwrap_or(State::Rejected),
            );
            return message;
        }
        let result =
            with_current(&self.shared, |current| current.get_next_message()).unwrap_or_default();
        let state =
            with_current(&self.shared, |current| current.state()).unwrap_or(State::Rejected);
        debug_assert!(matches!(state, State::Accepted | State::WaitingMessage));
        self.shared.state.set(state);
        result
    }

    /// `GetAuthKey()` of the wrapped authenticator. Empty while one of its calls
    /// runs.
    fn get_auth_key(&self) -> Vec<u8> {
        with_current(&self.shared, |current| current.get_auth_key()).unwrap_or_default()
    }

    /// `GetSessionPolicies()` of the wrapped authenticator. See the module
    /// documentation for the copy.
    fn get_session_policies(&self) -> Option<&SessionPolicies> {
        if let Some(policies) = self.session_policies.get() {
            return policies.as_ref();
        }
        let policies = with_current(&self.shared, |current| {
            current.get_session_policies().cloned()
        })
        .flatten();
        policies.as_ref()?;
        self.session_policies.get_or_init(|| policies).as_ref()
    }

    /// `set_state_change_after_accepted_callback`: stored here, see the module
    /// documentation.
    fn set_state_change_after_accepted_callback(&self, callback: Rc<dyn Fn()>) {
        *self.shared.on_state_change_after_accepted.borrow_mut() = Some(callback);
    }

    /// `NotifyStateChangeAfterAccepted`.
    fn notify_state_change_after_accepted(&self) {
        notify_state_change_after_accepted(&self.shared);
    }
}

#[cfg(test)]
mod tests;
