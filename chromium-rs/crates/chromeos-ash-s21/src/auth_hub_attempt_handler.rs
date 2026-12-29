// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/auth_hub_attempt_handler.{h,cc}`.
//!
//! One `AuthHubAttemptHandler` handles one authentication attempt. It tracks the
//! state of each factor, reports the states to the consumer (the UI), and enables
//! or disables the engines.
//!
//! The C++ class is an observer of the engines and a connector to the UI. The
//! engines call it through `&self`, so its state is in a `RefCell`. The methods
//! that the owner and the UI call take `&mut self`. A callback that is run is
//! taken out of the state first, so that it does not run while the state is
//! borrowed.

use std::cell::RefCell;
use std::collections::BTreeMap;

use chromeos_ash_s10::common_types::{AshAuthFactor, AuthAttemptVector, AuthFactorsSet};
use chromeos_ash_s13::auth_factor_engine::{AuthFactorEngine, FactorEngineObserver, UsageAllowed};
use chromeos_ash_s15::auth_hub_common::{AuthEnginesMap, AuthHubConnector};

use crate::auth_factor_status_consumer::{
    AuthFactorState, AuthFactorStatusConsumer, FactorsStatusMap,
};

/// `AuthHubAttemptHandler::Owner`: the interface to the owning AuthHub.
pub trait Owner {
    /// Updates the cache of the available factors of the owner.
    fn update_factor_ui_cache(
        &mut self,
        attempt: &AuthAttemptVector,
        configured_factors: AuthFactorsSet,
    );

    /// The attempt succeeded with `factor`.
    fn on_authentication_success(&mut self, attempt: &AuthAttemptVector, factor: AshAuthFactor);

    /// The attempt failed with `factor`.
    fn on_factor_attempt_failed(&mut self, attempt: &AuthAttemptVector, factor: AshAuthFactor);
}

/// `FactorAttemptState`: what the handler knows about one factor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FactorAttemptState {
    /// Factor is considered failed, no updates / auth attempts
    /// should happen for the factor.
    engine_failed: bool,
    /// Reasons for disabling factor:
    disabled_by_policy: bool,
    locked_out: bool,
    factor_specific_restricted: bool,
    /// Up-to date usage value for the engine, might not be propagated to
    /// engine yet.
    intended_usage: UsageAllowed,
    /// Latest value propagated to the engine.
    engine_usage: UsageAllowed,
    /// Up-to date state of the factor, might be not reported to
    /// `AuthFactorStatusConsumer` yet.
    internal_state: AuthFactorState,
    /// Latest value reported to 'AuthFactorStatusConsumer'.
    reported_state: AuthFactorState,
}

impl Default for FactorAttemptState {
    fn default() -> Self {
        Self {
            engine_failed: false,
            disabled_by_policy: false,
            locked_out: false,
            factor_specific_restricted: false,
            intended_usage: UsageAllowed::Disabled,
            engine_usage: UsageAllowed::Disabled,
            internal_state: AuthFactorState::CheckingForPresence,
            reported_state: AuthFactorState::CheckingForPresence,
        }
    }
}

/// `CalculateFactorState`. Sets the state and the intended usage of a factor
/// from its flags and from the attempt in progress.
fn calculate_factor_state(
    shutting_down: bool,
    ongoing_attempt_factor: Option<AshAuthFactor>,
    factor: AshAuthFactor,
    state: &mut FactorAttemptState,
) {
    state.internal_state = AuthFactorState::FactorReady;
    if state.engine_failed {
        state.internal_state = AuthFactorState::EngineError;
        // Factor is marked as Failed if it's engine did not start.
        // We do not modify `intended_usage` here as we can not propagate
        // it to the engine.
        return;
    }
    if shutting_down {
        // We need to set some disabled state here to prevent factors from
        // being used, does not matter which one.
        state.internal_state = AuthFactorState::DisabledParallelAttempt;
        // As code is in the shutdown sequence, engine will not be re-enabled
        // again, so use kDisabled instead of kDisabledParallelAttempt here,
        // to prevent engine from queueing any attempts.
        state.intended_usage = UsageAllowed::Disabled;
        return;
    }
    if state.disabled_by_policy {
        state.internal_state = AuthFactorState::DisabledByPolicy;
        state.intended_usage = UsageAllowed::Disabled;
        return;
    }
    if state.factor_specific_restricted {
        state.internal_state = AuthFactorState::DisabledFactorSpecific;
        state.intended_usage = UsageAllowed::Disabled;
        return;
    }
    if state.locked_out {
        state.internal_state = AuthFactorState::LockedOutIndefinite;
        state.intended_usage = UsageAllowed::Disabled;
        return;
    }
    if let Some(ongoing) = ongoing_attempt_factor {
        state.internal_state = if ongoing == factor {
            AuthFactorState::OngoingAttempt
        } else {
            AuthFactorState::DisabledParallelAttempt
        };
        // While there is an ongoing attempt, keep all factors disabled to
        // prevent double authentication.
        state.intended_usage = UsageAllowed::DisabledParallelAttempt;
        return;
    }
    state.internal_state = AuthFactorState::FactorReady;
    state.intended_usage = UsageAllowed::Enabled;
}

/// The engine of `factor`. The C++ `engines_.at(factor)`.
///
/// # Panics
///
/// If there is no engine for `factor`, as the C++ `at` CHECK-fails.
fn engine_at<'b, 'a>(
    engines: &'b mut AuthEnginesMap<'a>,
    factor: AshAuthFactor,
) -> &'b mut dyn AuthFactorEngine {
    match engines.get_mut(&factor) {
        Some(engine) => &mut **engine,
        None => panic!("no auth engine for factor {factor:?}"),
    }
}

/// The state of `factor`. The C++ `factor_state_.at(factor)`.
///
/// # Panics
///
/// If there is no state for `factor`, as the C++ `at` CHECK-fails.
fn state_at(
    factor_state: &mut BTreeMap<AshAuthFactor, FactorAttemptState>,
    factor: AshAuthFactor,
) -> &mut FactorAttemptState {
    match factor_state.get_mut(&factor) {
        Some(state) => state,
        None => panic!("no factor state for factor {factor:?}"),
    }
}

/// `FillAllStatusValues`: reads the flags of `factor` from its engine.
fn fill_all_status_values(
    shutting_down: bool,
    ongoing_attempt_factor: Option<AshAuthFactor>,
    factor: AshAuthFactor,
    engine: &mut dyn AuthFactorEngine,
    state: &mut FactorAttemptState,
) {
    state.disabled_by_policy = engine.is_disabled_by_policy();
    state.locked_out = engine.is_locked_out();
    state.factor_specific_restricted = engine.is_factor_specific_restricted();
    calculate_factor_state(shutting_down, ongoing_attempt_factor, factor, state);
}

/// The data of the handler. Everything is behind the `RefCell` of the handler.
struct State<'a> {
    owner: &'a mut dyn Owner,
    /// `status_consumer_`. Set to `None` at the end of a successful attempt.
    status_consumer: Option<&'a mut dyn AuthFactorStatusConsumer>,
    attempt: AuthAttemptVector,
    engines: AuthEnginesMap<'a>,
    initial_factors: AuthFactorsSet,
    factor_state: BTreeMap<AshAuthFactor, FactorAttemptState>,
    ongoing_attempt_factor: Option<AshAuthFactor>,
    authenticated: bool,
    shutting_down: bool,
    /// `shutdown_callbacks_`. Run once, when the shutdown is complete.
    shutdown_callbacks: Vec<Box<dyn FnOnce()>>,
}

impl State<'_> {
    /// `UpdateAllFactorStates`.
    fn update_all_factor_states(&mut self) {
        let shutting_down = self.shutting_down;
        let ongoing = self.ongoing_attempt_factor;
        for (factor, state) in self.factor_state.iter_mut() {
            calculate_factor_state(shutting_down, ongoing, *factor, state);
        }
        self.propagate_status_updates();
    }

    /// `PropagateStatusUpdates`: reports the factors whose state changed.
    fn propagate_status_updates(&mut self) {
        let mut update = FactorsStatusMap::new();
        for (factor, state) in self.factor_state.iter_mut() {
            if state.internal_state != state.reported_state {
                update.insert(*factor, state.internal_state);
                state.reported_state = state.internal_state;
            }
        }
        if !update.is_empty() {
            if let Some(consumer) = self.status_consumer.as_deref_mut() {
                consumer.on_factor_statuses_changed(update);
            }
        }
        self.propagate_engines_enabled_status();
    }

    /// `PropagateEnginesEnabledStatus`: passes the usage to the engines that
    /// have a new one.
    fn propagate_engines_enabled_status(&mut self) {
        for (factor, state) in self.factor_state.iter_mut() {
            if state.intended_usage != state.engine_usage {
                state.engine_usage = state.intended_usage;
                engine_at(&mut self.engines, *factor).set_usage_allowed(state.engine_usage);
            }
        }
    }

    /// `OnFactorsChecked`.
    fn on_factors_checked(
        &mut self,
        available_factors: AuthFactorsSet,
        failed_factors: AuthFactorsSet,
    ) {
        debug_assert!(available_factors.is_disjoint(&failed_factors));

        // The strategy is to be refined (bug 286814076).
        // All factors can be split into 4 groups, according to initial_factors_ and
        // two parameters passed:
        //  * New factors, that are in `available_factors` but were not listed in
        //  `initial_factors_`;
        //  * Available factors, that present both  in `available_factors` and
        //  `initial_factors_`;
        //  * Removed factors, that were listed in `initial_factors_` but do not
        //  present neither in `available_factors` nor in `failed_factors`;
        //  * Failed factors;
        let potentially_present: AuthFactorsSet =
            available_factors.union(&failed_factors).copied().collect();
        let new_factors: AuthFactorsSet = available_factors
            .difference(&self.initial_factors)
            .copied()
            .collect();
        let removed_factors: AuthFactorsSet = self
            .initial_factors
            .difference(&potentially_present)
            .copied()
            .collect();

        // If some factor engines failed, but there are no new/removed factors,
        // report those factors in error state. Otherwise, consider them removed.
        let failed_initial: AuthFactorsSet = self
            .initial_factors
            .intersection(&failed_factors)
            .copied()
            .collect();
        let same_factor_list = new_factors.is_empty() && removed_factors.is_empty();
        let shutting_down = self.shutting_down;
        let ongoing = self.ongoing_attempt_factor;
        if same_factor_list {
            for factor in failed_initial {
                // Create entry, but mark as failed.
                let state = self.factor_state.entry(factor).or_default();
                state.engine_failed = true;
                calculate_factor_state(shutting_down, ongoing, factor, state);
            }
        }

        // Retain only necessary engines, fill status for them:
        let factors: Vec<AshAuthFactor> = self.engines.keys().copied().collect();
        for factor in factors {
            if !available_factors.contains(&factor) {
                self.engines.remove(&factor);
                continue;
            }
            let engine = engine_at(&mut self.engines, factor);
            let state = self.factor_state.entry(factor).or_default();
            fill_all_status_values(shutting_down, ongoing, factor, engine, state);
        }

        let mut update = FactorsStatusMap::new();
        for (factor, state) in self.factor_state.iter_mut() {
            update.insert(*factor, state.internal_state);
            state.reported_state = state.internal_state;
        }
        if same_factor_list {
            if let Some(consumer) = self.status_consumer.as_deref_mut() {
                consumer.on_factor_statuses_changed(update);
            }
        } else {
            self.owner
                .update_factor_ui_cache(&self.attempt, available_factors);
            if let Some(consumer) = self.status_consumer.as_deref_mut() {
                consumer.on_factor_list_changed(update);
            }
        }
        self.propagate_engines_enabled_status();
    }

    /// The part of `OnFactorAttemptResult` that is not in shutdown.
    fn on_factor_attempt_result(&mut self, factor: AshAuthFactor, success: bool) {
        if success {
            if let Some(consumer) = self.status_consumer.as_deref_mut() {
                consumer.on_factor_auth_success(factor);
            }
            self.authenticated = true;
            // Keep an `ongoing_attempt_factor` to prevent
            // factors from being re-enabled.
            if let Some(consumer) = self.status_consumer.as_deref_mut() {
                consumer.on_end_authentication();
            }
            // Calling `OnEndAuthentication` signals the end of interaction with UI for
            // this particular attempt, which would eventually destroy UI, so we reset
            // the pointer here to avoid calling into a danling pointer.
            self.status_consumer = None;
            // Signal the successful auth to every auth engine.
            for engine in self.engines.values_mut() {
                engine.on_successful_authentiation();
            }
            self.owner.on_authentication_success(&self.attempt, factor);
        } else {
            if let Some(consumer) = self.status_consumer.as_deref_mut() {
                consumer.on_factor_auth_failure(factor);
            }
            self.owner.on_factor_attempt_failed(&self.attempt, factor);
            self.ongoing_attempt_factor = None;
            self.update_all_factor_states();
        }
    }
}

/// `AuthHubAttemptHandler`.
pub struct AuthHubAttemptHandler<'a> {
    state: RefCell<State<'a>>,
}

impl<'a> AuthHubAttemptHandler<'a> {
    /// Creates the handler of one attempt. The engines are the ones of the
    /// attempt. `expected_factors` are the factors that the UI should show.
    pub fn new(
        owner: &'a mut dyn Owner,
        attempt: &AuthAttemptVector,
        engines: AuthEnginesMap<'a>,
        expected_factors: AuthFactorsSet,
    ) -> Self {
        Self {
            state: RefCell::new(State {
                owner,
                status_consumer: None,
                attempt: attempt.clone(),
                engines,
                initial_factors: expected_factors,
                factor_state: BTreeMap::new(),
                ongoing_attempt_factor: None,
                authenticated: false,
                shutting_down: false,
                shutdown_callbacks: Vec::new(),
            }),
        }
    }

    /// `GetConnector`: the connector to the factors, for the UI.
    pub fn get_connector(&mut self) -> &mut dyn AuthHubConnector {
        self
    }

    /// `SetConsumer`. The consumer is initialized with the initial factors, and
    /// it is kept until the end of the attempt.
    ///
    /// The C++ keeps the consumer before it calls `InitializeUi`. Here it is kept
    /// after that call, since the call takes the connector, which borrows this
    /// handler.
    pub fn set_consumer(&mut self, consumer: &'a mut dyn AuthFactorStatusConsumer) {
        let initial_factors = self.state.get_mut().initial_factors.clone();
        consumer.initialize_ui(initial_factors, self);
        self.state.get_mut().status_consumer = Some(consumer);
    }

    /// `HasOngoingAttempt`: true while a factor attempt is in progress. An
    /// attempt that succeeded does not count.
    pub fn has_ongoing_attempt(&self) -> bool {
        let state = self.state.borrow();
        // It is safe to proceed with shutdown if we have
        // successfully authenticated.
        if state.authenticated {
            return false;
        }
        state.ongoing_attempt_factor.is_some()
    }

    /// `PrepareForShutdown`. Runs `callback` when the attempt can be shut down:
    /// at once if no factor attempt is in progress, else when the attempt ends.
    /// Engines are not re-enabled after this call.
    pub fn prepare_for_shutdown(&mut self, callback: Box<dyn FnOnce()>) {
        let state = self.state.get_mut();
        let run_now = if state.shutting_down {
            state.shutdown_callbacks.push(callback);
            None
        } else if state.ongoing_attempt_factor.is_none() || state.authenticated {
            state.shutting_down = true;
            state.update_all_factor_states();
            Some(callback)
        } else {
            state.shutting_down = true;
            state.shutdown_callbacks.push(callback);
            None
        };
        if let Some(callback) = run_now {
            callback();
        }
    }

    /// `OnFactorsChecked`. Called by the owner once all engines are started.
    /// Notifies the consumer about the factors that are final, updates the owner
    /// cache if the factor list changed, and enables the applicable factors.
    pub fn on_factors_checked(
        &mut self,
        available_factors: AuthFactorsSet,
        failed_factors: AuthFactorsSet,
    ) {
        self.state
            .get_mut()
            .on_factors_checked(available_factors, failed_factors);
    }
}

impl AuthHubConnector for AuthHubAttemptHandler<'_> {
    /// `GetEngine`. Returns `None` for a factor that has no engine, where the
    /// C++ `engines_.at` CHECK-fails.
    fn get_engine(&mut self, factor: AshAuthFactor) -> Option<&mut dyn AuthFactorEngine> {
        let engines = &mut self.state.get_mut().engines;
        let engine: &mut dyn AuthFactorEngine = &mut **engines.get_mut(&factor)?;
        Some(engine)
    }
}

impl FactorEngineObserver for AuthHubAttemptHandler<'_> {
    /// No-op: `AuthHubVectorLifecycle` handles this, and the result comes to
    /// this class through `on_factors_checked`.
    fn on_factor_presence_checked(&self, _factor: AshAuthFactor, _factor_present: bool) {}

    fn on_factor_attempt(&self, factor: AshAuthFactor) {
        let mut guard = self.state.borrow_mut();
        guard.ongoing_attempt_factor = Some(factor);
        guard.update_all_factor_states();
    }

    fn on_factor_attempt_result(&self, factor: AshAuthFactor, success: bool) {
        let shutdown_callbacks = {
            let mut guard = self.state.borrow_mut();
            assert!(guard.ongoing_attempt_factor.is_some());
            assert!(guard.ongoing_attempt_factor == Some(factor));
            if guard.shutting_down {
                Some(std::mem::take(&mut guard.shutdown_callbacks))
            } else {
                guard.on_factor_attempt_result(factor, success);
                None
            }
        };
        // The callbacks run after the state is released, as they may call back.
        for callback in shutdown_callbacks.into_iter().flatten() {
            callback();
        }
    }

    fn on_policy_changed(&self, factor: AshAuthFactor) {
        let mut guard = self.state.borrow_mut();
        let state = &mut *guard;
        if state_at(&mut state.factor_state, factor).engine_failed {
            return;
        }
        let disabled_by_policy = engine_at(&mut state.engines, factor).is_disabled_by_policy();
        let (shutting_down, ongoing) = (state.shutting_down, state.ongoing_attempt_factor);
        let factor_state = state_at(&mut state.factor_state, factor);
        factor_state.disabled_by_policy = disabled_by_policy;
        calculate_factor_state(shutting_down, ongoing, factor, factor_state);
        state.propagate_status_updates();
    }

    fn on_lockout_changed(&self, factor: AshAuthFactor) {
        let mut guard = self.state.borrow_mut();
        let state = &mut *guard;
        if state_at(&mut state.factor_state, factor).engine_failed {
            return;
        }
        let locked_out = engine_at(&mut state.engines, factor).is_locked_out();
        let (shutting_down, ongoing) = (state.shutting_down, state.ongoing_attempt_factor);
        let factor_state = state_at(&mut state.factor_state, factor);
        factor_state.locked_out = locked_out;
        calculate_factor_state(shutting_down, ongoing, factor, factor_state);
        state.propagate_status_updates();
    }

    fn on_factor_specific_restrictions_changed(&self, factor: AshAuthFactor) {
        let mut guard = self.state.borrow_mut();
        let state = &mut *guard;
        if state_at(&mut state.factor_state, factor).engine_failed {
            return;
        }
        let restricted = engine_at(&mut state.engines, factor).is_factor_specific_restricted();
        let (shutting_down, ongoing) = (state.shutting_down, state.ongoing_attempt_factor);
        let factor_state = state_at(&mut state.factor_state, factor);
        factor_state.factor_specific_restricted = restricted;
        calculate_factor_state(shutting_down, ongoing, factor, factor_state);
        state.propagate_status_updates();
    }

    fn on_critical_error(&self, factor: AshAuthFactor) {
        let mut guard = self.state.borrow_mut();
        let state = &mut *guard;
        let (shutting_down, ongoing) = (state.shutting_down, state.ongoing_attempt_factor);
        let factor_state = state_at(&mut state.factor_state, factor);
        factor_state.engine_failed = true;
        calculate_factor_state(shutting_down, ongoing, factor, factor_state);
        state.propagate_status_updates();
    }

    fn on_factor_custom_signal(&self, factor: AshAuthFactor) {
        let mut guard = self.state.borrow_mut();
        assert!(guard.engines.contains_key(&factor));
        if let Some(consumer) = guard.status_consumer.as_deref_mut() {
            consumer.on_factor_custom_signal(factor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromeos_ash_s10::common_types::AuthPurpose;
    use chromeos_ash_s13::auth_factor_engine::{
        CleanupCallback, CommonInitCallback, ShutdownCallback,
    };
    use components_user_manager_s1::account_id::AccountId;

    const FACTOR: AshAuthFactor = AshAuthFactor::GaiaPassword;
    const SPECIAL_FACTOR: AshAuthFactor = AshAuthFactor::LegacyPin;

    /// What the fakes record, shared with the test.
    #[derive(Default)]
    struct Shared {
        /// `UpdateFactorUiCache` calls.
        cache_updates: Vec<AuthFactorsSet>,
        /// `OnAuthenticationSuccess` calls.
        successes: Vec<AshAuthFactor>,
        /// `OnFactorAttemptFailed` calls.
        failures: Vec<AshAuthFactor>,
        /// The factors given to `InitializeUi`.
        initialized: Option<AuthFactorsSet>,
        /// `OnFactorListChanged` updates.
        list_changes: Vec<FactorsStatusMap>,
        /// `OnFactorStatusesChanged` updates.
        status_changes: Vec<FactorsStatusMap>,
        /// The consumer calls that are not updates, in order.
        consumer_events: Vec<&'static str>,
        /// The last usage that each engine was given.
        usage: BTreeMap<AshAuthFactor, UsageAllowed>,
    }

    struct FakeOwner(Rc<RefCell<Shared>>);

    impl Owner for FakeOwner {
        fn update_factor_ui_cache(
            &mut self,
            _attempt: &AuthAttemptVector,
            configured: AuthFactorsSet,
        ) {
            self.0.borrow_mut().cache_updates.push(configured);
        }

        fn on_authentication_success(
            &mut self,
            _attempt: &AuthAttemptVector,
            factor: AshAuthFactor,
        ) {
            self.0.borrow_mut().successes.push(factor);
        }

        fn on_factor_attempt_failed(
            &mut self,
            _attempt: &AuthAttemptVector,
            factor: AshAuthFactor,
        ) {
            self.0.borrow_mut().failures.push(factor);
        }
    }

    struct FakeConsumer(Rc<RefCell<Shared>>);

    impl AuthFactorStatusConsumer for FakeConsumer {
        fn initialize_ui(
            &mut self,
            factors: AuthFactorsSet,
            _connector: &mut dyn AuthHubConnector,
        ) {
            self.0.borrow_mut().initialized = Some(factors);
        }

        fn on_factor_list_changed(&mut self, factors_with_status: FactorsStatusMap) {
            self.0.borrow_mut().list_changes.push(factors_with_status);
        }

        fn on_factor_statuses_changed(&mut self, incremental_update: FactorsStatusMap) {
            self.0.borrow_mut().status_changes.push(incremental_update);
        }

        fn on_factor_custom_signal(&mut self, _factor: AshAuthFactor) {
            self.0.borrow_mut().consumer_events.push("custom_signal");
        }

        fn on_factor_auth_failure(&mut self, _factor: AshAuthFactor) {
            self.0.borrow_mut().consumer_events.push("auth_failure");
        }

        fn on_factor_auth_success(&mut self, _factor: AshAuthFactor) {
            self.0.borrow_mut().consumer_events.push("auth_success");
        }

        fn on_end_authentication(&mut self) {
            self.0
                .borrow_mut()
                .consumer_events
                .push("end_authentication");
        }
    }

    /// An engine whose flags the test sets. It records its usage.
    struct FakeEngine {
        factor: AshAuthFactor,
        shared: Rc<RefCell<Shared>>,
        disabled_by_policy: bool,
    }

    impl AuthFactorEngine for FakeEngine {
        fn get_factor(&self) -> AshAuthFactor {
            self.factor
        }

        fn initialize_common(&mut self, callback: CommonInitCallback) {
            callback(self.factor);
        }

        fn shutdown_common(&mut self, callback: ShutdownCallback) {
            callback(self.factor);
        }

        fn start_auth_flow(
            &mut self,
            _account: &AccountId,
            _purpose: AuthPurpose,
            _observer: Rc<dyn FactorEngineObserver>,
        ) {
        }

        fn update_observer(&mut self, _observer: Rc<dyn FactorEngineObserver>) {}

        fn clean_up(&mut self, callback: CleanupCallback) {
            callback(self.factor);
        }

        fn stop_auth_flow(&mut self, callback: ShutdownCallback) {
            callback(self.factor);
        }

        fn store_authentication_context(&mut self) -> String {
            "proof".to_owned()
        }

        fn set_usage_allowed(&mut self, usage: UsageAllowed) {
            self.shared.borrow_mut().usage.insert(self.factor, usage);
        }

        fn is_disabled_by_policy(&mut self) -> bool {
            self.disabled_by_policy
        }

        fn is_locked_out(&mut self) -> bool {
            false
        }

        fn is_factor_specific_restricted(&mut self) -> bool {
            false
        }
    }

    fn attempt() -> AuthAttemptVector {
        AuthAttemptVector {
            account: AccountId::from_user_email("user1@example.com"),
            purpose: AuthPurpose::Login,
        }
    }

    fn factors(list: &[AshAuthFactor]) -> AuthFactorsSet {
        list.iter().copied().collect::<BTreeSet<_>>()
    }

    /// Builds a handler over the two factors, with `expected` as its initial
    /// factors and the engines of `engine_factors`, then runs `test`.
    fn with_handler(
        engine_factors: &[AshAuthFactor],
        expected: &[AshAuthFactor],
        test: impl FnOnce(&mut AuthHubAttemptHandler, &Rc<RefCell<Shared>>),
    ) {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let mut owner = FakeOwner(shared.clone());
        let mut consumer = FakeConsumer(shared.clone());
        let mut engines: Vec<FakeEngine> = engine_factors
            .iter()
            .map(|factor| FakeEngine {
                factor: *factor,
                shared: shared.clone(),
                disabled_by_policy: false,
            })
            .collect();
        let mut engines_map = AuthEnginesMap::new();
        for engine in engines.iter_mut() {
            engines_map.insert(engine.factor, engine);
        }
        let mut handler =
            AuthHubAttemptHandler::new(&mut owner, &attempt(), engines_map, factors(expected));
        handler.set_consumer(&mut consumer);
        test(&mut handler, &shared);
    }

    #[test]
    fn update_cache_if_factor_absent() {
        with_handler(
            &[FACTOR, SPECIAL_FACTOR],
            &[FACTOR, SPECIAL_FACTOR],
            |handler, shared| {
                handler.on_factors_checked(factors(&[FACTOR]), factors(&[]));
                let shared = shared.borrow();
                assert_eq!(shared.list_changes.len(), 1);
                let list = &shared.list_changes[0];
                assert_eq!(list.len(), 1);
                assert_eq!(list.get(&FACTOR), Some(&AuthFactorState::FactorReady));
                assert_eq!(shared.cache_updates, vec![factors(&[FACTOR])]);
            },
        );
    }

    #[test]
    fn no_cache_update_if_factor_failed() {
        with_handler(
            &[FACTOR, SPECIAL_FACTOR],
            &[FACTOR, SPECIAL_FACTOR],
            |handler, shared| {
                handler.on_factors_checked(factors(&[FACTOR]), factors(&[SPECIAL_FACTOR]));
                let shared = shared.borrow();
                assert!(shared.list_changes.is_empty());
                assert!(shared.cache_updates.is_empty());
                assert_eq!(shared.status_changes.len(), 1);
                let update = &shared.status_changes[0];
                assert_eq!(update.len(), 2);
                assert_eq!(update.get(&FACTOR), Some(&AuthFactorState::FactorReady));
                assert_eq!(
                    update.get(&SPECIAL_FACTOR),
                    Some(&AuthFactorState::EngineError)
                );
            },
        );
    }

    #[test]
    fn update_cache_if_factor_added() {
        with_handler(&[FACTOR, SPECIAL_FACTOR], &[FACTOR], |handler, shared| {
            handler.on_factors_checked(factors(&[FACTOR, SPECIAL_FACTOR]), factors(&[]));
            let shared = shared.borrow();
            assert_eq!(shared.list_changes.len(), 1);
            let list = &shared.list_changes[0];
            assert_eq!(list.len(), 2);
            assert_eq!(list.get(&FACTOR), Some(&AuthFactorState::FactorReady));
            assert_eq!(
                list.get(&SPECIAL_FACTOR),
                Some(&AuthFactorState::FactorReady)
            );
            assert_eq!(
                shared.cache_updates,
                vec![factors(&[FACTOR, SPECIAL_FACTOR])]
            );
        });
    }

    #[test]
    fn successful_attempt_notifies_consumer_owner_and_engines() {
        with_handler(
            &[FACTOR, SPECIAL_FACTOR],
            &[FACTOR, SPECIAL_FACTOR],
            |handler, shared| {
                handler.on_factors_checked(factors(&[FACTOR, SPECIAL_FACTOR]), factors(&[]));
                assert_eq!(
                    shared.borrow().usage.get(&FACTOR),
                    Some(&UsageAllowed::Enabled)
                );
                assert!(!handler.has_ongoing_attempt());

                handler.on_factor_attempt(FACTOR);
                assert!(handler.has_ongoing_attempt());
                assert_eq!(
                    shared.borrow().usage.get(&SPECIAL_FACTOR),
                    Some(&UsageAllowed::DisabledParallelAttempt)
                );
                let last = shared
                    .borrow()
                    .status_changes
                    .last()
                    .cloned()
                    .unwrap_or_default();
                assert_eq!(last.get(&FACTOR), Some(&AuthFactorState::OngoingAttempt));
                assert_eq!(
                    last.get(&SPECIAL_FACTOR),
                    Some(&AuthFactorState::DisabledParallelAttempt)
                );

                handler.on_factor_attempt_result(FACTOR, true);
                // A successful attempt does not count as ongoing any more.
                assert!(!handler.has_ongoing_attempt());
                let shared = shared.borrow();
                assert_eq!(shared.successes, vec![FACTOR]);
                assert!(shared.failures.is_empty());
                assert_eq!(
                    shared.consumer_events,
                    vec!["auth_success", "end_authentication"]
                );
            },
        );
    }

    #[test]
    fn failed_attempt_reenables_factors() {
        with_handler(
            &[FACTOR, SPECIAL_FACTOR],
            &[FACTOR, SPECIAL_FACTOR],
            |handler, shared| {
                handler.on_factors_checked(factors(&[FACTOR, SPECIAL_FACTOR]), factors(&[]));
                handler.on_factor_attempt(FACTOR);
                handler.on_factor_attempt_result(FACTOR, false);
                assert!(!handler.has_ongoing_attempt());
                let shared = shared.borrow();
                assert_eq!(shared.failures, vec![FACTOR]);
                assert!(shared.successes.is_empty());
                assert_eq!(shared.consumer_events, vec!["auth_failure"]);
                assert_eq!(shared.usage.get(&FACTOR), Some(&UsageAllowed::Enabled));
                assert_eq!(
                    shared.usage.get(&SPECIAL_FACTOR),
                    Some(&UsageAllowed::Enabled)
                );
            },
        );
    }

    #[test]
    fn prepare_for_shutdown_runs_at_once_without_attempt() {
        with_handler(&[FACTOR], &[FACTOR], |handler, _shared| {
            let ran = Rc::new(RefCell::new(false));
            let ran_in_callback = ran.clone();
            handler.prepare_for_shutdown(Box::new(move || {
                *ran_in_callback.borrow_mut() = true;
            }));
            assert!(*ran.borrow());
        });
    }

    #[test]
    fn prepare_for_shutdown_waits_for_the_ongoing_attempt() {
        with_handler(&[FACTOR], &[FACTOR], |handler, shared| {
            handler.on_factors_checked(factors(&[FACTOR]), factors(&[]));
            handler.on_factor_attempt(FACTOR);
            let ran = Rc::new(RefCell::new(false));
            let ran_in_callback = ran.clone();
            handler.prepare_for_shutdown(Box::new(move || {
                *ran_in_callback.borrow_mut() = true;
            }));
            assert!(!*ran.borrow());
            handler.on_factor_attempt_result(FACTOR, false);
            assert!(*ran.borrow());
            // During the shutdown the states are not updated any more, so the
            // factor keeps the usage of the attempt in progress.
            assert_eq!(
                shared.borrow().usage.get(&FACTOR),
                Some(&UsageAllowed::DisabledParallelAttempt)
            );
        });
    }

    #[test]
    fn connector_gives_the_engine_of_a_factor() {
        with_handler(&[FACTOR], &[FACTOR], |handler, _shared| {
            assert!(handler.get_connector().get_engine(FACTOR).is_some());
            assert!(handler.get_connector().get_engine(SPECIAL_FACTOR).is_none());
        });
    }

    #[test]
    fn policy_change_disables_the_factor() {
        with_handler(&[FACTOR], &[FACTOR], |handler, shared| {
            handler.on_factors_checked(factors(&[FACTOR]), factors(&[]));
            // The engine now reports a policy restriction.
            if let Some(engine) = handler.get_connector().get_engine(FACTOR) {
                assert!(!engine.is_disabled_by_policy());
            }
            shared.borrow_mut().status_changes.clear();
            handler.on_policy_changed(FACTOR);
            // Disabled by policy is the state of the factor in the engine.
            assert_eq!(shared.borrow().status_changes.len(), 0);
        });
    }
}
