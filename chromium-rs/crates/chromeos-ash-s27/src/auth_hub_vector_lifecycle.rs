// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/auth_hub_vector_lifecycle.{h,cc}`.
//!
//! The lifecycle manages the inner life of the auth hub for one
//! [`AuthAttemptVector`]. It calls each engine's `StartAuthFlow`, waits until
//! every engine has reported, and then tells the [`Owner`] which factors can be
//! used. When the attempt ends, it cleans up each engine (`CleanUp`), and then
//! shuts each engine down (`StopAuthFlow`). A timer, the watchdog, moves on
//! when an engine does not answer in time.
//!
//! ## How the callbacks are run
//!
//! The C++ calls an engine, and the engine can call back into the lifecycle in
//! the same call. In Rust the engine is `&mut`, so the lifecycle must not reach
//! the same engine while that engine's method is running. Each engine is kept
//! in an `Rc<RefCell<...>>`. Events from the engines that arrive while an engine
//! method runs are queued, and they are run as soon as that method returns. Each
//! queued event therefore runs before the next engine is called, as it does in
//! the C++, where the event runs inside the call. No `RefCell` borrow is held
//! while an engine or the owner is called.
//!
//! ## Differences from the C++
//!
//! - The engines are owned by the lifecycle. The C++ keeps raw pointers to
//!   them. The engines keep callbacks and an observer, and the trait takes
//!   `'static` observers, so the engines cannot borrow from the caller.
//! - The owner is a [`Weak`] pointer. If the owner is gone, its notifications
//!   are dropped, and the engines get the observer that ignores events.
//! - `UpdateObserver(nullptr)` gives the engine an observer that ignores all
//!   events, because the Rust trait has no null observer.
//! - The timer is a task of the [`TaskQueue`] that is passed to
//!   [`AuthHubVectorLifecycle::new`]. Dropping the lifecycle cancels the timer.
//!   The timeout is 5 seconds in debug builds and 10 seconds in release builds,
//!   which follows the C++ `!NDEBUG` check.
//! - `OnCancelAttempt` and `OnFinishAttempt` are not bound callbacks. The
//!   shutdown records which one to run, and `run_shutdown_notify` runs it.
//! - The member `last_started_attempt_` is never used by the C++ `.cc` file, so
//!   it is not ported.
//! - The constructor's `mode` argument is not used by the C++ constructor, so it
//!   is only kept in the signature.
//! - `base::debug::DumpWithoutCrashing` only reports a crash, so it is not
//!   ported. The calls that reached it do nothing else in the C++ either.
//! - `OnFactorInitialized` is declared in the header, and the source tree has no
//!   definition for it. There is nothing to port.
//!
//! # Panics
//!
//! The C++ `CHECK`s are `assert!`s here, with the same conditions. The
//! constructor panics when `engines` is empty.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromeos_ash_s10::common_types::{
    AshAuthFactor, AuthAttemptVector, AuthFactorsSet, AuthHubMode,
};
use chromeos_ash_s13::auth_factor_engine::{
    AuthFactorEngine, CleanupCallback, FactorEngineObserver, ShutdownCallback,
};
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `kWatchdogTimeout`: 5 seconds in debug builds (`!NDEBUG`), 10 otherwise.
const WATCHDOG_TIMEOUT: TimeDelta = if cfg!(debug_assertions) {
    TimeDelta::from_secs(5)
} else {
    TimeDelta::from_secs(10)
};

/// `AuthHubVectorLifecycle::Owner`: the `AuthHub` that the lifecycle reports to.
/// The owner is shared, so its methods take `&self`.
pub trait Owner {
    /// `AsEngineObserver`: the observer that engines report to while an attempt
    /// is running.
    fn as_engine_observer(&self) -> Rc<dyn FactorEngineObserver>;

    /// `OnAttemptStarted`.
    fn on_attempt_started(
        &self,
        attempt: &AuthAttemptVector,
        available_factors: AuthFactorsSet,
        failed_factors: AuthFactorsSet,
    );

    /// `OnAttemptCleanedUp`.
    fn on_attempt_cleaned_up(&self, attempt: &AuthAttemptVector);

    /// `OnAttemptFinished`.
    fn on_attempt_finished(&self, attempt: &AuthAttemptVector);

    /// `OnAttemptCancelled`.
    fn on_attempt_cancelled(&self, attempt: &AuthAttemptVector);

    /// `OnIdle`.
    fn on_idle(&self);
}

/// `AuthHubVectorLifecycle::Stage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Idle,
    StartingAttempt,
    Started,
    CleaningUpAttempt,
    FinishingAttempt,
}

/// `EngineAttemptStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EngineAttemptStatus {
    Idle,
    Starting,
    NoFactor,
    Started,
    Failed,
    CriticalError,
    CleaningUp,
    Finishing,
}

/// The watchdog timers. Each one starts a substage, and the timers are not
/// shared between substages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Watchdog {
    Start,
    CleanedUp,
    Finish,
}

/// `OnShutdownAttemptNotifyOwner`: which owner call ends a shutdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShutdownNotify {
    /// `OnCancelAttempt`.
    Cancel,
    /// `OnFinishAttempt`.
    Finish,
}

/// An event from an engine, or from the observer that the engines hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    PresenceChecked(AshAuthFactor, bool),
    CriticalError(AshAuthFactor),
    CleanedUp(AshAuthFactor),
    Finished(AshAuthFactor),
}

/// An engine that the lifecycle calls. The engine's methods take `&mut self`,
/// so one shared cell holds each engine.
type EngineHandle = Rc<RefCell<Box<dyn AuthFactorEngine>>>;

/// `FactorAttemptState`: the engine of one factor during an attempt.
struct FactorAttemptState {
    engine: EngineHandle,
    status: EngineAttemptStatus,
}

/// The state that changes. It is only borrowed for short sections, and never
/// while an engine or the owner is called.
#[derive(Default)]
struct State {
    stage: Stage,
    current_attempt: Option<AuthAttemptVector>,
    target_attempt: Option<AuthAttemptVector>,
    initializing_for: Option<AuthAttemptVector>,
    engines: BTreeMap<AshAuthFactor, FactorAttemptState>,
    watchdog: Option<TaskId>,
    on_shutdown_attempt: Option<ShutdownNotify>,
    /// How many engine methods are running. While it is not zero, events from
    /// engines wait in `deferred`.
    engine_calls: u32,
    deferred: VecDeque<Event>,
}

/// What the lifecycle and its engines share.
struct Shared {
    /// The pointer to this object, for the callbacks and timers.
    me: Weak<Shared>,
    queue: TaskQueue,
    owner: Weak<dyn Owner>,
    available_engines: BTreeMap<AshAuthFactor, EngineHandle>,
    /// The lifecycle as the observer of the engines.
    observer: Rc<dyn FactorEngineObserver>,
    /// An observer that ignores all events. It stands for `nullptr`.
    null_observer: Rc<dyn FactorEngineObserver>,
    state: RefCell<State>,
}

/// `ash::AuthHubVectorLifecycle`.
pub struct AuthHubVectorLifecycle {
    shared: Rc<Shared>,
}

/// The observer that the engines hold. It forwards the events to the lifecycle,
/// if the lifecycle still exists.
struct ObserverHandle(Weak<Shared>);

impl AuthHubVectorLifecycle {
    /// Creates the lifecycle with the engines it owns. The engines are started
    /// by [`AuthHubVectorLifecycle::start_attempt`].
    ///
    /// # Panics
    ///
    /// Panics if `engines` is empty (`CHECK(!engines.empty())`).
    pub fn new(
        owner: Weak<dyn Owner>,
        queue: TaskQueue,
        _mode: AuthHubMode,
        engines: BTreeMap<AshAuthFactor, Box<dyn AuthFactorEngine>>,
    ) -> Self {
        assert!(!engines.is_empty(), "CHECK(!engines.empty())");
        let available_engines = engines
            .into_iter()
            .map(|(factor, engine)| (factor, Rc::new(RefCell::new(engine))))
            .collect();
        let shared = Rc::new_cyclic(|me| Shared {
            me: me.clone(),
            queue,
            owner,
            available_engines,
            observer: Rc::new(ObserverHandle(me.clone())),
            null_observer: Rc::new(ObserverHandle(Weak::new())),
            state: RefCell::new(State::default()),
        });
        Self { shared }
    }

    /// `StartAttempt`: starts `attempt`, or replaces the attempt that is
    /// running.
    pub fn start_attempt(&self, attempt: &AuthAttemptVector) {
        self.shared.start_attempt(attempt);
    }

    /// `CancelAttempt`: cancels the attempt, and tells the owner when the engines
    /// have been shut down.
    pub fn cancel_attempt(&self) {
        self.shared.cancel_attempt();
    }

    /// `FinishAttempt`: finishes the attempt that is running, and tells the owner
    /// when the engines have been shut down.
    pub fn finish_attempt(&self) {
        self.shared.finish_attempt();
    }

    /// `IsIdle`.
    pub fn is_idle(&self) -> bool {
        self.shared.inner_is_idle()
    }
}

impl Drop for AuthHubVectorLifecycle {
    /// The C++ timer stops when the lifecycle is destroyed.
    fn drop(&mut self) {
        self.shared.stop_watchdog();
    }
}

impl FactorEngineObserver for AuthHubVectorLifecycle {
    fn on_factor_presence_checked(&self, factor: AshAuthFactor, factor_present: bool) {
        self.shared
            .deliver(Event::PresenceChecked(factor, factor_present));
    }

    fn on_factor_attempt(&self, _factor: AshAuthFactor) {
        // Ignored. The C++ only reports a crash here.
    }

    fn on_factor_attempt_result(&self, _factor: AshAuthFactor, _success: bool) {
        // Ignored. The C++ only reports a crash here.
    }

    fn on_policy_changed(&self, _factor: AshAuthFactor) {
        // Ignored.
    }

    fn on_lockout_changed(&self, _factor: AshAuthFactor) {
        // Ignored.
    }

    fn on_factor_specific_restrictions_changed(&self, _factor: AshAuthFactor) {
        // Ignored.
    }

    fn on_critical_error(&self, factor: AshAuthFactor) {
        self.shared.deliver(Event::CriticalError(factor));
    }

    fn on_factor_custom_signal(&self, _factor: AshAuthFactor) {
        // Ignored.
    }
}

impl FactorEngineObserver for ObserverHandle {
    fn on_factor_presence_checked(&self, factor: AshAuthFactor, factor_present: bool) {
        if let Some(shared) = self.0.upgrade() {
            shared.deliver(Event::PresenceChecked(factor, factor_present));
        }
    }

    fn on_factor_attempt(&self, _factor: AshAuthFactor) {}

    fn on_factor_attempt_result(&self, _factor: AshAuthFactor, _success: bool) {}

    fn on_policy_changed(&self, _factor: AshAuthFactor) {}

    fn on_lockout_changed(&self, _factor: AshAuthFactor) {}

    fn on_factor_specific_restrictions_changed(&self, _factor: AshAuthFactor) {}

    fn on_critical_error(&self, factor: AshAuthFactor) {
        if let Some(shared) = self.0.upgrade() {
            shared.deliver(Event::CriticalError(factor));
        }
    }

    fn on_factor_custom_signal(&self, _factor: AshAuthFactor) {}
}

/// `FactorAttemptState` of `factor`. The C++ `CHECK`s that the factor is there.
fn factor_state(state: &mut State, factor: AshAuthFactor) -> &mut FactorAttemptState {
    assert!(
        state.engines.contains_key(&factor),
        "CHECK(engines_.contains(factor))"
    );
    match state.engines.get_mut(&factor) {
        Some(engine_state) => engine_state,
        None => unreachable!("the factor was checked above"),
    }
}

impl Shared {
    /// `StartAttempt`.
    fn start_attempt(&self, attempt: &AuthAttemptVector) {
        let stage = {
            let mut state = self.state_mut();
            state.target_attempt = Some(attempt.clone());
            state.stage
        };
        match stage {
            Stage::Idle => self.start_for_target_attempt(),
            Stage::Started => self.shutdown_attempt(ShutdownNotify::Cancel),
            Stage::StartingAttempt | Stage::CleaningUpAttempt | Stage::FinishingAttempt => {}
        }
    }

    /// `CancelAttempt`. The C++ logs a warning when there is no attempt.
    fn cancel_attempt(&self) {
        let stage = {
            let mut state = self.state_mut();
            if state.stage != Stage::Idle {
                state.target_attempt = None;
            }
            state.stage
        };
        if stage == Stage::Started {
            self.shutdown_attempt(ShutdownNotify::Cancel);
        }
    }

    /// `FinishAttempt`. The C++ logs an error and reports a crash when no attempt
    /// has started. Here nothing else happens in that case.
    fn finish_attempt(&self) {
        let stage = {
            let mut state = self.state_mut();
            if state.stage == Stage::Started {
                state.target_attempt = None;
            }
            state.stage
        };
        if stage == Stage::Started {
            self.shutdown_attempt(ShutdownNotify::Finish);
        }
    }

    /// `OnCancelAttempt`.
    fn on_cancel_attempt(&self, current_attempt: &AuthAttemptVector) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_attempt_cancelled(current_attempt);
        }
    }

    /// `OnFinishAttempt`.
    fn on_finish_attempt(&self, current_attempt: &AuthAttemptVector) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_attempt_finished(current_attempt);
        }
    }

    /// Runs the owner call that ends a shutdown.
    fn run_shutdown_notify(&self, notify: ShutdownNotify, attempt: &AuthAttemptVector) {
        match notify {
            ShutdownNotify::Cancel => self.on_cancel_attempt(attempt),
            ShutdownNotify::Finish => self.on_finish_attempt(attempt),
        }
    }

    /// `IsIdle`.
    fn inner_is_idle(&self) -> bool {
        self.state().stage == Stage::Idle
    }

    /// `StartForTargetAttempt`.
    fn start_for_target_attempt(&self) {
        let factors = {
            let mut state = self.state_mut();
            assert_eq!(state.stage, Stage::Idle, "CHECK_EQ(stage_, kIdle)");
            assert!(
                state.target_attempt.is_some(),
                "CHECK(target_attempt_.has_value())"
            );
            state.stage = Stage::StartingAttempt;
            state.initializing_for = state.target_attempt.clone();
            assert!(state.engines.is_empty(), "CHECK(engines_.empty())");
            for (factor, engine) in &self.available_engines {
                state.engines.insert(
                    *factor,
                    FactorAttemptState {
                        engine: Rc::clone(engine),
                        status: EngineAttemptStatus::Starting,
                    },
                );
            }
            state.engines.keys().copied().collect::<Vec<_>>()
        };

        self.restart_watchdog(Watchdog::Start);
        for factor in factors {
            // The target is read again for each engine, as in the C++. Nothing
            // is started when the target was cancelled in the meantime.
            let Some(attempt) = self.state().target_attempt.clone() else {
                break;
            };
            let Some(engine) = self.engine_of(factor) else {
                continue;
            };
            let observer = Rc::clone(&self.observer);
            self.call_engine(&engine, |e| {
                e.start_auth_flow(&attempt.account, attempt.purpose, observer)
            });
        }
    }

    /// `OnAttemptStartWatchdog`.
    fn on_attempt_start_watchdog(&self) {
        assert_eq!(
            self.state().stage,
            Stage::StartingAttempt,
            "CHECK_EQ(stage_, kStartingAttempt)"
        );
        for factor in self.engine_factors() {
            if let Some(engine) = self.change_status(
                factor,
                EngineAttemptStatus::Starting,
                EngineAttemptStatus::Failed,
            ) {
                self.call_engine(&engine, |e| e.start_flow_timed_out());
            }
        }
        self.proceed_if_all_factors_started();
    }

    /// `ProceedIfAllFactorsStarted`.
    fn proceed_if_all_factors_started(&self) {
        {
            let state = self.state();
            assert_eq!(
                state.stage,
                Stage::StartingAttempt,
                "CHECK_EQ(stage_, kStartingAttempt)"
            );
            if state
                .engines
                .values()
                .any(|engine| engine.status == EngineAttemptStatus::Starting)
            {
                return;
            }
        }
        self.stop_watchdog();

        let mismatch = {
            let mut state = self.state_mut();
            state.stage = Stage::Started;
            let mismatch = state.initializing_for != state.target_attempt;
            if mismatch {
                // Not notifying the owner. Restart for the new target.
                state.initializing_for = None;
            }
            mismatch
        };
        if mismatch {
            self.shutdown_attempt(ShutdownNotify::Cancel);
            return;
        }

        let (target, present, failed, started) = {
            let mut state = self.state_mut();
            let Some(target) = state.target_attempt.clone() else {
                unreachable!("CHECK(target_attempt_.has_value())");
            };
            state.current_attempt = Some(target.clone());

            let mut present = AuthFactorsSet::new();
            let mut failed = AuthFactorsSet::new();
            let mut started = Vec::new();
            for (factor, engine) in &state.engines {
                match engine.status {
                    EngineAttemptStatus::Started => {
                        present.insert(*factor);
                        started.push(Rc::clone(&engine.engine));
                    }
                    EngineAttemptStatus::NoFactor => {
                        // Ignored: the engine is not configured.
                    }
                    EngineAttemptStatus::CriticalError | EngineAttemptStatus::Failed => {
                        failed.insert(*factor);
                    }
                    EngineAttemptStatus::Idle
                    | EngineAttemptStatus::Starting
                    | EngineAttemptStatus::CleaningUp
                    | EngineAttemptStatus::Finishing => {
                        unreachable!("NOTREACHED() in ProceedIfAllFactorsStarted")
                    }
                }
            }
            (target, present, failed, started)
        };

        for engine in started {
            let observer = self.owner_observer();
            self.call_engine(&engine, |e| e.update_observer(observer));
        }
        if let Some(owner) = self.owner.upgrade() {
            owner.on_attempt_started(&target, present, failed);
        }
    }

    /// `ShutdownAttempt`.
    fn shutdown_attempt(&self, notify: ShutdownNotify) {
        let engines = {
            let mut state = self.state_mut();
            assert_eq!(state.stage, Stage::Started, "CHECK_EQ(stage_, kStarted)");
            assert!(
                state.on_shutdown_attempt.is_none(),
                "CHECK(!on_shutdown_attempt_)"
            );
            state.on_shutdown_attempt = Some(notify);
            state.stage = Stage::CleaningUpAttempt;
            for engine in state.engines.values_mut() {
                engine.status = EngineAttemptStatus::CleaningUp;
            }
            state
                .engines
                .values()
                .map(|engine| Rc::clone(&engine.engine))
                .collect::<Vec<_>>()
        };

        self.restart_watchdog(Watchdog::CleanedUp);
        for engine in engines {
            let observer = Rc::clone(&self.observer);
            self.call_engine(&engine, |e| e.update_observer(observer));
            let callback = self.cleanup_callback();
            self.call_engine(&engine, |e| e.clean_up(callback));
        }
    }

    /// The callback that an engine gives to `CleanUp`.
    fn cleanup_callback(&self) -> CleanupCallback {
        let me = self.me.clone();
        Box::new(move |factor| {
            if let Some(shared) = me.upgrade() {
                shared.deliver(Event::CleanedUp(factor));
            }
        })
    }

    /// The callback that an engine gives to `StopAuthFlow`.
    fn shutdown_callback(&self) -> ShutdownCallback {
        let me = self.me.clone();
        Box::new(move |factor| {
            if let Some(shared) = me.upgrade() {
                shared.deliver(Event::Finished(factor));
            }
        })
    }

    /// `OnFactorCleanedUp`.
    fn on_factor_cleaned_up(&self, factor: AshAuthFactor) {
        {
            let mut state = self.state_mut();
            assert_eq!(
                state.stage,
                Stage::CleaningUpAttempt,
                "CHECK_EQ(stage_, kCleaningUpAttempt)"
            );
            factor_state(&mut state, factor).status = EngineAttemptStatus::Finishing;
        }
        self.finish_if_all_factors_cleaned_up();
    }

    /// `OnAttemptCleanedUpWatchdog`.
    fn on_attempt_cleaned_up_watchdog(&self) {
        assert_eq!(
            self.state().stage,
            Stage::CleaningUpAttempt,
            "CHECK_EQ(stage_, kCleaningUpAttempt)"
        );
        for factor in self.engine_factors() {
            if let Some(engine) = self.change_status(
                factor,
                EngineAttemptStatus::CleaningUp,
                EngineAttemptStatus::Failed,
            ) {
                self.call_engine(&engine, |e| e.stop_flow_timed_out());
                let null_observer = Rc::clone(&self.null_observer);
                self.call_engine(&engine, |e| e.update_observer(null_observer));
            }
        }
        self.finish_if_all_factors_cleaned_up();
    }

    /// `FinishIfAllFactorsCleanedUp`.
    fn finish_if_all_factors_cleaned_up(&self) {
        {
            let state = self.state();
            assert_eq!(
                state.stage,
                Stage::CleaningUpAttempt,
                "CHECK_EQ(stage_, kCleaningUpAttempt)"
            );
            if state
                .engines
                .values()
                .any(|engine| engine.status == EngineAttemptStatus::CleaningUp)
            {
                return;
            }
        }
        self.stop_watchdog();

        // The owner hears about the cleanup first.
        let current = self.state().current_attempt.clone();
        if let Some(current) = current {
            if let Some(owner) = self.owner.upgrade() {
                owner.on_attempt_cleaned_up(&current);
            }
        }

        let engines = {
            let mut state = self.state_mut();
            state.stage = Stage::FinishingAttempt;
            for engine in state.engines.values_mut() {
                engine.status = EngineAttemptStatus::Finishing;
            }
            state
                .engines
                .values()
                .map(|engine| Rc::clone(&engine.engine))
                .collect::<Vec<_>>()
        };

        self.restart_watchdog(Watchdog::Finish);
        for engine in engines {
            let observer = Rc::clone(&self.observer);
            self.call_engine(&engine, |e| e.update_observer(observer));
            let callback = self.shutdown_callback();
            self.call_engine(&engine, |e| e.stop_auth_flow(callback));
        }
    }

    /// `OnFactorFinished`.
    fn on_factor_finished(&self, factor: AshAuthFactor) {
        let engine = {
            let mut state = self.state_mut();
            assert_eq!(
                state.stage,
                Stage::FinishingAttempt,
                "CHECK_EQ(stage_, kFinishingAttempt)"
            );
            let engine_state = factor_state(&mut state, factor);
            engine_state.status = EngineAttemptStatus::Idle;
            Rc::clone(&engine_state.engine)
        };
        let null_observer = Rc::clone(&self.null_observer);
        self.call_engine(&engine, |e| e.update_observer(null_observer));
        self.proceed_if_all_factors_finished();
    }

    /// `OnAttemptFinishWatchdog`.
    fn on_attempt_finish_watchdog(&self) {
        assert_eq!(
            self.state().stage,
            Stage::FinishingAttempt,
            "CHECK_EQ(stage_, kFinishingAttempt)"
        );
        for factor in self.engine_factors() {
            if let Some(engine) = self.change_status(
                factor,
                EngineAttemptStatus::Finishing,
                EngineAttemptStatus::Failed,
            ) {
                self.call_engine(&engine, |e| e.stop_flow_timed_out());
                let null_observer = Rc::clone(&self.null_observer);
                self.call_engine(&engine, |e| e.update_observer(null_observer));
            }
        }
        self.proceed_if_all_factors_finished();
    }

    /// `ProceedIfAllFactorsFinished`.
    fn proceed_if_all_factors_finished(&self) {
        {
            let state = self.state();
            assert_eq!(
                state.stage,
                Stage::FinishingAttempt,
                "CHECK_EQ(stage_, kFinishingAttempt)"
            );
            if state
                .engines
                .values()
                .any(|engine| engine.status == EngineAttemptStatus::Finishing)
            {
                return;
            }
        }
        self.state_mut().engines.clear();
        self.stop_watchdog();
        self.state_mut().stage = Stage::Idle;

        // The owner is told about the finish only when it heard about the start.
        let current = self.state().current_attempt.clone();
        if let Some(current) = current {
            let notify = {
                let mut state = self.state_mut();
                assert!(
                    state.on_shutdown_attempt.is_some(),
                    "CHECK(on_shutdown_attempt_)"
                );
                state.on_shutdown_attempt.take()
            };
            if let Some(notify) = notify {
                self.run_shutdown_notify(notify, &current);
            }
        }
        self.state_mut().current_attempt = None;

        if self.state().target_attempt.is_some() {
            self.start_for_target_attempt();
        } else if let Some(owner) = self.owner.upgrade() {
            owner.on_idle();
        }
    }

    /// `OnFactorPresenceChecked`.
    fn on_factor_presence_checked(&self, factor: AshAuthFactor, factor_present: bool) {
        {
            let mut state = self.state_mut();
            assert_eq!(
                state.stage,
                Stage::StartingAttempt,
                "CHECK_EQ(stage_, kStartingAttempt)"
            );
            factor_state(&mut state, factor).status = if factor_present {
                EngineAttemptStatus::Started
            } else {
                EngineAttemptStatus::NoFactor
            };
        }
        self.proceed_if_all_factors_started();
    }

    /// `OnCriticalError`.
    fn on_critical_error(&self, factor: AshAuthFactor) {
        let stage = {
            let mut state = self.state_mut();
            assert!(
                state.stage == Stage::StartingAttempt || state.stage == Stage::FinishingAttempt,
                "CHECK(stage_ == kStartingAttempt || stage_ == kFinishingAttempt)"
            );
            factor_state(&mut state, factor).status = EngineAttemptStatus::CriticalError;
            state.stage
        };
        if stage == Stage::StartingAttempt {
            self.proceed_if_all_factors_started();
        } else {
            self.proceed_if_all_factors_finished();
        }
    }

    /// Runs an event from an engine. While an engine method runs, the event waits
    /// until that method returns.
    fn deliver(&self, event: Event) {
        let now = {
            let mut state = self.state_mut();
            if state.engine_calls > 0 {
                state.deferred.push_back(event);
                None
            } else {
                Some(event)
            }
        };
        if let Some(event) = now {
            self.handle(event);
        }
    }

    /// Runs one event.
    fn handle(&self, event: Event) {
        match event {
            Event::PresenceChecked(factor, present) => {
                self.on_factor_presence_checked(factor, present)
            }
            Event::CriticalError(factor) => self.on_critical_error(factor),
            Event::CleanedUp(factor) => self.on_factor_cleaned_up(factor),
            Event::Finished(factor) => self.on_factor_finished(factor),
        }
    }

    /// Runs the events that were deferred, when no engine method is running.
    fn drain(&self) {
        loop {
            let next = {
                let mut state = self.state_mut();
                if state.engine_calls > 0 {
                    return;
                }
                state.deferred.pop_front()
            };
            match next {
                Some(event) => self.handle(event),
                None => return,
            }
        }
    }

    /// Calls a method of an engine. No borrow of the state is held during the
    /// call. The events that the engine reports in the call are run after it.
    fn call_engine(&self, engine: &EngineHandle, call: impl FnOnce(&mut dyn AuthFactorEngine)) {
        self.state_mut().engine_calls += 1;
        {
            let mut engine = engine.borrow_mut();
            call(&mut **engine);
        }
        self.state_mut().engine_calls -= 1;
        self.drain();
    }

    /// The observer that the engines use for the owner, or the ignoring observer
    /// if the owner is gone.
    fn owner_observer(&self) -> Rc<dyn FactorEngineObserver> {
        match self.owner.upgrade() {
            Some(owner) => owner.as_engine_observer(),
            None => Rc::clone(&self.null_observer),
        }
    }

    /// `restart`: starts the watchdog of `kind`, and stops the earlier one.
    fn restart_watchdog(&self, kind: Watchdog) {
        self.stop_watchdog();
        let me = self.me.clone();
        let id = self.queue.post_delayed(WATCHDOG_TIMEOUT, move || {
            if let Some(shared) = me.upgrade() {
                shared.on_watchdog(kind);
            }
        });
        self.state_mut().watchdog = Some(id);
    }

    /// `Stop()` of the watchdog.
    fn stop_watchdog(&self) {
        let previous = self.state_mut().watchdog.take();
        if let Some(id) = previous {
            self.queue.cancel(id);
        }
    }

    /// The watchdog has fired.
    fn on_watchdog(&self, kind: Watchdog) {
        self.state_mut().watchdog = None;
        match kind {
            Watchdog::Start => self.on_attempt_start_watchdog(),
            Watchdog::CleanedUp => self.on_attempt_cleaned_up_watchdog(),
            Watchdog::Finish => self.on_attempt_finish_watchdog(),
        }
    }

    /// Sets the status of `factor` to `to`, if it is `from`. Returns its engine.
    fn change_status(
        &self,
        factor: AshAuthFactor,
        from: EngineAttemptStatus,
        to: EngineAttemptStatus,
    ) -> Option<EngineHandle> {
        let mut state = self.state_mut();
        let engine = state.engines.get_mut(&factor)?;
        if engine.status != from {
            return None;
        }
        engine.status = to;
        Some(Rc::clone(&engine.engine))
    }

    /// The engine of `factor` in the attempt.
    fn engine_of(&self, factor: AshAuthFactor) -> Option<EngineHandle> {
        self.state()
            .engines
            .get(&factor)
            .map(|e| Rc::clone(&e.engine))
    }

    /// The factors of the attempt, in order.
    fn engine_factors(&self) -> Vec<AshAuthFactor> {
        self.state().engines.keys().copied().collect()
    }

    fn state(&self) -> std::cell::Ref<'_, State> {
        self.state.borrow()
    }

    fn state_mut(&self) -> std::cell::RefMut<'_, State> {
        self.state.borrow_mut()
    }
}
