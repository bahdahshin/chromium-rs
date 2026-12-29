// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v5_search_hashes_cache_unittest.cc`.
//!
//! Each `TEST_P` of the C++ file is two tests here: `_sbv5` runs with
//! `kLocalListsUseSBv5` enabled, and `_hprt` runs without it.
//!
//! The C++ `TaskEnvironment` with mock time is a [`TaskQueue`] here. The cache
//! takes that queue as its clock, so `FastForwardBy` is `fast_forward_by`.

use std::collections::{BTreeSet, HashMap};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_history_s1::url_row::URLRow;
use components_safe_browsing_s3::hash_realtime_utils::is_hash_detail_relevant;
use components_safe_browsing_s4::sb_protocol_manager_util::SbProtocolManagerUtil;
use crypto_s1::hash::sha256;
use crypto_s1::reference::ReferencePrimitives;
use net_base_s1::registry_controlled_domain::RuleList;
use url_parse_s1::gurl;

use super::*;

/// `kArtificialHashRealTimeUnsafeUrl`.
const ARTIFICIAL_HASH_REAL_TIME_UNSAFE_URL: &str = "https://example.test";

/// The public suffixes that the tests need. `appspot.com` is a private
/// registry, so it is not a suffix when private registries are excluded.
fn registry() -> RuleList {
    RuleList::new(
        &["com", "net", "org", "edu", "uk", "co.uk", "ca"],
        &["appspot.com"],
    )
}

/// The feature list with or without `LOCAL_LISTS_USE_S_BV5`.
fn features(use_v5: bool) -> FeatureList {
    let mut list = FeatureList::default();
    list.set_enabled(&LOCAL_LISTS_USE_S_BV5, use_v5);
    list
}

/// `SbProtocolManagerUtil::UrlToFullHashes()` with real SHA-256.
fn url_full_hashes(use_v5: bool, url: &GURL) -> Vec<Vec<u8>> {
    let mut full_hashes = Vec::new();
    SbProtocolManagerUtil::url_to_full_hashes(
        &features(use_v5),
        &ReferencePrimitives,
        url,
        &mut full_hashes,
        &registry(),
    );
    full_hashes
}

/// The hash prefix of the first four bytes of `text`'s SHA-256.
fn sha256_prefix(text: &str) -> Vec<u8> {
    sha256(&ReferencePrimitives, text.as_bytes())[..4].to_vec()
}

fn spec(url: &GURL) -> &str {
    std::str::from_utf8(url.spec()).unwrap_or_default()
}

fn p(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

fn prefixes(list: &[&str]) -> Vec<Vec<u8>> {
    list.iter().map(|s| p(s)).collect()
}

fn set(list: &[&str]) -> BTreeSet<Vec<u8>> {
    list.iter().map(|s| p(s)).collect()
}

fn once_set(prefix: Vec<u8>) -> BTreeSet<Vec<u8>> {
    std::iter::once(prefix).collect()
}

/// `CreateCacheDuration()`.
fn dur(seconds: i64, nanos: i32) -> V5Duration {
    V5Duration {
        seconds,
        nanos,
        ..Default::default()
    }
}

fn seconds(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

/// `CreateBasicFullHash()`. It does not populate the attributes.
fn basic_full_hash(full_hash: &str, threat_types: &[ThreatType]) -> FullHash {
    FullHash {
        full_hash: p(full_hash),
        full_hash_details: threat_types
            .iter()
            .map(|&threat_type| FullHash_FullHashDetail {
                threat_type,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// `AddThreatTypeAndAttributes()`.
fn add_threat_type_and_attributes(
    full_hash: &mut FullHash,
    threat_type: ThreatType,
    attributes: &[ThreatAttribute],
) {
    full_hash.full_hash_details.push(FullHash_FullHashDetail {
        threat_type,
        attributes: attributes.to_vec(),
        ..Default::default()
    });
}

/// `CacheEntry()`: caches one full hash with `MALWARE`, under its own prefix.
fn cache_entry(cache: &mut V5SearchHashesCache, full_hash: &str, cache_duration_seconds: i64) {
    cache.cache_search_hashes_response(
        &[p(&full_hash[..4])],
        &[basic_full_hash(full_hash, &[ThreatType::MALWARE])],
        &dur(cache_duration_seconds, 0),
    );
}

type Results = HashMap<Vec<u8>, Vec<FullHash>>;

/// `cache_results[prefix]`, for a prefix that is in the results.
fn entry<'a>(results: &'a Results, prefix: &str) -> &'a Vec<FullHash> {
    results
        .get(prefix.as_bytes())
        .unwrap_or_else(|| panic!("no entry for {prefix}"))
}

/// `cache->SearchCache({prefix}).contains(prefix)`.
fn has_bytes(cache: &V5SearchHashesCache, prefix: &[u8]) -> bool {
    cache
        .search_cache(&once_set(prefix.to_vec()))
        .contains_key(prefix)
}

fn has(cache: &V5SearchHashesCache, prefix: &str) -> bool {
    has_bytes(cache, prefix.as_bytes())
}

/// `GetNumCacheEntries()`: includes expired entries that are not cleaned up.
fn num_entries(cache: &V5SearchHashesCache) -> usize {
    cache.state.borrow().cache.len()
}

/// `ValidateCacheContents`-style check: each prefix is present or not.
fn validate(cache: &V5SearchHashesCache, expected: &[(&str, bool)]) {
    for (prefix, present) in expected {
        assert_eq!(has(cache, prefix), *present, "prefix {prefix}");
    }
}

/// The histograms that the cache records. The tester looks only at samples
/// recorded since the last reset, of any of these names.
const HISTOGRAM_NAMES: [&str; 10] = [
    "SafeBrowsing.V5Cache.CacheHit",
    "SafeBrowsing.HPRT.CacheHit",
    "SafeBrowsing.V5Cache.CacheDuration.InitialOnSet",
    "SafeBrowsing.HPRT.CacheDuration.InitialOnSet",
    "SafeBrowsing.V5Cache.CacheDuration.RemainingOnHit",
    "SafeBrowsing.HPRT.CacheDuration.RemainingOnHit",
    "SafeBrowsing.V5Cache.HashPrefixCount",
    "SafeBrowsing.V5Cache.FullHashCount",
    "SafeBrowsing.HPRT.Cache.HashPrefixCount",
    "SafeBrowsing.HPRT.Cache.FullHashCount",
];

/// The test fixture. It stands for `V5SearchHashesCacheTest`, with the clock,
/// the histogram tester and the feature parameter.
struct Fixture {
    use_v5: bool,
    queue: TaskQueue,
    histograms: Histograms,
    /// For each histogram, how many samples the last reset has passed over.
    consumed: HashMap<String, usize>,
}

impl Fixture {
    fn new(use_v5: bool) -> Self {
        Self {
            use_v5,
            queue: TaskQueue::default(),
            histograms: Histograms::default(),
            consumed: HashMap::new(),
        }
    }

    /// `std::make_unique<V5SearchHashesCache>(nullptr)`, with the artificial
    /// switch of `artificial_url`, or none if it is empty.
    fn cache_with(
        &self,
        history_service_present: bool,
        artificial_url: &str,
    ) -> V5SearchHashesCache {
        let use_v5 = self.use_v5;
        V5SearchHashesCache::new_with_task_queue(
            self.queue.clone(),
            features(use_v5),
            self.histograms.clone(),
            Box::new(move |url: &GURL| url_full_hashes(use_v5, url)),
            Box::new(is_hash_detail_relevant),
            history_service_present,
            artificial_url,
        )
    }

    fn cache(&self) -> V5SearchHashesCache {
        self.cache_with(false, "")
    }

    /// `task_environment_.FastForwardBy()`.
    fn fast_forward(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }

    fn prefix(&self) -> &'static str {
        if self.use_v5 {
            "SafeBrowsing.V5Cache"
        } else {
            "SafeBrowsing.HPRT"
        }
    }

    /// The samples of `name` since the last reset.
    fn since(&self, name: &str) -> Vec<i64> {
        let all = self.histograms.samples(name);
        let from = self.consumed.get(name).copied().unwrap_or(0);
        all.get(from..).unwrap_or_default().to_vec()
    }

    /// `histogram_tester_ = std::make_unique<base::HistogramTester>()`.
    fn reset(&mut self) {
        for name in HISTOGRAM_NAMES {
            let len = self.histograms.samples(name).len();
            self.consumed.insert(name.to_owned(), len);
        }
    }

    /// `ExpectBucketCount()`.
    fn expect_bucket_count(&self, name: &str, sample: i64, expected_count: usize) {
        let count = self.since(name).iter().filter(|&&s| s == sample).count();
        assert_eq!(count, expected_count, "{name}, sample {sample}");
    }

    /// `ExpectUniqueSample()`.
    fn expect_unique_sample(&self, name: &str, sample: i64, expected_bucket_count: usize) {
        let samples = self.since(name);
        assert_eq!(samples.len(), expected_bucket_count, "{name}");
        assert!(
            samples.iter().all(|&s| s == sample),
            "{name}: {samples:?}, expected {sample}"
        );
    }

    /// `ExpectTotalCount()`.
    fn expect_total_count(&self, name: &str, expected_count: usize) {
        assert_eq!(self.since(name).len(), expected_count, "{name}");
    }

    /// `CheckAndResetCacheHitsAndMisses()`.
    fn check_hits(&mut self, num_hits: usize, num_misses: usize) {
        let name = format!("{}.CacheHit", self.prefix());
        self.expect_bucket_count(&name, 1, num_hits);
        self.expect_bucket_count(&name, 0, num_misses);
        self.reset();
    }

    /// `CheckAndResetCacheDurationLogs()`, in seconds.
    fn check_duration_logs(
        &mut self,
        initial_cache_duration_sec: Option<i64>,
        remaining_cache_duration_sec: Option<i64>,
    ) {
        let initial = format!("{}.CacheDuration.InitialOnSet", self.prefix());
        match initial_cache_duration_sec {
            // Seconds to milliseconds.
            Some(sec) => self.expect_unique_sample(&initial, sec * 1000, 1),
            None => self.expect_total_count(&initial, 0),
        }
        let remaining = format!("{}.CacheDuration.RemainingOnHit", self.prefix());
        match remaining_cache_duration_sec {
            Some(sec) => self.expect_unique_sample(&remaining, sec * 1000, 1),
            None => self.expect_total_count(&remaining, 0),
        }
        self.reset();
    }

    /// `CheckAndResetCacheSizeOnClear()`.
    fn check_size_on_clear(&mut self, num_hash_prefixes: i64, num_full_hashes: i64) {
        let (prefix_name, full_hash_name) = if self.use_v5 {
            (
                "SafeBrowsing.V5Cache.HashPrefixCount",
                "SafeBrowsing.V5Cache.FullHashCount",
            )
        } else {
            (
                "SafeBrowsing.HPRT.Cache.HashPrefixCount",
                "SafeBrowsing.HPRT.Cache.FullHashCount",
            )
        };
        self.expect_bucket_count(prefix_name, num_hash_prefixes, 1);
        self.expect_bucket_count(full_hash_name, num_full_hashes, 1);
        self.reset();
    }
}

/// Makes a `TEST_P` into two tests, one for each value of the parameter.
macro_rules! both_params {
    ($body:ident, $sbv5:ident, $hprt:ident) => {
        #[test]
        fn $sbv5() {
            $body(true);
        }

        #[test]
        fn $hprt() {
            $body(false);
        }
    };
}

fn cache_matching_empty_cache(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let cache = fx.cache();
    assert!(cache.search_cache(&set(&[])).is_empty());
    fx.check_hits(0, 0);
    assert!(cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(0, 1);
    assert!(cache.search_cache(&set(&["aaaa", "bbbb"])).is_empty());
    fx.check_hits(0, 2);
}
both_params!(
    cache_matching_empty_cache,
    cache_matching_empty_cache_sbv5,
    cache_matching_empty_cache_hprt
);

fn cache_matching_basic_functionality(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    // The inputs are destructed after the call, which the cache must survive.
    {
        let requested_hash_prefixes = prefixes(&["aaaa", "bbbb", "cccc", "dddd"]);
        let response_full_hashes = vec![
            basic_full_hash(
                "aaaa1111111111111111111111111111",
                &[
                    ThreatType::SOCIAL_ENGINEERING,
                    ThreatType::MALWARE,
                    ThreatType::UNWANTED_SOFTWARE,
                    ThreatType::NOTIFICATION_ABUSE,
                ],
            ),
            basic_full_hash("aaaa2222222222222222222222222222", &[ThreatType::MALWARE]),
            basic_full_hash(
                "aaaa3333333333333333333333333333",
                &[ThreatType::NOTIFICATION_ABUSE],
            ),
            basic_full_hash(
                "cccc1111111111111111111111111111",
                &[
                    ThreatType::NOTIFICATION_ABUSE,
                    ThreatType::ABUSIVE_EXPERIENCE_VIOLATION,
                    ThreatType::BETTER_ADS_VIOLATION,
                    ThreatType::ABUSIVE_EXPERIENCE_VIOLATION,
                    ThreatType::POTENTIALLY_HARMFUL_APPLICATION,
                ],
            ),
        ];
        cache.cache_search_hashes_response(
            &requested_hash_prefixes,
            &response_full_hashes,
            &dur(300, 0),
        );
    }

    // Searching for no prefix or for prefixes not in the request should yield
    // empty cache results.
    assert!(cache.search_cache(&set(&[])).is_empty());
    fx.check_hits(0, 0);
    assert!(cache.search_cache(&set(&["eeee"])).is_empty());
    fx.check_hits(0, 1);
    assert!(cache.search_cache(&set(&["eeee", "ffff"])).is_empty());
    fx.check_hits(0, 2);

    let cache_results = cache.search_cache(&set(&["aaaa", "bbbb", "cccc", "dddd", "eeee", "ffff"]));
    fx.check_hits(4, 2);

    // Don't expect cache results for eeee and ffff, since they are not in the
    // cache. Expect cache results for all other prefixes.
    assert_eq!(cache_results.len(), 4);
    assert!(cache_results.contains_key("aaaa".as_bytes()));
    assert!(cache_results.contains_key("bbbb".as_bytes()));
    assert!(cache_results.contains_key("cccc".as_bytes()));
    assert!(cache_results.contains_key("dddd".as_bytes()));
    assert!(!cache_results.contains_key("eeee".as_bytes()));
    assert!(!cache_results.contains_key("ffff".as_bytes()));

    // bbbb and dddd should both have empty results, because they did not have any
    // corresponding full hashes.
    assert!(entry(&cache_results, "bbbb").is_empty());
    assert!(entry(&cache_results, "dddd").is_empty());
    if use_v5 {
        // All results are included for cccc when the kLocalListsUseSBv5 feature is
        // enabled.
        let cccc = entry(&cache_results, "cccc");
        assert_eq!(cccc.len(), 1);
        let cccc1 = &cccc[0];
        assert_eq!(cccc1.full_hash, p("cccc1111111111111111111111111111"));
        let details = &cccc1.full_hash_details;
        assert_eq!(details.len(), 5);
        assert_eq!(details[0].threat_type, ThreatType::NOTIFICATION_ABUSE);
        assert_eq!(
            details[1].threat_type,
            ThreatType::ABUSIVE_EXPERIENCE_VIOLATION
        );
        assert_eq!(details[2].threat_type, ThreatType::BETTER_ADS_VIOLATION);
        assert_eq!(
            details[3].threat_type,
            ThreatType::ABUSIVE_EXPERIENCE_VIOLATION
        );
        assert_eq!(
            details[4].threat_type,
            ThreatType::POTENTIALLY_HARMFUL_APPLICATION
        );
    } else {
        // cccc should also have empty results, because the threat types returned by
        // the server for that full hash were not relevant for hash-prefix real-time
        // lookups.
        assert!(entry(&cache_results, "cccc").is_empty());
    }

    // When kLocalListsUseSBv5 is enabled, aaaa should match aaaa...1, aaaa...2,
    // and aaaa...3. When disabled, aaaa should match both aaaa...1 and aaaa...2,
    // but not aaaa...3 due to HPRT-irrelevant threat types.
    let aaaa = entry(&cache_results, "aaaa");
    assert_eq!(aaaa.len(), if use_v5 { 3 } else { 2 });

    // aaaa...1
    let aaaa1 = &aaaa[0];
    assert_eq!(aaaa1.full_hash, p("aaaa1111111111111111111111111111"));
    let details = &aaaa1.full_hash_details;
    // When kLocalListsUseSBv5 is disabled, only contains HPRT-relevant threat
    // types.
    assert_eq!(details.len(), if use_v5 { 4 } else { 3 });
    assert_eq!(details[0].threat_type, ThreatType::SOCIAL_ENGINEERING);
    assert!(details[0].attributes.is_empty());
    assert_eq!(details[1].threat_type, ThreatType::MALWARE);
    assert!(details[1].attributes.is_empty());
    assert_eq!(details[2].threat_type, ThreatType::UNWANTED_SOFTWARE);
    assert!(details[2].attributes.is_empty());
    if use_v5 {
        assert_eq!(details[3].threat_type, ThreatType::NOTIFICATION_ABUSE);
        assert!(details[3].attributes.is_empty());
    }

    // aaaa...2 should have one threat type (malware).
    let aaaa2 = &aaaa[1];
    assert_eq!(aaaa2.full_hash, p("aaaa2222222222222222222222222222"));
    assert_eq!(aaaa2.full_hash_details.len(), 1);
    assert_eq!(aaaa2.full_hash_details[0].threat_type, ThreatType::MALWARE);
    assert!(aaaa2.full_hash_details[0].attributes.is_empty());

    // aaaa...3 is present when kLocalListsUseSBv5 is enabled
    if use_v5 {
        let aaaa3 = &aaaa[2];
        assert_eq!(aaaa3.full_hash, p("aaaa3333333333333333333333333333"));
        assert_eq!(aaaa3.full_hash_details.len(), 1);
        assert_eq!(
            aaaa3.full_hash_details[0].threat_type,
            ThreatType::NOTIFICATION_ABUSE
        );
        assert!(aaaa3.full_hash_details[0].attributes.is_empty());
    }
}
both_params!(
    cache_matching_basic_functionality,
    cache_matching_basic_functionality_sbv5,
    cache_matching_basic_functionality_hprt
);

fn cache_matching_expiration(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    {
        cache.cache_search_hashes_response(
            &prefixes(&["aaaa"]),
            &[basic_full_hash(
                "aaaa1111111111111111111111111111",
                &[
                    ThreatType::SOCIAL_ENGINEERING,
                    ThreatType::MALWARE,
                    ThreatType::UNWANTED_SOFTWARE,
                    ThreatType::NOTIFICATION_ABUSE,
                ],
            )],
            &dur(300, 0),
        );
    }
    fx.fast_forward(seconds(299));
    {
        cache.cache_search_hashes_response(
            &prefixes(&["cccc"]),
            &[basic_full_hash(
                "cccc1111111111111111111111111111",
                &[ThreatType::MALWARE],
            )],
            &dur(300, 0),
        );
    }

    // aaaa expires at 300 seconds. cccc expires at 599 seconds.
    // Current time = 299 seconds. aaaa and cccc have not expired.
    assert!(!cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(1, 0);
    assert!(!cache.search_cache(&set(&["cccc"])).is_empty());
    fx.check_hits(1, 0);
    assert_eq!(cache.search_cache(&set(&["aaaa", "cccc"])).len(), 2);
    fx.check_hits(2, 0);
    // Current time = 300 seconds. aaaa has expired. cccc has not expired.
    fx.fast_forward(seconds(1));
    assert!(cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(0, 1);
    assert!(!cache.search_cache(&set(&["cccc"])).is_empty());
    fx.check_hits(1, 0);
    assert_eq!(cache.search_cache(&set(&["aaaa", "cccc"])).len(), 1);
    fx.check_hits(1, 1);
    // Current time = 598 seconds. aaaa has expired. cccc has not expired.
    fx.fast_forward(seconds(298));
    assert!(cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(0, 1);
    assert!(!cache.search_cache(&set(&["cccc"])).is_empty());
    fx.check_hits(1, 0);
    assert_eq!(cache.search_cache(&set(&["aaaa", "cccc"])).len(), 1);
    fx.check_hits(1, 1);
    // Current time = 599 seconds. aaaa and cccc have expired.
    fx.fast_forward(seconds(1));
    assert!(cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(0, 1);
    assert!(cache.search_cache(&set(&["cccc"])).is_empty());
    fx.check_hits(0, 1);
    assert!(cache.search_cache(&set(&["aaaa", "cccc"])).is_empty());
    fx.check_hits(0, 2);
}
both_params!(
    cache_matching_expiration,
    cache_matching_expiration_sbv5,
    cache_matching_expiration_hprt
);

fn cache_matching_expiration_nanos(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    {
        cache.cache_search_hashes_response(
            &prefixes(&["aaaa"]),
            &[basic_full_hash(
                "aaaa1111111111111111111111111111",
                &[
                    ThreatType::SOCIAL_ENGINEERING,
                    ThreatType::MALWARE,
                    ThreatType::UNWANTED_SOFTWARE,
                    ThreatType::NOTIFICATION_ABUSE,
                ],
            )],
            &dur(300, 500_000_000),
        );
    }
    fx.fast_forward(seconds(300));

    // aaaa expires at 300.5 seconds.
    // Current time = 300.0 seconds. aaaa has not expired.
    assert!(!cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(1, 0);
    // Current time = 300.5 seconds. aaaa has expired.
    fx.fast_forward(TimeDelta::from_micros(500_000));
    assert!(cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(0, 1);
}
both_params!(
    cache_matching_expiration_nanos,
    cache_matching_expiration_nanos_sbv5,
    cache_matching_expiration_nanos_hprt
);

fn cache_matching_expiration_upper_bound(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let seven_days_sec: i64 = 7 * 24 * 60 * 60;
    let test_cases = [
        ("SevenDaysPlusNanos", seven_days_sec, 500_000_000),
        ("Int64MaxSeconds", i64::MAX, 0),
    ];

    for (name, cache_seconds, cache_nanos) in test_cases {
        fx.reset();
        let mut cache = fx.cache();
        cache.cache_search_hashes_response(
            &prefixes(&["aaaa"]),
            &[basic_full_hash(
                "aaaa1111111111111111111111111111",
                &[ThreatType::MALWARE],
            )],
            &dur(cache_seconds, cache_nanos),
        );
        fx.check_duration_logs(Some(seven_days_sec), None);

        fx.fast_forward(TimeDelta::from_days(7) - seconds(1));
        assert!(!cache.search_cache(&set(&["aaaa"])).is_empty(), "{name}");
        fx.check_duration_logs(None, Some(1));

        fx.fast_forward(seconds(1));
        assert!(cache.search_cache(&set(&["aaaa"])).is_empty(), "{name}");
        cache.clear_expired_results();
        assert_eq!(num_entries(&cache), 0, "{name}");
    }
}
both_params!(
    cache_matching_expiration_upper_bound,
    cache_matching_expiration_upper_bound_sbv5,
    cache_matching_expiration_upper_bound_hprt
);

fn cache_matching_negative_duration(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let test_cases = [
        ("NegativeSeconds", -300, 0),
        ("Int64MinSeconds", i64::MIN, 0),
        ("NegativeSubMicrosecondNanos", 0, -500),
        ("NegativeSecondsMaxNanos", -1, i32::MAX),
    ];

    for (name, cache_seconds, cache_nanos) in test_cases {
        let mut cache = fx.cache();
        fx.reset();
        cache.cache_search_hashes_response(
            &prefixes(&["aaaa"]),
            &[basic_full_hash(
                "aaaa1111111111111111111111111111",
                &[ThreatType::MALWARE],
            )],
            &dur(cache_seconds, cache_nanos),
        );
        fx.check_duration_logs(Some(0), None);

        assert!(cache.search_cache(&set(&["aaaa"])).is_empty(), "{name}");
        cache.clear_expired_results();
        assert_eq!(num_entries(&cache), 0, "{name}");
    }
}
both_params!(
    cache_matching_negative_duration,
    cache_matching_negative_duration_sbv5,
    cache_matching_negative_duration_hprt
);

fn cache_matching_attributes(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    {
        let requested_hash_prefixes = prefixes(&["aaaa", "bbbb"]);
        let mut full_hash_1 = basic_full_hash("aaaa1111111111111111111111111111", &[]);
        add_threat_type_and_attributes(
            &mut full_hash_1,
            ThreatType::SOCIAL_ENGINEERING,
            &[ThreatAttribute::FRAME_ONLY],
        );
        add_threat_type_and_attributes(
            &mut full_hash_1,
            ThreatType::MALWARE,
            &[ThreatAttribute::FRAME_ONLY],
        );
        add_threat_type_and_attributes(
            &mut full_hash_1,
            ThreatType::NOTIFICATION_ABUSE,
            &[ThreatAttribute::CANARY, ThreatAttribute::FRAME_ONLY],
        );
        add_threat_type_and_attributes(&mut full_hash_1, ThreatType::UNWANTED_SOFTWARE, &[]);
        let response_full_hashes = vec![
            full_hash_1,
            basic_full_hash("aaaa2222222222222222222222222222", &[ThreatType::MALWARE]),
        ];
        cache.cache_search_hashes_response(
            &requested_hash_prefixes,
            &response_full_hashes,
            &dur(300, 0),
        );
    }

    let cache_results = cache.search_cache(&set(&["aaaa", "bbbb"]));
    fx.check_hits(2, 0);

    // Sanity check that adding attributes for aaaa hashes does not change the
    // fact that there should be no bbbb full hashes / associated attributes.
    assert!(cache_results.contains_key("bbbb".as_bytes()));
    assert!(entry(&cache_results, "bbbb").is_empty());

    // We expect aaaa...1 and aaaa...2 both to be in the cache.
    let aaaa = entry(&cache_results, "aaaa");
    assert_eq!(aaaa.len(), 2);
    // When kLocalListsUseSBv5 is enabled, all threat types and attributes are
    // kept. When disabled, aaaa...1 should be filtered down to HPRT-relevant
    // threat types, meaning some attributes get filtered out too since they are
    // associated with a specific threat type.
    let aaaa1 = &aaaa[0];
    assert_eq!(aaaa1.full_hash, p("aaaa1111111111111111111111111111"));
    let details = &aaaa1.full_hash_details;
    assert_eq!(details.len(), if use_v5 { 4 } else { 3 });
    assert_eq!(details[0].threat_type, ThreatType::SOCIAL_ENGINEERING);
    assert_eq!(details[0].attributes, vec![ThreatAttribute::FRAME_ONLY]);
    assert_eq!(details[1].threat_type, ThreatType::MALWARE);
    assert_eq!(details[1].attributes, vec![ThreatAttribute::FRAME_ONLY]);
    if use_v5 {
        assert_eq!(details[2].threat_type, ThreatType::NOTIFICATION_ABUSE);
        assert_eq!(
            details[2].attributes,
            vec![ThreatAttribute::CANARY, ThreatAttribute::FRAME_ONLY]
        );
        assert_eq!(details[3].threat_type, ThreatType::UNWANTED_SOFTWARE);
        assert!(details[3].attributes.is_empty());
    } else {
        assert_eq!(details[2].threat_type, ThreatType::UNWANTED_SOFTWARE);
        assert!(details[2].attributes.is_empty());
    }
    // Sanity check that aaaa...2 has no attributes in spite of aaaa...1 having
    // attributes.
    let aaaa2 = &aaaa[1];
    assert_eq!(aaaa2.full_hash, p("aaaa2222222222222222222222222222"));
    assert_eq!(aaaa2.full_hash_details.len(), 1);
    assert_eq!(aaaa2.full_hash_details[0].threat_type, ThreatType::MALWARE);
    assert!(aaaa2.full_hash_details[0].attributes.is_empty());
}
both_params!(
    cache_matching_attributes,
    cache_matching_attributes_sbv5,
    cache_matching_attributes_hprt
);

fn cache_matching_overwritten_entry(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    {
        // Set up the cache for Request #1.
        cache.cache_search_hashes_response(
            &prefixes(&["aaaa"]),
            &[basic_full_hash(
                "aaaa1111111111111111111111111111",
                &[
                    ThreatType::SOCIAL_ENGINEERING,
                    ThreatType::MALWARE,
                    ThreatType::UNWANTED_SOFTWARE,
                    ThreatType::NOTIFICATION_ABUSE,
                ],
            )],
            &dur(300, 0),
        );
    }
    // Confirm the cache has the expected results.
    let cache_results_1 = cache.search_cache(&set(&["aaaa"]));
    fx.check_hits(1, 0);
    assert_eq!(cache_results_1.len(), 1);
    assert_eq!(entry(&cache_results_1, "aaaa").len(), 1);
    assert_eq!(
        entry(&cache_results_1, "aaaa")[0].full_hash,
        p("aaaa1111111111111111111111111111")
    );
    assert_eq!(
        entry(&cache_results_1, "aaaa")[0].full_hash_details.len(),
        if use_v5 { 4 } else { 3 }
    );

    {
        // Set up the cache for Request #2, overwriting the results of Request #1.
        cache.cache_search_hashes_response(
            &prefixes(&["aaaa"]),
            &[basic_full_hash(
                "aaaa2222222222222222222222222222",
                &[ThreatType::MALWARE],
            )],
            &dur(300, 0),
        );
    }

    // If there is a race where there are two outgoing hash-prefix real-time
    // requests for the same prefix, the later-responding result replaces the
    // earlier-responding result. In practice, the two results are expected to be
    // the same almost always, but if they are not, this is how the cache behaves.
    let cache_results_2 = cache.search_cache(&set(&["aaaa"]));
    fx.check_hits(1, 0);
    assert_eq!(cache_results_2.len(), 1);
    assert_eq!(entry(&cache_results_2, "aaaa").len(), 1);
    assert_eq!(
        entry(&cache_results_2, "aaaa")[0].full_hash,
        p("aaaa2222222222222222222222222222")
    );
    assert_eq!(
        entry(&cache_results_2, "aaaa")[0].full_hash_details.len(),
        1
    );

    fx.fast_forward(seconds(150));
    {
        // Set up the cache for Request #3, overwriting the results of Request #2.
        // The main overwriting here is just the cache duration, since 150 seconds
        // have passed.
        cache.cache_search_hashes_response(
            &prefixes(&["aaaa"]),
            &[basic_full_hash(
                "aaaa2222222222222222222222222222",
                &[ThreatType::MALWARE],
            )],
            &dur(300, 0),
        );
    }

    // Confirm caching Request #3 overwrote the cache duration. If it didn't, then
    // the results of Request #2 would already have expired.
    fx.fast_forward(seconds(150));
    assert!(!cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(1, 0);

    // Confirm Request #3's cache duration is respected.
    fx.fast_forward(seconds(149));
    assert!(!cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(1, 0);
    fx.fast_forward(seconds(1));
    assert!(cache.search_cache(&set(&["aaaa"])).is_empty());
    fx.check_hits(0, 1);
}
both_params!(
    cache_matching_overwritten_entry,
    cache_matching_overwritten_entry_sbv5,
    cache_matching_overwritten_entry_hprt
);

fn cache_matching_cache_duration_logging(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    cache.cache_search_hashes_response(
        &prefixes(&["aaaa"]),
        &[basic_full_hash(
            "aaaa1111111111111111111111111111",
            &[ThreatType::SOCIAL_ENGINEERING],
        )],
        &dur(300, 0),
    );
    fx.check_duration_logs(Some(300), None);

    cache.search_cache(&set(&["aaaa"]));
    fx.check_duration_logs(None, Some(300));
    fx.fast_forward(seconds(299));
    cache.search_cache(&set(&["aaaa"]));
    fx.check_duration_logs(None, Some(1));
    fx.fast_forward(seconds(1));
    cache.search_cache(&set(&["aaaa"]));
    fx.check_duration_logs(None, None);
}
both_params!(
    cache_matching_cache_duration_logging,
    cache_matching_cache_duration_logging_sbv5,
    cache_matching_cache_duration_logging_hprt
);

fn clear_expired_results_empty_cache(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    assert_eq!(num_entries(&cache), 0);
    cache.clear_expired_results();
    assert_eq!(num_entries(&cache), 0);
}
both_params!(
    clear_expired_results_empty_cache,
    clear_expired_results_empty_cache_sbv5,
    clear_expired_results_empty_cache_hprt
);

fn clear_expired_results_no_expired_results(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    cache_entry(&mut cache, "aaaa1111111111111111111111111111", 300);
    cache_entry(&mut cache, "cccc1111111111111111111111111111", 500);

    assert_eq!(num_entries(&cache), 2);
    assert!(has(&cache, "aaaa"));
    assert!(has(&cache, "cccc"));
    cache.clear_expired_results();
    assert_eq!(num_entries(&cache), 2);
    assert!(has(&cache, "aaaa"));
    assert!(has(&cache, "cccc"));
}
both_params!(
    clear_expired_results_no_expired_results,
    clear_expired_results_no_expired_results_sbv5,
    clear_expired_results_no_expired_results_hprt
);

fn clear_expired_results_one_expired_result(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    cache_entry(&mut cache, "aaaa1111111111111111111111111111", 300);
    cache_entry(&mut cache, "cccc1111111111111111111111111111", 500);

    // After 400 seconds, aaaa is expired but not cccc.
    fx.fast_forward(seconds(400));
    assert_eq!(num_entries(&cache), 2);
    assert!(!has(&cache, "aaaa"));
    assert!(has(&cache, "cccc"));
    cache.clear_expired_results();
    assert_eq!(num_entries(&cache), 1);
    assert!(!has(&cache, "aaaa"));
    assert!(has(&cache, "cccc"));
}
both_params!(
    clear_expired_results_one_expired_result,
    clear_expired_results_one_expired_result_sbv5,
    clear_expired_results_one_expired_result_hprt
);

fn clear_expired_results_some_expired_results(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    let soon = 300;
    let later = 500;
    cache_entry(&mut cache, "aaaa1111111111111111111111111111", soon);
    cache_entry(&mut cache, "bbbb1111111111111111111111111111", later);
    cache_entry(&mut cache, "cccc1111111111111111111111111111", soon);
    cache_entry(&mut cache, "dddd1111111111111111111111111111", soon);
    cache_entry(&mut cache, "eeee1111111111111111111111111111", soon);
    cache_entry(&mut cache, "ffff1111111111111111111111111111", later);
    cache_entry(&mut cache, "gggg1111111111111111111111111111", later);
    cache_entry(&mut cache, "hhhh1111111111111111111111111111", soon);

    let expected = [
        ("aaaa", false),
        ("bbbb", true),
        ("cccc", false),
        ("dddd", false),
        ("eeee", false),
        ("ffff", true),
        ("gggg", true),
        ("hhhh", false),
    ];
    // After 400 seconds, all of the "soon" prefixes have expired, and none of the
    // "later" prefixes have.
    fx.fast_forward(seconds(400));
    assert_eq!(num_entries(&cache), 8);
    validate(&cache, &expected);
    cache.clear_expired_results();
    assert_eq!(num_entries(&cache), 3);
    validate(&cache, &expected);
}
both_params!(
    clear_expired_results_some_expired_results,
    clear_expired_results_some_expired_results_sbv5,
    clear_expired_results_some_expired_results_hprt
);

fn clear_expired_results_some_expired_results_reversed(use_v5: bool) {
    // The main difference between the test above and this one is that whether an
    // entry is expired is reversed. This is to confirm that the iterative deletion
    // in ClearExpiredResults works as expected regardless of ordering.
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    let soon = 300;
    let later = 500;
    cache_entry(&mut cache, "aaaa1111111111111111111111111111", later);
    cache_entry(&mut cache, "bbbb1111111111111111111111111111", soon);
    cache_entry(&mut cache, "cccc1111111111111111111111111111", later);
    cache_entry(&mut cache, "dddd1111111111111111111111111111", later);
    cache_entry(&mut cache, "eeee1111111111111111111111111111", later);
    cache_entry(&mut cache, "ffff1111111111111111111111111111", soon);
    cache_entry(&mut cache, "gggg1111111111111111111111111111", soon);
    cache_entry(&mut cache, "hhhh1111111111111111111111111111", later);

    let expected = [
        ("aaaa", true),
        ("bbbb", false),
        ("cccc", true),
        ("dddd", true),
        ("eeee", true),
        ("ffff", false),
        ("gggg", false),
        ("hhhh", true),
    ];
    // After 400 seconds, all of the "soon" prefixes have expired, and none of the
    // "later" prefixes have.
    fx.fast_forward(seconds(400));
    assert_eq!(num_entries(&cache), 8);
    validate(&cache, &expected);
    cache.clear_expired_results();
    assert_eq!(num_entries(&cache), 5);
    validate(&cache, &expected);
}
both_params!(
    clear_expired_results_some_expired_results_reversed,
    clear_expired_results_some_expired_results_reversed_sbv5,
    clear_expired_results_some_expired_results_reversed_hprt
);

fn clear_expired_results_all_expired_results(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    cache_entry(&mut cache, "aaaa1111111111111111111111111111", 300);
    cache_entry(&mut cache, "cccc1111111111111111111111111111", 500);

    // After 500 seconds, both have expired.
    fx.fast_forward(seconds(500));
    assert_eq!(num_entries(&cache), 2);
    assert!(!has(&cache, "aaaa"));
    assert!(!has(&cache, "cccc"));
    cache.clear_expired_results();
    assert_eq!(num_entries(&cache), 0);
    assert!(!has(&cache, "aaaa"));
    assert!(!has(&cache, "cccc"));
}
both_params!(
    clear_expired_results_all_expired_results,
    clear_expired_results_all_expired_results_sbv5,
    clear_expired_results_all_expired_results_hprt
);

fn clear_expired_results_logging(use_v5: bool) {
    let mut fx = Fixture::new(use_v5);
    let mut cache = fx.cache();

    // Cache is empty.
    cache.clear_expired_results();
    fx.check_size_on_clear(0, 0);

    // Fast forward to get close to the first cleanup (occurs at 30 minutes).
    fx.fast_forward(TimeDelta::from_minutes(28));

    // Cache has 1 hash prefix with 1 full hash in it.
    cache.cache_search_hashes_response(
        &prefixes(&["aaaa"]),
        &[basic_full_hash(
            "aaaa1111111111111111111111111111",
            &[ThreatType::MALWARE],
        )],
        &dur(300, 0),
    );
    cache.clear_expired_results();
    fx.check_size_on_clear(1, 1);

    // Cache has 2 hash prefixes and 3 full hashes (aaaa entry from above remains
    // included).
    cache.cache_search_hashes_response(
        &prefixes(&["bbbb"]),
        &[
            basic_full_hash("bbbb1111111111111111111111111111", &[ThreatType::MALWARE]),
            basic_full_hash("bbbb2222222222222222222222222222", &[ThreatType::MALWARE]),
        ],
        &dur(500, 0),
    );
    cache.clear_expired_results();
    fx.check_size_on_clear(2, 3);

    // Fast forward beyond when the background cleanup timer has fired, and expect
    // a log.
    fx.fast_forward(seconds(150));
    fx.check_size_on_clear(2, 3);

    // Fast-forward beyond when the first addition to the cache has expired. The
    // logs should still report 2 hash prefixes and 3 full hashes, because they
    // report the size at the time the cache started being cleared, not
    // afterwards.
    fx.fast_forward(seconds(250));
    cache.clear_expired_results();
    fx.check_size_on_clear(2, 3);

    // Clearing the expired results again now displays the size with just the
    // second addition to the cache.
    cache.clear_expired_results();
    fx.check_size_on_clear(1, 2);

    // 100 seconds later, the second addition to the cache has expired. The log
    // still includes it in the size (same rationale as above).
    fx.fast_forward(seconds(100));
    cache.clear_expired_results();
    fx.check_size_on_clear(1, 2);

    // Clearing the expired results again now logs that the cache is empty.
    cache.clear_expired_results();
    fx.check_size_on_clear(0, 0);
}
both_params!(
    clear_expired_results_logging,
    clear_expired_results_logging_sbv5,
    clear_expired_results_logging_hprt
);

fn background_cleanup(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    cache_entry(&mut cache, "aaaa1111111111111111111111111111", 10);

    assert_eq!(num_entries(&cache), 1);

    fx.fast_forward(seconds(1799));
    assert_eq!(num_entries(&cache), 1);

    // The clean-up timer fires 30 minutes after the cache was created.
    fx.fast_forward(seconds(1));
    assert_eq!(num_entries(&cache), 0);

    cache_entry(&mut cache, "bbbb1111111111111111111111111111", 10);
    assert_eq!(num_entries(&cache), 1);

    fx.fast_forward(seconds(1799));
    assert_eq!(num_entries(&cache), 1);

    fx.fast_forward(seconds(1));
    assert_eq!(num_entries(&cache), 0);
}
both_params!(
    background_cleanup,
    background_cleanup_sbv5,
    background_cleanup_hprt
);

fn on_history_deletions_all_history(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    cache_entry(&mut cache, "aaaa1111111111111111111111111111", 300);
    cache_entry(&mut cache, "cccc1111111111111111111111111111", 500);
    assert_eq!(num_entries(&cache), 2);

    cache.on_history_deletions(&(), &DeletionInfo::for_all_history());

    assert_eq!(num_entries(&cache), if use_v5 { 0 } else { 2 });
}
both_params!(
    on_history_deletions_all_history,
    on_history_deletions_all_history_sbv5,
    on_history_deletions_all_history_hprt
);

fn on_history_deletions_partial_history(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    let url1 = gurl("https://example.com/foo");
    cache.cache_artificial_v5_search_hashes_lookup_verdict(spec(&url1), true);
    let url2 = gurl("https://other.com");
    cache.cache_artificial_v5_search_hashes_lookup_verdict(spec(&url2), true);

    let prefix_url1_foo = sha256_prefix("example.com/foo");
    let prefix_url1_root = sha256_prefix("example.com/");
    let prefix_url2 = sha256_prefix("other.com/");

    assert!(has_bytes(&cache, &prefix_url1_foo));
    assert!(has_bytes(&cache, &prefix_url1_root));
    assert!(has_bytes(&cache, &prefix_url2));

    let deleted_rows = vec![URLRow::from_url(gurl("https://example.com/foo"))];
    cache.on_history_deletions(&(), &DeletionInfo::for_urls(deleted_rows, BTreeSet::new()));

    if use_v5 {
        assert!(!has_bytes(&cache, &prefix_url1_foo));
        assert!(!has_bytes(&cache, &prefix_url1_root));
    } else {
        assert!(has_bytes(&cache, &prefix_url1_foo));
        assert!(has_bytes(&cache, &prefix_url1_root));
    }
    assert!(has_bytes(&cache, &prefix_url2));
}
both_params!(
    on_history_deletions_partial_history,
    on_history_deletions_partial_history_sbv5,
    on_history_deletions_partial_history_hprt
);

/// `TestHistoryServiceObservation`. The C++ test expires the history of a real
/// `HistoryService`, which then notifies the cache. Here the same notifications
/// are given to the cache directly.
fn history_service_observation(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache_with(true, "");
    cache_entry(&mut cache, "aaaa1111111111111111111111111111", 300);
    assert_eq!(num_entries(&cache), 1);

    // The expiry of all history notifies the cache.
    cache.on_history_deletions(&(), &DeletionInfo::for_all_history());
    assert_eq!(num_entries(&cache), if use_v5 { 0 } else { 1 });

    // Destroying the HistoryService ends the observation.
    cache.history_service_being_deleted(&());
}
both_params!(
    history_service_observation,
    history_service_observation_sbv5,
    history_service_observation_hprt
);

fn artificial_cache_populated(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let cache = fx.cache_with(false, ARTIFICIAL_HASH_REAL_TIME_UNSAFE_URL);
    assert!(V5SearchHashesCache::has_artificial_cached_url());

    let full_hashes = url_full_hashes(use_v5, &gurl(ARTIFICIAL_HASH_REAL_TIME_UNSAFE_URL));
    assert_eq!(full_hashes.len(), 1);
    let full_hash = full_hashes[0].clone();

    let hash_prefix = SbProtocolManagerUtil::get_hash_prefix(&full_hash);
    let cache_results = cache.search_cache(&once_set(hash_prefix.clone()));
    assert!(!cache_results.is_empty());
    assert!(cache_results.contains_key(&hash_prefix));
    assert_eq!(cache_results[&hash_prefix][0].full_hash, full_hash);

    V5SearchHashesCache::reset_has_artificial_cached_url_for_testing();
}
both_params!(
    artificial_cache_populated,
    artificial_cache_populated_sbv5,
    artificial_cache_populated_hprt
);

fn cache_artificial_verdict_with_threat_type(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    let test_url = gurl("https://example.com/malware.html");

    cache.cache_artificial_v5_search_hashes_lookup_verdict_for_url(
        &test_url,
        ThreatType::MALWARE,
        false,
    );
    let full_hash = SbProtocolManagerUtil::get_full_hash(&ReferencePrimitives, &test_url);
    let hash_prefix = SbProtocolManagerUtil::get_hash_prefix(&full_hash);

    let cache_results = cache.search_cache(&once_set(hash_prefix.clone()));
    assert_eq!(cache_results.len(), 1);
    assert_eq!(cache_results[&hash_prefix].len(), 1);
    assert_eq!(cache_results[&hash_prefix][0].full_hash, full_hash);
    assert_eq!(cache_results[&hash_prefix][0].full_hash_details.len(), 1);
    assert_eq!(
        cache_results[&hash_prefix][0].full_hash_details[0].threat_type,
        ThreatType::MALWARE
    );

    // Cache a second threat type for the same URL and verify both details
    // persist.
    cache.cache_artificial_v5_search_hashes_lookup_verdict_for_url(
        &test_url,
        ThreatType::UNWANTED_SOFTWARE,
        false,
    );
    let cache_results = cache.search_cache(&once_set(hash_prefix.clone()));
    assert_eq!(cache_results[&hash_prefix].len(), 1);
    assert_eq!(cache_results[&hash_prefix][0].full_hash_details.len(), 2);

    // Caching a safe verdict clears prior threat details.
    cache.cache_artificial_v5_search_hashes_lookup_verdict_for_url(
        &test_url,
        ThreatType::THREAT_TYPE_UNSPECIFIED,
        false,
    );
    let cache_results = cache.search_cache(&once_set(hash_prefix.clone()));
    assert!(cache_results.is_empty() || cache_results[&hash_prefix].is_empty());
}
both_params!(
    cache_artificial_verdict_with_threat_type,
    cache_artificial_verdict_with_threat_type_sbv5,
    cache_artificial_verdict_with_threat_type_hprt
);

fn cache_artificial_verdict_with_warn_only(use_v5: bool) {
    let fx = Fixture::new(use_v5);
    let mut cache = fx.cache();
    let test_url = gurl("https://example.com/phishing.html");

    // Cache with is_warn_only=true and verify CANARY attribute is set.
    cache.cache_artificial_v5_search_hashes_lookup_verdict_for_url(
        &test_url,
        ThreatType::SOCIAL_ENGINEERING,
        true,
    );
    let full_hash = SbProtocolManagerUtil::get_full_hash(&ReferencePrimitives, &test_url);
    let hash_prefix = SbProtocolManagerUtil::get_hash_prefix(&full_hash);

    let cache_results = cache.search_cache(&once_set(hash_prefix.clone()));
    assert_eq!(cache_results.len(), 1);
    assert_eq!(cache_results[&hash_prefix].len(), 1);
    assert_eq!(cache_results[&hash_prefix][0].full_hash, full_hash);
    assert_eq!(cache_results[&hash_prefix][0].full_hash_details.len(), 1);
    let detail = &cache_results[&hash_prefix][0].full_hash_details[0];
    assert_eq!(detail.threat_type, ThreatType::SOCIAL_ENGINEERING);
    assert_eq!(detail.attributes, vec![ThreatAttribute::CANARY]);

    // Calling with is_warn_only=false for the same threat type updates the detail
    // to remove the CANARY attribute.
    cache.cache_artificial_v5_search_hashes_lookup_verdict_for_url(
        &test_url,
        ThreatType::SOCIAL_ENGINEERING,
        false,
    );
    let cache_results = cache.search_cache(&once_set(hash_prefix.clone()));
    assert_eq!(cache_results.len(), 1);
    assert_eq!(cache_results[&hash_prefix].len(), 1);
    assert_eq!(cache_results[&hash_prefix][0].full_hash_details.len(), 1);
    let detail = &cache_results[&hash_prefix][0].full_hash_details[0];
    assert_eq!(detail.threat_type, ThreatType::SOCIAL_ENGINEERING);
    assert!(detail.attributes.is_empty());

    // Calling with is_warn_only=true again re-adds the CANARY attribute.
    cache.cache_artificial_v5_search_hashes_lookup_verdict_for_url(
        &test_url,
        ThreatType::SOCIAL_ENGINEERING,
        true,
    );
    let cache_results = cache.search_cache(&once_set(hash_prefix.clone()));
    assert_eq!(cache_results.len(), 1);
    assert_eq!(cache_results[&hash_prefix].len(), 1);
    assert_eq!(cache_results[&hash_prefix][0].full_hash_details.len(), 1);
    let detail = &cache_results[&hash_prefix][0].full_hash_details[0];
    assert_eq!(detail.threat_type, ThreatType::SOCIAL_ENGINEERING);
    assert_eq!(detail.attributes, vec![ThreatAttribute::CANARY]);
}
both_params!(
    cache_artificial_verdict_with_warn_only,
    cache_artificial_verdict_with_warn_only_sbv5,
    cache_artificial_verdict_with_warn_only_hprt
);
