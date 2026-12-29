// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `hash_realtime_service_unittest.cc`.
//!
//! The fixture replaces the C++ fakes: [`FakeNetworkContext`] answers the
//! Oblivious HTTP requests on the task queue, [`FakeOhttpKeyService`] gives the
//! key, and [`MockWebUi`] records the WebUI calls. The histogram tester is
//! [`Fixture::samples`], which counts the samples since the last
//! [`Fixture::reset_metrics`].

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::oblivious_http_request::{
    ObliviousHttpClient, ObliviousHttpCompletionResult, ObliviousHttpResponse,
};
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    FullHash, FullHash_FullHashDetail, SearchHashesRequest, SearchHashesResponse, ThreatAttribute,
    ThreatType,
};
use components_prefs_s2::threat_enums::SbThreatType;
use components_safe_browsing_s2::features::HASH_PREFIX_REAL_TIME_LOOKUPS;
use components_safe_browsing_s3::hash_realtime_utils;
use components_safe_browsing_s4::sb_protocol_manager_util::SbProtocolManagerUtil;
use components_safe_browsing_s5::v5_search_hashes_cache::V5SearchHashesCache;
use crypto_s1::reference::ReferencePrimitives;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::net_error_list::ERR_FAILED;
use url_s2::gurl::GURL;

use super::{
    HashRealTimeDeps, HashRealTimeService, HprtLookupResponseCallback, ObliviousHttpNetworkContext,
    OhttpKeyServiceApi, OhttpRequest, OperationOutcome, WebUiDelegate,
};

const URL_WITH_MATCHING_HASH_PREFIX_1: &str = "https://example.a23549";
const URL_WITH_MATCHING_HASH_PREFIX_2: &str = "https://example.a3945";
const TEST_RELAY_URL: &str = "https://ohttp.endpoint.test/";
const OHTTP_KEY: &[u8] = b"TestOhttpKey";
const SB_V5_PREFIX: &str = "https://safebrowsing.googleapis.com/v5";

/// The names that [`Fixture::reset_metrics`] forgets. These are all the
/// histograms that the service records.
const METRIC_NAMES: &[&str] = &[
    "SafeBrowsing.HPRT.GetCache.Time",
    "SafeBrowsing.HPRT.CacheHitAllPrefixes",
    "SafeBrowsing.HPRT.BackoffState",
    "SafeBrowsing.HPRT.BackoffEnabled.Network.Result.WhenEnteredBackoff",
    "SafeBrowsing.HPRT.BackoffEnabled.OperationOutcome.WhenEnteredBackoff",
    "SafeBrowsing.HPRT.Request.CountOfPrefixes",
    "SafeBrowsing.HPRT.HasOhttpKey",
    "SafeBrowsing.HPRT.Network.Time",
    "SafeBrowsing.HPRT.Network.Time.Hash",
    "SafeBrowsing.HPRT.Network.Time.Success",
    "SafeBrowsing.HPRT.Network.Time.Failure",
    "SafeBrowsing.HPRT.Network.Time.Hash.Success",
    "SafeBrowsing.HPRT.Network.Time.Hash.Failure",
    "SafeBrowsing.HPRT.Network.Result",
    "SafeBrowsing.HPRT.Network.Result.WhenEnteringBackoff",
    "SafeBrowsing.HPRT.Network.InnerResponseResult",
    "SafeBrowsing.HPRT.Network.OuterResponseResult",
    "SafeBrowsing.HPRT.Network.NetErrorResult",
    "SafeBrowsing.HPRT.FailedNetResultIsFromEarlyOhttpClientDestruct",
    "SafeBrowsing.HPRT.FoundUnmatchedFullHashes",
    "SafeBrowsing.HPRT.ThreatInfoSize",
    "SafeBrowsing.HPRT.OperationOutcome",
    "SafeBrowsing.HPRT.OperationOutcome.Regular",
    "SafeBrowsing.HPRT.OperationOutcome.WhenEnteringBackoff",
];

/// The fake network context. `GetViaObliviousHttp` answers with the response
/// that was added for the request URL. The answer reaches the client on the
/// task queue, as a mojo message does.
struct FakeNetworkContext {
    queue: TaskQueue,
    responses: RefCell<HashMap<String, FakeResponse>>,
    total_requests: Cell<usize>,
    interceptor: RefCell<Option<Interceptor>>,
    /// The time, in milliseconds of the queue, before the completion arrives.
    completion_delay_ms: Cell<i64>,
}

#[derive(Clone, Default)]
struct FakeResponse {
    body: Vec<u8>,
    net_error: Option<i32>,
    outer_response_error_code: Option<i32>,
    inner_response_code: Option<i32>,
}

impl FakeNetworkContext {
    fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            responses: RefCell::new(HashMap::new()),
            total_requests: Cell::new(0),
            interceptor: RefCell::new(None),
            completion_delay_ms: Cell::new(0),
        }
    }

    fn add_response(
        &self,
        resource_url: &str,
        body: &[u8],
        net_error: Option<i32>,
        outer_response_error_code: Option<i32>,
        inner_response_code: Option<i32>,
    ) {
        self.responses.borrow_mut().insert(
            resource_url.to_string(),
            FakeResponse {
                body: body.to_vec(),
                net_error,
                outer_response_error_code,
                inner_response_code,
            },
        );
    }

    fn set_interceptor(&self, interceptor: Interceptor) {
        *self.interceptor.borrow_mut() = Some(interceptor);
    }
}

impl ObliviousHttpNetworkContext for FakeNetworkContext {
    fn get_via_oblivious_http(&self, request: OhttpRequest, client: Weak<dyn ObliviousHttpClient>) {
        self.total_requests.set(self.total_requests.get() + 1);
        if let Some(interceptor) = self.interceptor.borrow().as_ref() {
            interceptor(&request);
        }
        let response = self
            .responses
            .borrow()
            .get(&request.resource_url.url)
            .cloned();
        let Some(response) = response else {
            panic!("no response for {}", request.resource_url.url);
        };
        let status = if let Some(net_error) = response.net_error {
            ObliviousHttpCompletionResult::NetError(net_error)
        } else if let Some(code) = response.outer_response_error_code {
            ObliviousHttpCompletionResult::OuterResponseErrorCode(code)
        } else {
            ObliviousHttpCompletionResult::InnerResponse(ObliviousHttpResponse {
                response_code: response.inner_response_code.unwrap_or(200),
                headers: HttpResponseHeaders::default(),
                response_body: response.body,
            })
        };
        let complete = move || {
            if let Some(client) = client.upgrade() {
                client.on_completed(status);
            }
        };
        let delay_ms = self.completion_delay_ms.get();
        if delay_ms > 0 {
            self.queue
                .post_delayed(TimeDelta::from_millis(delay_ms), complete);
        } else {
            self.queue.post(complete);
        }
    }
}

/// The fake OHTTP key service, which answers with a fixed key.
struct FakeOhttpKeyService {
    key: RefCell<Option<Vec<u8>>>,
    lookup_response_notified: Cell<bool>,
}

impl OhttpKeyServiceApi for FakeOhttpKeyService {
    fn get_ohttp_key(&self, callback: super::GetOhttpKeyCallback) {
        callback(self.key.borrow().clone());
    }

    fn notify_lookup_response(&self, _key: &[u8], _response_code: i32) {
        self.lookup_response_notified.set(true);
    }
}

/// The WebUI mock. Each ping gets the next token, unless `ping_result` is set.
struct MockWebUi {
    token_counter: Cell<i32>,
    /// The results of the next pings, in order. Once they are used up, each
    /// ping gets the next token.
    ping_results: RefCell<VecDeque<Option<i32>>>,
    pings: RefCell<Vec<PingRecord>>,
    responses: RefCell<Vec<i32>>,
}

impl MockWebUi {
    fn new() -> Self {
        Self {
            token_counter: Cell::new(0),
            ping_results: RefCell::new(VecDeque::new()),
            pings: RefCell::new(Vec::new()),
            responses: RefCell::new(Vec::new()),
        }
    }

    /// `GetNextToken()`.
    fn get_next_token(&self) -> i32 {
        self.token_counter.set(self.token_counter.get() + 1);
        self.token_counter.get()
    }
}

impl WebUiDelegate for MockWebUi {
    fn add_to_hprt_lookup_pings(
        &self,
        _inner_request: &mut SearchHashesRequest,
        relay_url_spec: String,
        ohttp_key: Vec<u8>,
    ) -> Option<i32> {
        let token = match self.ping_results.borrow_mut().pop_front() {
            Some(result) => result,
            None => Some(self.get_next_token()),
        };
        self.pings
            .borrow_mut()
            .push((relay_url_spec, ohttp_key, token));
        token
    }

    fn add_to_hprt_lookup_responses(&self, token: i32, _response: &mut SearchHashesResponse) {
        self.responses.borrow_mut().push(token);
    }
}

/// The interceptor of the requests of the fake network context.
type Interceptor = Box<dyn Fn(&OhttpRequest)>;
/// A WebUI ping: `(relay_url_spec, ohttp_key, returned_token)`.
type PingRecord = (String, Vec<u8>, Option<i32>);
/// The hash prefixes and full hashes of a URL, as the cache wants them.
type FullHashesOfUrl = Box<dyn Fn(&GURL) -> Vec<Vec<u8>>>;
/// A case of `test_lookup_one_hash`: the response threat type, its attributes,
/// the expected threat type and the expected threat info size.
type LookupCase = (Option<i32>, Option<Vec<i32>>, SbThreatType, i64);

/// The result of a lookup: `(is_lookup_successful, sb_threat_type)`.
type LookupResult = Rc<RefCell<Option<(bool, Option<SbThreatType>)>>>;

/// The callback of a lookup, and the slot where its result is put.
fn lookup_callback() -> (HprtLookupResponseCallback, LookupResult) {
    let slot: LookupResult = Rc::new(RefCell::new(None));
    let writer = Rc::clone(&slot);
    (
        Box::new(move |ok, threat| {
            *writer.borrow_mut() = Some((ok, threat));
        }),
        slot,
    )
}

/// The fixture of `HashRealTimeServiceTest`.
struct Fixture {
    queue: TaskQueue,
    histograms: Histograms,
    baseline: RefCell<HashMap<&'static str, usize>>,
    features: FeatureList,
    primitives: Rc<ReferencePrimitives>,
    suffix_set: Rc<RuleList>,
    network: Rc<FakeNetworkContext>,
    key_service: Rc<FakeOhttpKeyService>,
    webui: Option<Rc<MockWebUi>>,
    cache: Option<Rc<RefCell<V5SearchHashesCache>>>,
    service: Option<HashRealTimeService>,
}

impl Fixture {
    /// `HashRealTimeServiceTest`, with the cache and the WebUI delegate.
    fn new() -> Self {
        Self::build(true, true)
    }

    fn build(include_cache: bool, include_web_ui_delegate: bool) -> Self {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let mut features = FeatureList::default();
        features.set_enabled(&HASH_PREFIX_REAL_TIME_LOOKUPS, true);
        features.set_param(
            &HASH_PREFIX_REAL_TIME_LOOKUPS,
            "SafeBrowsingHashPrefixRealTimeLookupsRelayUrl",
            TEST_RELAY_URL,
        );
        let primitives = Rc::new(ReferencePrimitives);
        let suffix_set = Rc::new(RuleList::new(
            &["com", "net", "org", "edu", "uk", "co.uk", "ca"],
            &["appspot.com"],
        ));
        let network = Rc::new(FakeNetworkContext::new(queue.clone()));
        let key_service = Rc::new(FakeOhttpKeyService {
            key: RefCell::new(Some(OHTTP_KEY.to_vec())),
            lookup_response_notified: Cell::new(false),
        });
        let webui = include_web_ui_delegate.then(|| Rc::new(MockWebUi::new()));
        let cache = include_cache.then(|| {
            let url_features = features.clone();
            let url_primitives = Rc::clone(&primitives);
            let url_suffix_set = Rc::clone(&suffix_set);
            let to_full_hashes: FullHashesOfUrl = Box::new(move |url| {
                let mut full_hashes = Vec::new();
                SbProtocolManagerUtil::url_to_full_hashes(
                    &url_features,
                    url_primitives.as_ref(),
                    url,
                    &mut full_hashes,
                    url_suffix_set.as_ref(),
                );
                full_hashes
            });
            Rc::new(RefCell::new(V5SearchHashesCache::new_with_task_queue(
                queue.clone(),
                features.clone(),
                histograms.clone(),
                to_full_hashes,
                Box::new(hash_realtime_utils::is_hash_detail_relevant),
                false,
                "",
            )))
        });
        let mut fixture = Self {
            queue,
            histograms,
            baseline: RefCell::new(HashMap::new()),
            features,
            primitives,
            suffix_set,
            network,
            key_service,
            webui,
            cache,
            service: None,
        };
        fixture.create_hash_real_time_service();
        fixture.reset_metrics();
        fixture
    }

    /// `CreateHashRealTimeService`.
    fn create_hash_real_time_service(&mut self) {
        let network = Rc::clone(&self.network);
        let get_network_context: Rc<dyn Fn() -> Rc<dyn ObliviousHttpNetworkContext>> =
            Rc::new(move || Rc::clone(&network) as Rc<dyn ObliviousHttpNetworkContext>);
        let deps = HashRealTimeDeps {
            features: self.features.clone(),
            histograms: self.histograms.clone(),
            primitives: Rc::clone(&self.primitives) as Rc<dyn crypto_s1::primitives::Primitives>,
            suffix_set: Rc::clone(&self.suffix_set)
                as Rc<dyn net_base_s1::registry_controlled_domain::SuffixSet>,
            url_functions: url_parse_s1::Url::default(),
            task_queue: self.queue.clone(),
            api_key: String::new(),
        };
        let webui: Option<Rc<dyn WebUiDelegate>> = self
            .webui
            .as_ref()
            .map(|w| Rc::clone(w) as Rc<dyn WebUiDelegate>);
        let key_service: Rc<dyn OhttpKeyServiceApi> =
            Rc::clone(&self.key_service) as Rc<dyn OhttpKeyServiceApi>;
        self.service = Some(HashRealTimeService::new(
            deps,
            get_network_context,
            self.cache.clone(),
            Some(key_service),
            webui,
            "Regular",
        ));
    }

    /// Forgets the WebUI calls so far. The C++ `EXPECT_CALL`s count only the
    /// calls made after they are set.
    fn clear_webui(&self) {
        if let Some(webui) = &self.webui {
            webui.pings.borrow_mut().clear();
            webui.responses.borrow_mut().clear();
        }
    }

    /// `ohttp_key_service_->SetOhttpKey`.
    fn set_ohttp_key(&self, key: Option<Vec<u8>>) {
        *self.key_service.key.borrow_mut() = key;
    }

    fn service(&self) -> &HashRealTimeService {
        self.service.as_ref().expect("service")
    }

    /// `Shutdown` and destruction, as in `TearDown`.
    fn tear_down(&mut self) {
        if let Some(service) = self.service.take() {
            service.shutdown();
        }
        self.cache = None;
    }

    /// Runs the queue until it is idle. The C++ `TestFuture::Wait` and
    /// `RunUntilIdle`.
    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }

    /// `ResetMetrics`: forgets the samples that were recorded so far.
    fn reset_metrics(&self) {
        let mut baseline = self.baseline.borrow_mut();
        for name in METRIC_NAMES {
            baseline.insert(name, self.histograms.samples(name).len());
        }
    }

    /// The samples of `name` since the last `reset_metrics`.
    fn samples(&self, name: &str) -> Vec<i64> {
        let all = self.histograms.samples(name);
        let start = self
            .baseline
            .borrow()
            .iter()
            .find(|(metric, _)| **metric == name)
            .map_or(0, |(_, len)| *len);
        all.get(start..).map_or_else(Vec::new, <[i64]>::to_vec)
    }

    /// `ExpectUniqueSample`: exactly one sample, with this value.
    fn expect_unique_sample(&self, name: &str, sample: i64) {
        assert_eq!(self.samples(name), vec![sample], "histogram {name}");
    }

    /// `ExpectTotalCount`.
    fn expect_total_count(&self, name: &str, count: usize) {
        assert_eq!(self.samples(name).len(), count, "histogram {name}");
    }

    fn url_to_full_hashes(&self, url: &GURL) -> Vec<Vec<u8>> {
        let mut full_hashes = Vec::new();
        SbProtocolManagerUtil::url_to_full_hashes(
            &self.features,
            self.primitives.as_ref(),
            url,
            &mut full_hashes,
            self.suffix_set.as_ref(),
        );
        full_hashes
    }

    fn url_to_single_full_hash(&self, url: &GURL) -> Vec<u8> {
        let full_hashes = self.url_to_full_hashes(url);
        assert_eq!(full_hashes.len(), 1);
        full_hashes[0].clone()
    }

    fn url_to_hash_prefixes(&self, url: &GURL) -> Vec<Vec<u8>> {
        self.url_to_full_hashes(url)
            .iter()
            .map(|full_hash| SbProtocolManagerUtil::get_hash_prefix(full_hash))
            .collect()
    }

    fn url_to_hash_prefixes_as_set(&self, url: &GURL) -> BTreeSet<Vec<u8>> {
        self.url_to_hash_prefixes(url).into_iter().collect()
    }

    fn url_to_single_hash_prefix(&self, url: &GURL) -> Vec<u8> {
        let hash_prefixes = self.url_to_hash_prefixes(url);
        assert_eq!(hash_prefixes.len(), 1);
        hash_prefixes[0].clone()
    }

    /// `GetExpectedRequestUrl`.
    fn expected_request_url(&self, request: &SearchHashesRequest) -> String {
        let encoded = chromium_base::strings::base64url_encode(
            &chromium_proto::wire::Message::encode(request),
            true,
        );
        format!("{SB_V5_PREFIX}/hashes:search?$req={encoded}&$ct=application/x-protobuf")
    }

    /// `SetUpLookupResponse`: a response with `full_hashes` and a cache
    /// duration of 300 seconds.
    fn set_up_lookup_response(&self, request_url: &str, full_hashes: Vec<FullHash>) {
        let response = SearchHashesResponse {
            full_hashes,
            cache_duration: Some(chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::Duration {
                seconds: 300,
                nanos: 0,
                unknown_fields: Vec::new(),
            }),
            unknown_fields: Vec::new(),
        };
        let body = chromium_proto::wire::Message::encode(&response);
        self.network
            .add_response(request_url, &body, None, None, None);
    }

    /// `CreateFullHashProto`.
    fn create_full_hash_proto(
        threat_types: &[i32],
        full_hash: Vec<u8>,
        threat_attributes: Option<Vec<Vec<i32>>>,
    ) -> FullHash {
        if let Some(attributes) = &threat_attributes {
            assert_eq!(attributes.len(), threat_types.len());
        }
        let full_hash_details = threat_types
            .iter()
            .enumerate()
            .map(|(i, threat_type)| FullHash_FullHashDetail {
                threat_type: ThreatType(*threat_type),
                attributes: threat_attributes
                    .as_ref()
                    .map(|attributes| {
                        attributes[i]
                            .iter()
                            .map(|attribute| ThreatAttribute(*attribute))
                            .collect()
                    })
                    .unwrap_or_default(),
                unknown_fields: Vec::new(),
            })
            .collect();
        FullHash {
            full_hash,
            full_hash_details,
            unknown_fields: Vec::new(),
        }
    }

    /// `StartSuccessRequest`: checks the request, then starts the lookup.
    fn start_success_request(
        &self,
        url: &GURL,
        cached_hash_prefixes: &BTreeSet<Vec<u8>>,
        response_callback: HprtLookupResponseCallback,
        response_full_hashes: Vec<FullHash>,
    ) {
        let mut request = SearchHashesRequest {
            hash_prefixes: Vec::new(),
            unknown_fields: Vec::new(),
        };
        for hash_prefix in self.url_to_hash_prefixes_as_set(url) {
            if !cached_hash_prefixes.contains(&hash_prefix) {
                request.hash_prefixes.push(hash_prefix);
            }
        }
        let expected_url = self.expected_request_url(&request);
        let expected_url_for_check = expected_url.clone();
        self.network.set_interceptor(Box::new(move |ohttp_request| {
            assert_eq!(ohttp_request.method, "GET");
            assert_eq!(ohttp_request.relay_url.url, TEST_RELAY_URL);
            assert_eq!(ohttp_request.resource_url.url, expected_url_for_check);
            assert_eq!(ohttp_request.key_config, OHTTP_KEY);
            assert_eq!(
                ohttp_request.timeout_duration,
                Some(TimeDelta::from_secs(3))
            );
        }));
        self.set_up_lookup_response(&expected_url, response_full_hashes);
        self.service()
            .start_lookup(url, response_callback, self.queue.clone());
    }

    /// `WaitForUnsuccessfulHashRealtimeLookup`.
    fn wait_for_unsuccessful(&self, result: &LookupResult) {
        self.run_until_idle();
        let result = result.borrow();
        let (ok, threat) = result.as_ref().expect("lookup callback");
        assert!(!ok);
        assert_eq!(*threat, None);
    }

    /// `WaitForSuccessfulHashRealtimeLookup`.
    fn wait_for_successful(&self, result: &LookupResult, expected_threat_type: SbThreatType) {
        self.run_until_idle();
        let result = result.borrow();
        let (ok, threat) = result.as_ref().expect("lookup callback");
        assert!(*ok);
        assert_eq!(*threat, Some(expected_threat_type));
    }

    /// `CheckPreRequestMetrics`.
    fn check_pre_request_metrics(
        &self,
        expect_cache_hit_all_prefixes: bool,
        expected_backoff_mode_status: bool,
        expected_when_entered_backoff_network_result: Option<i32>,
        expected_when_entered_backoff_operation_outcome: Option<OperationOutcome>,
    ) {
        self.expect_total_count("SafeBrowsing.HPRT.GetCache.Time", 1);
        self.expect_unique_sample(
            "SafeBrowsing.HPRT.CacheHitAllPrefixes",
            i64::from(expect_cache_hit_all_prefixes),
        );
        if expect_cache_hit_all_prefixes {
            self.expect_total_count("SafeBrowsing.HPRT.BackoffState", 0);
        } else {
            self.expect_unique_sample(
                "SafeBrowsing.HPRT.BackoffState",
                i64::from(expected_backoff_mode_status),
            );
        }
        match expected_when_entered_backoff_network_result {
            Some(result) => self.expect_unique_sample(
                "SafeBrowsing.HPRT.BackoffEnabled.Network.Result.WhenEnteredBackoff",
                i64::from(result),
            ),
            None => self.expect_total_count(
                "SafeBrowsing.HPRT.BackoffEnabled.Network.Result.WhenEnteredBackoff",
                0,
            ),
        }
        match expected_when_entered_backoff_operation_outcome {
            Some(outcome) => self.expect_unique_sample(
                "SafeBrowsing.HPRT.BackoffEnabled.OperationOutcome.WhenEnteredBackoff",
                outcome.as_histogram_value(),
            ),
            None => self.expect_total_count(
                "SafeBrowsing.HPRT.BackoffEnabled.OperationOutcome.WhenEnteredBackoff",
                0,
            ),
        }
    }

    /// `CheckPostSuccessfulRequestMetrics`.
    fn check_post_successful_request_metrics(&self, expected_threat_info_size: i64) {
        self.expect_unique_sample(
            "SafeBrowsing.HPRT.ThreatInfoSize",
            expected_threat_info_size,
        );
    }

    /// `CheckNoPostSuccessfulRequestMetrics`.
    fn check_no_post_successful_request_metrics(&self) {
        self.expect_total_count("SafeBrowsing.HPRT.ThreatInfoSize", 0);
    }

    /// `CheckOperationOutcomeMetric`.
    fn check_operation_outcome_metric(&self, expected: OperationOutcome) {
        self.expect_unique_sample(
            "SafeBrowsing.HPRT.OperationOutcome",
            expected.as_histogram_value(),
        );
        self.expect_unique_sample(
            "SafeBrowsing.HPRT.OperationOutcome.Regular",
            expected.as_histogram_value(),
        );
    }

    /// `CheckRequestMetrics`.
    #[allow(clippy::too_many_arguments)]
    fn check_request_metrics(
        &self,
        expected_prefix_count: i64,
        expected_network_result: i32,
        expected_network_result_suffix: Option<&str>,
        expected_found_unmatched_full_hashes: Option<bool>,
        expected_ohttp_client_destructed_early: Option<bool>,
    ) {
        self.expect_unique_sample(
            "SafeBrowsing.HPRT.Request.CountOfPrefixes",
            expected_prefix_count,
        );
        self.expect_total_count("SafeBrowsing.HPRT.Network.Time", 1);
        self.expect_total_count("SafeBrowsing.HPRT.Network.Time.Hash", 1);
        if expected_network_result != 200 {
            self.expect_total_count("SafeBrowsing.HPRT.Network.Time.Success", 0);
            self.expect_total_count("SafeBrowsing.HPRT.Network.Time.Failure", 1);
            self.expect_total_count("SafeBrowsing.HPRT.Network.Time.Hash.Success", 0);
            self.expect_total_count("SafeBrowsing.HPRT.Network.Time.Hash.Failure", 1);
        }
        self.expect_unique_sample(
            "SafeBrowsing.HPRT.Network.Result",
            i64::from(expected_network_result),
        );
        match expected_ohttp_client_destructed_early {
            Some(early) if expected_network_result == ERR_FAILED => self.expect_unique_sample(
                "SafeBrowsing.HPRT.FailedNetResultIsFromEarlyOhttpClientDestruct",
                i64::from(early),
            ),
            _ => self.expect_total_count(
                "SafeBrowsing.HPRT.FailedNetResultIsFromEarlyOhttpClientDestruct",
                0,
            ),
        }
        if let Some(suffix) = expected_network_result_suffix {
            self.expect_unique_sample(
                &format!("SafeBrowsing.HPRT.Network.{suffix}"),
                i64::from(expected_network_result),
            );
        }
        match expected_found_unmatched_full_hashes {
            Some(found) => self.expect_unique_sample(
                "SafeBrowsing.HPRT.FoundUnmatchedFullHashes",
                i64::from(found),
            ),
            None => self.expect_total_count("SafeBrowsing.HPRT.FoundUnmatchedFullHashes", 0),
        }
    }

    /// `CheckNoNetworkRequestMetric`.
    fn check_no_network_request_metric(&self) {
        self.expect_total_count("SafeBrowsing.HPRT.Network.Result", 0);
    }

    /// `RunRequestSuccessTest`.
    #[allow(clippy::too_many_arguments)]
    fn run_request_success_test(
        &self,
        url: &GURL,
        cached_hash_prefixes: &BTreeSet<Vec<u8>>,
        response_full_hashes: Vec<FullHash>,
        expected_threat_type: SbThreatType,
        expected_prefix_count: i64,
        expected_threat_info_size: i64,
        expected_found_unmatched_full_hashes: bool,
        expected_relay_url: &str,
    ) {
        self.clear_webui();
        let num_requests = self.network.total_requests.get();
        let (callback, result) = lookup_callback();
        self.start_success_request(url, cached_hash_prefixes, callback, response_full_hashes);
        self.wait_for_successful(&result, expected_threat_type);

        self.check_pre_request_metrics(false, false, None, None);
        self.check_request_metrics(
            expected_prefix_count,
            200,
            Some("InnerResponseResult"),
            Some(expected_found_unmatched_full_hashes),
            Some(false),
        );
        self.check_post_successful_request_metrics(expected_threat_info_size);
        self.check_operation_outcome_metric(OperationOutcome::Success);
        self.reset_metrics();

        let webui = self.webui.as_ref().expect("webui delegate");
        let pings = webui.pings.borrow();
        assert_eq!(pings.len(), 1);
        assert_eq!(pings[0].0, expected_relay_url);
        assert_eq!(pings[0].1, OHTTP_KEY);
        let token = pings[0].2;
        assert!(token.is_some());
        assert_eq!(
            *webui.responses.borrow(),
            token.into_iter().collect::<Vec<_>>()
        );
        drop(pings);
        webui.pings.borrow_mut().clear();
        webui.responses.borrow_mut().clear();

        assert_eq!(self.network.total_requests.get(), num_requests + 1);
        assert!(self.key_service.lookup_response_notified.get());
    }
}

impl Fixture {
    /// `RunRequestFailureTest`. The response is `response_full_hashes` if it is
    /// set, else the custom body with the simulated OHTTP error.
    #[allow(clippy::too_many_arguments)]
    fn run_request_failure_test(
        &self,
        url: &GURL,
        response_full_hashes: Option<Vec<FullHash>>,
        custom_response: &[u8],
        net_error: Option<i32>,
        outer_response_error_code: Option<i32>,
        inner_response_code: Option<i32>,
        expected_prefix_count: i64,
        expected_network_result: i32,
        expected_network_result_suffix: &str,
        expected_operation_outcome: OperationOutcome,
    ) {
        self.clear_webui();
        let num_requests = self.network.total_requests.get();
        let mut request = SearchHashesRequest {
            hash_prefixes: Vec::new(),
            unknown_fields: Vec::new(),
        };
        request.hash_prefixes = self.url_to_hash_prefixes_as_set(url).into_iter().collect();
        let expected_url = self.expected_request_url(&request);
        match response_full_hashes {
            Some(full_hashes) => self.set_up_lookup_response(&expected_url, full_hashes),
            None => self.network.add_response(
                &expected_url,
                custom_response,
                net_error,
                outer_response_error_code,
                inner_response_code,
            ),
        }

        let (callback, result) = lookup_callback();
        self.service()
            .start_lookup(url, callback, self.queue.clone());
        self.wait_for_unsuccessful(&result);

        self.check_pre_request_metrics(false, false, None, None);
        self.check_request_metrics(
            expected_prefix_count,
            expected_network_result,
            Some(expected_network_result_suffix),
            None,
            Some(false),
        );
        self.check_no_post_successful_request_metrics();
        self.check_operation_outcome_metric(expected_operation_outcome);
        self.reset_metrics();

        let webui = self.webui.as_ref().expect("webui delegate");
        let pings = webui.pings.borrow();
        assert_eq!(pings.len(), 1);
        assert_eq!(pings[0].0, TEST_RELAY_URL);
        assert_eq!(pings[0].1, OHTTP_KEY);
        assert!(webui.responses.borrow().is_empty());
        drop(pings);
        webui.pings.borrow_mut().clear();

        assert_eq!(self.network.total_requests.get(), num_requests + 1);
        assert!(self.key_service.lookup_response_notified.get());
    }

    /// `RunRequestSuccessTest`'s check of the WebUI and of the counts, for the
    /// one-argument helpers. The C++ `RunSimpleRequest` checks nothing.
    fn run_simple_request(&self, url: &GURL, response_full_hashes: Vec<FullHash>) {
        let mut request = SearchHashesRequest {
            hash_prefixes: Vec::new(),
            unknown_fields: Vec::new(),
        };
        request.hash_prefixes = self.url_to_hash_prefixes_as_set(url).into_iter().collect();
        let expected_url = self.expected_request_url(&request);
        self.set_up_lookup_response(&expected_url, response_full_hashes);
        let (callback, result) = lookup_callback();
        self.service()
            .start_lookup(url, callback, self.queue.clone());
        self.run_until_idle();
        assert!(result.borrow().is_some());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.tear_down();
    }
}

#[test]
fn test_lookup_one_hash() {
    use SbThreatType::*;
    let social = ThreatType::SOCIAL_ENGINEERING.0;
    let malware = ThreatType::MALWARE.0;
    let unwanted = ThreatType::UNWANTED_SOFTWARE.0;
    let canary = vec![ThreatAttribute::CANARY.0];
    let frame_only = ThreatAttribute::FRAME_ONLY.0;
    // (threat type of the response, its attributes, expected threat, info size)
    let cases: Vec<LookupCase> = vec![
        (None, None, Safe, 0),
        (Some(social), None, UrlPhishing, 1),
        (Some(malware), None, UrlMalware, 1),
        (Some(unwanted), None, UrlUnwanted, 1),
        (Some(social), Some(canary.clone()), SuspiciousSite, 1),
        // SB_THREAT_TYPE_SAFE because MALWARE + CANARY are not considered relevant.
        (Some(malware), Some(canary.clone()), Safe, 0),
        // CANARY and FRAME_ONLY should not present at the same time.
        (
            Some(social),
            Some(vec![ThreatAttribute::CANARY.0, frame_only]),
            Safe,
            0,
        ),
        (Some(social), Some(vec![frame_only]), UrlPhishing, 1),
        (Some(ThreatType::TRICK_TO_BILL.0), None, Billing, 1),
        // Irrelevant threat types should return safe.
        (Some(ThreatType::NOTIFICATION_ABUSE.0), None, Safe, 0),
    ];

    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    for (threat, attributes, expected_threat, expected_size) in cases {
        let mut response_full_hashes = Vec::new();
        if let Some(threat) = threat {
            response_full_hashes.push(Fixture::create_full_hash_proto(
                &[threat],
                fixture.url_to_single_full_hash(&url),
                attributes.map(|attributes| vec![attributes]),
            ));
        }
        fixture.run_request_success_test(
            &url,
            &BTreeSet::new(),
            response_full_hashes,
            expected_threat,
            1,
            expected_size,
            false,
            TEST_RELAY_URL,
        );
        // Fast forward to avoid subsequent test cases just pulling from the cache.
        fixture.queue.fast_forward_by(TimeDelta::from_secs(600));
    }
}

#[test]
fn test_lookup_overlapping_hash_prefixes() {
    let fixture = Fixture::new();
    let url1 = url_parse_s1::gurl(URL_WITH_MATCHING_HASH_PREFIX_1);
    let url2 = url_parse_s1::gurl(URL_WITH_MATCHING_HASH_PREFIX_2);
    // To make sure this test is a useful test, sanity check that the URL hash
    // prefixes are indeed the same.
    assert_eq!(
        fixture.url_to_single_hash_prefix(&url1),
        fixture.url_to_single_hash_prefix(&url2)
    );
    let response = Fixture::create_full_hash_proto(
        &[ThreatType::SOCIAL_ENGINEERING.0],
        fixture.url_to_single_full_hash(&url2),
        None,
    );
    fixture.run_request_success_test(
        &url1,
        &BTreeSet::new(),
        vec![response],
        SbThreatType::Safe,
        1,
        0,
        false,
        TEST_RELAY_URL,
    );
}

#[test]
fn test_lookup_max_hashes_phishing() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://a.b.c.d.e.f.g/1/2/3/4/5/6?param=x");
    let full_hashes = fixture.url_to_full_hashes(&url);
    // The prefix count is 30: the maximum number of host suffix and path prefix
    // combinations.
    fixture.run_request_success_test(
        &url,
        &BTreeSet::new(),
        vec![
            Fixture::create_full_hash_proto(
                &[ThreatType::SOCIAL_ENGINEERING.0],
                full_hashes[0].clone(),
                None,
            ),
            Fixture::create_full_hash_proto(
                &[ThreatType::SOCIAL_ENGINEERING.0],
                full_hashes[15].clone(),
                None,
            ),
        ],
        SbThreatType::UrlPhishing,
        30,
        2,
        false,
        TEST_RELAY_URL,
    );
}

#[test]
fn test_lookup_max_hashes_some_relevant_some_irrelevant() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://a.b.c.d.e.f.g/1/2/3/4/5/6?param=x");
    let full_hashes = fixture.url_to_full_hashes(&url);
    let mut non_matching_full_hash = fixture.url_to_hash_prefixes(&url)[0].clone();
    non_matching_full_hash.extend_from_slice(b"1111111111111111111111111111");
    let social = ThreatType::SOCIAL_ENGINEERING.0;
    let malware = ThreatType::MALWARE.0;
    let unwanted = ThreatType::UNWANTED_SOFTWARE.0;
    let notification = ThreatType::NOTIFICATION_ABUSE.0;
    let harmful_app = ThreatType::POTENTIALLY_HARMFUL_APPLICATION.0;
    fixture.run_request_success_test(
        &url,
        &BTreeSet::new(),
        vec![
            Fixture::create_full_hash_proto(&[social], full_hashes[0].clone(), None),
            Fixture::create_full_hash_proto(&[malware], full_hashes[2].clone(), None),
            Fixture::create_full_hash_proto(
                &[notification, harmful_app],
                full_hashes[4].clone(),
                None,
            ),
            Fixture::create_full_hash_proto(
                &[malware, social, unwanted],
                full_hashes[6].clone(),
                None,
            ),
            Fixture::create_full_hash_proto(
                &[malware, social, unwanted, notification],
                full_hashes[8].clone(),
                None,
            ),
            Fixture::create_full_hash_proto(&[social], full_hashes[15].clone(), None),
            Fixture::create_full_hash_proto(&[social, malware], non_matching_full_hash, None),
        ],
        SbThreatType::UrlPhishing,
        30,
        9,
        false,
        TEST_RELAY_URL,
    );
}

#[test]
fn test_lookup_max_hashes_only_irrelevant() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://a.b.c.d.e.f.g/1/2/3/4/5/6?param=x");
    let hash_prefixes = fixture.url_to_hash_prefixes(&url);
    let full_hashes = fixture.url_to_full_hashes(&url);
    let rest_of_hash = b"1111111111111111111111111111";
    let with_rest = |prefix: &Vec<u8>| {
        let mut full = prefix.clone();
        full.extend_from_slice(rest_of_hash);
        full
    };
    let social = ThreatType::SOCIAL_ENGINEERING.0;
    let malware = ThreatType::MALWARE.0;
    let unwanted = ThreatType::UNWANTED_SOFTWARE.0;
    let notification = ThreatType::NOTIFICATION_ABUSE.0;
    let harmful_app = ThreatType::POTENTIALLY_HARMFUL_APPLICATION.0;
    fixture.run_request_success_test(
        &url,
        &BTreeSet::new(),
        vec![
            Fixture::create_full_hash_proto(&[social], with_rest(&hash_prefixes[0]), None),
            Fixture::create_full_hash_proto(&[malware], with_rest(&hash_prefixes[2]), None),
            Fixture::create_full_hash_proto(
                &[notification, harmful_app],
                full_hashes[4].clone(),
                None,
            ),
            Fixture::create_full_hash_proto(
                &[malware, social, unwanted],
                with_rest(&hash_prefixes[6]),
                None,
            ),
            Fixture::create_full_hash_proto(
                &[malware, social, unwanted, notification],
                with_rest(&hash_prefixes[8]),
                None,
            ),
            Fixture::create_full_hash_proto(&[social], with_rest(&hash_prefixes[15]), None),
        ],
        SbThreatType::Safe,
        30,
        0,
        false,
        TEST_RELAY_URL,
    );
}

#[test]
fn test_lookup_competing_severities() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    fixture.run_request_success_test(
        &url,
        &BTreeSet::new(),
        vec![Fixture::create_full_hash_proto(
            &[
                ThreatType::UNWANTED_SOFTWARE.0,
                ThreatType::MALWARE.0,
                ThreatType::SOCIAL_ENGINEERING.0,
            ],
            fixture.url_to_single_full_hash(&url),
            None,
        )],
        SbThreatType::UrlMalware,
        1,
        3,
        false,
        TEST_RELAY_URL,
    );
}

#[test]
fn test_lookup_attributes() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    let attributes = vec![
        vec![ThreatAttribute::CANARY.0],
        vec![ThreatAttribute::CANARY.0, ThreatAttribute::FRAME_ONLY.0],
        vec![ThreatAttribute::FRAME_ONLY.0],
    ];
    fixture.run_request_success_test(
        &url,
        &BTreeSet::new(),
        vec![Fixture::create_full_hash_proto(
            &[
                ThreatType::UNWANTED_SOFTWARE.0,
                ThreatType::MALWARE.0,
                ThreatType::SOCIAL_ENGINEERING.0,
            ],
            fixture.url_to_single_full_hash(&url),
            Some(attributes),
        )],
        SbThreatType::UrlPhishing,
        1,
        // UNWANTED_SOFTWARE and MALWARE with CANARY are an invalid combination,
        // so only the SOCIAL_ENGINEERING threat type is logged.
        1,
        false,
        TEST_RELAY_URL,
    );
}

#[test]
fn test_lookup_invalid_threat_types() {
    let fixture = Fixture::new();
    let run_test = |url: &GURL, threat_types: &[i32], expected: SbThreatType, size: i64| {
        fixture.run_request_success_test(
            url,
            &BTreeSet::new(),
            vec![Fixture::create_full_hash_proto(
                threat_types,
                fixture.url_to_single_full_hash(url),
                None,
            )],
            expected,
            1,
            size,
            false,
            TEST_RELAY_URL,
        );
    };
    // Sanity check the static casting on a valid threat type is not filtered out.
    run_test(
        &url_parse_s1::gurl("https://example.test1"),
        &[2],
        SbThreatType::UrlPhishing,
        1,
    );
    // -1 is an invalid threat type and should be filtered out.
    run_test(
        &url_parse_s1::gurl("https://example.test2"),
        &[
            ThreatType::UNWANTED_SOFTWARE.0,
            -1,
            ThreatType::SOCIAL_ENGINEERING.0,
        ],
        SbThreatType::UrlPhishing,
        2,
    );
    // All are invalid threat types and should be filtered out.
    run_test(
        &url_parse_s1::gurl("https://example.test3"),
        &[-3, -1, -2],
        SbThreatType::Safe,
        0,
    );
    // -3 and -2 are invalid threat types and should be filtered out.
    run_test(
        &url_parse_s1::gurl("https://example.test4"),
        &[-3, ThreatType::MALWARE.0, -2],
        SbThreatType::UrlMalware,
        1,
    );
}

#[test]
fn test_lookup_invalid_attributes() {
    let fixture = Fixture::new();
    // Threat types are different.
    {
        let url = url_parse_s1::gurl("https://example.test1");
        let attributes = vec![
            vec![ThreatAttribute::FRAME_ONLY.0],
            vec![-1, ThreatAttribute::FRAME_ONLY.0],
            vec![-2],
        ];
        fixture.run_request_success_test(
            &url,
            &BTreeSet::new(),
            vec![Fixture::create_full_hash_proto(
                &[
                    ThreatType::UNWANTED_SOFTWARE.0,
                    ThreatType::MALWARE.0,
                    ThreatType::SOCIAL_ENGINEERING.0,
                ],
                fixture.url_to_single_full_hash(&url),
                Some(attributes),
            )],
            SbThreatType::UrlUnwanted,
            1,
            1,
            false,
            TEST_RELAY_URL,
        );
    }
    // Threat types are the same.
    {
        let url = url_parse_s1::gurl("https://example.test2");
        let attributes = vec![
            vec![ThreatAttribute::CANARY.0],
            vec![ThreatAttribute::FRAME_ONLY.0],
            vec![-1, ThreatAttribute::FRAME_ONLY.0],
            vec![-2],
        ];
        let social = ThreatType::SOCIAL_ENGINEERING.0;
        fixture.run_request_success_test(
            &url,
            &BTreeSet::new(),
            vec![Fixture::create_full_hash_proto(
                &[social, social, social, social],
                fixture.url_to_single_full_hash(&url),
                Some(attributes),
            )],
            SbThreatType::UrlPhishing,
            1,
            2,
            false,
            TEST_RELAY_URL,
        );
    }
}

#[test]
fn test_lookup_unmatched_full_hashes_in_response() {
    // The code should still function properly even if the server sends back
    // FullHash objects that don't match the requested hash prefixes.
    let fixture = Fixture::new();
    {
        let url = url_parse_s1::gurl("https://example.test1");
        let other_url = url_parse_s1::gurl("https://example.test2");
        fixture.run_request_success_test(
            &url,
            &BTreeSet::new(),
            vec![Fixture::create_full_hash_proto(
                &[ThreatType::MALWARE.0],
                fixture.url_to_single_full_hash(&other_url),
                None,
            )],
            SbThreatType::Safe,
            1,
            0,
            true,
            TEST_RELAY_URL,
        );
    }
    {
        let url = url_parse_s1::gurl("https://example.test3");
        let other_url = url_parse_s1::gurl("https://example.test4");
        fixture.run_request_success_test(
            &url,
            &BTreeSet::new(),
            vec![
                Fixture::create_full_hash_proto(
                    &[ThreatType::MALWARE.0],
                    fixture.url_to_single_full_hash(&other_url),
                    None,
                ),
                Fixture::create_full_hash_proto(
                    &[ThreatType::UNWANTED_SOFTWARE.0],
                    fixture.url_to_single_full_hash(&url),
                    None,
                ),
            ],
            SbThreatType::UrlUnwanted,
            1,
            1,
            true,
            TEST_RELAY_URL,
        );
    }
}

#[test]
fn test_lookup_duplicate_full_hashes_in_response() {
    // The code should still function properly even if the server sends back
    // multiple FullHash objects with the same full_hash string.
    let fixture = Fixture::new();
    let url1 = url_parse_s1::gurl("https://example.test1");
    fixture.run_request_success_test(
        &url1,
        &BTreeSet::new(),
        vec![
            Fixture::create_full_hash_proto(
                &[ThreatType::MALWARE.0],
                fixture.url_to_single_full_hash(&url1),
                None,
            ),
            Fixture::create_full_hash_proto(
                &[ThreatType::UNWANTED_SOFTWARE.0],
                fixture.url_to_single_full_hash(&url1),
                None,
            ),
        ],
        SbThreatType::UrlMalware,
        1,
        2,
        false,
        TEST_RELAY_URL,
    );
    // Run it with the server responses backwards as well to confirm order
    // doesn't matter.
    let url2 = url_parse_s1::gurl("https://example.test2");
    fixture.run_request_success_test(
        &url2,
        &BTreeSet::new(),
        vec![
            Fixture::create_full_hash_proto(
                &[ThreatType::UNWANTED_SOFTWARE.0],
                fixture.url_to_single_full_hash(&url2),
                None,
            ),
            Fixture::create_full_hash_proto(
                &[ThreatType::MALWARE.0],
                fixture.url_to_single_full_hash(&url2),
                None,
            ),
        ],
        SbThreatType::UrlMalware,
        1,
        2,
        false,
        TEST_RELAY_URL,
    );
}

#[test]
fn test_lookup_duplicate_full_hash_details_in_response() {
    // The code should still function properly even if the server sends back
    // multiple FullHashDetail objects with the same threat_type.
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    fixture.run_request_success_test(
        &url,
        &BTreeSet::new(),
        vec![Fixture::create_full_hash_proto(
            &[
                ThreatType::UNWANTED_SOFTWARE.0,
                ThreatType::UNWANTED_SOFTWARE.0,
                ThreatType::MALWARE.0,
                ThreatType::UNWANTED_SOFTWARE.0,
            ],
            fixture.url_to_single_full_hash(&url),
            None,
        )],
        SbThreatType::UrlMalware,
        1,
        4,
        false,
        TEST_RELAY_URL,
    );
}

#[test]
fn test_lookup_failure_net_error() {
    let fixture = Fixture::new();
    fixture.run_request_failure_test(
        &url_parse_s1::gurl("https://example.test"),
        None,
        b"",
        Some(ERR_FAILED),
        None,
        None,
        1,
        ERR_FAILED,
        "NetErrorResult",
        OperationOutcome::NetworkError,
    );
}

#[test]
fn test_lookup_failure_retriable_net_error() {
    let fixture = Fixture::new();
    fixture.run_request_failure_test(
        &url_parse_s1::gurl("https://example.test"),
        None,
        b"",
        Some(net_base_s2::net_error_list::ERR_INTERNET_DISCONNECTED),
        None,
        None,
        1,
        net_base_s2::net_error_list::ERR_INTERNET_DISCONNECTED,
        "NetErrorResult",
        OperationOutcome::RetriableError,
    );
}

#[test]
fn test_lookup_failure_net_error_http_code_failure() {
    let fixture = Fixture::new();
    fixture.run_request_failure_test(
        &url_parse_s1::gurl("https://example.test"),
        None,
        b"",
        Some(net_base_s2::net_error_list::ERR_HTTP_RESPONSE_CODE_FAILURE),
        None,
        None,
        1,
        0,
        "NetErrorResult",
        OperationOutcome::HttpError,
    );
}

#[test]
fn test_lookup_failure_outer_response_code_error() {
    let fixture = Fixture::new();
    fixture.run_request_failure_test(
        &url_parse_s1::gurl("https://example.test"),
        None,
        b"",
        None,
        Some(404),
        None,
        1,
        404,
        "OuterResponseResult",
        OperationOutcome::HttpError,
    );
}

#[test]
fn test_lookup_failure_inner_response_code_error() {
    let fixture = Fixture::new();
    fixture.run_request_failure_test(
        &url_parse_s1::gurl("https://example.test"),
        None,
        b"",
        None,
        None,
        Some(401),
        1,
        401,
        "InnerResponseResult",
        OperationOutcome::HttpError,
    );
}

#[test]
fn test_lookup_failure_parse_response() {
    let fixture = Fixture::new();
    fixture.run_request_failure_test(
        &url_parse_s1::gurl("https://example.test"),
        None,
        b"howdy",
        None,
        None,
        None,
        1,
        200,
        "InnerResponseResult",
        OperationOutcome::ParseError,
    );
}

#[test]
fn test_lookup_failure_incorrect_full_hash_length() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    let full_hash = fixture.url_to_single_full_hash(&url);
    let short_full_hash = full_hash[..31].to_vec();
    fixture.run_request_failure_test(
        &url,
        Some(vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            short_full_hash,
            None,
        )]),
        b"",
        None,
        None,
        None,
        1,
        200,
        "InnerResponseResult",
        OperationOutcome::IncorrectFullHashLengthError,
    );
}

#[test]
fn test_lookup_failure_missing_cache_duration() {
    let fixture = Fixture::new();
    // A response with no cache duration encodes to an empty body.
    let response = SearchHashesResponse {
        full_hashes: Vec::new(),
        cache_duration: None,
        unknown_fields: Vec::new(),
    };
    let response_str = chromium_proto::wire::Message::encode(&response);
    fixture.run_request_failure_test(
        &url_parse_s1::gurl("https://example.test"),
        None,
        &response_str,
        None,
        None,
        None,
        1,
        200,
        "InnerResponseResult",
        OperationOutcome::NoCacheDurationError,
    );
}

#[test]
fn test_lookup_failure_missing_ohttp_key() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    fixture.set_ohttp_key(None);
    let (callback, result) = lookup_callback();
    fixture
        .service()
        .start_lookup(&url, callback, fixture.queue.clone());
    fixture.wait_for_unsuccessful(&result);

    fixture.check_no_network_request_metric();
    fixture.check_operation_outcome_metric(OperationOutcome::OhttpKeyFetchFailed);
    // If the OHTTP key is missing, lookup should fail before making a request
    // to the network context.
    assert_eq!(fixture.network.total_requests.get(), 0);
    let webui = fixture.webui.as_ref().expect("webui delegate");
    assert!(webui.pings.borrow().is_empty());
    assert!(webui.responses.borrow().is_empty());
}

impl Fixture {
    /// `RunFullyCachedRequestTest`: the lookup is answered from the cache, and
    /// no request is sent.
    fn run_fully_cached_request_test(
        &self,
        url: &GURL,
        expected_threat_type: SbThreatType,
        expected_threat_info_size: i64,
    ) {
        self.clear_webui();
        let num_requests = self.network.total_requests.get();
        let (callback, result) = lookup_callback();
        self.service()
            .start_lookup(url, callback, self.queue.clone());
        self.wait_for_successful(&result, expected_threat_type);

        self.check_pre_request_metrics(true, false, None, None);
        self.check_no_network_request_metric();
        self.check_post_successful_request_metrics(expected_threat_info_size);
        self.check_operation_outcome_metric(OperationOutcome::ResultInLocalCache);
        self.reset_metrics();

        let webui = self.webui.as_ref().expect("webui delegate");
        assert!(webui.pings.borrow().is_empty());
        assert!(webui.responses.borrow().is_empty());
        assert_eq!(self.network.total_requests.get(), num_requests);
    }
}

#[test]
fn test_fully_cached_one_hash_safe() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    fixture.run_simple_request(&url, Vec::new());
    fixture.reset_metrics();
    fixture.run_fully_cached_request_test(&url, SbThreatType::Safe, 0);
}

#[test]
fn test_fully_cached_one_hash_phishing() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    fixture.run_simple_request(
        &url,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture.url_to_single_full_hash(&url),
            None,
        )],
    );
    fixture.reset_metrics();
    fixture.run_fully_cached_request_test(&url, SbThreatType::UrlPhishing, 1);
}

#[test]
fn test_fully_cached_max_hashes() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://a.b.c.d.e.f.g/1/2/3/4/5/6?param=x");
    let full_hashes = fixture.url_to_full_hashes(&url);
    fixture.run_simple_request(
        &url,
        vec![
            Fixture::create_full_hash_proto(
                &[ThreatType::SOCIAL_ENGINEERING.0],
                full_hashes[0].clone(),
                None,
            ),
            Fixture::create_full_hash_proto(
                &[ThreatType::MALWARE.0, ThreatType::SOCIAL_ENGINEERING.0],
                full_hashes[2].clone(),
                None,
            ),
            Fixture::create_full_hash_proto(
                &[
                    ThreatType::NOTIFICATION_ABUSE.0,
                    ThreatType::POTENTIALLY_HARMFUL_APPLICATION.0,
                ],
                full_hashes[4].clone(),
                None,
            ),
        ],
    );
    fixture.reset_metrics();
    fixture.run_fully_cached_request_test(&url, SbThreatType::UrlPhishing, 3);
}

#[test]
fn test_fully_cached_overlapping_hash_prefixes() {
    let fixture = Fixture::new();
    let url1 = url_parse_s1::gurl(URL_WITH_MATCHING_HASH_PREFIX_1);
    let url2 = url_parse_s1::gurl(URL_WITH_MATCHING_HASH_PREFIX_2);
    // To make sure this test is a useful test, sanity check that the URL hash
    // prefixes are indeed the same.
    assert_eq!(
        fixture.url_to_single_hash_prefix(&url1),
        fixture.url_to_single_hash_prefix(&url2)
    );
    // Start a lookup for url1, which is a phishing page.
    fixture.run_request_success_test(
        &url1,
        &BTreeSet::new(),
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture.url_to_single_full_hash(&url1),
            None,
        )],
        SbThreatType::UrlPhishing,
        1,
        1,
        false,
        TEST_RELAY_URL,
    );
    fixture.reset_metrics();
    // Start a lookup for url2. This has the same hash prefix as url1, so the
    // results are fully cached, and no request is sent.
    fixture.run_fully_cached_request_test(&url2, SbThreatType::Safe, 0);
}

// Since phishing is more severe than unwanted software, the results from the
// second request should be used rather than the cached results.
#[test]
fn test_partially_cached_request_results_used() {
    let fixture = Fixture::new();
    let url1 = url_parse_s1::gurl("https://e.f.g/1/2/");
    fixture.run_simple_request(
        &url1,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::UNWANTED_SOFTWARE.0],
            fixture
                .url_to_full_hashes(&url1)
                .last()
                .expect("full hash")
                .clone(),
            None,
        )],
    );
    fixture.reset_metrics();
    let url2 = url_parse_s1::gurl("https://a.b.c.d.e.f.g/1/2/3/4/5/6?param=x");
    let cached = fixture.url_to_hash_prefixes_as_set(&url1);
    fixture.run_request_success_test(
        &url2,
        &cached,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture
                .url_to_full_hashes(&url2)
                .last()
                .expect("full hash")
                .clone(),
            None,
        )],
        SbThreatType::UrlPhishing,
        24,
        2,
        false,
        TEST_RELAY_URL,
    );
}

// Since phishing is more severe than unwanted software, the cached results
// should be used rather than the results from the second request.
#[test]
fn test_partially_cached_cached_results_used() {
    let fixture = Fixture::new();
    let url1 = url_parse_s1::gurl("https://e.f.g/1/2/");
    fixture.run_simple_request(
        &url1,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture
                .url_to_full_hashes(&url1)
                .last()
                .expect("full hash")
                .clone(),
            None,
        )],
    );
    fixture.reset_metrics();
    let url2 = url_parse_s1::gurl("https://a.b.c.d.e.f.g/1/2/3/4/5/6?param=x");
    let cached = fixture.url_to_hash_prefixes_as_set(&url1);
    fixture.run_request_success_test(
        &url2,
        &cached,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::UNWANTED_SOFTWARE.0],
            fixture
                .url_to_full_hashes(&url2)
                .last()
                .expect("full hash")
                .clone(),
            None,
        )],
        SbThreatType::UrlPhishing,
        24,
        2,
        false,
        TEST_RELAY_URL,
    );
}

#[test]
fn test_cache_duration() {
    let mut fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    fixture.run_simple_request(&url, Vec::new());
    fixture.reset_metrics();
    // Time = 200 seconds. Re-check the URL, which should be cached.
    fixture.queue.fast_forward_by(TimeDelta::from_secs(200));
    fixture.run_fully_cached_request_test(&url, SbThreatType::Safe, 0);
    fixture.reset_metrics();
    // Time = 300 seconds. Re-check the URL, which should no longer be cached
    // and therefore should send a request.
    fixture.queue.fast_forward_by(TimeDelta::from_secs(100));
    fixture.run_request_success_test(
        &url,
        &BTreeSet::new(),
        Vec::new(),
        SbThreatType::Safe,
        1,
        0,
        false,
        TEST_RELAY_URL,
    );
    fixture.tear_down();
}

/// The duration of the hash request starts when the request is sent, not when
/// the lookup starts. Here the completion arrives 100 ms after the request is
/// sent, so both durations are 100 ms.
#[test]
fn test_hash_request_duration_starts_when_request_is_sent() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    let mut request = SearchHashesRequest {
        hash_prefixes: Vec::new(),
        unknown_fields: Vec::new(),
    };
    request.hash_prefixes = fixture
        .url_to_hash_prefixes_as_set(&url)
        .into_iter()
        .collect();
    let expected_url = fixture.expected_request_url(&request);
    fixture.set_up_lookup_response(
        &expected_url,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture.url_to_single_full_hash(&url),
            None,
        )],
    );
    fixture.network.completion_delay_ms.set(100);
    let (callback, result) = lookup_callback();
    fixture
        .service()
        .start_lookup(&url, callback, fixture.queue.clone());
    fixture.run_until_idle();
    assert!(result.borrow().is_none());
    fixture.queue.fast_forward_by(TimeDelta::from_millis(100));
    assert!(result.borrow().is_some());
    fixture.expect_unique_sample("SafeBrowsing.HPRT.Network.Time", 100);
    fixture.expect_unique_sample("SafeBrowsing.HPRT.Network.Time.Hash", 100);
}

#[test]
fn test_no_caching() {
    let fixture = Fixture::build(false, true);
    let url = url_parse_s1::gurl("https://example.test");
    fixture.run_simple_request(
        &url,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture.url_to_single_full_hash(&url),
            None,
        )],
    );
    fixture.reset_metrics();
    fixture.run_request_success_test(
        &url,
        &BTreeSet::new(),
        Vec::new(),
        SbThreatType::Safe,
        1,
        0,
        false,
        TEST_RELAY_URL,
    );
}

impl Fixture {
    /// `service_->backoff_operator_->IsInBackoffMode()`.
    fn is_in_backoff_mode(&self) -> bool {
        self.service()
            .inner
            .borrow()
            .backoff_operator
            .is_in_backoff_mode()
    }

    /// `ExpectUniqueSample` with `expected_bucket_count`: all the samples are
    /// `sample`, and there are `count` of them.
    fn expect_bucket_count(&self, name: &str, sample: i64, count: usize) {
        assert_eq!(self.samples(name), vec![sample; count], "histogram {name}");
    }

    /// `RunSimpleFailingRequest`: a request whose response is `net_error`.
    fn run_simple_failing_request(&self, url: &GURL, net_error: i32) {
        let mut request = SearchHashesRequest {
            hash_prefixes: Vec::new(),
            unknown_fields: Vec::new(),
        };
        request.hash_prefixes = self.url_to_hash_prefixes_as_set(url).into_iter().collect();
        let expected_url = self.expected_request_url(&request);
        self.network
            .add_response(&expected_url, b"", Some(net_error), None, None);
        let (callback, result) = lookup_callback();
        self.service()
            .start_lookup(url, callback, self.queue.clone());
        self.run_until_idle();
        assert!(result.borrow().is_some());
    }

    /// `CheckEnteringBackoffMetric`.
    fn check_entering_backoff_metric(
        &self,
        expected_network_result: Option<i32>,
        expected_operation_outcome: Option<OperationOutcome>,
    ) {
        match expected_network_result {
            Some(result) => self.expect_unique_sample(
                "SafeBrowsing.HPRT.Network.Result.WhenEnteringBackoff",
                i64::from(result),
            ),
            None => {
                self.expect_total_count("SafeBrowsing.HPRT.Network.Result.WhenEnteringBackoff", 0)
            }
        }
        match expected_operation_outcome {
            Some(outcome) => self.expect_unique_sample(
                "SafeBrowsing.HPRT.OperationOutcome.WhenEnteringBackoff",
                outcome.as_histogram_value(),
            ),
            None => {
                self.expect_total_count("SafeBrowsing.HPRT.OperationOutcome.WhenEnteringBackoff", 0)
            }
        }
    }

    /// `RunBackoffRequestTest`: a lookup in backoff mode fails without a request.
    fn run_backoff_request_test(
        &self,
        url: &GURL,
        expected_when_entered_backoff_network_result: i32,
        expected_when_entered_backoff_operation_outcome: OperationOutcome,
    ) {
        self.clear_webui();
        let num_requests = self.network.total_requests.get();
        let (callback, result) = lookup_callback();
        self.service()
            .start_lookup(url, callback, self.queue.clone());
        self.wait_for_unsuccessful(&result);

        self.check_pre_request_metrics(
            false,
            true,
            Some(expected_when_entered_backoff_network_result),
            Some(expected_when_entered_backoff_operation_outcome),
        );
        self.check_no_network_request_metric();
        self.check_no_post_successful_request_metrics();
        self.check_operation_outcome_metric(OperationOutcome::ServiceInBackoffMode);
        self.reset_metrics();

        let webui = self.webui.as_ref().expect("webui delegate");
        assert!(webui.pings.borrow().is_empty());
        assert!(webui.responses.borrow().is_empty());
        assert_eq!(self.network.total_requests.get(), num_requests);
    }
}

#[test]
fn test_lookup_failure_ohttp_client_destructed_early() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    // Set up request and kick it off, but don't wait for the response.
    let mut request = SearchHashesRequest {
        hash_prefixes: Vec::new(),
        unknown_fields: Vec::new(),
    };
    request.hash_prefixes = fixture
        .url_to_hash_prefixes_as_set(&url)
        .into_iter()
        .collect();
    let expected_url = fixture.expected_request_url(&request);
    fixture.set_up_lookup_response(&expected_url, Vec::new());
    let (callback, result) = lookup_callback();
    fixture
        .service()
        .start_lookup(&url, callback, fixture.queue.clone());
    // Trigger destructing OHTTP client before it has completed.
    fixture.service().clear_ohttp_client_receivers_for_testing();
    fixture.wait_for_unsuccessful(&result);
    fixture.expect_unique_sample(
        "SafeBrowsing.HPRT.FailedNetResultIsFromEarlyOhttpClientDestruct",
        1,
    );
}

#[test]
fn test_shutdown() {
    let mut fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    let called = Rc::new(Cell::new(false));
    {
        // Set up request response.
        let mut request = SearchHashesRequest {
            hash_prefixes: Vec::new(),
            unknown_fields: Vec::new(),
        };
        request.hash_prefixes = fixture
            .url_to_hash_prefixes_as_set(&url)
            .into_iter()
            .collect();
        let expected_url = fixture.expected_request_url(&request);
        fixture.set_up_lookup_response(&expected_url, Vec::new());

        // Start lookup, setting up the expectation that the response_callback
        // is not called due to shutdown. It should still send the initial
        // request since it happens before Shutdown.
        let flag = Rc::clone(&called);
        fixture.service().start_lookup(
            &url,
            Box::new(move |_, _| flag.set(true)),
            fixture.queue.clone(),
        );
        fixture.expect_unique_sample("SafeBrowsing.HPRT.Request.CountOfPrefixes", 1);
    }
    fixture.reset_metrics();
    fixture.service().shutdown();
    {
        // A new lookup should also not have the response_callback called (due
        // to shutdown). It should not even trigger a request.
        let flag = Rc::clone(&called);
        fixture.service().start_lookup(
            &url,
            Box::new(move |_, _| flag.set(true)),
            fixture.queue.clone(),
        );
        fixture.expect_total_count("SafeBrowsing.HPRT.Request.CountOfPrefixes", 0);
    }
    fixture.run_until_idle();
    assert!(!called.get());
    fixture.tear_down();
}

#[test]
fn test_lookup_multiple_requests_at_once() {
    let fixture = Fixture::new();
    let webui = fixture.webui.clone().expect("webui delegate");
    let token1 = webui.get_next_token();
    let token2 = webui.get_next_token();
    webui.ping_results.borrow_mut().push_back(Some(token1));
    webui.ping_results.borrow_mut().push_back(Some(token2));
    let url1 = url_parse_s1::gurl("https://example.test1");
    let url2 = url_parse_s1::gurl("https://example.test2");
    let (callback1, result1) = lookup_callback();
    fixture.start_success_request(
        &url1,
        &BTreeSet::new(),
        callback1,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture.url_to_single_full_hash(&url1),
            None,
        )],
    );
    let (callback2, result2) = lookup_callback();
    fixture.start_success_request(
        &url2,
        &BTreeSet::new(),
        callback2,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::MALWARE.0],
            fixture.url_to_single_full_hash(&url2),
            None,
        )],
    );
    fixture.expect_total_count("SafeBrowsing.HPRT.Network.Result", 0);
    fixture.wait_for_successful(&result1, SbThreatType::UrlPhishing);
    fixture.wait_for_successful(&result2, SbThreatType::UrlMalware);
    fixture.expect_total_count("SafeBrowsing.HPRT.Network.Result", 2);
    let responses = webui.responses.borrow();
    assert_eq!(responses.len(), 2);
    assert!(responses.contains(&token1));
    assert!(responses.contains(&token2));
}

#[test]
fn test_lookup_web_ui_delegate_returns_nullopt() {
    let fixture = Fixture::new();
    let webui = fixture.webui.clone().expect("webui delegate");
    webui.ping_results.borrow_mut().push_back(None);
    let url = url_parse_s1::gurl("https://example.test");
    let (callback, result) = lookup_callback();
    fixture.start_success_request(
        &url,
        &BTreeSet::new(),
        callback,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture.url_to_single_full_hash(&url),
            None,
        )],
    );
    fixture.wait_for_successful(&result, SbThreatType::UrlPhishing);
    assert_eq!(webui.pings.borrow().len(), 1);
    assert!(webui.responses.borrow().is_empty());
}

#[test]
fn test_lookup_no_web_ui_delegate() {
    let fixture = Fixture::build(true, false);
    let url = url_parse_s1::gurl("https://example.test");
    let (callback, result) = lookup_callback();
    fixture.start_success_request(
        &url,
        &BTreeSet::new(),
        callback,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture.url_to_single_full_hash(&url),
            None,
        )],
    );
    fixture.wait_for_successful(&result, SbThreatType::UrlPhishing);
}

#[test]
fn test_backoff_mode_set() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    // Failing lookups 1 and 2 don't trigger backoff mode. Lookup 3 does.
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    assert!(!fixture.is_in_backoff_mode());
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    assert!(!fixture.is_in_backoff_mode());
    fixture.check_entering_backoff_metric(None, None);
    fixture.reset_metrics();
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    assert!(fixture.is_in_backoff_mode());
    fixture.check_entering_backoff_metric(Some(ERR_FAILED), Some(OperationOutcome::NetworkError));
    fixture.reset_metrics();
    // Backoff mode should still be set until 5 minutes later.
    fixture.queue.fast_forward_by(TimeDelta::from_secs(299));
    assert!(fixture.is_in_backoff_mode());
    fixture.queue.fast_forward_by(TimeDelta::from_secs(1));
    assert!(!fixture.is_in_backoff_mode());
    // Backoff mode only occurs after 3 *consecutive* failures.
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    assert!(!fixture.is_in_backoff_mode());
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    assert!(!fixture.is_in_backoff_mode());
    fixture.run_simple_request(&url, Vec::new());
    assert!(!fixture.is_in_backoff_mode());
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    assert!(!fixture.is_in_backoff_mode());
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    assert!(!fixture.is_in_backoff_mode());
    fixture.check_entering_backoff_metric(None, None);
}

#[test]
fn test_backoff_mode_set_retriable_error() {
    use net_base_s2::net_error_list::{ERR_INTERNET_DISCONNECTED, ERR_NETWORK_CHANGED};
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    // Retriable errors should not trigger backoff mode.
    fixture.run_simple_failing_request(&url, ERR_INTERNET_DISCONNECTED);
    fixture.run_simple_failing_request(&url, ERR_NETWORK_CHANGED);
    fixture.run_simple_failing_request(&url, ERR_INTERNET_DISCONNECTED);
    fixture.run_simple_failing_request(&url, ERR_NETWORK_CHANGED);
    fixture.run_simple_failing_request(&url, ERR_INTERNET_DISCONNECTED);
    fixture.run_simple_failing_request(&url, ERR_NETWORK_CHANGED);
    assert!(!fixture.is_in_backoff_mode());
    fixture.check_entering_backoff_metric(None, None);
    // Retriable errors should not reset the backoff counter back to 0.
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    fixture.run_simple_failing_request(&url, ERR_INTERNET_DISCONNECTED);
    assert!(!fixture.is_in_backoff_mode());
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    assert!(fixture.is_in_backoff_mode());
    fixture.check_entering_backoff_metric(Some(ERR_FAILED), Some(OperationOutcome::NetworkError));
}

#[test]
fn test_backoff_mode_not_set_missing_ohttp_key() {
    let fixture = Fixture::new();
    let url = url_parse_s1::gurl("https://example.test");
    fixture.set_ohttp_key(None);
    let (callback1, result1) = lookup_callback();
    let (callback2, result2) = lookup_callback();
    let (callback3, result3) = lookup_callback();
    fixture
        .service()
        .start_lookup(&url, callback1, fixture.queue.clone());
    fixture
        .service()
        .start_lookup(&url, callback2, fixture.queue.clone());
    fixture
        .service()
        .start_lookup(&url, callback3, fixture.queue.clone());
    fixture.wait_for_unsuccessful(&result1);
    fixture.wait_for_unsuccessful(&result2);
    fixture.wait_for_unsuccessful(&result3);
    // Key related failure should not affect the backoff status.
    assert!(!fixture.is_in_backoff_mode());
    fixture.check_entering_backoff_metric(None, None);
}

#[test]
fn test_backoff_mode_respected_fully_cached() {
    let fixture = Fixture::new();
    // Kick off a request that will cache the response.
    let url1 = url_parse_s1::gurl("https://example1.test");
    fixture.run_simple_request(
        &url1,
        vec![Fixture::create_full_hash_proto(
            &[ThreatType::SOCIAL_ENGINEERING.0],
            fixture.url_to_single_full_hash(&url1),
            None,
        )],
    );
    // Enable backoff mode.
    let url2 = url_parse_s1::gurl("https://example2.test");
    fixture.run_simple_failing_request(&url2, ERR_FAILED);
    fixture.run_simple_failing_request(&url2, ERR_FAILED);
    fixture.run_simple_failing_request(&url2, ERR_FAILED);
    assert!(fixture.is_in_backoff_mode());
    // In spite of being in backoff mode, the cached response should apply
    // before the lookup decides to quit due to backoff.
    fixture.reset_metrics();
    fixture.run_fully_cached_request_test(&url1, SbThreatType::UrlPhishing, 1);
}

#[test]
fn test_backoff_mode_respected_not_cached() {
    let fixture = Fixture::new();
    // Enable backoff mode.
    let url = url_parse_s1::gurl("https://example.test");
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    fixture.run_simple_failing_request(&url, ERR_FAILED);
    fixture.expect_bucket_count("SafeBrowsing.HPRT.BackoffState", 0, 3);
    assert!(fixture.is_in_backoff_mode());
    // Since the response is not already cached, the lookup will fail since the
    // service is in backoff mode. This is checked within `run_backoff_request_test`.
    fixture.reset_metrics();
    fixture.run_backoff_request_test(&url, ERR_FAILED, OperationOutcome::NetworkError);
}
