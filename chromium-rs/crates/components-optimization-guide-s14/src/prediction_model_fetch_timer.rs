// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/delivery/prediction_model_fetch_timer.h`
//! and `.cc`: the timer and the state that schedule the first and the
//! periodic fetch of the prediction models.
//!
//! The C++ `OneShotTimer` is a task on the task queue, cancelled when it is
//! stopped or when the timer is dropped. The clock is `base::DefaultClock` by
//! default. The random source is the `Random` given to the constructor, which
//! replaces the global generator of `base::RandTimeDelta`. The feature values
//! are read from the `FeatureList` given to the constructor, where C++ reads
//! the global one.
//!
//! The C++ sequence checks are not written: the single thread and the `Rc`
//! ownership replace them.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::token::Random;
use components_optimization_guide_s4::prefs::localstate::{
    K_MODEL_LAST_FETCH_ATTEMPT, K_MODEL_LAST_FETCH_SUCCESS,
};
use components_optimization_guide_s6::optimization_guide_features::{
    prediction_model_fetch_interval, prediction_model_fetch_random_max_delay,
    prediction_model_fetch_random_min_delay, prediction_model_fetch_retry_delay,
    prediction_model_fetch_startup_delay, prediction_model_new_registration_fetch_random_delay,
};
use components_prefs_s2::pref_service::PrefService;

/// `base::DefaultClock`: the system clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DefaultClock;

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(since_epoch) => {
                Time::UNIX_EPOCH + TimeDelta::from_micros(since_epoch.as_micros() as i64)
            }
            Err(before_epoch) => {
                Time::UNIX_EPOCH
                    - TimeDelta::from_micros(before_epoch.duration().as_micros() as i64)
            }
        }
    }

    fn now_ticks(&self) -> TimeTicks {
        // The origin is a fixed point in the process, one second before the
        // first call, so that no tick is the null value.
        static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let origin = *ORIGIN.get_or_init(std::time::Instant::now);
        let elapsed = std::time::Instant::now().saturating_duration_since(origin);
        TimeTicks::default()
            + TimeDelta::from_secs(1)
            + TimeDelta::from_micros(elapsed.as_micros() as i64)
    }
}

/// `PredictionModelFetchTimer::PredictionModelFetchTimerState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PredictionModelFetchTimerState {
    /// `kNone`: no model fetch happened.
    #[default]
    None = 0,
    /// `kFirstFetch`: the first model fetch is scheduled.
    FirstFetch = 1,
    /// `kNewRegistrationFetch`: a fetch is scheduled for a new registration
    /// during the periodic fetch phase.
    NewRegistrationFetch = 2,
    /// `kPeriodicFetch`: the periodic fetch is scheduled.
    PeriodicFetch = 3,
}

/// What a fired `OneShotTimer` runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TimerTarget {
    /// `OnFetchTimerFired`.
    FetchTimerFired,
    /// `SchedulePeriodicModelsFetch`.
    SchedulePeriodicModelsFetch,
}

/// The result of `GetFetchTimerForTesting()`: the state of the
/// `OneShotTimer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FetchTimerForTesting {
    running: bool,
    current_delay: TimeDelta,
}

impl FetchTimerForTesting {
    /// `OneShotTimer::IsRunning()`.
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// `OneShotTimer::GetCurrentDelay()`: the delay of the last `Start`.
    pub fn get_current_delay(&self) -> TimeDelta {
        self.current_delay
    }
}

/// The `OneShotTimer` of the fetch timer. It holds the pending task.
#[derive(Debug, Default)]
struct OneShotTimer {
    pending: Option<TaskId>,
    current_delay: TimeDelta,
}

/// The state that the posted tasks use. They hold a `Weak` to it.
struct Inner {
    feature_list: FeatureList,
    random: Rc<dyn Random>,
    task_queue: TaskQueue,
    clock: RefCell<Rc<dyn Clock>>,
    local_state: Rc<PrefService>,
    fetch_callback: Rc<dyn Fn()>,
    state: Cell<PredictionModelFetchTimerState>,
    is_last_fetch_error_non_retryable: Cell<bool>,
    fetch_timer: RefCell<OneShotTimer>,
}

/// `PredictionModelFetchTimer`.
pub struct PredictionModelFetchTimer {
    inner: Rc<Inner>,
}

/// `RandTimeDelta(start, limit)`: a duration in `[start, limit)`, in
/// microseconds, from an unbiased draw.
///
/// # Panics
///
/// If `start` is not less than `limit`, as the C++ `CHECK_LT` does.
fn rand_time_delta(random: &dyn Random, start: TimeDelta, limit: TimeDelta) -> TimeDelta {
    assert!(start < limit, "start must be less than limit");
    let range = (limit.in_micros() - start.in_micros()) as u64;
    // Numbers past the last full range would make the first ones likelier.
    let bound = u64::MAX - u64::MAX % range;
    let offset = loop {
        let number = random.next_u64();
        if number < bound {
            break number % range;
        }
    };
    TimeDelta::from_micros(start.in_micros() + offset as i64)
}

impl Inner {
    /// `RandomFetchDelay`.
    fn random_fetch_delay(&self) -> TimeDelta {
        rand_time_delta(
            self.random.as_ref(),
            prediction_model_fetch_random_min_delay(&self.feature_list),
            prediction_model_fetch_random_max_delay(&self.feature_list),
        )
    }

    fn clock(&self) -> Rc<dyn Clock> {
        self.clock.borrow().clone()
    }

    fn get_last_fetch_attempt_time(&self) -> Time {
        self.local_state.get_time(K_MODEL_LAST_FETCH_ATTEMPT)
    }

    fn get_last_fetch_success_time(&self) -> Time {
        self.local_state.get_time(K_MODEL_LAST_FETCH_SUCCESS)
    }

    /// `OnFetchTimerFired`. The callback runs with no borrow held, since it
    /// may call back into the timer.
    fn on_fetch_timer_fired(&self) {
        debug_assert_ne!(PredictionModelFetchTimerState::None, self.state.get());
        let callback = self.fetch_callback.clone();
        callback();
    }

    /// `OneShotTimer::IsRunning()`.
    fn is_timer_running(&self) -> bool {
        let fetch_timer = self.fetch_timer.borrow();
        fetch_timer
            .pending
            .is_some_and(|id| self.task_queue.is_pending(id))
    }

    /// `OneShotTimer::Stop()`: cancels the pending task, if any.
    fn stop_timer(&self) {
        let pending = self.fetch_timer.borrow_mut().pending.take();
        if let Some(id) = pending {
            self.task_queue.cancel(id);
        }
    }

    /// `OneShotTimer::Start()`: stops a running timer, then runs `target`
    /// after `delay`.
    fn start_timer(self: &Rc<Self>, delay: TimeDelta, target: TimerTarget) {
        self.stop_timer();
        let weak: Weak<Inner> = Rc::downgrade(self);
        let id = self.task_queue.post_delayed(delay, move || {
            if let Some(inner) = weak.upgrade() {
                inner.timer_fired(target);
            }
        });
        let mut fetch_timer = self.fetch_timer.borrow_mut();
        fetch_timer.pending = Some(id);
        fetch_timer.current_delay = delay;
    }

    /// The task of the `OneShotTimer` runs. The timer is no longer running
    /// before its target runs.
    fn timer_fired(self: &Rc<Self>, target: TimerTarget) {
        self.fetch_timer.borrow_mut().pending = None;
        match target {
            TimerTarget::FetchTimerFired => self.on_fetch_timer_fired(),
            TimerTarget::SchedulePeriodicModelsFetch => self.schedule_periodic_models_fetch(),
        }
    }

    /// `MaybeScheduleFirstModelFetch`.
    fn maybe_schedule_first_model_fetch(self: &Rc<Self>) {
        if self.state.get() != PredictionModelFetchTimerState::None {
            return;
        }
        // A slight delay lets the rest of the browser startup finish.
        self.start_timer(
            prediction_model_fetch_startup_delay(&self.feature_list),
            TimerTarget::FetchTimerFired,
        );
        self.state.set(PredictionModelFetchTimerState::FirstFetch);
    }

    /// `ScheduleFetchOnModelRegistration`.
    fn schedule_fetch_on_model_registration(self: &Rc<Self>) {
        match self.state.get() {
            PredictionModelFetchTimerState::None => {
                // If no fetch is scheduled, maybe schedule one.
                self.maybe_schedule_first_model_fetch();
            }
            PredictionModelFetchTimerState::PeriodicFetch => {
                self.state
                    .set(PredictionModelFetchTimerState::NewRegistrationFetch);
                let delay = prediction_model_new_registration_fetch_random_delay(
                    &self.feature_list,
                    self.random.as_ref(),
                );
                self.start_timer(delay, TimerTarget::FetchTimerFired);
            }
            PredictionModelFetchTimerState::FirstFetch
            | PredictionModelFetchTimerState::NewRegistrationFetch => {}
        }
    }

    /// `SchedulePeriodicModelsFetch`.
    fn schedule_periodic_models_fetch(self: &Rc<Self>) {
        debug_assert!(!self.is_timer_running());
        debug_assert_ne!(PredictionModelFetchTimerState::None, self.state.get());
        let clock = self.clock();
        let fetch_interval = prediction_model_fetch_interval(&self.feature_list);
        let time_until_update_time =
            self.get_last_fetch_success_time() + fetch_interval - clock.now();
        let retry_delay = if self.is_last_fetch_error_non_retryable.get() {
            fetch_interval
        } else {
            prediction_model_fetch_retry_delay(&self.feature_list)
        };
        let time_until_retry = self.get_last_fetch_attempt_time() + retry_delay - clock.now();
        let fetcher_delay = time_until_update_time.max(time_until_retry);
        self.state
            .set(PredictionModelFetchTimerState::PeriodicFetch);
        if fetcher_delay <= TimeDelta::default() {
            let delay = self.random_fetch_delay();
            self.start_timer(delay, TimerTarget::FetchTimerFired);
            return;
        }
        self.start_timer(fetcher_delay, TimerTarget::SchedulePeriodicModelsFetch);
    }
}

impl PredictionModelFetchTimer {
    /// `PredictionModelFetchTimer::PredictionModelFetchTimer`.
    ///
    /// `feature_list` replaces the global `base::FeatureList`, and `random`
    /// replaces the global random generator. `task_queue` is the sequence that
    /// the C++ `OneShotTimer` runs on. The clock is `base::DefaultClock`.
    pub fn new(
        local_state: Rc<PrefService>,
        fetch_callback: Rc<dyn Fn()>,
        feature_list: FeatureList,
        random: Rc<dyn Random>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                feature_list,
                random,
                task_queue,
                clock: RefCell::new(Rc::new(DefaultClock)),
                local_state,
                fetch_callback,
                state: Cell::new(PredictionModelFetchTimerState::None),
                is_last_fetch_error_non_retryable: Cell::new(false),
                fetch_timer: RefCell::new(OneShotTimer::default()),
            }),
        }
    }

    /// `NotifyModelFetchAttempt`: the fetch was attempted now.
    pub fn notify_model_fetch_attempt(&self) {
        self.inner.is_last_fetch_error_non_retryable.set(false);
        let now = self.inner.clock().now();
        self.inner
            .local_state
            .set_time(K_MODEL_LAST_FETCH_ATTEMPT, now);
    }

    /// `NotifyModelFetchSuccess`: the fetch succeeded now.
    pub fn notify_model_fetch_success(&self) {
        self.inner.is_last_fetch_error_non_retryable.set(false);
        let now = self.inner.clock().now();
        self.inner
            .local_state
            .set_time(K_MODEL_LAST_FETCH_SUCCESS, now);
    }

    /// `NotifyModelFetchNonRetryableFailure`: the fetch failed with an error
    /// that is not retried before the periodic interval.
    pub fn notify_model_fetch_non_retryable_failure(&self) {
        self.inner.is_last_fetch_error_non_retryable.set(true);
        if self.inner.is_timer_running() {
            self.inner.stop_timer();
        }
        self.inner.schedule_periodic_models_fetch();
    }

    /// `MaybeScheduleFirstModelFetch`.
    pub fn maybe_schedule_first_model_fetch(&self) {
        self.inner.maybe_schedule_first_model_fetch();
    }

    /// `ScheduleFetchOnModelRegistration`.
    pub fn schedule_fetch_on_model_registration(&self) {
        self.inner.schedule_fetch_on_model_registration();
    }

    /// `SchedulePeriodicModelsFetch`.
    pub fn schedule_periodic_models_fetch(&self) {
        self.inner.schedule_periodic_models_fetch();
    }

    /// `Stop`: stops the running timer.
    ///
    /// # Panics
    ///
    /// If the timer is not running, as the C++ `DCHECK` says.
    pub fn stop(&self) {
        debug_assert!(self.inner.is_timer_running());
        self.inner.stop_timer();
    }

    /// `GetStateForTesting`.
    pub fn get_state_for_testing(&self) -> PredictionModelFetchTimerState {
        self.inner.state.get()
    }

    /// `GetFetchTimerForTesting`.
    pub fn get_fetch_timer_for_testing(&self) -> FetchTimerForTesting {
        let fetch_timer = self.inner.fetch_timer.borrow();
        FetchTimerForTesting {
            running: self.inner.is_timer_running(),
            current_delay: fetch_timer.current_delay,
        }
    }

    /// `SetClockForTesting`.
    pub fn set_clock_for_testing(&self, clock: Rc<dyn Clock>) {
        *self.inner.clock.borrow_mut() = clock;
    }

    /// `ScheduleImmediateFetchForTesting`: a fetch after one millisecond.
    pub fn schedule_immediate_fetch_for_testing(&self) {
        self.inner.stop_timer();
        self.inner
            .start_timer(TimeDelta::from_millis(1), TimerTarget::FetchTimerFired);
    }

    /// `IsLastFetchErrorNonRetryableForTesting`.
    pub fn is_last_fetch_error_non_retryable_for_testing(&self) -> bool {
        self.inner.is_last_fetch_error_non_retryable.get()
    }
}

impl Drop for PredictionModelFetchTimer {
    /// Destroying a `OneShotTimer` cancels its task.
    fn drop(&mut self) {
        self.inner.stop_timer();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_pref_store::make_service;
    use chromium_base::time::TestClock;
    use chromium_base::token::TestRandom;
    use components_optimization_guide_s6::optimization_guide_features::OPTIMIZATION_TARGET_PREDICTION;
    use components_prefs_s1::pref_registry::{RegisteredPrefType, NO_REGISTRATION_FLAGS};
    use components_prefs_s2::value_conv::time_to_value;

    /// The C++ `PredictionModelFetchTimerTestBase`: a timer on a mock clock.
    struct Fixture {
        clock: TestClock,
        queue: TaskQueue,
        timer: PredictionModelFetchTimer,
        features: FeatureList,
        /// The time of the last call of the fetch callback.
        last_model_fetch_time: Rc<Cell<Option<Time>>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_features(FeatureList::default())
        }

        fn with_features(features: FeatureList) -> Self {
            // `RegisterLocalStatePrefs`: the two times default to the origin.
            let (local_state, _store) = make_service(|registry| {
                for pref in [K_MODEL_LAST_FETCH_ATTEMPT, K_MODEL_LAST_FETCH_SUCCESS] {
                    registry.register_preference(
                        pref,
                        time_to_value(Time::from_origin(TimeDelta::MIN)),
                        NO_REGISTRATION_FLAGS,
                        RegisteredPrefType::Time,
                    );
                }
            });

            let clock = TestClock::default();
            let queue = TaskQueue::default();
            let last_model_fetch_time = Rc::new(Cell::new(None));
            let fetch_clock = clock.clone();
            let fetch_time = last_model_fetch_time.clone();
            let timer = PredictionModelFetchTimer::new(
                local_state,
                Rc::new(move || fetch_time.set(Some(fetch_clock.now()))),
                features.clone(),
                Rc::new(TestRandom(Cell::new(1))),
                queue.clone(),
            );
            timer.set_clock_for_testing(Rc::new(clock.clone()));
            Self {
                clock,
                queue,
                timer,
                features,
                last_model_fetch_time,
            }
        }

        /// Moves the mock clock and the task queue forward. The clock moves
        /// first, so that the tasks that run see the new time.
        fn move_clock_forward_by(&self, delta: TimeDelta) {
            self.clock.advance(delta);
            self.queue.fast_forward_by(delta);
        }

        fn move_clock_till_first_model_fetch(&self) {
            self.move_clock_forward_by(prediction_model_fetch_startup_delay(&self.features));
        }

        fn state(&self) -> PredictionModelFetchTimerState {
            self.timer.get_state_for_testing()
        }

        fn delay(&self) -> TimeDelta {
            self.timer.get_fetch_timer_for_testing().get_current_delay()
        }

        fn fetched(&self) -> bool {
            self.last_model_fetch_time.get().is_some()
        }

        fn clear_fetch(&self) {
            self.last_model_fetch_time.set(None);
        }

        fn interval(&self) -> TimeDelta {
            prediction_model_fetch_interval(&self.features)
        }

        fn random_max(&self) -> TimeDelta {
            prediction_model_fetch_random_max_delay(&self.features)
        }

        fn retry_delay(&self) -> TimeDelta {
            prediction_model_fetch_retry_delay(&self.features)
        }
    }

    #[test]
    fn first_model_fetch() {
        let f = Fixture::new();
        f.timer.maybe_schedule_first_model_fetch();
        f.move_clock_till_first_model_fetch();
        assert!(f.fetched());
        assert_eq!(f.state(), PredictionModelFetchTimerState::FirstFetch);
    }

    #[test]
    fn first_model_fetch_success() {
        let f = Fixture::new();
        f.timer.maybe_schedule_first_model_fetch();
        f.move_clock_till_first_model_fetch();
        assert!(f.fetched());
        assert_eq!(f.state(), PredictionModelFetchTimerState::FirstFetch);

        f.clear_fetch();
        f.timer.notify_model_fetch_attempt();
        f.timer.notify_model_fetch_success();
        f.timer.schedule_periodic_models_fetch();
        assert_eq!(f.delay(), f.interval());
        f.move_clock_forward_by(f.interval() + f.random_max());
        assert!(f.fetched());
        assert_eq!(f.state(), PredictionModelFetchTimerState::PeriodicFetch);
    }

    #[test]
    fn first_model_fetch_failure() {
        let f = Fixture::new();
        f.timer.notify_model_fetch_attempt();
        f.timer.notify_model_fetch_success();
        f.move_clock_forward_by(f.interval() + f.random_max());
        f.timer.maybe_schedule_first_model_fetch();
        f.move_clock_till_first_model_fetch();
        assert!(f.fetched());
        assert_eq!(f.state(), PredictionModelFetchTimerState::FirstFetch);

        f.clear_fetch();
        // Without updating the model fetch attempt, it will retry.
        f.timer.schedule_periodic_models_fetch();
        let delay = f.delay();
        assert!(prediction_model_fetch_random_min_delay(&f.features) <= delay);
        assert!(prediction_model_fetch_random_max_delay(&f.features) >= delay);
        f.move_clock_forward_by(f.random_max());
        assert!(f.fetched());

        // Without updating the model fetch success attempt, it will retry.
        f.clear_fetch();
        f.timer.notify_model_fetch_attempt();
        f.timer.schedule_periodic_models_fetch();
        assert_eq!(f.delay(), f.retry_delay());
        f.move_clock_forward_by(f.retry_delay() + f.random_max());
        assert!(f.fetched());

        // With model fetch attempt and success updated, it will be periodic.
        f.clear_fetch();
        f.timer.notify_model_fetch_attempt();
        f.timer.notify_model_fetch_success();
        f.timer.schedule_periodic_models_fetch();
        assert_eq!(f.delay(), f.interval());
        f.move_clock_forward_by(f.interval() + f.random_max());
        assert!(f.fetched());
        assert_eq!(f.state(), PredictionModelFetchTimerState::PeriodicFetch);
    }

    #[test]
    fn new_registration_fetch_enabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&OPTIMIZATION_TARGET_PREDICTION, true);
        features.set_param(
            &OPTIMIZATION_TARGET_PREDICTION,
            "new_registration_fetch_min_delay",
            "5s",
        );
        features.set_param(
            &OPTIMIZATION_TARGET_PREDICTION,
            "new_registration_fetch_max_delay",
            "10s",
        );
        let f = Fixture::with_features(features);

        f.timer.maybe_schedule_first_model_fetch();
        // Any new model registrations before the first fetch have no effect.
        f.timer.schedule_fetch_on_model_registration();
        assert_eq!(f.state(), PredictionModelFetchTimerState::FirstFetch);
        f.move_clock_till_first_model_fetch();
        assert!(f.fetched());
        f.clear_fetch();

        // Complete the first model fetch.
        f.timer.notify_model_fetch_attempt();
        f.timer.notify_model_fetch_success();
        f.timer.schedule_periodic_models_fetch();
        assert_eq!(f.state(), PredictionModelFetchTimerState::PeriodicFetch);
        assert_eq!(f.delay(), f.interval());

        // New model registrations trigger the model fetch again.
        f.clear_fetch();
        f.timer.schedule_fetch_on_model_registration();
        assert_eq!(
            f.state(),
            PredictionModelFetchTimerState::NewRegistrationFetch
        );
        let delay = f.delay();
        assert!(TimeDelta::from_secs(5) <= delay);
        assert!(TimeDelta::from_secs(10) >= delay);
        f.move_clock_forward_by(TimeDelta::from_secs(10));
        assert!(f.fetched());
        f.clear_fetch();

        // Subsequently it is a periodic fetch.
        f.timer.notify_model_fetch_attempt();
        f.timer.notify_model_fetch_success();
        f.timer.schedule_periodic_models_fetch();
        assert_eq!(f.state(), PredictionModelFetchTimerState::PeriodicFetch);
        assert_eq!(f.delay(), f.interval());
    }

    #[test]
    fn model_fetch_non_retryable_failure() {
        let f = Fixture::new();
        f.timer.maybe_schedule_first_model_fetch();
        f.move_clock_till_first_model_fetch();
        assert!(f.fetched());
        f.clear_fetch();

        // On an initial failure without a non-retryable notice, the timer
        // uses the retry delay.
        f.timer.notify_model_fetch_attempt();
        f.timer.schedule_periodic_models_fetch();
        assert_eq!(f.delay(), f.retry_delay());

        // A non-retryable failure (e.g. HTTP 400 Bad Request).
        f.timer.notify_model_fetch_non_retryable_failure();
        assert!(f.timer.is_last_fetch_error_non_retryable_for_testing());
        assert_eq!(f.delay(), f.interval());

        // Advancing by the retry delay does not trigger a fetch.
        f.move_clock_forward_by(f.retry_delay() + f.random_max());
        assert!(!f.fetched());

        // Advancing by the full interval triggers the next periodic attempt.
        f.move_clock_forward_by(f.interval());
        assert!(f.fetched());

        // Attempting the next fetch resets the non-retryable error state.
        f.timer.notify_model_fetch_attempt();
        assert!(!f.timer.is_last_fetch_error_non_retryable_for_testing());
    }
}
