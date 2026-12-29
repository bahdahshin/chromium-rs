// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/auth_hub_vector_lifecycle_unittest.cc`.
//!
//! The C++ tests use gmock. Here each engine and the owner record their calls,
//! and each test checks the record in the order that the C++ expectations give.
//! `RunOnceCallback` in C++ is [`Reply::Immediate`]: the engine runs its
//! callback inside the call. `MoveArg` is [`Reply::Hold`]: the test keeps the
//! callback and runs it itself. The C++ `StrictMock` fails on any unexpected
//! call. Here an unexpected call is recorded, and each test ends with
//! `assert_no_unexpected_calls`, which fails on such a call. Each test also
//! compares the whole call sequence of the engines that it expects to be used.
//!
//! The C++ fixture's `AuthPartsImpl::CreateTestInstance()` sets up the global
//! parts. The lifecycle does not read them, so the port does not set them up.
//! `AuthHubConnector` is declared in the fixture and never set, so it is not
//! ported. The C++ `TaskEnvironment` with `MOCK_TIME` is a [`TaskQueue`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromeos_ash_s10::common_types::{
    AshAuthFactor, AuthAttemptVector, AuthFactorsSet, AuthHubMode, AuthPurpose,
};
use chromeos_ash_s13::auth_factor_engine::{
    AuthFactorEngine, CleanupCallback, CommonInitCallback, FactorEngineObserver, ShutdownCallback,
    UsageAllowed,
};
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_user_manager_s1::account_id::AccountId;

use crate::auth_hub_vector_lifecycle::{AuthHubVectorLifecycle, Owner};

/// `kLongTime`.
const K_LONG_TIME: TimeDelta = TimeDelta::from_minutes(1);
/// `kFactor`.
const K_FACTOR: AshAuthFactor = AshAuthFactor::GaiaPassword;
/// `kSpecialFactor`.
const K_SPECIAL_FACTOR: AshAuthFactor = AshAuthFactor::CryptohomePin;

/// How an engine answers `CleanUp` or `StopAuthFlow`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Reply {
    /// `MoveArg`: the callback is kept until the test runs it.
    #[default]
    Hold,
    /// `RunOnceCallback`: the callback runs inside the call.
    Immediate,
}

/// A call to an engine. `UpdateObserver` is not listed in the expectations of
/// the C++ tests, since they allow any number of them, so the tests leave it
/// out.
#[derive(Clone, Debug, PartialEq)]
enum EngineCall {
    StartAuthFlow(AccountId, AuthPurpose),
    UpdateObserver,
    CleanUp,
    StopAuthFlow,
    StartFlowTimedOut,
    StopFlowTimedOut,
    /// A call that no C++ expectation allows.
    Unexpected(&'static str),
}

/// What the test sees of one engine.
#[derive(Default)]
struct EngineState {
    calls: Vec<EngineCall>,
    observer: Option<Rc<dyn FactorEngineObserver>>,
    cleanup_reply: Reply,
    stop_reply: Reply,
    held_cleanup: Option<CleanupCallback>,
    held_stop: Option<ShutdownCallback>,
}

/// A fake engine. The test keeps the state, and the lifecycle owns the engine.
struct FakeEngine {
    factor: AshAuthFactor,
    state: Rc<RefCell<EngineState>>,
}

impl FakeEngine {
    fn record(&self, call: EngineCall) {
        self.state.borrow_mut().calls.push(call);
    }
}

impl AuthFactorEngine for FakeEngine {
    fn get_factor(&self) -> AshAuthFactor {
        self.factor
    }

    fn initialize_common(&mut self, _callback: CommonInitCallback) {
        self.record(EngineCall::Unexpected("InitializeCommon"));
    }

    fn shutdown_common(&mut self, _callback: ShutdownCallback) {
        self.record(EngineCall::Unexpected("ShutdownCommon"));
    }

    fn start_auth_flow(
        &mut self,
        account: &AccountId,
        purpose: AuthPurpose,
        observer: Rc<dyn FactorEngineObserver>,
    ) {
        let mut state = self.state.borrow_mut();
        state
            .calls
            .push(EngineCall::StartAuthFlow(account.clone(), purpose));
        state.observer = Some(observer);
    }

    fn update_observer(&mut self, observer: Rc<dyn FactorEngineObserver>) {
        let mut state = self.state.borrow_mut();
        state.calls.push(EngineCall::UpdateObserver);
        state.observer = Some(observer);
    }

    fn clean_up(&mut self, callback: CleanupCallback) {
        let reply = {
            let mut state = self.state.borrow_mut();
            state.calls.push(EngineCall::CleanUp);
            state.cleanup_reply
        };
        match reply {
            Reply::Immediate => callback(self.factor),
            Reply::Hold => self.state.borrow_mut().held_cleanup = Some(callback),
        }
    }

    fn stop_auth_flow(&mut self, callback: ShutdownCallback) {
        let reply = {
            let mut state = self.state.borrow_mut();
            state.calls.push(EngineCall::StopAuthFlow);
            state.stop_reply
        };
        match reply {
            Reply::Immediate => callback(self.factor),
            Reply::Hold => self.state.borrow_mut().held_stop = Some(callback),
        }
    }

    fn store_authentication_context(&mut self) -> String {
        self.record(EngineCall::Unexpected("StoreAuthenticationContext"));
        String::new()
    }

    fn set_usage_allowed(&mut self, _usage: UsageAllowed) {
        self.record(EngineCall::Unexpected("SetUsageAllowed"));
    }

    fn is_disabled_by_policy(&mut self) -> bool {
        self.record(EngineCall::Unexpected("IsDisabledByPolicy"));
        false
    }

    fn is_locked_out(&mut self) -> bool {
        self.record(EngineCall::Unexpected("IsLockedOut"));
        false
    }

    fn is_factor_specific_restricted(&mut self) -> bool {
        self.record(EngineCall::Unexpected("IsFactorSpecificRestricted"));
        false
    }

    fn start_flow_timed_out(&mut self) {
        self.record(EngineCall::StartFlowTimedOut);
    }

    fn stop_flow_timed_out(&mut self) {
        self.record(EngineCall::StopFlowTimedOut);
    }
}

/// One call to the owner, or a checkpoint of the test in the same order.
#[derive(Clone, Debug, PartialEq)]
enum OwnerEvent {
    AttemptStarted {
        attempt: AuthAttemptVector,
        usable: AuthFactorsSet,
        failed: AuthFactorsSet,
    },
    AttemptCleanedUp(AuthAttemptVector),
    AttemptFinished(AuthAttemptVector),
    AttemptCancelled(AuthAttemptVector),
    Idle,
    /// A point in the sequence that the test marks, as `MockFunction::Call` does.
    Checkpoint(&'static str),
}

/// The observer that the owner gives to the engines. The C++ test uses a
/// `StrictMock`, so a call to it is an error. Here it is recorded.
#[derive(Default)]
struct OwnerObserver {
    calls: RefCell<Vec<&'static str>>,
}

impl FactorEngineObserver for OwnerObserver {
    fn on_factor_presence_checked(&self, _factor: AshAuthFactor, _factor_present: bool) {
        self.calls.borrow_mut().push("OnFactorPresenceChecked");
    }

    fn on_factor_attempt(&self, _factor: AshAuthFactor) {
        self.calls.borrow_mut().push("OnFactorAttempt");
    }

    fn on_factor_attempt_result(&self, _factor: AshAuthFactor, _success: bool) {
        self.calls.borrow_mut().push("OnFactorAttemptResult");
    }

    fn on_policy_changed(&self, _factor: AshAuthFactor) {
        self.calls.borrow_mut().push("OnPolicyChanged");
    }

    fn on_lockout_changed(&self, _factor: AshAuthFactor) {
        self.calls.borrow_mut().push("OnLockoutChanged");
    }

    fn on_factor_specific_restrictions_changed(&self, _factor: AshAuthFactor) {
        self.calls
            .borrow_mut()
            .push("OnFactorSpecificRestrictionsChanged");
    }

    fn on_critical_error(&self, _factor: AshAuthFactor) {
        self.calls.borrow_mut().push("OnCriticalError");
    }

    fn on_factor_custom_signal(&self, _factor: AshAuthFactor) {
        self.calls.borrow_mut().push("OnFactorCustomSignal");
    }
}

/// `MockVectorLifecycleOwner`.
struct FakeOwner {
    events: RefCell<Vec<OwnerEvent>>,
    observer: Rc<OwnerObserver>,
}

impl Owner for FakeOwner {
    fn as_engine_observer(&self) -> Rc<dyn FactorEngineObserver> {
        self.observer.clone()
    }

    fn on_attempt_started(
        &self,
        attempt: &AuthAttemptVector,
        available_factors: AuthFactorsSet,
        failed_factors: AuthFactorsSet,
    ) {
        self.events.borrow_mut().push(OwnerEvent::AttemptStarted {
            attempt: attempt.clone(),
            usable: available_factors,
            failed: failed_factors,
        });
    }

    fn on_attempt_cleaned_up(&self, attempt: &AuthAttemptVector) {
        self.events
            .borrow_mut()
            .push(OwnerEvent::AttemptCleanedUp(attempt.clone()));
    }

    fn on_attempt_finished(&self, attempt: &AuthAttemptVector) {
        self.events
            .borrow_mut()
            .push(OwnerEvent::AttemptFinished(attempt.clone()));
    }

    fn on_attempt_cancelled(&self, attempt: &AuthAttemptVector) {
        self.events
            .borrow_mut()
            .push(OwnerEvent::AttemptCancelled(attempt.clone()));
    }

    fn on_idle(&self) {
        self.events.borrow_mut().push(OwnerEvent::Idle);
    }
}

/// The set of factors in `factors`.
fn set(factors: &[AshAuthFactor]) -> AuthFactorsSet {
    factors.iter().copied().collect()
}

/// The calls of an engine that is started, cleaned up and stopped, as
/// `ExpectAllFactorsShutdown` gives them.
fn start_and_shut_down(account: &AccountId) -> Vec<EngineCall> {
    vec![
        EngineCall::StartAuthFlow(account.clone(), AuthPurpose::Login),
        EngineCall::CleanUp,
        EngineCall::StopAuthFlow,
    ]
}

/// `AuthHubVectorLifecycleTest`.
struct Fixture {
    queue: TaskQueue,
    owner: Rc<FakeOwner>,
    account: AccountId,
    engine_states: BTreeMap<AshAuthFactor, Rc<RefCell<EngineState>>>,
    pending_engines: BTreeMap<AshAuthFactor, Box<dyn AuthFactorEngine>>,
    lifecycle: Option<AuthHubVectorLifecycle>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            owner: Rc::new(FakeOwner {
                events: RefCell::new(Vec::new()),
                observer: Rc::new(OwnerObserver::default()),
            }),
            account: AccountId::from_user_email("user1@example.com"),
            engine_states: BTreeMap::new(),
            pending_engines: BTreeMap::new(),
            lifecycle: None,
        }
    }

    /// `SetUpEngine`. The engine is given to the lifecycle at `init_lifecycle`.
    fn set_up_engine(&mut self, factor: AshAuthFactor) {
        let state = Rc::new(RefCell::new(EngineState::default()));
        self.engine_states.insert(factor, Rc::clone(&state));
        self.pending_engines
            .insert(factor, Box::new(FakeEngine { factor, state }));
    }

    /// Creates the lifecycle with the engines that were set up.
    fn init_lifecycle(&mut self) {
        let owner_rc: Rc<dyn Owner> = self.owner.clone();
        let owner: Weak<dyn Owner> = Rc::downgrade(&owner_rc);
        let engines = std::mem::take(&mut self.pending_engines);
        self.lifecycle = Some(AuthHubVectorLifecycle::new(
            owner,
            self.queue.clone(),
            AuthHubMode::LoginScreen,
            engines,
        ));
    }

    fn lifecycle(&self) -> &AuthHubVectorLifecycle {
        self.lifecycle.as_ref().expect("the lifecycle is created")
    }

    fn attempt(&self, purpose: AuthPurpose) -> AuthAttemptVector {
        AuthAttemptVector {
            account: self.account.clone(),
            purpose,
        }
    }

    fn state(&self, factor: AshAuthFactor) -> Rc<RefCell<EngineState>> {
        Rc::clone(&self.engine_states[&factor])
    }

    /// The observer that the engine of `factor` holds.
    fn observer(&self, factor: AshAuthFactor) -> Rc<dyn FactorEngineObserver> {
        self.state(factor)
            .borrow()
            .observer
            .clone()
            .expect("the engine has an observer")
    }

    /// `engine_obvservers_[factor]->OnFactorPresenceChecked(factor, present)`.
    fn presence(&self, factor: AshAuthFactor, present: bool) {
        self.observer(factor)
            .on_factor_presence_checked(factor, present);
    }

    /// `EXPECT_EQ(engine_obvservers_[factor].get(), &owner_engine_observer_)`.
    fn is_owner_observer(&self, factor: AshAuthFactor) -> bool {
        let owner_observer: Rc<dyn FactorEngineObserver> = self.owner.observer.clone();
        Rc::ptr_eq(&self.observer(factor), &owner_observer)
    }

    /// `TriggerTimeout()`.
    fn trigger_timeout(&self) {
        self.queue.fast_forward_by(K_LONG_TIME);
    }

    fn owner_events(&self) -> Vec<OwnerEvent> {
        self.owner.events.borrow().clone()
    }

    /// `Mock::VerifyAndClearExpectations(&owner_)`: the sequence starts again.
    fn clear_owner_events(&self) {
        self.owner.events.borrow_mut().clear();
    }

    /// `check.Call(name)`.
    fn checkpoint(&self, name: &'static str) {
        self.owner
            .events
            .borrow_mut()
            .push(OwnerEvent::Checkpoint(name));
    }

    /// The calls to the engine of `factor`, except `UpdateObserver`.
    fn engine_calls(&self, factor: AshAuthFactor) -> Vec<EngineCall> {
        self.state(factor)
            .borrow()
            .calls
            .iter()
            .filter(|call| **call != EngineCall::UpdateObserver)
            .cloned()
            .collect()
    }

    fn set_replies(&self, factor: AshAuthFactor, cleanup: Reply, stop: Reply) {
        let state = self.state(factor);
        let mut state = state.borrow_mut();
        state.cleanup_reply = cleanup;
        state.stop_reply = stop;
    }

    /// The `CleanUp` callback that the engine of `factor` holds.
    fn hold_cleanup(&self, factor: AshAuthFactor) -> CleanupCallback {
        self.state(factor)
            .borrow_mut()
            .held_cleanup
            .take()
            .expect("CleanUp is held")
    }

    /// The `StopAuthFlow` callback that the engine of `factor` holds.
    fn hold_stop(&self, factor: AshAuthFactor) -> ShutdownCallback {
        self.state(factor)
            .borrow_mut()
            .held_stop
            .take()
            .expect("StopAuthFlow is held")
    }

    /// `StartAttemptWithAllFactors`.
    fn start_attempt_with_all_factors(&self, attempt: &AuthAttemptVector) {
        self.lifecycle().start_attempt(attempt);
        let factors: Vec<AshAuthFactor> = self.engine_states.keys().copied().collect();
        for factor in &factors {
            self.presence(*factor, true);
        }
        assert_eq!(
            self.owner_events(),
            vec![OwnerEvent::AttemptStarted {
                attempt: attempt.clone(),
                usable: factors.iter().copied().collect(),
                failed: AuthFactorsSet::new(),
            }]
        );
        // EXPECT_EQ(observer.second.get(), &owner_engine_observer_)
        for factor in &factors {
            assert!(self.is_owner_observer(*factor));
        }
    }

    /// `ExpectAllFactorsShutdown`: every engine runs its callbacks at once.
    fn expect_all_factors_shutdown(&self) {
        let factors: Vec<AshAuthFactor> = self.engine_states.keys().copied().collect();
        for factor in factors {
            self.set_replies(factor, Reply::Immediate, Reply::Immediate);
        }
    }

    /// The C++ `StrictMock`s: no engine gets a call that the test did not
    /// expect, and the owner's observer gets no call.
    fn assert_no_unexpected_calls(&self) {
        assert!(
            self.owner.observer.calls.borrow().is_empty(),
            "the owner's observer got a call: {:?}",
            self.owner.observer.calls.borrow()
        );
        for state in self.engine_states.values() {
            let calls = state.borrow().calls.clone();
            assert!(
                !calls
                    .iter()
                    .any(|call| matches!(call, EngineCall::Unexpected(_))),
                "an engine got an unexpected call: {calls:?}"
            );
        }
    }
}

// Standard init/shutdown flow.
#[test]
fn single_factor_attempt_start_cancel() {
    let mut f = Fixture::new();
    f.set_up_engine(K_FACTOR);
    f.init_lifecycle();

    assert!(f.lifecycle().is_idle());

    let attempt = f.attempt(AuthPurpose::Login);

    // Start auth attempt, Lifecycle sets observer to engine.
    f.lifecycle().start_attempt(&attempt);

    assert!(!f.lifecycle().is_idle());
    assert_eq!(
        f.engine_calls(K_FACTOR),
        vec![EngineCall::StartAuthFlow(
            f.account.clone(),
            AuthPurpose::Login
        )]
    );

    // Report that engine is ready.
    f.presence(K_FACTOR, true);

    // Upon initialization Lifecycle should report usable factors, and
    // update Observer to Owner for them.
    assert_eq!(
        f.owner_events(),
        vec![OwnerEvent::AttemptStarted {
            attempt: attempt.clone(),
            usable: set(&[K_FACTOR]),
            failed: AuthFactorsSet::new(),
        }]
    );

    assert!(f.is_owner_observer(K_FACTOR));
    assert!(!f.lifecycle().is_idle());

    f.clear_owner_events();

    // The callbacks are kept until the test runs them.
    f.lifecycle().cancel_attempt();
    assert!(f.owner_events().is_empty());

    // Upon attempt cancellation, Lifecycle should provide callback
    // to CleanUp first.
    let cleanup = f.hold_cleanup(K_FACTOR);

    // Once engine finishes attempt cleanup, Lifecycle should notify the Owner,
    // and provide callback to StopAuthFlow.
    cleanup(K_FACTOR);
    f.checkpoint("NotifyCleanedUp");
    let shutdown = f.hold_stop(K_FACTOR);

    // Once engine finishes shutdown, Lifecycle should
    // notify the Owner.
    shutdown(K_FACTOR);
    f.checkpoint("NotifyFinished");

    assert!(f.lifecycle().is_idle());
    assert_eq!(
        f.owner_events(),
        vec![
            OwnerEvent::AttemptCleanedUp(attempt.clone()),
            OwnerEvent::Checkpoint("NotifyCleanedUp"),
            OwnerEvent::AttemptCancelled(attempt),
            OwnerEvent::Idle,
            OwnerEvent::Checkpoint("NotifyFinished"),
        ]
    );
    assert_eq!(
        f.engine_calls(K_FACTOR),
        vec![
            EngineCall::StartAuthFlow(f.account.clone(), AuthPurpose::Login),
            EngineCall::CleanUp,
            EngineCall::StopAuthFlow,
        ]
    );
    f.assert_no_unexpected_calls();
}

#[test]
fn factor_not_present() {
    let mut f = Fixture::new();
    f.set_up_engine(K_FACTOR);
    f.set_up_engine(K_SPECIAL_FACTOR);
    f.init_lifecycle();

    assert!(f.lifecycle().is_idle());

    let attempt = f.attempt(AuthPurpose::Login);
    // Start auth attempt, Lifecycle sets observer to engine.
    f.lifecycle().start_attempt(&attempt);
    assert!(!f.lifecycle().is_idle());

    f.presence(K_FACTOR, true);
    f.presence(K_SPECIAL_FACTOR, false);

    // Upon initialization Lifecycle should report usable factors, and
    // update Observer to Owner for them.
    // Note that as kSpecialFactor is just not configured, it is not reported
    // neither in `failed_factors` nor in `usable_factors`, it's observer is not
    // changed.
    assert_eq!(
        f.owner_events(),
        vec![OwnerEvent::AttemptStarted {
            attempt: attempt.clone(),
            usable: set(&[K_FACTOR]),
            failed: AuthFactorsSet::new(),
        }]
    );

    assert!(f.is_owner_observer(K_FACTOR));
    assert!(!f.is_owner_observer(K_SPECIAL_FACTOR));
    assert!(!f.lifecycle().is_idle());

    // Upon cleanup, non-present factor should still be
    // asked to stop auth flow.
    f.expect_all_factors_shutdown();

    f.lifecycle().cancel_attempt();

    assert_eq!(
        f.owner_events(),
        vec![
            OwnerEvent::AttemptStarted {
                attempt: attempt.clone(),
                usable: set(&[K_FACTOR]),
                failed: AuthFactorsSet::new(),
            },
            OwnerEvent::AttemptCleanedUp(attempt.clone()),
            OwnerEvent::AttemptCancelled(attempt),
            OwnerEvent::Idle,
        ]
    );
    assert_eq!(f.engine_calls(K_FACTOR), start_and_shut_down(&f.account));
    assert_eq!(
        f.engine_calls(K_SPECIAL_FACTOR),
        start_and_shut_down(&f.account)
    );
    f.assert_no_unexpected_calls();
}

#[test]
fn factor_timed_out_during_init() {
    let mut f = Fixture::new();
    f.set_up_engine(K_FACTOR);
    f.set_up_engine(K_SPECIAL_FACTOR);
    f.init_lifecycle();

    assert!(f.lifecycle().is_idle());

    let attempt = f.attempt(AuthPurpose::Login);
    // Start auth attempt, Lifecycle sets observer to engine.
    f.lifecycle().start_attempt(&attempt);
    assert!(!f.lifecycle().is_idle());

    f.presence(K_FACTOR, true);
    // The factor that did not answer is told that its start timed out.
    f.trigger_timeout();

    // Upon initialization Lifecycle should report usable and failed factors, and
    // update Observer to Owner for usable ones.
    assert_eq!(
        f.owner_events(),
        vec![OwnerEvent::AttemptStarted {
            attempt: attempt.clone(),
            usable: set(&[K_FACTOR]),
            failed: set(&[K_SPECIAL_FACTOR]),
        }]
    );

    assert!(f.is_owner_observer(K_FACTOR));
    assert!(!f.is_owner_observer(K_SPECIAL_FACTOR));
    assert!(!f.lifecycle().is_idle());

    // Upon cleanup, timed-out factor should still be asked
    // to stop auth flow.
    f.expect_all_factors_shutdown();

    f.lifecycle().cancel_attempt();

    assert_eq!(
        f.owner_events(),
        vec![
            OwnerEvent::AttemptStarted {
                attempt: attempt.clone(),
                usable: set(&[K_FACTOR]),
                failed: set(&[K_SPECIAL_FACTOR]),
            },
            OwnerEvent::AttemptCleanedUp(attempt.clone()),
            OwnerEvent::AttemptCancelled(attempt),
            OwnerEvent::Idle,
        ]
    );
    assert_eq!(f.engine_calls(K_FACTOR), start_and_shut_down(&f.account));
    assert_eq!(
        f.engine_calls(K_SPECIAL_FACTOR),
        vec![
            EngineCall::StartAuthFlow(f.account.clone(), AuthPurpose::Login),
            EngineCall::StartFlowTimedOut,
            EngineCall::CleanUp,
            EngineCall::StopAuthFlow,
        ]
    );
    f.assert_no_unexpected_calls();
}

#[test]
fn factor_critical_error_during_init() {
    let mut f = Fixture::new();
    f.set_up_engine(K_FACTOR);
    f.set_up_engine(K_SPECIAL_FACTOR);
    f.init_lifecycle();

    assert!(f.lifecycle().is_idle());

    let attempt = f.attempt(AuthPurpose::Login);
    // Start auth attempt, Lifecycle sets observer to engine.
    f.lifecycle().start_attempt(&attempt);
    assert!(!f.lifecycle().is_idle());

    f.presence(K_FACTOR, true);
    f.observer(K_FACTOR).on_critical_error(K_SPECIAL_FACTOR);

    // Upon initialization Lifecycle should report usable and failed factors, and
    // update Observer to Owner for usable ones.
    assert_eq!(
        f.owner_events(),
        vec![OwnerEvent::AttemptStarted {
            attempt: attempt.clone(),
            usable: set(&[K_FACTOR]),
            failed: set(&[K_SPECIAL_FACTOR]),
        }]
    );

    assert!(f.is_owner_observer(K_FACTOR));
    assert!(!f.is_owner_observer(K_SPECIAL_FACTOR));
    assert!(!f.lifecycle().is_idle());

    // Upon cleanup, failed factor should still be asked to stop auth flow.
    f.expect_all_factors_shutdown();

    f.lifecycle().cancel_attempt();

    assert_eq!(
        f.owner_events(),
        vec![
            OwnerEvent::AttemptStarted {
                attempt: attempt.clone(),
                usable: set(&[K_FACTOR]),
                failed: set(&[K_SPECIAL_FACTOR]),
            },
            OwnerEvent::AttemptCleanedUp(attempt.clone()),
            OwnerEvent::AttemptCancelled(attempt),
            OwnerEvent::Idle,
        ]
    );
    assert_eq!(f.engine_calls(K_FACTOR), start_and_shut_down(&f.account));
    assert_eq!(
        f.engine_calls(K_SPECIAL_FACTOR),
        start_and_shut_down(&f.account)
    );
    f.assert_no_unexpected_calls();
}

#[test]
fn factor_timed_out_during_cleanup() {
    let mut f = Fixture::new();
    f.set_up_engine(K_FACTOR);
    f.set_up_engine(K_SPECIAL_FACTOR);
    f.init_lifecycle();

    let attempt = f.attempt(AuthPurpose::Login);
    f.start_attempt_with_all_factors(&attempt);

    f.set_replies(K_FACTOR, Reply::Immediate, Reply::Immediate);
    // The timeout engine keeps its CleanUp callback, and never answers.
    f.set_replies(K_SPECIAL_FACTOR, Reply::Hold, Reply::Immediate);
    f.lifecycle().cancel_attempt();

    let _callback = f.hold_cleanup(K_SPECIAL_FACTOR);

    f.trigger_timeout();

    assert_eq!(
        f.owner_events(),
        vec![
            OwnerEvent::AttemptStarted {
                attempt: attempt.clone(),
                usable: set(&[K_FACTOR, K_SPECIAL_FACTOR]),
                failed: AuthFactorsSet::new(),
            },
            OwnerEvent::AttemptCleanedUp(attempt.clone()),
            OwnerEvent::AttemptCancelled(attempt),
            OwnerEvent::Idle,
        ]
    );
    assert_eq!(f.engine_calls(K_FACTOR), start_and_shut_down(&f.account));
    assert_eq!(
        f.engine_calls(K_SPECIAL_FACTOR),
        vec![
            EngineCall::StartAuthFlow(f.account.clone(), AuthPurpose::Login),
            EngineCall::CleanUp,
            EngineCall::StopFlowTimedOut,
            EngineCall::StopAuthFlow,
        ]
    );
    f.assert_no_unexpected_calls();
}

#[test]
fn factor_timed_out_during_shutdown() {
    let mut f = Fixture::new();
    f.set_up_engine(K_FACTOR);
    f.set_up_engine(K_SPECIAL_FACTOR);
    f.init_lifecycle();

    let attempt = f.attempt(AuthPurpose::Login);
    f.start_attempt_with_all_factors(&attempt);

    f.set_replies(K_FACTOR, Reply::Immediate, Reply::Immediate);
    // The timeout engine cleans up at once, and keeps its StopAuthFlow callback.
    f.set_replies(K_SPECIAL_FACTOR, Reply::Immediate, Reply::Hold);
    f.lifecycle().cancel_attempt();

    let _callback = f.hold_stop(K_SPECIAL_FACTOR);

    assert_eq!(
        f.owner_events(),
        vec![
            OwnerEvent::AttemptStarted {
                attempt: attempt.clone(),
                usable: set(&[K_FACTOR, K_SPECIAL_FACTOR]),
                failed: AuthFactorsSet::new(),
            },
            OwnerEvent::AttemptCleanedUp(attempt.clone()),
        ]
    );

    f.trigger_timeout();

    assert_eq!(
        f.owner_events(),
        vec![
            OwnerEvent::AttemptStarted {
                attempt: attempt.clone(),
                usable: set(&[K_FACTOR, K_SPECIAL_FACTOR]),
                failed: AuthFactorsSet::new(),
            },
            OwnerEvent::AttemptCleanedUp(attempt.clone()),
            OwnerEvent::AttemptCancelled(attempt),
            OwnerEvent::Idle,
        ]
    );
    assert_eq!(f.engine_calls(K_FACTOR), start_and_shut_down(&f.account));
    assert_eq!(
        f.engine_calls(K_SPECIAL_FACTOR),
        vec![
            EngineCall::StartAuthFlow(f.account.clone(), AuthPurpose::Login),
            EngineCall::CleanUp,
            EngineCall::StopAuthFlow,
            EngineCall::StopFlowTimedOut,
        ]
    );
    f.assert_no_unexpected_calls();
}

#[test]
fn switch_attempt_during_init() {
    let mut f = Fixture::new();
    f.set_up_engine(K_FACTOR);
    f.init_lifecycle();

    let attempt1 = f.attempt(AuthPurpose::Login);
    let attempt2 = AuthAttemptVector {
        account: AccountId::from_user_email("user2@example.com"),
        purpose: AuthPurpose::Login,
    };

    f.lifecycle().start_attempt(&attempt1);

    f.set_replies(K_FACTOR, Reply::Immediate, Reply::Immediate);

    f.lifecycle().start_attempt(&attempt2);
    // Now 1st attempt should be finished and 2nd attempt should take over.
    f.presence(K_FACTOR, true);

    // Now the second attempt should be going.
    f.presence(K_FACTOR, true);

    // The owner hears only about the second attempt.
    assert_eq!(
        f.owner_events(),
        vec![OwnerEvent::AttemptStarted {
            attempt: attempt2.clone(),
            usable: set(&[K_FACTOR]),
            failed: AuthFactorsSet::new(),
        }]
    );
    assert_eq!(
        f.engine_calls(K_FACTOR),
        vec![
            EngineCall::StartAuthFlow(f.account.clone(), AuthPurpose::Login),
            EngineCall::CleanUp,
            EngineCall::StopAuthFlow,
            EngineCall::StartAuthFlow(attempt2.account.clone(), AuthPurpose::Login),
        ]
    );
    f.assert_no_unexpected_calls();
}
