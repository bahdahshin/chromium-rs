// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/account_preview_data_fetcher_unittest.cc`.
//!
//! The fixture of the C++ test is replaced by fakes:
//!
//! - [`FakeIdentity`] is the identity manager. With automatic issue, an access
//!   token is answered when it is requested, as `IdentityTestEnvironment` does.
//!   Otherwise the request waits until the test answers it.
//! - [`FakeRequests`] is the two GET requests. A canned response is delivered
//!   on the task queue, and a request that has no response yet stays pending,
//!   which is what `TestURLLoaderFactory::NumPending` counts. Dropping a loader
//!   does not cancel its request here (the loader is `()`).
//! - The canned bodies are those of `account_preview_data_test_util.cc`.
//!
//! The clock is the mock time of the [`TaskQueue`], as `TaskEnvironment` with
//! `MOCK_TIME` gives. The histograms are read with [`histograms`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::sync_enums::{
    SyncEnums_DeviceFormFactor, SyncEnums_OsType,
};
use components_metrics_s2::account_preview_data::DevicePreview;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s3::signin_switches::ENABLE_ACCOUNT_PREVIEW_DATA;
use components_signin_s5::access_token_fetcher::Mode;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::data_type::{
    get_specifics_field_number_from_data_type, DataType, DataTypeSet,
};
use components_sync_s1::base::time::{proto_time_to_time, time_to_proto_time};
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use url_s2::gurl::GURL;

use super::*;
use crate::metrics::histograms;

/// The callback of an access token request.
type TokenCallback = Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>;

/// The callback of a preview request: the body and the response code.
type DoneCallback = Box<dyn FnOnce(Option<Vec<u8>>, i32)>;

/// The identity manager of the fixture.
struct FakeIdentity {
    queue: TaskQueue,
    accounts: RefCell<Vec<CoreAccountInfo>>,
    auto_issue: Cell<bool>,
    waiting: RefCell<Vec<(CoreAccountId, TokenCallback)>>,
}

impl FakeIdentity {
    /// `MakeAccountAvailable`.
    fn make_account_available(&self, email: &str) -> CoreAccountInfo {
        let info = CoreAccountInfo {
            account_id: CoreAccountId::from_email(email),
            gaia: GaiaId::new(format!("gaia-{email}")),
            email: email.to_owned(),
            is_under_advanced_protection: false,
        };
        self.accounts.borrow_mut().push(info.clone());
        info
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithToken`: answers the
    /// waiting request of the account, if there is one, on the task queue.
    fn respond_with_token(&self, account_id: &CoreAccountId, token: &str) {
        let info = AccessTokenInfo::new(token.to_owned(), Time::MAX, String::new());
        self.respond(account_id, GoogleServiceAuthError::auth_error_none(), info);
    }

    /// `WaitForAccessTokenRequestIfNecessaryAndRespondWithError`.
    fn respond_with_error(&self, account_id: &CoreAccountId, error: GoogleServiceAuthError) {
        let info = AccessTokenInfo::new(String::new(), Time::MAX, String::new());
        self.respond(account_id, error, info);
    }

    fn respond(
        &self,
        account_id: &CoreAccountId,
        error: GoogleServiceAuthError,
        info: AccessTokenInfo,
    ) {
        let waiting = {
            let mut list = self.waiting.borrow_mut();
            let index = list.iter().position(|(id, _)| id == account_id);
            index.map(|i| list.remove(i).1)
        };
        if let Some(callback) = waiting {
            self.queue.post(move || callback(error, info));
        }
    }
}

impl AccountPreviewIdentityManager for FakeIdentity {
    type TokenFetcher = ();

    fn find_extended_account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> CoreAccountInfo {
        self.accounts
            .borrow()
            .iter()
            .find(|info| info.gaia == *gaia_id)
            .cloned()
            .unwrap_or_default()
    }

    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        _oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        _mode: Mode,
    ) {
        if self.auto_issue.get() {
            // Answered at once, so that the requests start within `Start()`.
            let info = AccessTokenInfo::new("access_token".to_owned(), Time::MAX, String::new());
            callback(GoogleServiceAuthError::auth_error_none(), info);
        } else {
            self.waiting
                .borrow_mut()
                .push((account_id.clone(), callback));
        }
    }
}

/// A request that has started and has not been answered yet.
struct PendingRequest {
    id: u64,
    url: String,
    medium_priority: bool,
    on_done: Option<DoneCallback>,
    /// The body and the response code, once the request has an answer.
    answer: Option<(Option<Vec<u8>>, i32)>,
}

#[derive(Default)]
struct RequestState {
    next_id: u64,
    pending: Vec<PendingRequest>,
    /// The canned responses that were added, by URL. The last one wins.
    responses: Vec<(String, Option<Vec<u8>>, i32)>,
}

/// The two GET requests of the fetcher.
struct FakeRequests {
    queue: TaskQueue,
    state: Rc<RefCell<RequestState>>,
}

impl FakeRequests {
    /// `TestURLLoaderFactory::AddResponse`: answers the pending requests for
    /// `url`, and any request that starts later.
    fn add_response(&self, url: &str, body: Option<Vec<u8>>, code: i32) {
        let answered: Vec<u64> = {
            let mut state = self.state.borrow_mut();
            state.responses.push((url.to_owned(), body.clone(), code));
            let mut ids = Vec::new();
            for request in state.pending.iter_mut() {
                if request.url == url && request.answer.is_none() {
                    request.answer = Some((body.clone(), code));
                    ids.push(request.id);
                }
            }
            ids
        };
        for id in answered {
            self.deliver_later(id);
        }
    }

    /// Delivers the answer of request `id` on the task queue.
    fn deliver_later(&self, id: u64) {
        let state = Rc::clone(&self.state);
        self.queue.post(move || {
            let taken = {
                let mut state = state.borrow_mut();
                let index = state.pending.iter().position(|request| request.id == id);
                index.map(|i| state.pending.remove(i))
            };
            if let Some(PendingRequest {
                on_done: Some(on_done),
                answer: Some((body, code)),
                ..
            }) = taken
            {
                on_done(body, code);
            }
        });
    }

    /// `TestURLLoaderFactory::NumPending`.
    fn num_pending(&self) -> usize {
        self.state.borrow().pending.len()
    }

    /// Whether each pending request asks for `net::MEDIUM`.
    fn pending_medium_priority(&self) -> Vec<bool> {
        self.state
            .borrow()
            .pending
            .iter()
            .map(|request| request.medium_priority)
            .collect()
    }
}

impl PreviewRequests for FakeRequests {
    type Loader = ();

    fn start_get(
        &self,
        url: &GURL,
        _access_token: &str,
        medium_priority: bool,
        on_done: DoneCallback,
    ) {
        let url = String::from_utf8_lossy(url.spec()).into_owned();
        let (id, answered) = {
            let mut state = self.state.borrow_mut();
            let id = state.next_id;
            state.next_id += 1;
            let answer = state
                .responses
                .iter()
                .rev()
                .find(|(response_url, _, _)| *response_url == url)
                .map(|(_, body, code)| (body.clone(), *code));
            let answered = answer.is_some();
            state.pending.push(PendingRequest {
                id,
                url,
                medium_priority,
                on_done: Some(on_done),
                answer,
            });
            (id, answered)
        };
        if answered {
            self.deliver_later(id);
        }
    }
}

/// The fixture: the task queue, the feature overrides and the fakes.
struct Fixture {
    queue: TaskQueue,
    features: Rc<FeatureList>,
    identity: Rc<FakeIdentity>,
    requests: Rc<FakeRequests>,
}

/// The result of a fetch: the callback arguments.
struct Finished {
    gaia_id: GaiaId,
    data: Option<AccountPreviewData>,
    hit_429: bool,
}

type Outcome = Rc<RefCell<Option<Finished>>>;

/// A feature list in which only the listed features are overridden.
fn features_with(enabled: &[&Feature], disabled: &[&Feature]) -> FeatureList {
    let mut features = FeatureList::default();
    for feature in enabled {
        features.set_enabled(feature, true);
    }
    for feature in disabled {
        features.set_enabled(feature, false);
    }
    features
}

impl Fixture {
    /// `AccountPreviewDataFetcherTest`: the three features are enabled.
    fn new() -> Self {
        Self::with_features(features_with(
            &[
                &ENABLE_ACCOUNT_PREVIEW_DATA,
                &ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS,
                &ENABLE_ACCOUNT_PREVIEW_ENTITY_PREVIEWS,
            ],
            &[],
        ))
    }

    fn with_features(features: FeatureList) -> Self {
        let queue = TaskQueue::default();
        Fixture {
            identity: Rc::new(FakeIdentity {
                queue: queue.clone(),
                accounts: RefCell::new(Vec::new()),
                auto_issue: Cell::new(true),
                waiting: RefCell::new(Vec::new()),
            }),
            requests: Rc::new(FakeRequests {
                queue: queue.clone(),
                state: Rc::default(),
            }),
            features: Rc::new(features),
            queue,
        }
    }

    /// Creates a fetcher with a callback that records its result.
    fn fetcher(
        &self,
        gaia_id: GaiaId,
        device_guids: &[&str],
    ) -> (
        AccountPreviewDataFetcher<FakeIdentity, FakeRequests>,
        Outcome,
    ) {
        let outcome: Outcome = Rc::new(RefCell::new(None));
        let recorded = Rc::clone(&outcome);
        let callback: FetchCompleteCallback = Box::new(move |gaia, data, hit_429| {
            *recorded.borrow_mut() = Some(Finished {
                gaia_id: gaia.clone(),
                data,
                hit_429,
            });
        });
        let guids: BTreeSet<String> = device_guids.iter().map(|guid| (*guid).to_owned()).collect();
        let fetcher = AccountPreviewDataFetcher::new(
            gaia_id,
            Rc::clone(&self.identity),
            Rc::clone(&self.requests),
            Channel::Unknown,
            Rc::clone(&self.features),
            self.queue.clone(),
            guids,
            callback,
        );
        (fetcher, outcome)
    }

    /// `future.Take()`: runs the queue until the callback has run.
    fn take(&self, outcome: &Outcome) -> Finished {
        self.queue.run_until_idle();
        outcome.borrow_mut().take().expect("the callback ran")
    }

    /// `FastForwardBy`.
    fn fast_forward_ms(&self, ms: i64) {
        self.queue.fast_forward_by(TimeDelta::from_millis(ms));
    }
}

/// `DataTypeCounts` of `account_preview_data_test_util.h`.
#[derive(Clone, Copy, Default)]
struct DataTypeCounts {
    bookmark_count: usize,
    password_count: usize,
    history_count: usize,
}

/// The specifics field number of a data type, as the JSON of the tests has it.
fn field_number(data_type: DataType) -> i32 {
    get_specifics_field_number_from_data_type(data_type).expect("the data type has a field number")
}

/// `FormatStatsJson`.
fn format_stats_json(counts: DataTypeCounts) -> String {
    format!(
        "{{\n    \"dataTypeStatistics\": [\n      {{\n        \"name\": \"dataTypes/{}/dataTypeStatistics\",\n        \"count\": \"{}\"\n      }},\n      {{\n        \"name\": \"dataTypes/{}/dataTypeStatistics\",\n        \"count\": \"{}\"\n      }},\n      {{\n        \"name\": \"dataTypes/{}/dataTypeStatistics\",\n        \"count\": \"{}\"\n      }}\n    ]\n  }}",
        field_number(DataType::Bookmarks),
        counts.bookmark_count,
        field_number(DataType::Passwords),
        counts.password_count,
        field_number(DataType::History),
        counts.history_count,
    )
}

/// `FormatPreviewsJson`.
fn format_previews_json(devices: &[DevicePreview]) -> String {
    let entries: Vec<String> = devices
        .iter()
        .enumerate()
        .map(|(index, device)| {
            let ids: Vec<String> = device
                .interested_data_types
                .iter()
                .map(|data_type| field_number(data_type).to_string())
                .collect();
            format!(
                "{{\n      \"name\": \"dataTypes/device_info/syncEntitiesPreviews/{}\",\n      \"specificsPreview\": {{\n        \"deviceInfoPreview\": {{\n          \"cacheGuid\": \"{}\",\n          \"lastUpdatedTimestamp\": \"{}\",\n          \"osType\": {},\n          \"deviceFormFactor\": {},\n          \"chromeVersionInfo\": {{\n            \"versionNumber\": \"126.0.0.0\"\n          }},\n          \"invalidationFieldsPreview\": {{\n            \"interestedDataTypeIds\": [{}]\n          }}\n        }}\n      }}\n    }}",
                index,
                device.cache_guid,
                time_to_proto_time(device.last_updated),
                device.os_type.0,
                device.form_factor.0,
                ids.join(", "),
            )
        })
        .collect();
    format!(
        "{{\n  \"entitiesPreviews\": [\n    {}\n  ]\n}}",
        entries.join(",\n")
    )
}

/// `GetTestStatsUrl()`, with the features of the test.
fn stats_url(features: &FeatureList) -> String {
    let url = get_stats_url_for_channel(Channel::Unknown, features);
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// `GetTestPreviewsUrl()`.
fn previews_url() -> String {
    let url = get_previews_url_for_channel(Channel::Unknown);
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// `MockSuccessfulStatsFetch`.
fn mock_successful_stats(fx: &Fixture, counts: DataTypeCounts) {
    let body = format_stats_json(counts).into_bytes();
    fx.requests
        .add_response(&stats_url(&fx.features), Some(body), HTTP_OK);
}

/// `MockSuccessfulPreviewsFetch`.
fn mock_successful_previews(fx: &Fixture, devices: &[DevicePreview]) {
    let body = format_previews_json(devices).into_bytes();
    fx.requests
        .add_response(&previews_url(), Some(body), HTTP_OK);
}

/// `AddResponse` of a body for the previews URL.
fn add_previews_body(fx: &Fixture, body: &str) {
    fx.requests
        .add_response(&previews_url(), Some(body.as_bytes().to_vec()), HTTP_OK);
}

/// `AddResponse` of a body for the stats URL.
fn add_stats_body(fx: &Fixture, body: &str) {
    fx.requests.add_response(
        &stats_url(&fx.features),
        Some(body.as_bytes().to_vec()),
        HTTP_OK,
    );
}

/// `MockFailedStatsFetch`: a network error, so there is no body and no response code.
fn mock_failed_stats(fx: &Fixture) {
    fx.requests
        .add_response(&stats_url(&fx.features), None, NO_RESPONSE_CODE);
}

/// `MockFailedPreviewsFetch`.
fn mock_failed_previews(fx: &Fixture) {
    fx.requests
        .add_response(&previews_url(), None, NO_RESPONSE_CODE);
}

/// `Mock429StatsFetch`.
fn mock_429_stats(fx: &Fixture) {
    fx.requests.add_response(
        &stats_url(&fx.features),
        Some(Vec::new()),
        HTTP_TOO_MANY_REQUESTS,
    );
}

/// `Mock429PreviewsFetch`.
fn mock_429_previews(fx: &Fixture) {
    fx.requests
        .add_response(&previews_url(), Some(Vec::new()), HTTP_TOO_MANY_REQUESTS);
}

/// `histogram_tester_.ExpectBucketCount`.
fn expect_bucket_count(name: &str, sample: i64, count: usize) {
    assert_eq!(
        histograms().count(name, sample),
        count,
        "{name}: bucket {sample}"
    );
}

/// `histogram_tester_.ExpectTotalCount`.
fn expect_total_count(name: &str, count: usize) {
    assert_eq!(histograms().total(name), count, "{name}: total");
}

/// `histogram_tester_.ExpectUniqueTimeSample`.
fn expect_unique_time_sample(name: &str, ms: i64) {
    assert_eq!(histograms().samples(name), vec![ms], "{name}");
}

/// The count of a data type in the result, 0 when it is not there.
fn count_of(data: &AccountPreviewData, data_type: DataType) -> usize {
    data.counts.get(&data_type).copied().unwrap_or(0)
}

fn bookmarks_and_passwords_device() -> DevicePreview {
    DevicePreview {
        cache_guid: "device_1".to_owned(),
        last_updated: proto_time_to_time(123456789),
        os_type: SyncEnums_OsType::OS_TYPE_WINDOWS,
        form_factor: SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP,
        interested_data_types: DataTypeSet::from_types(&[DataType::Bookmarks, DataType::Passwords]),
    }
}

fn windows_desktop_device(guid: &str) -> DevicePreview {
    DevicePreview {
        cache_guid: guid.to_owned(),
        last_updated: proto_time_to_time(123456789),
        os_type: SyncEnums_OsType::OS_TYPE_WINDOWS,
        form_factor: SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP,
        interested_data_types: DataTypeSet::new(),
    }
}

/// `AccountPreviewDataFetcherTest.Success`.
#[test]
fn success() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    let expected_devices = vec![
        bookmarks_and_passwords_device(),
        DevicePreview {
            cache_guid: "device_2".to_owned(),
            last_updated: proto_time_to_time(987654321),
            os_type: SyncEnums_OsType::OS_TYPE_LINUX,
            form_factor: SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_DESKTOP,
            interested_data_types: DataTypeSet::from_types(&[DataType::Sessions]),
        },
    ];

    mock_successful_stats(
        &fx,
        DataTypeCounts {
            bookmark_count: 10,
            password_count: 20,
            history_count: 30,
        },
    );
    mock_successful_previews(&fx, &expected_devices);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(10, count_of(&data, DataType::Bookmarks));
    assert_eq!(20, count_of(&data, DataType::Passwords));
    assert_eq!(30, count_of(&data, DataType::History));
    assert_eq!(expected_devices, data.devices);

    expect_bucket_count(FETCH_STATE_HISTOGRAM, FetchState::Requested as i64, 1);
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::StatisticsHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::EntityPreviewHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithResults as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithPartialResults as i64,
        0,
    );
    expect_total_count(FETCH_STATE_HISTOGRAM, 4);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
}

/// `FetchDurationTimingSuccess`.
#[test]
fn fetch_duration_timing_success() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");
    fx.identity.auto_issue.set(false);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    fx.fast_forward_ms(100);
    fx.identity
        .respond_with_token(&account.account_id, "access_token");

    fx.fast_forward_ms(150);
    mock_successful_stats(
        &fx,
        DataTypeCounts {
            bookmark_count: 10,
            ..Default::default()
        },
    );

    fx.fast_forward_ms(100);
    mock_successful_previews(&fx, &[]);

    let finished = fx.take(&outcome);
    assert!(finished.data.is_some());

    expect_unique_time_sample(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 100);
    expect_unique_time_sample(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 250);
    expect_unique_time_sample(FETCH_DURATION_SUCCESS_HISTOGRAM, 350);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
}

/// `FetchDurationTimingFailure`.
#[test]
fn fetch_duration_timing_failure() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");
    fx.identity.auto_issue.set(false);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    fx.fast_forward_ms(100);
    fx.identity
        .respond_with_token(&account.account_id, "access_token");

    fx.fast_forward_ms(250);
    mock_failed_stats(&fx);
    mock_failed_previews(&fx);

    let finished = fx.take(&outcome);
    assert!(finished.data.is_none());

    expect_unique_time_sample(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 100);
    expect_unique_time_sample(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 250);
    expect_unique_time_sample(FETCH_DURATION_FAILURE_HISTOGRAM, 350);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 0);
}

/// `GetRequestedDataTypes`.
#[test]
fn requested_data_types_follow_the_features() {
    let fx = Fixture::new();
    assert_eq!(REQUESTED_DATA_TYPES, get_requested_data_types(&fx.features));

    // The reduced types are off: the legacy list.
    let mut reduced_off = FeatureList::default();
    reduced_off.set_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS, true);
    reduced_off.set_param(
        &ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS,
        ACCOUNT_PREVIEW_DATA_REDUCED_TYPES.name,
        "false",
    );
    assert_eq!(
        LEGACY_REQUESTED_DATA_TYPES,
        get_requested_data_types(&reduced_off)
    );

    // The optimizations are off: the legacy list.
    let optimizations_off = features_with(&[], &[&ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS]);
    assert_eq!(
        LEGACY_REQUESTED_DATA_TYPES,
        get_requested_data_types(&optimizations_off)
    );
}

/// `RequestPriorityMedium`.
#[test]
fn request_priority_medium() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    let (fetcher, _outcome) = fx.fetcher(account.gaia.clone(), &[]);
    let callback_free: FetchCompleteCallback = Box::new(|_, _, _| {});
    drop(callback_free);
    fetcher.start();

    assert_eq!(2, fx.requests.num_pending());
    assert_eq!(vec![true, true], fx.requests.pending_medium_priority());
}

/// `RequestPriorityIdleWhenParamDisabled`.
#[test]
fn request_priority_idle_when_param_disabled() {
    let mut features = FeatureList::default();
    features.set_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS, true);
    features.set_param(
        &ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS,
        ACCOUNT_PREVIEW_DATA_MEDIUM_PRIORITY.name,
        "false",
    );
    let fx = Fixture::with_features(features);
    let account = fx.identity.make_account_available("user@gmail.com");

    let (fetcher, _outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    assert_eq!(2, fx.requests.num_pending());
    assert_eq!(vec![false, false], fx.requests.pending_medium_priority());
}

/// `SuccessWithLegacyDataTypes`.
#[test]
fn success_with_legacy_data_types() {
    let mut features = FeatureList::default();
    features.set_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS, true);
    features.set_param(
        &ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS,
        ACCOUNT_PREVIEW_DATA_REDUCED_TYPES.name,
        "false",
    );
    let fx = Fixture::with_features(features);
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(
        &fx,
        DataTypeCounts {
            bookmark_count: 10,
            password_count: 20,
            history_count: 30,
        },
    );
    mock_successful_previews(&fx, &[]);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(10, count_of(&data, DataType::Bookmarks));
    assert_eq!(20, count_of(&data, DataType::Passwords));
    assert_eq!(30, count_of(&data, DataType::History));
}

/// `SuccessWithPreviewsDisabled`.
#[test]
fn success_with_previews_disabled() {
    let fx = Fixture::with_features(features_with(
        &[],
        &[&ENABLE_ACCOUNT_PREVIEW_ENTITY_PREVIEWS],
    ));
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(
        &fx,
        DataTypeCounts {
            bookmark_count: 10,
            password_count: 20,
            history_count: 30,
        },
    );
    // The previews are not mocked: the request is never started.

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(10, count_of(&data, DataType::Bookmarks));
    assert_eq!(20, count_of(&data, DataType::Passwords));
    assert_eq!(30, count_of(&data, DataType::History));
    assert!(data.devices.is_empty());

    // No previews request was started.
    assert_eq!(0, fx.requests.num_pending());

    expect_bucket_count(FETCH_STATE_HISTOGRAM, FetchState::Requested as i64, 1);
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::StatisticsHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::EntityPreviewHasResult as i64,
        0,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithResults as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithPartialResults as i64,
        0,
    );
    expect_total_count(FETCH_STATE_HISTOGRAM, 3);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
}

/// `SuccessEmpty`.
#[test]
fn success_empty() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(&fx, DataTypeCounts::default());
    mock_successful_previews(&fx, &[]);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(0, count_of(&data, DataType::Bookmarks));
    assert_eq!(0, count_of(&data, DataType::Passwords));
    assert_eq!(0, count_of(&data, DataType::History));
    assert!(data.devices.is_empty());

    expect_bucket_count(FETCH_STATE_HISTOGRAM, FetchState::Requested as i64, 1);
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::StatisticsHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::EntityPreviewHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithResults as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithPartialResults as i64,
        0,
    );
    expect_total_count(FETCH_STATE_HISTOGRAM, 4);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
    expect_bucket_count(FETCH_HIT_429_HISTOGRAM, 0, 1);
}

/// `AccessTokenFailure`.
#[test]
fn access_token_failure() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");
    // Automatic issue is off, and the request is rejected.
    fx.identity.auto_issue.set(false);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    fx.fast_forward_ms(100);
    fx.identity.respond_with_error(
        &account.account_id,
        GoogleServiceAuthError::from_service_error("Service error"),
    );

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    assert!(finished.data.is_none());

    expect_total_count(FETCH_STATE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 0);
    expect_unique_time_sample(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 100);
}

/// `StatsFailure`.
#[test]
fn stats_failure() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_failed_stats(&fx);
    mock_successful_previews(&fx, &[windows_desktop_device("device_1")]);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert!(data.counts.is_empty());
    assert_eq!(1, data.devices.len());
    assert_eq!("device_1", data.devices[0].cache_guid);

    expect_bucket_count(FETCH_STATE_HISTOGRAM, FetchState::Requested as i64, 1);
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::StatisticsEmptyResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::EntityPreviewHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithResults as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithPartialResults as i64,
        1,
    );
    expect_total_count(FETCH_STATE_HISTOGRAM, 5);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
}

/// `PreviewsFailure`.
#[test]
fn previews_failure() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(
        &fx,
        DataTypeCounts {
            bookmark_count: 5,
            ..Default::default()
        },
    );
    mock_failed_previews(&fx);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(5, count_of(&data, DataType::Bookmarks));
    assert!(data.devices.is_empty());

    expect_bucket_count(FETCH_STATE_HISTOGRAM, FetchState::Requested as i64, 1);
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::StatisticsHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::EntityPreviewEmptyResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithResults as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithPartialResults as i64,
        1,
    );
    expect_total_count(FETCH_STATE_HISTOGRAM, 5);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
}

/// `StatsInvalidJson`.
#[test]
fn stats_invalid_json() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    add_stats_body(&fx, "{ invalid json }");
    mock_successful_previews(&fx, &[windows_desktop_device("device_1")]);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert!(data.counts.is_empty());
    assert_eq!(1, data.devices.len());
    assert_eq!("device_1", data.devices[0].cache_guid);

    expect_bucket_count(FETCH_STATE_HISTOGRAM, FetchState::Requested as i64, 1);
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::StatisticsHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::EntityPreviewHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithResults as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithPartialResults as i64,
        1,
    );
    expect_total_count(FETCH_STATE_HISTOGRAM, 5);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
}

/// `PreviewsInvalidJson`.
#[test]
fn previews_invalid_json() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(
        &fx,
        DataTypeCounts {
            password_count: 10,
            ..Default::default()
        },
    );
    add_previews_body(&fx, "invalid json string");

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(10, count_of(&data, DataType::Passwords));
    assert!(data.devices.is_empty());

    expect_bucket_count(FETCH_STATE_HISTOGRAM, FetchState::Requested as i64, 1);
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::StatisticsHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::EntityPreviewHasResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithResults as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithPartialResults as i64,
        1,
    );
    expect_total_count(FETCH_STATE_HISTOGRAM, 5);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
}

/// `BothRequestsFail`.
#[test]
fn both_requests_fail() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_failed_stats(&fx);
    mock_failed_previews(&fx);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    assert!(finished.data.is_none());

    expect_bucket_count(FETCH_STATE_HISTOGRAM, FetchState::Requested as i64, 1);
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::StatisticsEmptyResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::EntityPreviewEmptyResult as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithoutResults as i64,
        1,
    );
    expect_bucket_count(
        FETCH_STATE_HISTOGRAM,
        FetchState::CompletedWithPartialResults as i64,
        0,
    );
    expect_total_count(FETCH_STATE_HISTOGRAM, 4);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 1);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
}

/// `InvalidAccount`: the account is not known, so no request is made.
#[test]
fn invalid_account() {
    let fx = Fixture::new();

    let (fetcher, outcome) = fx.fetcher(GaiaId::new("invalid_gaia_id".to_owned()), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(GaiaId::new("invalid_gaia_id".to_owned()), finished.gaia_id);
    assert!(!finished.hit_429);
    assert!(finished.data.is_none());

    expect_total_count(FETCH_STATE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_SUCCESS_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, 0);
    expect_total_count(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, 0);
}

/// `PreviewsInvalidCacheGuid`: the devices without a string cache GUID are dropped.
#[test]
fn previews_invalid_cache_guid() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(&fx, DataTypeCounts::default());

    let response_json = r#"{
    "entitiesPreviews": [
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "lastUpdatedTimestamp": "123456789",
            "osType": 1,
            "deviceFormFactor": 1,
            "chromeVersionInfo": {
              "versionNumber": "126.0.0.0"
            }
          }
        }
      },
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": 12345,
            "lastUpdatedTimestamp": "123456789",
            "osType": 1,
            "deviceFormFactor": 1,
            "chromeVersionInfo": {
              "versionNumber": "126.0.0.0"
            }
          }
        }
      },
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": "valid_device_guid",
            "lastUpdatedTimestamp": "123456789",
            "osType": 1,
            "deviceFormFactor": 1,
            "chromeVersionInfo": {
              "versionNumber": "126.0.0.0"
            }
          }
        }
      }
    ]
  }"#;
    add_previews_body(&fx, response_json);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(1, data.devices.len());
    assert_eq!("valid_device_guid", data.devices[0].cache_guid);
}

/// `PreviewsInvalidFormFactorOrOsType`: a missing enum is unspecified.
#[test]
fn previews_invalid_form_factor_or_os_type() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(&fx, DataTypeCounts::default());

    let response_json = r#"{
    "entitiesPreviews": [
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": "device_1",
            "lastUpdatedTimestamp": "123456789",
            "chromeVersionInfo": {
              "versionNumber": "126.0.0.0"
            }
          }
        }
      }
    ]
  }"#;
    add_previews_body(&fx, response_json);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(1, data.devices.len());
    assert_eq!("device_1", data.devices[0].cache_guid);
    assert_eq!(
        SyncEnums_OsType::OS_TYPE_UNSPECIFIED,
        data.devices[0].os_type
    );
    assert_eq!(
        SyncEnums_DeviceFormFactor::DEVICE_FORM_FACTOR_UNSPECIFIED,
        data.devices[0].form_factor
    );
}

/// `FiltersNonChromeDevices`: Chrome devices are kept, iGSA and Play Services are not.
#[test]
fn filters_non_chrome_devices() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(
        &fx,
        DataTypeCounts {
            password_count: 5,
            ..Default::default()
        },
    );

    let response_json = r#"{
    "entitiesPreviews": [
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": "chrome_device",
            "lastUpdatedTimestamp": "123456789",
            "osType": 1,
            "deviceFormFactor": 1,
            "chromeVersionInfo": {
              "versionNumber": "126.0.0.0"
            }
          }
        }
      },
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": "chrome_ios_device",
            "lastUpdatedTimestamp": "123456789",
            "osType": 6,
            "deviceFormFactor": 2,
            "syncUserAgent":
                "Chrome IOS-PHONE 158.0.8127.86 (0000000000000000-stable)",
            "chromeVersionInfo": {
              "versionNumber": "158.0.8127.86"
            }
          }
        }
      },
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": "igsa_device",
            "lastUpdatedTimestamp": "123456789",
            "osType": 6,
            "deviceFormFactor": 2,
            "syncUserAgent": "iGSA/1.0",
            "chromeVersionInfo": {
              "versionNumber": "126.0.0.0"
            }
          }
        }
      },
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": "non_chrome_device",
            "lastUpdatedTimestamp": "123456789",
            "osType": 2,
            "deviceFormFactor": 2,
            "googlePlayServicesVersionInfo": {
              "apkVersionName": "24.16.13"
            }
          }
        }
      }
    ]
  }"#;
    add_previews_body(&fx, response_json);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    let guids: Vec<&str> = data
        .devices
        .iter()
        .map(|device| device.cache_guid.as_str())
        .collect();
    assert_eq!(vec!["chrome_device", "chrome_ios_device"], guids);
}

/// `FiltersCurrentDevice`: the devices whose cache GUID is the current one are dropped.
#[test]
fn filters_current_device() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(
        &fx,
        DataTypeCounts {
            password_count: 5,
            ..Default::default()
        },
    );

    let response_json = r#"{
    "entitiesPreviews": [
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": "other_device",
            "lastUpdatedTimestamp": "123456789",
            "osType": 1,
            "deviceFormFactor": 1,
            "chromeVersionInfo": {
              "versionNumber": "126.0.0.0"
            }
          }
        }
      },
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": "current_device",
            "lastUpdatedTimestamp": "123456789",
            "osType": 1,
            "deviceFormFactor": 1,
            "chromeVersionInfo": {
              "versionNumber": "126.0.0.0"
            }
          }
        }
      }
    ]
  }"#;
    add_previews_body(&fx, response_json);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &["current_device"]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(!finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(1, data.devices.len());
    assert_eq!("other_device", data.devices[0].cache_guid);
}

/// `PreviewsParsesInterestedDataTypes`: unknown field numbers are ignored.
#[test]
fn previews_parses_interested_data_types() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(&fx, DataTypeCounts::default());

    // 32904 = BOOKMARKS, 45873 = PASSWORDS, 963985 = HISTORY, 47745 = NIGORI,
    // 99999999 = invalid/unknown field number (ignored).
    let response_json = r#"{
    "entitiesPreviews": [
      {
        "specificsPreview": {
          "deviceInfoPreview": {
            "cacheGuid": "other_device",
            "lastUpdatedTimestamp": "123456789",
            "osType": 2,
            "deviceFormFactor": 1,
            "chromeVersionInfo": {
              "versionNumber": "126.0.0.0"
            },
            "invalidationFieldsPreview": {
              "interestedDataTypeIds": [32904, 45873, 963985, 47745, 99999999]
            }
          }
        }
      }
    ]
  }"#;
    add_previews_body(&fx, response_json);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    let data = finished.data.expect("the data");
    assert_eq!(1, data.devices.len());
    assert_eq!(
        DataTypeSet::from_types(&[
            DataType::Bookmarks,
            DataType::Passwords,
            DataType::History,
            DataType::Nigori
        ]),
        data.devices[0].interested_data_types
    );
}

/// `Stats429Error`.
#[test]
fn stats_429_error() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_429_stats(&fx);
    mock_successful_previews(&fx, &[windows_desktop_device("device_1")]);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(finished.hit_429);
    let data = finished.data.expect("the data");
    assert!(data.counts.is_empty());
    assert_eq!(1, data.devices.len());
    expect_bucket_count(FETCH_HIT_429_HISTOGRAM, 1, 1);
}

/// `Previews429Error`.
#[test]
fn previews_429_error() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_successful_stats(
        &fx,
        DataTypeCounts {
            bookmark_count: 5,
            ..Default::default()
        },
    );
    mock_429_previews(&fx);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(finished.hit_429);
    let data = finished.data.expect("the data");
    assert_eq!(5, count_of(&data, DataType::Bookmarks));
    assert!(data.devices.is_empty());
    expect_bucket_count(FETCH_HIT_429_HISTOGRAM, 1, 1);
}

/// `Both429Error`.
#[test]
fn both_429_error() {
    let fx = Fixture::new();
    let account = fx.identity.make_account_available("user@gmail.com");

    mock_429_stats(&fx);
    mock_429_previews(&fx);

    let (fetcher, outcome) = fx.fetcher(account.gaia.clone(), &[]);
    fetcher.start();

    let finished = fx.take(&outcome);
    assert_eq!(account.gaia, finished.gaia_id);
    assert!(finished.hit_429);
    assert!(finished.data.is_none());
    expect_bucket_count(FETCH_HIT_429_HISTOGRAM, 1, 1);
}
