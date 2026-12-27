// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `V5GetHashProtocolManager`, ported from
//! `v5_get_hash_protocol_manager_unittest.cc`.
//!
//! The C++ fixture uses `network::TestURLLoaderFactory`. Here the fake loader
//! records the request that the manager starts, and the test gives the outcome
//! to the manager with `on_url_loader_complete`. The expected URLs are built as
//! in C++, from the sorted and deduplicated prefixes, with an empty API key.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    Duration as V5Duration, FullHash_FullHashDetail, ThreatAttribute, ThreatType,
};
use chromium_proto::wire::Message;
use components_safe_browsing_s2::features::LOCAL_LISTS_USE_S_BV5;
use components_safe_browsing_s3::hash_realtime_utils::is_hash_detail_relevant;
use components_safe_browsing_s4::sb_protocol_manager_util::SbThreatTypeSet;
use components_safe_browsing_s4::util::{SubresourceFilterLevel, SubresourceFilterType};
use net_base_s2::net_error_list::{ERR_CONNECTION_RESET, ERR_FAILED, ERR_NETWORK_CHANGED};

use super::*;
use crate::v5_search_hashes_cache::V5SearchHashesCache;

/// The URL prefix of the Safe Browsing V5 service in these tests.
const SB_V5_PREFIX: &str = "https://safebrowsing.googleapis.com/v5";

/// `kClient`, `kAppVer` and `kKeyParam` of the C++ test configuration.
const TEST_CLIENT: &str = "unittest";
const TEST_APP_VER: &str = "1.0";
const TEST_KEY_PARAM: &str = "test_key_param";

/// Every histogram name that the manager records. [`Fixture::reset_metrics`]
/// moves the baseline of each of them, which is the C++ `HistogramTester`.
const MANAGER_HISTOGRAMS: &[&str] = &[
    "SafeBrowsing.V5GetHash.AttemptThreatType",
    "SafeBrowsing.SBGetHash.AttemptThreatType",
    "SafeBrowsing.V5GetHash.CacheHitAllPrefixes",
    "SafeBrowsing.SBGetHash.CacheHitAllPrefixes",
    "SafeBrowsing.V5GetHash.Request.CountOfPrefixes",
    "SafeBrowsing.SBGetHash.Request.CountOfPrefixes",
    "SafeBrowsing.V5GetHash.Network.Result",
    "SafeBrowsing.SBGetHash.Network.Result",
    "SafeBrowsing.V5GetHash.Network.Time",
    "SafeBrowsing.SBGetHash.Network.Time",
    "SafeBrowsing.V5GetHash.OperationOutcome",
    "SafeBrowsing.V5GetHash.ThreatInfoSize",
    "SafeBrowsing.V5GetHash.ParseFailureReason",
    "SafeBrowsing.V5GetHash.FoundUnmatchedFullHashes",
    "SafeBrowsing.V5GetHash.Network.RequestThreatType",
    "SafeBrowsing.SBGetHash.Network.RequestThreatType",
    "SafeBrowsing.V5GetHash.NumRequestsSkippedDuringBackoff",
    "SafeBrowsing.SBGetHash.Result.BackoffErrorCount",
];

/// The outcome of a [`V5GetHashLoader::start`] call, as the fake loader keeps it.
#[derive(Default)]
struct LoaderState {
    /// Requests started and not yet taken by the test.
    started: Vec<(V5GetHashLoaderId, V5GetHashLoaderRequest)>,
    /// Loaders cancelled by the manager.
    cancelled: Vec<V5GetHashLoaderId>,
    /// The number of requests started, including those already taken.
    total_started: usize,
}

/// Stands in for `network::TestURLLoaderFactory`.
struct FakeLoader(Rc<RefCell<LoaderState>>);

impl V5GetHashLoader for FakeLoader {
    fn start(&mut self, id: V5GetHashLoaderId, request: V5GetHashLoaderRequest) {
        let mut state = self.0.borrow_mut();
        state.total_started += 1;
        state.started.push((id, request));
    }

    fn cancel(&mut self, id: V5GetHashLoaderId) {
        self.0.borrow_mut().cancelled.push(id);
    }
}

/// `FakeWebUIDelegate` of the C++ test.
struct FakeWebUiDelegate {
    has_listener: Cell<bool>,
    logged_lookups: RefCell<Vec<V5GetHashLookup>>,
}

impl FakeWebUiDelegate {
    fn new(has_listener: bool) -> Self {
        Self {
            has_listener: Cell::new(has_listener),
            logged_lookups: RefCell::new(Vec::new()),
        }
    }
}

impl WebUIDelegate for FakeWebUiDelegate {
    fn has_listener(&self) -> bool {
        self.has_listener.get()
    }

    fn add_to_v5_get_hash_lookups(&self, lookup: V5GetHashLookup) {
        self.logged_lookups.borrow_mut().push(lookup);
    }
}

/// The results that the callback of GetFullHashes received.
type Results = Rc<RefCell<Vec<(SbThreatType, ThreatMetadata)>>>;

/// The fixture: the cache, the histograms, the fake loader and the clock.
struct Fixture {
    queue: TaskQueue,
    histograms: Histograms,
    loader: Rc<RefCell<LoaderState>>,
    cache: Rc<RefCell<V5SearchHashesCache>>,
    /// How many samples of each histogram the last reset has passed over.
    baseline: RefCell<BTreeMap<String, usize>>,
}

/// The full hash as bytes, from its 32-character text.
fn fh(text: &str) -> FullHashStr {
    text.as_bytes().to_vec()
}

/// `GetHashPrefix` of a full hash.
fn prefix_of(full_hash: &FullHashStr) -> Vec<u8> {
    SbProtocolManagerUtil::get_hash_prefix(full_hash)
}

/// A map from full hashes to threat types.
fn threat_map(entries: &[(&str, Vec<SbThreatType>)]) -> BTreeMap<FullHashStr, Vec<SbThreatType>> {
    entries
        .iter()
        .map(|(full_hash, threat_types)| (fh(full_hash), threat_types.clone()))
        .collect()
}

/// `CreateFullHashProto`: one detail per threat type, with the attributes of
/// that detail when `attributes` is given.
fn create_full_hash_proto(
    full_hash: &str,
    threat_types: &[ThreatType],
    attributes: Option<&[Vec<ThreatAttribute>]>,
) -> FullHash {
    if let Some(attributes) = attributes {
        assert_eq!(attributes.len(), threat_types.len());
    }
    let mut proto = FullHash {
        full_hash: fh(full_hash),
        ..FullHash::default()
    };
    for (i, &threat_type) in threat_types.iter().enumerate() {
        let mut detail = FullHash_FullHashDetail {
            threat_type,
            ..FullHash_FullHashDetail::default()
        };
        if let Some(attributes) = attributes {
            if let Some(list) = attributes.get(i) {
                detail.attributes.extend(list.iter().copied());
            }
        }
        proto.full_hash_details.push(detail);
    }
    proto
}

/// `CreateSerializedResponse`: the full hashes, with a cache duration of 300
/// seconds.
fn serialized_response(full_hashes: &[FullHash]) -> Vec<u8> {
    let response = SearchHashesResponse {
        full_hashes: full_hashes.to_vec(),
        cache_duration: Some(V5Duration {
            seconds: 300,
            nanos: 0,
            unknown_fields: Vec::new(),
        }),
        ..SearchHashesResponse::default()
    };
    response.encode()
}

/// A 200 response with `full_hashes` in the body.
fn ok_outcome(full_hashes: &[FullHash]) -> V5GetHashLoaderOutcome {
    V5GetHashLoaderOutcome {
        net_error: 0,
        response_code: 200,
        response_body: Some(serialized_response(full_hashes)),
    }
}

/// A failed request, with no body.
fn error_outcome(net_error: i32, response_code: i32) -> V5GetHashLoaderOutcome {
    V5GetHashLoaderOutcome {
        net_error,
        response_code,
        response_body: None,
    }
}

/// `GetExpectedRequestUrl`: the URL for `prefixes`, sorted and deduplicated.
fn expected_request_url(prefixes: &[Vec<u8>]) -> String {
    let mut prefixes = prefixes.to_vec();
    prefixes.sort();
    prefixes.dedup();
    let request = SearchHashesRequest {
        hash_prefixes: prefixes,
        ..SearchHashesRequest::default()
    };
    v5_search_hashes_util::get_resource_url(&request, SB_V5_PREFIX, "")
}

fn spec(url: &GURL) -> &str {
    std::str::from_utf8(url.spec()).unwrap_or_default()
}

fn test_config() -> SbProtocolConfig {
    SbProtocolConfig::new(TEST_CLIENT, false, TEST_KEY_PARAM, TEST_APP_VER)
}

/// The feature list of the fixture: `LOCAL_LISTS_USE_S_BV5` is enabled.
fn v5_features() -> FeatureList {
    let mut list = FeatureList::default();
    list.set_enabled(&LOCAL_LISTS_USE_S_BV5, true);
    list
}

/// The single result of a GetFullHashes call.
fn single_result(results: &Results) -> (SbThreatType, ThreatMetadata) {
    let results = results.borrow();
    assert_eq!(results.len(), 1, "the callback runs once");
    results[0].clone()
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let cache = V5SearchHashesCache::new_with_task_queue(
            queue.clone(),
            v5_features(),
            histograms.clone(),
            Box::new(|_: &GURL| Vec::new()),
            Box::new(is_hash_detail_relevant),
            false,
            "",
        );
        Self {
            queue,
            histograms,
            loader: Rc::new(RefCell::new(LoaderState::default())),
            cache: Rc::new(RefCell::new(cache)),
            baseline: RefCell::new(BTreeMap::new()),
        }
    }

    /// `CreateProtocolManager` / `CreateProtocolManagerWithWebUIDelegate`.
    fn manager(&self, webui_delegate: Option<Rc<dyn WebUIDelegate>>) -> V5GetHashProtocolManager {
        let clock: Rc<dyn Clock> = Rc::new(self.queue.clone());
        V5GetHashProtocolManager::new(
            Box::new(FakeLoader(self.loader.clone())),
            test_config(),
            Some(self.cache.clone()),
            webui_delegate,
            V5GetHashEnvironment {
                clock,
                histograms: self.histograms.clone(),
                sb_v5_url_prefix: SB_V5_PREFIX.to_string(),
                api_key: String::new(),
            },
        )
    }

    /// Returns the requests started since the last call, and clears them.
    fn take_started(&self) -> Vec<(V5GetHashLoaderId, V5GetHashLoaderRequest)> {
        std::mem::take(&mut self.loader.borrow_mut().started)
    }

    /// The number of requests that the manager has started so far.
    fn total_requests(&self) -> usize {
        self.loader.borrow().total_started
    }

    /// `FastForwardBy`: moves the clock of the backoff and the cache.
    fn fast_forward_minutes(&self, minutes: i64) {
        self.queue
            .fast_forward_by(TimeDelta::from_secs(minutes * 60));
    }

    /// `NumPending() == 0`: no request is in flight.
    fn expect_no_pending(&self) {
        assert!(self.take_started().is_empty());
    }

    /// `ExpectUniqueSample` with `expected_bucket_count` samples.
    fn expect_samples(&self, name: &str, expected: &[i64]) {
        assert_eq!(self.since(name), expected, "histogram {name}");
    }

    /// Calls GetFullHashes and returns the results of its callback.
    fn get_full_hashes(
        &self,
        pm: &mut V5GetHashProtocolManager,
        full_hash_to_threat_types: BTreeMap<FullHashStr, Vec<SbThreatType>>,
        check_context: Option<CheckContext>,
    ) -> Results {
        let results: Results = Rc::new(RefCell::new(Vec::new()));
        let sink = results.clone();
        pm.get_full_hashes(
            full_hash_to_threat_types,
            Box::new(move |threat_type, metadata| {
                sink.borrow_mut().push((threat_type, metadata.clone()));
            }),
            check_context,
        );
        results
    }

    /// Takes the one request that was started, checks its URL, and answers it
    /// with `outcome`.
    fn respond(
        &self,
        pm: &mut V5GetHashProtocolManager,
        expected_url: &str,
        outcome: V5GetHashLoaderOutcome,
    ) {
        let started = self.take_started();
        assert_eq!(started.len(), 1, "one request is started");
        let (id, request) = &started[0];
        assert_eq!(spec(&request.url), expected_url);
        pm.on_url_loader_complete(*id, outcome);
    }

    /// Histogram samples recorded since the last [`Self::reset_metrics`].
    fn since(&self, name: &str) -> Vec<i64> {
        let start = self.baseline.borrow().get(name).copied().unwrap_or(0);
        self.histograms
            .samples(name)
            .get(start..)
            .unwrap_or_default()
            .to_vec()
    }

    /// `ResetMetrics()`: the histograms that have been checked start over.
    fn reset_metrics(&self) {
        let mut baseline = self.baseline.borrow_mut();
        for name in MANAGER_HISTOGRAMS {
            baseline.insert((*name).to_string(), self.histograms.samples(name).len());
        }
    }

    /// `ExpectUniqueSample`.
    fn expect_unique_sample(&self, name: &str, sample: i64) {
        assert_eq!(self.since(name), vec![sample], "histogram {name}");
    }

    /// `ExpectBucketCount`.
    fn expect_bucket_count(&self, name: &str, sample: i64, expected_count: usize) {
        let count = self.since(name).iter().filter(|&&s| s == sample).count();
        assert_eq!(count, expected_count, "histogram {name} sample {sample}");
    }

    /// `ExpectTotalCount`.
    fn expect_total_count(&self, name: &str, expected_count: usize) {
        assert_eq!(self.since(name).len(), expected_count, "histogram {name}");
    }

    fn check_cache_hit_metrics(&self, expect_cache_hit: bool) {
        self.expect_unique_sample(
            "SafeBrowsing.V5GetHash.CacheHitAllPrefixes",
            i64::from(expect_cache_hit),
        );
        self.expect_unique_sample(
            "SafeBrowsing.SBGetHash.CacheHitAllPrefixes",
            i64::from(expect_cache_hit),
        );
    }

    fn check_request_metrics(&self, expected_prefix_count: i64, expected_network_result: i64) {
        self.expect_unique_sample(
            "SafeBrowsing.V5GetHash.Request.CountOfPrefixes",
            expected_prefix_count,
        );
        self.expect_unique_sample(
            "SafeBrowsing.SBGetHash.Request.CountOfPrefixes",
            expected_prefix_count,
        );
        self.expect_unique_sample(
            "SafeBrowsing.V5GetHash.Network.Result",
            expected_network_result,
        );
        self.expect_unique_sample(
            "SafeBrowsing.SBGetHash.Network.Result",
            expected_network_result,
        );
        self.expect_total_count("SafeBrowsing.V5GetHash.Network.Time", 1);
        self.expect_total_count("SafeBrowsing.SBGetHash.Network.Time", 1);
    }

    fn check_no_network_metrics(&self) {
        self.expect_total_count("SafeBrowsing.V5GetHash.Request.CountOfPrefixes", 0);
        self.expect_total_count("SafeBrowsing.SBGetHash.Request.CountOfPrefixes", 0);
        self.expect_total_count("SafeBrowsing.V5GetHash.Network.Result", 0);
        self.expect_total_count("SafeBrowsing.SBGetHash.Network.Result", 0);
        self.expect_total_count("SafeBrowsing.V5GetHash.Network.Time", 0);
        self.expect_total_count("SafeBrowsing.SBGetHash.Network.Time", 0);
    }

    fn check_operation_outcome(&self, outcome: OperationOutcome) {
        self.expect_unique_sample("SafeBrowsing.V5GetHash.OperationOutcome", outcome as i64);
    }

    fn check_threat_info_size(&self, expected_size: i64) {
        self.expect_unique_sample("SafeBrowsing.V5GetHash.ThreatInfoSize", expected_size);
    }

    fn check_parse_failure_reason(&self, expected_reason: ParseFailure) {
        self.expect_unique_sample(
            "SafeBrowsing.V5GetHash.ParseFailureReason",
            expected_reason as i64,
        );
    }

    fn check_found_unmatched_full_hashes(&self, expected: bool) {
        self.expect_unique_sample(
            "SafeBrowsing.V5GetHash.FoundUnmatchedFullHashes",
            i64::from(expected),
        );
    }

    fn check_threat_type_metrics(
        &self,
        expected_attempt_threat_types: &[SbThreatType],
        expected_network_threat_types: &[SbThreatType],
    ) {
        for &threat_type in expected_attempt_threat_types {
            self.expect_bucket_count(
                "SafeBrowsing.V5GetHash.AttemptThreatType",
                threat_type as i64,
                1,
            );
            self.expect_bucket_count(
                "SafeBrowsing.SBGetHash.AttemptThreatType",
                threat_type as i64,
                1,
            );
        }
        self.expect_total_count(
            "SafeBrowsing.V5GetHash.AttemptThreatType",
            expected_attempt_threat_types.len(),
        );
        self.expect_total_count(
            "SafeBrowsing.SBGetHash.AttemptThreatType",
            expected_attempt_threat_types.len(),
        );
        for &threat_type in expected_network_threat_types {
            self.expect_bucket_count(
                "SafeBrowsing.V5GetHash.Network.RequestThreatType",
                threat_type as i64,
                1,
            );
            self.expect_bucket_count(
                "SafeBrowsing.SBGetHash.Network.RequestThreatType",
                threat_type as i64,
                1,
            );
        }
        self.expect_total_count(
            "SafeBrowsing.V5GetHash.Network.RequestThreatType",
            expected_network_threat_types.len(),
        );
        self.expect_total_count(
            "SafeBrowsing.SBGetHash.Network.RequestThreatType",
            expected_network_threat_types.len(),
        );
    }

    /// `CheckSuccessTestLogs`.
    fn check_success_test_logs(
        &self,
        expected_prefix_count: i64,
        expected_threat_info_size: i64,
        expected_found_unmatched_full_hashes: bool,
        expected_attempt_threat_types: &[SbThreatType],
        expected_network_threat_types: &[SbThreatType],
    ) {
        self.check_cache_hit_metrics(false);
        self.check_request_metrics(expected_prefix_count, 200);
        self.check_operation_outcome(OperationOutcome::Success);
        self.check_threat_info_size(expected_threat_info_size);
        self.check_found_unmatched_full_hashes(expected_found_unmatched_full_hashes);
        self.check_threat_type_metrics(
            expected_attempt_threat_types,
            expected_network_threat_types,
        );
        self.reset_metrics();
    }

    /// `CheckFullyCachedTestLogs`.
    fn check_fully_cached_test_logs(
        &self,
        expected_threat_info_size: i64,
        expected_attempt_threat_types: &[SbThreatType],
    ) {
        self.check_cache_hit_metrics(true);
        self.check_no_network_metrics();
        self.check_operation_outcome(OperationOutcome::LocalCacheHit);
        self.check_threat_info_size(expected_threat_info_size);
        self.check_threat_type_metrics(expected_attempt_threat_types, &[]);
        self.reset_metrics();
    }

    /// `CheckBackoffTestLogs`.
    fn check_backoff_test_logs(&self, expected_attempt_threat_types: &[SbThreatType]) {
        self.check_no_network_metrics();
        self.check_operation_outcome(OperationOutcome::BackoffError);
        self.check_threat_type_metrics(expected_attempt_threat_types, &[]);
        self.reset_metrics();
    }

    /// `CheckFailureTestLogs`.
    #[allow(clippy::too_many_arguments)]
    fn check_failure_test_logs(
        &self,
        expected_prefix_count: i64,
        net_error: i32,
        response_code: i32,
        expected_outcome: OperationOutcome,
        expected_parse_failure: ParseFailure,
        expected_attempt_threat_types: &[SbThreatType],
        expected_network_threat_types: &[SbThreatType],
    ) {
        self.check_cache_hit_metrics(false);
        self.check_request_metrics(
            expected_prefix_count,
            if net_error == 0 {
                i64::from(response_code)
            } else {
                i64::from(net_error)
            },
        );
        self.check_operation_outcome(expected_outcome);
        self.check_parse_failure_reason(expected_parse_failure);
        self.check_threat_type_metrics(
            expected_attempt_threat_types,
            expected_network_threat_types,
        );
        self.reset_metrics();
    }
}

#[test]
fn get_full_hashes_one_hash_safe() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let full_hash = "12345678901234567890123456789012";
    let map = threat_map(&[(full_hash, vec![SbThreatType::UrlPhishing])]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);

    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&[]));

    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.check_success_test_logs(
        1,
        0,
        false,
        &[SbThreatType::UrlPhishing],
        &[SbThreatType::UrlPhishing],
    );
}

#[test]
fn get_full_hashes_one_hash_threat() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let full_hash = "12345678901234567890123456789012";
    let map = threat_map(&[(full_hash, vec![SbThreatType::UrlPhishing])]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);
    let full_hashes = [create_full_hash_proto(
        full_hash,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];

    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));

    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    fx.check_success_test_logs(
        1,
        1,
        false,
        &[SbThreatType::UrlPhishing],
        &[SbThreatType::UrlPhishing],
    );
}

#[test]
fn get_full_hashes_multiple_hashes_most_severe() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let hash1 = "11111111111111111111111111111111";
    let hash2 = "22222222222222222222222222222222";
    let map = threat_map(&[
        (hash1, vec![SbThreatType::UrlUnwanted]),
        (hash2, vec![SbThreatType::UrlMalware]),
    ]);
    let expected_url = expected_request_url(&[prefix_of(&fh(hash1)), prefix_of(&fh(hash2))]);
    let full_hashes = [
        create_full_hash_proto(hash1, &[ThreatType::UNWANTED_SOFTWARE], None),
        create_full_hash_proto(hash2, &[ThreatType::MALWARE], None),
    ];

    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));

    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlMalware, ThreatMetadata::default())
    );
    fx.check_success_test_logs(
        2,
        2,
        false,
        &[SbThreatType::UrlUnwanted, SbThreatType::UrlMalware],
        &[SbThreatType::UrlUnwanted, SbThreatType::UrlMalware],
    );
}

#[test]
fn get_full_hashes_one_hash_multiple_threats_most_severe() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let full_hash = "12345678901234567890123456789012";
    let map = threat_map(&[(
        full_hash,
        vec![SbThreatType::UrlUnwanted, SbThreatType::UrlMalware],
    )]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);
    let full_hashes = [create_full_hash_proto(
        full_hash,
        &[ThreatType::UNWANTED_SOFTWARE, ThreatType::MALWARE],
        None,
    )];

    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));

    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlMalware, ThreatMetadata::default())
    );
    fx.check_success_test_logs(
        1,
        2,
        false,
        &[SbThreatType::UrlUnwanted, SbThreatType::UrlMalware],
        &[SbThreatType::UrlUnwanted, SbThreatType::UrlMalware],
    );
}

#[test]
fn get_full_hashes_cached() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let full_hash = "12345678901234567890123456789012";
    let map = threat_map(&[(full_hash, vec![SbThreatType::UrlPhishing])]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);
    let full_hashes = [create_full_hash_proto(
        full_hash,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];

    let results = fx.get_full_hashes(&mut pm, map.clone(), None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    fx.check_success_test_logs(
        1,
        1,
        false,
        &[SbThreatType::UrlPhishing],
        &[SbThreatType::UrlPhishing],
    );

    // The second call is answered from the cache, with no request.
    let results = fx.get_full_hashes(&mut pm, map, None);
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    assert!(fx.take_started().is_empty());
    fx.check_fully_cached_test_logs(1, &[SbThreatType::UrlPhishing]);
}

#[test]
fn get_full_hashes_partial_cached_cached_is_more_severe() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let hash_cached = "11111111111111111111111111111111";
    let hash_network = "22222222222222222222222222222222";

    {
        let cache_request = threat_map(&[(hash_cached, vec![SbThreatType::UrlMalware])]);
        let expected_url = expected_request_url(&[prefix_of(&fh(hash_cached))]);
        let response = [create_full_hash_proto(
            hash_cached,
            &[ThreatType::MALWARE],
            None,
        )];
        let results = fx.get_full_hashes(&mut pm, cache_request, None);
        fx.respond(&mut pm, &expected_url, ok_outcome(&response));
        assert_eq!(
            single_result(&results),
            (SbThreatType::UrlMalware, ThreatMetadata::default())
        );
        fx.check_success_test_logs(
            1,
            1,
            false,
            &[SbThreatType::UrlMalware],
            &[SbThreatType::UrlMalware],
        );
    }

    let map = threat_map(&[
        (hash_cached, vec![SbThreatType::UrlMalware]),
        (hash_network, vec![SbThreatType::UrlUnwanted]),
    ]);
    let expected_url = expected_request_url(&[prefix_of(&fh(hash_network))]);
    let network_response = [create_full_hash_proto(
        hash_network,
        &[ThreatType::UNWANTED_SOFTWARE],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&network_response));
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlMalware, ThreatMetadata::default())
    );
    fx.check_success_test_logs(
        1,
        2,
        false,
        &[SbThreatType::UrlMalware, SbThreatType::UrlUnwanted],
        &[SbThreatType::UrlUnwanted],
    );
}

#[test]
fn get_full_hashes_backoff() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let full_hash = "12345678901234567890123456789012";
    let map = threat_map(&[(full_hash, vec![SbThreatType::UrlPhishing])]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);
    let phishing = [SbThreatType::UrlPhishing];

    let failing_call = |pm: &mut V5GetHashProtocolManager| {
        let results = fx.get_full_hashes(pm, map.clone(), None);
        fx.respond(pm, &expected_url, error_outcome(ERR_CONNECTION_RESET, 0));
        assert_eq!(
            single_result(&results),
            (SbThreatType::Safe, ThreatMetadata::default())
        );
        fx.check_failure_test_logs(
            1,
            ERR_CONNECTION_RESET,
            0,
            OperationOutcome::NetworkError,
            ParseFailure::NetworkError,
            &phishing,
            &phishing,
        );
    };
    let backed_off_call = |pm: &mut V5GetHashProtocolManager| {
        let results = fx.get_full_hashes(pm, map.clone(), None);
        assert_eq!(
            single_result(&results),
            (SbThreatType::Safe, ThreatMetadata::default())
        );
        fx.expect_no_pending();
        fx.check_backoff_test_logs(&phishing);
    };

    failing_call(&mut pm);
    backed_off_call(&mut pm);
    fx.fast_forward_minutes(14);
    backed_off_call(&mut pm);
    fx.fast_forward_minutes(17);
    failing_call(&mut pm);
    fx.fast_forward_minutes(29);
    backed_off_call(&mut pm);
    fx.fast_forward_minutes(32);

    let full_hashes = [create_full_hash_proto(
        full_hash,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    fx.check_success_test_logs(1, 1, false, &phishing, &phishing);

    let full_hash2 = "56789012345678901234567890123456";
    let map2 = threat_map(&[(full_hash2, vec![SbThreatType::UrlPhishing])]);
    let expected_url2 = expected_request_url(&[prefix_of(&fh(full_hash2))]);
    let full_hashes2 = [create_full_hash_proto(
        full_hash2,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, map2, None);
    fx.respond(&mut pm, &expected_url2, ok_outcome(&full_hashes2));
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    fx.check_success_test_logs(1, 1, false, &phishing, &phishing);
}

#[test]
fn test_num_requests_skipped_during_backoff_histogram() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let full_hash = "12345678901234567890123456789012";
    let map = threat_map(&[(full_hash, vec![SbThreatType::UrlPhishing])]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);

    let results = fx.get_full_hashes(&mut pm, map.clone(), None);
    fx.respond(
        &mut pm,
        &expected_url,
        error_outcome(ERR_CONNECTION_RESET, 0),
    );
    assert_eq!(results.borrow().len(), 1);
    for _ in 0..2 {
        let _ = fx.get_full_hashes(&mut pm, map.clone(), None);
    }
    fx.expect_total_count("SafeBrowsing.V5GetHash.NumRequestsSkippedDuringBackoff", 0);
    fx.expect_total_count("SafeBrowsing.SBGetHash.Result.BackoffErrorCount", 0);

    fx.fast_forward_minutes(30);
    let full_hashes = [create_full_hash_proto(
        full_hash,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let _ = fx.get_full_hashes(&mut pm, map.clone(), None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
    fx.expect_samples(
        "SafeBrowsing.V5GetHash.NumRequestsSkippedDuringBackoff",
        &[2],
    );
    fx.expect_samples("SafeBrowsing.SBGetHash.Result.BackoffErrorCount", &[2]);
    fx.reset_metrics();

    let full_hash2 = "56789012345678901234567890123456";
    let map2 = threat_map(&[(full_hash2, vec![SbThreatType::UrlPhishing])]);
    let expected_url2 = expected_request_url(&[prefix_of(&fh(full_hash2))]);
    let _ = fx.get_full_hashes(&mut pm, map2.clone(), None);
    fx.respond(
        &mut pm,
        &expected_url2,
        error_outcome(ERR_CONNECTION_RESET, 0),
    );
    let _ = fx.get_full_hashes(&mut pm, map2.clone(), None);
    fx.fast_forward_minutes(30);
    let full_hashes2 = [create_full_hash_proto(
        full_hash2,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let _ = fx.get_full_hashes(&mut pm, map2, None);
    fx.respond(&mut pm, &expected_url2, ok_outcome(&full_hashes2));
    fx.expect_samples(
        "SafeBrowsing.V5GetHash.NumRequestsSkippedDuringBackoff",
        &[1],
    );
    fx.expect_samples("SafeBrowsing.SBGetHash.Result.BackoffErrorCount", &[1]);
}

#[test]
fn get_full_hashes_backoff_retriable_errors() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let phishing = [SbThreatType::UrlPhishing];

    let hash1 = "12345678901234567890123456789012";
    let map1 = threat_map(&[(hash1, phishing.to_vec())]);
    let expected_url1 = expected_request_url(&[prefix_of(&fh(hash1))]);
    let results = fx.get_full_hashes(&mut pm, map1, None);
    fx.respond(
        &mut pm,
        &expected_url1,
        error_outcome(ERR_NETWORK_CHANGED, 0),
    );
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.check_failure_test_logs(
        1,
        ERR_NETWORK_CHANGED,
        0,
        OperationOutcome::RetriableError,
        ParseFailure::RetriableError,
        &phishing,
        &phishing,
    );

    let hash2 = "23456789012345678901234567890123";
    let map2 = threat_map(&[(hash2, phishing.to_vec())]);
    let expected_url2 = expected_request_url(&[prefix_of(&fh(hash2))]);
    let full_hashes2 = [create_full_hash_proto(
        hash2,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, map2, None);
    fx.respond(&mut pm, &expected_url2, ok_outcome(&full_hashes2));
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    fx.check_success_test_logs(1, 1, false, &phishing, &phishing);

    let hash3 = "34567890123456789012345678901234";
    let map3 = threat_map(&[(hash3, phishing.to_vec())]);
    let expected_url3 = expected_request_url(&[prefix_of(&fh(hash3))]);
    let results = fx.get_full_hashes(&mut pm, map3, None);
    fx.respond(
        &mut pm,
        &expected_url3,
        error_outcome(ERR_CONNECTION_RESET, 0),
    );
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.check_failure_test_logs(
        1,
        ERR_CONNECTION_RESET,
        0,
        OperationOutcome::NetworkError,
        ParseFailure::NetworkError,
        &phishing,
        &phishing,
    );

    // In backoff, so no request is started, even for a retriable error.
    let hash4 = "45678901234567890123456789012345";
    let map4 = threat_map(&[(hash4, phishing.to_vec())]);
    let results = fx.get_full_hashes(&mut pm, map4, None);
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.expect_no_pending();
    fx.check_backoff_test_logs(&phishing);

    fx.fast_forward_minutes(31);
    let hash5 = "56789012345678901234567890123456";
    let map5 = threat_map(&[(hash5, phishing.to_vec())]);
    let expected_url5 = expected_request_url(&[prefix_of(&fh(hash5))]);
    let results = fx.get_full_hashes(&mut pm, map5, None);
    fx.respond(
        &mut pm,
        &expected_url5,
        error_outcome(ERR_NETWORK_CHANGED, 0),
    );
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.check_failure_test_logs(
        1,
        ERR_NETWORK_CHANGED,
        0,
        OperationOutcome::RetriableError,
        ParseFailure::RetriableError,
        &phishing,
        &phishing,
    );

    let hash6 = "67890123456789012345678901234567";
    let map6 = threat_map(&[(hash6, phishing.to_vec())]);
    let expected_url6 = expected_request_url(&[prefix_of(&fh(hash6))]);
    let full_hashes6 = [create_full_hash_proto(
        hash6,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, map6, None);
    fx.respond(&mut pm, &expected_url6, ok_outcome(&full_hashes6));
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    fx.check_success_test_logs(1, 1, false, &phishing, &phishing);
}

/// Runs a single-hash lookup whose response is `full_hashes` and checks the
/// subresource filter metadata that the callback receives.
fn run_subresource_filter_metadata_test(
    response_types: &[ThreatType],
    response_attributes: Option<&[Vec<ThreatAttribute>]>,
    expected_metadata: &[(SubresourceFilterType, SubresourceFilterLevel)],
    expected_threat_info_size: i64,
) {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let full_hash = "12345678901234567890123456789012";
    let map = threat_map(&[(full_hash, vec![SbThreatType::SubresourceFilter])]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);
    let full_hashes = [create_full_hash_proto(
        full_hash,
        response_types,
        response_attributes,
    )];
    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));

    let (threat_type, metadata) = single_result(&results);
    assert_eq!(threat_type, SbThreatType::SubresourceFilter);
    assert_eq!(
        metadata.subresource_filter_match.len(),
        expected_metadata.len()
    );
    for (filter_type, level) in expected_metadata {
        assert_eq!(
            metadata.subresource_filter_match.get(filter_type),
            Some(level)
        );
    }
    fx.check_success_test_logs(
        1,
        expected_threat_info_size,
        false,
        &[SbThreatType::SubresourceFilter],
        &[SbThreatType::SubresourceFilter],
    );
}

#[test]
fn get_full_hashes_metadata_subresource_filter_abusive_enforce() {
    run_subresource_filter_metadata_test(
        &[ThreatType::ABUSIVE_EXPERIENCE_VIOLATION],
        None,
        &[(
            SubresourceFilterType::Abusive,
            SubresourceFilterLevel::Enforce,
        )],
        1,
    );
}

#[test]
fn get_full_hashes_metadata_subresource_filter_better_ads_warn() {
    // A canary detail of BETTER_ADS_VIOLATION is warn-only.
    run_subresource_filter_metadata_test(
        &[ThreatType::BETTER_ADS_VIOLATION],
        Some(&[vec![ThreatAttribute::CANARY]]),
        &[(
            SubresourceFilterType::BetterAds,
            SubresourceFilterLevel::Warn,
        )],
        1,
    );
}

#[test]
fn get_full_hashes_metadata_subresource_filter_better_ads_and_abusive() {
    run_subresource_filter_metadata_test(
        &[
            ThreatType::BETTER_ADS_VIOLATION,
            ThreatType::ABUSIVE_EXPERIENCE_VIOLATION,
        ],
        None,
        &[
            (
                SubresourceFilterType::BetterAds,
                SubresourceFilterLevel::Enforce,
            ),
            (
                SubresourceFilterType::Abusive,
                SubresourceFilterLevel::Enforce,
            ),
        ],
        2,
    );
}

#[test]
fn get_full_hashes_all_threat_types() {
    let cases: [(ThreatType, SbThreatType); 9] = [
        (ThreatType::SOCIAL_ENGINEERING, SbThreatType::UrlPhishing),
        (ThreatType::MALWARE, SbThreatType::UrlMalware),
        (
            ThreatType::POTENTIALLY_HARMFUL_APPLICATION,
            SbThreatType::UrlMalware,
        ),
        (ThreatType::UNWANTED_SOFTWARE, SbThreatType::UrlUnwanted),
        (ThreatType::MALICIOUS_BINARY, SbThreatType::UrlBinaryMalware),
        (
            ThreatType::ABUSIVE_EXPERIENCE_VIOLATION,
            SbThreatType::SubresourceFilter,
        ),
        (
            ThreatType::BETTER_ADS_VIOLATION,
            SbThreatType::SubresourceFilter,
        ),
        (ThreatType::TRICK_TO_BILL, SbThreatType::Billing),
        (ThreatType::NOTIFICATION_ABUSE, SbThreatType::ApiAbuse),
    ];
    for (v5_type, sb_type) in cases {
        // A new cache for each case, as the C++ test does.
        let fx = Fixture::new();
        let mut pm = fx.manager(None);
        let full_hash = "12345678901234567890123456789012";
        let map = threat_map(&[(full_hash, vec![sb_type])]);
        let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);
        let full_hashes = [create_full_hash_proto(full_hash, &[v5_type], None)];
        let results = fx.get_full_hashes(&mut pm, map, None);
        fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));

        let (threat_type, metadata) = single_result(&results);
        assert_eq!(threat_type, sb_type);
        if sb_type != SbThreatType::SubresourceFilter {
            assert_eq!(metadata, ThreatMetadata::default());
        } else if v5_type == ThreatType::ABUSIVE_EXPERIENCE_VIOLATION {
            assert_eq!(
                metadata
                    .subresource_filter_match
                    .get(&SubresourceFilterType::Abusive),
                Some(&SubresourceFilterLevel::Enforce)
            );
        } else {
            assert_eq!(
                metadata
                    .subresource_filter_match
                    .get(&SubresourceFilterType::BetterAds),
                Some(&SubresourceFilterLevel::Enforce)
            );
        }
        fx.check_success_test_logs(1, 1, false, &[sb_type], &[sb_type]);
    }
}

#[test]
fn get_full_hashes_http_error_500_triggers_backoff() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let phishing = [SbThreatType::UrlPhishing];
    let full_hash = "12345678901234567890123456789012";
    let map = threat_map(&[(full_hash, phishing.to_vec())]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);

    let results = fx.get_full_hashes(&mut pm, map.clone(), None);
    fx.respond(&mut pm, &expected_url, error_outcome(0, 500));
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.check_failure_test_logs(
        1,
        0,
        500,
        OperationOutcome::HttpError,
        ParseFailure::HttpError,
        &phishing,
        &phishing,
    );

    let results = fx.get_full_hashes(&mut pm, map, None);
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.expect_no_pending();
    fx.check_backoff_test_logs(&phishing);
}

#[test]
fn get_full_hashes_parallel_requests() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let hash1 = "11111111111111111111111111111111";
    let hash2 = "22222222222222222222222222222222";
    let hash3 = "33333333333333333333333333333333";
    let req1 = threat_map(&[(hash1, vec![SbThreatType::UrlMalware])]);
    let req2 = threat_map(&[(hash2, vec![SbThreatType::UrlPhishing])]);
    let req3 = threat_map(&[(hash3, vec![SbThreatType::UrlUnwanted])]);
    let url1 = expected_request_url(&[prefix_of(&fh(hash1))]);
    let url2 = expected_request_url(&[prefix_of(&fh(hash2))]);
    let url3 = expected_request_url(&[prefix_of(&fh(hash3))]);

    let results_a = fx.get_full_hashes(&mut pm, req1, None);
    let results_b = fx.get_full_hashes(&mut pm, req2, None);
    let results_c = fx.get_full_hashes(&mut pm, req3, None);
    let started = fx.take_started();
    assert_eq!(started.len(), 3);
    let id_of = |url: &str| {
        started
            .iter()
            .find(|(_, request)| spec(&request.url) == url)
            .map(|(id, _)| *id)
    };
    let (Some(id_a), Some(id_b), Some(id_c)) = (id_of(&url1), id_of(&url2), id_of(&url3)) else {
        panic!("each request is started");
    };

    // The responses arrive in the order C, A, B.
    pm.on_url_loader_complete(
        id_c,
        ok_outcome(&[create_full_hash_proto(
            hash3,
            &[ThreatType::UNWANTED_SOFTWARE],
            None,
        )]),
    );
    assert_eq!(
        single_result(&results_c),
        (SbThreatType::UrlUnwanted, ThreatMetadata::default())
    );
    pm.on_url_loader_complete(
        id_a,
        ok_outcome(&[create_full_hash_proto(hash1, &[ThreatType::MALWARE], None)]),
    );
    assert_eq!(
        single_result(&results_a),
        (SbThreatType::UrlMalware, ThreatMetadata::default())
    );
    pm.on_url_loader_complete(
        id_b,
        ok_outcome(&[create_full_hash_proto(
            hash2,
            &[ThreatType::SOCIAL_ENGINEERING],
            None,
        )]),
    );
    assert_eq!(
        single_result(&results_b),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );

    fx.expect_samples("SafeBrowsing.V5GetHash.Request.CountOfPrefixes", &[1, 1, 1]);
    fx.expect_samples("SafeBrowsing.SBGetHash.Request.CountOfPrefixes", &[1, 1, 1]);
    fx.expect_samples("SafeBrowsing.V5GetHash.Network.Result", &[200, 200, 200]);
    fx.expect_samples("SafeBrowsing.SBGetHash.Network.Result", &[200, 200, 200]);
    fx.expect_total_count("SafeBrowsing.V5GetHash.Network.Time", 3);
    fx.expect_total_count("SafeBrowsing.SBGetHash.Network.Time", 3);
    fx.expect_samples("SafeBrowsing.V5GetHash.CacheHitAllPrefixes", &[0, 0, 0]);
    fx.expect_samples("SafeBrowsing.SBGetHash.CacheHitAllPrefixes", &[0, 0, 0]);
    fx.expect_samples("SafeBrowsing.V5GetHash.OperationOutcome", &[0, 0, 0]);
    fx.expect_samples("SafeBrowsing.V5GetHash.ThreatInfoSize", &[1, 1, 1]);
}

#[test]
fn get_full_hashes_backoff_caps_at_24_hours() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let full_hash = "12345678901234567890123456789012";
    let phishing = [SbThreatType::UrlPhishing];
    let map = threat_map(&[(full_hash, phishing.to_vec())]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);
    let wait_times_mins: [i64; 10] = [31, 61, 121, 241, 481, 961, 1441, 1441, 1441, 1441];

    for (i, wait) in wait_times_mins.iter().enumerate() {
        let results = fx.get_full_hashes(&mut pm, map.clone(), None);
        fx.respond(
            &mut pm,
            &expected_url,
            error_outcome(ERR_CONNECTION_RESET, 0),
        );
        assert_eq!(
            single_result(&results),
            (SbThreatType::Safe, ThreatMetadata::default())
        );
        assert_eq!(fx.total_requests(), i + 1);
        fx.check_failure_test_logs(
            1,
            ERR_CONNECTION_RESET,
            0,
            OperationOutcome::NetworkError,
            ParseFailure::NetworkError,
            &phishing,
            &phishing,
        );
        fx.fast_forward_minutes(*wait);
    }

    let results = fx.get_full_hashes(&mut pm, map.clone(), None);
    fx.respond(
        &mut pm,
        &expected_url,
        error_outcome(ERR_CONNECTION_RESET, 0),
    );
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.check_failure_test_logs(
        1,
        ERR_CONNECTION_RESET,
        0,
        OperationOutcome::NetworkError,
        ParseFailure::NetworkError,
        &phishing,
        &phishing,
    );

    fx.fast_forward_minutes(23 * 60 + 59);
    let results = fx.get_full_hashes(&mut pm, map.clone(), None);
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.expect_no_pending();
    fx.check_backoff_test_logs(&phishing);

    fx.fast_forward_minutes(2);
    let full_hashes = [create_full_hash_proto(
        full_hash,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    fx.check_success_test_logs(1, 1, false, &phishing, &phishing);
}

#[test]
fn get_full_hashes_relevance_filtering() {
    let full_hash = "12345678901234567890123456789012";
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);
    struct TestCase {
        response_types: Vec<ThreatType>,
        response_attributes: Vec<Vec<ThreatAttribute>>,
        requested_types: Vec<SbThreatType>,
        expected_result: SbThreatType,
    }
    let cases = [
        TestCase {
            response_types: vec![ThreatType::SOCIAL_ENGINEERING],
            response_attributes: vec![vec![ThreatAttribute::CANARY, ThreatAttribute::FRAME_ONLY]],
            requested_types: vec![SbThreatType::UrlPhishing, SbThreatType::SuspiciousSite],
            expected_result: SbThreatType::Safe,
        },
        TestCase {
            response_types: vec![ThreatType::MALWARE],
            response_attributes: vec![vec![ThreatAttribute::CANARY]],
            requested_types: vec![SbThreatType::UrlMalware],
            expected_result: SbThreatType::Safe,
        },
        TestCase {
            response_types: vec![ThreatType::POTENTIALLY_HARMFUL_APPLICATION],
            response_attributes: vec![vec![]],
            requested_types: vec![SbThreatType::UrlMalware],
            expected_result: SbThreatType::UrlMalware,
        },
        TestCase {
            response_types: vec![ThreatType::POTENTIALLY_HARMFUL_APPLICATION],
            response_attributes: vec![vec![ThreatAttribute::CANARY]],
            requested_types: vec![SbThreatType::UrlMalware],
            expected_result: SbThreatType::Safe,
        },
        TestCase {
            response_types: vec![ThreatType::SOCIAL_ENGINEERING],
            response_attributes: vec![vec![ThreatAttribute::CANARY]],
            requested_types: vec![SbThreatType::SuspiciousSite],
            // Not iOS: a canary social engineering detail is suspicious.
            expected_result: SbThreatType::SuspiciousSite,
        },
        TestCase {
            response_types: vec![ThreatType::SOCIAL_ENGINEERING],
            response_attributes: vec![vec![ThreatAttribute::CANARY]],
            requested_types: vec![SbThreatType::UrlPhishing],
            expected_result: SbThreatType::Safe,
        },
    ];
    for case in cases {
        let fx = Fixture::new();
        let mut pm = fx.manager(None);
        let map = threat_map(&[(full_hash, case.requested_types.clone())]);
        let full_hashes = [create_full_hash_proto(
            full_hash,
            &case.response_types,
            Some(&case.response_attributes),
        )];
        let results = fx.get_full_hashes(&mut pm, map, None);
        fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
        assert_eq!(
            single_result(&results),
            (case.expected_result, ThreatMetadata::default())
        );
        let expected_threat_info_size = if case.expected_result == SbThreatType::Safe {
            0
        } else {
            1
        };
        fx.check_success_test_logs(
            1,
            expected_threat_info_size,
            false,
            &case.requested_types,
            &case.requested_types,
        );
    }
}

#[test]
fn get_full_hashes_cached_results_allowed_in_backoff() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let phishing = [SbThreatType::UrlPhishing];
    let hash_cached = "11111111111111111111111111111111";
    let hash_network = "22222222222222222222222222222222";
    let req_cached = threat_map(&[(hash_cached, phishing.to_vec())]);
    let req_network = threat_map(&[(hash_network, phishing.to_vec())]);
    let url_cached = expected_request_url(&[prefix_of(&fh(hash_cached))]);
    let url_network = expected_request_url(&[prefix_of(&fh(hash_network))]);

    let full_hashes_cached = [create_full_hash_proto(
        hash_cached,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, req_cached.clone(), None);
    fx.respond(&mut pm, &url_cached, ok_outcome(&full_hashes_cached));
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    fx.check_success_test_logs(1, 1, false, &phishing, &phishing);

    let results = fx.get_full_hashes(&mut pm, req_network, None);
    fx.respond(
        &mut pm,
        &url_network,
        error_outcome(ERR_CONNECTION_RESET, 0),
    );
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.check_failure_test_logs(
        1,
        ERR_CONNECTION_RESET,
        0,
        OperationOutcome::NetworkError,
        ParseFailure::NetworkError,
        &phishing,
        &phishing,
    );

    // The cached prefix is answered during the backoff, with no request.
    let results = fx.get_full_hashes(&mut pm, req_cached, None);
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlPhishing, ThreatMetadata::default())
    );
    fx.expect_no_pending();
    fx.check_fully_cached_test_logs(1, &phishing);
}

#[test]
fn get_full_hashes_prefix_collision_ignored() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let hash_requested = "12345678901234567890123456789012";
    let hash_returned = "12349999999999999999999999999999";
    let map = threat_map(&[(hash_requested, vec![SbThreatType::UrlPhishing])]);
    let expected_url = expected_request_url(&[prefix_of(&fh(hash_requested))]);
    let full_hashes = [create_full_hash_proto(
        hash_returned,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.check_success_test_logs(
        1,
        0,
        false,
        &[SbThreatType::UrlPhishing],
        &[SbThreatType::UrlPhishing],
    );
}

#[test]
fn get_full_hashes_different_threat_type_ignored() {
    let full_hash = "12345678901234567890123456789012";
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);
    let cases = [
        (SbThreatType::UrlMalware, ThreatType::UNWANTED_SOFTWARE),
        (SbThreatType::UrlUnwanted, ThreatType::MALWARE),
    ];
    for (requested_type, returned_type) in cases {
        let fx = Fixture::new();
        let mut pm = fx.manager(None);
        let map = threat_map(&[(full_hash, vec![requested_type])]);
        let full_hashes = [create_full_hash_proto(full_hash, &[returned_type], None)];
        let results = fx.get_full_hashes(&mut pm, map, None);
        fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
        assert_eq!(
            single_result(&results),
            (SbThreatType::Safe, ThreatMetadata::default())
        );
        fx.check_success_test_logs(1, 0, false, &[requested_type], &[requested_type]);
    }
}

#[test]
fn get_full_hashes_unmatched_prefix_ignored() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let hash_requested = "11111111111111111111111111111111";
    let hash_returned = "22222222222222222222222222222222";
    let map = threat_map(&[(hash_requested, vec![SbThreatType::UrlPhishing])]);
    let expected_url = expected_request_url(&[prefix_of(&fh(hash_requested))]);
    let full_hashes = [create_full_hash_proto(
        hash_returned,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
    assert_eq!(
        single_result(&results),
        (SbThreatType::Safe, ThreatMetadata::default())
    );
    fx.check_success_test_logs(
        1,
        0,
        true,
        &[SbThreatType::UrlPhishing],
        &[SbThreatType::UrlPhishing],
    );
}

/// `RunWebUIDelegateTest`.
#[allow(clippy::too_many_arguments)]
fn run_webui_delegate_test(
    has_webui_listener: bool,
    check_context: Option<CheckContext>,
    net_error: i32,
    server_threat_type: ThreatType,
    expect_logged: bool,
    expected_threat_type: SbThreatType,
    expected_metadata: ThreatMetadata,
) {
    let fx = Fixture::new();
    let webui = Rc::new(FakeWebUiDelegate::new(has_webui_listener));
    let delegate: Rc<dyn WebUIDelegate> = webui.clone();
    let mut pm = fx.manager(Some(delegate));
    assert_eq!(pm.has_webui_listener(), has_webui_listener);

    let full_hash = "01234567890123456789012345678901";
    let collision_hash = "01234567890123456789012345678902";
    let map = threat_map(&[(full_hash, vec![expected_threat_type])]);
    let expected_url = expected_request_url(&[prefix_of(&fh(full_hash))]);

    let results = fx.get_full_hashes(&mut pm, map, check_context.clone());
    if net_error == 0 {
        let full_hashes = [
            create_full_hash_proto(full_hash, &[server_threat_type], None),
            create_full_hash_proto(collision_hash, &[server_threat_type], None),
        ];
        fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
        assert_eq!(
            single_result(&results),
            (expected_threat_type, expected_metadata.clone())
        );
    } else {
        fx.respond(&mut pm, &expected_url, error_outcome(net_error, 0));
        assert_eq!(
            single_result(&results),
            (SbThreatType::Safe, ThreatMetadata::default())
        );
    }

    let logged = webui.logged_lookups.borrow();
    if !expect_logged {
        assert!(logged.is_empty());
        return;
    }
    assert_eq!(logged.len(), 1);
    let lookup = &logged[0];
    let Some(context) = check_context else {
        panic!("a lookup is logged only with a check context");
    };
    assert_eq!(lookup.urls, context.urls);
    assert_eq!(lookup.check_type, context.check_type);
    let mut expected_set = SbThreatTypeSet::new();
    expected_set.insert(to_set_threat_type(expected_threat_type));
    assert_eq!(lookup.local_threat_types, expected_set);
    assert_eq!(lookup.request_proto.hash_prefixes.len(), 1);
    assert_eq!(
        lookup.request_proto.hash_prefixes[0],
        prefix_of(&fh(full_hash))
    );
    assert_eq!(lookup.net_error, net_error);
    if net_error == 0 {
        assert_eq!(lookup.response_code, 200);
        assert!(lookup.response_proto.is_some());
        assert_eq!(lookup.severest_threat_type, expected_threat_type);
        assert_eq!(lookup.metadata, expected_metadata);
    } else {
        assert_eq!(lookup.response_code, 0);
        assert!(lookup.response_proto.is_none());
        assert_eq!(lookup.severest_threat_type, SbThreatType::Safe);
        assert_eq!(lookup.metadata, ThreatMetadata::default());
    }
}

fn check_context(url: &str, check_type: ClientCallbackType) -> CheckContext {
    CheckContext {
        urls: vec![gurl(url)],
        check_type,
    }
}

#[test]
fn webui_delegate_logs_get_hash() {
    run_webui_delegate_test(
        true,
        Some(check_context(
            "https://example.com/test",
            ClientCallbackType::CheckBrowseUrl,
        )),
        0,
        ThreatType::SOCIAL_ENGINEERING,
        true,
        SbThreatType::UrlPhishing,
        ThreatMetadata::default(),
    );
}

#[test]
fn webui_delegate_logs_network_error() {
    run_webui_delegate_test(
        true,
        Some(check_context(
            "https://example.com/failed",
            ClientCallbackType::CheckBrowseUrl,
        )),
        ERR_FAILED,
        ThreatType::SOCIAL_ENGINEERING,
        true,
        SbThreatType::UrlPhishing,
        ThreatMetadata::default(),
    );
}

#[test]
fn webui_delegate_does_not_log_when_no_listener() {
    run_webui_delegate_test(
        false,
        Some(check_context(
            "https://example.com/test",
            ClientCallbackType::CheckBrowseUrl,
        )),
        0,
        ThreatType::SOCIAL_ENGINEERING,
        false,
        SbThreatType::UrlPhishing,
        ThreatMetadata::default(),
    );
}

#[test]
fn webui_delegate_does_not_log_when_no_check_context() {
    run_webui_delegate_test(
        true,
        None,
        0,
        ThreatType::SOCIAL_ENGINEERING,
        false,
        SbThreatType::UrlPhishing,
        ThreatMetadata::default(),
    );
}

#[test]
fn webui_delegate_logs_metadata() {
    let mut expected_metadata = ThreatMetadata::default();
    expected_metadata.subresource_filter_match.insert(
        SubresourceFilterType::Abusive,
        SubresourceFilterLevel::Enforce,
    );
    run_webui_delegate_test(
        true,
        Some(check_context(
            "https://example.com/srf",
            ClientCallbackType::CheckUrlForSubresourceFilter,
        )),
        0,
        ThreatType::ABUSIVE_EXPERIENCE_VIOLATION,
        true,
        SbThreatType::SubresourceFilter,
        expected_metadata,
    );
}

#[test]
fn webui_delegate_logs_multiple_hashes_and_deduplicates_threat_types() {
    let fx = Fixture::new();
    let webui = Rc::new(FakeWebUiDelegate::new(true));
    let delegate: Rc<dyn WebUIDelegate> = webui.clone();
    let mut pm = fx.manager(Some(delegate));
    let hash1 = "01234567890123456789012345678901";
    let hash2 = "01234567890123456789012345678902";
    let map = threat_map(&[
        (
            hash1,
            vec![SbThreatType::UrlPhishing, SbThreatType::UrlMalware],
        ),
        (
            hash2,
            vec![SbThreatType::UrlMalware, SbThreatType::UrlUnwanted],
        ),
    ]);
    let expected_url = expected_request_url(&[prefix_of(&fh(hash1))]);
    let full_hashes = [create_full_hash_proto(
        hash1,
        &[ThreatType::SOCIAL_ENGINEERING],
        None,
    )];
    let results = fx.get_full_hashes(
        &mut pm,
        map,
        Some(check_context(
            "https://example.com/multi",
            ClientCallbackType::CheckBrowseUrl,
        )),
    );
    fx.respond(&mut pm, &expected_url, ok_outcome(&full_hashes));
    assert_eq!(single_result(&results).0, SbThreatType::UrlPhishing);

    let logged = webui.logged_lookups.borrow();
    assert_eq!(logged.len(), 1);
    let mut expected_set = SbThreatTypeSet::new();
    for threat_type in [
        SbThreatType::UrlPhishing,
        SbThreatType::UrlMalware,
        SbThreatType::UrlUnwanted,
    ] {
        expected_set.insert(to_set_threat_type(threat_type));
    }
    assert_eq!(logged[0].local_threat_types, expected_set);
}

#[test]
fn get_full_hashes_partial_cached_network_is_more_severe() {
    let fx = Fixture::new();
    let mut pm = fx.manager(None);
    let hash_cached = "11111111111111111111111111111111";
    let hash_network = "22222222222222222222222222222222";
    {
        let cache_request = threat_map(&[(hash_cached, vec![SbThreatType::UrlUnwanted])]);
        let expected_url = expected_request_url(&[prefix_of(&fh(hash_cached))]);
        let response = [create_full_hash_proto(
            hash_cached,
            &[ThreatType::UNWANTED_SOFTWARE],
            None,
        )];
        let results = fx.get_full_hashes(&mut pm, cache_request, None);
        fx.respond(&mut pm, &expected_url, ok_outcome(&response));
        assert_eq!(
            single_result(&results),
            (SbThreatType::UrlUnwanted, ThreatMetadata::default())
        );
        fx.check_success_test_logs(
            1,
            1,
            false,
            &[SbThreatType::UrlUnwanted],
            &[SbThreatType::UrlUnwanted],
        );
    }

    let map = threat_map(&[
        (hash_cached, vec![SbThreatType::UrlUnwanted]),
        (hash_network, vec![SbThreatType::UrlMalware]),
    ]);
    let expected_url = expected_request_url(&[prefix_of(&fh(hash_network))]);
    let network_response = [create_full_hash_proto(
        hash_network,
        &[ThreatType::MALWARE],
        None,
    )];
    let results = fx.get_full_hashes(&mut pm, map, None);
    fx.respond(&mut pm, &expected_url, ok_outcome(&network_response));
    assert_eq!(
        single_result(&results),
        (SbThreatType::UrlMalware, ThreatMetadata::default())
    );
    fx.check_success_test_logs(
        1,
        2,
        false,
        &[SbThreatType::UrlUnwanted, SbThreatType::UrlMalware],
        &[SbThreatType::UrlMalware],
    );
}
