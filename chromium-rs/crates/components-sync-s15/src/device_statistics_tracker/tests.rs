// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/sync/service/device_statistics_tracker_unittest.cc`.
//! The C++ fixture uses `IdentityTestEnvironment`, `FakeDeviceStatisticsRequest`
//! and `HistogramTester`. Here they are fakes that live in this module:
//! [`FakeIdentity`], [`FakeDeviceStatisticsRequest`] and
//! [`chromium_base::metrics::Histograms`]. The clock is a
//! [`chromium_base::time::TestClock`], and the posted callbacks run when the
//! test calls [`TaskQueue::run_until_idle`], as `TestFuture::Wait` does.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_proto::components::sync::protocol::device_info_specifics::{
    ChromeVersionInfo, DeviceInfoSpecifics, DeviceInfoSpecifics_ClientVersionInfoOneof,
    InvalidationSpecificFields,
};
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_DeviceFormFactor, SyncEnums_OsType,
};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_s1::base::time::time_to_proto_time;
use components_sync_s3::service::device_statistics_request::{
    DeviceStatisticsRequest, DeviceStatisticsRequestState,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use third_party_api::crypto::SecureRandom;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

use super::*;

const THIS_DEVICE_CACHE_GUID: &str = "this_device_guid";

/// `kHistoryDeleteDirectiveFieldNumber` of `sync_pb::EntitySpecifics`.
const HISTORY_DELETE_DIRECTIVE_FIELD_NUMBER: i32 = 150251;

/// `GetLocalOsType()` on Linux.
const LOCAL_OS_TYPE: SyncEnums_OsType = SyncEnums_OsType::OS_TYPE_LINUX;

/// `GetOtherOsType()` on Linux.
const OTHER_OS_TYPE: SyncEnums_OsType = SyncEnums_OsType::OS_TYPE_MAC;

/// The build of the tests: Linux, as `LOCAL_OS_TYPE` assumes.
const LOCAL_BUILD: LocalBuild = LocalBuild::Linux;

/// Gives each byte a value that is different from the previous one.
#[derive(Default)]
struct CountingRandom {
    next: Cell<u8>,
}

impl SecureRandom for CountingRandom {
    fn fill(&self, out: &mut [u8]) {
        for byte in out {
            let value = self.next.get();
            *byte = value;
            self.next.set(value.wrapping_add(1));
        }
    }
}

/// An account of the fake identity manager.
fn account_info(email: &str) -> CoreAccountInfo {
    let gaia = GaiaId::new(format!("gaia_{email}"));
    CoreAccountInfo {
        account_id: CoreAccountId::from_gaia_id(&gaia),
        gaia,
        email: email.to_owned(),
        is_under_advanced_protection: false,
    }
}

/// The part of `signin::IdentityManager` that the tracker uses, with the
/// accounts that `IdentityTestEnvironment` creates.
#[derive(Default)]
struct FakeIdentity {
    state: RefCell<FakeIdentityState>,
}

#[derive(Default)]
struct FakeIdentityState {
    primary: Option<CoreAccountInfo>,
    accounts: Vec<CoreAccountInfo>,
}

impl FakeIdentity {
    /// `MakePrimaryAccountAvailable`.
    fn make_primary_account_available(&self, email: &str) -> CoreAccountInfo {
        let info = account_info(email);
        let mut state = self.state.borrow_mut();
        state.primary = Some(info.clone());
        state.accounts.push(info.clone());
        info
    }

    /// `MakeAccountAvailable`.
    fn make_account_available(&self, email: &str) -> CoreAccountInfo {
        let info = account_info(email);
        self.state.borrow_mut().accounts.push(info.clone());
        info
    }

    /// `ClearPrimaryAccount`.
    fn clear_primary_account(&self) {
        self.state.borrow_mut().primary = None;
    }
}

impl IdentityManager for FakeIdentity {
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo {
        assert_eq!(consent_level, ConsentLevel::Signin);
        self.state.borrow().primary.clone().unwrap_or_default()
    }

    fn are_refresh_tokens_loaded(&self) -> bool {
        true
    }

    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
        self.state.borrow().accounts.clone()
    }
}

/// The callback that the tracker gave to a fake request, shared with the test.
type RequestCallbackSlot = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

/// The shared state of one fake request. The test keeps a handle, and the
/// tracker owns the request, which has clones of the same cells.
#[derive(Clone)]
struct FakeRequestHandle {
    state: Rc<Cell<DeviceStatisticsRequestState>>,
    results: Rc<OnceCell<Vec<SyncEntity>>>,
    callback: RequestCallbackSlot,
}

impl FakeRequestHandle {
    fn new() -> Self {
        Self {
            state: Rc::new(Cell::new(DeviceStatisticsRequestState::NotStarted)),
            results: Rc::new(OnceCell::new()),
            callback: Rc::new(RefCell::new(None)),
        }
    }

    /// `FakeDeviceStatisticsRequest::SimulateSuccess`.
    fn simulate_success(&self, results: Vec<SyncEntity>) {
        assert_eq!(self.state.get(), DeviceStatisticsRequestState::InProgress);
        self.state.set(DeviceStatisticsRequestState::Complete);
        assert!(self.results.set(results).is_ok());
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// `FakeDeviceStatisticsRequest::SimulateFailure`.
    fn simulate_failure(&self) {
        assert_eq!(self.state.get(), DeviceStatisticsRequestState::InProgress);
        self.state.set(DeviceStatisticsRequestState::Failed);
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// `FakeDeviceStatisticsRequest`.
struct FakeDeviceStatisticsRequest {
    handle: FakeRequestHandle,
}

impl DeviceStatisticsRequest for FakeDeviceStatisticsRequest {
    fn start(&mut self, callback: Box<dyn FnOnce()>) {
        assert_eq!(
            self.handle.state.get(),
            DeviceStatisticsRequestState::NotStarted
        );
        self.handle
            .state
            .set(DeviceStatisticsRequestState::InProgress);
        *self.handle.callback.borrow_mut() = Some(callback);
    }

    fn get_state(&self) -> DeviceStatisticsRequestState {
        self.handle.state.get()
    }

    fn get_results(&self) -> &[SyncEntity] {
        assert_eq!(
            self.handle.state.get(),
            DeviceStatisticsRequestState::Complete
        );
        match self.handle.results.get() {
            Some(results) => results.as_slice(),
            None => &[],
        }
    }
}

/// The default form factor of an OS, as `GetDefaultFormFactor` gives it.
fn default_form_factor(os_type: SyncEnums_OsType) -> SyncEnums_DeviceFormFactor {
    match os_type {
        SyncEnums_OsType::OS_TYPE_WINDOWS
        | SyncEnums_OsType::OS_TYPE_MAC
        | SyncEnums_OsType::OS_TYPE_LINUX
        | SyncEnums_OsType::OS_TYPE_CHROME_OS_ASH => {
            SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP
        }
        SyncEnums_OsType::OS_TYPE_ANDROID | SyncEnums_OsType::OS_TYPE_IOS => {
            SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE
        }
        _ => SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_UNSPECIFIED,
    }
}

/// `CreateDeviceInfo` with the times of the C++ fixture: created 7 days ago,
/// last modified and last used 1 day ago.
fn create_device_info(
    clock: &TestClock,
    cache_guid: &str,
    os_type: SyncEnums_OsType,
    history_opt_in: bool,
    form_factor: Option<SyncEnums_DeviceFormFactor>,
) -> SyncEntity {
    let now = clock.now();

    let mut device = DeviceInfoSpecifics {
        cache_guid: Some(cache_guid.to_owned()),
        os_type: Some(os_type),
        device_form_factor: Some(form_factor.unwrap_or_else(|| default_form_factor(os_type))),
        ..Default::default()
    };
    if history_opt_in {
        device.invalidation_fields = Some(InvalidationSpecificFields {
            interested_data_type_ids: vec![HISTORY_DELETE_DIRECTIVE_FIELD_NUMBER],
            ..Default::default()
        });
    }
    device.client_version_info = Some(
        DeviceInfoSpecifics_ClientVersionInfoOneof::ChromeVersionInfo(ChromeVersionInfo::default()),
    );
    device.last_updated_timestamp = Some(time_to_proto_time(now - TimeDelta::from_days(1)));

    SyncEntity {
        ctime: Some(time_to_proto_time(now - TimeDelta::from_days(7))),
        mtime: Some(time_to_proto_time(now - TimeDelta::from_days(1))),
        specifics: Some(EntitySpecifics {
            specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::DeviceInfo(device)),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `CreateDeviceInfos`: the cache GUID of entity `i` is `test_guid_<i>`.
fn create_device_infos(
    clock: &TestClock,
    platforms: &[SyncEnums_OsType],
    history_opt_ins: &[bool],
) -> Vec<SyncEntity> {
    assert_eq!(platforms.len(), history_opt_ins.len());
    platforms
        .iter()
        .zip(history_opt_ins)
        .enumerate()
        .map(|(index, (&platform, &opt_in))| {
            create_device_info(clock, &format!("test_guid_{index}"), platform, opt_in, None)
        })
        .collect()
}

/// `CreateDeviceInfosWithPlatforms`: no history opt-in.
fn create_device_infos_with_platforms(
    clock: &TestClock,
    platforms: &[SyncEnums_OsType],
) -> Vec<SyncEntity> {
    let opt_ins = vec![false; platforms.len()];
    create_device_infos(clock, platforms, &opt_ins)
}

/// `CreateDeviceInfosWithHistoryOptIns`: all devices are of the other OS.
fn create_device_infos_with_history_opt_ins(
    clock: &TestClock,
    history_opt_ins: &[bool],
) -> Vec<SyncEntity> {
    let platforms = vec![OTHER_OS_TYPE; history_opt_ins.len()];
    create_device_infos(clock, &platforms, history_opt_ins)
}

/// Sets `ctime` and `mtime` of `entity` to `ctime_days` and `mtime_days` ago.
fn set_times_days_ago(
    clock: &TestClock,
    entity: &mut SyncEntity,
    ctime_days: i64,
    mtime_days: i64,
) {
    let now = clock.now();
    entity.ctime = Some(time_to_proto_time(now - TimeDelta::from_days(ctime_days)));
    entity.mtime = Some(time_to_proto_time(now - TimeDelta::from_days(mtime_days)));
}

/// Sets `sync_user_agent` of the device info of `entity`.
fn set_sync_user_agent(entity: &mut SyncEntity, sync_user_agent: &str) {
    if let Some(EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::DeviceInfo(device)),
        ..
    }) = entity.specifics.as_mut()
    {
        device.sync_user_agent = Some(sync_user_agent.to_owned());
    }
}

/// `ExpectUniqueSample` with one expected bucket.
fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
    assert_eq!(histograms.samples(name), vec![sample], "histogram {name}");
}

/// `ExpectTotalCount`.
fn expect_total_count(histograms: &Histograms, name: &str, expected: usize) {
    assert_eq!(histograms.total(name), expected, "histogram {name}");
}

/// `ExpectBucketCount`.
fn expect_bucket_count(histograms: &Histograms, name: &str, sample: i64, expected: usize) {
    assert_eq!(histograms.count(name, sample), expected, "histogram {name}");
}

/// The test fixture: `DeviceStatisticsTrackerTest`.
struct Fixture {
    clock: TestClock,
    identity: Rc<FakeIdentity>,
    tasks: Rc<TaskQueue>,
    requests: Rc<RefCell<BTreeMap<GaiaId, FakeRequestHandle>>>,
}

impl Fixture {
    fn new() -> Self {
        // The clock starts well after the epoch, so that the device times
        // (7 days before now) are positive.
        let clock = TestClock::default();
        clock.set_now(Time::UNIX_EPOCH + TimeDelta::from_days(400));
        Self {
            clock,
            identity: Rc::new(FakeIdentity::default()),
            tasks: Rc::new(TaskQueue::default()),
            requests: Rc::new(RefCell::new(BTreeMap::new())),
        }
    }

    /// `CreateRequestFactory`.
    fn request_factory(&self) -> RequestFactory {
        let requests = Rc::clone(&self.requests);
        Rc::new(
            move |account: &CoreAccountInfo, _url: &GURL| -> Box<dyn DeviceStatisticsRequest> {
                let handle = FakeRequestHandle::new();
                requests
                    .borrow_mut()
                    .insert(account.gaia.clone(), handle.clone());
                Box::new(FakeDeviceStatisticsRequest { handle })
            },
        )
    }

    /// A tracker with the sync server URL of the fixture.
    fn tracker(&self, cache_guids: &[&str]) -> DeviceStatisticsTracker {
        let current_device_cache_guids: BTreeSet<String> =
            cache_guids.iter().map(|guid| (*guid).to_owned()).collect();
        DeviceStatisticsTracker::new(
            TrackerDeps {
                identity_manager: self.identity.clone(),
                clock: Rc::new(self.clock.clone()),
                task_poster: self.tasks.clone(),
                random: Rc::new(CountingRandom::default()),
                local_build: LOCAL_BUILD,
            },
            gurl("https://example.com/"),
            self.request_factory(),
            current_device_cache_guids,
        )
    }

    /// `tracker.Start(future.GetCallback())`. The returned flag is set when the
    /// callback runs.
    fn start(&self, tracker: &DeviceStatisticsTracker) -> Rc<Cell<bool>> {
        let done = Rc::new(Cell::new(false));
        let flag = Rc::clone(&done);
        tracker.start(
            &Url::default(),
            Box::new(move || {
                flag.set(true);
            }),
        );
        done
    }

    /// `EXPECT_TRUE(future.Wait())`: runs the posted tasks and checks that the
    /// callback has run.
    fn wait(&self, done: &Cell<bool>) {
        self.tasks.run_until_idle();
        assert!(done.get(), "the callback did not run");
    }

    /// `fake_requests_.size()`.
    fn request_count(&self) -> usize {
        self.requests.borrow().len()
    }

    /// `fake_requests_[account.GetGaiaId()]`.
    fn request(&self, account: &CoreAccountInfo) -> FakeRequestHandle {
        match self.requests.borrow().get(&account.gaia) {
            Some(handle) => handle.clone(),
            None => panic!("no request for {}", account.email),
        }
    }
}

#[test]
fn records_outcome_when_no_accounts() {
    let f = Fixture::new();
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 0);
    f.wait(&done);

    expect_total_count(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 0);
    expect_total_count(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        0,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::NoAccounts as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall3",
        AccountsHaveOtherDevicesSummary::NoAccounts as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::SignedOut as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness3",
        MultiDeviceReadiness::SignedOut as i64,
    );
}

#[test]
fn records_outcome_when_primary_succeeds_and_secondary_fails() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);
    f.request(&primary).simulate_success(vec![]);
    f.request(&secondary).simulate_failure();
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 2);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::PrimarySucceededButNonPrimaryFailed as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryNo as i64,
    );
}

#[test]
fn records_no_outcome_when_primary_fails_and_secondary_succeeds() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);
    f.request(&primary).simulate_failure();
    f.request(&secondary).simulate_success(vec![]);
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 2);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::PrimaryFailedButNonPrimarySucceeded as i64,
    );
    expect_total_count(&histograms, "Sync.DeviceStatistics.Outcome.Overall2", 0);
    expect_total_count(&histograms, "Sync.DeviceStatistics.Outcome.Overall3", 0);
}

#[test]
fn records_no_outcome_when_all_requests_fail() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);
    f.request(&primary).simulate_failure();
    f.request(&secondary).simulate_failure();
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 2);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::AllFailed as i64,
    );
    expect_total_count(&histograms, "Sync.DeviceStatistics.Outcome.Overall2", 0);
    expect_total_count(&histograms, "Sync.DeviceStatistics.Outcome.Overall3", 0);
}

// On ChromeOS, the primary account cannot change.
#[test]
fn records_no_outcome_when_primary_account_changes() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);

    f.identity.clear_primary_account();
    f.identity
        .make_primary_account_available("another@example.com");

    f.request(&primary).simulate_success(vec![]);
    f.request(&secondary).simulate_success(vec![]);
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 2);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::PrimaryAccountChangedOrRemoved as i64,
    );
    expect_total_count(&histograms, "Sync.DeviceStatistics.Outcome.Overall2", 0);
    expect_total_count(&histograms, "Sync.DeviceStatistics.Outcome.Overall3", 0);
}

#[test]
fn records_outcome_when_primary_has_other_devices() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 1);
    f.request(&primary)
        .simulate_success(create_device_infos_with_platforms(
            &f.clock,
            &[SyncEnums_OsType::OS_TYPE_WINDOWS],
        ));
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 1);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::AllSucceeded as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryYesNonPrimaryNa as i64,
    );
}

#[test]
fn records_outcome_when_primary_has_no_other_devices() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 1);
    f.request(&primary).simulate_success(vec![]);
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 1);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::AllSucceeded as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryNa as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall3",
        AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryNa as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::SingleDevice as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness3",
        MultiDeviceReadiness::SingleDevice as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiPlatformReadiness2",
        MultiPlatformReadiness::SinglePlatform as i64,
    );
}

#[test]
fn records_outcome_when_both_primary_and_secondary_have_other_devices() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);
    f.request(&primary)
        .simulate_success(create_device_infos_with_platforms(
            &f.clock,
            &[SyncEnums_OsType::OS_TYPE_WINDOWS],
        ));
    f.request(&secondary)
        .simulate_success(create_device_infos_with_platforms(
            &f.clock,
            &[SyncEnums_OsType::OS_TYPE_MAC],
        ));
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 2);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::AllSucceeded as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryYesNonPrimaryYes as i64,
    );
}

#[test]
fn records_outcome_when_only_primary_has_other_devices() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);
    f.request(&primary)
        .simulate_success(create_device_infos_with_platforms(
            &f.clock,
            &[SyncEnums_OsType::OS_TYPE_WINDOWS],
        ));
    f.request(&secondary).simulate_success(vec![]);
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 2);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::AllSucceeded as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryYesNonPrimaryNo as i64,
    );
}

#[test]
fn records_outcome_when_only_secondary_has_other_devices() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);
    f.request(&primary).simulate_success(vec![]);
    f.request(&secondary)
        .simulate_success(create_device_infos_with_platforms(
            &f.clock,
            &[SyncEnums_OsType::OS_TYPE_MAC],
        ));
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 2);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::AllSucceeded as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryYes as i64,
    );
}

#[test]
fn records_outcome_when_nobody_has_other_devices() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);
    f.request(&primary).simulate_success(vec![]);
    f.request(&secondary).simulate_success(vec![]);
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 2);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::AllSucceeded as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryNo as i64,
    );
}

#[test]
fn records_outcome_when_primary_does_not_exist_and_secondary_succeeds() {
    let f = Fixture::new();
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 1);
    f.request(&secondary).simulate_success(vec![]);
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 1);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::AllSucceeded as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryNaNonPrimaryNo as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall3",
        AccountsHaveOtherDevicesSummary::PrimaryNaNonPrimaryNo as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::SignedOut as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness3",
        MultiDeviceReadiness::SignedOut as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiPlatformReadiness2",
        MultiPlatformReadiness::SignedOut as i64,
    );
}

#[test]
fn records_outcome_when_primary_does_not_exist_and_secondary_mixed() {
    let f = Fixture::new();
    let secondary1 = f.identity.make_account_available("secondary1@example.com");
    let secondary2 = f.identity.make_account_available("secondary2@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);
    f.request(&secondary1).simulate_success(vec![]);
    f.request(&secondary2).simulate_failure();
    f.wait(&done);

    expect_unique_sample(&histograms, "Sync.DeviceStatistics.RequestsStartedCount", 2);
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.RequestsCompletedSuccess",
        RequestsCompletedSuccess::PrimaryNaAndSomeNonPrimaryFailed as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryNaNonPrimaryNo as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall3",
        AccountsHaveOtherDevicesSummary::PrimaryNaNonPrimaryNo as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::SignedOut as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness3",
        MultiDeviceReadiness::SignedOut as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiPlatformReadiness2",
        MultiPlatformReadiness::SignedOut as i64,
    );
}

#[test]
fn excludes_current_device() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&[THIS_DEVICE_CACHE_GUID, "this_device_guid2"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    // The primary account only has the current device.
    let primary_device_infos = vec![create_device_info(
        &f.clock,
        THIS_DEVICE_CACHE_GUID,
        OTHER_OS_TYPE,
        false,
        None,
    )];
    // The secondary account has one entry for this device (from being
    // previously signed in / primary) plus one other device.
    let secondary_device_infos = vec![
        create_device_info(&f.clock, "this_device_guid2", OTHER_OS_TYPE, false, None),
        create_device_info(&f.clock, "some_other_guid", OTHER_OS_TYPE, false, None),
    ];

    assert_eq!(f.request_count(), 2);
    f.request(&primary).simulate_success(primary_device_infos);
    f.request(&secondary)
        .simulate_success(secondary_device_infos);
    f.wait(&done);

    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryYes as i64,
    );

    // For both primary and non-primary account, the current device was not
    // counted.
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients2",
        0,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.NumberOfAdditionalClients2",
        1,
        1,
    );
}

#[test]
fn records_other_platforms_metrics() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);
    f.request(&primary)
        .simulate_success(create_device_infos_with_platforms(
            &f.clock,
            &[
                SyncEnums_OsType::OS_TYPE_WINDOWS,
                SyncEnums_OsType::OS_TYPE_WINDOWS,
                SyncEnums_OsType::OS_TYPE_MAC,
            ],
        ));
    f.request(&secondary)
        .simulate_success(create_device_infos_with_platforms(
            &f.clock,
            &[
                SyncEnums_OsType::OS_TYPE_IOS,
                SyncEnums_OsType::OS_TYPE_LINUX,
            ],
        ));
    f.wait(&done);

    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients2",
        3,
        1,
    );

    // On Linux, the Linux platform is the current one, so it is not counted.
    let primary_expected_platforms = 2;
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalPlatforms2",
        primary_expected_platforms,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformOfAdditionalClient2",
        Platform::Windows as i64,
        2,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformAndFormFactorOfAdditionalClient2",
        PlatformAndFormFactor::WindowsDesktop as i64,
        2,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformOfAdditionalClient2",
        Platform::Mac as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformAndFormFactorOfAdditionalClient2",
        PlatformAndFormFactor::MacDesktop as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::MultiDeviceWithoutHistory as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiPlatformReadiness2",
        MultiPlatformReadiness::MultiPlatformWithoutHistory as i64,
        1,
    );

    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.NumberOfAdditionalClients2",
        2,
        1,
    );

    // IOS and Linux: the Linux device is on the current platform.
    let non_primary_expected_platforms = 1;
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.NumberOfAdditionalPlatforms2",
        non_primary_expected_platforms,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.PlatformOfAdditionalClient2",
        Platform::Ios as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.PlatformAndFormFactorOfAdditionalClient2",
        PlatformAndFormFactor::IosPhone as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.PlatformOfAdditionalClient2",
        Platform::Linux as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.PlatformAndFormFactorOfAdditionalClient2",
        PlatformAndFormFactor::LinuxDesktop as i64,
        1,
    );
}

#[test]
fn records_multi_platform_history_opt_in_metrics() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&[THIS_DEVICE_CACHE_GUID]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 1);
    // Three other devices: Windows opted in, Mac not opted in, Mac opted in.
    // Other platforms: 2, or 1 on Windows/Mac. Opted in: the same.
    let mut device_infos = create_device_infos(
        &f.clock,
        &[
            SyncEnums_OsType::OS_TYPE_WINDOWS,
            SyncEnums_OsType::OS_TYPE_MAC,
            SyncEnums_OsType::OS_TYPE_MAC,
        ],
        &[true, false, true],
    );
    // The local device is also opted in.
    device_infos.push(create_device_info(
        &f.clock,
        THIS_DEVICE_CACHE_GUID,
        LOCAL_OS_TYPE,
        true,
        None,
    ));

    f.request(&primary).simulate_success(device_infos);
    f.wait(&done);

    let expected_other_platforms = 2;
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalPlatforms2",
        expected_other_platforms,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalPlatformsWithHistoryOptIn2",
        expected_other_platforms,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptInMultiPlatform2",
        HistoryOptInPlatformsSummary::ThisPlatformYesOtherPlatformsYes as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::MultiDeviceWithHistory as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiPlatformReadiness2",
        MultiPlatformReadiness::MultiPlatformWithHistory as i64,
        1,
    );
}

#[test]
fn records_history_metrics_when_both_this_and_other_devices_opted_in() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&[THIS_DEVICE_CACHE_GUID]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    let mut device_infos = create_device_infos_with_history_opt_ins(&f.clock, &[true, false, true]);
    device_infos.push(create_device_info(
        &f.clock,
        THIS_DEVICE_CACHE_GUID,
        LOCAL_OS_TYPE,
        true,
        None,
    ));

    assert_eq!(f.request_count(), 1);
    f.request(&primary).simulate_success(device_infos);
    f.wait(&done);

    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients2",
        3,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClientsWithHistoryOptIn2",
        2,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptIn2",
        HistoryOptInDevicesSummary::ThisDeviceYesOtherDevicesYes as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::MultiDeviceWithHistory as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiPlatformReadiness2",
        MultiPlatformReadiness::MultiPlatformWithHistory as i64,
        1,
    );
}

// This test doesn't work on Fuchsia, because Fuchsia is not among the platforms
// recognized/tracked by the DeviceStatisticsTracker.
#[test]
fn records_history_metrics_when_this_platform_but_not_this_device_opted_in() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&[THIS_DEVICE_CACHE_GUID]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    // Three devices:
    // 1. Current device (local platform), not opted in.
    // 2. Another device on the SAME platform, opted in.
    // 3. Another device on a DIFFERENT platform, not opted in.
    let device_infos = vec![
        create_device_info(&f.clock, THIS_DEVICE_CACHE_GUID, LOCAL_OS_TYPE, false, None),
        create_device_info(&f.clock, "other_device_same_os", LOCAL_OS_TYPE, true, None),
        create_device_info(&f.clock, "other_device_diff_os", OTHER_OS_TYPE, false, None),
    ];

    assert_eq!(f.request_count(), 1);
    f.request(&primary).simulate_success(device_infos);
    f.wait(&done);

    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients2",
        2,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClientsWithHistoryOptIn2",
        1,
        1,
    );

    // For DEVICES summary: The current device is NOT opted in, but another
    // device IS.
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptIn2",
        HistoryOptInDevicesSummary::ThisDeviceNoOtherDevicesYes as i64,
        1,
    );

    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalPlatforms2",
        1,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalPlatformsWithHistoryOptIn2",
        0,
        1,
    );

    // For PLATFORMS summary: a device on the local platform IS opted in, but no
    // other platform is opted in.
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptInMultiPlatform2",
        HistoryOptInPlatformsSummary::ThisPlatformYesOtherPlatformsNo as i64,
        1,
    );
}

#[test]
fn records_history_metrics_when_only_other_devices_opted_in() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&[THIS_DEVICE_CACHE_GUID]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    let mut device_infos = create_device_infos_with_history_opt_ins(&f.clock, &[true, false, true]);
    device_infos.push(create_device_info(
        &f.clock,
        THIS_DEVICE_CACHE_GUID,
        LOCAL_OS_TYPE,
        false,
        None,
    ));

    assert_eq!(f.request_count(), 1);
    f.request(&primary).simulate_success(device_infos);
    f.wait(&done);

    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients2",
        3,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClientsWithHistoryOptIn2",
        2,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptIn2",
        HistoryOptInDevicesSummary::ThisDeviceNoOtherDevicesYes as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::MultiDeviceWithoutHistory as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiPlatformReadiness2",
        MultiPlatformReadiness::MultiPlatformWithoutHistory as i64,
        1,
    );
}

#[test]
fn records_history_metrics_when_no_devices_opted_in() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&[THIS_DEVICE_CACHE_GUID]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    let mut device_infos = create_device_infos_with_history_opt_ins(&f.clock, &[false, false]);
    device_infos.push(create_device_info(
        &f.clock,
        THIS_DEVICE_CACHE_GUID,
        LOCAL_OS_TYPE,
        false,
        None,
    ));

    assert_eq!(f.request_count(), 1);
    f.request(&primary).simulate_success(device_infos);
    f.wait(&done);

    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients2",
        2,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClientsWithHistoryOptIn2",
        0,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptIn2",
        HistoryOptInDevicesSummary::ThisDeviceNoOtherDevicesNo as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::MultiDeviceWithoutHistory as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiPlatformReadiness2",
        MultiPlatformReadiness::MultiPlatformWithoutHistory as i64,
        1,
    );
}

#[test]
fn dedupes_by_activity_time_range() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 1);
    let mut entities = create_device_infos_with_platforms(
        &f.clock,
        &[
            SyncEnums_OsType::OS_TYPE_WINDOWS,
            SyncEnums_OsType::OS_TYPE_WINDOWS,
            SyncEnums_OsType::OS_TYPE_WINDOWS,
        ],
    );
    // Give all the entities non-overlapping usage time ranges. This means they
    // likely all represent the same device, just with different cache GUIDs.
    set_times_days_ago(&f.clock, &mut entities[0], 7, 6);
    set_times_days_ago(&f.clock, &mut entities[1], 5, 4);
    set_times_days_ago(&f.clock, &mut entities[2], 3, 2);
    f.request(&primary).simulate_success(entities);
    f.wait(&done);

    // Since the activity time ranges were non-overlapping, the three
    // DeviceInfos should have been deduped into a single device.
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformOfAdditionalClient2",
        Platform::Windows as i64,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformOfAdditionalClient3",
        Platform::Windows as i64,
        1,
    );
}

#[test]
fn dedupes_pre_reset_entity_against_current_device() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&[THIS_DEVICE_CACHE_GUID]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 1);

    // Simulate a device reset: a stale pre-reset entity whose activity ended
    // before the current device's entity was created.
    let mut pre_reset_entity = create_device_info(
        &f.clock,
        "old_device_guid",
        SyncEnums_OsType::OS_TYPE_ANDROID,
        true,
        Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE),
    );
    set_times_days_ago(&f.clock, &mut pre_reset_entity, 10, 3);

    let mut current_entity = create_device_info(
        &f.clock,
        THIS_DEVICE_CACHE_GUID,
        SyncEnums_OsType::OS_TYPE_ANDROID,
        false,
        Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE),
    );
    set_times_days_ago(&f.clock, &mut current_entity, 2, 1);

    f.request(&primary)
        .simulate_success(vec![pre_reset_entity, current_entity]);
    f.wait(&done);

    // Version 3 deduplicates the stale pre-reset entity against the current
    // device, so 0 additional devices are reported.
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall3",
        AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryNa as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients3",
        0,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClientsWithHistoryOptIn3",
        0,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness3",
        MultiDeviceReadiness::SingleDevice as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptIn3",
        HistoryOptInDevicesSummary::ThisDeviceNoOtherDevicesNa as i64,
    );
    expect_total_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformOfAdditionalClient3",
        0,
    );
    expect_total_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformAndFormFactorOfAdditionalClient3",
        0,
    );

    // Version 2 (legacy) excluded the current device before deduplication, so
    // it still counts the stale pre-reset entity.
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryYesNonPrimaryNa as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients2",
        1,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClientsWithHistoryOptIn2",
        1,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.MultiDeviceReadiness2",
        MultiDeviceReadiness::MultiDeviceWithoutHistory as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.HistoryOptIn2",
        HistoryOptInDevicesSummary::ThisDeviceNoOtherDevicesYes as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformOfAdditionalClient2",
        Platform::Android as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformAndFormFactorOfAdditionalClient2",
        PlatformAndFormFactor::AndroidPhone as i64,
    );
}

#[test]
fn does_not_dedupe_concurrent_same_type_device_against_current_device() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&[THIS_DEVICE_CACHE_GUID]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 1);

    // Two genuinely concurrent devices of the same OS and form factor
    // (`other_entity.mtime >= current_entity.ctime`).
    let mut other_entity = create_device_info(
        &f.clock,
        "other_phone_guid",
        SyncEnums_OsType::OS_TYPE_ANDROID,
        true,
        Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE),
    );
    set_times_days_ago(&f.clock, &mut other_entity, 10, 2);

    let mut current_entity = create_device_info(
        &f.clock,
        THIS_DEVICE_CACHE_GUID,
        SyncEnums_OsType::OS_TYPE_ANDROID,
        true,
        Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE),
    );
    set_times_days_ago(&f.clock, &mut current_entity, 5, 1);

    f.request(&primary)
        .simulate_success(vec![other_entity, current_entity]);
    f.wait(&done);

    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryYesNonPrimaryNa as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall3",
        AccountsHaveOtherDevicesSummary::PrimaryYesNonPrimaryNa as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients2",
        1,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients3",
        1,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformAndFormFactorOfAdditionalClient3",
        PlatformAndFormFactor::AndroidPhone as i64,
    );
}

#[test]
fn dedupes_pre_reset_entity_against_current_device_for_non_primary_account() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let secondary = f.identity.make_account_available("secondary@example.com");
    let tracker = f.tracker(&[THIS_DEVICE_CACHE_GUID, "this_device_guid2"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 2);

    let mut pre_reset_entity = create_device_info(
        &f.clock,
        "old_secondary_guid",
        SyncEnums_OsType::OS_TYPE_ANDROID,
        false,
        Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE),
    );
    set_times_days_ago(&f.clock, &mut pre_reset_entity, 10, 3);

    let mut current_secondary_entity = create_device_info(
        &f.clock,
        "this_device_guid2",
        SyncEnums_OsType::OS_TYPE_ANDROID,
        false,
        Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE),
    );
    set_times_days_ago(&f.clock, &mut current_secondary_entity, 2, 1);

    f.request(&primary).simulate_success(vec![]);
    f.request(&secondary)
        .simulate_success(vec![pre_reset_entity, current_secondary_entity]);
    f.wait(&done);

    // Version 3 deduplicates the stale pre-reset entity for the non-primary
    // account as well.
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall3",
        AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryNo as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.NumberOfAdditionalClients3",
        0,
    );
    expect_total_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.PlatformOfAdditionalClient3",
        0,
    );

    // Version 2 (legacy) still counts it.
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.Overall2",
        AccountsHaveOtherDevicesSummary::PrimaryNoNonPrimaryYes as i64,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.NumberOfAdditionalClients2",
        1,
    );
    expect_unique_sample(
        &histograms,
        "Sync.DeviceStatistics.Outcome.NonPrimaryAccount.PlatformOfAdditionalClient2",
        Platform::Android as i64,
    );
}

#[test]
fn excludes_igsa_devices() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    assert_eq!(f.request_count(), 1);
    let mut entities = create_device_infos_with_platforms(
        &f.clock,
        &[
            SyncEnums_OsType::OS_TYPE_WINDOWS,
            SyncEnums_OsType::OS_TYPE_IOS,
        ],
    );
    // One device has an "iGSA" user agent.
    set_sync_user_agent(
        &mut entities[1],
        "iGSA IOS-PHONE 145.0.7632.153 (007368903b9211f2773672f5072b67f9b2afc409-\
         refs/branch-heads/7632@{#3240}) channel(stable)",
    );
    f.request(&primary).simulate_success(entities);
    f.wait(&done);

    // Only the first device should have been counted.
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.NumberOfAdditionalClients2",
        1,
        1,
    );
    expect_bucket_count(
        &histograms,
        "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformOfAdditionalClient2",
        Platform::Windows as i64,
        1,
    );
}

#[test]
fn records_platform_and_form_factor_metrics() {
    let f = Fixture::new();
    let primary = f
        .identity
        .make_primary_account_available("test@example.com");
    let tracker = f.tracker(&["test_guid"]);
    let histograms = tracker.histograms().clone();

    let done = f.start(&tracker);

    let device_infos = vec![
        // A Windows Desktop device.
        create_device_info(
            &f.clock,
            "guid1",
            SyncEnums_OsType::OS_TYPE_WINDOWS,
            false,
            Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP),
        ),
        // An Android Tablet device.
        create_device_info(
            &f.clock,
            "guid2",
            SyncEnums_OsType::OS_TYPE_ANDROID,
            false,
            Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TABLET),
        ),
        // A ChromeOS Tablet device.
        create_device_info(
            &f.clock,
            "guid4",
            SyncEnums_OsType::OS_TYPE_CHROME_OS_ASH,
            false,
            Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TABLET),
        ),
        // An iOS Phone device.
        create_device_info(
            &f.clock,
            "guid5",
            SyncEnums_OsType::OS_TYPE_IOS,
            false,
            Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_PHONE),
        ),
        // A Linux "Other" device (e.g. TV).
        create_device_info(
            &f.clock,
            "guid6",
            SyncEnums_OsType::OS_TYPE_LINUX,
            false,
            Some(SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_TV),
        ),
    ];

    assert_eq!(f.request_count(), 1);
    f.request(&primary).simulate_success(device_infos);
    f.wait(&done);

    for form_factor in [
        PlatformAndFormFactor::WindowsDesktop,
        PlatformAndFormFactor::AndroidTablet,
        PlatformAndFormFactor::ChromeOsTablet,
        PlatformAndFormFactor::IosPhone,
        PlatformAndFormFactor::LinuxOther,
    ] {
        expect_bucket_count(
            &histograms,
            "Sync.DeviceStatistics.Outcome.PrimaryAccount.PlatformAndFormFactorOfAdditionalClient2",
            form_factor as i64,
            1,
        );
    }
}
