// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the TESTs of `web_history_service_unittest.cc`, and tests of the
//! request path with fakes for the identity manager and the URL loader.
//!
//! As in the C++ test, the query tests replace the request with a test request
//! that returns a fixed response, so that they need no network. The request
//! path tests run the real `RequestImpl` with the fakes.

use super::*;
use chromium_base::time::{TestClock, TimeTicks};
use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MojomAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use components_feature_engagement_s1::version_info_with_user_agent::BaseVersionInfo;
use components_history_s2::base::sync_util::{
    SyncSystem as SyncSys, VersionInfo as SyncVersionInfo,
};
use components_signin_s5::access_token_fetcher::Mode as AccessTokenMode;
use components_signin_s6::primary_account_access_token_fetcher::AccessTokenFetcherHandle;
use components_sync_base_2::data_type::DataType;
use components_variations_s2::channel::Channel as VariationsChannel;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError as AuthError;
use net_log_s1::network_traffic_annotation::define_partial_network_traffic_annotation;
use services_network_s1::shared_url_loader_factory::PendingSharedURLLoaderFactory;
use std::cell::Cell;

/// The partial annotation that the tests pass in. Its completing id is the id
/// that the service completes its annotation with.
fn annotation() -> PartialNetworkTrafficAnnotationTag {
    define_partial_network_traffic_annotation(
        StringLiteralToHash::new("web_history_service_test"),
        StringLiteralToHash::new("web_history_service"),
        "",
    )
}

fn spec(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// The clock of the tests: a fixed time after the Unix epoch, later than any
/// time that the tests query.
fn test_clock() -> TestClock {
    let clock = TestClock::default();
    clock.set_now(Time::UNIX_EPOCH + TimeDelta::from_secs(1_800_000_000));
    clock
}

/// A fake identity manager. It records the token requests and keeps their
/// callbacks, so that a test answers them.
#[derive(Default)]
struct FakeIdentityManager {
    token_requests: RefCell<Vec<OAuthConsumerId>>,
    token_callbacks: RefCell<Vec<TokenCallback>>,
    removed_tokens: RefCell<Vec<String>>,
}

struct FakeFetcherHandle;

impl AccessTokenFetcherHandle for FakeFetcherHandle {
    fn set_fetch_start_time(&mut self, _fetch_start_time: TimeTicks) {}
}

impl IdentityManagerForPrimaryFetcher for FakeIdentityManager {
    fn get_primary_account_id(&self, _consent_level: ConsentLevel) -> CoreAccountId {
        CoreAccountId::from_string("gaia-id-test-user")
    }

    fn has_account_with_refresh_token(&self, _account_id: &CoreAccountId) -> bool {
        true
    }

    fn create_access_token_fetcher_for_account(
        &self,
        _account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        _mode: AccessTokenMode,
    ) -> Box<dyn AccessTokenFetcherHandle> {
        self.token_requests.borrow_mut().push(oauth_consumer_id);
        self.token_callbacks.borrow_mut().push(callback);
        Box::new(FakeFetcherHandle)
    }
}

impl WebHistoryIdentityManager for FakeIdentityManager {
    fn remove_access_token_from_cache(
        &self,
        _account_id: &CoreAccountId,
        _oauth_consumer_id: OAuthConsumerId,
        access_token: &str,
    ) {
        self.removed_tokens
            .borrow_mut()
            .push(access_token.to_owned());
    }
}

/// A fake sync service with history sync on.
struct FakeSyncService {
    local_sync: bool,
}

impl WebHistorySyncService for FakeSyncService {
    fn is_local_sync_enabled(&self) -> bool {
        self.local_sync
    }

    fn get_active_data_types(&self) -> DataTypeSet {
        DataTypeSet::from_types(&[DataType::HistoryDeleteDirectives])
    }
}

/// The version of the fake browser.
struct FakeVersion;

impl BaseVersionInfo for FakeVersion {
    fn version_number(&self) -> String {
        "120.0.6099.1".to_owned()
    }
    fn major_version_number(&self) -> String {
        "120".to_owned()
    }
}

impl SyncVersionInfo for FakeVersion {
    fn last_change(&self) -> String {
        "0000000000000000".to_owned()
    }
    fn is_official_build(&self) -> bool {
        true
    }
    fn channel_string(&self, channel: VariationsChannel) -> String {
        match channel {
            VariationsChannel::Stable => "stable".to_owned(),
            VariationsChannel::Beta => "beta".to_owned(),
            VariationsChannel::Dev => "dev".to_owned(),
            VariationsChannel::Canary => "canary".to_owned(),
            VariationsChannel::Unknown => "unknown".to_owned(),
        }
    }
}

/// A fake environment: a command line without switches, and the fake version.
struct FakeEnvironment {
    command_line: CommandLine,
    version: FakeVersion,
}

impl WebHistoryEnvironment for FakeEnvironment {
    fn command_line(&self) -> &CommandLine {
        &self.command_line
    }
    fn oauth2_chrome_client_id(&self) -> String {
        "client-id-test".to_owned()
    }
    fn version_info(&self) -> &dyn SyncVersionInfo {
        &self.version
    }
    fn sync_system(&self) -> SyncSys {
        SyncSys::Linux
    }
}

/// A fake URL loader factory. It counts the loaders that are created, and
/// drops the pipes of each loader, so that the loader waits for no response.
#[derive(Default)]
struct FakeUrlLoaderFactory {
    loaders_created: Rc<Cell<u32>>,
}

impl URLLoaderFactory for FakeUrlLoaderFactory {
    fn create_loader_and_start(
        &self,
        _loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        _request: URLRequest,
        _client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MojomAnnotationTag,
    ) {
        self.loaders_created.set(self.loaders_created.get() + 1);
    }

    fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {}
}

struct PendingFakeUrlLoaderFactory {
    loaders_created: Rc<Cell<u32>>,
}

impl PendingSharedURLLoaderFactory for PendingFakeUrlLoaderFactory {
    fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
        Rc::new(FakeUrlLoaderFactory {
            loaders_created: self.loaders_created,
        })
    }
}

impl SharedURLLoaderFactory for FakeUrlLoaderFactory {
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        Box::new(PendingFakeUrlLoaderFactory {
            loaders_created: self.loaders_created.clone(),
        })
    }
}

/// What the test request answers, and what the test records of the calls.
#[derive(Default)]
struct TestState {
    response_code: Cell<i32>,
    response_body: RefCell<Vec<u8>>,
    last_request_url: RefCell<Option<GURL>>,
    last_post_data: Rc<RefCell<String>>,
}

/// `TestRequest`: a request with a fixed response. Its completion callback
/// runs as a posted task, as the C++ request does.
struct TestRequest {
    callback: RefCell<Option<CompletionCallback>>,
    response_code: i32,
    response_body: Vec<u8>,
    last_post_data: Rc<RefCell<String>>,
    queue: TaskQueue,
    weak_self: Weak<Self>,
}

impl Request for TestRequest {
    fn is_pending(&self) -> bool {
        false
    }

    fn response_code(&self) -> i32 {
        self.response_code
    }

    fn response_body(&self) -> Vec<u8> {
        self.response_body.clone()
    }

    fn set_post_data(&self, post_data: &[u8]) {
        *self.last_post_data.borrow_mut() = String::from_utf8_lossy(post_data).into_owned();
    }

    fn set_post_data_and_type(&self, post_data: &[u8], _mime_type: &[u8]) {
        self.set_post_data(post_data);
    }

    fn set_user_agent(&self, _user_agent: &[u8]) {}

    fn start(&self) {
        let weak = self.weak_self.clone();
        let success = self.response_code < 400;
        self.queue.post(move || {
            if let Some(request) = weak.upgrade() {
                let callback = request.callback.borrow_mut().take();
                if let Some(callback) = callback {
                    callback(&*request, success);
                }
            }
        });
    }

    fn request_id(&self) -> usize {
        self as *const Self as *const () as usize
    }
}

/// The fixture of the query tests: a service that is enabled, with the test
/// request in place of the real one.
struct Fixture {
    queue: TaskQueue,
    histograms: Histograms,
    state: Rc<TestState>,
    service: Rc<WebHistoryService<FakeIdentityManager>>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let identity_manager = Rc::new(FakeIdentityManager::default());
        let histograms = Histograms::default();
        let loaders_created = Rc::new(Cell::new(0));
        let service = WebHistoryService::new(WebHistoryDeps {
            sync_service: None,
            identity_manager: identity_manager.clone(),
            url_loader_factory: Rc::new(FakeUrlLoaderFactory { loaders_created }),
            clock: Rc::new(test_clock()),
            queue: queue.clone(),
            histograms: histograms.clone(),
            environment: Rc::new(FakeEnvironment {
                command_line: CommandLine::from_argv(["chrome"]),
                version: FakeVersion,
            }),
        });
        // TestingWebHistoryService acts as if history sync is always enabled.
        service.set_is_enabled_for_test(true);
        let state = Rc::new(TestState {
            response_code: Cell::new(200),
            ..TestState::default()
        });
        let override_state = state.clone();
        let override_queue = queue.clone();
        service.set_create_request_override(Rc::new(
            move |url: &GURL,
                  callback: CompletionCallback,
                  _annotation: &PartialNetworkTrafficAnnotationTag| {
                *override_state.last_request_url.borrow_mut() = Some(url.clone());
                let response_code = override_state.response_code.get();
                let response_body = override_state.response_body.borrow().clone();
                let last_post_data = override_state.last_post_data.clone();
                let queue = override_queue.clone();
                Rc::new_cyclic(move |weak| TestRequest {
                    callback: RefCell::new(Some(callback)),
                    response_code,
                    response_body,
                    last_post_data,
                    queue,
                    weak_self: weak.clone(),
                }) as Rc<dyn Request>
            },
        ));
        Self {
            queue,
            histograms,
            state,
            service,
        }
    }

    fn set_response(&self, response_code: i32, response_body: &str) {
        self.state.response_code.set(response_code);
        *self.state.response_body.borrow_mut() = response_body.as_bytes().to_vec();
    }

    /// `QueryHistorySynchronous`: runs the query, and returns its result if the
    /// callback got one.
    fn query_history_synchronous(
        &self,
        query: &str,
        options: &QueryOptions,
    ) -> Option<QueryHistoryResult> {
        let result: Rc<RefCell<Option<QueryHistoryResult>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        let callback: QueryWebHistoryCallback =
            Box::new(move |_request: &dyn Request, query_result| {
                if let Some(query_result) = query_result {
                    *sink.borrow_mut() = Some(query_result.clone());
                }
            });
        let utf16: Vec<u16> = query.encode_utf16().collect();
        let request = self
            .service
            .query_history(&utf16, options, callback, &annotation());
        self.queue.run_until_idle();
        drop(request);
        let value = result.borrow().clone();
        value
    }

    /// `QueryWebAndAppActivitySynchronous`.
    fn query_web_and_app_activity_synchronous(&self) -> bool {
        let result = Rc::new(Cell::new(false));
        let sink = result.clone();
        self.service
            .query_web_and_app_activity(Box::new(move |success| sink.set(success)), &annotation());
        self.queue.run_until_idle();
        result.get()
    }

    /// `ExpireHistorySynchronous`.
    fn expire_history_synchronous(&self, expire_list: &[ExpireHistoryArgs]) -> bool {
        let result = Rc::new(Cell::new(false));
        let sink = result.clone();
        self.service.expire_history(
            expire_list,
            Box::new(move |success| sink.set(success)),
            &annotation(),
        );
        self.queue.run_until_idle();
        result.get()
    }

    fn last_request_url(&self) -> GURL {
        self.state
            .last_request_url
            .borrow()
            .clone()
            .unwrap_or_default()
    }

    fn last_post_data(&self) -> String {
        self.state.last_post_data.borrow().clone()
    }
}

#[test]
fn query_history_valid() {
    let fixture = Fixture::new();
    // Test a valid response.
    fixture.set_response(
        200,
        r#"{"lookup":[{"chromeHistory":[{
  "url":"https://www.google.com/",
  "timestamp":"12345",
  "title":"Google",
  "faviconUrl":"https://www.google.com/favicon.ico",
  "clientId":"id1"
}]}]}"#,
    );
    let result = fixture
        .query_history_synchronous("google", &QueryOptions::default())
        .expect("a result");
    assert_eq!(1, result.visits.len());
    assert_eq!("https://www.google.com/", spec(&result.visits[0].url));
    assert_eq!("Google", result.visits[0].title);
    assert_eq!(
        "https://www.google.com/favicon.ico",
        spec(&result.visits[0].favicon_url)
    );
    // The C++ test has FromMillisecondsSinceUnixEpoch(12.345): 12345 us.
    assert_eq!(
        Time::UNIX_EPOCH + TimeDelta::from_micros(12345),
        result.visits[0].timestamp
    );
    assert_eq!("id1", result.visits[0].client_id);
}

#[test]
fn query_history_error() {
    let fixture = Fixture::new();
    fixture.set_response(500, "");
    let result = fixture.query_history_synchronous("", &QueryOptions::default());
    assert!(result.is_none());
}

#[test]
fn query_history_malformed_response() {
    let fixture = Fixture::new();
    fixture.set_response(200, "this is not json");
    let result = fixture.query_history_synchronous("", &QueryOptions::default());
    assert!(result.is_none());
}

#[test]
fn query_history_invalid_or_missing_fields() {
    let fixture = Fixture::new();
    // A response with no "lookup" list.
    {
        fixture.set_response(200, "{}");
        let result = fixture
            .query_history_synchronous("", &QueryOptions::default())
            .expect("a result");
        assert!(result.visits.is_empty());
    }
    // A lookup with no "chromeHistory" list.
    {
        fixture.set_response(200, r#"{"lookup":[{}]}"#);
        let result = fixture
            .query_history_synchronous("", &QueryOptions::default())
            .expect("a result");
        assert!(result.visits.is_empty());
    }
    // An empty result.
    {
        fixture.set_response(200, r#"{"lookup":[{"chromeHistory":[{}]}]}"#);
        let result = fixture
            .query_history_synchronous("", &QueryOptions::default())
            .expect("a result");
        assert!(result.visits.is_empty());
    }
    // A visit with no timestamp.
    {
        fixture.set_response(
            200,
            r#"{"lookup":[{"chromeHistory":[{
  "url":"https://www.google.com/",
  "not_a_timestamp":"12345"
}]}]}"#,
        );
        let result = fixture
            .query_history_synchronous("", &QueryOptions::default())
            .expect("a result");
        assert!(result.visits.is_empty());
    }
    // A visit with an invalid timestamp.
    {
        fixture.set_response(
            200,
            r#"{"lookup":[{"chromeHistory":[{
  "url":"https://www.google.com/",
  "timestamp":"not a number"
}]}]}"#,
        );
        let result = fixture
            .query_history_synchronous("", &QueryOptions::default())
            .expect("a result");
        assert!(result.visits.is_empty());
    }
}

#[test]
fn query_history_url_construction() {
    let fixture = Fixture::new();
    let options = QueryOptions {
        begin_time: Time::UNIX_EPOCH + TimeDelta::from_micros(12_345_000_000),
        end_time: Time::UNIX_EPOCH + TimeDelta::from_micros(67_890_000_000),
        max_count: 50,
        client_ids: vec!["client_1".to_owned(), "client_2".to_owned()],
        hostname_suffix: "example.com".to_owned(),
        ..QueryOptions::default()
    };
    fixture.query_history_synchronous("search term", &options);

    let url = fixture.last_request_url();
    assert!(url.query().is_empty());

    let request_data = Value::from_json(&fixture.last_post_data());
    let Some(Value::Dict(request_data)) = request_data else {
        panic!("the post data is a JSON object");
    };
    let Some(Value::List(lookup_list)) = request_data.get("lookup") else {
        panic!("the post data has a lookup list");
    };
    let Some(Value::Dict(lookup)) = lookup_list.first() else {
        panic!("the lookup list has a lookup");
    };
    assert_eq!(Some(&Value::Int(50)), lookup.get("max_num_results"));
    assert_eq!(
        Some(&Value::from("12345000000")),
        lookup.get("min_timestamp_usec")
    );
    assert_eq!(
        Some(&Value::from("67889999999")),
        lookup.get("max_timestamp_usec")
    );
    assert_eq!(Some(&Value::from("search term")), lookup.get("query"));
    let Some(Value::List(client_ids)) = lookup.get("client_id") else {
        panic!("the lookup has client ids");
    };
    assert_eq!(2, client_ids.len());
    assert_eq!(Some(&Value::from("client_1")), client_ids.first());
    assert_eq!(Some(&Value::from("client_2")), client_ids.last());
    let Some(Value::List(hostname_suffixes)) = lookup.get("hostname_suffix") else {
        panic!("the lookup has hostname suffixes");
    };
    assert_eq!(1, hostname_suffixes.len());
    assert_eq!(Some(&Value::from("example.com")), hostname_suffixes.first());
}

#[test]
fn query_web_and_app_activity_enabled() {
    let fixture = Fixture::new();
    // Test a valid response that says WAA is enabled.
    fixture.set_response(
        200,
        r#"{"facsSetting":[{
  "dataRecordingEnabled": true
}]}"#,
    );
    assert!(fixture.query_web_and_app_activity_synchronous());
}

#[test]
fn query_web_and_app_activity_disabled() {
    let fixture = Fixture::new();
    // Test a valid response that says WAA is disabled.
    fixture.set_response(
        200,
        r#"{"facsSetting":[{
  "dataRecordingEnabled": false
}]}"#,
    );
    assert!(!fixture.query_web_and_app_activity_synchronous());
}

#[test]
fn query_web_and_app_activity_error() {
    let fixture = Fixture::new();
    fixture.set_response(500, "");
    assert!(!fixture.query_web_and_app_activity_synchronous());
}

#[test]
fn query_web_and_app_activity_malformed_response() {
    let fixture = Fixture::new();
    fixture.set_response(200, "this is not json");
    assert!(!fixture.query_web_and_app_activity_synchronous());
}

#[test]
fn query_web_and_app_activity_misnamed_field() {
    let fixture = Fixture::new();
    // Test a response that contains differently-named response fields.
    fixture.set_response(
        200,
        r#"{"facsSetting":[{
  "dataRecording": true
}]}"#,
    );
    assert!(!fixture.query_web_and_app_activity_synchronous());
}

#[test]
fn expire_history_valid() {
    let fixture = Fixture::new();
    fixture.set_response(200, r#"{"versionInfo": "some_token"}"#);
    assert!(fixture.expire_history_synchronous(&[]));
    assert_eq!("some_token", fixture.service.server_version_info_for_test());
}

#[test]
fn expire_history_valid_no_version_info() {
    let fixture = Fixture::new();
    fixture.set_response(200, "{}");
    // Version info in the response is optional, so this should still succeed.
    assert!(fixture.expire_history_synchronous(&[]));
    assert!(fixture.service.server_version_info_for_test().is_empty());
}

#[test]
fn expire_history_error() {
    let fixture = Fixture::new();
    fixture.set_response(500, "");
    assert!(!fixture.expire_history_synchronous(&[]));
}

#[test]
fn expire_history_malformed_response() {
    let fixture = Fixture::new();
    fixture.set_response(200, "this is not json");
    assert!(!fixture.expire_history_synchronous(&[]));
}

/// Builds a service with the real request path: the fake identity manager and
/// URL loader factory, and the fake sync service with history sync on.
fn real_service(
    identity_manager: Rc<FakeIdentityManager>,
    loaders_created: Rc<Cell<u32>>,
    queue: TaskQueue,
) -> Rc<WebHistoryService<FakeIdentityManager>> {
    WebHistoryService::new(WebHistoryDeps {
        sync_service: Some(Rc::new(FakeSyncService { local_sync: false })),
        identity_manager,
        url_loader_factory: Rc::new(FakeUrlLoaderFactory { loaders_created }),
        clock: Rc::new(test_clock()),
        queue,
        histograms: Histograms::default(),
        environment: Rc::new(FakeEnvironment {
            command_line: CommandLine::from_argv(["chrome"]),
            version: FakeVersion,
        }),
    })
}

#[test]
fn service_is_enabled_from_the_sync_service() {
    let service = real_service(
        Rc::new(FakeIdentityManager::default()),
        Rc::new(Cell::new(0)),
        TaskQueue::default(),
    );
    assert!(service.is_enabled());
}

#[test]
fn request_impl_fetches_a_token_then_sends() {
    let queue = TaskQueue::default();
    let identity_manager = Rc::new(FakeIdentityManager::default());
    let service = real_service(
        identity_manager.clone(),
        Rc::new(Cell::new(0)),
        queue.clone(),
    );

    let result = Rc::new(Cell::new(None));
    let sink = result.clone();
    service.expire_history(
        &[],
        Box::new(move |success| sink.set(Some(success))),
        &annotation(),
    );
    queue.run_until_idle();

    // The request asks for a token for the history consumer, and waits.
    assert_eq!(
        vec![OAuthConsumerId::WebHistoryService],
        *identity_manager.token_requests.borrow()
    );
    assert_eq!(None, result.get());

    // The token arrives, and the request is sent. The URL loader needs the
    // environment of `SimpleURLLoader`, which this test does not set up: the
    // loader fails with no response, and the expiry reports the failure.
    let callback = identity_manager.token_callbacks.borrow_mut().remove(0);
    callback(
        AuthError::default(),
        AccessTokenInfo {
            token: "token-1".to_owned(),
            ..AccessTokenInfo::default()
        },
    );
    queue.run_until_idle();
    assert_eq!(Some(false), result.get());
}

#[test]
fn request_impl_reports_a_token_error() {
    let queue = TaskQueue::default();
    let identity_manager = Rc::new(FakeIdentityManager::default());
    let loaders_created = Rc::new(Cell::new(0));
    let service = real_service(
        identity_manager.clone(),
        loaders_created.clone(),
        queue.clone(),
    );

    let result = Rc::new(Cell::new(None));
    let sink = result.clone();
    service.expire_history(
        &[],
        Box::new(move |success| sink.set(Some(success))),
        &annotation(),
    );
    queue.run_until_idle();

    // The token request fails: the expiry fails without a URL request.
    let callback = identity_manager.token_callbacks.borrow_mut().remove(0);
    callback(
        AuthError::create_request_canceled(),
        AccessTokenInfo::default(),
    );
    queue.run_until_idle();
    assert_eq!(Some(false), result.get());
    assert_eq!(0, loaders_created.get());
}

#[test]
fn observers_are_told_of_deletions() {
    struct Counter {
        deleted: Cell<u32>,
    }
    impl WebHistoryServiceObserver for Counter {
        fn on_web_history_deleted(&mut self) {
            self.deleted.set(self.deleted.get() + 1);
        }
    }

    let fixture = Fixture::new();
    let counter = Rc::new(RefCell::new(Counter {
        deleted: Cell::new(0),
    }));
    let observer: Rc<RefCell<dyn WebHistoryServiceObserver>> = counter.clone();
    fixture.service.add_observer(&observer);
    fixture.set_response(200, "{}");
    assert!(fixture.expire_history_synchronous(&[]));
    assert_eq!(1, counter.borrow().deleted.get());
    assert_eq!(
        1,
        fixture
            .histograms
            .count("History.WebHistoryRequestOutcome.ExpireHistory", 0)
    );
}

#[test]
fn sync_state_changes_update_the_enabled_state() {
    struct Enabled {
        values: RefCell<Vec<bool>>,
    }
    impl WebHistoryServiceObserver for Enabled {
        fn on_web_history_deleted(&mut self) {}
        fn on_web_history_enabled(&mut self, enabled: bool) {
            self.values.borrow_mut().push(enabled);
        }
    }

    let service = real_service(
        Rc::new(FakeIdentityManager::default()),
        Rc::new(Cell::new(0)),
        TaskQueue::default(),
    );
    let observer = Rc::new(RefCell::new(Enabled {
        values: RefCell::new(Vec::new()),
    }));
    let dyn_observer: Rc<RefCell<dyn WebHistoryServiceObserver>> = observer.clone();
    service.add_observer(&dyn_observer);

    service.on_state_changed(&FakeSyncService { local_sync: true });
    assert!(!service.is_enabled());
    service.on_state_changed(&FakeSyncService { local_sync: false });
    assert!(service.is_enabled());
    assert_eq!(vec![false, true], *observer.borrow().values.borrow());
}

#[test]
fn shutdown_stops_observing_the_sync_service() {
    let service = real_service(
        Rc::new(FakeIdentityManager::default()),
        Rc::new(Cell::new(0)),
        TaskQueue::default(),
    );
    service.shutdown();
    service.on_state_changed(&FakeSyncService { local_sync: true });
    assert!(service.is_enabled());
}

/// A request with a canned response, for the functions that read a response.
struct CannedRequest {
    response_code: i32,
    response_body: Vec<u8>,
}

impl Request for CannedRequest {
    fn is_pending(&self) -> bool {
        false
    }
    fn response_code(&self) -> i32 {
        self.response_code
    }
    fn response_body(&self) -> Vec<u8> {
        self.response_body.clone()
    }
    fn set_post_data(&self, _post_data: &[u8]) {}
    fn set_post_data_and_type(&self, _post_data: &[u8], _mime_type: &[u8]) {}
    fn set_user_agent(&self, _user_agent: &[u8]) {}
    fn start(&self) {}
    fn request_id(&self) -> usize {
        self as *const Self as *const () as usize
    }
}

/// The annotation text is the raw string of the C++ `CompleteNetworkTrafficAnnotation`
/// call: the same lines, with the same indentation and no blank lines.
#[test]
fn annotation_proto_is_the_cpp_text() {
    let expected = "\n          semantics {\n            sender: \"Web History\"\n            destination: GOOGLE_OWNED_SERVICE\n            api_service_name: \"footprints-pa.googleapis.com\"\n          }\n          policy {\n            cookies_allowed: NO\n            setting:\n              \"To disable this feature, users can either sign out or disable \"\n              \"history sync via unchecking 'History' setting under 'Advanced \"\n              \"sync settings.\"\n          }";
    assert_eq!(expected, WEB_HISTORY_SERVICE_ANNOTATION_PROTO);
}

#[test]
fn read_response_needs_ok_and_an_object() {
    let object = CannedRequest {
        response_code: 200,
        response_body: br#"{"a":1}"#.to_vec(),
    };
    let dict = read_response(&object).expect("an object");
    assert_eq!(Some(&Value::Int(1)), dict.get("a"));

    let array = CannedRequest {
        response_code: 200,
        response_body: b"[1, 2]".to_vec(),
    };
    assert!(read_response(&array).is_none());

    let error = CannedRequest {
        response_code: 500,
        response_body: b"{}".to_vec(),
    };
    assert!(read_response(&error).is_none());

    let not_utf8 = CannedRequest {
        response_code: 200,
        response_body: vec![b'{', 0xff, b'}'],
    };
    assert!(read_response(&not_utf8).is_none());
}
