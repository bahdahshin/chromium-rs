// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the 7 `TEST_F` tests of
//! `components/sync/service/device_statistics_scheduler_unittest.cc`, and of
//! the calendar arithmetic of `NextLocalMidnight()`.
//!
//! The fakes are: `FakeIdentity` for `IdentityTestEnvironment`, `FakeRequest`
//! for `FakeDeviceStatisticsRequest` (its `SimulateSuccess` runs the completion
//! callback), `FakeWallClockTimer` for `base::WallClockTimer`, and a queue of
//! posted tasks for `TaskEnvironment`. `Env::fast_forward_by` runs the posted
//! tasks and the timer in mock time, as `FastForwardBy()` does.
//! The `DeviceStatisticsTracker` is the real one of `components-sync-s15`.
//! The local time zone of the DST test is `Berlin`, which has the EU daylight
//! saving rules. The other tests use UTC.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use components_prefs_s1::persistent_pref_store::PersistentPrefStore;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s1::pref_store::PrefStore;
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s1::{Dict, Value};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_s1::base::features::SYNC_RECORD_DEVICE_STATISTICS_METRICS;
use components_sync_s15::device_statistics_tracker::{IdentityManager, TaskPoster};
use components_sync_s3::service::device_statistics_request::{
    DeviceStatisticsRequest, DeviceStatisticsRequestState,
};
use google_apis_common_s1::time_util::{
    explode, from_exploded, Exploded, LocalTimeZone, UtcLocalTimeZone,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use third_party_api::crypto::SecureRandom;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::*;

/// A user pref store that keeps its values in memory, so reads and writes
/// are synchronous.
#[derive(Default)]
struct MemoryPrefStore {
    values: RefCell<Dict>,
}

impl PrefStore for MemoryPrefStore {
    fn get_value(&self, key: &str) -> Option<Value> {
        self.values.borrow().get(key).cloned()
    }
    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, _flags: u32) {
        self.values.borrow_mut().insert(key.to_string(), value);
    }
    fn remove_value(&self, key: &str, _flags: u32) {
        self.values.borrow_mut().remove(key);
    }
    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match self.values.borrow_mut().get_mut(key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }
    fn report_value_changed(&self, _key: &str, _flags: u32) {}
    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        self.values.borrow_mut().insert(key.to_string(), value);
    }
    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        self.values
            .borrow_mut()
            .retain(|key, _| !key.starts_with(prefix));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }
    fn get_read_error(&self) -> components_prefs_s1::persistent_pref_store::PrefReadError {
        components_prefs_s1::persistent_pref_store::PrefReadError::None
    }
    fn read_prefs(&self) -> components_prefs_s1::persistent_pref_store::PrefReadError {
        components_prefs_s1::persistent_pref_store::PrefReadError::None
    }
    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }
    fn schedule_pending_lossy_writes(&self) {}
    fn on_store_deletion_from_disk(&self) {}
    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

const LAST_ATTEMPTED: &str = "sync.device_statistics_timestamp";

fn start_time() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_days(20) + TimeDelta::from_hours(2)
}

fn account(name: &str) -> CoreAccountInfo {
    let gaia = GaiaId::new(format!("gaia_{name}"));
    CoreAccountInfo {
        account_id: CoreAccountId::from_gaia_id(&gaia),
        gaia,
        email: format!("{name}@example.com"),
        is_under_advanced_protection: false,
    }
}

/// `SecureRandom` that always draws zero, so that the jitter is zero.
struct ZeroRandom;

impl SecureRandom for ZeroRandom {
    fn fill(&self, out: &mut [u8]) {
        out.fill(0);
    }
}

/// The local time zone of the DST test: Central European Time, with the EU
/// summer time from the last Sunday of March to the last Sunday of October,
/// both at 01:00 UTC.
struct Berlin;

fn last_sunday_at_one_utc(year: i32, month: i32) -> Time {
    let last_day = Exploded {
        year,
        month,
        day_of_week: 0,
        day_of_month: days_in_month(year, month),
        hour: 1,
        minute: 0,
        second: 0,
        millisecond: 0,
    };
    let last = from_exploded(&last_day, None).expect("a valid date");
    let weekday = explode(last, None).day_of_week;
    last - TimeDelta::from_days(i64::from(weekday))
}

impl LocalTimeZone for Berlin {
    fn offset_at_utc(&self, utc: Time) -> TimeDelta {
        let year = explode(utc, None).year;
        let summer_start = last_sunday_at_one_utc(year, 3);
        let summer_end = last_sunday_at_one_utc(year, 10);
        if utc >= summer_start && utc < summer_end {
            TimeDelta::from_hours(2)
        } else {
            TimeDelta::from_hours(1)
        }
    }
}

/// `base::Time::LocalMidnight()` in `zone`.
fn local_midnight(time: Time, zone: &dyn LocalTimeZone) -> Time {
    let mut exploded = explode(time, Some(zone));
    exploded.hour = 0;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    from_exploded(&exploded, Some(zone)).expect("a valid date")
}

/// `FakeDeviceStatisticsRequest`: its state and its completion callback.
struct RequestShared {
    state: Cell<DeviceStatisticsRequestState>,
    callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl RequestShared {
    /// `SimulateSuccess({})`: no results, and the callback runs.
    fn simulate_success(&self) {
        self.state.set(DeviceStatisticsRequestState::Complete);
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

struct FakeRequest(Rc<RequestShared>);

impl DeviceStatisticsRequest for FakeRequest {
    fn start(&mut self, callback: Box<dyn FnOnce()>) {
        assert_eq!(self.0.state.get(), DeviceStatisticsRequestState::NotStarted);
        self.0.state.set(DeviceStatisticsRequestState::InProgress);
        *self.0.callback.borrow_mut() = Some(callback);
    }

    fn get_state(&self) -> DeviceStatisticsRequestState {
        self.0.state.get()
    }

    fn get_results(&self) -> &[SyncEntity] {
        &[]
    }
}

/// `fake_requests_`: the requests by account, as `emplace` keeps the first.
type FakeRequests = Rc<RefCell<BTreeMap<GaiaId, Weak<RequestShared>>>>;

struct TestDelegate {
    requests: FakeRequests,
}

impl DeviceStatisticsDelegate for TestDelegate {
    fn is_device_statistics_metric_reporting_enabled(&self) -> bool {
        true
    }

    fn create_device_statistics_request(
        &self,
        account: &CoreAccountInfo,
        _sync_server_url: &GURL,
    ) -> Box<dyn DeviceStatisticsRequest> {
        let shared = Rc::new(RequestShared {
            state: Cell::new(DeviceStatisticsRequestState::NotStarted),
            callback: RefCell::new(None),
        });
        self.requests
            .borrow_mut()
            .entry(account.gaia.clone())
            .or_insert_with(|| Rc::downgrade(&shared));
        Box::new(FakeRequest(shared))
    }

    fn get_current_device_cache_guids_for_device_statistics(&self) -> BTreeSet<String> {
        BTreeSet::from(["test_guid".to_string()])
    }
}

/// `IdentityTestEnvironment`: the primary account and the accounts with refresh
/// tokens, which can be reset to "not loaded yet" and reloaded from disk.
struct FakeIdentity {
    primary: RefCell<Option<CoreAccountInfo>>,
    tokens_loaded: Cell<bool>,
    token_accounts: RefCell<Vec<CoreAccountInfo>>,
    accounts_on_disk: RefCell<Vec<CoreAccountInfo>>,
}

impl FakeIdentity {
    fn new() -> Self {
        Self {
            primary: RefCell::new(None),
            tokens_loaded: Cell::new(true),
            token_accounts: RefCell::new(Vec::new()),
            accounts_on_disk: RefCell::new(Vec::new()),
        }
    }

    /// `MakePrimaryAccountAvailable(email, kSignin)`.
    fn make_primary_account_available(&self, name: &str) -> CoreAccountInfo {
        let info = self.make_account_available(name);
        *self.primary.borrow_mut() = Some(info.clone());
        info
    }

    /// `MakeAccountAvailable(email)`.
    fn make_account_available(&self, name: &str) -> CoreAccountInfo {
        let info = account(name);
        self.token_accounts.borrow_mut().push(info.clone());
        info
    }

    /// `ResetToAccountsNotYetLoadedFromDiskState()`.
    fn reset_to_accounts_not_yet_loaded(&self) {
        *self.accounts_on_disk.borrow_mut() =
            std::mem::take(&mut *self.token_accounts.borrow_mut());
        self.tokens_loaded.set(false);
    }

    /// `ReloadAccountsFromDisk()`.
    fn reload_accounts_from_disk(&self) {
        *self.token_accounts.borrow_mut() = self.accounts_on_disk.borrow().clone();
    }

    /// `WaitForRefreshTokensLoaded()`.
    fn wait_for_refresh_tokens_loaded(&self) {
        self.tokens_loaded.set(true);
    }
}

impl IdentityManager for FakeIdentity {
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo {
        assert_eq!(consent_level, ConsentLevel::Signin);
        self.primary
            .borrow()
            .clone()
            .expect("the test has a primary account")
    }

    fn are_refresh_tokens_loaded(&self) -> bool {
        self.tokens_loaded.get()
    }

    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
        self.token_accounts.borrow().clone()
    }
}

/// `WallClockTimer`: one pending task at a wall clock time.
/// A task that the wall clock timer runs at the given time.
type PendingWallClockTask = (Time, Box<dyn FnOnce()>);

#[derive(Default)]
struct FakeWallClockTimer {
    pending: RefCell<Option<PendingWallClockTask>>,
}

impl FakeWallClockTimer {
    fn due(&self) -> Option<Time> {
        self.pending.borrow().as_ref().map(|(at, _)| *at)
    }

    fn take(&self) -> Option<(Time, Box<dyn FnOnce()>)> {
        self.pending.borrow_mut().take()
    }
}

impl WallClockTimer for FakeWallClockTimer {
    fn start(&self, at: Time, task: Box<dyn FnOnce()>) {
        *self.pending.borrow_mut() = Some((at, task));
    }

    fn is_running(&self) -> bool {
        self.pending.borrow().is_some()
    }

    fn stop(&self) {
        *self.pending.borrow_mut() = None;
    }
}

#[derive(Default)]
struct PostedTasks {
    tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

impl TaskPoster for PostedTasks {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back(task);
    }
}

/// The fixture of the C++ test class.
struct Env {
    clock: TestClock,
    posted: Rc<PostedTasks>,
    timer: Rc<FakeWallClockTimer>,
    identity: Rc<FakeIdentity>,
    pref_service: Rc<PrefService>,
    requests: FakeRequests,
    delegate: Rc<TestDelegate>,
    features: FeatureList,
    zone: Rc<dyn LocalTimeZone>,
}

impl Env {
    fn new() -> Self {
        Self::with_zone(Rc::new(UtcLocalTimeZone))
    }

    fn with_zone(zone: Rc<dyn LocalTimeZone>) -> Self {
        let clock = TestClock::default();
        clock.set_now(start_time());
        let registry = Rc::new(PrefRegistry::new());
        // `RegisterProfilePrefs`, as a registry of the prefs service.
        registry.register_preference(
            LAST_ATTEMPTED,
            Value::String("0".to_string()),
            0,
            RegisteredPrefType::Time,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        let requests: FakeRequests = Rc::new(RefCell::new(BTreeMap::new()));
        Self {
            clock,
            posted: Rc::new(PostedTasks::default()),
            timer: Rc::new(FakeWallClockTimer::default()),
            identity: Rc::new(FakeIdentity::new()),
            pref_service: factory.create(registry),
            requests: requests.clone(),
            delegate: Rc::new(TestDelegate { requests }),
            features: FeatureList::default(),
            zone,
        }
    }

    /// The `DeviceStatisticsScheduler` of the C++ test. The test keeps the
    /// returned `Rc` alive, as the C++ test keeps the scheduler on its stack.
    fn scheduler(&self) -> Rc<DeviceStatisticsScheduler> {
        let deps = SchedulerDeps {
            pref_service: self.pref_service.clone(),
            identity_manager: self.identity.clone(),
            clock: Rc::new(self.clock.clone()),
            task_poster: self.posted.clone(),
            random: Rc::new(ZeroRandom),
            next_run_timer: self.timer.clone(),
            features: Rc::new(self.features.clone()),
            local_time_zone: self.zone.clone(),
        };
        DeviceStatisticsScheduler::new(self.delegate.clone(), deps, &gurl("https://example.com/"))
    }

    fn now(&self) -> Time {
        self.clock.now()
    }

    /// `FastForwardBy()`: runs the posted tasks and the due timer in mock time.
    fn fast_forward_by(&self, delta: TimeDelta) {
        let target = self.now() + delta;
        loop {
            let task = self.posted.tasks.borrow_mut().pop_front();
            if let Some(task) = task {
                task();
                continue;
            }
            match self.timer.due() {
                Some(due) if due <= target => {
                    let Some((at, task)) = self.timer.take() else {
                        break;
                    };
                    self.clock.set_now(at.max(self.now()));
                    task();
                }
                _ => break,
            }
        }
        self.clock.set_now(target);
    }

    fn set_pref(&self, time: Time) {
        self.pref_service.set_time(LAST_ATTEMPTED, time);
    }

    fn sent_requests(&self) -> usize {
        self.requests.borrow().len()
    }

    /// `fake_requests_[gaia]->SimulateSuccess({})`.
    fn simulate_success(&self, gaia_id: &GaiaId) {
        let shared = self
            .requests
            .borrow()
            .get(gaia_id)
            .and_then(Weak::upgrade)
            .expect("a request for the account");
        shared.simulate_success();
    }

    fn clear_requests(&self) {
        self.requests.borrow_mut().clear();
    }
}

#[test]
fn does_not_start_tracker_if_feature_is_disabled() {
    let mut env = Env::new();
    env.features
        .set_enabled(&SYNC_RECORD_DEVICE_STATISTICS_METRICS, false);
    env.identity.make_primary_account_available("primary");
    env.identity.make_account_available("secondary");

    let _scheduler = env.scheduler();

    // Give the scheduler a chance to start the tracker.
    env.fast_forward_by(STARTUP_DELAY);

    assert_eq!(env.sent_requests(), 0);
}

#[test]
fn does_not_start_tracker_if_pref_is_recent() {
    let env = Env::new();
    env.identity.make_primary_account_available("primary");
    env.identity.make_account_available("secondary");

    env.set_pref(env.now());

    let _scheduler = env.scheduler();

    // Give the scheduler a chance to start the tracker.
    env.fast_forward_by(STARTUP_DELAY);

    assert_eq!(env.sent_requests(), 0);
}

#[test]
fn starts_tracker_if_pref_is_unset() {
    let env = Env::new();
    env.identity.make_primary_account_available("test");
    env.identity.make_account_available("secondary");

    assert!(!env.pref_service.has_pref_path(LAST_ATTEMPTED));

    let _scheduler = env.scheduler();

    // Give the scheduler a chance to start the tracker.
    env.fast_forward_by(STARTUP_DELAY);

    assert_eq!(env.sent_requests(), 2);
}

#[test]
fn starts_tracker_if_pref_is_old() {
    let env = Env::new();
    env.identity.make_primary_account_available("test");
    env.identity.make_account_available("secondary");

    env.set_pref(env.now() - TimeDelta::from_hours(25));

    let _scheduler = env.scheduler();

    // Give the scheduler a chance to start the tracker.
    env.fast_forward_by(STARTUP_DELAY);

    assert_eq!(env.sent_requests(), 2);
}

#[test]
fn waits_for_refresh_tokens_loaded() {
    let env = Env::new();
    env.identity.make_primary_account_available("test");
    env.identity.make_account_available("secondary");

    env.set_pref(env.now() - TimeDelta::from_hours(25));

    // At the time the DeviceStatisticsScheduler is created, the refresh tokens
    // haven't been loaded yet.
    env.identity.reset_to_accounts_not_yet_loaded();

    let scheduler = env.scheduler();

    // Give the scheduler a chance to start the tracker.
    env.fast_forward_by(STARTUP_DELAY);

    // Since the refresh tokens aren't loaded, no requests should've been sent
    // yet.
    assert_eq!(env.sent_requests(), 0);

    // Once the refresh tokens are loaded, requests should be sent immediately (in
    // a posted task).
    env.identity.reload_accounts_from_disk();
    env.identity.wait_for_refresh_tokens_loaded();
    scheduler.on_refresh_tokens_loaded();
    env.fast_forward_by(TimeDelta::from_millis(1));

    assert_eq!(env.sent_requests(), 2);
}

#[test]
fn starts_tracker_periodically() {
    let env = Env::new();
    let primary = env.identity.make_primary_account_available("test").gaia;

    // Fast-forward to 13:00 (on the following day, to ensure the time is moving
    // forward).
    let start = local_midnight(env.now(), env.zone.as_ref()) + TimeDelta::from_hours(24 + 13);
    env.fast_forward_by(start - env.now());

    env.set_pref(env.now() - TimeDelta::from_hours(25));

    let _scheduler = env.scheduler();

    // Since the last metrics emission was on the previous day, the new run should
    // start as soon as the startup delay passes.
    env.fast_forward_by(STARTUP_DELAY);

    assert_eq!(env.sent_requests(), 1);
    env.simulate_success(&primary);
    env.clear_requests();

    // The periodic recording triggers once per day (after midnight + up to 1h
    // jitter, and at least 12h after the previous run). The original recording
    // happened at 13:00:30, so 24 hours later another recording should've been
    // started.
    env.fast_forward_by(TimeDelta::from_hours(24));

    assert_eq!(env.sent_requests(), 1);
    env.simulate_success(&primary);
    env.clear_requests();

    // Another 10 hours later, it'll be 23:00:30 - not recording time yet.
    env.fast_forward_by(TimeDelta::from_hours(10));

    assert_eq!(env.sent_requests(), 0);

    // By 13:00:30 on the next day, recording should've started again.
    env.fast_forward_by(TimeDelta::from_hours(14));
    assert_eq!(env.sent_requests(), 1);
}

#[test]
fn does_not_loop_on_dst_fall_back_day() {
    let env = Env::with_zone(Rc::new(Berlin));
    let primary = env.identity.make_primary_account_available("test").gaia;

    // Advance to 2026-10-25 00:30 local time (EU DST fall-back day, which is
    // 25 hours long).
    let start = from_exploded(
        &Exploded {
            year: 2026,
            month: 10,
            day_of_week: 0,
            day_of_month: 25,
            hour: 0,
            minute: 30,
            second: 0,
            millisecond: 0,
        },
        Some(env.zone.as_ref()),
    )
    .expect("a valid date");
    assert!(start > env.now());
    env.fast_forward_by(start - env.now());

    // Sanity check: on a 25-hour DST fall-back day at 00:30, adding 24 hours
    // lands at 23:30 on the same calendar day.
    assert_eq!(
        local_midnight(env.now() + TimeDelta::from_days(1), env.zone.as_ref()),
        local_midnight(env.now(), env.zone.as_ref())
    );

    env.set_pref(env.now() - TimeDelta::from_days(2));

    let _scheduler = env.scheduler();

    // Since the last metrics emission was on a previous day, the new run should
    // start as soon as the startup delay passes (at 00:30:30).
    env.fast_forward_by(STARTUP_DELAY);

    assert_eq!(env.sent_requests(), 1);
    env.simulate_success(&primary);
    env.clear_requests();

    // Another recording should NOT be triggered immediately or during the rest of
    // the 25-hour fall-back day (24 hours later is 23:30:30 on the same day;
    // regression test for b/577528519).
    env.fast_forward_by(TimeDelta::from_hours(24));
    assert_eq!(env.sent_requests(), 0);

    // By 01:30:30 on the following day (after midnight + up to 1 hour of jitter),
    // recording should have started again.
    env.fast_forward_by(TimeDelta::from_hours(2));
    assert_eq!(env.sent_requests(), 1);
}

#[test]
fn next_local_midnight_rolls_over_month_and_year_ends() {
    let utc = UtcLocalTimeZone;
    let at = |year, month, day| {
        from_exploded(
            &Exploded {
                year,
                month,
                day_of_week: 0,
                day_of_month: day,
                hour: 12,
                minute: 0,
                second: 0,
                millisecond: 0,
            },
            None,
        )
        .expect("a valid date")
    };
    let midnight = |year, month, day| {
        from_exploded(
            &Exploded {
                year,
                month,
                day_of_week: 0,
                day_of_month: day,
                hour: 0,
                minute: 0,
                second: 0,
                millisecond: 0,
            },
            None,
        )
        .expect("a valid date")
    };

    assert_eq!(
        next_local_midnight(at(2026, 1, 31), Some(&utc)),
        midnight(2026, 2, 1)
    );
    assert_eq!(
        next_local_midnight(at(2026, 12, 31), Some(&utc)),
        midnight(2027, 1, 1)
    );
    assert_eq!(
        next_local_midnight(at(2026, 2, 28), Some(&utc)),
        midnight(2026, 3, 1)
    );
    assert_eq!(
        next_local_midnight(at(2028, 2, 28), Some(&utc)),
        midnight(2028, 2, 29)
    );
    assert_eq!(
        next_local_midnight(at(2028, 2, 29), Some(&utc)),
        midnight(2028, 3, 1)
    );
}
