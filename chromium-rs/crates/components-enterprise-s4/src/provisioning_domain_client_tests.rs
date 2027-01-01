// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `provisioning_domain_client`, ported from
//! `provisioning_domain_client_unittest.cc`.
//!
//! The fake loader below stands in for `network::TestURLLoaderFactory`. Like
//! `SimpleURLLoader`, it retries a 5xx response while retries are left, and
//! then keeps the request pending. It never runs a completion callback inside
//! `start_download`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_enterprise_s1::enterprise_net_features::{
    get_pvd_fetch_timeout, ENABLE_DYNAMIC_ROUTE_FETCHING, PVD_FETCH_TIMEOUT,
};
use net_base_s2::load_flags::{LOAD_BYPASS_PROXY, LOAD_DISABLE_CERT_NETWORK_FETCHES};
use net_base_s2::net_error_list::{ERR_CONNECTION_FAILED, ERR_INVALID_URL, ERR_TIMED_OUT, OK};
use net_http_s1::http_request_headers::{HttpRequestHeaders, AUTHORIZATION};
use url_parse_s1::gurl;

use crate::provisioning_domain_client::{
    Delegate, FetchCallback, InFlightLoad, ProvisioningDomainClient, ProvisioningDomainClientError,
    ProvisioningDomainClientFetchResult, ProvisioningDomainClientResult, PvdLoadOptions,
    PvdLoadOutcome, PvdRequest, PvdUrlLoader,
};

const TEST_URL_1: &str = "https://example.com/.well-known/pvd";
const TEST_AUTH_HEADER_VALUE: &[u8] = b"Bearer token123";
const TEST_CUSTOM_HEADER_KEY: &[u8] = b"x-custom-header";
const TEST_CUSTOM_HEADER_VALUE: &[u8] = b"custom-val";
const TEST_JSON_RESPONSE_1: &str = r#"{"identifier": "example.com"}"#;

const FETCH_RESULT: &str = "Enterprise.ProvisioningDomainClient.FetchResult";
const NET_ERROR: &str = "Enterprise.ProvisioningDomainClient.NetError";
const HTTP_RESPONSE_CODE: &str = "Enterprise.ProvisioningDomainClient.HttpResponseCode";
const HTTP_LATENCY: &str = "Enterprise.ProvisioningDomainClient.HttpLatency";

const HTTP_OK: i32 = 200;
const HTTP_CREATED: i32 = 201;
const HTTP_NOT_FOUND: i32 = 404;
const HTTP_INTERNAL_SERVER_ERROR: i32 = 500;

fn ms(n: i64) -> TimeDelta {
    TimeDelta::from_millis(n)
}

struct FakeDelegate {
    headers: HttpRequestHeaders,
}

impl Delegate for FakeDelegate {
    fn get_extra_headers(&self) -> HttpRequestHeaders {
        self.headers.clone()
    }
}

struct PendingLoad {
    id: u64,
    request: PvdRequest,
    options: PvdLoadOptions,
    retries_left: u32,
    on_complete: Option<Box<dyn FnOnce(PvdLoadOutcome)>>,
}

#[derive(Default)]
struct LoaderState {
    next_id: u64,
    pending: Vec<PendingLoad>,
}

/// Stands in for `network::TestURLLoaderFactory`.
#[derive(Clone, Default)]
struct FakeLoader(Rc<RefCell<LoaderState>>);

struct FakeHandle {
    id: u64,
    state: Rc<RefCell<LoaderState>>,
}

impl InFlightLoad for FakeHandle {}

impl Drop for FakeHandle {
    fn drop(&mut self) {
        // Cancel: the request is removed, and its callback is dropped unrun.
        let removed = {
            let mut state = self.state.borrow_mut();
            let index = state.pending.iter().position(|load| load.id == self.id);
            index.map(|index| state.pending.remove(index))
        };
        drop(removed);
    }
}

impl PvdUrlLoader for FakeLoader {
    fn start_download(
        &self,
        request: PvdRequest,
        options: PvdLoadOptions,
        on_complete: Box<dyn FnOnce(PvdLoadOutcome)>,
    ) -> Box<dyn InFlightLoad> {
        let id = {
            let mut state = self.0.borrow_mut();
            state.next_id += 1;
            let id = state.next_id;
            state.pending.push(PendingLoad {
                id,
                request,
                options,
                retries_left: options.max_retries,
                on_complete: Some(on_complete),
            });
            id
        };
        Box::new(FakeHandle {
            id,
            state: Rc::clone(&self.0),
        })
    }
}

impl FakeLoader {
    fn num_pending(&self) -> usize {
        self.0.borrow().pending.len()
    }

    fn pending_request(&self, index: usize) -> PvdRequest {
        self.0.borrow().pending[index].request.clone()
    }

    /// `SimulateResponseForPendingRequest(url, body, status)`.
    fn simulate_response(&self, url: &str, body: &str, status: i32) {
        self.complete(
            url,
            PvdLoadOutcome {
                net_error: OK,
                response_code: status,
                body: Some(body.as_bytes().to_vec()),
            },
        );
    }

    /// `SimulateResponseForPendingRequest(url, status with a net error, ...)`.
    fn simulate_network_error(&self, url: &str, net_error: i32) {
        self.complete(
            url,
            PvdLoadOutcome {
                net_error,
                response_code: -1,
                body: None,
            },
        );
    }

    fn complete(&self, url: &str, outcome: PvdLoadOutcome) {
        let callback = {
            let mut state = self.0.borrow_mut();
            let index = state
                .pending
                .iter()
                .position(|load| load.request.url.spec() == url.as_bytes())
                .expect("a pending request for the URL");
            let retry = (500..=599).contains(&outcome.response_code);
            let load = &mut state.pending[index];
            if retry && load.options.retry_on_5xx && load.retries_left > 0 {
                // The loader retries: the request is queued again.
                load.retries_left -= 1;
                return;
            }
            state.pending.remove(index).on_complete
        };
        if let Some(callback) = callback {
            callback(outcome);
        }
    }
}

struct Fixture {
    queue: TaskQueue,
    loader: FakeLoader,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            loader: FakeLoader::default(),
            histograms: Histograms::default(),
        }
    }

    fn client(&self, url: &str, headers: HttpRequestHeaders) -> ProvisioningDomainClient {
        self.client_with_features(url, headers, FeatureList::default())
    }

    fn client_with_features(
        &self,
        url: &str,
        headers: HttpRequestHeaders,
        features: FeatureList,
    ) -> ProvisioningDomainClient {
        ProvisioningDomainClient::new(
            gurl(url),
            Rc::new(FakeDelegate { headers }),
            Rc::new(self.loader.clone()),
            self.queue.clone(),
            self.histograms.clone(),
            features,
        )
    }

    fn assert_unique(&self, name: &str, sample: i64) {
        assert_eq!(1, self.histograms.total(name), "total for {name}");
        assert_eq!(1, self.histograms.count(name, sample), "sample for {name}");
    }

    fn assert_total(&self, name: &str, total: usize) {
        assert_eq!(total, self.histograms.total(name), "total for {name}");
    }
}

type Slot = Rc<RefCell<Option<ProvisioningDomainClientResult>>>;

fn new_slot() -> Slot {
    Rc::new(RefCell::new(None))
}

fn callback_into(slot: &Slot) -> FetchCallback {
    let slot = Rc::clone(slot);
    Box::new(move |result| *slot.borrow_mut() = Some(result))
}

fn take(slot: &Slot) -> Option<ProvisioningDomainClientResult> {
    slot.borrow_mut().take()
}

/// `ExpectFetchTimesOutAfter`.
fn expect_fetch_times_out_after(
    fixture: &Fixture,
    client: &ProvisioningDomainClient,
    slot: &Slot,
    remaining_delay: TimeDelta,
    expected_total_latency: TimeDelta,
) {
    fixture.queue.fast_forward_by(remaining_delay - ms(1));
    assert!(client.is_fetching());
    assert!(take(slot).is_none());

    fixture.queue.fast_forward_by(ms(1));
    let result = take(slot).expect("the fetch timed out");
    assert!(!client.is_fetching());
    assert_eq!(
        Err(ProvisioningDomainClientError {
            net_error: ERR_TIMED_OUT,
            response_code: -1,
        }),
        result
    );
    fixture.assert_unique(
        FETCH_RESULT,
        ProvisioningDomainClientFetchResult::NetError as i64,
    );
    fixture.assert_unique(NET_ERROR, -i64::from(ERR_TIMED_OUT));
    fixture.assert_unique(HTTP_LATENCY, expected_total_latency.in_millis());
}

fn fetch_with_simulated_response(
    fixture: &Fixture,
    url: &str,
    access_token: Option<&str>,
    body: &str,
    status: i32,
) -> ProvisioningDomainClientResult {
    let client = fixture.client(url, HttpRequestHeaders::new());
    let slot = new_slot();
    client.fetch(access_token, callback_into(&slot));
    if fixture.loader.num_pending() > 0 {
        fixture.loader.simulate_response(url, body, status);
    }
    take(&slot).expect("a result")
}

#[test]
fn successful_fetch_with_headers() {
    let fixture = Fixture::new();
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(TEST_CUSTOM_HEADER_KEY, TEST_CUSTOM_HEADER_VALUE);
    let client = fixture.client(TEST_URL_1, headers);

    let slot = new_slot();
    client.fetch(Some("token123"), callback_into(&slot));

    assert!(client.is_fetching());
    assert_eq!(1, fixture.loader.num_pending());

    let pending = fixture.loader.pending_request(0);
    assert_eq!(TEST_URL_1.as_bytes(), pending.url.spec());
    assert_ne!(0, pending.load_flags & LOAD_BYPASS_PROXY);
    assert_ne!(0, pending.load_flags & LOAD_DISABLE_CERT_NETWORK_FETCHES);
    assert_eq!(
        Some(TEST_AUTH_HEADER_VALUE.to_vec()),
        pending.headers.get_header(AUTHORIZATION)
    );
    assert_eq!(
        Some(TEST_CUSTOM_HEADER_VALUE.to_vec()),
        pending.headers.get_header(TEST_CUSTOM_HEADER_KEY)
    );

    fixture.queue.fast_forward_by(ms(75));
    fixture
        .loader
        .simulate_response(TEST_URL_1, TEST_JSON_RESPONSE_1, HTTP_OK);

    let result = take(&slot).expect("a result");
    assert!(!client.is_fetching());
    assert_eq!(Ok(TEST_JSON_RESPONSE_1.as_bytes().to_vec()), result);
    fixture.assert_unique(
        FETCH_RESULT,
        ProvisioningDomainClientFetchResult::Success as i64,
    );
    fixture.assert_unique(HTTP_LATENCY, 75);
}

#[test]
fn http_201_created_returns_success() {
    let fixture = Fixture::new();
    let result = fetch_with_simulated_response(
        &fixture,
        TEST_URL_1,
        None,
        TEST_JSON_RESPONSE_1,
        HTTP_CREATED,
    );

    assert_eq!(Ok(TEST_JSON_RESPONSE_1.as_bytes().to_vec()), result);
    fixture.assert_unique(
        FETCH_RESULT,
        ProvisioningDomainClientFetchResult::Success as i64,
    );
}

#[test]
fn http_404_error_with_body_returns_error() {
    let fixture = Fixture::new();
    let result = fetch_with_simulated_response(
        &fixture,
        TEST_URL_1,
        None,
        r#"{"error": "not_found"}"#,
        HTTP_NOT_FOUND,
    );

    assert_eq!(
        Err(ProvisioningDomainClientError {
            net_error: OK,
            response_code: HTTP_NOT_FOUND,
        }),
        result
    );
    fixture.assert_unique(
        FETCH_RESULT,
        ProvisioningDomainClientFetchResult::HttpError as i64,
    );
    fixture.assert_unique(HTTP_RESPONSE_CODE, i64::from(HTTP_NOT_FOUND));
    fixture.assert_total(HTTP_LATENCY, 1);
}

#[test]
fn network_error_returns_net_error() {
    let fixture = Fixture::new();
    let client = fixture.client(TEST_URL_1, HttpRequestHeaders::new());

    let slot = new_slot();
    client.fetch(None, callback_into(&slot));

    assert_eq!(1, fixture.loader.num_pending());
    fixture.queue.fast_forward_by(ms(40));
    fixture
        .loader
        .simulate_network_error(TEST_URL_1, ERR_CONNECTION_FAILED);

    let result = take(&slot).expect("a result");
    assert!(!client.is_fetching());
    assert_eq!(
        Err(ProvisioningDomainClientError {
            net_error: ERR_CONNECTION_FAILED,
            response_code: -1,
        }),
        result
    );
    fixture.assert_unique(
        FETCH_RESULT,
        ProvisioningDomainClientFetchResult::NetError as i64,
    );
    fixture.assert_unique(NET_ERROR, -i64::from(ERR_CONNECTION_FAILED));
    fixture.assert_unique(HTTP_LATENCY, 40);
}

#[test]
fn http_500_retries_and_succeeds() {
    let fixture = Fixture::new();
    let client = fixture.client(TEST_URL_1, HttpRequestHeaders::new());

    let slot = new_slot();
    client.fetch(None, callback_into(&slot));

    // The 500 response triggers a retry, which is queued again.
    assert_eq!(1, fixture.loader.num_pending());
    fixture.queue.fast_forward_by(ms(60));
    fixture
        .loader
        .simulate_response(TEST_URL_1, "", HTTP_INTERNAL_SERVER_ERROR);

    // The retry is answered with 200 OK.
    assert_eq!(1, fixture.loader.num_pending());
    fixture.queue.fast_forward_by(ms(90));
    fixture
        .loader
        .simulate_response(TEST_URL_1, TEST_JSON_RESPONSE_1, HTTP_OK);

    let result = take(&slot).expect("a result");
    assert!(!client.is_fetching());
    assert_eq!(Ok(TEST_JSON_RESPONSE_1.as_bytes().to_vec()), result);
    fixture.assert_unique(
        FETCH_RESULT,
        ProvisioningDomainClientFetchResult::Success as i64,
    );
    fixture.assert_unique(HTTP_LATENCY, 150);
}

#[test]
fn invalid_url_returns_error_immediately() {
    let fixture = Fixture::new();
    let client = fixture.client("invalid_url", HttpRequestHeaders::new());

    let slot = new_slot();
    client.fetch(None, callback_into(&slot));

    let result = take(&slot).expect("a result at once");
    assert!(!client.is_fetching());
    assert_eq!(
        Err(ProvisioningDomainClientError {
            net_error: ERR_INVALID_URL,
            response_code: -1,
        }),
        result
    );
    assert_eq!(0, fixture.loader.num_pending());
    fixture.assert_unique(
        FETCH_RESULT,
        ProvisioningDomainClientFetchResult::NetError as i64,
    );
    fixture.assert_unique(NET_ERROR, -i64::from(ERR_INVALID_URL));
    fixture.assert_total(HTTP_LATENCY, 0);
}

#[test]
fn concurrent_fetches_reuse_in_flight_request() {
    let fixture = Fixture::new();
    let client = fixture.client(TEST_URL_1, HttpRequestHeaders::new());

    let slot1 = new_slot();
    let slot2 = new_slot();
    client.fetch(None, callback_into(&slot1));

    assert!(client.is_fetching());
    assert_eq!(1, fixture.loader.num_pending());

    fixture.queue.fast_forward_by(ms(20));

    // The second fetch waits for the first request, and starts no loader.
    client.fetch(None, callback_into(&slot2));

    assert!(client.is_fetching());
    assert_eq!(1, fixture.loader.num_pending());

    fixture.queue.fast_forward_by(ms(55));
    fixture
        .loader
        .simulate_response(TEST_URL_1, TEST_JSON_RESPONSE_1, HTTP_OK);

    let result1 = take(&slot1).expect("the first result");
    let result2 = take(&slot2).expect("the second result");
    assert!(!client.is_fetching());
    assert_eq!(Ok(TEST_JSON_RESPONSE_1.as_bytes().to_vec()), result1);
    assert_eq!(Ok(TEST_JSON_RESPONSE_1.as_bytes().to_vec()), result2);
    fixture.assert_unique(HTTP_LATENCY, 75);
}

#[test]
fn cancel_does_not_record_http_latency() {
    let fixture = Fixture::new();
    let client = fixture.client(TEST_URL_1, HttpRequestHeaders::new());

    let called = Rc::new(RefCell::new(false));
    let flag = Rc::clone(&called);
    client.fetch(None, Box::new(move |_result| *flag.borrow_mut() = true));
    assert_eq!(1, fixture.loader.num_pending());

    fixture.queue.fast_forward_by(ms(50));
    client.cancel();
    assert!(!client.is_fetching());
    assert!(!*called.borrow());

    // Going past the timeout must not fire the timeout or the latency check.
    fixture
        .queue
        .fast_forward_by(get_pvd_fetch_timeout(&FeatureList::default()));
    assert!(!*called.borrow());
    fixture.assert_total(FETCH_RESULT, 0);
    fixture.assert_total(HTTP_LATENCY, 0);
}

#[test]
fn fetch_times_out_with_default_and_custom_param() {
    assert_eq!("pvd_fetch_timeout", PVD_FETCH_TIMEOUT.name);

    // Case 1: the default timeout.
    {
        let fixture = Fixture::new();
        let client = fixture.client(TEST_URL_1, HttpRequestHeaders::new());
        let slot = new_slot();
        client.fetch(None, callback_into(&slot));
        assert_eq!(1, fixture.loader.num_pending());
        assert!(client.is_fetching());

        let timeout = get_pvd_fetch_timeout(&FeatureList::default());
        expect_fetch_times_out_after(&fixture, &client, &slot, timeout, timeout);
    }

    // Case 2: a custom `pvd_fetch_timeout` feature param.
    {
        let fixture = Fixture::new();
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_DYNAMIC_ROUTE_FETCHING, true);
        features.set_param(&ENABLE_DYNAMIC_ROUTE_FETCHING, PVD_FETCH_TIMEOUT.name, "5s");
        let client = fixture.client_with_features(TEST_URL_1, HttpRequestHeaders::new(), features);
        let slot = new_slot();
        client.fetch(None, callback_into(&slot));
        assert_eq!(1, fixture.loader.num_pending());

        expect_fetch_times_out_after(
            &fixture,
            &client,
            &slot,
            TimeDelta::from_secs(5),
            TimeDelta::from_secs(5),
        );
    }

    // Case 3: a timeout that is not positive gives the default.
    {
        let fixture = Fixture::new();
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_DYNAMIC_ROUTE_FETCHING, true);
        features.set_param(&ENABLE_DYNAMIC_ROUTE_FETCHING, PVD_FETCH_TIMEOUT.name, "0s");
        let client =
            fixture.client_with_features(TEST_URL_1, HttpRequestHeaders::new(), features.clone());
        let slot = new_slot();
        client.fetch(None, callback_into(&slot));
        assert_eq!(1, fixture.loader.num_pending());

        let default_timeout = PVD_FETCH_TIMEOUT.default;
        assert_eq!(default_timeout, get_pvd_fetch_timeout(&features));
        expect_fetch_times_out_after(&fixture, &client, &slot, default_timeout, default_timeout);
    }
}

#[test]
fn fetch_total_timeout_bounds_retries_on_slow_5xx() {
    let fixture = Fixture::new();
    let client = fixture.client(TEST_URL_1, HttpRequestHeaders::new());
    let slot = new_slot();
    client.fetch(None, callback_into(&slot));
    assert_eq!(1, fixture.loader.num_pending());

    let timeout = get_pvd_fetch_timeout(&FeatureList::default());
    let first_attempt_elapsed = TimeDelta::from_secs(8);
    assert!(first_attempt_elapsed < timeout);

    // A slow 500 on the first attempt triggers a retry. The remaining budget
    // still bounds the fetch, so the total stays at the timeout.
    fixture.queue.fast_forward_by(first_attempt_elapsed);
    fixture
        .loader
        .simulate_response(TEST_URL_1, "", HTTP_INTERNAL_SERVER_ERROR);
    assert_eq!(1, fixture.loader.num_pending());
    assert!(client.is_fetching());

    expect_fetch_times_out_after(
        &fixture,
        &client,
        &slot,
        timeout - first_attempt_elapsed,
        timeout,
    );
}
