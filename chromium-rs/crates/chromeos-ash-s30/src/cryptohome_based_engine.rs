// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/engines/cryptohome_based_engine.{h,cc}`.
//!
//! [`CryptohomeBasedEngine`] is the common base of the auth factors that live
//! in cryptohome. The C++ class is an `AuthFactorEngine` and a
//! `CryptohomeCore::Client`, and it is abstract: a subclass provides
//! `LookUpFactor` and the rest of the `AuthFactorEngine` interface. Here the
//! subclass gives the look-up as a [`LookUpFactor`], and calls the methods of
//! this type for the shared part.
//!
//! The C++ `this` that the core calls back is a [`CryptohomeCoreClient`]
//! adapter. It holds the engine state only by a `Weak`, so a call after the
//! engine was dropped does nothing, as the C++ `WeakPtr` does.
//!
//! No borrow of the engine state is held while the core or an observer runs,
//! because either may call back into the engine.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s10::common_types::{
    AshAuthFactor, AuthAttemptVector, AuthProofToken, AuthPurpose,
};
use chromeos_ash_s13::auth_factor_engine::{
    CleanupCallback, CommonInitCallback, FactorEngineObserver, ShutdownCallback, UsageAllowed,
};
use chromeos_ash_s16::user_context::UserContext;
use chromeos_ash_s2::auth_factor::AuthFactorRef;
use chromeos_ash_s26::cryptohome_core::{CryptohomeCore, CryptohomeCoreClient};
use components_user_manager_s1::account_id::AccountId;

/// The look-up of the factor in the user's context: `LookUpFactor`, which a
/// subclass provides.
pub trait LookUpFactor {
    /// Returns the cryptohome key reference of the factor, when the user has
    /// the factor.
    fn look_up_factor(&self, context: &UserContext) -> Option<AuthFactorRef>;
}

/// The state of the engine. It is changed only by short borrows.
struct State<C: CryptohomeCore + 'static> {
    /// `core_`: the core, which the engine does not own.
    core: Rc<RefCell<C>>,
    look_up: Rc<dyn LookUpFactor>,
    factor: AshAuthFactor,
    /// `observer_`: `None` after `StopAuthFlow`.
    observer: Option<Rc<dyn FactorEngineObserver>>,
    usage_allowed: UsageAllowed,
    shutdown_callback: Option<ShutdownCallback>,
    key_ref: Option<AuthFactorRef>,
    /// `true` while [`CryptohomeBasedEngine::start_auth_flow`] runs the core.
    /// The core is borrowed mutably then, so a session start that the core
    /// reports at once waits for the end of that call.
    starting_auth_flow: bool,
    /// A session start was reported while `starting_auth_flow` was set.
    session_start_pending: bool,
}

/// `CryptohomeBasedEngine`.
pub struct CryptohomeBasedEngine<C: CryptohomeCore + 'static> {
    state: Rc<RefCell<State<C>>>,
}

/// The `CryptohomeCore::Client` of the engine. The core calls it.
struct ClientAdapter<C: CryptohomeCore + 'static> {
    state: Weak<RefCell<State<C>>>,
}

impl<C: CryptohomeCore + 'static> ClientAdapter<C> {
    /// `OnCryptohomeAuthSessionStarted`: looks the factor up in the current
    /// context, and tells the observer whether it is there.
    fn on_session_started(&self) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let (look_up, core, factor) = {
            let mut state_ref = state.borrow_mut();
            if state_ref.starting_auth_flow {
                // The core is still borrowed mutably by `start_auth_flow`:
                // the look-up runs when that call has returned.
                state_ref.session_start_pending = true;
                return;
            }
            (
                state_ref.look_up.clone(),
                state_ref.core.clone(),
                state_ref.factor,
            )
        };
        let key_ref = {
            let core = core.borrow();
            let Some(context) = core.current_context() else {
                panic!("there is no current user context after the auth session started");
            };
            look_up.look_up_factor(context)
        };
        let present = key_ref.is_some();
        let observer = {
            let mut state = state.borrow_mut();
            state.key_ref = key_ref;
            state.observer.clone()
        };
        let Some(observer) = observer else {
            panic!("the observer of the engine is not set");
        };
        observer.on_factor_presence_checked(factor, present);
    }

    /// `OnAuthSessionStartFailure`: a critical error for the observer.
    fn on_session_start_failure(&self) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let (observer, factor) = {
            let state = state.borrow();
            (state.observer.clone(), state.factor)
        };
        let Some(observer) = observer else {
            panic!("the observer of the engine is not set");
        };
        observer.on_critical_error(factor);
    }

    /// `OnCryptohomeAuthSessionFinished`: runs the shutdown callback.
    ///
    /// # Panics
    ///
    /// Panics when there is no shutdown callback, as the C++ `CHECK` does.
    fn on_session_finished(&self) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let (callback, factor) = {
            let mut state = state.borrow_mut();
            (state.shutdown_callback.take(), state.factor)
        };
        let Some(callback) = callback else {
            panic!("the auth session finished without a shutdown callback");
        };
        callback(factor);
    }
}

impl<C: CryptohomeCore + 'static> CryptohomeCoreClient for ClientAdapter<C> {
    fn on_cryptohome_auth_session_started(&mut self) {
        self.on_session_started();
    }

    fn on_auth_session_start_failure(&mut self) {
        self.on_session_start_failure();
    }

    /// `CryptohomeBasedEngine` does not handle factor updates. The C++ class
    /// does not override `OnAuthFactorUpdate`, so the default does nothing.
    fn on_auth_factor_update(&mut self, _factor: AuthFactorRef) {}

    fn on_cryptohome_auth_session_finished(&mut self) {
        self.on_session_finished();
    }
}

impl<C: CryptohomeCore + 'static> CryptohomeBasedEngine<C> {
    /// The constructor: `core` is the cryptohome core, which must outlive the
    /// engine, and `look_up` finds the factor.
    pub fn new(core: Rc<RefCell<C>>, factor: AshAuthFactor, look_up: Rc<dyn LookUpFactor>) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                core,
                look_up,
                factor,
                observer: None,
                usage_allowed: UsageAllowed::Disabled,
                shutdown_callback: None,
                key_ref: None,
                starting_auth_flow: false,
                session_start_pending: false,
            })),
        }
    }

    /// `GetFactor`.
    pub fn get_factor(&self) -> AshAuthFactor {
        self.state.borrow().factor
    }

    /// `InitializeCommon`: waits for the service, then runs `callback`.
    pub fn initialize_common(&self, callback: CommonInitCallback) {
        let core = self.state.borrow().core.clone();
        let weak = Rc::downgrade(&self.state);
        core.borrow_mut()
            .wait_for_service(Box::new(move |service_available| {
                if let Some(state) = weak.upgrade() {
                    on_cryptohome_ready(&state, callback, service_available);
                }
            }));
    }

    /// `ShutdownCommon`: runs `callback` at once.
    pub fn shutdown_common(&self, callback: ShutdownCallback) {
        let factor = self.get_factor();
        callback(factor);
    }

    /// `StartAuthFlow`: starts the auth session of `account`. The observer
    /// gets the presence of the factor.
    ///
    /// If the core reports the started session before `start_auth_session`
    /// returns, the look-up runs when that call has returned, because the core
    /// is still borrowed mutably until then. The observer is told in both
    /// cases before this method returns.
    pub fn start_auth_flow(
        &self,
        account: &AccountId,
        purpose: AuthPurpose,
        observer: Rc<dyn FactorEngineObserver>,
    ) {
        let core = {
            let mut state = self.state.borrow_mut();
            state.observer = Some(observer);
            state.usage_allowed = UsageAllowed::Disabled;
            state.starting_auth_flow = true;
            state.core.clone()
        };
        let adapter = ClientAdapter {
            state: Rc::downgrade(&self.state),
        };
        let client: Rc<RefCell<dyn CryptohomeCoreClient>> = Rc::new(RefCell::new(adapter));
        let attempt = AuthAttemptVector {
            account: account.clone(),
            purpose,
        };
        core.borrow_mut().start_auth_session(&attempt, &client);
        let pending = {
            let mut state = self.state.borrow_mut();
            state.starting_auth_flow = false;
            std::mem::take(&mut state.session_start_pending)
        };
        if pending {
            let adapter = ClientAdapter {
                state: Rc::downgrade(&self.state),
            };
            adapter.on_session_started();
        }
    }

    /// `StoreAuthenticationContext`.
    pub fn store_authentication_context(&self) -> AuthProofToken {
        let core = self.state.borrow().core.clone();
        let token = core.borrow_mut().store_authentication_context();
        token
    }

    /// `CleanUp`: there is nothing to clean up for a cryptohome factor, so the
    /// callback runs at once with the factor.
    pub fn clean_up(&self, callback: CleanupCallback) {
        let factor = self.get_factor();
        callback(factor);
    }

    /// `UpdateObserver`.
    pub fn update_observer(&self, observer: Rc<dyn FactorEngineObserver>) {
        self.state.borrow_mut().observer = Some(observer);
    }

    /// `StopAuthFlow`: ends the auth session. `callback` runs when the session
    /// is finished.
    ///
    /// # Panics
    ///
    /// Panics when a stop is already waiting for its callback, as the C++
    /// `CHECK` does.
    pub fn stop_auth_flow(&self, callback: ShutdownCallback) {
        let core = {
            let mut state = self.state.borrow_mut();
            assert!(
                state.shutdown_callback.is_none(),
                "the auth flow is already stopping"
            );
            state.shutdown_callback = Some(callback);
            state.observer = None;
            state.core.clone()
        };
        let client = self.client();
        // A synchronous finish runs the callback before this returns.
        core.borrow_mut().end_auth_session(&client);
    }

    /// `SetUsageAllowed`.
    pub fn set_usage_allowed(&self, usage: UsageAllowed) {
        self.state.borrow_mut().usage_allowed = usage;
    }

    /// `get_observer()`: `None` when there is none.
    pub fn get_observer(&self) -> Option<Rc<dyn FactorEngineObserver>> {
        self.state.borrow().observer.clone()
    }

    /// `get_core()`.
    pub fn get_core(&self) -> Rc<RefCell<C>> {
        self.state.borrow().core.clone()
    }

    /// `get_ref()`: the key reference found at the start of the flow.
    pub fn get_ref(&self) -> Option<AuthFactorRef> {
        self.state.borrow().key_ref.clone()
    }

    /// `get_usage_allowed()`.
    pub fn get_usage_allowed(&self) -> UsageAllowed {
        self.state.borrow().usage_allowed
    }

    /// The client that the core calls back.
    fn client(&self) -> Rc<RefCell<dyn CryptohomeCoreClient>> {
        Rc::new(RefCell::new(ClientAdapter {
            state: Rc::downgrade(&self.state),
        }))
    }
}

/// `OnCryptohomeReady`: when the service is not there, the callback is not
/// run, as in C++ (which logs the error).
fn on_cryptohome_ready<C: CryptohomeCore + 'static>(
    state: &Rc<RefCell<State<C>>>,
    callback: CommonInitCallback,
    service_available: bool,
) {
    if !service_available {
        return;
    }
    let factor = state.borrow().factor;
    callback(factor);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s10::common_types::BorrowContextCallback;
    use components_user_manager_s1::user_type::UserType;

    const EMAIL: &str = "user@example.test";

    /// A core that reports the started session before `start_auth_session`
    /// returns, as the C++ fakes do.
    struct SynchronousCore {
        context: UserContext,
        started_calls: usize,
    }

    impl CryptohomeCore for SynchronousCore {
        type AuthPerformer = ();

        fn wait_for_service(&mut self, callback: Box<dyn FnOnce(bool)>) {
            callback(true);
        }

        fn start_auth_session(
            &mut self,
            _attempt: &AuthAttemptVector,
            client: &Rc<RefCell<dyn CryptohomeCoreClient>>,
        ) {
            self.started_calls += 1;
            client.borrow_mut().on_cryptohome_auth_session_started();
        }

        fn end_auth_session(&mut self, client: &Rc<RefCell<dyn CryptohomeCoreClient>>) {
            client.borrow_mut().on_cryptohome_auth_session_finished();
        }

        fn auth_performer(&self) -> Option<&()> {
            None
        }

        fn current_context(&self) -> Option<&UserContext> {
            Some(&self.context)
        }

        fn borrow_context(&mut self, _callback: BorrowContextCallback<UserContext>) {
            panic!("borrow_context is not used by this test");
        }

        fn return_context(&mut self, _context: Box<UserContext>) {
            panic!("return_context is not used by this test");
        }

        fn store_authentication_context(&mut self) -> AuthProofToken {
            panic!("store_authentication_context is not used by this test");
        }
    }

    /// A look-up that never finds the factor.
    struct NoFactor;

    impl LookUpFactor for NoFactor {
        fn look_up_factor(&self, _context: &UserContext) -> Option<AuthFactorRef> {
            None
        }
    }

    /// An observer that records the presence checks.
    #[derive(Default)]
    struct RecordingObserver {
        presence: RefCell<Vec<(AshAuthFactor, bool)>>,
    }

    impl FactorEngineObserver for RecordingObserver {
        fn on_factor_presence_checked(&self, factor: AshAuthFactor, factor_present: bool) {
            self.presence.borrow_mut().push((factor, factor_present));
        }

        fn on_factor_attempt(&self, _factor: AshAuthFactor) {}

        fn on_factor_attempt_result(&self, _factor: AshAuthFactor, _success: bool) {}

        fn on_policy_changed(&self, _factor: AshAuthFactor) {}

        fn on_lockout_changed(&self, _factor: AshAuthFactor) {}

        fn on_factor_specific_restrictions_changed(&self, _factor: AshAuthFactor) {}

        fn on_critical_error(&self, _factor: AshAuthFactor) {}

        fn on_factor_custom_signal(&self, _factor: AshAuthFactor) {}
    }

    /// A session start that the core reports during `start_auth_session` does
    /// not panic on the core's borrow. The look-up runs once the call has
    /// returned, and the observer is told before `start_auth_flow` returns.
    #[test]
    fn synchronous_session_start_is_looked_up_after_the_call() {
        let account = AccountId::from_user_email(EMAIL);
        let core = Rc::new(RefCell::new(SynchronousCore {
            context: UserContext::new_with_type(UserType::Regular, &account),
            started_calls: 0,
        }));
        let engine = CryptohomeBasedEngine::new(
            core.clone(),
            AshAuthFactor::GaiaPassword,
            Rc::new(NoFactor),
        );
        let observer = Rc::new(RecordingObserver::default());
        engine.start_auth_flow(&account, AuthPurpose::Login, observer.clone());
        assert_eq!(core.borrow().started_calls, 1);
        assert_eq!(
            *observer.presence.borrow(),
            vec![(AshAuthFactor::GaiaPassword, false)]
        );
    }
}
