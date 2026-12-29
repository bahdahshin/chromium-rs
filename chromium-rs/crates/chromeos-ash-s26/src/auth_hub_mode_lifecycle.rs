// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/osauth/impl/auth_hub_mode_lifecycle.{h,cc}`.
//!
//! The class manages the outer lifecycle of the auth hub: it switches between
//! the modes, creates the engines of a mode, waits for them to start, and
//! shuts them down again. Each step has a watchdog that ends the wait after a
//! timeout.
//!
//! The C++ `AuthParts::Get()->GetEngineFactories()` is not a global here: the
//! factories come from an [`EngineFactorySource`] that is passed to
//! [`AuthHubModeLifecycle::new`]. The owner is held as a [`Weak`] pointer, since
//! the owner usually holds the lifecycle. The watchdogs are tasks of a
//! [`TaskQueue`], and the engine callbacks reach the lifecycle through a weak
//! pointer to its state.
//!
//! Engine calls are made without a borrow of the lifecycle state, so that a
//! callback can run synchronously. An engine that runs its callback during the
//! call is still inside an engine call, so the step that the callback would
//! trigger runs after the call returns. The C++ runs it inside the callback.

use std::cell::{RefCell, RefMut};
use std::collections::BTreeMap;
use std::fmt;
use std::rc::{Rc, Weak};

use chromeos_ash_s10::common_types::{AshAuthFactor, AuthHubMode};
use chromeos_ash_s12::auth_factor_engine_factory::AuthFactorEngineFactory;
use chromeos_ash_s13::auth_factor_engine::{
    AuthFactorEngine, CommonInitCallback, ShutdownCallback,
};
use chromeos_ash_s15::auth_hub_common::AuthEnginesMap;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// The engine factories that the C++ `AuthFactorEngineFactory` declares, with
/// the engine type of this crate.
pub type EngineFactory = dyn AuthFactorEngineFactory<Engine = dyn AuthFactorEngine>;

/// `AuthParts::GetEngineFactories()`: the factories that the lifecycle reads
/// each time it initializes a mode.
pub trait EngineFactorySource {
    /// The registered factories, in order.
    fn engine_factories(&self) -> &[Box<EngineFactory>];
}

/// `AuthHubModeLifecycle::Owner`: the interface to the owning auth hub.
pub trait Owner {
    /// `OnReadyForMode`. The engines that have started are passed in; they
    /// are borrowed for the call only.
    fn on_ready_for_mode(&self, mode: AuthHubMode, available_engines: AuthEnginesMap<'_>);

    /// `OnExitedMode`. Called before the engines of `mode` are released.
    fn on_exited_mode(&self, mode: AuthHubMode);

    /// `OnModeShutdown`.
    fn on_mode_shutdown(&self);
}

/// `AuthHubModeLifecycle::Stage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Uninitialized,
    StartingServices,
    Started,
    ShuttingDownServices,
}

/// `EngineStatus` of the C++ file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EngineStatus {
    Starting,
    Started,
    Failed,
    ShuttingDown,
    Stopped,
}

impl fmt::Display for EngineStatus {
    /// The C++ `operator<<(std::ostream&, EngineStatus)`: the name of the
    /// status, without the `k` prefix.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            EngineStatus::Starting => "Starting",
            EngineStatus::Started => "Started",
            EngineStatus::Failed => "Failed",
            EngineStatus::ShuttingDown => "ShuttingDown",
            EngineStatus::Stopped => "Stopped",
        };
        f.write_str(name)
    }
}

/// The watchdog timeout: 5 seconds in a debug build, 10 seconds otherwise, as
/// in the C++ (`!defined(NDEBUG)`).
fn watchdog_timeout() -> TimeDelta {
    if cfg!(debug_assertions) {
        TimeDelta::from_secs(5)
    } else {
        TimeDelta::from_secs(10)
    }
}

type EngineHandle = Rc<RefCell<Box<dyn AuthFactorEngine>>>;

/// `AuthHubModeLifecycle::EngineState`.
struct EngineState {
    engine: EngineHandle,
    status: EngineStatus,
}

/// The step that a callback that ran during an engine call has to trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeferredCheck {
    None,
    Initialization,
    Shutdown,
}

/// The state of the lifecycle. Callbacks reach it through a weak pointer.
struct Inner {
    mode: AuthHubMode,
    initializing_for_mode: AuthHubMode,
    target_mode: AuthHubMode,
    stage: Stage,
    engines: BTreeMap<AshAuthFactor, EngineState>,
    watchdog: Option<TaskId>,
    queue: TaskQueue,
    owner: Weak<dyn Owner>,
    factories: Rc<dyn EngineFactorySource>,
    /// Counts the `InvalidateWeakPtrs` calls. A callback that was made in an
    /// earlier epoch does nothing, as a C++ `WeakPtr` does once it is invalidated.
    epoch: u64,
    /// How many engine calls are running. While it is not zero, a callback
    /// does not run the next step itself.
    engine_call_depth: u32,
    deferred_check: DeferredCheck,
}

type Handle = Rc<RefCell<Inner>>;

/// `ash::AuthHubModeLifecycle`.
pub struct AuthHubModeLifecycle {
    inner: Handle,
}

impl AuthHubModeLifecycle {
    /// `AuthHubModeLifecycle(Owner* owner)`. The factories are read from
    /// `factories` each time a mode is initialized.
    pub fn new(
        owner: Weak<dyn Owner>,
        queue: TaskQueue,
        factories: Rc<dyn EngineFactorySource>,
    ) -> Self {
        AuthHubModeLifecycle {
            inner: Rc::new(RefCell::new(Inner {
                mode: AuthHubMode::None,
                initializing_for_mode: AuthHubMode::None,
                target_mode: AuthHubMode::None,
                stage: Stage::Uninitialized,
                engines: BTreeMap::new(),
                watchdog: None,
                queue,
                owner,
                factories,
                epoch: 0,
                engine_call_depth: 0,
                deferred_check: DeferredCheck::None,
            })),
        }
    }

    /// `IsReady`: true when the mode has started.
    pub fn is_ready(&self) -> bool {
        self.inner.borrow().stage == Stage::Started
    }

    /// `GetCurrentMode`: the started mode, or `None` when it is not started.
    pub fn get_current_mode(&self) -> AuthHubMode {
        let s = self.inner.borrow();
        if s.stage != Stage::Started {
            return AuthHubMode::None;
        }
        s.mode
    }

    /// `GetAvailableEngines`, given to `f` for the duration of the call. The
    /// engines are borrowed, since the map of the C++ holds raw pointers that
    /// the owner uses while the engines are alive. Panics if the mode has not
    /// started (the C++ `CHECK`).
    pub fn with_available_engines<R>(&self, f: impl FnOnce(AuthEnginesMap<'_>) -> R) -> R {
        assert_eq!(self.inner.borrow().stage, Stage::Started);
        with_engines(&self.inner, f)
    }

    /// `SwitchToMode`: starts the initialization for `target`, or updates the
    /// target mode while a switch is running.
    pub fn switch_to_mode(&self, target: AuthHubMode) {
        switch_to_mode(&self.inner, target);
    }
}

/// Runs `f` with the started engines, borrowed mutably. An engine that is not
/// started is left out, as in `GetAvailableEngines`.
fn with_engines<R>(h: &Handle, f: impl FnOnce(AuthEnginesMap<'_>) -> R) -> R {
    let handles: Vec<(AshAuthFactor, EngineHandle)> = {
        let s = h.borrow();
        s.engines
            .iter()
            .filter(|(_, e)| e.status == EngineStatus::Started)
            .map(|(factor, e)| (*factor, Rc::clone(&e.engine)))
            .collect()
    };
    let mut guards: Vec<(AshAuthFactor, RefMut<'_, Box<dyn AuthFactorEngine>>)> = handles
        .iter()
        .map(|(factor, engine)| (*factor, engine.borrow_mut()))
        .collect();
    let map: AuthEnginesMap<'_> = guards
        .iter_mut()
        .map(|(factor, guard)| (*factor, &mut ***guard as &mut dyn AuthFactorEngine))
        .collect();
    f(map)
}

fn owner_of(h: &Handle) -> Option<Rc<dyn Owner>> {
    h.borrow().owner.upgrade()
}

/// Runs `f` unless the lifecycle is gone or the callback's epoch is over.
fn guarded(weak: &Weak<RefCell<Inner>>, epoch: u64, f: impl FnOnce(&Handle)) {
    let Some(h) = weak.upgrade() else {
        return;
    };
    if h.borrow().epoch != epoch {
        return;
    }
    f(&h);
}

/// `OneShotTimer::Stop`.
fn cancel_watchdog(s: &mut Inner) {
    if let Some(id) = s.watchdog.take() {
        s.queue.cancel(id);
    }
}

/// `OneShotTimer::Stop` followed by `Start`: runs `on_fire` after the watchdog
/// timeout, unless it is stopped first or the epoch changes.
fn start_watchdog(h: &Handle, s: &mut Inner, on_fire: fn(&Handle)) {
    cancel_watchdog(s);
    let weak = Rc::downgrade(h);
    let epoch = s.epoch;
    let id = s
        .queue
        .post_delayed(watchdog_timeout(), move || guarded(&weak, epoch, on_fire));
    s.watchdog = Some(id);
}

/// Marks the start of an engine call. Callbacks that run before
/// [`end_engine_call`] only record the step that they would trigger.
fn begin_engine_call(h: &Handle) {
    h.borrow_mut().engine_call_depth += 1;
}

/// Marks the end of an engine call, and runs the step that a callback in the
/// call deferred.
fn end_engine_call(h: &Handle) {
    let deferred = {
        let mut s = h.borrow_mut();
        s.engine_call_depth -= 1;
        if s.engine_call_depth > 0 {
            return;
        }
        std::mem::replace(&mut s.deferred_check, DeferredCheck::None)
    };
    match deferred {
        DeferredCheck::None => {}
        DeferredCheck::Initialization => check_initialization_status(h),
        DeferredCheck::Shutdown => check_shutdown_status(h),
    }
}

/// The callback that an engine gets for `factor`'s step. Runs `step` for the
/// factor, unless the epoch is over.
fn engine_callback(
    h: &Handle,
    step: fn(&Handle, AshAuthFactor),
) -> impl FnOnce(AshAuthFactor) + 'static {
    let weak = Rc::downgrade(h);
    let epoch = h.borrow().epoch;
    move |factor| guarded(&weak, epoch, |h| step(h, factor))
}

fn switch_to_mode(h: &Handle, target: AuthHubMode) {
    enum Next {
        Nothing,
        Initialize,
        ShutDown,
        OwnerShutdown,
    }
    let next = {
        let mut s = h.borrow_mut();
        let stage = s.stage;
        match stage {
            Stage::Uninitialized => {
                assert_eq!(s.mode, AuthHubMode::None);
                if target == AuthHubMode::None {
                    Next::OwnerShutdown
                } else {
                    s.target_mode = target;
                    s.initializing_for_mode = target;
                    Next::Initialize
                }
            }
            Stage::Started => {
                assert_ne!(s.mode, AuthHubMode::None);
                if target != s.mode {
                    s.target_mode = target;
                    s.stage = Stage::ShuttingDownServices;
                    Next::ShutDown
                } else {
                    // The C++ logs a warning here.
                    Next::Nothing
                }
            }
            Stage::StartingServices => {
                // Set up the new target mode, but do not set
                // `initializing_for_mode`: that would start a re-initialization.
                s.target_mode = target;
                Next::Nothing
            }
            Stage::ShuttingDownServices => {
                // Only the target mode changes.
                s.target_mode = target;
                Next::Nothing
            }
        }
    };
    match next {
        Next::Nothing => {}
        Next::Initialize => initialize_engines_for_mode(h),
        Next::ShutDown => shut_down_engines(h),
        Next::OwnerShutdown => {
            if let Some(owner) = owner_of(h) {
                owner.on_mode_shutdown();
            }
        }
    }
}

/// `InitializeEnginesForMode`.
fn initialize_engines_for_mode(h: &Handle) {
    let (mode, factories) = {
        let s = h.borrow();
        assert!(s.engines.is_empty());
        assert_ne!(s.target_mode, AuthHubMode::None);
        (s.target_mode, Rc::clone(&s.factories))
    };

    // Create the engines first. A later factory for the same factor replaces
    // the engine of an earlier one, as the C++ assignment does.
    let mut created: Vec<(AshAuthFactor, Box<dyn AuthFactorEngine>)> = Vec::new();
    for factory in factories.engine_factories() {
        if let Some(engine) = factory.create_engine(mode) {
            created.push((factory.get_factor(), engine));
        }
    }

    let snapshot: Vec<EngineHandle> = {
        let mut s = h.borrow_mut();
        for (factor, engine) in created {
            s.engines.insert(
                factor,
                EngineState {
                    engine: Rc::new(RefCell::new(engine)),
                    status: EngineStatus::Starting,
                },
            );
        }
        s.stage = Stage::StartingServices;
        start_watchdog(h, &mut s, on_initialization_watchdog);
        s.engines.values().map(|e| Rc::clone(&e.engine)).collect()
    };

    for engine in snapshot {
        let callback: CommonInitCallback = Box::new(engine_callback(h, on_auth_engine_initialized));
        begin_engine_call(h);
        engine.borrow_mut().initialize_common(callback);
        end_engine_call(h);
    }
}

/// `OnAuthEngineInitialized`: called for each auth factor.
fn on_auth_engine_initialized(h: &Handle, factor: AshAuthFactor) {
    let run_now = {
        let mut s = h.borrow_mut();
        assert_eq!(s.stage, Stage::StartingServices);
        if let Some(engine) = s.engines.get_mut(&factor) {
            engine.status = EngineStatus::Started;
        }
        if s.engine_call_depth > 0 {
            s.deferred_check = DeferredCheck::Initialization;
            false
        } else {
            true
        }
    };
    if run_now {
        check_initialization_status(h);
    }
}

/// `OnInitializationWatchdog`.
fn on_initialization_watchdog(h: &Handle) {
    let timed_out: Vec<EngineHandle> = {
        let mut s = h.borrow_mut();
        assert_eq!(s.stage, Stage::StartingServices);
        // Invalidate all initialization callbacks.
        s.epoch += 1;
        s.watchdog = None;
        let mut timed_out = Vec::new();
        for engine in s.engines.values_mut() {
            if engine.status == EngineStatus::Starting {
                engine.status = EngineStatus::Failed;
                timed_out.push(Rc::clone(&engine.engine));
            }
        }
        timed_out
    };
    for engine in timed_out {
        engine.borrow_mut().initialization_timed_out();
    }
    check_initialization_status(h);
}

/// `CheckInitializationStatus`: notifies the owner once all engines have
/// started, or starts the shutdown when the target mode changed meanwhile.
fn check_initialization_status(h: &Handle) {
    enum Next {
        Wait,
        ShutDown,
        Ready(AuthHubMode),
    }
    let next = {
        let mut s = h.borrow_mut();
        let mut all_initialized = true;
        for (factor, engine) in s.engines.iter() {
            match engine.status {
                EngineStatus::Starting => all_initialized = false,
                EngineStatus::Started | EngineStatus::Failed => {}
                EngineStatus::ShuttingDown | EngineStatus::Stopped => {
                    panic!("Engine {factor:?} is in invalid state {}", engine.status);
                }
            }
        }
        if !all_initialized {
            Next::Wait
        } else {
            cancel_watchdog(&mut s);
            if s.target_mode != s.initializing_for_mode {
                // Shut down at once. After the shutdown,
                // `check_shutdown_status` starts the initialization of the target.
                s.stage = Stage::ShuttingDownServices;
                Next::ShutDown
            } else {
                s.initializing_for_mode = AuthHubMode::None;
                s.mode = s.target_mode;
                s.stage = Stage::Started;
                Next::Ready(s.mode)
            }
        }
    };
    match next {
        Next::Wait => {}
        Next::ShutDown => shut_down_engines(h),
        Next::Ready(mode) => {
            if let Some(owner) = owner_of(h) {
                with_engines(h, |engines| owner.on_ready_for_mode(mode, engines));
            }
        }
    }
}

/// `ShutDownEngines`.
fn shut_down_engines(h: &Handle) {
    let snapshot: Vec<EngineHandle> = {
        let mut s = h.borrow_mut();
        assert_eq!(s.stage, Stage::ShuttingDownServices);
        for engine in s.engines.values_mut() {
            engine.status = EngineStatus::ShuttingDown;
        }
        start_watchdog(h, &mut s, on_shutdown_watchdog);
        s.engines.values().map(|e| Rc::clone(&e.engine)).collect()
    };

    for engine in snapshot {
        let callback: ShutdownCallback = Box::new(engine_callback(h, on_auth_engine_shutdown));
        begin_engine_call(h);
        engine.borrow_mut().shutdown_common(callback);
        end_engine_call(h);
    }
}

/// `OnAuthEngineShutdown`: called for each auth factor.
fn on_auth_engine_shutdown(h: &Handle, factor: AshAuthFactor) {
    let run_now = {
        let mut s = h.borrow_mut();
        assert_eq!(s.stage, Stage::ShuttingDownServices);
        if let Some(engine) = s.engines.get_mut(&factor) {
            engine.status = EngineStatus::Stopped;
        }
        if s.engine_call_depth > 0 {
            s.deferred_check = DeferredCheck::Shutdown;
            false
        } else {
            true
        }
    };
    if run_now {
        check_shutdown_status(h);
    }
}

/// `OnShutdownWatchdog`.
fn on_shutdown_watchdog(h: &Handle) {
    let timed_out: Vec<EngineHandle> = {
        let mut s = h.borrow_mut();
        assert_eq!(s.stage, Stage::ShuttingDownServices);
        // Invalidate all remaining shutdown callbacks.
        s.epoch += 1;
        s.watchdog = None;
        let mut timed_out = Vec::new();
        for engine in s.engines.values_mut() {
            if engine.status == EngineStatus::ShuttingDown {
                engine.status = EngineStatus::Failed;
                timed_out.push(Rc::clone(&engine.engine));
            }
        }
        timed_out
    };
    for engine in timed_out {
        engine.borrow_mut().shutdown_timed_out();
    }
    check_shutdown_status(h);
}

/// `CheckShutdownStatus`: once all engines have stopped, notifies the owner,
/// releases the engines and starts the initialization of a new target mode.
fn check_shutdown_status(h: &Handle) {
    let exited_mode = {
        let mut s = h.borrow_mut();
        assert_eq!(s.stage, Stage::ShuttingDownServices);
        let mut all_stopped = true;
        for (factor, engine) in s.engines.iter() {
            match engine.status {
                EngineStatus::ShuttingDown => all_stopped = false,
                EngineStatus::Stopped | EngineStatus::Failed => {}
                EngineStatus::Starting | EngineStatus::Started => {
                    panic!("Engine {factor:?} is in invalid state {}", engine.status);
                }
            }
        }
        if !all_stopped {
            return;
        }
        cancel_watchdog(&mut s);
        s.mode
    };

    // Let the owner release its references to the engines.
    if exited_mode != AuthHubMode::None {
        if let Some(owner) = owner_of(h) {
            owner.on_exited_mode(exited_mode);
        }
    }

    // The engines are dropped outside the borrow, since dropping one can run
    // code.
    let released = {
        let mut s = h.borrow_mut();
        let released = std::mem::take(&mut s.engines);
        s.mode = AuthHubMode::None;
        s.stage = Stage::Uninitialized;
        released
    };
    drop(released);

    let target = h.borrow().target_mode;
    if target != AuthHubMode::None {
        h.borrow_mut().initializing_for_mode = target;
        initialize_engines_for_mode(h);
    } else if let Some(owner) = owner_of(h) {
        owner.on_mode_shutdown();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromeos_ash_s10::common_types::AuthPurpose;
    use chromeos_ash_s13::auth_factor_engine::{
        CleanupCallback, FactorEngineObserver, UsageAllowed,
    };
    use components_user_manager_s1::account_id::AccountId;

    use super::*;

    const LONG_TIME_SECS: i64 = 60;
    const ONE_FACTOR: AshAuthFactor = AshAuthFactor::GaiaPassword;
    const ANOTHER_FACTOR: AshAuthFactor = AshAuthFactor::LegacyPin;

    /// What the test sees of the engines of one lifecycle.
    #[derive(Default)]
    struct Shared {
        /// The init callbacks that are not run yet, by factor.
        init_callbacks: RefCell<BTreeMap<AshAuthFactor, CommonInitCallback>>,
        /// The shutdown callbacks that are not run yet, by factor.
        shutdown_callbacks: RefCell<BTreeMap<AshAuthFactor, ShutdownCallback>>,
        init_timed_out: RefCell<Vec<AshAuthFactor>>,
        shutdown_timed_out: RefCell<Vec<AshAuthFactor>>,
        /// How many engines each factory created.
        created: RefCell<BTreeMap<AshAuthFactor, u32>>,
    }

    impl Shared {
        /// Runs the init callback of `factor`, which must be waiting.
        fn run_init(&self, factor: AshAuthFactor) {
            let callback = self.init_callbacks.borrow_mut().remove(&factor);
            let Some(callback) = callback else {
                panic!("no init callback for {factor:?}");
            };
            callback(factor);
        }

        /// Runs the shutdown callback of `factor`, which must be waiting.
        fn run_shutdown(&self, factor: AshAuthFactor) {
            let callback = self.shutdown_callbacks.borrow_mut().remove(&factor);
            let Some(callback) = callback else {
                panic!("no shutdown callback for {factor:?}");
            };
            callback(factor);
        }
    }

    struct FakeEngine {
        factor: AshAuthFactor,
        auto_shutdown: bool,
        shared: Rc<Shared>,
        /// The init callback runs at once, as `RunOnceCallback` does.
        auto_init: bool,
    }

    impl AuthFactorEngine for FakeEngine {
        fn get_factor(&self) -> AshAuthFactor {
            self.factor
        }

        fn initialize_common(&mut self, callback: CommonInitCallback) {
            if self.auto_init {
                callback(self.factor);
            } else {
                self.shared
                    .init_callbacks
                    .borrow_mut()
                    .insert(self.factor, callback);
            }
        }

        fn shutdown_common(&mut self, callback: ShutdownCallback) {
            if self.auto_shutdown {
                callback(self.factor);
            } else {
                self.shared
                    .shutdown_callbacks
                    .borrow_mut()
                    .insert(self.factor, callback);
            }
        }

        fn start_auth_flow(
            &mut self,
            _account: &AccountId,
            _purpose: AuthPurpose,
            _observer: Rc<dyn FactorEngineObserver>,
        ) {
            unreachable!("the lifecycle does not start auth flows");
        }

        fn update_observer(&mut self, _observer: Rc<dyn FactorEngineObserver>) {
            unreachable!("the lifecycle does not update observers");
        }

        fn clean_up(&mut self, _callback: CleanupCallback) {
            unreachable!("the lifecycle does not clean up");
        }

        fn stop_auth_flow(&mut self, _callback: ShutdownCallback) {
            unreachable!("the lifecycle does not stop auth flows");
        }

        fn store_authentication_context(
            &mut self,
        ) -> chromeos_ash_s10::common_types::AuthProofToken {
            unreachable!("the lifecycle does not store contexts");
        }

        fn set_usage_allowed(&mut self, _usage: UsageAllowed) {
            unreachable!("the lifecycle does not set usage");
        }

        fn is_disabled_by_policy(&mut self) -> bool {
            unreachable!("the lifecycle does not check policy");
        }

        fn is_locked_out(&mut self) -> bool {
            unreachable!("the lifecycle does not check lockout");
        }

        fn is_factor_specific_restricted(&mut self) -> bool {
            unreachable!("the lifecycle does not check restrictions");
        }

        fn initialization_timed_out(&mut self) {
            self.shared.init_timed_out.borrow_mut().push(self.factor);
        }

        fn shutdown_timed_out(&mut self) {
            self.shared
                .shutdown_timed_out
                .borrow_mut()
                .push(self.factor);
        }
    }

    /// One factory of a test: it creates a [`FakeEngine`] for each mode.
    struct FakeFactory {
        factor: AshAuthFactor,
        auto_init: bool,
        auto_shutdown: bool,
        shared: Rc<Shared>,
    }

    impl AuthFactorEngineFactory for FakeFactory {
        type Engine = dyn AuthFactorEngine;

        fn get_factor(&self) -> AshAuthFactor {
            self.factor
        }

        fn create_engine(&self, _mode: AuthHubMode) -> Option<Box<dyn AuthFactorEngine>> {
            *self
                .shared
                .created
                .borrow_mut()
                .entry(self.factor)
                .or_insert(0) += 1;
            Some(Box::new(FakeEngine {
                factor: self.factor,
                auto_shutdown: self.auto_shutdown,
                shared: Rc::clone(&self.shared),
                auto_init: self.auto_init,
            }))
        }
    }

    struct Parts {
        factories: Vec<Box<EngineFactory>>,
    }

    impl EngineFactorySource for Parts {
        fn engine_factories(&self) -> &[Box<EngineFactory>] {
            &self.factories
        }
    }

    /// `MockModeLifecycleOwner`: records what the owner is told.
    #[derive(Default)]
    struct RecordingOwner {
        ready: RefCell<Vec<(AuthHubMode, Vec<AshAuthFactor>)>>,
        exited: RefCell<Vec<AuthHubMode>>,
        shutdowns: Cell<u32>,
    }

    impl Owner for RecordingOwner {
        fn on_ready_for_mode(&self, mode: AuthHubMode, available_engines: AuthEnginesMap<'_>) {
            let factors = available_engines.keys().copied().collect();
            self.ready.borrow_mut().push((mode, factors));
        }

        fn on_exited_mode(&self, mode: AuthHubMode) {
            self.exited.borrow_mut().push(mode);
        }

        fn on_mode_shutdown(&self) {
            self.shutdowns.set(self.shutdowns.get() + 1);
        }
    }

    struct Fixture {
        queue: TaskQueue,
        shared: Rc<Shared>,
        owner: Rc<RecordingOwner>,
        lifecycle: AuthHubModeLifecycle,
    }

    impl Fixture {
        /// `ExpectLoginFactor`: a factory for `factor` whose init callback runs
        /// at once if `auto_init`, and whose shutdown callback runs at once if
        /// `auto_shutdown`.
        fn new(factories: &[(AshAuthFactor, bool, bool)]) -> Self {
            let shared = Rc::new(Shared::default());
            let factories = factories
                .iter()
                .map(|&(factor, auto_init, auto_shutdown)| {
                    Box::new(FakeFactory {
                        factor,
                        auto_init,
                        auto_shutdown,
                        shared: Rc::clone(&shared),
                    }) as Box<EngineFactory>
                })
                .collect();
            let parts = Rc::new(Parts { factories });
            let queue = TaskQueue::default();
            let owner = Rc::new(RecordingOwner::default());
            let weak_owner: Weak<dyn Owner> = Rc::downgrade(&owner) as Weak<dyn Owner>;
            let lifecycle = AuthHubModeLifecycle::new(weak_owner, queue.clone(), parts);
            Fixture {
                queue,
                shared,
                owner,
                lifecycle,
            }
        }

        /// `FastForwardBy(kLongTime)`.
        fn fast_forward_long(&self) {
            self.queue
                .fast_forward_by(TimeDelta::from_secs(LONG_TIME_SECS));
        }
    }

    // Check when Owner is notified during initialization / shutdown.
    #[test]
    fn single_factor_init_shutdown() {
        let fx = Fixture::new(&[(ONE_FACTOR, false, false)]);

        assert!(!fx.lifecycle.is_ready());
        fx.lifecycle.switch_to_mode(AuthHubMode::LoginScreen);

        // Should not notify immediately.
        assert!(!fx.lifecycle.is_ready());
        assert!(fx.owner.ready.borrow().is_empty());

        assert!(fx.shared.init_callbacks.borrow().contains_key(&ONE_FACTOR));
        fx.shared.run_init(ONE_FACTOR);

        // Should be notified now.
        assert!(fx.lifecycle.is_ready());
        assert_eq!(
            *fx.owner.ready.borrow(),
            vec![(AuthHubMode::LoginScreen, vec![ONE_FACTOR])]
        );

        fx.lifecycle.switch_to_mode(AuthHubMode::None);

        // Should not notify immediately.
        assert!(!fx.lifecycle.is_ready());
        assert!(fx.owner.exited.borrow().is_empty());

        assert!(fx
            .shared
            .shutdown_callbacks
            .borrow()
            .contains_key(&ONE_FACTOR));
        fx.shared.run_shutdown(ONE_FACTOR);

        assert_eq!(*fx.owner.exited.borrow(), vec![AuthHubMode::LoginScreen]);
        assert_eq!(fx.owner.shutdowns.get(), 1);
        assert!(!fx.lifecycle.is_ready());
    }

    // Check owner notifications when shutdown is requested before all
    // engines have completed initialization.
    #[test]
    fn single_factor_shutdown_early() {
        let fx = Fixture::new(&[(ONE_FACTOR, false, false)]);

        assert!(!fx.lifecycle.is_ready());
        fx.lifecycle.switch_to_mode(AuthHubMode::LoginScreen);

        // Should not notify immediately.
        assert!(!fx.lifecycle.is_ready());
        assert!(fx.owner.ready.borrow().is_empty());

        // The shutdown starts only after the engine has initialized.
        assert!(!fx
            .shared
            .shutdown_callbacks
            .borrow()
            .contains_key(&ONE_FACTOR));
        fx.lifecycle.switch_to_mode(AuthHubMode::None);
        assert!(!fx
            .shared
            .shutdown_callbacks
            .borrow()
            .contains_key(&ONE_FACTOR));

        // Eventually the engine initializes.
        assert!(fx.shared.init_callbacks.borrow().contains_key(&ONE_FACTOR));
        fx.shared.run_init(ONE_FACTOR);

        // Should not notify immediately.
        assert!(!fx.lifecycle.is_ready());
        assert!(fx.owner.ready.borrow().is_empty());

        // No OnReadyForMode / OnExitedMode.
        assert!(fx
            .shared
            .shutdown_callbacks
            .borrow()
            .contains_key(&ONE_FACTOR));
        fx.shared.run_shutdown(ONE_FACTOR);

        assert!(fx.owner.ready.borrow().is_empty());
        assert!(fx.owner.exited.borrow().is_empty());
        assert_eq!(fx.owner.shutdowns.get(), 1);
        assert!(!fx.lifecycle.is_ready());
    }

    // Check owner notifications when initialization for another mode is requested
    // before all engines have completed initialization.
    #[test]
    fn single_factor_re_initialization() {
        let fx = Fixture::new(&[(ONE_FACTOR, false, false)]);

        assert!(!fx.lifecycle.is_ready());
        fx.lifecycle.switch_to_mode(AuthHubMode::LoginScreen);

        // Should not notify immediately.
        assert!(!fx.lifecycle.is_ready());
        assert!(fx.owner.ready.borrow().is_empty());

        assert!(fx.shared.init_callbacks.borrow().contains_key(&ONE_FACTOR));
        fx.lifecycle.switch_to_mode(AuthHubMode::InSession);

        // Eventually the engine initializes.
        assert!(fx.shared.init_callbacks.borrow().contains_key(&ONE_FACTOR));
        fx.shared.run_init(ONE_FACTOR);

        // Should not notify immediately.
        assert!(!fx.lifecycle.is_ready());
        assert!(fx.owner.ready.borrow().is_empty());

        // The shutdown of the first engine has started; its callback is waiting.
        assert!(fx
            .shared
            .shutdown_callbacks
            .borrow()
            .contains_key(&ONE_FACTOR));
        fx.shared.run_shutdown(ONE_FACTOR);

        // Should finish shutdown and proceed to initialization for second
        // requested mode.
        assert!(fx.shared.init_callbacks.borrow().contains_key(&ONE_FACTOR));
        fx.shared.run_init(ONE_FACTOR);

        // Should be notified now.
        assert!(fx.lifecycle.is_ready());
        assert_eq!(
            *fx.owner.ready.borrow(),
            vec![(AuthHubMode::InSession, vec![ONE_FACTOR])]
        );
        assert_eq!(fx.shared.created.borrow().get(&ONE_FACTOR), Some(&2));
    }

    // Check logic when one of the engines takes too long to initialize.
    #[test]
    fn factor_initialization_timeout() {
        let fx = Fixture::new(&[(ONE_FACTOR, false, true), (ANOTHER_FACTOR, true, true)]);

        assert!(!fx.lifecycle.is_ready());
        fx.lifecycle.switch_to_mode(AuthHubMode::LoginScreen);

        // Should not notify immediately.
        assert!(!fx.lifecycle.is_ready());
        assert!(fx.owner.ready.borrow().is_empty());

        // Trigger timeout.
        fx.fast_forward_long();

        // Should be notified now, with only kAnotherFactor factor as "Ready".
        assert!(fx.lifecycle.is_ready());
        assert_eq!(*fx.shared.init_timed_out.borrow(), vec![ONE_FACTOR]);
        assert_eq!(
            *fx.owner.ready.borrow(),
            vec![(AuthHubMode::LoginScreen, vec![ANOTHER_FACTOR])]
        );

        fx.lifecycle.switch_to_mode(AuthHubMode::None);

        assert_eq!(*fx.owner.exited.borrow(), vec![AuthHubMode::LoginScreen]);
        assert_eq!(fx.owner.shutdowns.get(), 1);
    }

    // Check logic when one of the engines takes too long to shut down.
    #[test]
    fn factor_shutdown_timeout() {
        let fx = Fixture::new(&[(ONE_FACTOR, true, false), (ANOTHER_FACTOR, true, true)]);

        fx.lifecycle.switch_to_mode(AuthHubMode::LoginScreen);

        assert!(fx.lifecycle.is_ready());
        assert_eq!(
            *fx.owner.ready.borrow(),
            vec![(AuthHubMode::LoginScreen, vec![ONE_FACTOR, ANOTHER_FACTOR])]
        );

        fx.lifecycle.switch_to_mode(AuthHubMode::None);

        // Should not notify immediately.
        assert!(!fx.lifecycle.is_ready());
        assert!(fx.owner.exited.borrow().is_empty());

        // Trigger timeout.
        fx.fast_forward_long();

        assert_eq!(*fx.shared.shutdown_timed_out.borrow(), vec![ONE_FACTOR]);
        assert_eq!(*fx.owner.exited.borrow(), vec![AuthHubMode::LoginScreen]);
        assert_eq!(fx.owner.shutdowns.get(), 1);
    }
}
