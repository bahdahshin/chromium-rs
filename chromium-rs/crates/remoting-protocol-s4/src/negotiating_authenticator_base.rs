// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/negotiating_authenticator_base.h` and `.cc`.
//!
//! The base is a meta-authenticator. A client and a host that support several
//! authentication methods use it to negotiate one of them. It forwards the
//! messages to the authenticator of the method that was chosen, and keeps its
//! own state, which it copies from that authenticator.
//!
//! The C++ base is an abstract class, and the host and client classes derive
//! from it. Here the base is a handle, [`NegotiatingAuthenticatorBase`], that the
//! derived classes hold. The derived classes implement the `Authenticator`
//! trait, and call the methods of the base.
//!
//! The current authenticator is kept in a slot. A call on it takes it out of
//! the slot (see [`process_message_in_slot`]), so that the callbacks of the
//! authenticator can reach the base while it runs. A notification that comes
//! while the authenticator is out of the slot is held until the call finishes.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_base_s1::authentication_method::AuthenticationMethod;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, RejectionDetails, RejectionReason, State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;

use crate::child::process_message_in_slot;

/// `NegotiatingAuthenticatorBase::kSupportedMethodsSeparator`: separates the
/// methods in the `supported-methods` attribute.
pub const SUPPORTED_METHODS_SEPARATOR: char = ',';

/// The state that the handles of one negotiating authenticator share.
struct NegotiatingShared {
    base: AuthenticatorBase,
    /// `methods_`: the methods that this side supports, in its order.
    methods: RefCell<Vec<AuthenticationMethod>>,
    /// `current_method_`.
    current_method: Cell<AuthenticationMethod>,
    /// `current_authenticator_`. Empty while a call on it runs.
    current_authenticator: RefCell<Option<Box<dyn Authenticator>>>,
    /// `state_`.
    state: Cell<State>,
    /// `rejection_reason_`.
    rejection_reason: Cell<RejectionReason>,
    /// `rejection_details_`.
    rejection_details: RefCell<RejectionDetails>,
    /// The session policies of the current authenticator, copied when the state
    /// becomes `Accepted`. The C++ `GetSessionPolicies` returns a pointer into
    /// the authenticator; the trait returns a reference into this object.
    session_policies: OnceCell<Option<SessionPolicies>>,
    /// The callback of the owner: `set_state_change_after_accepted_callback`.
    on_state_change_after_accepted: RefCell<Option<Rc<dyn Fn()>>>,
    /// Whether a call on the current authenticator is running.
    in_call: Cell<bool>,
    /// Whether the current authenticator notified a state change during a call,
    /// which is run when the call finishes.
    notify_pending: Cell<bool>,
}

/// A handle to the state of a negotiating authenticator. Clones share the
/// state.
#[derive(Clone)]
pub struct NegotiatingAuthenticatorBase {
    shared: Rc<NegotiatingShared>,
}

/// A handle that does not keep the state alive. The callbacks of the
/// authenticator hold one, as the C++ callbacks hold a weak pointer.
#[derive(Clone)]
pub struct WeakNegotiatingAuthenticatorBase {
    shared: Weak<NegotiatingShared>,
}

impl WeakNegotiatingAuthenticatorBase {
    /// Returns a handle, if the state is still alive.
    pub fn upgrade(&self) -> Option<NegotiatingAuthenticatorBase> {
        self.shared
            .upgrade()
            .map(|shared| NegotiatingAuthenticatorBase { shared })
    }
}

impl NegotiatingAuthenticatorBase {
    /// `NegotiatingAuthenticatorBase(State initial_state)`.
    pub fn new(initial_state: State) -> Self {
        Self {
            shared: Rc::new(NegotiatingShared {
                base: AuthenticatorBase::default(),
                methods: RefCell::new(Vec::new()),
                current_method: Cell::new(AuthenticationMethod::Invalid),
                current_authenticator: RefCell::new(None),
                state: Cell::new(initial_state),
                rejection_reason: Cell::new(RejectionReason::InvalidCredentials),
                rejection_details: RefCell::new(RejectionDetails::default()),
                session_policies: OnceCell::new(),
                on_state_change_after_accepted: RefCell::new(None),
                in_call: Cell::new(false),
                notify_pending: Cell::new(false),
            }),
        }
    }

    /// Returns a handle that does not keep the state alive.
    pub fn downgrade(&self) -> WeakNegotiatingAuthenticatorBase {
        WeakNegotiatingAuthenticatorBase {
            shared: Rc::downgrade(&self.shared),
        }
    }

    /// The shared data of the `Authenticator` trait.
    pub fn base(&self) -> &AuthenticatorBase {
        &self.shared.base
    }

    /// `credentials_type`: the type of the current authenticator. `Unknown`
    /// when there is none. Also `Unknown` while the current authenticator runs a
    /// call, since it is then out of the slot.
    pub fn credentials_type(&self) -> CredentialsType {
        self.shared
            .current_authenticator
            .borrow()
            .as_ref()
            .map_or(CredentialsType::Unknown, |authenticator| {
                authenticator.credentials_type()
            })
    }

    /// `state`.
    pub fn state(&self) -> State {
        self.shared.state.get()
    }

    /// `started`: whether the current authenticator has started. False when
    /// there is none, or while it runs a call.
    pub fn started(&self) -> bool {
        self.shared
            .current_authenticator
            .borrow()
            .as_ref()
            .is_some_and(|authenticator| authenticator.started())
    }

    /// `rejection_reason`.
    pub fn rejection_reason(&self) -> RejectionReason {
        self.shared.rejection_reason.get()
    }

    /// `rejection_details`.
    pub fn rejection_details(&self) -> RejectionDetails {
        self.shared.rejection_details.borrow().clone()
    }

    /// `GetAuthKey`: the key of the current authenticator. Can be called only in
    /// the accepted state.
    pub fn auth_key(&self) -> Vec<u8> {
        debug_assert_eq!(self.state(), State::Accepted);
        self.shared
            .current_authenticator
            .borrow()
            .as_ref()
            .map_or_else(Vec::new, |authenticator| authenticator.get_auth_key())
    }

    /// `GetSessionPolicies`. Returns the policies that were copied when the
    /// state became `Accepted`, and `None` before that.
    pub fn session_policies(&self) -> Option<&SessionPolicies> {
        self.shared.session_policies.get().and_then(Option::as_ref)
    }

    /// `AddMethod`.
    pub fn add_method(&self, method: AuthenticationMethod) {
        debug_assert!(method != AuthenticationMethod::Invalid);
        self.shared.methods.borrow_mut().push(method);
    }

    /// Sets `methods_`, as the host constructor does.
    pub fn set_methods(&self, methods: Vec<AuthenticationMethod>) {
        *self.shared.methods.borrow_mut() = methods;
    }

    /// `methods_`.
    pub fn methods(&self) -> Vec<AuthenticationMethod> {
        self.shared.methods.borrow().clone()
    }

    /// `current_method_`.
    pub fn current_method(&self) -> AuthenticationMethod {
        self.shared.current_method.get()
    }

    /// Sets `current_method_`.
    pub fn set_current_method(&self, method: AuthenticationMethod) {
        self.shared.current_method.set(method);
    }

    /// Sets `state_`.
    pub fn set_state(&self, state: State) {
        self.shared.state.set(state);
    }

    /// Sets `state_` to rejected, with the reason and the details.
    pub fn reject(&self, reason: RejectionReason, details: RejectionDetails) {
        self.shared.state.set(State::Rejected);
        self.shared.rejection_reason.set(reason);
        *self.shared.rejection_details.borrow_mut() = details;
    }

    /// Replaces `current_authenticator_`.
    pub fn set_current_authenticator(&self, authenticator: Option<Box<dyn Authenticator>>) {
        *self.shared.current_authenticator.borrow_mut() = authenticator;
    }

    /// Sets the callback that the owner gets when the state changes after the
    /// session is accepted.
    pub fn set_state_change_after_accepted_callback(&self, callback: Rc<dyn Fn()>) {
        *self.shared.on_state_change_after_accepted.borrow_mut() = Some(callback);
    }

    /// Makes every notification of the current authenticator also notify this
    /// base. This is `ChainStateChangeAfterAcceptedWithUnderlying`.
    pub fn chain_to_current_authenticator(&self) {
        let slot = self.shared.current_authenticator.borrow();
        let Some(authenticator) = slot.as_ref() else {
            return;
        };
        let weak = self.downgrade();
        authenticator.set_state_change_after_accepted_callback(Rc::new(move || {
            if let Some(base) = weak.upgrade() {
                base.notify_state_change_after_accepted();
            }
        }));
    }

    /// `ProcessMessageInternal`: passes `message` to the current authenticator,
    /// if it is waiting for a message. Then `resume` runs after the state is
    /// updated. A message that is not wanted is discarded.
    pub fn process_message_internal(
        &self,
        message: &JingleAuthentication,
        resume: Box<dyn FnOnce()>,
    ) {
        debug_assert_eq!(self.state(), State::ProcessingMessage);
        let waiting = self
            .shared
            .current_authenticator
            .borrow()
            .as_ref()
            .is_some_and(|authenticator| authenticator.state() == State::WaitingMessage);
        if !waiting {
            // Otherwise, just discard the message.
            self.update_state(resume);
            return;
        }
        // The authenticator is waiting for the message, so the message goes to it.
        self.shared.in_call.set(true);
        let weak = self.downgrade();
        process_message_in_slot(
            &self.shared.current_authenticator,
            message,
            Box::new(move || {
                // The C++ binds UpdateState to a weak pointer, so it does not
                // run once the base is destroyed.
                if let Some(base) = weak.upgrade() {
                    base.update_state(resume);
                }
            }),
        );
        self.shared.in_call.set(false);
        self.run_pending_notification();
    }

    /// `UpdateState`: copies the state of the current authenticator, then runs
    /// `resume`.
    pub fn update_state(&self, resume: Box<dyn FnOnce()>) {
        debug_assert_eq!(self.state(), State::ProcessingMessage);
        self.copy_state_from_current();
        self.run_pending_notification();
        resume();
    }

    /// `GetNextMessageInternal`: gets the next message of the current
    /// authenticator, if it has one, and sets its `method` to the current
    /// method.
    pub fn get_next_message_internal(&self) -> JingleAuthentication {
        debug_assert_eq!(self.state(), State::MessageReady);
        debug_assert!(self.current_method() != AuthenticationMethod::Invalid);
        let mut result = JingleAuthentication::default();
        // The authenticator is out of its slot while it runs, so that its
        // callbacks can reach this base.
        let taken = self.shared.current_authenticator.borrow_mut().take();
        if let Some(mut authenticator) = taken {
            self.shared.in_call.set(true);
            if authenticator.state() == State::MessageReady {
                result = authenticator.get_next_message();
            }
            *self.shared.current_authenticator.borrow_mut() = Some(authenticator);
            self.shared.in_call.set(false);
        }
        // `state_` may be `MessageReady` if the underlying authenticator has
        // several messages to send.
        self.copy_state_from_current();
        self.run_pending_notification();
        if !result.is_empty() {
            result.method = Some(self.current_method());
        }
        result
    }

    /// `NotifyStateChangeAfterAccepted`: copies the state of the current
    /// authenticator, then runs the owner's callback.
    pub fn notify_state_change_after_accepted(&self) {
        if self.shared.in_call.get() {
            // The authenticator is out of its slot. Its state is copied when
            // the call finishes.
            self.shared.notify_pending.set(true);
            return;
        }
        self.copy_state_from_current();
        self.run_owner_callback();
    }

    /// Copies the state, the rejection and the session policies from the
    /// current authenticator. Nothing is copied while it is out of its slot.
    fn copy_state_from_current(&self) {
        let slot = self.shared.current_authenticator.borrow();
        let Some(authenticator) = slot.as_ref() else {
            return;
        };
        let state = authenticator.state();
        self.shared.state.set(state);
        match state {
            State::Rejected => {
                self.shared
                    .rejection_reason
                    .set(authenticator.rejection_reason());
                *self.shared.rejection_details.borrow_mut() = authenticator.rejection_details();
            }
            State::Accepted => {
                // Set once, when the state first becomes accepted.
                let _ = self
                    .shared
                    .session_policies
                    .set(authenticator.get_session_policies().cloned());
            }
            _ => {}
        }
    }

    /// Runs the owner's notification that was held during a call.
    fn run_pending_notification(&self) {
        if self.shared.in_call.get() || !self.shared.notify_pending.get() {
            return;
        }
        self.shared.notify_pending.set(false);
        self.copy_state_from_current();
        self.run_owner_callback();
    }

    /// Runs the owner's callback, if there is one. The borrow ends first, since
    /// the callback may set another one.
    fn run_owner_callback(&self) {
        let callback = self.shared.on_state_change_after_accepted.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }
}
