// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `SyncSchedulerImpl`, from `components/sync/engine/sync_scheduler_impl.h` and
//! `.cc`.
//!
//! The C++ calls the syncer and the sync cycle directly. Here they are the
//! calls of [`SchedulerEnvironment`], which the caller implements: the sync
//! cycle context, the connection manager, the access token fetcher, the
//! listeners and the syncer. The scheduler's own logic (nudges, throttling,
//! backoff, polling, and the access token handshake) is all here.
//!
//! Time comes from the task queue, which is also the clock: the poll timer is
//! a wall clock timer, and the wakeup timer is a one-shot timer on the queue.
//! The C++ `SDVLOG` logging is left out.
//!
//! The scheduler is shared with its cycles, which call back into it through
//! [`Delegate`]. No `RefCell` borrow is held across a call into the
//! environment or into the delegate.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_base_2::data_type::{
    data_type_histogram_value, protocol_types, DataType, DataTypeSet,
};
use components_sync_s1::base::features::SYNC_USE_PROPAGATED_ACCESS_TOKEN;
use components_sync_s2::engine::sync_protocol_error::{
    ClientAction, SyncProtocolError, SyncProtocolErrorType,
};
use components_sync_s3::engine::polling_constants::INITIAL_BACKOFF_RETRY_TIME;
use components_sync_s4::engine::backoff_delay_provider::BackoffDelayProvider;
use components_sync_s4::engine::cycle::data_type_tracker::{BlockingMode, WaitInterval};
use components_sync_s4::engine::cycle::model_neutral_state::ModelNeutralState;
use components_sync_s4::engine::cycle::nudge_tracker::NudgeTracker;
use components_sync_s7::engine::net::server_connection_manager::ServerConnectionCode;
use net_base_s5::network_change_notifier::ConnectionType;
use services_on_device_model_s3::sync_cycle::Delegate;
use services_on_device_model_s3::sync_scheduler::{Mode, SyncScheduler};

/// The result of one sync cycle, as the scheduler reads it: whether it
/// succeeded, and the model neutral state of the cycle.
#[derive(Clone, Debug)]
pub struct CycleOutcome {
    /// Whether the cycle reached the server and finished.
    pub success: bool,
    /// The state of the cycle that a failure is judged by.
    pub model_neutral_state: ModelNeutralState,
}

/// A notification for the sync engine listeners, from the scheduler.
#[derive(Clone, Debug, PartialEq)]
pub enum ListenerNotification {
    /// `OnRetryTimeChanged`. The default time means no retry is pending.
    RetryTimeChanged(Time),
    /// `OnThrottledTypesChanged`.
    ThrottledTypesChanged(DataTypeSet),
    /// `OnBackedOffTypesChanged`.
    BackedOffTypesChanged(DataTypeSet),
    /// `OnActionableProtocolError`.
    ActionableProtocolError(SyncProtocolError),
    /// `OnMigrationRequested`.
    MigrationRequested(DataTypeSet),
}

/// Everything that the scheduler calls on the sync engine. The engine runs the
/// cycles, and the methods take `&self`: the engine keeps its own state behind
/// interior mutability, since the scheduler is called back during a cycle.
pub trait SchedulerEnvironment: 'static {
    /// `cycle_context_->GetConnectedTypes()`.
    fn connected_types(&self) -> DataTypeSet;

    /// `connection_manager()->server_status()`.
    fn server_status(&self) -> ServerConnectionCode;

    /// `connection_manager()->HasCachedAccessToken()`.
    fn has_cached_access_token(&self) -> bool;

    /// Whether `sync_access_token_fetcher()` is not null.
    fn has_access_token_fetcher(&self) -> bool;

    /// `sync_access_token_fetcher()->FetchAccessToken(callback)`. The callback
    /// runs later, with the token.
    fn fetch_access_token(&self, callback: Box<dyn FnOnce(AccessTokenInfo)>);

    /// `cycle_context_->set_notifications_enabled(enabled)`.
    fn set_notifications_enabled(&self, enabled: bool);

    /// `active_devices_invalidation_info().IsSingleClientForTypes(types)`.
    fn is_single_client_for_types(&self, types: DataTypeSet) -> bool;

    /// `cycle_context_->listeners()`: sends the notification to every listener.
    fn notify_listeners(&self, notification: ListenerNotification);

    /// `syncer_->IsSyncing()`.
    fn is_syncing(&self) -> bool;

    /// `syncer_->NormalSyncShare(types, &nudge_tracker_, &cycle)` in a cycle
    /// with the given token and delegate. The tracker is borrowed only for the
    /// calls the cycle makes on it.
    fn normal_sync_share(
        &self,
        types: DataTypeSet,
        nudge_tracker: &RefCell<NudgeTracker<TaskQueue>>,
        access_token_info: AccessTokenInfo,
        delegate: &dyn Delegate,
    ) -> CycleOutcome;

    /// `syncer_->ConfigureSyncShare(types, origin, &cycle)`.
    fn configure_sync_share(
        &self,
        types: DataTypeSet,
        origin: SyncEnums_GetUpdatesOrigin,
        access_token_info: AccessTokenInfo,
        delegate: &dyn Delegate,
    ) -> CycleOutcome;

    /// `syncer_->PollSyncShare(types, &cycle)`.
    fn poll_sync_share(
        &self,
        types: DataTypeSet,
        access_token_info: AccessTokenInfo,
        delegate: &dyn Delegate,
    ) -> CycleOutcome;

    /// `SyncCycle(cycle_context_, this, token).TakeSnapshot()`, sent to the
    /// listeners as the status changed event of the scheduler's start.
    fn send_initial_snapshot(&self, delegate: &dyn Delegate);

    /// `cycle_context_->poll_interval()`, read once in the constructor.
    fn poll_interval(&self) -> TimeDelta;
}

/// The delays of exponential backoff: `BackoffDelayProvider`, as the scheduler
/// calls it. A test can use another provider, as the C++ `MockDelayProvider`
/// does.
pub trait DelayProvider {
    /// `GetDelay(last_delay)`.
    fn get_delay(&self, last_delay: TimeDelta) -> TimeDelta;

    /// `GetInitialDelay(model_neutral_state)`.
    fn get_initial_delay(&self, model_neutral_state: &ModelNeutralState) -> TimeDelta;
}

impl DelayProvider for BackoffDelayProvider {
    fn get_delay(&self, last_delay: TimeDelta) -> TimeDelta {
        BackoffDelayProvider::get_delay(self, last_delay)
    }

    fn get_initial_delay(&self, model_neutral_state: &ModelNeutralState) -> TimeDelta {
        BackoffDelayProvider::get_initial_delay(self, model_neutral_state)
    }
}

/// `SyncSchedulerImpl::ConfigurationParams`: a configuration that waits for its
/// cycle.
struct ConfigurationParams {
    origin: SyncEnums_GetUpdatesOrigin,
    types_to_download: DataTypeSet,
    // Taken out when the task runs, as the C++ moves it out.
    ready_task: Option<Box<dyn FnOnce()>>,
}

/// `base::OneShotTimer` on the task queue. The desired run time is kept for
/// `desired_run_time()`.
#[derive(Default)]
struct OneShotTimer {
    task: Option<TaskId>,
    desired_run_time: TimeTicks,
}

/// `base::WallClockTimer` on the task queue.
#[derive(Default)]
struct WallClockTimer {
    task: Option<TaskId>,
}

/// `RespectGlobalBackoff`: whether a job waits for the global backoff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RespectGlobalBackoff(pub bool);

/// `SyncSchedulerImpl::PollAdjustType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PollAdjustType {
    ForceReset,
    UpdateInterval,
}

/// The state that the scheduler changes. It is never borrowed across a call
/// into the environment or the delegate.
struct State {
    started: bool,
    syncer_poll_interval: TimeDelta,
    poll_timer: WallClockTimer,
    mode: Mode,
    wait_interval: Option<WaitInterval>,
    pending_wakeup_timer: OneShotTimer,
    pending_configure_params: Option<ConfigurationParams>,
    last_poll_reset_time: Time,
    force_short_nudge_delay_for_test: bool,
    pending_access_token_request_backoff: Option<RespectGlobalBackoff>,
    waiting_for_credentials: bool,
    // Increased by `stop`. A posted callback from before a stop does nothing,
    // as the C++ `InvalidateWeakPtrs()` makes it.
    generation: u64,
}

/// `kLocalChangeNudgeDelayForTest`.
const LOCAL_CHANGE_NUDGE_DELAY_FOR_TEST: TimeDelta = TimeDelta::from_millis(1);

/// `IsConfigRelatedUpdateOriginValue()`.
fn is_config_related_update_origin_value(origin: SyncEnums_GetUpdatesOrigin) -> bool {
    [
        SyncEnums_GetUpdatesOrigin::RECONFIGURATION,
        SyncEnums_GetUpdatesOrigin::MIGRATION,
        SyncEnums_GetUpdatesOrigin::NEW_CLIENT,
        SyncEnums_GetUpdatesOrigin::NEWLY_SUPPORTED_DATATYPE,
        SyncEnums_GetUpdatesOrigin::PROGRAMMATIC,
    ]
    .contains(&origin)
}

/// `ShouldRequestEarlyExit()`.
fn should_request_early_exit(error: &SyncProtocolError) -> bool {
    match error.error_type {
        SyncProtocolErrorType::SyncSuccess
        | SyncProtocolErrorType::MigrationDone
        | SyncProtocolErrorType::Throttled
        | SyncProtocolErrorType::TransientError
        | SyncProtocolErrorType::PartialFailure
        | SyncProtocolErrorType::UnknownError => false,
        SyncProtocolErrorType::NotMyBirthday
        | SyncProtocolErrorType::ClientDataObsolete
        | SyncProtocolErrorType::DisabledByAdmin
        | SyncProtocolErrorType::EncryptionObsolete => true,
        // These cases should not occur here, but since the error ultimately
        // comes from the server, handle them gracefully (by not doing anything
        // in particular).
        SyncProtocolErrorType::Conflict | SyncProtocolErrorType::InvalidMessage => false,
    }
}

/// `IsActionableProtocolError()`.
fn is_actionable_protocol_error(error: &SyncProtocolError) -> bool {
    error.action != ClientAction::UnknownAction
}

/// `GetModeString()`.
pub fn get_mode_string(mode: Mode) -> &'static str {
    match mode {
        Mode::ConfigurationMode => "CONFIGURATION_MODE",
        Mode::NormalMode => "NORMAL_MODE",
    }
}

/// The set difference of two type sets.
fn difference(a: DataTypeSet, b: DataTypeSet) -> DataTypeSet {
    let mut result = DataTypeSet::default();
    for data_type in a.iter() {
        if !b.has(data_type) {
            result.put(data_type);
        }
    }
    result
}

/// The shared part of the scheduler, which the timers and the posted tasks
/// reach through a `Weak`.
pub struct Inner<E: SchedulerEnvironment> {
    name: String,
    env: E,
    queue: TaskQueue,
    histograms: Histograms,
    delay_provider: Box<dyn DelayProvider>,
    features: FeatureList,
    nudge_tracker: RefCell<NudgeTracker<TaskQueue>>,
    ignore_auth_credentials: bool,
    state: RefCell<State>,
    weak_self: Weak<Inner<E>>,
}

/// `SyncSchedulerImpl`. The handle stops the scheduler when it is dropped, as
/// the C++ destructor calls `Stop()`.
pub struct SyncSchedulerImpl<E: SchedulerEnvironment> {
    inner: Rc<Inner<E>>,
}

impl<E: SchedulerEnvironment> SyncSchedulerImpl<E> {
    /// `SyncSchedulerImpl(name, delay_provider, context, syncer,
    /// ignore_auth_credentials)`. The environment stands for the context and
    /// the syncer, and the queue is the clock and the timers. The histograms
    /// stand for the `base::UmaHistogram` calls.
    ///
    /// # Panics
    ///
    /// Panics if credentials are ignored and the environment has an access
    /// token fetcher, as the C++ `CHECK` does.
    pub fn new(
        name: &str,
        delay_provider: BackoffDelayProvider,
        features: FeatureList,
        env: E,
        queue: TaskQueue,
        histograms: Histograms,
        ignore_auth_credentials: bool,
    ) -> Self {
        Self::with_delay_provider(
            name,
            Box::new(delay_provider),
            features,
            env,
            queue,
            histograms,
            ignore_auth_credentials,
        )
    }

    /// The constructor with any [`DelayProvider`]. `new` is this with the
    /// `BackoffDelayProvider`.
    ///
    /// # Panics
    ///
    /// Panics if credentials are ignored and the environment has an access
    /// token fetcher, as the C++ `CHECK` does.
    pub fn with_delay_provider(
        name: &str,
        delay_provider: Box<dyn DelayProvider>,
        features: FeatureList,
        env: E,
        queue: TaskQueue,
        histograms: Histograms,
        ignore_auth_credentials: bool,
    ) -> Self {
        // When credentials are ignored (e.g., local sync), access tokens are
        // never used or fetched.
        assert!(!ignore_auth_credentials || !env.has_access_token_fetcher());
        let syncer_poll_interval = env.poll_interval();
        let nudge_tracker = RefCell::new(NudgeTracker::with_clock(queue.clone()));
        let inner = Rc::new_cyclic(|weak| Inner {
            name: name.to_string(),
            env,
            queue,
            histograms,
            delay_provider,
            features,
            nudge_tracker,
            ignore_auth_credentials,
            state: RefCell::new(State {
                started: false,
                syncer_poll_interval,
                poll_timer: WallClockTimer::default(),
                mode: Mode::ConfigurationMode,
                wait_interval: None,
                pending_wakeup_timer: OneShotTimer::default(),
                pending_configure_params: None,
                last_poll_reset_time: Time::default(),
                force_short_nudge_delay_for_test: false,
                pending_access_token_request_backoff: None,
                waiting_for_credentials: false,
                generation: 0,
            }),
            weak_self: weak.clone(),
        });
        Self { inner }
    }

    /// The name of the scheduler, which the C++ logs with each message.
    pub fn name(&self) -> &str {
        &self.inner.name
    }

    /// The environment, for the owner of the scheduler.
    pub fn environment(&self) -> &E {
        &self.inner.env
    }

    /// `IsGlobalThrottle()`.
    pub fn is_global_throttle(&self) -> bool {
        self.inner.is_global_throttle()
    }

    /// `IsGlobalBackoff()`.
    pub fn is_global_backoff(&self) -> bool {
        self.inner.is_global_backoff()
    }

    /// `ForceShortNudgeDelayForTest()`.
    pub fn force_short_nudge_delay_for_test(&self) {
        self.inner.force_short_nudge_delay_for_test();
    }

    /// `OnServerConnectionErrorFixed()`. It is also called by the owner when a
    /// connection error is fixed.
    pub fn on_server_connection_error_fixed(&self) {
        self.inner.on_server_connection_error_fixed();
    }
}

impl<E: SchedulerEnvironment> Drop for SyncSchedulerImpl<E> {
    /// `~SyncSchedulerImpl()`: calls `Stop()`.
    fn drop(&mut self) {
        self.inner.stop();
    }
}

impl<E: SchedulerEnvironment> Inner<E> {
    fn is_global_throttle(&self) -> bool {
        matches!(
            self.state.borrow().wait_interval,
            Some(WaitInterval {
                mode: BlockingMode::Throttled,
                ..
            })
        )
    }

    fn is_global_backoff(&self) -> bool {
        matches!(
            self.state.borrow().wait_interval,
            Some(WaitInterval {
                mode: BlockingMode::ExponentialBackoff,
                ..
            })
        )
    }

    fn now(&self) -> Time {
        self.queue.now()
    }

    /// `base::FeatureList::IsEnabled(kSyncUsePropagatedAccessToken)`.
    fn propagated_access_token_enabled(&self) -> bool {
        self.features.is_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN)
    }

    fn now_ticks(&self) -> TimeTicks {
        self.queue.now_ticks()
    }

    /// Posts `task` to run now or after `delay`, and drops it if `stop` has
    /// been called since. The C++ binds the task to the weak pointer.
    fn post_guarded(&self, delay: Option<TimeDelta>, task: impl FnOnce(&Inner<E>) + 'static) {
        let generation = self.state.borrow().generation;
        let weak = self.weak_self.clone();
        let run = move || {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if inner.state.borrow().generation != generation {
                return;
            }
            task(&inner);
        };
        match delay {
            Some(delay) => {
                self.queue.post_delayed(delay, run);
            }
            None => {
                self.queue.post(run);
            }
        }
    }

    /// `OnCredentialsUpdated()`.
    fn on_credentials_updated(&self) {
        // If this is the first time we got credentials, or we were previously
        // in an auth error state (or skipped a sync cycle waiting for
        // credentials), then try connecting to the server now.
        let server_status = self.env.server_status();
        let waiting = self.state.borrow().waiting_for_credentials;
        if waiting
            || server_status == ServerConnectionCode::Uninitialized
            || server_status == ServerConnectionCode::SyncAuthError
        {
            self.state.borrow_mut().waiting_for_credentials = false;
            self.on_server_connection_error_fixed();
        }
    }

    /// `OnConnectionStatusChange(type)`.
    fn on_connection_status_change(&self, connection_type: ConnectionType) {
        if connection_type != ConnectionType::None
            && self.env.server_status() == ServerConnectionCode::ConnectionUnavailable
        {
            // Optimistically assume that the connection is fixed and try
            // connecting.
            self.on_server_connection_error_fixed();
        }
    }

    /// `OnServerConnectionErrorFixed()`.
    fn on_server_connection_error_fixed(&self) {
        // There could be a pending nudge or configuration job in several cases:
        //
        // 1. The client is in exponential backoff.
        // 2. The client is throttled.
        // 3. A previous auth error got fixed.
        // 4. A nudge happened while in configuration mode.
        //
        // In all cases except (2), we want to retry contacting the server. We
        // ignore global backoff to achieve this, and note that nothing can
        // bypass a kThrottled WaitInterval - the only thing that has the
        // authority to do that is the Unthrottle timer.
        self.try_sync_cycle_job(RespectGlobalBackoff(false));
    }

    /// `Start(mode, last_poll_time)`.
    fn start(&self, mode: Mode, last_poll_time: Time) {
        let (old_mode, first_start) = {
            let mut state = self.state.borrow_mut();
            let first_start = !state.started;
            state.started = true;
            (state.mode, first_start)
        };
        if first_start {
            self.send_initial_snapshot();
        }
        self.state.borrow_mut().mode = mode;

        let now = self.now();
        // Only adjust the poll reset time if the last poll is valid and in the
        // past.
        if !last_poll_time.is_null() && last_poll_time <= now {
            self.state.borrow_mut().last_poll_reset_time = last_poll_time;
        }

        if old_mode != mode && mode == Mode::NormalMode {
            // We just got back to normal mode. Let's try to run the work that
            // was queued up while we were configuring.
            self.adjust_polling(PollAdjustType::UpdateInterval);
            // Will kick start poll timer if needed.
            let types = self.get_enabled_and_unblocked_types();
            let sync_required = self.nudge_tracker.borrow().is_sync_required(types);
            if sync_required && self.can_run_nudge_job_now(RespectGlobalBackoff(true)) {
                self.try_sync_cycle_job(RespectGlobalBackoff(true));
            }
        }
    }

    /// `GetEnabledAndUnblockedTypes()`.
    fn get_enabled_and_unblocked_types(&self) -> DataTypeSet {
        let enabled_types = self.env.connected_types();
        let enabled_protocol_types = protocol_types().intersection(enabled_types);
        let blocked_types = self.nudge_tracker.borrow().get_blocked_types();
        difference(enabled_protocol_types, blocked_types)
    }

    /// `SetHasPendingInvalidations(type, has_invalidation)`.
    fn set_has_pending_invalidations(&self, data_type: DataType, has_invalidation: bool) {
        self.nudge_tracker
            .borrow_mut()
            .set_has_pending_invalidations(data_type, has_invalidation);
    }

    /// `SendInitialSnapshot()`.
    fn send_initial_snapshot(&self) {
        self.env.send_initial_snapshot(self);
    }

    /// `ScheduleConfiguration(origin, types_to_download, ready_task)`.
    fn schedule_configuration(
        &self,
        origin: SyncEnums_GetUpdatesOrigin,
        types_to_download: DataTypeSet,
        ready_task: Box<dyn FnOnce()>,
    ) {
        debug_assert!(is_config_related_update_origin_value(origin));
        debug_assert_eq!(self.state.borrow().mode, Mode::ConfigurationMode);
        debug_assert!(
            self.state.borrow().started,
            "Scheduler must be running to configure."
        );
        // Only one configuration is allowed at a time. Verify we're not waiting
        // for a pending configure job.
        debug_assert!(self.state.borrow().pending_configure_params.is_none());

        // Only reconfigure if we have types to download.
        if !types_to_download.empty() {
            // Cache configuration parameters since TrySyncCycleJob() posts a
            // task.
            self.state.borrow_mut().pending_configure_params = Some(ConfigurationParams {
                origin,
                types_to_download,
                ready_task: Some(ready_task),
            });
            self.try_sync_cycle_job(RespectGlobalBackoff(true));
        } else {
            // No change in routing info, calling ready task directly.
            ready_task();
        }
    }

    /// `CanRunJobNow(respect_backoff)`.
    fn can_run_job_now(&self, respect_backoff: RespectGlobalBackoff) -> bool {
        if self.is_global_throttle() {
            return false;
        }
        if self.is_global_backoff() && respect_backoff.0 {
            return false;
        }
        if !self.ignore_auth_credentials
            && !self.propagated_access_token_enabled()
            && !self.env.has_cached_access_token()
        {
            return false;
        }
        true
    }

    /// `CanRunNudgeJobNow(respect_backoff)`.
    fn can_run_nudge_job_now(&self, respect_backoff: RespectGlobalBackoff) -> bool {
        if !self.can_run_job_now(respect_backoff) {
            return false;
        }
        let enabled_types = self.env.connected_types();
        if self
            .nudge_tracker
            .borrow()
            .get_blocked_types()
            .has_all(enabled_types)
        {
            // Not running a nudge because we're fully type throttled or backed
            // off.
            return false;
        }
        if self.state.borrow().mode != Mode::NormalMode {
            return false;
        }
        true
    }

    /// `ScheduleLocalNudge(type)`.
    fn schedule_local_nudge(&self, data_type: DataType) {
        let mut single_type = DataTypeSet::default();
        single_type.put(data_type);
        let single_client = self.env.is_single_client_for_types(single_type);
        let nudge_delay = self.nudge_tracker.borrow_mut().record_local_change(
            data_type,
            single_client,
            &self.features,
            &self.histograms,
        );
        self.schedule_nudge_impl(nudge_delay);
    }

    /// `ScheduleLocalRefreshRequest(types)`.
    fn schedule_local_refresh_request(&self, types: DataTypeSet) {
        debug_assert!(!types.empty());
        let nudge_delay = self
            .nudge_tracker
            .borrow_mut()
            .record_local_refresh_request(types);
        self.schedule_nudge_impl(nudge_delay);
    }

    /// `ScheduleInvalidationNudge(data_type)`.
    fn schedule_invalidation_nudge(&self, data_type: DataType) {
        debug_assert!(!self.env.is_syncing());
        let nudge_delay = self
            .nudge_tracker
            .borrow_mut()
            .get_remote_invalidation_delay(data_type);
        self.schedule_nudge_impl(nudge_delay);
    }

    /// `ScheduleInitialSyncNudge(data_type)`.
    fn schedule_initial_sync_nudge(&self, data_type: DataType) {
        debug_assert!(!self.env.is_syncing());
        self.nudge_tracker
            .borrow_mut()
            .record_initial_sync_required(data_type);
        self.schedule_nudge_impl(TimeDelta::default());
    }

    /// `ScheduleNudgeImpl(delay)`.
    fn schedule_nudge_impl(&self, delay: TimeDelta) {
        if !self.state.borrow().started {
            // Dropping nudge, scheduler is not running.
            return;
        }
        if !self.can_run_nudge_job_now(RespectGlobalBackoff(true)) {
            return;
        }
        if !self.is_earlier_than_current_pending_job(delay) {
            // Old job arrives sooner than this one. Don't reschedule it.
            return;
        }
        // Either there is no existing nudge in flight or the incoming nudge
        // should be made to arrive first (preempt) the existing nudge. We
        // reschedule in either case.
        self.start_pending_wakeup(delay, Inner::perform_delayed_nudge);
    }

    /// The `pending_wakeup_timer_.Start(delay, task)` of the C++: the timer
    /// runs `task` on the scheduler after `delay`.
    fn start_pending_wakeup(&self, delay: TimeDelta, task: fn(&Inner<E>)) {
        self.stop_pending_wakeup();
        let generation = self.state.borrow().generation;
        let weak = self.weak_self.clone();
        let id = self.queue.post_delayed(delay, move || {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if inner.state.borrow().generation != generation {
                return;
            }
            task(&inner);
        });
        let desired_run_time = self.now_ticks() + delay;
        self.state.borrow_mut().pending_wakeup_timer = OneShotTimer {
            task: Some(id),
            desired_run_time,
        };
    }

    /// `pending_wakeup_timer_.Stop()`.
    fn stop_pending_wakeup(&self) {
        let task = self.state.borrow_mut().pending_wakeup_timer.task.take();
        if let Some(id) = task {
            self.queue.cancel(id);
        }
    }

    /// `pending_wakeup_timer_.IsRunning()`.
    fn pending_wakeup_is_running(&self) -> bool {
        let task = self.state.borrow().pending_wakeup_timer.task;
        task.is_some_and(|id| self.queue.is_pending(id))
    }

    /// `pending_wakeup_timer_.desired_run_time()`.
    fn pending_wakeup_desired_run_time(&self) -> TimeTicks {
        self.state.borrow().pending_wakeup_timer.desired_run_time
    }

    /// `IsEarlierThanCurrentPendingJob(delay)`.
    fn is_earlier_than_current_pending_job(&self, delay: TimeDelta) -> bool {
        let incoming_run_time = self.now_ticks() + delay;
        if self.pending_wakeup_is_running()
            && self.pending_wakeup_desired_run_time() < incoming_run_time
        {
            // Old job arrives sooner than this one.
            return false;
        }
        true
    }

    /// `Stop()`.
    fn stop(&self) {
        {
            let mut state = self.state.borrow_mut();
            // Kill any in-flight method calls.
            state.generation += 1;
            state.wait_interval = None;
        }
        self.notify_retry_time(Time::default());
        self.stop_poll_timer();
        self.stop_pending_wakeup();
        // The configuration is taken out, and dropped after the borrow ends,
        // since dropping its callback may run code.
        let configure_params = {
            let mut state = self.state.borrow_mut();
            state.pending_access_token_request_backoff = None;
            state.waiting_for_credentials = false;
            state.started = false;
            state.pending_configure_params.take()
        };
        drop(configure_params);
    }

    fn stop_poll_timer(&self) {
        let task = self.state.borrow_mut().poll_timer.task.take();
        if let Some(id) = task {
            self.queue.cancel(id);
        }
    }

    /// `DoNudgeSyncCycleJob(access_token_info)`.
    fn do_nudge_sync_cycle_job(&self, access_token_info: AccessTokenInfo) {
        let types = self.get_enabled_and_unblocked_types();
        let outcome =
            self.env
                .normal_sync_share(types, &self.nudge_tracker, access_token_info, self);
        if outcome.success {
            // That cycle took care of any outstanding work we had.
            //
            // Note that some types might have become blocked (throttled) during
            // the cycle. NudgeTracker knows of that, and won't clear any
            // "outstanding work" flags for these types.
            self.nudge_tracker
                .borrow_mut()
                .record_successful_sync_cycle_if_not_blocked(types);
            self.handle_success();
            // The poll timer may need to be restarted, in case it fired while
            // the scheduler was in an error state, ignoring the poll.
            if !self.poll_timer_is_running() {
                self.adjust_polling(PollAdjustType::UpdateInterval);
            }
        } else {
            self.handle_failure(&outcome.model_neutral_state);
        }
    }

    /// `DoConfigurationSyncCycleJob(respect_backoff, access_token_info)`.
    fn do_configuration_sync_cycle_job(
        &self,
        respect_backoff: RespectGlobalBackoff,
        access_token_info: AccessTokenInfo,
    ) {
        debug_assert_eq!(self.state.borrow().mode, Mode::ConfigurationMode);
        debug_assert!(self.state.borrow().pending_configure_params.is_some());
        if !self.can_run_job_now(respect_backoff) {
            return;
        }
        let (types, origin) = {
            let state = self.state.borrow();
            match &state.pending_configure_params {
                Some(params) => (params.types_to_download, params.origin),
                None => return,
            }
        };
        let outcome = self
            .env
            .configure_sync_share(types, origin, access_token_info, self);
        if outcome.success {
            // At this point, the initial sync for the affected types has been
            // completed. Let the nudge tracker know to avoid any spurious extra
            // requests; see also crbug.com/926184.
            self.nudge_tracker
                .borrow_mut()
                .record_initial_sync_done(types);
            // The ready task runs while the configuration is still pending, as
            // in the C++, and then the configuration is dropped.
            let ready_task = self
                .state
                .borrow_mut()
                .pending_configure_params
                .as_mut()
                .and_then(|params| params.ready_task.take());
            if let Some(ready_task) = ready_task {
                ready_task();
            }
            let finished = self.state.borrow_mut().pending_configure_params.take();
            drop(finished);
            self.handle_success();
        } else {
            self.handle_failure(&outcome.model_neutral_state);
            // Sync cycle might receive response from server that causes
            // scheduler to stop and draws pending_configure_params_ invalid.
        }
    }

    /// `HandleSuccess()`: if we're here, then we successfully reached the
    /// server. End all global throttle or backoff.
    fn handle_success(&self) {
        self.state.borrow_mut().wait_interval = None;
    }

    /// `HandleFailure(model_neutral_state)`.
    fn handle_failure(&self, model_neutral_state: &ModelNeutralState) {
        if self.is_global_throttle() {
            // Was throttled during previous sync cycle.
            return;
        }
        let previous_wait = self.state.borrow().wait_interval;
        // The initial SYNC_AUTH_ERROR seems to trigger exponential backoff
        // here, although it's immediately retried with correct credentials.
        let previous_delay = match previous_wait {
            Some(wait) if self.is_global_backoff() => wait.length,
            _ => self.delay_provider.get_initial_delay(model_neutral_state),
        };
        let next_delay = self.delay_provider.get_delay(previous_delay);
        self.state.borrow_mut().wait_interval = Some(WaitInterval::new(
            BlockingMode::ExponentialBackoff,
            next_delay,
        ));
    }

    /// `DoPollSyncCycleJob(access_token_info)`.
    fn do_poll_sync_cycle_job(&self, access_token_info: AccessTokenInfo) {
        let types = self.get_enabled_and_unblocked_types();
        let outcome = self.env.poll_sync_share(types, access_token_info, self);
        // Only restart the timer if the poll succeeded. Otherwise rely on
        // normal failure handling to retry with backoff.
        if outcome.success {
            self.adjust_polling(PollAdjustType::ForceReset);
            self.handle_success();
        } else {
            self.handle_failure(&outcome.model_neutral_state);
        }
    }

    /// `GetPollInterval()`.
    fn get_poll_interval(&self) -> TimeDelta {
        self.state.borrow().syncer_poll_interval
    }

    fn poll_timer_is_running(&self) -> bool {
        let task = self.state.borrow().poll_timer.task;
        task.is_some_and(|id| self.queue.is_pending(id))
    }

    /// `AdjustPolling(type)`.
    fn adjust_polling(&self, adjust_type: PollAdjustType) {
        if !self.state.borrow().started {
            return;
        }
        let now = self.now();
        {
            let mut state = self.state.borrow_mut();
            match adjust_type {
                PollAdjustType::UpdateInterval => {
                    if state.last_poll_reset_time.is_null() {
                        // There was no previous poll. Treat this as if a poll
                        // had just been completed.
                        state.last_poll_reset_time = now;
                    }
                }
                PollAdjustType::ForceReset => {
                    // Just restart the timer.
                    state.last_poll_reset_time = now;
                }
            }
        }

        let mut new_poll_time = self.state.borrow().last_poll_reset_time + self.get_poll_interval();
        if new_poll_time < now {
            new_poll_time = now;
        }

        // Adjust poll rate. Start will reset the timer if it was already
        // running.
        self.stop_poll_timer();
        let generation = self.state.borrow().generation;
        let weak = self.weak_self.clone();
        let id = self.queue.post_delayed(new_poll_time - now, move || {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if inner.state.borrow().generation != generation {
                return;
            }
            inner.poll_timer_callback();
        });
        self.state.borrow_mut().poll_timer.task = Some(id);
    }

    /// `RestartWaiting()`.
    fn restart_waiting(&self) {
        self.notify_blocked_types_changed();
        let wait_interval = self.state.borrow().wait_interval;
        if let Some(wait) = wait_interval {
            // Global throttling or backoff.
            if !self.is_earlier_than_current_pending_job(wait.length) {
                // We check here because if we do not check here, and we already
                // scheduled a global unblock job, we will schedule another
                // unblock job which has same waiting time, then the job will be
                // run later than expected. Even we did not schedule an unblock
                // job when code reach here, it is ok since `TrySyncCycleJobImpl`
                // will call this function after the scheduled job got run.
                return;
            }
            self.notify_retry_time(self.now() + wait.length);
            if wait.mode == BlockingMode::Throttled {
                self.start_pending_wakeup(wait.length, Inner::unthrottle);
            } else {
                self.start_pending_wakeup(wait.length, Inner::exponential_backoff_retry);
            }
        } else if self.nudge_tracker.borrow().is_any_type_blocked() {
            // Per-datatype throttled or backed off.
            let time_until_next_unblock = self.nudge_tracker.borrow().get_time_until_next_unblock();
            if !self.is_earlier_than_current_pending_job(time_until_next_unblock) {
                return;
            }
            self.notify_retry_time(self.now() + time_until_next_unblock);
            self.start_pending_wakeup(time_until_next_unblock, Inner::on_types_unblocked);
        } else {
            self.notify_retry_time(Time::default());
        }
    }

    /// `TrySyncCycleJob(respect_backoff)`.
    fn try_sync_cycle_job(&self, respect_backoff: RespectGlobalBackoff) {
        // If the token fetcher is not available (e.g., for local sync or when
        // `kSyncUsePropagatedAccessToken` is disabled), proceed immediately
        // with `TrySyncCycleJobImpl()` using an empty token. Otherwise, request
        // an access token asynchronously before running the sync cycle.
        if !self.env.has_access_token_fetcher() {
            self.post_guarded(None, move |inner| {
                inner.try_sync_cycle_job_impl(respect_backoff, AccessTokenInfo::default());
            });
            return;
        }

        let pending = self.state.borrow().pending_access_token_request_backoff;
        if pending.is_some() {
            // An access token request is already in flight. Coalesce this
            // request. If any request does not respect backoff, the coalesced
            // job shouldn't either.
            if !respect_backoff.0 {
                self.state.borrow_mut().pending_access_token_request_backoff =
                    Some(RespectGlobalBackoff(false));
            }
            return;
        }

        self.state.borrow_mut().pending_access_token_request_backoff = Some(respect_backoff);
        let generation = self.state.borrow().generation;
        let weak = self.weak_self.clone();
        self.env
            .fetch_access_token(Box::new(move |access_token_info| {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                if inner.state.borrow().generation != generation {
                    return;
                }
                inner.on_access_token_fetched(access_token_info);
            }));
    }

    /// `OnAccessTokenFetched(access_token_info)`.
    fn on_access_token_fetched(&self, access_token_info: AccessTokenInfo) {
        // The token fetcher is not available for local sync.
        assert!(!self.ignore_auth_credentials);
        let pending = self
            .state
            .borrow_mut()
            .pending_access_token_request_backoff
            .take();
        let Some(respect_backoff) = pending else {
            panic!("CHECK failed: pending_access_token_request_backoff_.has_value()");
        };

        // If no valid access token is available (e.g. during transient token
        // fetch errors or while Sync is paused), skip the sync cycle and wait
        // for `OnCredentialsUpdated()`.
        //
        // Note that `respect_backoff` is intentionally not preserved:
        // `OnCredentialsUpdated()` ignores global backoff (while still
        // respecting throttling), matching recovery from `SYNC_AUTH_ERROR`.
        if access_token_info.token.is_empty() {
            self.state.borrow_mut().waiting_for_credentials = true;
            return;
        }

        // Reset in case a previous cycle was skipped due to an empty token and
        // a new cycle fetched a valid token before `OnCredentialsUpdated()` ran.
        self.state.borrow_mut().waiting_for_credentials = false;
        self.try_sync_cycle_job_impl(respect_backoff, access_token_info);
    }

    /// `TrySyncCycleJobImpl(respect_backoff, access_token_info)`.
    fn try_sync_cycle_job_impl(
        &self,
        respect_backoff: RespectGlobalBackoff,
        access_token_info: AccessTokenInfo,
    ) {
        assert!(self
            .state
            .borrow()
            .pending_access_token_request_backoff
            .is_none());
        let mode = self.state.borrow().mode;
        if mode == Mode::ConfigurationMode {
            let has_pending = self.state.borrow().pending_configure_params.is_some();
            if has_pending {
                self.do_configuration_sync_cycle_job(respect_backoff, access_token_info);
            }
        } else if self.can_run_nudge_job_now(respect_backoff) {
            let types = self.get_enabled_and_unblocked_types();
            let sync_required = self.nudge_tracker.borrow().is_sync_required(types);
            if sync_required {
                self.do_nudge_sync_cycle_job(access_token_info);
            } else if !self.poll_timer_is_running() {
                // If the poll timer isn't running, that means a poll is
                // pending. Most likely this was called from PollTimerCallback(),
                // but it's also possible that the poll was triggered earlier
                // while the scheduler was in an error state, and now it has
                // exited the error state.
                self.do_poll_sync_cycle_job(access_token_info);
            }
        } else {
            // We must be in an error state. Transitioning out of each of these
            // error states should trigger a sync cycle job.
            if !self.propagated_access_token_enabled() {
                debug_assert!(
                    self.is_global_throttle()
                        || self.is_global_backoff()
                        || !self.env.has_cached_access_token()
                );
            } else {
                assert!(self.is_global_throttle() || self.is_global_backoff());
            }
        }
        self.restart_waiting();
    }

    /// `PollTimerCallback()`.
    fn poll_timer_callback(&self) {
        debug_assert!(!self.env.is_syncing());
        self.state.borrow_mut().poll_timer.task = None;
        self.try_sync_cycle_job(RespectGlobalBackoff(true));
    }

    /// `Unthrottle()`.
    fn unthrottle(&self) {
        debug_assert!(matches!(
            self.state.borrow().wait_interval,
            Some(WaitInterval {
                mode: BlockingMode::Throttled,
                ..
            })
        ));
        // We're no longer throttled, so clear the wait interval.
        self.state.borrow_mut().wait_interval = None;
        // Ignore global backoff here, because this work was originally
        // scheduled to run some time ago, failed, and should now be retried,
        // versus a job that was just created (e.g. via ScheduleNudgeImpl).
        self.try_sync_cycle_job(RespectGlobalBackoff(false));
    }

    /// `OnTypesUnblocked()`.
    fn on_types_unblocked(&self) {
        self.nudge_tracker
            .borrow_mut()
            .update_type_throttling_and_backoff_state();
        // Maybe this is a good time to run a nudge job. Let's try it. If not a
        // good time, reschedule a new run.
        let types = self.get_enabled_and_unblocked_types();
        let sync_required = self.nudge_tracker.borrow().is_sync_required(types);
        if sync_required && self.can_run_nudge_job_now(RespectGlobalBackoff(true)) {
            self.try_sync_cycle_job(RespectGlobalBackoff(true));
        } else {
            self.restart_waiting();
        }
    }

    /// `PerformDelayedNudge()`.
    fn perform_delayed_nudge(&self) {
        // Circumstances may have changed since we scheduled this delayed nudge.
        // We must check to see if it's OK to run the job before we do so.
        if self.can_run_nudge_job_now(RespectGlobalBackoff(true)) {
            self.try_sync_cycle_job(RespectGlobalBackoff(true));
        } else {
            // If we set `wait_interval_` while this PerformDelayedNudge was
            // pending callback scheduled to `retry_timer_`, it's possible we
            // didn't re-schedule because this PerformDelayedNudge was going to
            // execute sooner. If that's the case, we need to make sure we setup
            // to waiting callback now.
            self.restart_waiting();
        }
    }

    /// `ExponentialBackoffRetry()`.
    fn exponential_backoff_retry(&self) {
        self.try_sync_cycle_job(RespectGlobalBackoff(false));
    }

    /// `NotifyRetryTime(retry_time)`.
    fn notify_retry_time(&self, retry_time: Time) {
        self.env
            .notify_listeners(ListenerNotification::RetryTimeChanged(retry_time));
    }

    /// `NotifyBlockedTypesChanged()`.
    fn notify_blocked_types_changed(&self) {
        let (throttled_types, backed_off_types) = {
            let tracker = self.nudge_tracker.borrow();
            let mut throttled_types = DataTypeSet::default();
            let mut backed_off_types = DataTypeSet::default();
            for data_type in tracker.get_blocked_types().iter() {
                match tracker.get_type_blocking_mode(data_type) {
                    BlockingMode::Throttled => throttled_types.put(data_type),
                    BlockingMode::ExponentialBackoff | BlockingMode::ExponentialBackoffRetrying => {
                        backed_off_types.put(data_type)
                    }
                    BlockingMode::Unknown => {}
                }
            }
            (throttled_types, backed_off_types)
        };
        let throttled = if self.is_global_throttle() {
            DataTypeSet::all()
        } else {
            throttled_types
        };
        let backed_off = if self.is_global_backoff() {
            DataTypeSet::all()
        } else {
            backed_off_types
        };
        self.env
            .notify_listeners(ListenerNotification::ThrottledTypesChanged(throttled));
        self.env
            .notify_listeners(ListenerNotification::BackedOffTypesChanged(backed_off));
    }

    /// `OnThrottled(throttle_duration)`.
    fn on_throttled(&self, throttle_duration: TimeDelta) {
        self.histograms.record("Sync.ThrottledAllDataTypes", 1);
        self.state.borrow_mut().wait_interval = Some(WaitInterval::new(
            BlockingMode::Throttled,
            throttle_duration,
        ));
        self.env
            .notify_listeners(ListenerNotification::ThrottledTypesChanged(
                DataTypeSet::all(),
            ));
        self.restart_waiting();
    }

    /// `OnTypesThrottled(types, throttle_duration)`.
    fn on_types_throttled(&self, types: DataTypeSet, throttle_duration: TimeDelta) {
        for data_type in types.iter() {
            self.histograms.record(
                "Sync.ThrottledSomeDataTypes",
                data_type_histogram_value(data_type) as i64,
            );
        }
        self.nudge_tracker.borrow_mut().set_types_throttled_until(
            types,
            throttle_duration,
            self.now_ticks(),
        );
        self.restart_waiting();
    }

    /// `OnTypesBackedOff(types)`.
    fn on_types_backed_off(&self, types: DataTypeSet) {
        for data_type in types.iter() {
            self.histograms.record(
                "Sync.BackedOffDataType",
                data_type_histogram_value(data_type) as i64,
            );
            let last_backoff_time = {
                let tracker = self.nudge_tracker.borrow();
                if tracker.get_type_blocking_mode(data_type)
                    == BlockingMode::ExponentialBackoffRetrying
                {
                    tracker.get_type_last_backoff_interval(data_type)
                } else {
                    INITIAL_BACKOFF_RETRY_TIME
                }
            };
            let length = self.delay_provider.get_delay(last_backoff_time);
            self.nudge_tracker.borrow_mut().set_type_backed_off(
                data_type,
                length,
                self.now_ticks(),
            );
        }
        self.restart_waiting();
    }

    /// `IsAnyThrottleOrBackoff()`.
    fn is_any_throttle_or_backoff(&self) -> bool {
        self.state.borrow().wait_interval.is_some()
            || self.nudge_tracker.borrow().is_any_type_blocked()
    }

    /// `OnReceivedPollIntervalUpdate(new_interval)`.
    fn on_received_poll_interval_update(&self, new_interval: TimeDelta) {
        if new_interval == self.state.borrow().syncer_poll_interval {
            return;
        }
        self.state.borrow_mut().syncer_poll_interval = new_interval;
        self.adjust_polling(PollAdjustType::UpdateInterval);
    }

    /// `OnReceivedCustomNudgeDelays(nudge_delays)`.
    fn on_received_custom_nudge_delays(&self, nudge_delays: &BTreeMap<DataType, TimeDelta>) {
        if self.state.borrow().force_short_nudge_delay_for_test {
            return;
        }
        for (data_type, delay) in nudge_delays {
            self.nudge_tracker
                .borrow_mut()
                .update_local_change_delay(*data_type, *delay);
        }
    }

    /// `OnSyncProtocolError(sync_protocol_error)`.
    fn on_sync_protocol_error(&self, sync_protocol_error: &SyncProtocolError) {
        if should_request_early_exit(sync_protocol_error) {
            // Sync Scheduler requesting early exit.
            self.stop();
        }
        if is_actionable_protocol_error(sync_protocol_error) {
            self.env
                .notify_listeners(ListenerNotification::ActionableProtocolError(
                    sync_protocol_error.clone(),
                ));
        }
    }

    /// `OnReceivedMigrationRequest(types)`.
    fn on_received_migration_request(&self, types: DataTypeSet) {
        self.env
            .notify_listeners(ListenerNotification::MigrationRequested(types));
    }

    /// `OnReceivedQuotaParamsForExtensionTypes(...)`.
    fn on_received_quota_params_for_extension_types(
        &self,
        max_tokens: Option<i32>,
        refill_interval: Option<TimeDelta>,
        depleted_quota_nudge_delay: Option<TimeDelta>,
    ) {
        self.nudge_tracker
            .borrow_mut()
            .set_quota_params_for_extension_types(
                max_tokens,
                refill_interval,
                depleted_quota_nudge_delay,
            );
    }

    /// `SetNotificationsEnabled(notifications_enabled)`.
    fn set_notifications_enabled(&self, notifications_enabled: bool) {
        self.env.set_notifications_enabled(notifications_enabled);
        if notifications_enabled {
            self.nudge_tracker.borrow_mut().on_invalidations_enabled();
        } else {
            self.nudge_tracker.borrow_mut().on_invalidations_disabled();
        }
    }

    /// `ForceShortNudgeDelayForTest()`.
    fn force_short_nudge_delay_for_test(&self) {
        {
            let mut tracker = self.nudge_tracker.borrow_mut();
            for data_type in DataTypeSet::all().iter() {
                tracker.set_local_change_delay_ignoring_min_for_test(
                    data_type,
                    LOCAL_CHANGE_NUDGE_DELAY_FOR_TEST,
                );
            }
        }
        // We should prevent further changing of nudge delays so if we use real
        // server for integration test then server is not able to increase
        // delays.
        self.state.borrow_mut().force_short_nudge_delay_for_test = true;
    }
}

impl<E: SchedulerEnvironment> Delegate for Inner<E> {
    fn on_throttled(&self, throttle_duration: TimeDelta) {
        Inner::on_throttled(self, throttle_duration);
    }

    fn on_types_throttled(&self, types: DataTypeSet, throttle_duration: TimeDelta) {
        Inner::on_types_throttled(self, types, throttle_duration);
    }

    fn on_types_backed_off(&self, types: DataTypeSet) {
        Inner::on_types_backed_off(self, types);
    }

    fn is_any_throttle_or_backoff(&self) -> bool {
        Inner::is_any_throttle_or_backoff(self)
    }

    fn on_received_poll_interval_update(&self, new_interval: TimeDelta) {
        Inner::on_received_poll_interval_update(self, new_interval);
    }

    fn on_received_custom_nudge_delays(&self, nudge_delays: &BTreeMap<DataType, TimeDelta>) {
        Inner::on_received_custom_nudge_delays(self, nudge_delays);
    }

    fn on_sync_protocol_error(&self, sync_protocol_error: &SyncProtocolError) {
        Inner::on_sync_protocol_error(self, sync_protocol_error);
    }

    fn on_received_migration_request(&self, types: DataTypeSet) {
        Inner::on_received_migration_request(self, types);
    }

    fn on_received_quota_params_for_extension_types(
        &self,
        max_tokens: Option<i32>,
        refill_interval: Option<TimeDelta>,
        depleted_quota_nudge_delay: Option<TimeDelta>,
    ) {
        Inner::on_received_quota_params_for_extension_types(
            self,
            max_tokens,
            refill_interval,
            depleted_quota_nudge_delay,
        );
    }
}

impl<E: SchedulerEnvironment> Delegate for SyncSchedulerImpl<E> {
    fn on_throttled(&self, throttle_duration: TimeDelta) {
        Inner::on_throttled(&self.inner, throttle_duration);
    }

    fn on_types_throttled(&self, types: DataTypeSet, throttle_duration: TimeDelta) {
        Inner::on_types_throttled(&self.inner, types, throttle_duration);
    }

    fn on_types_backed_off(&self, types: DataTypeSet) {
        Inner::on_types_backed_off(&self.inner, types);
    }

    fn is_any_throttle_or_backoff(&self) -> bool {
        Inner::is_any_throttle_or_backoff(&self.inner)
    }

    fn on_received_poll_interval_update(&self, new_interval: TimeDelta) {
        Inner::on_received_poll_interval_update(&self.inner, new_interval);
    }

    fn on_received_custom_nudge_delays(&self, nudge_delays: &BTreeMap<DataType, TimeDelta>) {
        Inner::on_received_custom_nudge_delays(&self.inner, nudge_delays);
    }

    fn on_sync_protocol_error(&self, sync_protocol_error: &SyncProtocolError) {
        Inner::on_sync_protocol_error(&self.inner, sync_protocol_error);
    }

    fn on_received_migration_request(&self, types: DataTypeSet) {
        Inner::on_received_migration_request(&self.inner, types);
    }

    fn on_received_quota_params_for_extension_types(
        &self,
        max_tokens: Option<i32>,
        refill_interval: Option<TimeDelta>,
        depleted_quota_nudge_delay: Option<TimeDelta>,
    ) {
        Inner::on_received_quota_params_for_extension_types(
            &self.inner,
            max_tokens,
            refill_interval,
            depleted_quota_nudge_delay,
        );
    }
}

impl<E: SchedulerEnvironment> SyncScheduler for SyncSchedulerImpl<E> {
    fn start(&mut self, mode: Mode, last_poll_time: Time) {
        self.inner.start(mode, last_poll_time);
    }

    fn schedule_configuration(
        &mut self,
        origin: SyncEnums_GetUpdatesOrigin,
        types_to_download: DataTypeSet,
        ready_task: Box<dyn FnOnce()>,
    ) {
        self.inner
            .schedule_configuration(origin, types_to_download, ready_task);
    }

    fn stop(&mut self) {
        self.inner.stop();
    }

    fn schedule_local_nudge(&mut self, data_type: DataType) {
        self.inner.schedule_local_nudge(data_type);
    }

    fn schedule_local_refresh_request(&mut self, types: DataTypeSet) {
        self.inner.schedule_local_refresh_request(types);
    }

    fn schedule_invalidation_nudge(&mut self, data_type: DataType) {
        self.inner.schedule_invalidation_nudge(data_type);
    }

    fn schedule_initial_sync_nudge(&mut self, data_type: DataType) {
        self.inner.schedule_initial_sync_nudge(data_type);
    }

    fn set_notifications_enabled(&mut self, notifications_enabled: bool) {
        self.inner.set_notifications_enabled(notifications_enabled);
    }

    fn on_credentials_updated(&mut self) {
        self.inner.on_credentials_updated();
    }

    fn on_connection_status_change(&mut self, connection_type: ConnectionType) {
        self.inner.on_connection_status_change(connection_type);
    }

    fn set_has_pending_invalidations(&mut self, data_type: DataType, has_pending: bool) {
        self.inner
            .set_has_pending_invalidations(data_type, has_pending);
    }
}

#[cfg(test)]
mod tests;
