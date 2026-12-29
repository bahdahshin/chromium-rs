// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/ode/on_device_encryption_data_type_specific_metrics_reporter.{h,cc}`.
//!
//! The C++ class uses a `PrefService`, a `WallClockTimer`, a delayed post on
//! the sequence, UMA histograms and a feature. Here these are the calls of
//! [`ReporterEnvironment`], which the caller supplies. The state tracker is
//! [`OnDeviceEncryptionStateSource`]; the real tracker implements it.
//!
//! The sequence checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`) are not ported: the
//! reporter holds `Rc`s and cannot leave the thread it was made on.

use std::cell::{Cell, RefCell};
use std::cmp::min;
use std::rc::{Rc, Weak};

use chromium_base::time::{Time, TimeDelta};
use components_password_manager_s1::common::password_manager_pref_names as prefs;
use components_password_manager_s4::browser::ode::on_device_encryption_state_tracker::{
    OnDeviceEncryptionState, OnDeviceEncryptionStateObserver, OnDeviceEncryptionStateTracker,
};

/// `kInitialStateReportingDelay`.
pub const INITIAL_STATE_REPORTING_DELAY: TimeDelta = TimeDelta::from_secs(30);

/// `kPeriodicReportingDelay`.
pub const PERIODIC_REPORTING_DELAY: TimeDelta = TimeDelta::from_days(1);

/// `kNoReportedBucket`.
pub const NO_REPORTED_BUCKET: i32 = -1;

/// `kMaxTimeToUnlockDuration`, in seconds.
const MAX_TIME_TO_UNLOCK_SECONDS: i64 = TimeDelta::from_days(30).in_secs();

/// `kTimeToUnlockBucketCount`.
const TIME_TO_UNLOCK_BUCKET_COUNT: usize = 100;

/// `OnDeviceEncryptionStateHistogramBucket`. The values are the UMA buckets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OnDeviceEncryptionStateHistogramBucket {
    /// `kOnDeviceEncryptionNotEnabled`.
    OnDeviceEncryptionNotEnabled = 0,
    /// `kDeviceNotReady`.
    DeviceNotReady = 1,
    /// `kDeviceReady`.
    DeviceReady = 2,
    /// `kPasswordAndPasskeySyncDisabled`.
    PasswordAndPasskeySyncDisabled = 3,
    /// `kProfileNotSignedIn`.
    ProfileNotSignedIn = 4,
    /// `kProfileSignInPending`, which is also `kMaxValue`.
    ProfileSignInPending = 5,
}

impl OnDeviceEncryptionStateHistogramBucket {
    /// Returns the bucket with the given UMA value, if there is one.
    pub fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::OnDeviceEncryptionNotEnabled),
            1 => Some(Self::DeviceNotReady),
            2 => Some(Self::DeviceReady),
            3 => Some(Self::PasswordAndPasskeySyncDisabled),
            4 => Some(Self::ProfileNotSignedIn),
            5 => Some(Self::ProfileSignInPending),
            _ => None,
        }
    }
}

/// The part of `OnDeviceEncryptionStateTracker` that the reporter uses.
pub trait OnDeviceEncryptionStateSource {
    /// `GetEncryptionState()`.
    fn get_encryption_state(&self) -> OnDeviceEncryptionState;
    /// `ScopedObservation::Observe()`, which adds the observer to the tracker.
    fn add_observer(&self, observer: &Rc<dyn OnDeviceEncryptionStateObserver>);
    /// `ScopedObservation::Reset()`, which removes the observer again.
    fn remove_observer(&self, observer: &Rc<dyn OnDeviceEncryptionStateObserver>);
}

impl OnDeviceEncryptionStateSource for OnDeviceEncryptionStateTracker {
    fn get_encryption_state(&self) -> OnDeviceEncryptionState {
        OnDeviceEncryptionStateTracker::get_encryption_state(self)
    }

    fn add_observer(&self, observer: &Rc<dyn OnDeviceEncryptionStateObserver>) {
        OnDeviceEncryptionStateTracker::add_observer(self, observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn OnDeviceEncryptionStateObserver>) {
        OnDeviceEncryptionStateTracker::remove_observer(self, observer);
    }
}

/// The calls that the reporter makes to the browser: the clock, the sequence
/// and its timer, the preferences, the feature and the histograms.
pub trait ReporterEnvironment {
    /// `base::Time::Now()`.
    fn now(&self) -> Time;
    /// `SequencedTaskRunner::PostDelayedTask()` on the current sequence.
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);
    /// `WallClockTimer::Start()`. A running timer is replaced.
    fn start_timer(&self, execution_time: Time, task: Box<dyn FnOnce()>);
    /// `WallClockTimer::Stop()`.
    fn stop_timer(&self);
    /// `PrefService::GetTime()`. An unset pref gives the null time.
    fn time_pref(&self, name: &str) -> Time;
    /// `PrefService::SetTime()`.
    fn set_time_pref(&self, name: &str, time: Time);
    /// `PrefService::ClearPref()`.
    fn clear_pref(&self, name: &str);
    /// `PrefService::GetInteger()`. An unset pref gives zero.
    fn integer_pref(&self, name: &str) -> i32;
    /// `PrefService::SetInteger()`.
    fn set_integer_pref(&self, name: &str, value: i32);
    /// `base::FeatureList::IsEnabled(kPasswordManagerOnDeviceEncryptionTimeToUnlockMetrics)`.
    fn time_to_unlock_metrics_enabled(&self) -> bool;
    /// `base::UmaHistogramEnumeration()`.
    fn record_enumeration(&self, name: &str, bucket: i32);
    /// `base::UmaHistogramCustomCounts()`.
    fn record_custom_counts(
        &self,
        name: &str,
        sample: i64,
        min: i64,
        exclusive_max: i64,
        buckets: usize,
    );
}

/// `OnDeviceEncryptionDataTypeSpecificMetricsReporter::DataType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    /// `kPasskeys`.
    Passkeys,
    /// `kPasswords`.
    Passwords,
}

fn data_type_to_histogram_suffix(data_type: DataType) -> &'static str {
    match data_type {
        DataType::Passkeys => "Passkeys",
        DataType::Passwords => "Passwords",
    }
}

fn last_reporting_time_pref_name(data_type: DataType) -> &'static str {
    match data_type {
        DataType::Passkeys => prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTING_TIME,
        DataType::Passwords => prefs::ON_DEVICE_ENCRYPTION_STATE_PASSWORD_LAST_REPORTING_TIME,
    }
}

fn last_reported_bucket_pref_name(data_type: DataType) -> &'static str {
    match data_type {
        DataType::Passkeys => prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTED_BUCKET,
        DataType::Passwords => prefs::ON_DEVICE_ENCRYPTION_STATE_PASSWORD_LAST_REPORTED_BUCKET,
    }
}

fn first_unlock_time_pref_name(data_type: DataType) -> &'static str {
    match data_type {
        DataType::Passkeys => prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME,
        DataType::Passwords => prefs::ON_DEVICE_ENCRYPTION_PASSWORD_FIRST_UNLOCK_TIME,
    }
}

fn time_to_unlock_last_reporting_time_pref_name(data_type: DataType) -> &'static str {
    match data_type {
        DataType::Passkeys => {
            prefs::ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME
        }
        DataType::Passwords => {
            prefs::ON_DEVICE_ENCRYPTION_PASSWORD_TIME_TO_UNLOCK_LAST_REPORTING_TIME
        }
    }
}

/// `ToOnDeviceEncryptionStateHistogramBucket()`. `None` for the transitional
/// `kOnDeviceEncryptionStateNotAvailable`, which is not recorded.
fn to_histogram_bucket(
    state: OnDeviceEncryptionState,
) -> Option<OnDeviceEncryptionStateHistogramBucket> {
    use OnDeviceEncryptionStateHistogramBucket as Bucket;
    match state {
        OnDeviceEncryptionState::OnDeviceEncryptionStateNotAvailable => None,
        OnDeviceEncryptionState::OnDeviceEncryptionNotEnabled => {
            Some(Bucket::OnDeviceEncryptionNotEnabled)
        }
        OnDeviceEncryptionState::DeviceNotReady => Some(Bucket::DeviceNotReady),
        OnDeviceEncryptionState::DeviceReady => Some(Bucket::DeviceReady),
        OnDeviceEncryptionState::PasswordAndPasskeySyncDisabled => {
            Some(Bucket::PasswordAndPasskeySyncDisabled)
        }
        OnDeviceEncryptionState::ProfileNotSignedIn => Some(Bucket::ProfileNotSignedIn),
        OnDeviceEncryptionState::ProfileSignInPending => Some(Bucket::ProfileSignInPending),
    }
}

/// `ShouldRecordPeriodicReport()`. A time in the future also triggers a report,
/// so that a clock change heals the stored timestamp.
fn should_record_periodic_report(last_reported_time: Time, now: Time) -> bool {
    last_reported_time.is_null()
        || now - last_reported_time >= PERIODIC_REPORTING_DELAY
        || now < last_reported_time
}

/// Runs `f` on the core if the reporter still exists and its weak pointers are
/// valid, like a callback bound to a `WeakPtr`.
fn run_if_valid(weak: &Weak<Core>, f: impl FnOnce(&Core)) {
    if let Some(core) = weak.upgrade() {
        if core.valid.get() {
            f(&core);
        }
    }
}

/// The observer that the tracker calls. It holds only a weak pointer to the
/// core, so there is no reference cycle.
struct ObserverAdapter {
    core: Weak<Core>,
}

impl OnDeviceEncryptionStateObserver for ObserverAdapter {
    fn on_device_encryption_state_changed(
        &self,
        _previous_state: OnDeviceEncryptionState,
        _new_state: OnDeviceEncryptionState,
    ) {
        if let Some(core) = self.core.upgrade() {
            core.on_device_encryption_state_changed();
        }
    }

    fn on_device_encryption_state_tracker_shutting_down(&self) {
        if let Some(core) = self.core.upgrade() {
            core.on_device_encryption_state_tracker_shutting_down();
        }
    }
}

struct Core {
    weak_self: Weak<Core>,
    data_type: DataType,
    env: Rc<dyn ReporterEnvironment>,
    tracker: RefCell<Option<Box<dyn OnDeviceEncryptionStateSource>>>,
    observation: RefCell<Option<Rc<dyn OnDeviceEncryptionStateObserver>>>,
    // Cleared by `Shutdown()` and by the tracker's shutdown, like the
    // invalidation of the weak pointers of the C++ class.
    valid: Cell<bool>,
}

impl Core {
    /// The state of the tracker. Panics when there is no tracker, like
    /// `CHECK(tracker_)`.
    fn tracker_state(&self) -> OnDeviceEncryptionState {
        let tracker = self.tracker.borrow();
        assert!(tracker.is_some(), "CHECK(tracker_) failed");
        tracker
            .as_ref()
            .map_or(OnDeviceEncryptionState::default(), |tracker| {
                tracker.get_encryption_state()
            })
    }

    /// `StartObservationAndRecordInitialMetrics()`.
    fn start_observation_and_record_initial_metrics(&self) {
        assert!(self.tracker.borrow().is_some(), "CHECK(tracker_) failed");
        let observer: Rc<dyn OnDeviceEncryptionStateObserver> = Rc::new(ObserverAdapter {
            core: self.weak_self.clone(),
        });
        if let Some(tracker) = self.tracker.borrow().as_ref() {
            tracker.add_observer(&observer);
        }
        *self.observation.borrow_mut() = Some(observer);
        self.maybe_record_metrics();
    }

    /// Removes the observer from the tracker, like `observation_.Reset()`.
    fn stop_observation(&self) {
        let observation = self.observation.borrow_mut().take();
        if let Some(observer) = observation {
            if let Ok(tracker) = self.tracker.try_borrow() {
                if let Some(tracker) = tracker.as_ref() {
                    tracker.remove_observer(&observer);
                }
            }
        }
    }

    /// `Shutdown()`.
    fn shutdown(&self) {
        self.valid.set(false);
        self.env.stop_timer();
        self.stop_observation();
        *self.tracker.borrow_mut() = None;
    }

    /// `ClearCachedTimeToUnlockData()`.
    fn clear_cached_time_to_unlock_data(&self) {
        self.env
            .clear_pref(first_unlock_time_pref_name(self.data_type));
        self.env
            .clear_pref(time_to_unlock_last_reporting_time_pref_name(self.data_type));
    }

    /// `OnDeviceEncryptionStateChanged()`.
    fn on_device_encryption_state_changed(&self) {
        self.maybe_record_metrics();
    }

    /// `OnDeviceEncryptionStateTrackerShuttingDown()`.
    fn on_device_encryption_state_tracker_shutting_down(&self) {
        self.valid.set(false);
        self.env.stop_timer();
        self.stop_observation();
    }

    /// `MaybeRecordMetrics()`.
    fn maybe_record_metrics(&self) {
        let now = self.env.now();
        let next_readiness_time = self.maybe_record_readiness_and_suggest_next_reporting_time(now);
        let next_time_to_unlock_time =
            self.maybe_record_time_to_unlock_and_suggest_next_reporting_time(now);
        self.schedule_next_reporting(min(next_readiness_time, next_time_to_unlock_time));
    }

    /// `MaybeRecordReadinessAndSuggestNextReportingTime()`.
    fn maybe_record_readiness_and_suggest_next_reporting_time(&self, now: Time) -> Time {
        let Some(bucket) = to_histogram_bucket(self.tracker_state()) else {
            return now + PERIODIC_REPORTING_DELAY;
        };
        let (last_reported_time, last_reported_bucket) = self.last_reported_time_and_bucket();
        let current_state_must_be_reported = Some(bucket) != last_reported_bucket
            || should_record_periodic_report(last_reported_time, now);
        if current_state_must_be_reported {
            self.env.record_enumeration(
                &format!(
                    "PasswordManager.OnDeviceEncryptionState.{}",
                    data_type_to_histogram_suffix(self.data_type)
                ),
                bucket as i32,
            );
            self.set_last_reported_time_and_bucket(now, bucket);
            now + PERIODIC_REPORTING_DELAY
        } else {
            last_reported_time + PERIODIC_REPORTING_DELAY
        }
    }

    /// `MaybeRecordTimeToUnlockAndSuggestNextReportingTime()`.
    fn maybe_record_time_to_unlock_and_suggest_next_reporting_time(&self, now: Time) -> Time {
        if self.tracker_state() != OnDeviceEncryptionState::DeviceReady {
            return now + PERIODIC_REPORTING_DELAY;
        }

        let sign_in_time = self
            .env
            .time_pref(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME);
        if sign_in_time.is_null() || now < sign_in_time {
            // Do not persist or emit durations if sign-in time is missing or in
            // the future (e.g., due to a backward system clock jump).
            return now + PERIODIC_REPORTING_DELAY;
        }

        // The feature is checked after the eligibility checks, as in C++.
        if !self.env.time_to_unlock_metrics_enabled() {
            return now + PERIODIC_REPORTING_DELAY;
        }

        let first_unlock_pref = first_unlock_time_pref_name(self.data_type);
        let mut first_unlock_time = self.env.time_pref(first_unlock_pref);
        if first_unlock_time.is_null() || first_unlock_time < sign_in_time {
            first_unlock_time = now;
            self.env.set_time_pref(first_unlock_pref, first_unlock_time);
        }

        let time_to_unlock = first_unlock_time - sign_in_time;

        let last_reporting_time_pref = time_to_unlock_last_reporting_time_pref_name(self.data_type);
        let last_reported_time = self.env.time_pref(last_reporting_time_pref);
        if !should_record_periodic_report(last_reported_time, now) {
            return last_reported_time + PERIODIC_REPORTING_DELAY;
        }

        self.record_time_to_unlock_histogram(time_to_unlock);
        self.env.set_time_pref(last_reporting_time_pref, now);
        now + PERIODIC_REPORTING_DELAY
    }

    /// `RecordTimeToUnlockHistogram()`. The sample is saturated to the range of
    /// `int`, like `saturated_cast<int>`.
    fn record_time_to_unlock_histogram(&self, time_to_unlock: TimeDelta) {
        let sample = time_to_unlock
            .in_secs()
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        self.env.record_custom_counts(
            &format!(
                "PasswordManager.OnDeviceEncryptionTimeToUnlock.{}",
                data_type_to_histogram_suffix(self.data_type)
            ),
            sample,
            1,
            MAX_TIME_TO_UNLOCK_SECONDS,
            TIME_TO_UNLOCK_BUCKET_COUNT,
        );
    }

    /// `ScheduleNextReporting()`.
    fn schedule_next_reporting(&self, execution_time: Time) {
        let weak = self.weak_self.clone();
        self.env.start_timer(
            execution_time,
            Box::new(move || run_if_valid(&weak, |core| core.maybe_record_metrics())),
        );
    }

    /// `GetLastReportedTimeAndBucket()`. Returns the null time when no valid
    /// metric has been reported.
    fn last_reported_time_and_bucket(
        &self,
    ) -> (Time, Option<OnDeviceEncryptionStateHistogramBucket>) {
        let time = self
            .env
            .time_pref(last_reporting_time_pref_name(self.data_type));
        let bucket = self
            .env
            .integer_pref(last_reported_bucket_pref_name(self.data_type));
        match OnDeviceEncryptionStateHistogramBucket::from_i32(bucket) {
            Some(bucket) if !time.is_null() => (time, Some(bucket)),
            _ => (Time::default(), None),
        }
    }

    /// `SetLastReportedTimeAndBucket()`.
    fn set_last_reported_time_and_bucket(
        &self,
        time: Time,
        bucket: OnDeviceEncryptionStateHistogramBucket,
    ) {
        self.env
            .set_time_pref(last_reporting_time_pref_name(self.data_type), time);
        self.env.set_integer_pref(
            last_reported_bucket_pref_name(self.data_type),
            bucket as i32,
        );
    }
}

/// `OnDeviceEncryptionDataTypeSpecificMetricsReporter`.
///
/// Readiness metrics are recorded at least once per [`PERIODIC_REPORTING_DELAY`],
/// and immediately when the state changes. Time-to-unlock metrics measure the
/// time from the last sign-in to the first time the state is
/// [`OnDeviceEncryptionState::DeviceReady`].
pub struct OnDeviceEncryptionDataTypeSpecificMetricsReporter {
    core: Rc<Core>,
}

impl OnDeviceEncryptionDataTypeSpecificMetricsReporter {
    /// `OnDeviceEncryptionDataTypeSpecificMetricsReporter()`. The observation
    /// and the initial metrics are deferred by [`INITIAL_STATE_REPORTING_DELAY`].
    pub fn new(
        data_type: DataType,
        tracker: Box<dyn OnDeviceEncryptionStateSource>,
        env: Rc<dyn ReporterEnvironment>,
    ) -> Self {
        let core = Rc::new_cyclic(|weak| Core {
            weak_self: weak.clone(),
            data_type,
            env: env.clone(),
            tracker: RefCell::new(Some(tracker)),
            observation: RefCell::new(None),
            valid: Cell::new(true),
        });
        let weak = core.weak_self.clone();
        core.env.post_delayed_task(
            INITIAL_STATE_REPORTING_DELAY,
            Box::new(move || {
                run_if_valid(&weak, |core| {
                    core.start_observation_and_record_initial_metrics()
                })
            }),
        );
        Self { core }
    }

    /// `Shutdown()`. Stops the timer and the observation, and drops the tracker.
    pub fn shutdown(&self) {
        self.core.shutdown();
    }

    /// `ClearCachedTimeToUnlockData()`.
    pub fn clear_cached_time_to_unlock_data(&self) {
        self.core.clear_cached_time_to_unlock_data();
    }

    /// `OnDeviceEncryptionStateChanged()`, called by the observer.
    pub fn on_device_encryption_state_changed(
        &self,
        previous_state: OnDeviceEncryptionState,
        new_state: OnDeviceEncryptionState,
    ) {
        let _ = (previous_state, new_state);
        self.core.on_device_encryption_state_changed();
    }

    /// `OnDeviceEncryptionStateTrackerShuttingDown()`, called by the observer.
    pub fn on_device_encryption_state_tracker_shutting_down(&self) {
        self.core.on_device_encryption_state_tracker_shutting_down();
    }
}

impl Drop for OnDeviceEncryptionDataTypeSpecificMetricsReporter {
    fn drop(&mut self) {
        self.core.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::metrics::Histograms;
    use chromium_base::observers::ObserverList;
    use std::collections::HashMap;

    const PASSKEY_HISTOGRAM: &str = "PasswordManager.OnDeviceEncryptionState.Passkeys";
    const PASSWORD_HISTOGRAM: &str = "PasswordManager.OnDeviceEncryptionState.Passwords";
    const PASSKEY_TIME_TO_UNLOCK_HISTOGRAM: &str =
        "PasswordManager.OnDeviceEncryptionTimeToUnlock.Passkeys";
    const PASSWORD_TIME_TO_UNLOCK_HISTOGRAM: &str =
        "PasswordManager.OnDeviceEncryptionTimeToUnlock.Passwords";

    use OnDeviceEncryptionState as State;
    use OnDeviceEncryptionStateHistogramBucket as Bucket;

    struct ScheduledTask {
        at: Time,
        seq: u64,
        is_timer: bool,
        run: Box<dyn FnOnce()>,
    }

    /// A clock, a sequence with delayed tasks, preferences and histograms, all
    /// moving only when the test fast-forwards.
    struct FakeEnv {
        now: Cell<Time>,
        seq: Cell<u64>,
        tasks: RefCell<Vec<ScheduledTask>>,
        times: RefCell<HashMap<String, Time>>,
        integers: RefCell<HashMap<String, i32>>,
        time_to_unlock_enabled: Cell<bool>,
        histograms: Histograms,
    }

    impl FakeEnv {
        fn push(&self, at: Time, is_timer: bool, run: Box<dyn FnOnce()>) {
            let seq = self.seq.get();
            self.seq.set(seq + 1);
            self.tasks.borrow_mut().push(ScheduledTask {
                at,
                seq,
                is_timer,
                run,
            });
        }

        /// `FastForwardBy()` of the mock time environment: runs the tasks due
        /// up to the target, in the order of their time, then moves the clock
        /// to the target.
        fn fast_forward_by(&self, delta: TimeDelta) {
            let target = self.now.get() + delta;
            loop {
                let next = {
                    let mut tasks = self.tasks.borrow_mut();
                    let index = tasks
                        .iter()
                        .enumerate()
                        .filter(|(_, task)| task.at <= target)
                        .min_by_key(|(_, task)| (task.at, task.seq))
                        .map(|(index, _)| index);
                    index.map(|index| tasks.remove(index))
                };
                let Some(ScheduledTask { at, run, .. }) = next else {
                    break;
                };
                if at > self.now.get() {
                    self.now.set(at);
                }
                run();
            }
            if target > self.now.get() {
                self.now.set(target);
            }
        }
    }

    impl ReporterEnvironment for FakeEnv {
        fn now(&self) -> Time {
            self.now.get()
        }

        fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
            let at = self.now.get() + delay;
            self.push(at, false, task);
        }

        fn start_timer(&self, execution_time: Time, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().retain(|task| !task.is_timer);
            self.push(execution_time, true, task);
        }

        fn stop_timer(&self) {
            self.tasks.borrow_mut().retain(|task| !task.is_timer);
        }

        fn time_pref(&self, name: &str) -> Time {
            self.times.borrow().get(name).copied().unwrap_or_default()
        }

        fn set_time_pref(&self, name: &str, time: Time) {
            self.times.borrow_mut().insert(name.to_string(), time);
        }

        fn clear_pref(&self, name: &str) {
            self.times.borrow_mut().remove(name);
            self.integers.borrow_mut().remove(name);
        }

        fn integer_pref(&self, name: &str) -> i32 {
            self.integers.borrow().get(name).copied().unwrap_or(0)
        }

        fn set_integer_pref(&self, name: &str, value: i32) {
            self.integers.borrow_mut().insert(name.to_string(), value);
        }

        fn time_to_unlock_metrics_enabled(&self) -> bool {
            self.time_to_unlock_enabled.get()
        }

        fn record_enumeration(&self, name: &str, bucket: i32) {
            self.histograms.record(name, i64::from(bucket));
        }

        fn record_custom_counts(
            &self,
            name: &str,
            sample: i64,
            _min: i64,
            _exclusive_max: i64,
            _buckets: usize,
        ) {
            self.histograms.record(name, sample);
        }
    }

    struct FakeTrackerInner {
        state: Cell<State>,
        observers: ObserverList<dyn OnDeviceEncryptionStateObserver>,
    }

    /// A tracker that the test keeps a handle to, like `raw_tracker`.
    #[derive(Clone)]
    struct FakeTracker(Rc<FakeTrackerInner>);

    impl FakeTracker {
        fn new(state: State) -> Self {
            Self(Rc::new(FakeTrackerInner {
                state: Cell::new(state),
                observers: ObserverList::default(),
            }))
        }

        /// `SetStateForTesting()`: sets the state and notifies the observers
        /// if it changed.
        fn set_state(&self, new_state: State) {
            let previous_state = self.0.state.replace(new_state);
            if previous_state == new_state {
                return;
            }
            self.0.observers.notify(|observer| {
                observer.on_device_encryption_state_changed(previous_state, new_state);
            });
        }
    }

    impl OnDeviceEncryptionStateSource for FakeTracker {
        fn get_encryption_state(&self) -> State {
            self.0.state.get()
        }

        fn add_observer(&self, observer: &Rc<dyn OnDeviceEncryptionStateObserver>) {
            self.0.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn OnDeviceEncryptionStateObserver>) {
            self.0.observers.remove(observer);
        }
    }

    struct Fixture {
        env: Rc<FakeEnv>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                env: Rc::new(FakeEnv {
                    now: Cell::new(Time::from_time_t(1_780_000_000)),
                    seq: Cell::new(0),
                    tasks: RefCell::new(Vec::new()),
                    times: RefCell::new(HashMap::new()),
                    integers: RefCell::new(HashMap::new()),
                    time_to_unlock_enabled: Cell::new(true),
                    histograms: Histograms::default(),
                }),
            }
        }

        fn create_reporter(
            &self,
            initial_state: State,
            data_type: DataType,
        ) -> (
            OnDeviceEncryptionDataTypeSpecificMetricsReporter,
            FakeTracker,
        ) {
            let tracker = FakeTracker::new(initial_state);
            let reporter = OnDeviceEncryptionDataTypeSpecificMetricsReporter::new(
                data_type,
                Box::new(tracker.clone()),
                self.env.clone(),
            );
            (reporter, tracker)
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.env.fast_forward_by(delta);
        }

        fn now(&self) -> Time {
            self.env.now.get()
        }

        fn set_time_pref(&self, name: &str, time: Time) {
            self.env.set_time_pref(name, time);
        }

        fn set_integer_pref(&self, name: &str, value: i32) {
            self.env.set_integer_pref(name, value);
        }

        fn time_pref(&self, name: &str) -> Time {
            self.env.time_pref(name)
        }

        fn integer_pref(&self, name: &str) -> i32 {
            self.env.integer_pref(name)
        }

        /// `HistogramTester::ExpectTotalCount()`.
        fn expect_total_count(&self, name: &str, count: usize) {
            assert_eq!(self.env.histograms.total(name), count, "{name}");
        }

        /// `HistogramTester::ExpectUniqueSample()`.
        fn expect_unique_sample(&self, name: &str, sample: i64, count: usize) {
            assert_eq!(
                self.env.histograms.samples(name),
                vec![sample; count],
                "{name}"
            );
        }

        /// `HistogramTester::ExpectBucketCount()`.
        fn expect_bucket_count(&self, name: &str, sample: i64, count: usize) {
            assert_eq!(self.env.histograms.count(name, sample), count, "{name}");
        }
    }

    fn bucket_value(bucket: Bucket) -> i64 {
        i64::from(bucket as i32)
    }

    #[test]
    fn initial_state_recorded_after_delay_if_available() {
        let fixture = Fixture::new();
        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        // No initial metrics recorded before delay.
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 0);

        // Advance past the delay so observation starts.
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);
    }

    #[test]
    fn state_changes_before_delay_do_not_prematurely_publish() {
        let fixture = Fixture::new();
        let (_reporter, tracker) = fixture.create_reporter(
            State::OnDeviceEncryptionStateNotAvailable,
            DataType::Passkeys,
        );

        // Simulate transitional state changes during startup (e.g. at 5s and 10s).
        fixture.fast_forward_by(TimeDelta::from_secs(5));
        tracker.set_state(State::DeviceNotReady);

        fixture.fast_forward_by(TimeDelta::from_secs(5));
        tracker.set_state(State::DeviceReady);

        // Observations have not started yet, so no metrics are recorded.
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 0);

        // Advance the time to start observations.
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY - TimeDelta::from_secs(10));

        // Steady-state is recorded exactly once without duplicate publishing.
        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);
    }

    #[test]
    fn initial_state_not_available_does_not_record() {
        let fixture = Fixture::new();
        let (_reporter, _tracker) = fixture.create_reporter(
            State::OnDeviceEncryptionStateNotAvailable,
            DataType::Passkeys,
        );

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        fixture.expect_total_count(PASSKEY_HISTOGRAM, 0);
    }

    #[test]
    fn state_transitions_recorded_after_delay() {
        let fixture = Fixture::new();
        let (_reporter, tracker) = fixture.create_reporter(
            State::OnDeviceEncryptionStateNotAvailable,
            DataType::Passkeys,
        );

        // Advance the time to start observations.
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        fixture.expect_total_count(PASSKEY_HISTOGRAM, 0);

        // Transition tracker from NotAvailable -> DeviceNotReady.
        tracker.set_state(State::DeviceNotReady);
        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceNotReady), 1);

        // Transition tracker from DeviceNotReady -> DeviceReady.
        tracker.set_state(State::DeviceReady);
        fixture.expect_bucket_count(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);

        // Transition tracker to the PasswordAndPasskeySyncDisabled state.
        tracker.set_state(State::PasswordAndPasskeySyncDisabled);
        fixture.expect_bucket_count(
            PASSKEY_HISTOGRAM,
            bucket_value(Bucket::PasswordAndPasskeySyncDisabled),
            1,
        );
    }

    #[test]
    fn publishes_expected_bucket() {
        let cases = [
            (
                "OnDeviceEncryptionStateNotAvailable",
                State::OnDeviceEncryptionStateNotAvailable,
                None,
            ),
            (
                "OnDeviceEncryptionNotEnabled",
                State::OnDeviceEncryptionNotEnabled,
                Some(Bucket::OnDeviceEncryptionNotEnabled),
            ),
            (
                "DeviceNotReady",
                State::DeviceNotReady,
                Some(Bucket::DeviceNotReady),
            ),
            ("DeviceReady", State::DeviceReady, Some(Bucket::DeviceReady)),
            (
                "PasswordAndPasskeySyncDisabled",
                State::PasswordAndPasskeySyncDisabled,
                Some(Bucket::PasswordAndPasskeySyncDisabled),
            ),
            (
                "ProfileNotSignedIn",
                State::ProfileNotSignedIn,
                Some(Bucket::ProfileNotSignedIn),
            ),
            (
                "ProfileSignInPending",
                State::ProfileSignInPending,
                Some(Bucket::ProfileSignInPending),
            ),
        ];
        for (name, state, expected_bucket) in cases {
            let fixture = Fixture::new();
            let (_reporter, tracker) = fixture.create_reporter(
                State::OnDeviceEncryptionStateNotAvailable,
                DataType::Passkeys,
            );

            // Advance the time to start observations.
            fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

            // Transition tracker to the target state.
            tracker.set_state(state);

            match expected_bucket {
                Some(bucket) => {
                    fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(bucket), 1)
                }
                None => fixture.expect_total_count(PASSKEY_HISTOGRAM, 0),
            }
            let _ = name;
        }
    }

    #[test]
    fn does_not_publish_duplicate_metric_when_cycling_through_not_available() {
        let fixture = Fixture::new();
        let (_reporter, tracker) =
            fixture.create_reporter(State::OnDeviceEncryptionNotEnabled, DataType::Passkeys);

        // Advance the time to start observations.
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        fixture.expect_unique_sample(
            PASSKEY_HISTOGRAM,
            bucket_value(Bucket::OnDeviceEncryptionNotEnabled),
            1,
        );

        // Transition to NotAvailable, which is not published to UMA.
        tracker.set_state(State::OnDeviceEncryptionStateNotAvailable);
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 1);

        // Transition back to the same bucket as before.
        tracker.set_state(State::OnDeviceEncryptionNotEnabled);

        // Should not publish duplicate metrics; counts remain 1.
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 1);

        // Transition to a different bucket (DeviceReady).
        tracker.set_state(State::DeviceReady);

        // Should publish since the bucket changed.
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 2);
        fixture.expect_bucket_count(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);
    }

    #[test]
    fn periodic_reporting() {
        let fixture = Fixture::new();
        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        // Fast forward past initial delay. Initial sample recorded.
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);

        // Advance by periodic reporting delay. Metric is recorded again.
        fixture.fast_forward_by(PERIODIC_REPORTING_DELAY);
        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 2);

        // Advance another period. Metric is recorded periodically again.
        fixture.fast_forward_by(PERIODIC_REPORTING_DELAY);
        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 3);
    }

    #[test]
    fn skips_initial_reporting_if_already_reported_recently() {
        let fixture = Fixture::new();
        // Pre-populate prefs: reported 1 hour ago with DeviceReady.
        let report_time = fixture.now() - TimeDelta::from_hours(1);
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTING_TIME,
            report_time,
        );
        fixture.set_integer_pref(
            prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTED_BUCKET,
            Bucket::DeviceReady as i32,
        );

        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        // Advance past initial delay.
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        // Should NOT publish on startup because it was already reported recently.
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 0);

        // Advance by (periodic delay - 1 hour) to reach the periodic threshold.
        fixture.fast_forward_by(PERIODIC_REPORTING_DELAY - TimeDelta::from_hours(1));
        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);
    }

    #[test]
    fn publishes_immediately_when_state_changes_and_adjusts_next_reporting_time() {
        let fixture = Fixture::new();
        let (_reporter, tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        // Advance past initial delay. Initial sample recorded.
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);

        // Advance 2 hours. State changes to PasswordAndPasskeySyncDisabled.
        fixture.fast_forward_by(TimeDelta::from_hours(2));
        tracker.set_state(State::PasswordAndPasskeySyncDisabled);

        // Should publish immediately because the bucket changed.
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 2);
        fixture.expect_bucket_count(
            PASSKEY_HISTOGRAM,
            bucket_value(Bucket::PasswordAndPasskeySyncDisabled),
            1,
        );

        // The next scheduled reporting happens only after the periodic delay.
        fixture.fast_forward_by(PERIODIC_REPORTING_DELAY - TimeDelta::from_hours(1));
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 2);
        // Advancing by 1 hour afterwards triggers reporting.
        fixture.fast_forward_by(TimeDelta::from_hours(1));
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 3);
        fixture.expect_bucket_count(
            PASSKEY_HISTOGRAM,
            bucket_value(Bucket::PasswordAndPasskeySyncDisabled),
            2,
        );
    }

    #[test]
    fn publishes_metric_when_last_reported_time_is_in_the_future() {
        let fixture = Fixture::new();
        // Pre-populate prefs: last reported time is in the future (e.g. clock
        // change), with the same bucket (DeviceReady).
        let future_report_time = fixture.now() + TimeDelta::from_hours(5);
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTING_TIME,
            future_report_time,
        );
        fixture.set_integer_pref(
            prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTED_BUCKET,
            Bucket::DeviceReady as i32,
        );

        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        // Advance past initial delay.
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        // The time in the future heals the state, so the metric is published.
        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);

        // The last reported time in preferences is corrected to the current time.
        assert_eq!(
            fixture.time_pref(prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTING_TIME),
            fixture.now()
        );

        // The subsequent periodic report is scheduled a period from now.
        fixture.fast_forward_by(PERIODIC_REPORTING_DELAY - TimeDelta::from_hours(1));
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 1);

        fixture.fast_forward_by(TimeDelta::from_hours(1));
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 2);
    }

    #[test]
    fn publishes_metric_when_last_reported_bucket_is_out_of_range() {
        let fixture = Fixture::new();
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTING_TIME,
            fixture.now(),
        );
        fixture.set_integer_pref(
            prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTED_BUCKET,
            1000,
        );

        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        fixture.expect_unique_sample(PASSKEY_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);
    }

    #[test]
    fn passwords_data_type_records_password_histogram_and_prefs() {
        let fixture = Fixture::new();
        let (_reporter, _tracker) =
            fixture.create_reporter(State::DeviceReady, DataType::Passwords);

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        fixture.expect_unique_sample(PASSWORD_HISTOGRAM, bucket_value(Bucket::DeviceReady), 1);
        assert_eq!(
            fixture.time_pref(prefs::ON_DEVICE_ENCRYPTION_STATE_PASSWORD_LAST_REPORTING_TIME),
            fixture.now()
        );
        assert_eq!(
            fixture.integer_pref(prefs::ON_DEVICE_ENCRYPTION_STATE_PASSWORD_LAST_REPORTED_BUCKET),
            Bucket::DeviceReady as i32
        );
    }

    #[test]
    fn time_to_unlock_not_recorded_without_sign_in_time() {
        let fixture = Fixture::new();
        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        fixture.expect_total_count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 0);
        assert!(fixture
            .time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME)
            .is_null());
    }

    #[test]
    fn time_to_unlock_not_recorded_when_not_ready() {
        let fixture = Fixture::new();
        fixture.set_time_pref(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME, fixture.now());
        let (_reporter, tracker) =
            fixture.create_reporter(State::DeviceNotReady, DataType::Passkeys);

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_total_count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 0);

        tracker.set_state(State::ProfileNotSignedIn);
        fixture.expect_total_count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 0);
        assert!(fixture
            .time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME)
            .is_null());
    }

    #[test]
    fn time_to_unlock_recorded_on_first_unlock_and_preserved_across_transitions() {
        let fixture = Fixture::new();
        fixture.set_time_pref(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME, fixture.now());
        let (_reporter, tracker) =
            fixture.create_reporter(State::DeviceNotReady, DataType::Passkeys);

        fixture.fast_forward_by(TimeDelta::from_hours(2));
        let expected_unlock_time = fixture.now();
        tracker.set_state(State::DeviceReady);

        fixture.expect_unique_sample(
            PASSKEY_TIME_TO_UNLOCK_HISTOGRAM,
            TimeDelta::from_hours(2).in_secs(),
            1,
        );
        assert_eq!(
            fixture.time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME),
            expected_unlock_time
        );

        // Subsequent lock/unlock cycles must not overwrite the first unlock time
        // or emit duplicate samples before the periodic delay.
        fixture.fast_forward_by(TimeDelta::from_hours(1));
        tracker.set_state(State::DeviceNotReady);
        fixture.fast_forward_by(TimeDelta::from_hours(1));
        tracker.set_state(State::DeviceReady);

        fixture.expect_unique_sample(
            PASSKEY_TIME_TO_UNLOCK_HISTOGRAM,
            TimeDelta::from_hours(2).in_secs(),
            1,
        );
        assert_eq!(
            fixture.time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME),
            expected_unlock_time
        );
    }

    #[test]
    fn time_to_unlock_periodic_reporting() {
        let fixture = Fixture::new();
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME,
            fixture.now() - TimeDelta::from_minutes(10),
        );
        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        let expected_seconds =
            (TimeDelta::from_minutes(10) + INITIAL_STATE_REPORTING_DELAY).in_secs();
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_unique_sample(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, expected_seconds, 1);

        fixture.fast_forward_by(PERIODIC_REPORTING_DELAY);
        fixture.expect_unique_sample(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, expected_seconds, 2);
    }

    #[test]
    fn time_to_unlock_interleaved_schedule_with_readiness() {
        let fixture = Fixture::new();
        let now = fixture.now();
        // Readiness was reported 6h ago; time-to-unlock was reported 2h ago (1h to unlock).
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTING_TIME,
            now - TimeDelta::from_hours(6),
        );
        fixture.set_integer_pref(
            prefs::ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTED_BUCKET,
            Bucket::DeviceReady as i32,
        );
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME,
            now - TimeDelta::from_hours(3),
        );
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME,
            now - TimeDelta::from_hours(2),
        );
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME,
            now - TimeDelta::from_hours(2),
        );

        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 0);
        fixture.expect_total_count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 0);

        // At +18h, readiness becomes due while time-to-unlock still waits.
        fixture.fast_forward_by(TimeDelta::from_hours(18) - INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 1);
        fixture.expect_total_count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 0);

        // 4 hours later (+22h), time-to-unlock reaches its own 24h deadline.
        fixture.fast_forward_by(TimeDelta::from_hours(4));
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 1);
        fixture.expect_unique_sample(
            PASSKEY_TIME_TO_UNLOCK_HISTOGRAM,
            TimeDelta::from_hours(1).in_secs(),
            1,
        );
    }

    #[test]
    fn time_to_unlock_skips_negative_duration_and_heals_after_clock_recovers() {
        let fixture = Fixture::new();
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME,
            fixture.now() + TimeDelta::from_hours(5),
        );
        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_total_count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 0);
        assert!(fixture
            .time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME)
            .is_null());

        fixture.fast_forward_by(PERIODIC_REPORTING_DELAY);
        let expected_seconds = (INITIAL_STATE_REPORTING_DELAY + PERIODIC_REPORTING_DELAY
            - TimeDelta::from_hours(5))
        .in_secs();
        fixture.expect_unique_sample(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, expected_seconds, 1);
        assert_eq!(
            fixture.time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME),
            fixture.now()
        );
    }

    #[test]
    fn time_to_unlock_heals_when_persisted_first_unlock_time_precedes_sign_in() {
        let fixture = Fixture::new();
        let now = fixture.now();
        fixture.set_time_pref(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME, now);
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME,
            now - TimeDelta::from_minutes(5),
        );
        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_unique_sample(
            PASSKEY_TIME_TO_UNLOCK_HISTOGRAM,
            INITIAL_STATE_REPORTING_DELAY.in_secs(),
            1,
        );
        assert_eq!(
            fixture.time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME),
            fixture.now()
        );
    }

    #[test]
    fn time_to_unlock_heals_when_last_reported_time_is_in_future() {
        let fixture = Fixture::new();
        let now = fixture.now();
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME,
            now - TimeDelta::from_minutes(15),
        );
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME,
            now - TimeDelta::from_minutes(5),
        );
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME,
            now + TimeDelta::from_hours(5),
        );

        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_unique_sample(
            PASSKEY_TIME_TO_UNLOCK_HISTOGRAM,
            TimeDelta::from_minutes(10).in_secs(),
            1,
        );
        assert_eq!(
            fixture
                .time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME),
            fixture.now()
        );

        fixture.fast_forward_by(PERIODIC_REPORTING_DELAY - TimeDelta::from_hours(1));
        fixture.expect_total_count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 1);
        fixture.fast_forward_by(TimeDelta::from_hours(1));
        fixture.expect_total_count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 2);
    }

    #[test]
    fn time_to_unlock_not_recorded_when_killswitch_disabled() {
        let fixture = Fixture::new();
        fixture.env.time_to_unlock_enabled.set(false);
        fixture.set_time_pref(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME, fixture.now());
        let (_reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 1);
        fixture.expect_total_count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 0);
        assert!(fixture
            .time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME)
            .is_null());
    }

    #[test]
    fn time_to_unlock_passwords_data_type_records_password_histogram_and_prefs() {
        let fixture = Fixture::new();
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME,
            fixture.now() - TimeDelta::from_minutes(5),
        );
        let (_reporter, _tracker) =
            fixture.create_reporter(State::DeviceReady, DataType::Passwords);

        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

        let expected_seconds =
            (TimeDelta::from_minutes(5) + INITIAL_STATE_REPORTING_DELAY).in_secs();
        fixture.expect_unique_sample(PASSWORD_TIME_TO_UNLOCK_HISTOGRAM, expected_seconds, 1);
        assert_eq!(
            fixture.time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSWORD_FIRST_UNLOCK_TIME),
            fixture.now()
        );
        assert_eq!(
            fixture
                .time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSWORD_TIME_TO_UNLOCK_LAST_REPORTING_TIME),
            fixture.now()
        );
    }

    #[test]
    fn clear_cached_time_to_unlock_data_clears_only_the_unlock_prefs() {
        let fixture = Fixture::new();
        fixture.set_time_pref(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME, fixture.now());
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME,
            fixture.now(),
        );
        fixture.set_time_pref(
            prefs::ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME,
            fixture.now(),
        );
        let (reporter, _tracker) =
            fixture.create_reporter(State::DeviceNotReady, DataType::Passkeys);

        reporter.clear_cached_time_to_unlock_data();

        assert!(fixture
            .time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME)
            .is_null());
        assert!(fixture
            .time_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME)
            .is_null());
        assert!(!fixture
            .time_pref(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME)
            .is_null());
    }

    #[test]
    fn shutdown_stops_the_pending_initial_report() {
        let fixture = Fixture::new();
        let (reporter, _tracker) = fixture.create_reporter(State::DeviceReady, DataType::Passkeys);

        reporter.shutdown();
        fixture.fast_forward_by(INITIAL_STATE_REPORTING_DELAY + PERIODIC_REPORTING_DELAY);
        fixture.expect_total_count(PASSKEY_HISTOGRAM, 0);
    }
}
