// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fixture of the scheduler tests: `SyncSchedulerImplTest` from
//! `sync_scheduler_impl_unittest.cc`.
//!
//! The C++ fixture mocks the syncer with gmock. Here the syncer is a
//! [`FakeEnv`] with a queue of steps for each of its three calls. A step is a
//! closure that gets the cycle's arguments, calls the delegate the way the
//! `Simulate*` actions of the C++ file do, and returns the outcome. Time is the
//! [`TaskQueue`], and [`Fixture::run_loop`] moves it when only delayed tasks
//! are left, as the C++ `TaskEnvironment` with `MOCK_TIME` does.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::metrics::Histograms;
use chromium_base::task::{RunLoop, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_base_2::data_type::{DataType, DataTypeSet};
use components_sync_s1::base::features::SYNC_USE_PROPAGATED_ACCESS_TOKEN;
use components_sync_s2::engine::syncer_error::SyncerError;
use components_sync_s4::engine::backoff_delay_provider::BackoffDelayProvider;
use components_sync_s4::engine::cycle::model_neutral_state::ModelNeutralState;
use components_sync_s4::engine::cycle::nudge_tracker::NudgeTracker;
use components_sync_s7::engine::net::server_connection_manager::ServerConnectionCode;
use net_base_s2::net_error_list::ERR_FAILED;
use services_on_device_model_s3::sync_cycle::Delegate;
use services_on_device_model_s3::sync_scheduler::{Mode, SyncScheduler};

use crate::sync_scheduler_impl::{
    CycleOutcome, DelayProvider, Inner, ListenerNotification, SchedulerEnvironment,
    SyncSchedulerImpl,
};

/// `kSyncUsePropagatedAccessToken` is the feature of the propagated token.
pub(super) fn propagated_token_feature() -> &'static Feature {
    &SYNC_USE_PROPAGATED_ACCESS_TOKEN
}

/// The arguments of one syncer call, as the `Simulate*` actions see them.
pub(super) struct CycleCall<'a> {
    pub(super) token: AccessTokenInfo,
    /// `cycle->delegate()`.
    pub(super) delegate: &'a dyn Delegate,
    /// `TimeTicks::Now()` when the cycle runs, for `RecordSyncShare`.
    pub(super) now: TimeTicks,
    /// The state that the cycle reports with its outcome. The `Simulate*`
    /// effects set the results in it, as they set them on the status
    /// controller in C++.
    pub(super) state: RefCell<ModelNeutralState>,
}

/// One expectation of the syncer: a `WillOnce` or `WillRepeatedly` action.
pub(super) type Step = Box<dyn FnMut(&CycleCall<'_>) -> CycleOutcome>;

/// The expectations of one syncer method: `WillOnce` steps in order, then the
/// `WillRepeatedly` step. A call with no step left is an unexpected call and
/// panics, as a `StrictMock` does.
#[derive(Default)]
struct Script {
    steps: VecDeque<Step>,
    repeated: Option<Step>,
}

impl Script {
    fn take(&mut self) -> Option<(Step, bool)> {
        if let Some(step) = self.steps.pop_front() {
            return Some((step, false));
        }
        self.repeated.take().map(|step| (step, true))
    }
}

/// The mock access token fetcher. Each call takes the next action, and a call
/// with no action left is ignored, as a `NiceMock` with no action does.
pub(super) enum FetchAction {
    /// `RunOnceCallback<0>(token)`: runs the callback before `FetchAccessToken`
    /// returns.
    RunNow(AccessTokenInfo),
    /// `MoveArg<0>(&pending_callback)`: keeps the callback for the test.
    Hold,
}

#[derive(Default)]
struct Fetcher {
    actions: VecDeque<FetchAction>,
    pending: Vec<Box<dyn FnOnce(AccessTokenInfo)>>,
    calls: usize,
}

/// The state of the fake sync engine, which the scheduler calls.
pub(super) struct EnvState {
    queue: TaskQueue,
    syncer: [RefCell<Script>; 3],
    connected: Cell<DataTypeSet>,
    server_status: Cell<ServerConnectionCode>,
    cached_token: Cell<bool>,
    has_fetcher: Cell<bool>,
    fetcher: RefCell<Fetcher>,
    poll_interval: Cell<TimeDelta>,
    /// The quit closure of the run loop that is running, as `QuitLoopNow`.
    quit: RefCell<Option<Rc<dyn Fn()>>>,
    /// The scheduler, for steps that stop it, as `StopScheduler` does.
    scheduler: RefCell<Weak<Inner<FakeEnv>>>,
}

/// A handle to the fake engine. The scheduler owns one, and the test another.
#[derive(Clone)]
pub(super) struct FakeEnv(pub(super) Rc<EnvState>);

const NORMAL: usize = 0;
const CONFIGURE: usize = 1;
const POLL: usize = 2;

impl FakeEnv {
    fn new(queue: TaskQueue) -> Self {
        Self(Rc::new(EnvState {
            queue,
            syncer: Default::default(),
            // The four types that the C++ fixture connects, plus the ones the
            // tests nudge.
            connected: Cell::new(DataTypeSet::all()),
            server_status: Cell::new(ServerConnectionCode::ServerConnectionOk),
            cached_token: Cell::new(true),
            has_fetcher: Cell::new(false),
            fetcher: RefCell::new(Fetcher::default()),
            poll_interval: Cell::new(TimeDelta::from_minutes(30)),
            quit: RefCell::new(None),
            scheduler: RefCell::new(Weak::new()),
        }))
    }

    /// `QuitLoopNow()`: quits the run loop that is running, if one is.
    pub(super) fn quit_loop_now(&self) {
        let quit = self.0.quit.borrow().clone();
        if let Some(quit) = quit {
            quit();
        }
    }

    /// Adds a `WillOnce` step to the syncer's normal share.
    pub(super) fn expect_normal(&self, step: Step) {
        self.0.syncer[NORMAL].borrow_mut().steps.push_back(step);
    }

    /// Adds a `WillOnce` step to the syncer's configure share.
    pub(super) fn expect_configure(&self, step: Step) {
        self.0.syncer[CONFIGURE].borrow_mut().steps.push_back(step);
    }

    /// Adds a `WillOnce` step to the syncer's poll share.
    pub(super) fn expect_poll(&self, step: Step) {
        self.0.syncer[POLL].borrow_mut().steps.push_back(step);
    }

    /// Sets the `WillRepeatedly` step of the syncer's normal share.
    pub(super) fn repeat_normal(&self, step: Step) {
        self.0.syncer[NORMAL].borrow_mut().repeated = Some(step);
    }

    /// Sets the `WillRepeatedly` step of the syncer's configure share.
    pub(super) fn repeat_configure(&self, step: Step) {
        self.0.syncer[CONFIGURE].borrow_mut().repeated = Some(step);
    }

    /// Sets the `WillRepeatedly` step of the syncer's poll share.
    pub(super) fn repeat_poll(&self, step: Step) {
        self.0.syncer[POLL].borrow_mut().repeated = Some(step);
    }

    /// `Mock::VerifyAndClearExpectations(syncer())`: every `WillOnce` step must
    /// have run, and the expectations are cleared.
    pub(super) fn verify_and_clear_syncer(&self) {
        for script in &self.0.syncer {
            let mut script = script.borrow_mut();
            assert!(
                script.steps.is_empty(),
                "expected syncer calls were not made"
            );
            script.steps.clear();
            script.repeated = None;
        }
    }

    /// `Mock::VerifyAndClearExpectations(syncer())` for the expectations that
    /// are removed without a check, as `RetiresOnSaturation` allows.
    pub(super) fn clear_syncer(&self) {
        for script in &self.0.syncer {
            let mut script = script.borrow_mut();
            script.steps.clear();
            script.repeated = None;
        }
    }

    fn run_syncer(&self, which: usize, call: &CycleCall<'_>) -> CycleOutcome {
        // Take the step out, so that the step can call back into the scheduler.
        let taken = self.0.syncer[which].borrow_mut().take();
        let Some((mut step, repeated)) = taken else {
            panic!("unexpected syncer call {which}");
        };
        let outcome = step(call);
        if repeated {
            self.0.syncer[which].borrow_mut().repeated = Some(step);
        }
        outcome
    }

    pub(super) fn set_connected(&self, types: DataTypeSet) {
        self.0.connected.set(types);
    }

    pub(super) fn connected(&self) -> DataTypeSet {
        self.0.connected.get()
    }

    /// `connection()->SetServerReachable()` and `UpdateConnectionStatus()`.
    pub(super) fn set_server_status(&self, status: ServerConnectionCode) {
        self.0.server_status.set(status);
    }

    pub(super) fn set_cached_token(&self, cached: bool) {
        self.0.cached_token.set(cached);
    }

    pub(super) fn set_has_fetcher(&self, has: bool) {
        self.0.has_fetcher.set(has);
    }

    pub(super) fn push_fetch(&self, action: FetchAction) {
        self.0.fetcher.borrow_mut().actions.push_back(action);
    }

    /// The number of `FetchAccessToken` calls so far.
    pub(super) fn fetch_calls(&self) -> usize {
        self.0.fetcher.borrow().calls
    }

    /// The callback that a [`FetchAction::Hold`] call kept.
    pub(super) fn take_pending_fetch(&self) -> Option<Box<dyn FnOnce(AccessTokenInfo)>> {
        let mut fetcher = self.0.fetcher.borrow_mut();
        if fetcher.pending.is_empty() {
            None
        } else {
            Some(fetcher.pending.remove(0))
        }
    }

    pub(super) fn set_poll_interval(&self, interval: TimeDelta) {
        self.0.poll_interval.set(interval);
    }
}

impl SchedulerEnvironment for FakeEnv {
    fn connected_types(&self) -> DataTypeSet {
        self.0.connected.get()
    }

    fn server_status(&self) -> ServerConnectionCode {
        self.0.server_status.get()
    }

    fn has_cached_access_token(&self) -> bool {
        self.0.cached_token.get()
    }

    fn has_access_token_fetcher(&self) -> bool {
        self.0.has_fetcher.get()
    }

    fn fetch_access_token(&self, callback: Box<dyn FnOnce(AccessTokenInfo)>) {
        let action = {
            let mut fetcher = self.0.fetcher.borrow_mut();
            fetcher.calls += 1;
            fetcher.actions.pop_front()
        };
        match action {
            Some(FetchAction::RunNow(token)) => callback(token),
            Some(FetchAction::Hold) => self.0.fetcher.borrow_mut().pending.push(callback),
            None => drop(callback),
        }
    }

    fn set_notifications_enabled(&self, _enabled: bool) {
        // The tests of this file do not read the flag.
    }

    fn is_single_client_for_types(&self, _types: DataTypeSet) -> bool {
        false
    }

    fn notify_listeners(&self, _notification: ListenerNotification) {
        // The tests of this file do not read the listeners.
    }

    fn is_syncing(&self) -> bool {
        false
    }

    fn normal_sync_share(
        &self,
        _types: DataTypeSet,
        _nudge_tracker: &RefCell<NudgeTracker<TaskQueue>>,
        access_token_info: AccessTokenInfo,
        delegate: &dyn Delegate,
    ) -> CycleOutcome {
        let call = CycleCall {
            token: access_token_info,
            delegate,
            now: self.0.queue.now_ticks(),
            state: RefCell::new(ModelNeutralState::default()),
        };
        self.run_syncer(NORMAL, &call)
    }

    fn configure_sync_share(
        &self,
        _types: DataTypeSet,
        _origin: SyncEnums_GetUpdatesOrigin,
        access_token_info: AccessTokenInfo,
        delegate: &dyn Delegate,
    ) -> CycleOutcome {
        let call = CycleCall {
            token: access_token_info,
            delegate,
            now: self.0.queue.now_ticks(),
            state: RefCell::new(ModelNeutralState::default()),
        };
        self.run_syncer(CONFIGURE, &call)
    }

    fn poll_sync_share(
        &self,
        _types: DataTypeSet,
        access_token_info: AccessTokenInfo,
        delegate: &dyn Delegate,
    ) -> CycleOutcome {
        let call = CycleCall {
            token: access_token_info,
            delegate,
            now: self.0.queue.now_ticks(),
            state: RefCell::new(ModelNeutralState::default()),
        };
        self.run_syncer(POLL, &call)
    }

    fn send_initial_snapshot(&self, _delegate: &dyn Delegate) {}

    fn poll_interval(&self) -> TimeDelta {
        self.0.poll_interval.get()
    }
}

/// The delay provider of the tests. It is `BackoffDelayProvider` until
/// [`DelayHandle::use_mock`] is called, as the C++ `UseMockDelayProvider` does.
#[derive(Clone)]
pub(super) struct DelayHandle(Rc<RefCell<DelayState>>);

struct DelayState {
    base: BackoffDelayProvider,
    /// The `GetDelay` expectation, once the mock is in use.
    mock: Option<Box<dyn FnMut(TimeDelta) -> TimeDelta>>,
}

impl DelayHandle {
    fn new() -> Self {
        Self(Rc::new(RefCell::new(DelayState {
            base: BackoffDelayProvider::from_defaults(),
            mock: None,
        })))
    }

    /// `UseMockDelayProvider()`. Until a `GetDelay` expectation is set, the
    /// mock returns a zero delay, as a gmock mock with no action does.
    pub(super) fn use_mock(&self) {
        self.0.borrow_mut().mock = Some(Box::new(|_| TimeDelta::ZERO));
    }

    /// `EXPECT_CALL(*delay(), GetDelay).WillRepeatedly(Return(delay))`.
    pub(super) fn get_delay_returns(&self, delay: TimeDelta) {
        self.use_mock();
        self.0.borrow_mut().mock = Some(Box::new(move |_| delay));
    }

    /// `EXPECT_CALL(*delay(), GetDelay).Times(0)`.
    pub(super) fn get_delay_forbidden(&self) {
        self.use_mock();
        self.0.borrow_mut().mock = Some(Box::new(|_| panic!("unexpected GetDelay call")));
    }

    /// Sets a `GetDelay` expectation that checks its argument and returns a
    /// value, such as `EXPECT_CALL(*delay(), GetDelay(first)).WillOnce(...)`.
    pub(super) fn get_delay_expects(&self, f: impl FnMut(TimeDelta) -> TimeDelta + 'static) {
        self.use_mock();
        self.0.borrow_mut().mock = Some(Box::new(f));
    }
}

impl DelayProvider for DelayHandle {
    fn get_delay(&self, last_delay: TimeDelta) -> TimeDelta {
        let mut guard = self.0.borrow_mut();
        let state = &mut *guard;
        match state.mock.as_mut() {
            Some(mock) => mock(last_delay),
            None => state.base.get_delay(last_delay),
        }
    }

    fn get_initial_delay(&self, model_neutral_state: &ModelNeutralState) -> TimeDelta {
        self.0.borrow().base.get_initial_delay(model_neutral_state)
    }
}

/// The sync share times that the tests record, as `SyncShareTimes`.
#[derive(Clone, Default)]
pub(super) struct SyncShareTimes(Rc<RefCell<Vec<TimeTicks>>>);

impl SyncShareTimes {
    pub(super) fn len(&self) -> usize {
        self.0.borrow().len()
    }

    pub(super) fn get(&self, index: usize) -> TimeTicks {
        self.0.borrow()[index]
    }

    fn push(&self, time: TimeTicks) -> usize {
        let mut times = self.0.borrow_mut();
        times.push(time);
        times.len()
    }
}

/// When `RecordSyncShare` quits the run loop.
#[derive(Clone, Copy)]
pub(super) enum Quit {
    /// `RecordSyncShare`: after every call.
    Always,
    /// `RecordSyncShareMultiple(times, n, ...)`: once `n` calls are recorded.
    AtCount(usize),
}

/// `RecordSyncShare` and `RecordSyncShareMultiple`: records the time of the
/// call and returns `success`.
pub(super) fn record(env: &FakeEnv, times: &SyncShareTimes, quit: Quit, success: bool) -> Step {
    let env = env.clone();
    let times = times.clone();
    Box::new(move |call| {
        let count = times.push(call.now);
        match quit {
            Quit::Always => env.quit_loop_now(),
            Quit::AtCount(limit) => {
                assert!(count <= limit, "more syncs than expected");
                if count >= limit {
                    env.quit_loop_now();
                }
            }
        }
        CycleOutcome {
            success,
            model_neutral_state: call.state.borrow().clone(),
        }
    })
}

/// A step that runs `effect` on the call, then does what `inner` does. This is
/// how the `Simulate*` actions combine with `RecordSyncShare` in the C++ file.
pub(super) fn with_effect(effect: impl Fn(&CycleCall<'_>) + 'static, mut inner: Step) -> Step {
    Box::new(move |call| {
        effect(call);
        inner(call)
    })
}

/// `SimulatePollSuccess` and `SimulateNormalSuccess` and the other successful
/// effects, which set results on the cycle. The outcome carries the result.
pub(super) fn no_effect(_call: &CycleCall<'_>) {}

/// `SimulateConnectionFailure` and `SimulateConfigureConnectionFailure`: the
/// download fails with a network error.
pub(super) fn connection_failure(call: &CycleCall<'_>) {
    call.state.borrow_mut().last_download_updates_result = SyncerError::network_error(ERR_FAILED);
}

/// `SimulateThrottled(throttle)`: the throttle goes to the delegate.
pub(super) fn throttled(throttle: TimeDelta) -> impl Fn(&CycleCall<'_>) {
    move |call| call.delegate.on_throttled(throttle)
}

/// `SimulateTypeThrottled(type, throttle)`.
pub(super) fn type_throttled(data_type: DataType, throttle: TimeDelta) -> impl Fn(&CycleCall<'_>) {
    move |call| {
        call.delegate
            .on_types_throttled(set(&[data_type]), throttle)
    }
}

/// `SimulatePartialFailure(type)`: the type is backed off.
pub(super) fn partial_failure(data_type: DataType) -> impl Fn(&CycleCall<'_>) {
    move |call| call.delegate.on_types_backed_off(set(&[data_type]))
}

/// `SimulatePollIntervalUpdate(new_poll)`.
pub(super) fn update_poll_interval(new_poll: TimeDelta) -> impl Fn(&CycleCall<'_>) {
    move |call| call.delegate.on_received_poll_interval_update(new_poll)
}

/// A set of data types, as the C++ braced lists are.
pub(super) fn set(types: &[DataType]) -> DataTypeSet {
    DataTypeSet::from_types(types)
}

/// `CreateValidAccessTokenInfo(token)`: a token that expires in an hour.
pub(super) fn valid_token(queue: &TaskQueue, token: &str) -> AccessTokenInfo {
    AccessTokenInfo::new(
        token.to_string(),
        queue.now() + TimeDelta::from_hours(1),
        String::new(),
    )
}

/// The fixture. `RebuildScheduler` and its variants build the scheduler again,
/// with the same connection and the same feature list.
pub(super) struct Fixture {
    pub(super) queue: TaskQueue,
    pub(super) env: FakeEnv,
    pub(super) delay: DelayHandle,
    pub(super) features: FeatureList,
    pub(super) ignore_auth: bool,
    pub(super) sched: SyncSchedulerImpl<FakeEnv>,
}

impl Fixture {
    /// `SetUp()`: a scheduler with the default delays, the poll interval of
    /// thirty minutes, and the four connected types.
    pub(super) fn new() -> Self {
        let queue = TaskQueue::default();
        let env = FakeEnv::new(queue.clone());
        let mut features = FeatureList::default();
        features.set_enabled(propagated_token_feature(), false);
        let (sched, delay) = build(&queue, &env, &features, false);
        let fixture = Self {
            queue,
            env,
            delay,
            features,
            ignore_auth: false,
            sched,
        };
        fixture.link();
        fixture.set_default_local_change_nudge_delays();
        fixture
    }

    fn link(&self) {
        *self.env.0.scheduler.borrow_mut() = Rc::downgrade(&self.sched.inner);
    }

    /// `RebuildScheduler()`: a new scheduler with the same context.
    pub(super) fn rebuild(&mut self) {
        self.env.clear_syncer();
        let (sched, delay) = build(&self.queue, &self.env, &self.features, self.ignore_auth);
        self.sched = sched;
        self.delay = delay;
        self.link();
        self.set_default_local_change_nudge_delays();
    }

    /// `NewSchedulerForLocalBackend()`: a scheduler that ignores credentials.
    pub(super) fn new_scheduler_for_local_backend(&mut self) {
        self.ignore_auth = true;
        self.rebuild();
    }

    /// `RebuildSchedulerWithAccessTokenFetcher(&fetcher)`: the context has a
    /// fetcher, and the fetch actions are the test's.
    pub(super) fn rebuild_with_fetcher(&mut self) {
        self.env.set_has_fetcher(true);
        self.rebuild();
    }

    /// `ScopedFeatureList` for `kSyncUsePropagatedAccessToken`, set for the
    /// next scheduler that is built.
    pub(super) fn set_propagated_token(&mut self, enabled: bool) {
        self.features
            .set_enabled(propagated_token_feature(), enabled);
    }

    /// `SetDefaultLocalChangeNudgeDelays()`.
    fn set_default_local_change_nudge_delays(&self) {
        for data_type in DataTypeSet::all().iter() {
            self.sched
                .inner
                .nudge_tracker
                .borrow_mut()
                .set_local_change_delay_ignoring_min_for_test(data_type, TimeDelta::ZERO);
        }
    }

    /// The scheduler's shared part, for the checks that the C++ does on its
    /// private members.
    pub(super) fn inner(&self) -> &Inner<FakeEnv> {
        &self.sched.inner
    }

    /// `RunLoop()`: runs until a `QuitLoopNow` reaches this loop.
    pub(super) fn run_loop(&self) {
        let run = RunLoop::default();
        let quit: Rc<dyn Fn()> = Rc::new(run.quit_closure());
        let previous = self.env.0.quit.replace(Some(quit));
        let finished = run.run(&self.queue);
        assert!(finished, "RunLoop would wait forever: no tasks are left");
        *self.env.0.quit.borrow_mut() = previous;
    }

    /// `PumpLoop()`: runs the tasks that are due now, up to a quit that is
    /// posted behind them.
    pub(super) fn pump_loop(&self) {
        let env = self.env.clone();
        self.queue.post(move || env.quit_loop_now());
        self.run_loop();
    }

    /// `StopSyncScheduler()`: quits the loop. The scheduler keeps running.
    pub(super) fn stop_sync_scheduler(&self) {
        self.pump_loop();
    }

    /// `StartSyncScheduler(last_poll_time)`.
    pub(super) fn start_sync_scheduler(&mut self, last_poll_time: Time) {
        self.sched.start(Mode::NormalMode, last_poll_time);
    }

    /// `StartSyncConfiguration()`.
    pub(super) fn start_sync_configuration(&mut self) {
        self.sched.start(Mode::ConfigurationMode, Time::default());
    }

    /// `RunAndGetBackoff()`.
    pub(super) fn run_and_get_backoff(&mut self) -> bool {
        self.start_sync_scheduler(Time::default());
        self.sched.schedule_local_nudge(DataType::Themes);
        self.run_loop();
        self.sched.is_global_backoff()
    }

    /// `task_environment_.FastForwardBy(delta)`.
    pub(super) fn fast_forward_by(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }

    /// `GetThrottledTypes()`.
    pub(super) fn throttled_types(&self) -> DataTypeSet {
        let tracker = self.inner().nudge_tracker.borrow();
        tracker
            .get_blocked_types()
            .iter()
            .filter(|&data_type| {
                tracker.get_type_blocking_mode(data_type)
                    == components_sync_s4::engine::cycle::data_type_tracker::BlockingMode::Throttled
            })
            .fold(DataTypeSet::default(), |mut out, data_type| {
                out.put(data_type);
                out
            })
    }

    /// `GetBackedOffTypes()`.
    pub(super) fn backed_off_types(&self) -> DataTypeSet {
        use components_sync_s4::engine::cycle::data_type_tracker::BlockingMode;
        let tracker = self.inner().nudge_tracker.borrow();
        tracker
            .get_blocked_types()
            .iter()
            .filter(|&data_type| {
                matches!(
                    tracker.get_type_blocking_mode(data_type),
                    BlockingMode::ExponentialBackoff | BlockingMode::ExponentialBackoffRetrying
                )
            })
            .fold(DataTypeSet::default(), |mut out, data_type| {
                out.put(data_type);
                out
            })
    }

    /// `IsAnyTypeBlocked()`.
    pub(super) fn is_any_type_blocked(&self) -> bool {
        self.inner().nudge_tracker.borrow().is_any_type_blocked()
    }

    /// `BlockTimerIsRunning()`.
    pub(super) fn block_timer_is_running(&self) -> bool {
        self.inner().pending_wakeup_is_running()
    }

    /// `GetPendingWakeupTimerDelay()`: the time left on the wakeup timer.
    pub(super) fn pending_wakeup_timer_delay(&self) -> TimeDelta {
        assert!(self.block_timer_is_running());
        self.inner().pending_wakeup_desired_run_time() - self.queue.now_ticks()
    }

    /// `AnalyzePollRun(times, min_num_samples, optimal_start, poll_interval)`.
    pub(super) fn analyze_poll_run(
        &self,
        times: &SyncShareTimes,
        min_num_samples: usize,
        optimal_start: TimeTicks,
        poll_interval: TimeDelta,
    ) {
        assert!(times.len() >= min_num_samples);
        for i in 0..times.len() {
            let optimal_next_sync = optimal_start + poll_interval.mul(i as i64);
            assert!(times.get(i) >= optimal_next_sync, "SyncShare # ({i})");
        }
    }

    /// `DisconnectDataType(type)`.
    pub(super) fn disconnect_data_type(&self, data_type: DataType) {
        let mut connected = self.env.connected();
        connected.remove(data_type);
        self.env.set_connected(connected);
    }

    /// `connection()->SetServerNotReachable()` and `UpdateConnectionStatus()`.
    pub(super) fn set_server_not_reachable(&self) {
        self.env
            .set_server_status(ServerConnectionCode::ConnectionUnavailable);
    }

    /// `connection()->SetServerReachable()` and `UpdateConnectionStatus()`.
    pub(super) fn set_server_reachable(&self) {
        self.env
            .set_server_status(ServerConnectionCode::ServerConnectionOk);
    }
}

/// Builds a scheduler on the environment, with the delay provider of the
/// tests. Returns the delay handle that the scheduler uses.
fn build(
    queue: &TaskQueue,
    env: &FakeEnv,
    features: &FeatureList,
    ignore_auth: bool,
) -> (SyncSchedulerImpl<FakeEnv>, DelayHandle) {
    let delay = DelayHandle::new();
    let sched = SyncSchedulerImpl::with_delay_provider(
        "TestSyncScheduler",
        Box::new(delay.clone()),
        features.clone(),
        env.clone(),
        queue.clone(),
        Histograms::default(),
        ignore_auth,
    );
    (sched, delay)
}

/// `default_delay()`, the zero delay.
pub(super) fn default_delay() -> TimeDelta {
    TimeDelta::ZERO
}

/// `long_delay()`.
pub(super) fn long_delay() -> TimeDelta {
    TimeDelta::from_secs(60)
}

/// `Return(success)`: the step does nothing but return the result.
pub(super) fn returns(success: bool) -> Step {
    Box::new(move |call| CycleOutcome {
        success,
        model_neutral_state: call.state.borrow().clone(),
    })
}

/// `QuitLoopNowAction(success)`: quits the run loop, then returns the result.
pub(super) fn quit_with(env: &FakeEnv, success: bool) -> Step {
    let env = env.clone();
    Box::new(move |call| {
        env.quit_loop_now();
        CycleOutcome {
            success,
            model_neutral_state: call.state.borrow().clone(),
        }
    })
}

/// `StopScheduler(scheduler)`: the step stops the scheduler, as the C++ action
/// does with `scheduler->Stop()`.
pub(super) fn stop_scheduler(env: &FakeEnv) -> impl Fn(&CycleCall<'_>) {
    let env = env.clone();
    move |_call| {
        let inner = env
            .0
            .scheduler
            .borrow()
            .upgrade()
            .expect("the scheduler is alive");
        inner.stop();
    }
}

/// Wraps `inner` so that the cycle must carry `token`, as the
/// `SyncCycleHasAccessToken` matcher checks.
pub(super) fn expect_token(token: &'static str, inner: Step) -> Step {
    with_effect(
        move |call| assert_eq!(call.token.token, token, "access token of the cycle"),
        inner,
    )
}

/// A counter of ready tasks, for `base::MockOnceClosure`.
#[derive(Clone, Default)]
pub(super) struct Ready(Rc<Cell<u32>>);

impl Ready {
    pub(super) fn count(&self) -> u32 {
        self.0.get()
    }

    /// The closure for `ScheduleConfiguration`.
    pub(super) fn task(&self) -> Box<dyn FnOnce()> {
        let counter = self.0.clone();
        Box::new(move || counter.set(counter.get() + 1))
    }
}

impl Fixture {
    /// `BackoffTriggersSyncSchedulerImplTest::SetUp`: the mock delay of 10 ms.
    pub(super) fn new_backoff() -> Self {
        let fixture = Self::new();
        fixture.delay.get_delay_returns(TimeDelta::from_millis(10));
        fixture
    }

    /// `TearDown()`: pumps, clears the syncer's expectations, and pumps again.
    pub(super) fn tear_down(&self) {
        self.pump_loop();
        self.env.verify_and_clear_syncer();
        self.pump_loop();
    }
}

/// `sync_pb::SyncEnums::RECONFIGURATION`, the origin of the configure calls.
pub(super) const RECONFIGURATION_ORIGIN: SyncEnums_GetUpdatesOrigin =
    SyncEnums_GetUpdatesOrigin::RECONFIGURATION;
