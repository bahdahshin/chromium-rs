// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the v4 GetHash protocol manager, ported from
//! `v4_get_hash_protocol_manager_unittest.cc`. The helpers `GetTestSBProtocolConfig`,
//! `TestV4HashResponseInfo` and `GetV4HashResponse` are ported from `sb_test_util.cc`.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_base::token::TestRandom;
use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    ClientInfo, Duration as ProtoDuration, FindFullHashesRequest, FindFullHashesResponse,
    PlatformType, ThreatEntry, ThreatEntryMetadata, ThreatEntryMetadata_MetadataEntry,
    ThreatEntryType, ThreatInfo, ThreatMatch, ThreatType,
};
use chromium_proto::wire::Message;
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use components_safe_browsing_s2::features::LOCAL_LISTS_USE_S_BV5;
use components_safe_browsing_s4::sb_protocol_manager_util::{
    get_chrome_url_api_id, get_current_platform_type, get_url_malware_id, get_url_soc_eng_id,
    FullHashStr, FullHashToStoreAndHashPrefixesMap, HashPrefixStr, ListIdentifier, SbThreatType,
    StoreAndHashPrefix, StoresToCheck, V4OperationResult,
};
use components_safe_browsing_s4::util::{SubresourceFilterLevel, SubresourceFilterType};
use crypto_s1::reference::ReferencePrimitives;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::net_error_list::{ERR_CONNECTION_RESET, OK as NET_OK};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_status_code::HttpStatusCode;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use super::{
    CachedHashPrefixInfo, FullHashCallback, FullHashInfo, GetHashNetwork,
    NotificationAbuseCallback, SystemClock, V4GetHashEnv, V4GetHashProtocolManager,
};
use chromium_proto::components::safe_browsing::core::common::proto::webui::FullHashCacheInfo;

/// The test client of `sb_test_util.cc`.
const CLIENT: &str = "unittest";
const APP_VERSION: &str = "1.0";
const KEY_PARAM: &str = "test_key_param";

const HTTP_OK: i32 = HttpStatusCode::HTTP_OK.0;

/// `GetTestSBProtocolConfig`.
fn get_test_sb_protocol_config(disable_auto_update: bool) -> SbProtocolConfig {
    SbProtocolConfig::new(CLIENT, disable_auto_update, KEY_PARAM, APP_VERSION)
}

/// The feature list of the fixture: `LOCAL_LISTS_USE_S_BV5` is disabled.
fn feature_list() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&LOCAL_LISTS_USE_S_BV5, false);
    features
}

/// `GetChromeUrlApiId()`, with the fixture's features.
fn chrome_url_api_id() -> ListIdentifier {
    get_chrome_url_api_id(&feature_list())
}

/// `GetUrlSocEngId()`, with the fixture's features.
fn url_soc_eng_id() -> ListIdentifier {
    get_url_soc_eng_id(&feature_list())
}

/// `GetUrlMalwareId()`, with the fixture's features.
fn url_malware_id() -> ListIdentifier {
    get_url_malware_id(&feature_list())
}

/// `ListIdentifier(platform, threat_entry_type, threat_type)`.
fn v4_list(
    platform_type: PlatformType,
    threat_entry_type: ThreatEntryType,
    threat_type: ThreatType,
) -> ListIdentifier {
    ListIdentifier::new_v4(
        &feature_list(),
        platform_type,
        threat_entry_type,
        threat_type,
    )
}

/// A network that never answers. The tests report the answers themselves.
struct NullNetwork;

impl GetHashNetwork for NullNetwork {
    fn start_request(&self, _loader_id: u64, _url: &GURL, _headers: &HttpRequestHeaders) {}
}

/// `TestV4HashResponseInfo`: one full hash of a response, with its list and its
/// key-value metadata.
#[derive(Clone, Debug)]
struct TestV4HashResponseInfo {
    full_hash: FullHashStr,
    list_id: ListIdentifier,
    key_values: Vec<(String, String)>,
}

impl TestV4HashResponseInfo {
    fn new(full_hash: FullHashStr, list_id: ListIdentifier) -> Self {
        Self {
            full_hash,
            list_id,
            key_values: Vec::new(),
        }
    }
}

/// `GetV4HashResponse`: the serialized `FindFullHashesResponse` of `infos`. Each
/// match has the cache duration 300, and the response has the negative cache
/// duration 600.
fn get_v4_hash_response(response_infos: &[TestV4HashResponseInfo]) -> Vec<u8> {
    let mut res = FindFullHashesResponse {
        negative_cache_duration: Some(ProtoDuration {
            seconds: Some(600),
            ..ProtoDuration::default()
        }),
        ..FindFullHashesResponse::default()
    };
    for info in response_infos {
        let mut m = ThreatMatch {
            platform_type: Some(info.list_id.platform_type()),
            threat_entry_type: Some(info.list_id.threat_entry_type()),
            threat_type: Some(info.list_id.threat_type()),
            cache_duration: Some(ProtoDuration {
                seconds: Some(300),
                ..ProtoDuration::default()
            }),
            threat: Some(ThreatEntry {
                hash: Some(info.full_hash.clone()),
                ..ThreatEntry::default()
            }),
            ..ThreatMatch::default()
        };
        for (key, value) in &info.key_values {
            let metadata = m
                .threat_entry_metadata
                .get_or_insert_with(ThreatEntryMetadata::default);
            metadata.entries.push(ThreatEntryMetadata_MetadataEntry {
                key: Some(key.as_bytes().to_vec()),
                value: Some(value.as_bytes().to_vec()),
                ..ThreatEntryMetadata_MetadataEntry::default()
            });
        }
        res.matches.push(m);
    }
    res.encode()
}

/// A test fixture: the histograms, the clock and the callback flag of one test.
struct Fixture {
    histograms: Histograms,
    clock: TestClock,
    callback_called: Rc<Cell<bool>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            histograms: Histograms::default(),
            clock: TestClock::default(),
            callback_called: Rc::new(Cell::new(false)),
        }
    }

    /// `CreateProtocolManager()`: the manager for the stores of the tests.
    fn create_protocol_manager(&self) -> V4GetHashProtocolManager {
        let stores_to_check: StoresToCheck = [
            url_malware_id(),
            chrome_url_api_id(),
            v4_list(
                PlatformType::CHROME_PLATFORM,
                ThreatEntryType::URL,
                ThreatType::SOCIAL_ENGINEERING,
            ),
            v4_list(
                PlatformType::CHROME_PLATFORM,
                ThreatEntryType::URL,
                ThreatType::POTENTIALLY_HARMFUL_APPLICATION,
            ),
            v4_list(
                PlatformType::CHROME_PLATFORM,
                ThreatEntryType::URL,
                ThreatType::SUBRESOURCE_FILTER,
            ),
        ]
        .into_iter()
        .collect();
        let env = V4GetHashEnv {
            network: Rc::new(NullNetwork),
            features: feature_list(),
            primitives: Rc::new(ReferencePrimitives),
            registry: Rc::new(RuleList::new(&["com"], &[])),
            random: Rc::new(TestRandom(Cell::new(1))),
            histograms: self.histograms.clone(),
            clock: Rc::new(SystemClock),
        };
        V4GetHashProtocolManager::create(env, &stores_to_check, get_test_sb_protocol_config(false))
    }

    /// `SetTestClock`: sets the clock of the test to `now`, and gives it to `pm`.
    fn set_test_clock(&self, now: Time, pm: &mut V4GetHashProtocolManager) {
        self.clock.set_now(now);
        pm.set_clock_for_tests(Rc::new(self.clock.clone()));
    }

    /// `ValidateGetV4HashResults`: a callback that checks the results, and sets the flag.
    fn validate_get_v4_hash_results(&self, expected: Vec<FullHashInfo>) -> FullHashCallback {
        let called = self.callback_called.clone();
        Box::new(move |actual: &[FullHashInfo]| {
            assert_eq!(expected.len(), actual.len());
            for (expected_result, actual_result) in expected.iter().zip(actual) {
                assert_eq!(expected_result, actual_result);
            }
            called.set(true);
        })
    }

    /// `ValidateNotificationAbuseResults`: a callback that checks the answer, and sets the flag.
    fn validate_notification_abuse_results(
        &self,
        expected_is_abusive: bool,
    ) -> NotificationAbuseCallback {
        let called = self.callback_called.clone();
        Box::new(move |actual_is_abusive: bool| {
            assert_eq!(expected_is_abusive, actual_is_abusive);
            called.set(true);
        })
    }

    fn callback_called(&self) -> bool {
        self.callback_called.get()
    }

    fn reset_callback_called(&self) {
        self.callback_called.set(false);
    }
}

/// `SetupFetcherToReturnResponse`: reports the one pending request.
fn setup_fetcher_to_return_response(
    pm: &mut V4GetHashProtocolManager,
    net_error: i32,
    response_code: i32,
    data: &[u8],
) {
    assert_eq!(pm.pending_hash_requests.len(), 1);
    let loader_id = pm
        .pending_hash_requests
        .keys()
        .copied()
        .next()
        .unwrap_or(u64::MAX);
    pm.on_url_loader_complete(loader_id, net_error, response_code, Some(data));
}

/// `SetupFullHashFetcherToReturnResponse`: reports the pending request that asks for `full_hash`.
fn setup_full_hash_fetcher_to_return_response(
    pm: &mut V4GetHashProtocolManager,
    full_hash: &FullHashStr,
    net_error: i32,
    response_code: i32,
    data: &[u8],
) {
    let mut found = None;
    for (loader_id, pending) in &pm.pending_hash_requests {
        if pending
            .full_hash_to_store_and_hash_prefixes
            .contains_key(full_hash)
        {
            assert!(found.is_none());
            found = Some(*loader_id);
        }
    }
    let loader_id = found.expect("a pending request for the full hash");
    pm.on_url_loader_complete(loader_id, net_error, response_code, Some(data));
}

/// `SetupFetcherToReturnOKResponse`.
fn setup_fetcher_to_return_ok_response(
    pm: &mut V4GetHashProtocolManager,
    infos: &[TestV4HashResponseInfo],
) {
    setup_fetcher_to_return_response(pm, NET_OK, HTTP_OK, &get_v4_hash_response(infos));
}

/// `GetStockV4HashResponseInfos`.
fn get_stock_v4_hash_response_infos() -> Vec<TestV4HashResponseInfo> {
    let mut info = TestV4HashResponseInfo::new(
        FullHashStr::from(&b"Everything's shiny, Cap'n."[..]),
        chrome_url_api_id(),
    );
    info.key_values
        .push(("permission".to_owned(), "NOTIFICATIONS".to_owned()));
    vec![info]
}

/// `GetStockV4HashResponse`.
fn get_stock_v4_hash_response() -> Vec<u8> {
    get_v4_hash_response(&get_stock_v4_hash_response_infos())
}

/// Adds `full_hash` for `list_id` with `prefix` to `map`.
fn add_match(
    map: &mut FullHashToStoreAndHashPrefixesMap,
    full_hash: &[u8],
    list_id: ListIdentifier,
    prefix: &[u8],
) {
    map.entry(full_hash.to_vec())
        .or_default()
        .push(StoreAndHashPrefix::new(list_id, prefix));
}

/// `base::Base64Decode` into `output`: on failure the output keeps its value.
fn base64_decode_into(text: &str, output: &mut Vec<u8>) {
    if let Some(decoded) = base64_decode(text) {
        *output = decoded;
    }
}

/// `ExpectUniqueSample`: exactly `count` samples, all equal to `sample`.
fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64, count: usize) {
    assert_eq!(histograms.samples(name), vec![sample; count], "{name}");
}

/// `ExpectBucketCount`.
fn expect_bucket_count(histograms: &Histograms, name: &str, sample: i64, expected_count: usize) {
    assert_eq!(
        histograms.count(name, sample),
        expected_count,
        "{name} {sample}"
    );
}

/// `ExpectTotalCount`.
fn expect_total_count(histograms: &Histograms, name: &str, expected_count: usize) {
    assert_eq!(histograms.total(name), expected_count, "{name}");
}

#[test]
fn test_get_hash_error_handling_network() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let mut matched_locally = FullHashToStoreAndHashPrefixesMap::new();
    add_match(
        &mut matched_locally,
        b"AHashFull",
        url_soc_eng_id(),
        b"AHash",
    );
    let expected_results = Vec::new();
    pm.get_full_hashes(
        matched_locally,
        &[],
        fixture.validate_get_v4_hash_results(expected_results),
    );

    // Failed request status should result in error.
    setup_fetcher_to_return_response(
        &mut pm,
        ERR_CONNECTION_RESET,
        200,
        &get_stock_v4_hash_response(),
    );

    // Should have recorded one error, but back off multiplier is unchanged.
    assert_eq!(1, pm.gethash_error_count);
    assert_eq!(1, pm.gethash_back_off_mult);
    assert!(fixture.callback_called());
}

#[test]
fn test_get_hash_error_handling_response_code() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let mut matched_locally = FullHashToStoreAndHashPrefixesMap::new();
    add_match(
        &mut matched_locally,
        b"AHashFull",
        url_soc_eng_id(),
        b"AHash",
    );
    let expected_results = Vec::new();
    pm.get_full_hashes(
        matched_locally,
        &[],
        fixture.validate_get_v4_hash_results(expected_results),
    );

    // Response code of anything other than 200 should result in error.
    setup_fetcher_to_return_response(&mut pm, NET_OK, 204, &get_stock_v4_hash_response());

    // Should have recorded one error, but back off multiplier is unchanged.
    assert_eq!(1, pm.gethash_error_count);
    assert_eq!(1, pm.gethash_back_off_mult);
    assert!(fixture.callback_called());
}

#[test]
fn test_backoff_error_histogram_count() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let mut matched_locally = FullHashToStoreAndHashPrefixesMap::new();
    add_match(
        &mut matched_locally,
        b"AHashFull",
        url_soc_eng_id(),
        b"AHash",
    );
    pm.get_full_hashes(
        matched_locally.clone(),
        &[],
        fixture.validate_get_v4_hash_results(Vec::new()),
    );

    let mut matched_locally2 = FullHashToStoreAndHashPrefixesMap::new();
    add_match(
        &mut matched_locally2,
        b"AHash2Full",
        url_soc_eng_id(),
        b"AHash2",
    );
    pm.get_full_hashes(
        matched_locally2.clone(),
        &[],
        fixture.validate_get_v4_hash_results(Vec::new()),
    );

    // Failed request status should result in error.
    setup_full_hash_fetcher_to_return_response(
        &mut pm,
        &FullHashStr::from(&b"AHashFull"[..]),
        ERR_CONNECTION_RESET,
        200,
        &get_stock_v4_hash_response(),
    );
    assert_eq!(1, pm.gethash_error_count);
    assert_eq!(1, pm.gethash_back_off_mult);
    assert!(fixture.callback_called());
    fixture.reset_callback_called();

    // The next request is in backoff, so it is answered from the cache.
    pm.get_full_hashes(
        matched_locally2,
        &[],
        fixture.validate_get_v4_hash_results(Vec::new()),
    );
    assert_eq!(1, pm.backoff_error_count);
    setup_full_hash_fetcher_to_return_response(
        &mut pm,
        &FullHashStr::from(&b"AHash2Full"[..]),
        NET_OK,
        200,
        &get_stock_v4_hash_response(),
    );

    let h = &fixture.histograms;
    expect_total_count(h, "SafeBrowsing.V4GetHash.Result.BackoffErrorCount", 1);
    expect_total_count(h, "SafeBrowsing.SBGetHash.Result.BackoffErrorCount", 1);
    expect_bucket_count(h, "SafeBrowsing.SBGetHash.CacheHitAllPrefixes", 0, 3);
    expect_bucket_count(h, "SafeBrowsing.SBGetHash.Request.CountOfPrefixes", 1, 2);
    expect_bucket_count(
        h,
        "SafeBrowsing.SBGetHash.Network.Result",
        i64::from(ERR_CONNECTION_RESET),
        1,
    );
    expect_bucket_count(h, "SafeBrowsing.SBGetHash.Network.Result", 200, 1);
    expect_total_count(h, "SafeBrowsing.SBGetHash.Network.Time", 2);
}

#[test]
fn test_get_hash_error_handling_parallel_requests() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();

    let mut matched_locally1 = FullHashToStoreAndHashPrefixesMap::new();
    add_match(
        &mut matched_locally1,
        b"AHash1Full",
        url_soc_eng_id(),
        b"AHash1",
    );
    pm.get_full_hashes(
        matched_locally1,
        &[],
        fixture.validate_get_v4_hash_results(Vec::new()),
    );

    let mut matched_locally2 = FullHashToStoreAndHashPrefixesMap::new();
    add_match(
        &mut matched_locally2,
        b"AHash2Full",
        url_soc_eng_id(),
        b"AHash2",
    );
    pm.get_full_hashes(
        matched_locally2,
        &[],
        fixture.validate_get_v4_hash_results(Vec::new()),
    );

    // Fail the first request.
    setup_full_hash_fetcher_to_return_response(
        &mut pm,
        &FullHashStr::from(&b"AHash1Full"[..]),
        ERR_CONNECTION_RESET,
        200,
        &get_stock_v4_hash_response(),
    );

    // Should have recorded one error, but back off multiplier is unchanged.
    assert_eq!(1, pm.gethash_error_count);
    assert_eq!(1, pm.gethash_back_off_mult);
    assert!(fixture.callback_called());
    expect_unique_sample(
        &fixture.histograms,
        "SafeBrowsing.V4GetHash.Result",
        V4OperationResult::NetworkError as i64,
        1,
    );
    fixture.reset_callback_called();

    // Complete the second request successfully.
    setup_full_hash_fetcher_to_return_response(
        &mut pm,
        &FullHashStr::from(&b"AHash2Full"[..]),
        NET_OK,
        200,
        &get_stock_v4_hash_response(),
    );

    // Error counters are reset.
    assert_eq!(0, pm.gethash_error_count);
    assert_eq!(1, pm.gethash_back_off_mult);
    assert!(fixture.callback_called());
    expect_bucket_count(
        &fixture.histograms,
        "SafeBrowsing.V4GetHash.Result",
        V4OperationResult::Status200 as i64,
        1,
    );
    fixture.reset_callback_called();

    // Start the third request.
    let mut matched_locally3 = FullHashToStoreAndHashPrefixesMap::new();
    add_match(
        &mut matched_locally3,
        b"AHash3Full",
        url_soc_eng_id(),
        b"AHash3",
    );
    pm.get_full_hashes(
        matched_locally3,
        &[],
        fixture.validate_get_v4_hash_results(Vec::new()),
    );

    // The request is not failed right away.
    assert!(!fixture.callback_called());

    let h = &fixture.histograms;
    // The request is not reported as MIN_WAIT_DURATION_ERROR.
    expect_bucket_count(
        h,
        "SafeBrowsing.V4GetHash.Result",
        V4OperationResult::MinWaitDurationError as i64,
        0,
    );
    expect_bucket_count(h, "SafeBrowsing.SBGetHash.CacheHitAllPrefixes", 0, 3);
    expect_bucket_count(h, "SafeBrowsing.SBGetHash.Request.CountOfPrefixes", 1, 3);
    expect_bucket_count(
        h,
        "SafeBrowsing.SBGetHash.Network.Result",
        i64::from(ERR_CONNECTION_RESET),
        1,
    );
    expect_bucket_count(h, "SafeBrowsing.SBGetHash.Network.Result", 200, 1);
    expect_total_count(h, "SafeBrowsing.SBGetHash.Network.Time", 2);
}

#[test]
fn test_get_hash_error_handling_ok() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let now = Time::UNIX_EPOCH;
    fixture.set_test_clock(now, &mut pm);
    let prefix: HashPrefixStr = b"Everything".to_vec();
    let full_hash: FullHashStr = b"Everything's shiny, Cap'n.".to_vec();
    let mut matched_locally = FullHashToStoreAndHashPrefixesMap::new();
    matched_locally
        .entry(full_hash.clone())
        .or_default()
        .push(StoreAndHashPrefix::new(chrome_url_api_id(), &prefix));
    let mut fhi = FullHashInfo::new(
        full_hash.clone(),
        chrome_url_api_id(),
        now + TimeDelta::from_secs(300),
    );
    fhi.is_notification_abusive = true;
    let expected_results = vec![fhi];
    pm.get_full_hashes(
        matched_locally,
        &[],
        fixture.validate_get_v4_hash_results(expected_results),
    );
    setup_fetcher_to_return_ok_response(&mut pm, &get_stock_v4_hash_response_infos());

    // No error, back off multiplier is unchanged.
    assert_eq!(0, pm.gethash_error_count);
    assert_eq!(1, pm.gethash_back_off_mult);

    // Verify the state of the cache.
    let cache = pm.full_hash_cache_for_tests();
    // Check the cache.
    assert_eq!(1, cache.len());
    assert_eq!(1, cache.keys().filter(|k| **k == prefix).count());
    let cached_result = &cache[&prefix];
    assert_eq!(
        cached_result.negative_expiry,
        now + TimeDelta::from_secs(600)
    );
    assert_eq!(1, cached_result.full_hash_infos.len());
    assert_eq!(
        b"Everything's shiny, Cap'n.".to_vec(),
        cached_result.full_hash_infos[0].full_hash
    );
    assert!(fixture.callback_called());

    let h = &fixture.histograms;
    let api_abuse = SbThreatType::ApiAbuse as i64;
    expect_unique_sample(h, "SafeBrowsing.V4GetHash.AttemptThreatType", api_abuse, 1);
    expect_unique_sample(h, "SafeBrowsing.SBGetHash.AttemptThreatType", api_abuse, 1);
    expect_unique_sample(
        h,
        "SafeBrowsing.V4GetHash.Network.RequestThreatType",
        api_abuse,
        1,
    );
    expect_unique_sample(
        h,
        "SafeBrowsing.SBGetHash.Network.RequestThreatType",
        api_abuse,
        1,
    );
}

#[test]
fn test_get_hash_cached_ok() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let now = SystemClock.now();
    fixture.set_test_clock(now, &mut pm);
    let prefix: HashPrefixStr = b"Everything".to_vec();
    let full_hash: FullHashStr = b"Everything's shiny, Cap'n.".to_vec();
    let mut matched_locally = FullHashToStoreAndHashPrefixesMap::new();
    matched_locally
        .entry(full_hash.clone())
        .or_default()
        .push(StoreAndHashPrefix::new(chrome_url_api_id(), &prefix));

    // Pre-populate the cache so that GetFullHashes hits the cache.
    let entry = pm.full_hash_cache.entry(prefix.clone()).or_default();
    entry.negative_expiry = now + TimeDelta::from_minutes(5);

    pm.get_full_hashes(
        matched_locally,
        &[],
        fixture.validate_get_v4_hash_results(Vec::new()),
    );
    assert!(fixture.callback_called());

    // Since it was a cache hit, only the attempt threat type metrics should be
    // logged; no network request threat type metrics should be logged.
    let h = &fixture.histograms;
    let api_abuse = SbThreatType::ApiAbuse as i64;
    expect_unique_sample(h, "SafeBrowsing.V4GetHash.AttemptThreatType", api_abuse, 1);
    expect_unique_sample(h, "SafeBrowsing.SBGetHash.AttemptThreatType", api_abuse, 1);
    expect_total_count(h, "SafeBrowsing.V4GetHash.Network.RequestThreatType", 0);
    expect_total_count(h, "SafeBrowsing.SBGetHash.Network.RequestThreatType", 0);
}

#[test]
fn test_results_not_cached_for_negative_cache_duration() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let prefix: HashPrefixStr = b"Everything".to_vec();
    let prefixes_requested = vec![prefix];
    let negative_cache_expire = Time::default();
    let full_hash: FullHashStr = b"Everything's shiny, Cap'n.".to_vec();
    let fhis = vec![FullHashInfo::new(
        full_hash,
        chrome_url_api_id(),
        Time::UNIX_EPOCH,
    )];
    pm.update_cache(&prefixes_requested, &fhis, negative_cache_expire);

    // Verify the state of the cache.
    // Check the cache.
    assert_eq!(0, pm.full_hash_cache.len());
}

/// `CollectFullHashCacheInfo`: a null negative expiry is written as 0, and a real
/// one as its milliseconds since the Unix epoch, as `InMillisecondsSinceUnixEpoch`.
#[test]
fn collect_full_hash_cache_info_writes_null_times_as_zero() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    pm.full_hash_cache
        .insert(b"null".to_vec(), CachedHashPrefixInfo::default());
    pm.full_hash_cache.insert(
        b"real".to_vec(),
        CachedHashPrefixInfo {
            negative_expiry: Time::UNIX_EPOCH + TimeDelta::from_millis(5),
            full_hash_infos: Vec::new(),
        },
    );
    let mut info = FullHashCacheInfo::default();
    pm.collect_full_hash_cache_info(&mut info);
    assert_eq!(2, info.full_hash_cache.len());
    for entry in &info.full_hash_cache {
        let expected = match entry.hash_prefix.as_deref() {
            Some("null") => 0,
            Some("real") => 5,
            other => panic!("unexpected prefix {other:?}"),
        };
        let cached = entry
            .cached_hash_prefix_info
            .as_ref()
            .expect("the cached info is set");
        assert_eq!(Some(expected), cached.negative_expiry);
    }
}

#[test]
fn test_get_hash_request() {
    let mut req = FindFullHashesRequest::default();
    let mut info = ThreatInfo::default();
    // The platform types of the request are sorted, as in the C++ std::set.
    let platform_types: BTreeSet<PlatformType> =
        [get_current_platform_type(), PlatformType::CHROME_PLATFORM]
            .into_iter()
            .collect();
    for p in platform_types {
        info.platform_types.push(p);
    }
    info.threat_entry_types.push(ThreatEntryType::URL);
    let threat_types: BTreeSet<ThreatType> = [
        ThreatType::MALWARE_THREAT,
        ThreatType::SOCIAL_ENGINEERING,
        ThreatType::POTENTIALLY_HARMFUL_APPLICATION,
        ThreatType::API_ABUSE,
        ThreatType::SUBRESOURCE_FILTER,
    ]
    .into_iter()
    .collect();
    for tt in threat_types {
        info.threat_types.push(tt);
    }
    let one: HashPrefixStr = b"hashone".to_vec();
    let two: HashPrefixStr = b"hashtwo".to_vec();
    info.threat_entries.push(ThreatEntry {
        hash: Some(one.clone()),
        ..ThreatEntry::default()
    });
    info.threat_entries.push(ThreatEntry {
        hash: Some(two.clone()),
        ..ThreatEntry::default()
    });
    req.threat_info = Some(info);

    let pm = Fixture::new().create_protocol_manager();
    req.client = Some(ClientInfo {
        client_id: Some(pm.config.client_name.clone()),
        client_version: Some(pm.config.version.clone()),
        ..ClientInfo::default()
    });
    let client_states = vec![b"client_state_1".to_vec(), b"client_state_2".to_vec()];
    req.client_states = client_states.clone();

    // Serialize and Base64 encode.
    let req_base64 = base64_encode(&req.encode());

    let prefixes_to_request = vec![one, two];
    assert_eq!(
        req_base64,
        pm.get_hash_request(&prefixes_to_request, &client_states)
    );
}

#[test]
fn test_parse_hash_response() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let now = Time::UNIX_EPOCH;
    fixture.set_test_clock(now, &mut pm);
    let full_hash: FullHashStr = b"Everything's shiny, Cap'n.".to_vec();
    let mut res = FindFullHashesResponse {
        negative_cache_duration: Some(ProtoDuration {
            seconds: Some(600),
            ..ProtoDuration::default()
        }),
        minimum_wait_duration: Some(ProtoDuration {
            seconds: Some(400),
            ..ProtoDuration::default()
        }),
        ..FindFullHashesResponse::default()
    };
    res.matches.push(ThreatMatch {
        threat_type: Some(ThreatType::API_ABUSE),
        platform_type: Some(get_current_platform_type()),
        threat_entry_type: Some(ThreatEntryType::URL),
        cache_duration: Some(ProtoDuration {
            seconds: Some(300),
            ..ProtoDuration::default()
        }),
        threat: Some(ThreatEntry {
            hash: Some(full_hash.clone()),
            ..ThreatEntry::default()
        }),
        threat_entry_metadata: Some(ThreatEntryMetadata {
            entries: vec![ThreatEntryMetadata_MetadataEntry {
                key: Some(b"permission".to_vec()),
                value: Some(b"NOTIFICATIONS".to_vec()),
                ..ThreatEntryMetadata_MetadataEntry::default()
            }],
            ..ThreatEntryMetadata::default()
        }),
        ..ThreatMatch::default()
    });
    // Add another ThreatMatch for a list we don't track. This response should
    // get dropped.
    res.matches.push(ThreatMatch {
        threat_type: Some(ThreatType::THREAT_TYPE_UNSPECIFIED),
        platform_type: Some(PlatformType::CHROME_PLATFORM),
        threat_entry_type: Some(ThreatEntryType::URL),
        cache_duration: Some(ProtoDuration {
            seconds: Some(300),
            ..ProtoDuration::default()
        }),
        threat: Some(ThreatEntry {
            hash: Some(full_hash.clone()),
            ..ThreatEntry::default()
        }),
        ..ThreatMatch::default()
    });

    let res_data = res.encode();
    let mut full_hash_infos = Vec::new();
    let mut cache_expire = Time::default();
    assert!(pm.parse_hash_response(&res_data, &mut full_hash_infos, &mut cache_expire));
    assert_eq!(now + TimeDelta::from_secs(600), cache_expire);

    // Even though the server responded with two ThreatMatch responses, one
    // should have been dropped.
    assert_eq!(1, full_hash_infos.len());
    let fhi = &full_hash_infos[0];
    assert_eq!(full_hash, fhi.full_hash);
    assert_eq!(chrome_url_api_id(), fhi.list_id);
    assert!(fhi.is_notification_abusive);
    assert_eq!(now + TimeDelta::from_secs(300), fhi.positive_expiry);
    assert_eq!(now + TimeDelta::from_secs(400), pm.next_gethash_time);
}

// Adds an entry with an ignored ThreatEntryType.
#[test]
fn test_parse_hash_response_wrong_threat_entry_type() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let now = Time::UNIX_EPOCH;
    fixture.set_test_clock(now, &mut pm);
    let res = FindFullHashesResponse {
        negative_cache_duration: Some(ProtoDuration {
            seconds: Some(600),
            ..ProtoDuration::default()
        }),
        matches: vec![ThreatMatch {
            threat_entry_type: Some(ThreatEntryType::EXECUTABLE),
            ..ThreatMatch::default()
        }],
        ..FindFullHashesResponse::default()
    };
    let res_data = res.encode();
    let mut full_hash_infos = Vec::new();
    let mut cache_expire = Time::default();
    assert!(!pm.parse_hash_response(&res_data, &mut full_hash_infos, &mut cache_expire));
    assert_eq!(now + TimeDelta::from_secs(600), cache_expire);

    // There should be no hash results.
    assert_eq!(0, full_hash_infos.len());
}

#[test]
fn test_parse_subresource_filter_metadata() {
    use SubresourceFilterLevel::{Enforce, Warn};
    use SubresourceFilterType::{Abusive, BetterAds};
    // (abusive, better ads, expected match); None means no entry for the key.
    type Case = (
        Option<&'static str>,
        Option<&'static str>,
        BTreeMap<SubresourceFilterType, SubresourceFilterLevel>,
    );
    let test_cases: [Case; 6] = [
        (
            Some("warn"),
            Some("enforce"),
            BTreeMap::from([(Abusive, Warn), (BetterAds, Enforce)]),
        ),
        (None, Some("warn"), BTreeMap::from([(BetterAds, Warn)])),
        (
            Some("asdf"),
            Some(""),
            BTreeMap::from([(Abusive, Enforce), (BetterAds, Enforce)]),
        ),
        (Some("warn"), None, BTreeMap::from([(Abusive, Warn)])),
        (None, None, BTreeMap::new()),
        (
            Some(""),
            Some(""),
            BTreeMap::from([(Abusive, Enforce), (BetterAds, Enforce)]),
        ),
    ];

    for (abusive_type, bas_type, expected_match) in test_cases {
        let fixture = Fixture::new();
        let mut pm = fixture.create_protocol_manager();
        let now = Time::UNIX_EPOCH;
        fixture.set_test_clock(now, &mut pm);
        let full_hash: FullHashStr = b"Everything's shiny, Cap'n.".to_vec();
        let mut sf = ThreatMatch {
            threat_type: Some(ThreatType::SUBRESOURCE_FILTER),
            platform_type: Some(PlatformType::CHROME_PLATFORM),
            threat_entry_type: Some(ThreatEntryType::URL),
            threat: Some(ThreatEntry {
                hash: Some(full_hash.clone()),
                ..ThreatEntry::default()
            }),
            ..ThreatMatch::default()
        };
        let mut entries = Vec::new();
        // sf_absv.
        if let Some(value) = abusive_type {
            entries.push(ThreatEntryMetadata_MetadataEntry {
                key: Some(b"sf_absv".to_vec()),
                value: Some(value.as_bytes().to_vec()),
                ..ThreatEntryMetadata_MetadataEntry::default()
            });
        }
        // sf_bas.
        if let Some(value) = bas_type {
            entries.push(ThreatEntryMetadata_MetadataEntry {
                key: Some(b"sf_bas".to_vec()),
                value: Some(value.as_bytes().to_vec()),
                ..ThreatEntryMetadata_MetadataEntry::default()
            });
        }
        if abusive_type.is_some() || bas_type.is_some() {
            sf.threat_entry_metadata = Some(ThreatEntryMetadata {
                entries,
                ..ThreatEntryMetadata::default()
            });
        }
        let sf_res = FindFullHashesResponse {
            negative_cache_duration: Some(ProtoDuration {
                seconds: Some(600),
                ..ProtoDuration::default()
            }),
            matches: vec![sf],
            ..FindFullHashesResponse::default()
        };
        let sf_data = sf_res.encode();
        let mut full_hash_infos = Vec::new();
        let mut cache_expire = Time::default();
        assert!(pm.parse_hash_response(&sf_data, &mut full_hash_infos, &mut cache_expire));
        assert_eq!(now + TimeDelta::from_secs(600), cache_expire);
        assert_eq!(1, full_hash_infos.len());
        let fhi = &full_hash_infos[0];
        assert_eq!(full_hash, fhi.full_hash);
        let list_id = v4_list(
            PlatformType::CHROME_PLATFORM,
            ThreatEntryType::URL,
            ThreatType::SUBRESOURCE_FILTER,
        );
        assert_eq!(list_id, fhi.list_id);
        assert_eq!(expected_match, fhi.metadata.subresource_filter_match);
    }
}

// Adds metadata with a key value that is not "permission".
#[test]
fn test_parse_hash_response_non_permission_metadata() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let now = Time::UNIX_EPOCH;
    fixture.set_test_clock(now, &mut pm);
    let full_hash: FullHashStr = b"Not to fret.".to_vec();
    let res = FindFullHashesResponse {
        negative_cache_duration: Some(ProtoDuration {
            seconds: Some(600),
            ..ProtoDuration::default()
        }),
        matches: vec![ThreatMatch {
            threat_type: Some(ThreatType::API_ABUSE),
            platform_type: Some(get_current_platform_type()),
            threat_entry_type: Some(ThreatEntryType::URL),
            threat: Some(ThreatEntry {
                hash: Some(full_hash.clone()),
                ..ThreatEntry::default()
            }),
            threat_entry_metadata: Some(ThreatEntryMetadata {
                entries: vec![ThreatEntryMetadata_MetadataEntry {
                    key: Some(b"notpermission".to_vec()),
                    value: Some(b"NOTGEOLOCATION".to_vec()),
                    ..ThreatEntryMetadata_MetadataEntry::default()
                }],
                ..ThreatEntryMetadata::default()
            }),
            ..ThreatMatch::default()
        }],
        ..FindFullHashesResponse::default()
    };
    let res_data = res.encode();
    let mut full_hash_infos = Vec::new();
    let mut cache_expire = Time::default();
    assert!(pm.parse_hash_response(&res_data, &mut full_hash_infos, &mut cache_expire));
    assert_eq!(now + TimeDelta::from_secs(600), cache_expire);
    assert_eq!(1, full_hash_infos.len());
    let fhi = &full_hash_infos[0];
    assert_eq!(full_hash, fhi.full_hash);
    assert_eq!(chrome_url_api_id(), fhi.list_id);
    assert!(!fhi.is_notification_abusive);
}

#[test]
fn test_parse_hash_response_inconsistent_threat_types() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let res = FindFullHashesResponse {
        negative_cache_duration: Some(ProtoDuration {
            seconds: Some(600),
            ..ProtoDuration::default()
        }),
        matches: vec![
            ThreatMatch {
                threat_type: Some(ThreatType::API_ABUSE),
                platform_type: Some(PlatformType::CHROME_PLATFORM),
                threat_entry_type: Some(ThreatEntryType::URL),
                threat: Some(ThreatEntry {
                    hash: Some(b"Everything's shiny, Cap'n.".to_vec()),
                    ..ThreatEntry::default()
                }),
                threat_entry_metadata: Some(ThreatEntryMetadata {
                    entries: vec![ThreatEntryMetadata_MetadataEntry::default()],
                    ..ThreatEntryMetadata::default()
                }),
                ..ThreatMatch::default()
            },
            ThreatMatch {
                threat_type: Some(ThreatType::MALWARE_THREAT),
                threat_entry_type: Some(ThreatEntryType::URL),
                threat: Some(ThreatEntry {
                    hash: Some(b"Not to fret.".to_vec()),
                    ..ThreatEntry::default()
                }),
                ..ThreatMatch::default()
            },
        ],
        ..FindFullHashesResponse::default()
    };
    let res_data = res.encode();
    let mut full_hash_infos = Vec::new();
    let mut cache_expire = Time::default();
    assert!(!pm.parse_hash_response(&res_data, &mut full_hash_infos, &mut cache_expire));
}

// Checks that results are looked up correctly in the cache.
#[test]
fn get_cached_results() {
    let fixture = Fixture::new();
    let now = Time::UNIX_EPOCH;
    let full_hash: FullHashStr = b"example".to_vec();
    let prefix: HashPrefixStr = b"exam".to_vec();
    let mut matched_locally = FullHashToStoreAndHashPrefixesMap::new();
    add_match(&mut matched_locally, &full_hash, url_malware_id(), &prefix);
    let mut pm = fixture.create_protocol_manager();

    {
        let mut prefixes_to_request = Vec::new();
        let mut cached_full_hash_infos = Vec::new();
        pm.full_hash_cache.clear();
        // Test with an empty cache. (Case: 2)
        pm.get_full_hash_cached_results(
            &matched_locally,
            now,
            &mut prefixes_to_request,
            &mut cached_full_hash_infos,
        );
        assert!(pm.full_hash_cache.is_empty());
        assert_eq!(1, prefixes_to_request.len());
        assert_eq!(prefix, prefixes_to_request[0]);
        assert!(cached_full_hash_infos.is_empty());
    }
    {
        let mut prefixes_to_request = Vec::new();
        let mut cached_full_hash_infos = Vec::new();
        pm.full_hash_cache.clear();
        // Prefix has a cache entry but full hash is not there. (Case: 1-b-i)
        let entry = pm.full_hash_cache.entry(prefix.clone()).or_default();
        entry.negative_expiry = now + TimeDelta::from_minutes(5);
        pm.get_full_hash_cached_results(
            &matched_locally,
            now,
            &mut prefixes_to_request,
            &mut cached_full_hash_infos,
        );
        assert!(prefixes_to_request.is_empty());
        assert!(cached_full_hash_infos.is_empty());
    }
    {
        let mut prefixes_to_request = Vec::new();
        let mut cached_full_hash_infos = Vec::new();
        pm.full_hash_cache.clear();
        // Expired negative cache entry. (Case: 1-b-ii)
        let entry = pm.full_hash_cache.entry(prefix.clone()).or_default();
        entry.negative_expiry = now - TimeDelta::from_minutes(5);
        pm.get_full_hash_cached_results(
            &matched_locally,
            now,
            &mut prefixes_to_request,
            &mut cached_full_hash_infos,
        );
        assert_eq!(1, prefixes_to_request.len());
        assert_eq!(prefix, prefixes_to_request[0]);
        assert!(cached_full_hash_infos.is_empty());
    }
    {
        let mut prefixes_to_request = Vec::new();
        let mut cached_full_hash_infos = Vec::new();
        pm.full_hash_cache.clear();
        // Now put unexpired full hash in the cache. (Case: 1-a-i)
        let entry = pm.full_hash_cache.entry(prefix.clone()).or_default();
        entry.negative_expiry = now + TimeDelta::from_minutes(5);
        entry.full_hash_infos.push(FullHashInfo::new(
            full_hash.clone(),
            url_malware_id(),
            now + TimeDelta::from_minutes(3),
        ));
        pm.get_full_hash_cached_results(
            &matched_locally,
            now,
            &mut prefixes_to_request,
            &mut cached_full_hash_infos,
        );
        assert!(prefixes_to_request.is_empty());
        assert_eq!(1, cached_full_hash_infos.len());
        assert_eq!(full_hash, cached_full_hash_infos[0].full_hash);
    }
    {
        let mut prefixes_to_request = Vec::new();
        let mut cached_full_hash_infos = Vec::new();
        pm.full_hash_cache.clear();
        // Expire the full hash in the cache. (Case: 1-a-ii)
        let entry = pm.full_hash_cache.entry(prefix.clone()).or_default();
        entry.negative_expiry = now + TimeDelta::from_minutes(5);
        entry.full_hash_infos.push(FullHashInfo::new(
            full_hash.clone(),
            url_malware_id(),
            now - TimeDelta::from_minutes(3),
        ));
        pm.get_full_hash_cached_results(
            &matched_locally,
            now,
            &mut prefixes_to_request,
            &mut cached_full_hash_infos,
        );
        assert_eq!(1, prefixes_to_request.len());
        assert_eq!(prefix, prefixes_to_request[0]);
        assert!(cached_full_hash_infos.is_empty());
    }
}

#[test]
fn test_updates_are_merged() {
    // We'll add one of the requested FullHashInfo objects into the cache, and
    // inject the other one as a response from the server. The result should
    // include both FullHashInfo objects.
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    let prefix_1: HashPrefixStr = b"exam".to_vec();
    let full_hash_1: FullHashStr = b"example".to_vec();
    let prefix_2: HashPrefixStr = b"Everything".to_vec();
    let full_hash_2: FullHashStr = b"Everything's shiny, Cap'n.".to_vec();
    let now = SystemClock.now();
    fixture.set_test_clock(now, &mut pm);

    let entry = pm.full_hash_cache.entry(prefix_1.clone()).or_default();
    entry.negative_expiry = now + TimeDelta::from_minutes(100);
    // Put one unexpired full hash in the cache for a store we'll look in.
    entry.full_hash_infos.push(FullHashInfo::new(
        full_hash_1.clone(),
        url_malware_id(),
        now + TimeDelta::from_secs(200),
    ));
    // Put one unexpired full hash in the cache for a store we'll not look in.
    entry.full_hash_infos.push(FullHashInfo::new(
        full_hash_1.clone(),
        url_soc_eng_id(),
        now + TimeDelta::from_secs(200),
    ));

    // Request full hash information from two stores.
    let mut matched_locally = FullHashToStoreAndHashPrefixesMap::new();
    add_match(
        &mut matched_locally,
        &full_hash_1,
        url_malware_id(),
        &prefix_1,
    );
    add_match(
        &mut matched_locally,
        &full_hash_2,
        chrome_url_api_id(),
        &prefix_2,
    );

    // Expect full hash information from both stores.
    let mut second = FullHashInfo::new(
        full_hash_2.clone(),
        chrome_url_api_id(),
        now + TimeDelta::from_secs(300),
    );
    second.is_notification_abusive = true;
    let expected_results = vec![
        FullHashInfo::new(
            full_hash_1.clone(),
            url_malware_id(),
            now + TimeDelta::from_secs(200),
        ),
        second,
    ];
    pm.get_full_hashes(
        matched_locally,
        &[],
        fixture.validate_get_v4_hash_results(expected_results),
    );
    setup_fetcher_to_return_ok_response(&mut pm, &get_stock_v4_hash_response_infos());

    // No error, back off multiplier is unchanged.
    assert_eq!(0, pm.gethash_error_count);
    assert_eq!(1, pm.gethash_back_off_mult);

    // Verify the state of the cache.
    assert_eq!(2, pm.full_hash_cache.len());
    let cached_result_1 = &pm.full_hash_cache[&prefix_1];
    assert_eq!(
        cached_result_1.negative_expiry,
        now + TimeDelta::from_minutes(100)
    );
    assert_eq!(2, cached_result_1.full_hash_infos.len());
    assert_eq!(full_hash_1, cached_result_1.full_hash_infos[0].full_hash);
    assert_eq!(url_malware_id(), cached_result_1.full_hash_infos[0].list_id);

    let cached_result_2 = &pm.full_hash_cache[&prefix_2];
    assert_eq!(
        cached_result_2.negative_expiry,
        now + TimeDelta::from_secs(600)
    );
    assert_eq!(1, cached_result_2.full_hash_infos.len());
    assert_eq!(full_hash_2, cached_result_2.full_hash_infos[0].full_hash);
    assert_eq!(
        chrome_url_api_id(),
        cached_result_2.full_hash_infos[0].list_id
    );
    assert!(fixture.callback_called());
}

/// The URL of the notification abuse tests.
fn abuse_test_url() -> GURL {
    GURL::from_bytes(&Url::default(), b"https://www.example.com/more")
}

// The server responds back with full hash information containing metadata
// information for one of the full hashes for the URL in test.
#[test]
fn test_get_full_hashes_for_notification_abuse_abusive() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    pm.get_full_hashes_for_notification_abuse(
        &abuse_test_url(),
        &[],
        fixture.validate_notification_abuse_results(true),
    );

    // The following two random looking strings value are two of the full hashes
    // produced by UrlToFullHashes in sb_protocol_manager_util.h for the URL:
    // "https://www.example.com"
    let mut infos = Vec::new();
    let mut full_hash: FullHashStr = Vec::new();
    base64_decode_into(
        "1ZzJ0/7NjPkg6t0DAS8L5Jf7jA48Pn7opQcP4UXYeXc=",
        &mut full_hash,
    );
    let mut info = TestV4HashResponseInfo::new(full_hash.clone(), chrome_url_api_id());
    info.key_values
        .push(("permission".to_owned(), "NOTIFICATIONS".to_owned()));
    infos.push(info);

    // The second string is not valid standard base64, so the decoding fails
    // and the full hash keeps its previous value, as in the C++ test.
    base64_decode_into(
        "c9mG4AkGXxgsELy2pF2z1u2pSY-JMGVK8mU_ipOM2AE=",
        &mut full_hash,
    );
    let mut info = TestV4HashResponseInfo::new(full_hash.clone(), chrome_url_api_id());
    info.key_values
        .push(("permission".to_owned(), "AUDIO_CAPTURE".to_owned()));
    infos.push(info);

    full_hash = b"Everything's shiny, Cap'n.".to_vec();
    let mut info = TestV4HashResponseInfo::new(full_hash, chrome_url_api_id());
    info.key_values
        .push(("permission".to_owned(), "GEOLOCATION".to_owned()));
    infos.push(info);

    setup_fetcher_to_return_ok_response(&mut pm, &infos);
    assert!(fixture.callback_called());
}

#[test]
fn test_get_full_hashes_for_notification_abuse_not_abusive() {
    let fixture = Fixture::new();
    let mut pm = fixture.create_protocol_manager();
    pm.get_full_hashes_for_notification_abuse(
        &abuse_test_url(),
        &[],
        fixture.validate_notification_abuse_results(false),
    );

    let mut infos = Vec::new();
    let mut full_hash: FullHashStr = Vec::new();
    base64_decode_into(
        "1ZzJ0/7NjPkg6t0DAS8L5Jf7jA48Pn7opQcP4UXYeXc=",
        &mut full_hash,
    );
    let mut info = TestV4HashResponseInfo::new(full_hash, chrome_url_api_id());
    info.key_values
        .push(("permission".to_owned(), "GEOLOCATION".to_owned()));
    infos.push(info);
    setup_fetcher_to_return_ok_response(&mut pm, &infos);
    assert!(fixture.callback_called());
}
