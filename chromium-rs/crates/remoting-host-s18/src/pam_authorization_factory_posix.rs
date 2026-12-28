// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/pam_authorization_factory_posix.{h,cc}`.
//!
//! [`PamAuthorizationFactory`] wraps an authenticator factory. The authenticators
//! it makes check, once the underlying authenticator has accepted the client,
//! that the local user is allowed to log in through PAM. A failed check rejects
//! the connection.
//!
//! The C++ `IsLocalLoginAllowed()` calls PAM through `pam_utils`, and PAM itself
//! is in no crate. The check is therefore passed in as a function, through
//! [`PamAuthorizationFactory::new`].
//!
//! The C++ wrapper calls the underlying authenticator through a `WeakPtr`, since
//! the underlying call can destroy the wrapper. In Rust the wrapper cannot be
//! dropped while one of its methods runs, so no such check is needed. The
//! underlying authenticator sits in a slot while it runs, as in
//! `process_message_in_slot` of `remoting-protocol-s4`, and this port copies that
//! pattern.
//!
//! While the underlying authenticator is in its slot, the methods that read it
//! give the state of a processing message, or a default value.
//!
//! `get_session_policies()` returns a reference, which cannot come out of the
//! slot. The policies are copied when the local login is checked, after the
//! underlying authenticator accepted the client.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_base_s1::username::get_username;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, AuthenticatorFactory, RejectionDetails, RejectionReason,
    State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;

/// The result of the local login check: `NOT_CHECKED`, `ALLOWED` or
/// `DISALLOWED` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalLoginStatus {
    NotChecked,
    Allowed,
    Disallowed,
}

/// The state that the authenticator and its callbacks share.
struct Shared {
    /// `underlying_`. Taken out while the underlying authenticator runs.
    underlying: RefCell<Option<Box<dyn Authenticator>>>,
    /// `local_login_status_`.
    local_login_status: Cell<LocalLoginStatus>,
    /// The session policies of the underlying authenticator, copied when the
    /// local login is checked. `None` inside means there are no policies.
    session_policies: OnceCell<Option<SessionPolicies>>,
    /// The callback set by the owner, for the state change after accepted.
    state_change_callback: RefCell<Option<Rc<dyn Fn()>>>,
    /// `IsLocalLoginAllowed(username)`.
    is_local_login_allowed: Rc<dyn Fn(&str) -> bool>,
}

/// Holds the call that is running on the child, as `ChildCall` in
/// `remoting-protocol-s4`.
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

/// Calls `process_message` on the authenticator in `slot`, then runs `resume`.
/// The authenticator is out of the slot during the call. A resume that comes
/// during the call runs after the authenticator is back in the slot. If the slot
/// is empty, `resume` runs at once.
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

impl Shared {
    /// `MaybeCheckLocalLogin()`: checks the local login once the underlying
    /// authenticator has accepted the client.
    fn maybe_check_local_login(&self) {
        if self.local_login_status.get() != LocalLoginStatus::NotChecked {
            return;
        }
        let slot = self.underlying.borrow();
        let Some(underlying) = slot.as_ref() else {
            return;
        };
        if underlying.state() != State::Accepted {
            return;
        }
        // The policies are copied here, since the slot cannot lend a reference.
        self.session_policies
            .get_or_init(|| underlying.get_session_policies().cloned());
        let username = get_username();
        if username.is_empty() {
            // The C++ logs "Failed to get username." here.
            self.local_login_status.set(LocalLoginStatus::Disallowed);
            return;
        }
        let allowed = (self.is_local_login_allowed)(&username);
        self.local_login_status.set(if allowed {
            LocalLoginStatus::Allowed
        } else {
            LocalLoginStatus::Disallowed
        });
    }

    /// `NotifyStateChangeAfterAccepted()`: runs the callback of the owner.
    fn notify_state_change_after_accepted(&self) {
        let callback = self.state_change_callback.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// `PamAuthorizer`: the authenticator that checks the local login.
pub struct PamAuthorizer {
    shared: Rc<Shared>,
    base: AuthenticatorBase,
}

impl PamAuthorizer {
    /// The constructor. Chains the state change callback of `underlying` to this
    /// authenticator.
    fn new(
        underlying: Box<dyn Authenticator>,
        is_local_login_allowed: Rc<dyn Fn(&str) -> bool>,
    ) -> Self {
        let shared = Rc::new(Shared {
            underlying: RefCell::new(Some(underlying)),
            local_login_status: Cell::new(LocalLoginStatus::NotChecked),
            session_policies: OnceCell::new(),
            state_change_callback: RefCell::new(None),
            is_local_login_allowed,
        });
        let weak: Weak<Shared> = Rc::downgrade(&shared);
        if let Some(underlying) = shared.underlying.borrow().as_ref() {
            underlying.set_state_change_after_accepted_callback(Rc::new(move || {
                if let Some(shared) = weak.upgrade() {
                    shared.notify_state_change_after_accepted();
                }
            }));
        }
        Self {
            shared,
            base: AuthenticatorBase::default(),
        }
    }

    /// Calls `f` on the underlying authenticator, if it is in its slot.
    fn with_underlying<R>(&self, f: impl FnOnce(&dyn Authenticator) -> R) -> Option<R> {
        self.shared.underlying.borrow().as_deref().map(f)
    }
}

impl Authenticator for PamAuthorizer {
    fn base(&self) -> &AuthenticatorBase {
        &self.base
    }

    fn credentials_type(&self) -> CredentialsType {
        self.with_underlying(|underlying| underlying.credentials_type())
            .unwrap_or(CredentialsType::Unknown)
    }

    fn implementing_authenticator(&self) -> &dyn Authenticator {
        self
    }

    fn state(&self) -> State {
        if self.shared.local_login_status.get() == LocalLoginStatus::Disallowed {
            return State::Rejected;
        }
        self.with_underlying(|underlying| underlying.state())
            .unwrap_or(State::ProcessingMessage)
    }

    fn started(&self) -> bool {
        // An authenticator whose message is processed has been started.
        self.with_underlying(|underlying| underlying.started())
            .unwrap_or(true)
    }

    fn rejection_reason(&self) -> RejectionReason {
        if self.shared.local_login_status.get() == LocalLoginStatus::Disallowed {
            return RejectionReason::InvalidCredentials;
        }
        self.with_underlying(|underlying| underlying.rejection_reason())
            .unwrap_or(RejectionReason::UnexpectedError)
    }

    fn rejection_details(&self) -> RejectionDetails {
        if self.shared.local_login_status.get() == LocalLoginStatus::Disallowed {
            return RejectionDetails::new(
                "Local login check failed.",
                remoting_base_s1::from_here!(),
            );
        }
        self.with_underlying(|underlying| underlying.rejection_details())
            .unwrap_or_default()
    }

    /// `ProcessMessage()`: the underlying authenticator processes the message.
    /// The local login is checked before `resume_callback` runs, as in C++.
    fn process_message(
        &mut self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        let weak = Rc::downgrade(&self.shared);
        process_message_in_slot(
            &self.shared.underlying,
            message,
            Box::new(move || {
                // The C++ runs nothing when the wrapper is gone.
                let Some(shared) = weak.upgrade() else {
                    return;
                };
                shared.maybe_check_local_login();
                resume_callback();
            }),
        );
    }

    /// `GetNextMessage()`: the underlying authenticator makes the message. The
    /// local login is checked afterwards, since the state may have become accepted.
    fn get_next_message(&mut self) -> JingleAuthentication {
        let taken = self.shared.underlying.borrow_mut().take();
        let result = match taken {
            Some(mut underlying) => {
                let result = underlying.get_next_message();
                *self.shared.underlying.borrow_mut() = Some(underlying);
                result
            }
            None => JingleAuthentication::default(),
        };
        self.shared.maybe_check_local_login();
        result
    }

    fn get_auth_key(&self) -> Vec<u8> {
        self.with_underlying(|underlying| underlying.get_auth_key())
            .unwrap_or_default()
    }

    fn get_session_policies(&self) -> Option<&SessionPolicies> {
        self.shared.session_policies.get().and_then(Option::as_ref)
    }

    fn set_state_change_after_accepted_callback(
        &self,
        on_state_change_after_accepted: Rc<dyn Fn()>,
    ) {
        *self.shared.state_change_callback.borrow_mut() = Some(on_state_change_after_accepted);
    }

    fn notify_state_change_after_accepted(&self) {
        self.shared.notify_state_change_after_accepted();
    }
}

/// `PamAuthorizationFactory`.
pub struct PamAuthorizationFactory {
    /// `underlying_`.
    underlying: Box<dyn AuthenticatorFactory>,
    /// `IsLocalLoginAllowed`.
    is_local_login_allowed: Rc<dyn Fn(&str) -> bool>,
}

impl PamAuthorizationFactory {
    /// The constructor. `is_local_login_allowed` is the PAM check of the username.
    pub fn new(
        underlying: Box<dyn AuthenticatorFactory>,
        is_local_login_allowed: Rc<dyn Fn(&str) -> bool>,
    ) -> Self {
        Self {
            underlying,
            is_local_login_allowed,
        }
    }
}

impl AuthenticatorFactory for PamAuthorizationFactory {
    /// `CreateAuthenticator()`. If the underlying factory returns `None`, the
    /// result is `None` too, and no wrapper is made.
    fn create_authenticator(
        &mut self,
        local_jid: &str,
        remote_jid: &str,
    ) -> Option<Box<dyn Authenticator>> {
        let underlying = self
            .underlying
            .create_authenticator(local_jid, remote_jid)?;
        Some(Box::new(PamAuthorizer::new(
            underlying,
            self.is_local_login_allowed.clone(),
        )))
    }

    /// `Clone()`.
    fn clone_factory(&self) -> Box<dyn AuthenticatorFactory> {
        Box::new(PamAuthorizationFactory {
            underlying: self.underlying.clone_factory(),
            is_local_login_allowed: self.is_local_login_allowed.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
    use remoting_base_s1::session_policies::SessionPolicies;
    use remoting_host_s9::protocol::authenticator::{
        Authenticator, AuthenticatorBase, AuthenticatorFactory, RejectionDetails, RejectionReason,
        State,
    };
    use remoting_protocol_s1::credentials_type::CredentialsType;

    use super::PamAuthorizationFactory;

    /// An underlying authenticator that accepts the client when it processes a
    /// message or when it makes the next message.
    struct AcceptingAuthenticator {
        base: AuthenticatorBase,
        state: Cell<State>,
    }

    impl Authenticator for AcceptingAuthenticator {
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
            self.state.get()
        }

        fn started(&self) -> bool {
            true
        }

        fn rejection_reason(&self) -> RejectionReason {
            RejectionReason::InvalidCredentials
        }

        fn rejection_details(&self) -> RejectionDetails {
            RejectionDetails::default()
        }

        fn process_message(
            &mut self,
            _message: &JingleAuthentication,
            resume_callback: Box<dyn FnOnce()>,
        ) {
            self.state.set(State::Accepted);
            self.notify_state_change_after_accepted();
            resume_callback();
        }

        fn get_next_message(&mut self) -> JingleAuthentication {
            self.state.set(State::Accepted);
            JingleAuthentication::default()
        }

        fn get_auth_key(&self) -> Vec<u8> {
            vec![1, 2, 3]
        }

        fn get_session_policies(&self) -> Option<&SessionPolicies> {
            None
        }
    }

    /// A factory that makes one accepting authenticator.
    struct AcceptingFactory;

    impl AuthenticatorFactory for AcceptingFactory {
        fn create_authenticator(
            &mut self,
            _local_jid: &str,
            _remote_jid: &str,
        ) -> Option<Box<dyn Authenticator>> {
            Some(Box::new(AcceptingAuthenticator {
                base: AuthenticatorBase::default(),
                state: Cell::new(State::WaitingMessage),
            }))
        }

        fn clone_factory(&self) -> Box<dyn AuthenticatorFactory> {
            Box::new(AcceptingFactory)
        }
    }

    fn factory(local_login_allowed: bool) -> PamAuthorizationFactory {
        PamAuthorizationFactory::new(
            Box::new(AcceptingFactory),
            Rc::new(move |_| local_login_allowed),
        )
    }

    #[test]
    fn local_login_disallowed_rejects_the_accepted_client() {
        let mut factory = factory(false);
        let mut authenticator = factory
            .create_authenticator("local", "remote")
            .unwrap_or_else(|| panic!("an authenticator"));
        authenticator.process_message(&JingleAuthentication::default(), Box::new(|| {}));

        assert_eq!(authenticator.state(), State::Rejected);
        assert_eq!(
            authenticator.rejection_reason(),
            RejectionReason::InvalidCredentials
        );
        assert_eq!(
            authenticator.rejection_details().message,
            "Local login check failed."
        );
    }

    #[test]
    fn local_login_allowed_keeps_the_accepted_state() {
        let mut factory = factory(true);
        let mut authenticator = factory
            .create_authenticator("local", "remote")
            .unwrap_or_else(|| panic!("an authenticator"));
        authenticator.process_message(&JingleAuthentication::default(), Box::new(|| {}));

        assert_eq!(authenticator.state(), State::Accepted);
        assert!(authenticator.rejection_details().is_null());
        assert_eq!(authenticator.get_auth_key(), vec![1, 2, 3]);
    }

    #[test]
    fn resume_runs_after_the_local_login_check() {
        let order = Rc::new(RefCell::new(Vec::<&'static str>::new()));
        let order_in_check = order.clone();
        let check: Rc<dyn Fn(&str) -> bool> = Rc::new(move |_| {
            order_in_check.borrow_mut().push("check");
            false
        });
        let mut factory = PamAuthorizationFactory::new(Box::new(AcceptingFactory), check);
        let mut authenticator = factory
            .create_authenticator("local", "remote")
            .unwrap_or_else(|| panic!("an authenticator"));
        let order_in_resume = order.clone();
        authenticator.process_message(
            &JingleAuthentication::default(),
            Box::new(move || order_in_resume.borrow_mut().push("resume")),
        );
        assert_eq!(*order.borrow(), vec!["check", "resume"]);
    }

    #[test]
    fn get_next_message_checks_the_local_login_once_accepted() {
        let mut factory = factory(false);
        let mut authenticator = factory
            .create_authenticator("local", "remote")
            .unwrap_or_else(|| panic!("an authenticator"));
        authenticator.get_next_message();

        assert_eq!(authenticator.state(), State::Rejected);
        assert_eq!(
            authenticator.rejection_reason(),
            RejectionReason::InvalidCredentials
        );
    }

    #[test]
    fn clone_keeps_the_local_login_check() {
        let factory = factory(false);
        let mut clone = factory.clone_factory();
        let mut authenticator = clone
            .create_authenticator("local", "remote")
            .unwrap_or_else(|| panic!("an authenticator"));
        authenticator.get_next_message();

        assert_eq!(authenticator.state(), State::Rejected);
    }

    /// The handle to the wrapper that its owner keeps.
    type Owner = Rc<RefCell<Box<dyn Authenticator>>>;

    /// A factory that makes the one authenticator it was given.
    struct OneShotFactory(RefCell<Option<Box<dyn Authenticator>>>);

    impl AuthenticatorFactory for OneShotFactory {
        fn create_authenticator(
            &mut self,
            _local_jid: &str,
            _remote_jid: &str,
        ) -> Option<Box<dyn Authenticator>> {
            self.0.borrow_mut().take()
        }

        fn clone_factory(&self) -> Box<dyn AuthenticatorFactory> {
            Box::new(OneShotFactory(RefCell::new(None)))
        }
    }

    /// An underlying authenticator that drops the owner's copy of the wrapper
    /// during `get_next_message()` and `process_message()`. The caller keeps its
    /// own copy during the call, as it must in safe Rust.
    struct DroppingAuthenticator {
        base: AuthenticatorBase,
        state: Cell<State>,
        owner: Rc<RefCell<Option<Owner>>>,
    }

    impl DroppingAuthenticator {
        fn drop_owner_copy(&self) {
            let copy = self.owner.borrow_mut().take();
            drop(copy);
        }
    }

    impl Authenticator for DroppingAuthenticator {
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
            self.state.get()
        }

        fn started(&self) -> bool {
            true
        }

        fn rejection_reason(&self) -> RejectionReason {
            RejectionReason::InvalidCredentials
        }

        fn rejection_details(&self) -> RejectionDetails {
            RejectionDetails::default()
        }

        fn process_message(
            &mut self,
            _message: &JingleAuthentication,
            resume_callback: Box<dyn FnOnce()>,
        ) {
            self.drop_owner_copy();
            self.state.set(State::Accepted);
            self.notify_state_change_after_accepted();
            resume_callback();
        }

        fn get_next_message(&mut self) -> JingleAuthentication {
            self.drop_owner_copy();
            self.state.set(State::Accepted);
            JingleAuthentication::default()
        }

        fn get_auth_key(&self) -> Vec<u8> {
            vec![1, 2, 3]
        }

        fn get_session_policies(&self) -> Option<&SessionPolicies> {
            None
        }
    }

    /// Makes a wrapper around a `DroppingAuthenticator`, which drops the copy
    /// that `owner` holds during its calls.
    fn dropping_wrapper(owner: &Rc<RefCell<Option<Owner>>>, local_login_allowed: bool) -> Owner {
        let underlying: Box<dyn Authenticator> = Box::new(DroppingAuthenticator {
            base: AuthenticatorBase::default(),
            state: Cell::new(State::WaitingMessage),
            owner: owner.clone(),
        });
        let mut factory = PamAuthorizationFactory::new(
            Box::new(OneShotFactory(RefCell::new(Some(underlying)))),
            Rc::new(move |_| local_login_allowed),
        );
        Rc::new(RefCell::new(
            factory
                .create_authenticator("local", "remote")
                .unwrap_or_else(|| panic!("an authenticator")),
        ))
    }

    #[test]
    fn get_next_message_survives_the_owner_dropping_its_copy_during_the_call() {
        let owner: Rc<RefCell<Option<Owner>>> = Rc::new(RefCell::new(None));
        let wrapper = dropping_wrapper(&owner, true);
        *owner.borrow_mut() = Some(wrapper.clone());
        // The caller keeps its own copy during the call.
        let caller = wrapper;

        caller.borrow_mut().get_next_message();

        assert!(owner.borrow().is_none());
        assert_eq!(caller.borrow().state(), State::Accepted);
    }

    #[test]
    fn process_message_survives_the_owner_dropping_its_copy_during_the_call() {
        let owner: Rc<RefCell<Option<Owner>>> = Rc::new(RefCell::new(None));
        let caller = dropping_wrapper(&owner, true);
        // Advance to the waiting state, while the owner has no copy to drop.
        caller.borrow_mut().get_next_message();
        *owner.borrow_mut() = Some(caller.clone());

        let resumed = Rc::new(Cell::new(false));
        let resumed_in_call = resumed.clone();
        caller.borrow_mut().process_message(
            &JingleAuthentication::default(),
            Box::new(move || resumed_in_call.set(true)),
        );

        assert!(owner.borrow().is_none());
        assert!(resumed.get());
        assert_eq!(caller.borrow().state(), State::Accepted);
    }
}
