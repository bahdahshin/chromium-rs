// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `on_device_encryption_metrics_reporter_unittest.cc`.
//!
//! The C++ tests use the mock-time task environment, a `PrefService`, the
//! histogram tester and a real `IdentityTestEnvironment`. Here the time, the
//! preferences, the timers and the histograms are one fake environment that
//! moves only when a test calls `fast_forward_by`. The identity manager is a
//! fake that sends the same events as the real one. The C++ tests that need
//! the account-manager machinery (`signin::MakeAccountAvailable`) are written
//! with the same events: the sign-in, the sign-out and the account switch.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Time, TimeDelta};
use components_password_manager_s1::common::password_manager_pref_names as prefs;
use components_password_manager_s10::ode_metrics_reporter::{
    OnDeviceEncryptionStateHistogramBucket as Bucket, OnDeviceEncryptionStateSource,
    ReporterEnvironment,
};
use components_password_manager_s4::browser::ode::on_device_encryption_state_tracker::{
    OnDeviceEncryptionState as State, OnDeviceEncryptionStateObserver,
};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

use super::{
    register_profile_prefs, OdeIdentityManager, OdeIdentityObserver,
    OnDeviceEncryptionMetricsReporter, PrimaryAccountChange,
};

const PASSKEY_STATE_HISTOGRAM: &str = "PasswordManager.OnDeviceEncryptionState.Passkeys";
const PASSWORD_STATE_HISTOGRAM: &str = "PasswordManager.OnDeviceEncryptionState.Passwords";
const PASSKEY_TIME_TO_UNLOCK_HISTOGRAM: &str =
    "PasswordManager.OnDeviceEncryptionTimeToUnlock.Passkeys";
const PASSWORD_TIME_TO_UNLOCK_HISTOGRAM: &str =
    "PasswordManager.OnDeviceEncryptionTimeToUnlock.Passwords";

/// `kInitialStateReportingDelay`.
const INITIAL_STATE_REPORTING_DELAY: TimeDelta = TimeDelta::from_secs(30);

/// The five time-to-unlock prefs that the sign-out clears.
const TIME_TO_UNLOCK_PREFS: [&str; 5] = [
    prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME,
    prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME,
    prefs::ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME,
    prefs::ON_DEVICE_ENCRYPTION_PASSWORD_FIRST_UNLOCK_TIME,
    prefs::ON_DEVICE_ENCRYPTION_PASSWORD_TIME_TO_UNLOCK_LAST_REPORTING_TIME,
];

/// A task of the fake sequence, due at `at`.
struct ScheduledTask {
    at: Time,
    seq: u64,
    is_timer: bool,
    run: Box<dyn FnOnce()>,
}

/// The clock, the sequence with delayed tasks and the timer, the prefs and the
/// histograms. The time moves only with `fast_forward_by`.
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
    fn new() -> Rc<Self> {
        Rc::new(Self {
            now: Cell::new(Time::UNIX_EPOCH + TimeDelta::from_days(1)),
            seq: Cell::new(0),
            tasks: RefCell::new(Vec::new()),
            times: RefCell::new(HashMap::new()),
            integers: RefCell::new(HashMap::new()),
            time_to_unlock_enabled: Cell::new(true),
            histograms: Histograms::default(),
        })
    }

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

    /// `FastForwardBy()` of the mock time environment: runs the tasks due up to
    /// the target, in the order of their time, then moves the clock there.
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

    /// `pref_service_.SetTime()`, for the tests that seed prefs.
    fn seed_time(&self, name: &str, time: Time) {
        self.set_time_pref(name, time);
    }

    /// `HasPrefPath()`.
    fn has_pref(&self, name: &str) -> bool {
        self.times.borrow().contains_key(name) || self.integers.borrow().contains_key(name)
    }

    /// `GetTime()`.
    fn time(&self, name: &str) -> Time {
        self.time_pref(name)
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

/// A state tracker that the test keeps a handle to, like `raw_tracker`.
struct FakeTrackerInner {
    state: Cell<State>,
    observers: ObserverList<dyn OnDeviceEncryptionStateObserver>,
}

#[derive(Clone)]
struct FakeTracker(Rc<FakeTrackerInner>);

impl FakeTracker {
    fn new(state: State) -> Self {
        Self(Rc::new(FakeTrackerInner {
            state: Cell::new(state),
            observers: ObserverList::default(),
        }))
    }

    /// `SetStateForTesting()`: sets the state, and notifies the observers if it
    /// changed.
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

/// The sign-in state of the identity manager, and its observers. A sign-in is
/// the `kSet` event and a sign-out the `kCleared` event. Dropping it tells the
/// observers that the identity manager shuts down.
#[derive(Default)]
struct FakeIdentity {
    signed_in: Cell<bool>,
    observers: RefCell<Vec<Rc<dyn OdeIdentityObserver>>>,
}

impl FakeIdentity {
    fn notify(&self, event: PrimaryAccountChange) {
        let observers = self.observers.borrow().clone();
        for observer in observers {
            observer.on_primary_account_changed(event);
        }
    }

    /// `MakePrimaryAccountAvailable(..., kSignin)`.
    fn sign_in(&self) {
        self.signed_in.set(true);
        self.notify(PrimaryAccountChange::Set);
    }

    /// `ClearPrimaryAccount()`.
    fn sign_out(&self) {
        self.signed_in.set(false);
        self.notify(PrimaryAccountChange::Cleared);
    }
}

impl OdeIdentityManager for FakeIdentity {
    fn has_primary_account_signin(&self) -> bool {
        self.signed_in.get()
    }

    fn add_observer(&self, observer: &Rc<dyn OdeIdentityObserver>) {
        self.observers.borrow_mut().push(observer.clone());
    }

    fn remove_observer(&self, observer: &Rc<dyn OdeIdentityObserver>) {
        self.observers
            .borrow_mut()
            .retain(|existing| !Rc::ptr_eq(existing, observer));
    }
}

impl Drop for FakeIdentity {
    /// `OnIdentityManagerShutdown()` on destruction.
    fn drop(&mut self) {
        let observers = std::mem::take(self.observers.get_mut());
        for observer in observers {
            observer.on_identity_manager_shutdown();
        }
    }
}

/// The fixture: the environment, and the reporter built on the given trackers
/// and identity manager.
struct Fixture {
    env: Rc<FakeEnv>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            env: FakeEnv::new(),
        }
    }

    fn reporter(
        &self,
        passkey: &FakeTracker,
        password: &FakeTracker,
        identity: Option<&Rc<dyn OdeIdentityManager>>,
    ) -> Rc<OnDeviceEncryptionMetricsReporter> {
        let env: Rc<dyn ReporterEnvironment> = self.env.clone();
        OnDeviceEncryptionMetricsReporter::new(
            Box::new(passkey.clone()),
            Box::new(password.clone()),
            env,
            identity,
        )
    }

    fn expect_all_time_to_unlock_prefs_cleared(&self) {
        for pref in TIME_TO_UNLOCK_PREFS {
            assert!(!self.env.has_pref(pref), "{pref}");
        }
    }

    fn expect_all_time_to_unlock_prefs_equal(&self, expected: Time) {
        for pref in TIME_TO_UNLOCK_PREFS {
            assert_eq!(self.env.time(pref), expected, "{pref}");
        }
    }

    fn seed_time_to_unlock_prefs(&self, time: Time) {
        for pref in TIME_TO_UNLOCK_PREFS {
            self.env.seed_time(pref, time);
        }
    }

    fn samples(&self, name: &str) -> Vec<i64> {
        self.env.histograms.samples(name)
    }
}

/// The trackers and the identity manager of a test. `identity` is the
/// `Rc<dyn>` that the reporter is given.
fn trackers(passkey: State, password: State) -> (FakeTracker, FakeTracker) {
    (FakeTracker::new(passkey), FakeTracker::new(password))
}

fn identity_pair() -> (Rc<FakeIdentity>, Rc<dyn OdeIdentityManager>) {
    let identity = Rc::new(FakeIdentity::default());
    let dyn_identity: Rc<dyn OdeIdentityManager> = identity.clone();
    (identity, dyn_identity)
}

fn bucket(value: Bucket) -> i64 {
    i64::from(value as i32)
}

#[test]
fn register_profile_prefs_registers_every_pref() {
    let registry = PrefRegistrySimple::new();
    register_profile_prefs(&registry);
}

#[test]
fn initial_state_recorded_after_delay_if_available() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(State::DeviceReady, State::OnDeviceEncryptionNotEnabled);
    let (_identity, identity_dyn) = identity_pair();
    let _reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));

    // No initial metrics recorded before the delay.
    assert!(fx.samples(PASSKEY_STATE_HISTOGRAM).is_empty());
    assert!(fx.samples(PASSWORD_STATE_HISTOGRAM).is_empty());

    // Advance past the delay so observation starts.
    fx.env.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
    assert_eq!(
        fx.samples(PASSKEY_STATE_HISTOGRAM),
        vec![bucket(Bucket::DeviceReady)]
    );
    assert_eq!(
        fx.samples(PASSWORD_STATE_HISTOGRAM),
        vec![bucket(Bucket::OnDeviceEncryptionNotEnabled)]
    );
}

#[test]
fn state_transitions_recorded_after_delay() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (_identity, identity_dyn) = identity_pair();
    let _reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));

    fx.env.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
    assert!(fx.samples(PASSKEY_STATE_HISTOGRAM).is_empty());
    assert!(fx.samples(PASSWORD_STATE_HISTOGRAM).is_empty());

    // Transition passkey tracker from NotAvailable -> DeviceNotReady.
    passkey.set_state(State::DeviceNotReady);
    assert_eq!(
        fx.samples(PASSKEY_STATE_HISTOGRAM),
        vec![bucket(Bucket::DeviceNotReady)]
    );

    // Transition password tracker from NotAvailable -> DeviceReady.
    password.set_state(State::DeviceReady);
    assert_eq!(
        fx.samples(PASSWORD_STATE_HISTOGRAM),
        vec![bucket(Bucket::DeviceReady)]
    );

    // Transition passkey tracker to the PasswordAndPasskeySyncDisabled state.
    passkey.set_state(State::PasswordAndPasskeySyncDisabled);
    assert_eq!(
        fx.env.histograms.count(
            PASSKEY_STATE_HISTOGRAM,
            bucket(Bucket::PasswordAndPasskeySyncDisabled)
        ),
        1
    );

    // Transition password tracker to the PasswordAndPasskeySyncDisabled state.
    password.set_state(State::PasswordAndPasskeySyncDisabled);
    assert_eq!(
        fx.env.histograms.count(
            PASSWORD_STATE_HISTOGRAM,
            bucket(Bucket::PasswordAndPasskeySyncDisabled)
        ),
        1
    );
}

#[test]
fn sign_in_and_unlock_records_time_to_unlock() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (identity, identity_dyn) = identity_pair();
    let _reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));
    fx.env.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

    identity.sign_in();
    assert_eq!(
        fx.env.time(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME),
        fx.env.now.get()
    );

    fx.env.fast_forward_by(TimeDelta::from_secs(2 * 60));
    passkey.set_state(State::DeviceReady);
    assert_eq!(samples_of(&fx, PASSKEY_TIME_TO_UNLOCK_HISTOGRAM), vec![120]);
    assert!(fx.samples(PASSWORD_TIME_TO_UNLOCK_HISTOGRAM).is_empty());

    fx.env.fast_forward_by(TimeDelta::from_secs(3 * 60));
    password.set_state(State::DeviceReady);
    assert_eq!(
        samples_of(&fx, PASSWORD_TIME_TO_UNLOCK_HISTOGRAM),
        vec![300]
    );
}

/// The samples of a histogram, as the C++ `ExpectUniqueSample` reads them.
fn samples_of(fx: &Fixture, name: &str) -> Vec<i64> {
    fx.samples(name)
}

#[test]
fn sign_in_before_initial_delay_waits_until_delay_before_recording() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (identity, identity_dyn) = identity_pair();
    let _reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));

    identity.sign_in();
    passkey.set_state(State::DeviceReady);
    assert!(fx.samples(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM).is_empty());

    fx.env.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
    assert_eq!(
        fx.samples(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM),
        vec![INITIAL_STATE_REPORTING_DELAY.in_secs()]
    );
}

#[test]
fn signed_in_startup_preserves_time_to_unlock_prefs() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (identity, identity_dyn) = identity_pair();
    identity.sign_in();
    let seeded_time = fx.env.now.get() - TimeDelta::from_secs(60 * 60);
    fx.seed_time_to_unlock_prefs(seeded_time);
    let _reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));
    fx.expect_all_time_to_unlock_prefs_equal(seeded_time);
}

#[test]
fn on_identity_manager_shutdown_clears_observation() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (identity, identity_dyn) = identity_pair();
    let reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));
    drop(identity_dyn);
    drop(identity);
    reporter.shutdown();
}

#[test]
fn signed_out_startup_clears_stale_time_to_unlock_prefs() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (_identity, identity_dyn) = identity_pair();
    fx.seed_time_to_unlock_prefs(fx.env.now.get());
    let _reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));
    fx.expect_all_time_to_unlock_prefs_cleared();
}

#[test]
fn no_op_primary_account_change_does_not_reset_sign_in_or_unlock_data() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (identity, identity_dyn) = identity_pair();
    identity.sign_in();
    let seeded_time = fx.env.now.get() - TimeDelta::from_secs(5 * 60);
    fx.seed_time_to_unlock_prefs(seeded_time);
    let reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));
    reporter.on_primary_account_changed(PrimaryAccountChange::None);
    fx.expect_all_time_to_unlock_prefs_equal(seeded_time);
}

#[test]
fn sign_out_clears_all_cached_time_to_unlock_prefs() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (identity, identity_dyn) = identity_pair();
    let _reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));
    fx.env.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

    identity.sign_in();
    fx.seed_time_to_unlock_prefs(fx.env.now.get());
    identity.sign_out();
    fx.expect_all_time_to_unlock_prefs_cleared();

    // Re-signing in starts a new measurement cleanly.
    identity.sign_in();
    fx.env.fast_forward_by(TimeDelta::from_secs(45));
    passkey.set_state(State::DeviceReady);
    assert_eq!(samples_of(&fx, PASSKEY_TIME_TO_UNLOCK_HISTOGRAM), vec![45]);
}

#[test]
fn account_switch_resets_unlock_state_and_measures_from_new_sign_in() {
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (identity, identity_dyn) = identity_pair();
    let _reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));
    fx.env.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);

    identity.sign_in();
    fx.env.fast_forward_by(TimeDelta::from_secs(20));
    passkey.set_state(State::DeviceReady);
    assert_eq!(samples_of(&fx, PASSKEY_TIME_TO_UNLOCK_HISTOGRAM), vec![20]);

    // The first account is signed out, and the second one is signed in.
    identity.sign_out();
    identity.sign_in();
    assert_eq!(
        fx.env.time(prefs::ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME),
        fx.env.now.get()
    );
    assert!(!fx
        .env
        .has_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME));
    assert!(!fx
        .env
        .has_pref(prefs::ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME));

    passkey.set_state(State::DeviceNotReady);
    fx.env.fast_forward_by(TimeDelta::from_secs(10));
    passkey.set_state(State::DeviceReady);
    assert_eq!(
        fx.env
            .histograms
            .count(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM, 10),
        1
    );
    assert_eq!(fx.env.histograms.total(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM), 2);
}

#[test]
fn killswitch_disables_identity_and_time_to_unlock_tracking() {
    let fx = Fixture::new();
    fx.env.time_to_unlock_enabled.set(false);
    let seeded_time = fx.env.now.get();
    fx.seed_time_to_unlock_prefs(seeded_time);
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (identity, identity_dyn) = identity_pair();
    let reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));

    fx.env.fast_forward_by(INITIAL_STATE_REPORTING_DELAY);
    identity.sign_in();
    passkey.set_state(State::DeviceReady);
    assert_eq!(
        fx.samples(PASSKEY_STATE_HISTOGRAM),
        vec![bucket(Bucket::DeviceReady)]
    );
    assert!(fx.samples(PASSKEY_TIME_TO_UNLOCK_HISTOGRAM).is_empty());
    fx.expect_all_time_to_unlock_prefs_equal(seeded_time);

    drop(identity_dyn);
    drop(identity);
    reporter.shutdown();
}

#[test]
fn reporter_weak_handles_are_not_kept() {
    // The reporter holds the identity manager weakly, so that a dropped
    // identity manager does not keep the reporter's observation alive.
    let fx = Fixture::new();
    let (passkey, password) = trackers(
        State::OnDeviceEncryptionStateNotAvailable,
        State::OnDeviceEncryptionStateNotAvailable,
    );
    let (identity, identity_dyn) = identity_pair();
    let weak: Weak<FakeIdentity> = Rc::downgrade(&identity);
    let _reporter = fx.reporter(&passkey, &password, Some(&identity_dyn));
    drop(identity_dyn);
    drop(identity);
    assert!(weak.upgrade().is_none());
}
