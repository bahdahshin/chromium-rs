// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v5_search_hashes_util.{h,cc}`.

use std::collections::BTreeSet;

use chromium_base::escape::escape_query_param_value;
use chromium_base::strings::base64url_encode;
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    FullHash, FullHash_FullHashDetail, SearchHashesRequest, SearchHashesResponse, ThreatAttribute,
    ThreatType,
};
use chromium_proto::wire::Message;
use components_prefs_s2::threat_enums::SbThreatType;
use components_safe_browsing_s2::utils::error_is_retriable;
use components_safe_browsing_s4::util::{
    SubresourceFilterLevel, SubresourceFilterType, ThreatMetadata,
};

use crate::v5_search_hashes_cache::V5SearchHashesCache;

/// `kLeastSeverity`: the baseline severity value representing the least severe
/// threat.
pub const K_LEAST_SEVERITY: i32 = i32::MAX;

/// `net::OK`.
const NET_OK: i32 = 0;
/// `net::ERR_HTTP_RESPONSE_CODE_FAILURE`.
const ERR_HTTP_RESPONSE_CODE_FAILURE: i32 = -379;
/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;

/// Failures encountered when parsing and validating the V5 SearchHashes
/// response. The values are persisted to logs, so they are never renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ParseFailure {
    /// A connection-level network error occurred.
    NetworkError = 1,
    /// An HTTP error status code was returned.
    HttpError = 2,
    /// A transient error occurred that doesn't need to affect backoff.
    RetriableError = 3,
    /// Failed to parse the response body as a protobuf.
    ParseError = 4,
    /// The response is missing the required cache duration field.
    NoCacheDurationError = 5,
    /// One or more full hashes in the response have an incorrect length.
    IncorrectFullHashLengthError = 6,
}

impl ParseFailure {
    /// `kMaxValue`.
    pub const MAX_VALUE: ParseFailure = ParseFailure::IncorrectFullHashLengthError;
}

/// Holds the successfully parsed and sanitized V5 SearchHashes response.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseResultSuccess {
    /// The parsed and sanitized response proto.
    pub response: SearchHashesResponse,
    /// True if the response contained full hashes that didn't match the
    /// requested prefixes. (They have been removed.)
    pub found_unmatched_full_hashes: bool,
}

/// Result of determining the most severe threat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreatResult {
    /// The determined threat type.
    pub threat_type: SbThreatType,
    /// Metadata associated with the threat.
    pub metadata: ThreatMetadata,
    /// The severity level of the threat (lower is more severe).
    pub threat_severity: i32,
}

impl Default for ThreatResult {
    fn default() -> Self {
        ThreatResult {
            threat_type: SbThreatType::Safe,
            metadata: ThreatMetadata::default(),
            threat_severity: K_LEAST_SEVERITY,
        }
    }
}

/// `IsValid()` of the generated `ThreatType` enum: the values this version of
/// the proto knows.
fn threat_type_is_valid(threat_type: ThreatType) -> bool {
    matches!(
        threat_type.0,
        0 | 1 | 2 | 3 | 4 | 7 | 13 | 15 | 20 | 21 | 24
    )
}

/// `IsValid()` of the generated `ThreatAttribute` enum.
fn threat_attribute_is_valid(attribute: ThreatAttribute) -> bool {
    matches!(attribute.0, 0..=2)
}

/// `GetHashPrefix` of `SBProtocolManagerUtil`: the first four bytes. Shorter
/// input is returned whole. This port does not check the length, which the C++
/// `GetHashPrefix` checks with `CHECK_EQ` for 32 bytes.
pub fn hash_prefix_of(full_hash: &[u8]) -> &[u8] {
    &full_hash[..full_hash.len().min(4)]
}

fn is_canary(detail: &FullHash_FullHashDetail) -> bool {
    detail.attributes.contains(&ThreatAttribute::CANARY)
}

/// Returns the failure for a network or HTTP error, or `None` when the
/// response may be parsed.
fn evaluate_network_result(net_error: i32, response_code: i32) -> Option<ParseFailure> {
    if net_error != NET_OK && net_error != ERR_HTTP_RESPONSE_CODE_FAILURE {
        return Some(if error_is_retriable(net_error, response_code) {
            ParseFailure::RetriableError
        } else {
            ParseFailure::NetworkError
        });
    }
    if response_code != HTTP_OK {
        return Some(ParseFailure::HttpError);
    }
    None
}

fn map_threat_type_to_subresource_filter_type(
    threat_type: ThreatType,
) -> Option<SubresourceFilterType> {
    match threat_type {
        ThreatType::ABUSIVE_EXPERIENCE_VIOLATION => Some(SubresourceFilterType::Abusive),
        ThreatType::BETTER_ADS_VIOLATION => Some(SubresourceFilterType::BetterAds),
        _ => None,
    }
}

fn add_to_subresource_filter_metadata(
    subresource_filter_metadata: &mut ThreatMetadata,
    detail: &FullHash_FullHashDetail,
) {
    let Some(filter_type) = map_threat_type_to_subresource_filter_type(detail.threat_type) else {
        // Return early for threat types not related to subresource filter.
        return;
    };
    let level = if is_canary(detail) {
        SubresourceFilterLevel::Warn
    } else {
        SubresourceFilterLevel::Enforce
    };
    // If it was already there, pick the higher severity level of the old and
    // new entries.
    let entry = subresource_filter_metadata
        .subresource_filter_match
        .entry(filter_type)
        .or_insert(level);
    *entry = (*entry).max(level);
}

/// Keep the severity values in sync with `GetThreatSeverity()` in
/// `base_ui_manager.cc`.
///
/// For `SUBRESOURCE_FILTER`, `THREAT_TYPE_UNSPECIFIED` and values outside the
/// enum, the C++ calls `NOTREACHED()`. This port returns `K_LEAST_SEVERITY` for
/// them and does not panic.
fn get_threat_severity(detail: &FullHash_FullHashDetail) -> i32 {
    let is_canary = is_canary(detail);
    if detail.threat_type == ThreatType::SOCIAL_ENGINEERING && is_canary {
        // SUSPICIOUS threat type.
        return 7;
    }
    match detail.threat_type {
        // POTENTIALLY_HARMFUL_APPLICATION is used for mobile/iOS malware
        // ("pha-4b").
        ThreatType::MALWARE
        | ThreatType::POTENTIALLY_HARMFUL_APPLICATION
        | ThreatType::SOCIAL_ENGINEERING
        | ThreatType::MALICIOUS_BINARY => 0,
        ThreatType::UNWANTED_SOFTWARE => 1,
        // Subresource filter threat types are ranked according to the
        // hierarchy: BETTER_ADS > ABUSIVE > BETTER_ADS (CANARY) > ABUSIVE
        // (CANARY).
        ThreatType::BETTER_ADS_VIOLATION => {
            if is_canary {
                4
            } else {
                2
            }
        }
        ThreatType::ABUSIVE_EXPERIENCE_VIOLATION => {
            if is_canary {
                5
            } else {
                3
            }
        }
        ThreatType::NOTIFICATION_ABUSE => 2,
        ThreatType::TRICK_TO_BILL => 15,
        _ => K_LEAST_SEVERITY,
    }
}

/// Removes full hashes whose prefixes were not requested. Returns true if any
/// were removed.
fn remove_unmatched_full_hashes(
    response: &mut SearchHashesResponse,
    requested_hash_prefixes: &[Vec<u8>],
) -> bool {
    let initial_full_hashes_count = response.full_hashes.len();
    let requested: BTreeSet<&[u8]> = requested_hash_prefixes.iter().map(Vec::as_slice).collect();
    // This is a server bug if it occurs (and does happen in practice).
    response
        .full_hashes
        .retain(|full_hash| requested.contains(hash_prefix_of(&full_hash.full_hash)));
    let final_full_hashes_count = response.full_hashes.len();
    initial_full_hashes_count != final_full_hashes_count
}

/// Removes details with threat types or attributes that this client's version
/// does not know.
fn remove_full_hash_details_with_invalid_enums(response: &mut SearchHashesResponse) {
    for full_hash in response.full_hashes.iter_mut() {
        // Remove results with newer (or invalid) threat types / attributes that
        // the client's current version is not aware of.
        full_hash.full_hash_details.retain(|detail| {
            if !threat_type_is_valid(detail.threat_type) {
                return false;
            }
            detail
                .attributes
                .iter()
                .all(|attribute| threat_attribute_is_valid(*attribute))
        });
    }
}

/// Maps the V5 protobuf `ThreatType` in `detail` to an `SbThreatType`.
///
/// The C++ calls `NOTREACHED()` for `THREAT_TYPE_UNSPECIFIED`,
/// `SUBRESOURCE_FILTER` and unknown values. This port returns
/// `SbThreatType::Safe` for them.
pub fn map_full_hash_detail_to_sb_threat_type(detail: &FullHash_FullHashDetail) -> SbThreatType {
    if detail.threat_type == ThreatType::SOCIAL_ENGINEERING && is_canary(detail) {
        return SbThreatType::SuspiciousSite;
    }
    match detail.threat_type {
        // POTENTIALLY_HARMFUL_APPLICATION is used for mobile/iOS malware
        // ("pha-4b").
        ThreatType::MALWARE | ThreatType::POTENTIALLY_HARMFUL_APPLICATION => {
            SbThreatType::UrlMalware
        }
        ThreatType::SOCIAL_ENGINEERING => SbThreatType::UrlPhishing,
        ThreatType::UNWANTED_SOFTWARE => SbThreatType::UrlUnwanted,
        ThreatType::TRICK_TO_BILL => SbThreatType::Billing,
        ThreatType::MALICIOUS_BINARY => SbThreatType::UrlBinaryMalware,
        ThreatType::ABUSIVE_EXPERIENCE_VIOLATION | ThreatType::BETTER_ADS_VIOLATION => {
            SbThreatType::SubresourceFilter
        }
        ThreatType::NOTIFICATION_ABUSE => SbThreatType::ApiAbuse,
        _ => SbThreatType::Safe,
    }
}

/// Determines the most severe threat among the provided full hash details.
///
/// `filtered_details` must already be filtered down to the ones the client
/// considers a valid match on the requested hash prefixes.
pub fn determine_most_severe_threat(filtered_details: &[&FullHash_FullHashDetail]) -> ThreatResult {
    let mut result = ThreatResult::default();
    let mut subresource_filter_metadata = ThreatMetadata::default();
    for detail in filtered_details {
        let severity = get_threat_severity(detail);
        if severity < result.threat_severity {
            result.threat_severity = severity;
            result.threat_type = map_full_hash_detail_to_sb_threat_type(detail);
        }
        add_to_subresource_filter_metadata(&mut subresource_filter_metadata, detail);
    }
    if result.threat_type == SbThreatType::SubresourceFilter {
        result.metadata = subresource_filter_metadata;
    }
    result
}

/// Base64url-encodes the request (with padding) and generates the search
/// hashes URL.
///
/// `sb_v5_url_prefix` is `GetSbV5UrlPrefix()`. `api_key` is the value of
/// `google_apis::GetAPIKey()`; an empty key adds no `key` parameter. The C++
/// reads the global key itself, which this port takes as an argument.
pub fn get_resource_url(
    request: &SearchHashesRequest,
    sb_v5_url_prefix: &str,
    api_key: &str,
) -> String {
    let request_data = request.encode();
    let request_base64 = base64url_encode(&request_data, true);
    let mut url = format!(
        "{sb_v5_url_prefix}/hashes:search?$req={request_base64}&$ct=application/x-protobuf"
    );
    if !api_key.is_empty() {
        url.push_str("&key=");
        url.push_str(&escape_query_param_value(api_key.as_bytes(), true));
    }
    url
}

/// Searches the local cache for `unique_prefixes`.
///
/// - `cache`: the cache to search, or `None` (the C++ treats a null cache as
///   empty).
/// - `out_hash_prefixes_to_request`: the prefixes that were not found in the
///   cache and need to be requested.
/// - `out_cached_full_hashes`: the full hashes that were found in the cache for
///   any of the `unique_prefixes`.
pub fn search_cache(
    cache: Option<&V5SearchHashesCache>,
    unique_prefixes: &BTreeSet<Vec<u8>>,
    out_hash_prefixes_to_request: &mut Vec<Vec<u8>>,
    out_cached_full_hashes: &mut Vec<FullHash>,
) {
    let cached_results = match cache {
        Some(cache) => cache.search_cache(unique_prefixes),
        None => Default::default(),
    };
    for prefix in unique_prefixes {
        match cached_results.get(prefix) {
            // If in the cache, keep track of associated full hashes to merge
            // them with the response results later.
            Some(full_hashes) => out_cached_full_hashes.extend(full_hashes.iter().cloned()),
            // If not in the cache, add the prefix to hash prefixes to request.
            None => out_hash_prefixes_to_request.push(prefix.clone()),
        }
    }
}

/// Evaluates network and HTTP errors, parses the response body, and sanitizes
/// the results.
///
/// - `net_error`: the network error code returned by the loader.
/// - `response_code`: the HTTP response code returned by the server.
/// - `response_body`: the raw serialized response body.
/// - `requested_hash_prefixes`: the prefixes that were requested. Full hashes
///   that do not match them are removed.
pub fn parse_response(
    net_error: i32,
    response_code: i32,
    response_body: &[u8],
    requested_hash_prefixes: &[Vec<u8>],
) -> Result<ParseResultSuccess, ParseFailure> {
    if let Some(failure) = evaluate_network_result(net_error, response_code) {
        return Err(failure);
    }
    let mut response =
        SearchHashesResponse::decode(response_body).map_err(|_| ParseFailure::ParseError)?;
    if !response.has_cache_duration() {
        return Err(ParseFailure::NoCacheDurationError);
    }
    if response
        .full_hashes
        .iter()
        .any(|full_hash| full_hash.full_hash.len() != 32)
    {
        return Err(ParseFailure::IncorrectFullHashLengthError);
    }
    let found_unmatched_full_hashes =
        remove_unmatched_full_hashes(&mut response, requested_hash_prefixes);
    remove_full_hash_details_with_invalid_enums(&mut response);
    Ok(ParseResultSuccess {
        response,
        found_unmatched_full_hashes,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::TestClock;
    use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
        Duration as V5Duration, FullHash, FullHash_FullHashDetail, SearchHashesRequest,
        SearchHashesResponse, ThreatAttribute, ThreatType,
    };
    use components_safe_browsing_s4::util::SubresourceFilterMatch;

    use super::*;

    /// (net error, response code, body, requested prefixes, expected failure).
    type ErrorCase = (i32, i32, Vec<u8>, Vec<Vec<u8>>, ParseFailure);

    const HASH_1: &str = "aaaa1111111111111111111111111111";
    const HASH_2: &str = "aaaa2222222222222222222222222222";
    const HASH_3: &str = "aaaa3333333333333333333333333333";
    const HASH_4: &str = "aaaa4444444444444444444444444444";

    fn prefixes(list: &[&str]) -> Vec<Vec<u8>> {
        list.iter().map(|p| p.as_bytes().to_vec()).collect()
    }

    fn prefix_set(list: &[&str]) -> BTreeSet<Vec<u8>> {
        prefixes(list).into_iter().collect()
    }

    fn full_hash(hash: &str, details: Vec<FullHash_FullHashDetail>) -> FullHash {
        FullHash {
            full_hash: hash.as_bytes().to_vec(),
            full_hash_details: details,
            ..Default::default()
        }
    }

    fn hash_detail(
        threat_type: ThreatType,
        attributes: Vec<ThreatAttribute>,
    ) -> FullHash_FullHashDetail {
        FullHash_FullHashDetail {
            threat_type,
            attributes,
            ..Default::default()
        }
    }

    fn duration(seconds: i64) -> V5Duration {
        V5Duration {
            seconds,
            ..Default::default()
        }
    }

    fn test_cache() -> V5SearchHashesCache {
        V5SearchHashesCache::new(
            Rc::new(TestClock::default()),
            FeatureList::default(),
            Histograms::default(),
            Box::new(|_url| Vec::new()),
            Box::new(|_detail| true),
            false,
            "",
        )
    }

    fn metadata_with(
        filter_type: SubresourceFilterType,
        level: SubresourceFilterLevel,
    ) -> ThreatMetadata {
        let mut metadata = ThreatMetadata::default();
        metadata.subresource_filter_match.insert(filter_type, level);
        metadata
    }

    fn filter_match(
        entries: &[(SubresourceFilterType, SubresourceFilterLevel)],
    ) -> SubresourceFilterMatch {
        entries.iter().copied().collect()
    }

    #[test]
    fn threat_type_mapping() {
        assert_eq!(
            map_full_hash_detail_to_sb_threat_type(&hash_detail(ThreatType::MALWARE, vec![])),
            SbThreatType::UrlMalware
        );
        assert_eq!(
            map_full_hash_detail_to_sb_threat_type(&hash_detail(
                ThreatType::SOCIAL_ENGINEERING,
                vec![ThreatAttribute::CANARY]
            )),
            SbThreatType::SuspiciousSite
        );
        assert_eq!(
            map_full_hash_detail_to_sb_threat_type(&hash_detail(ThreatType::TRICK_TO_BILL, vec![])),
            SbThreatType::Billing
        );
        assert_eq!(
            map_full_hash_detail_to_sb_threat_type(&hash_detail(
                ThreatType::BETTER_ADS_VIOLATION,
                vec![]
            )),
            SbThreatType::SubresourceFilter
        );
    }

    #[test]
    fn get_resource_url_base64_encodes_the_request() {
        let request = SearchHashesRequest {
            hash_prefixes: prefixes(&["aaaa"]),
            ..Default::default()
        };
        assert_eq!(
            get_resource_url(&request, "https://safebrowsing.googleapis.com/v5", ""),
            "https://safebrowsing.googleapis.com/v5/hashes:search\
             ?$req=CgRhYWFh&$ct=application/x-protobuf"
        );
    }

    #[test]
    fn get_resource_url_escapes_the_api_key() {
        let request = SearchHashesRequest {
            hash_prefixes: prefixes(&["aaaa"]),
            ..Default::default()
        };
        assert_eq!(
            get_resource_url(&request, "https://safebrowsing.googleapis.com/v5", "a b"),
            "https://safebrowsing.googleapis.com/v5/hashes:search\
             ?$req=CgRhYWFh&$ct=application/x-protobuf&key=a+b"
        );
    }

    #[test]
    fn search_cache_null_cache() {
        let mut misses = Vec::new();
        let mut hits = Vec::new();
        search_cache(None, &prefix_set(&["aaaa"]), &mut misses, &mut hits);
        assert_eq!(misses, prefixes(&["aaaa"]));
        assert!(hits.is_empty());
    }

    #[test]
    fn search_cache_hits_and_misses() {
        let mut cache = test_cache();
        cache.cache_search_hashes_response(
            &prefixes(&["aaaa"]),
            &[full_hash(
                HASH_1,
                vec![hash_detail(ThreatType::MALWARE, vec![])],
            )],
            &duration(300),
        );
        let mut misses = Vec::new();
        let mut hits = Vec::new();
        search_cache(
            Some(&cache),
            &prefix_set(&["aaaa", "bbbb"]),
            &mut misses,
            &mut hits,
        );
        assert_eq!(misses, prefixes(&["bbbb"]));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].full_hash, HASH_1.as_bytes());
    }

    #[test]
    fn parse_response_errors() {
        let no_cache_duration = SearchHashesResponse::default().encode();
        let bad_hash_length = SearchHashesResponse {
            cache_duration: Some(duration(300)),
            full_hashes: vec![full_hash("bad_length", vec![])],
            ..Default::default()
        }
        .encode();
        let cases: Vec<ErrorCase> = vec![
            (-2, 0, vec![], vec![], ParseFailure::NetworkError),
            (-21, 0, vec![], vec![], ParseFailure::RetriableError),
            (NET_OK, 500, vec![], vec![], ParseFailure::HttpError),
            (
                NET_OK,
                HTTP_OK,
                vec![0x80],
                vec![],
                ParseFailure::ParseError,
            ),
            (
                NET_OK,
                HTTP_OK,
                no_cache_duration,
                vec![],
                ParseFailure::NoCacheDurationError,
            ),
            (
                NET_OK,
                HTTP_OK,
                bad_hash_length,
                prefixes(&["aaaa"]),
                ParseFailure::IncorrectFullHashLengthError,
            ),
        ];
        for (index, (net_error, response_code, body, requested, expected)) in
            cases.iter().enumerate()
        {
            assert_eq!(
                parse_response(*net_error, *response_code, body, requested).err(),
                Some(*expected),
                "test case index: {index}"
            );
        }
    }

    #[test]
    fn parse_response_success_sanitizes_response() {
        let response = SearchHashesResponse {
            cache_duration: Some(duration(300)),
            full_hashes: vec![
                // 1. A valid matched full hash.
                full_hash(HASH_1, vec![hash_detail(ThreatType::MALWARE, vec![])]),
                // 2. One valid and one invalid threat type detail: only the
                // invalid one is stripped.
                full_hash(
                    HASH_2,
                    vec![
                        hash_detail(ThreatType::SOCIAL_ENGINEERING, vec![]),
                        hash_detail(ThreatType(999), vec![]),
                    ],
                ),
                // 3. One valid and one invalid threat attribute detail: only
                // the one with the invalid attribute is stripped.
                full_hash(
                    HASH_3,
                    vec![
                        hash_detail(ThreatType::SOCIAL_ENGINEERING, vec![]),
                        hash_detail(ThreatType::MALWARE, vec![ThreatAttribute(999)]),
                    ],
                ),
                // 4. Only invalid details: all are stripped, the full hash
                // itself remains.
                full_hash(
                    HASH_4,
                    vec![
                        hash_detail(ThreatType(999), vec![]),
                        hash_detail(ThreatType::SOCIAL_ENGINEERING, vec![ThreatAttribute(999)]),
                    ],
                ),
            ],
            ..Default::default()
        };
        let result = parse_response(NET_OK, HTTP_OK, &response.encode(), &prefixes(&["aaaa"]));
        let success = result.expect("the response parses");
        let sanitized = &success.response;
        assert_eq!(sanitized.full_hashes.len(), 4);
        assert_eq!(sanitized.full_hashes[0].full_hash, HASH_1.as_bytes());
        assert_eq!(sanitized.full_hashes[0].full_hash_details.len(), 1);
        assert_eq!(sanitized.full_hashes[1].full_hash, HASH_2.as_bytes());
        assert_eq!(sanitized.full_hashes[1].full_hash_details.len(), 1);
        assert_eq!(
            sanitized.full_hashes[1].full_hash_details[0].threat_type,
            ThreatType::SOCIAL_ENGINEERING
        );
        assert_eq!(sanitized.full_hashes[2].full_hash, HASH_3.as_bytes());
        assert_eq!(sanitized.full_hashes[2].full_hash_details.len(), 1);
        assert_eq!(
            sanitized.full_hashes[2].full_hash_details[0].threat_type,
            ThreatType::SOCIAL_ENGINEERING
        );
        assert_eq!(sanitized.full_hashes[3].full_hash, HASH_4.as_bytes());
        assert!(sanitized.full_hashes[3].full_hash_details.is_empty());
    }

    #[test]
    fn parse_response_preserves_threat_attributes() {
        let response = SearchHashesResponse {
            cache_duration: Some(duration(300)),
            full_hashes: vec![full_hash(
                HASH_1,
                vec![hash_detail(
                    ThreatType::BETTER_ADS_VIOLATION,
                    vec![ThreatAttribute::CANARY],
                )],
            )],
            ..Default::default()
        };
        let success = parse_response(NET_OK, HTTP_OK, &response.encode(), &prefixes(&["aaaa"]))
            .expect("the response parses");
        let sanitized = &success.response;
        assert_eq!(sanitized.full_hashes.len(), 1);
        assert_eq!(sanitized.full_hashes[0].full_hash, HASH_1.as_bytes());
        let details = &sanitized.full_hashes[0].full_hash_details;
        assert_eq!(details.len(), 1);
        assert_eq!(details[0].threat_type, ThreatType::BETTER_ADS_VIOLATION);
        assert_eq!(details[0].attributes, vec![ThreatAttribute::CANARY]);
    }

    #[test]
    fn parse_response_success_unmatched_hashes() {
        // 1. With an unmatched hash: the prefix bbbb is not requested.
        let with_unmatched = SearchHashesResponse {
            cache_duration: Some(duration(300)),
            full_hashes: vec![
                full_hash(HASH_1, vec![hash_detail(ThreatType::MALWARE, vec![])]),
                full_hash(
                    "bbbb1111111111111111111111111111",
                    vec![hash_detail(ThreatType::MALWARE, vec![])],
                ),
            ],
            ..Default::default()
        };
        let success = parse_response(
            NET_OK,
            HTTP_OK,
            &with_unmatched.encode(),
            &prefixes(&["aaaa"]),
        )
        .expect("the response parses");
        assert!(success.found_unmatched_full_hashes);
        assert_eq!(success.response.full_hashes.len(), 1);
        assert_eq!(success.response.full_hashes[0].full_hash, HASH_1.as_bytes());

        // 2. Without an unmatched hash.
        let without_unmatched = SearchHashesResponse {
            cache_duration: Some(duration(300)),
            full_hashes: vec![full_hash(
                HASH_1,
                vec![hash_detail(ThreatType::MALWARE, vec![])],
            )],
            ..Default::default()
        };
        let success = parse_response(
            NET_OK,
            HTTP_OK,
            &without_unmatched.encode(),
            &prefixes(&["aaaa"]),
        )
        .expect("the response parses");
        assert!(!success.found_unmatched_full_hashes);
        assert_eq!(success.response.full_hashes.len(), 1);
        assert_eq!(success.response.full_hashes[0].full_hash, HASH_1.as_bytes());
    }

    #[test]
    fn determine_most_severe_threat_multiple_details() {
        let low = hash_detail(ThreatType::TRICK_TO_BILL, vec![]); // Severity 15.
        let med = hash_detail(
            ThreatType::SOCIAL_ENGINEERING,
            vec![ThreatAttribute::CANARY],
        ); // Severity 7 (suspicious site).
        let high = hash_detail(ThreatType::MALWARE, vec![]); // Severity 0.
        let high2 = hash_detail(ThreatType::SOCIAL_ENGINEERING, vec![]); // Severity 0.

        // 1. The high severity threat wins wherever it is in the list.
        let only_high = determine_most_severe_threat(&[&high]);
        assert_eq!(
            determine_most_severe_threat(&[&low, &med, &high]),
            only_high
        );
        assert_eq!(
            determine_most_severe_threat(&[&high, &med, &low]),
            only_high
        );
        assert_eq!(
            determine_most_severe_threat(&[&low, &high, &med]),
            only_high
        );

        // 2. A tie: the first one wins.
        assert_eq!(
            determine_most_severe_threat(&[&low, &high, &high2]),
            determine_most_severe_threat(&[&high])
        );
        assert_eq!(
            determine_most_severe_threat(&[&low, &high2, &high]),
            determine_most_severe_threat(&[&high2])
        );
    }

    #[test]
    fn determine_most_severe_threat_exhaustive_mapping_and_severity() {
        struct ThreatConfig {
            v5_type: ThreatType,
            attributes: Vec<ThreatAttribute>,
            expected_sb_type: SbThreatType,
            severity_rank: i32,
            expected_metadata: ThreatMetadata,
        }
        let config = |v5_type: ThreatType,
                      attributes: Vec<ThreatAttribute>,
                      expected_sb_type: SbThreatType,
                      severity_rank: i32,
                      expected_metadata: ThreatMetadata| ThreatConfig {
            v5_type,
            attributes,
            expected_sb_type,
            severity_rank,
            expected_metadata,
        };
        let none = ThreatMetadata::default;
        let configs = vec![
            config(
                ThreatType::MALWARE,
                vec![],
                SbThreatType::UrlMalware,
                0,
                none(),
            ),
            config(
                ThreatType::POTENTIALLY_HARMFUL_APPLICATION,
                vec![],
                SbThreatType::UrlMalware,
                0,
                none(),
            ),
            config(
                ThreatType::SOCIAL_ENGINEERING,
                vec![],
                SbThreatType::UrlPhishing,
                0,
                none(),
            ),
            config(
                ThreatType::MALICIOUS_BINARY,
                vec![],
                SbThreatType::UrlBinaryMalware,
                0,
                none(),
            ),
            config(
                ThreatType::UNWANTED_SOFTWARE,
                vec![],
                SbThreatType::UrlUnwanted,
                1,
                none(),
            ),
            config(
                ThreatType::BETTER_ADS_VIOLATION,
                vec![],
                SbThreatType::SubresourceFilter,
                2,
                metadata_with(
                    SubresourceFilterType::BetterAds,
                    SubresourceFilterLevel::Enforce,
                ),
            ),
            config(
                ThreatType::ABUSIVE_EXPERIENCE_VIOLATION,
                vec![],
                SbThreatType::SubresourceFilter,
                3,
                metadata_with(
                    SubresourceFilterType::Abusive,
                    SubresourceFilterLevel::Enforce,
                ),
            ),
            config(
                ThreatType::BETTER_ADS_VIOLATION,
                vec![ThreatAttribute::CANARY],
                SbThreatType::SubresourceFilter,
                4,
                metadata_with(
                    SubresourceFilterType::BetterAds,
                    SubresourceFilterLevel::Warn,
                ),
            ),
            config(
                ThreatType::ABUSIVE_EXPERIENCE_VIOLATION,
                vec![ThreatAttribute::CANARY],
                SbThreatType::SubresourceFilter,
                5,
                metadata_with(SubresourceFilterType::Abusive, SubresourceFilterLevel::Warn),
            ),
            config(
                ThreatType::NOTIFICATION_ABUSE,
                vec![],
                SbThreatType::ApiAbuse,
                2,
                none(),
            ),
            config(
                ThreatType::SOCIAL_ENGINEERING,
                vec![ThreatAttribute::CANARY],
                SbThreatType::SuspiciousSite,
                7,
                none(),
            ),
            config(
                ThreatType::TRICK_TO_BILL,
                vec![],
                SbThreatType::Billing,
                15,
                none(),
            ),
            // Canary variants that do not change the mapping or the severity,
            // except for social engineering and subresource filter.
            config(
                ThreatType::MALWARE,
                vec![ThreatAttribute::CANARY],
                SbThreatType::UrlMalware,
                0,
                none(),
            ),
        ];

        // Mapping and severity of each one alone.
        for config1 in &configs {
            let detail1 = hash_detail(config1.v5_type, config1.attributes.clone());
            let result1 = determine_most_severe_threat(&[&detail1]);
            assert_eq!(result1.threat_type, config1.expected_sb_type);
            assert_eq!(result1.metadata, config1.expected_metadata);

            // Pairs, in both orders.
            for config2 in &configs {
                // Pairs of subresource filter threats merge their metadata. See
                // the next test.
                if config1.expected_sb_type == SbThreatType::SubresourceFilter
                    && config2.expected_sb_type == SbThreatType::SubresourceFilter
                {
                    continue;
                }
                let detail2 = hash_detail(config2.v5_type, config2.attributes.clone());
                let result1_2 = determine_most_severe_threat(&[&detail1, &detail2]);
                let result2_1 = determine_most_severe_threat(&[&detail2, &detail1]);
                let result2 = determine_most_severe_threat(&[&detail2]);
                if config1.severity_rank < config2.severity_rank {
                    assert_eq!(result1_2, result1);
                    assert_eq!(result2_1, result1);
                } else if config1.severity_rank > config2.severity_rank {
                    assert_eq!(result1_2, result2);
                    assert_eq!(result2_1, result2);
                } else {
                    // Equal severity: the first one wins.
                    assert_eq!(result1_2, result1);
                    assert_eq!(result2_1, result2);
                }
            }
        }
    }

    #[test]
    fn determine_most_severe_threat_subresource_filter_metadata_merging() {
        let bas_enforce = hash_detail(ThreatType::BETTER_ADS_VIOLATION, vec![]);
        let bas_warn = hash_detail(
            ThreatType::BETTER_ADS_VIOLATION,
            vec![ThreatAttribute::CANARY],
        );
        let abs_enforce = hash_detail(ThreatType::ABUSIVE_EXPERIENCE_VIOLATION, vec![]);
        let soceng = hash_detail(ThreatType::SOCIAL_ENGINEERING, vec![]);
        let enforce = SubresourceFilterLevel::Enforce;
        let warn = SubresourceFilterLevel::Warn;

        // 1. BETTER_ADS and ABUSIVE, both ENFORCE: both are present.
        let result = determine_most_severe_threat(&[&bas_enforce, &abs_enforce]);
        assert_eq!(result.threat_type, SbThreatType::SubresourceFilter);
        assert_eq!(
            result.metadata.subresource_filter_match,
            filter_match(&[
                (SubresourceFilterType::BetterAds, enforce),
                (SubresourceFilterType::Abusive, enforce),
            ])
        );

        // 2. BETTER_ADS WARN and ABUSIVE ENFORCE: both are present.
        let result = determine_most_severe_threat(&[&bas_warn, &abs_enforce]);
        assert_eq!(result.threat_type, SbThreatType::SubresourceFilter);
        assert_eq!(
            result.metadata.subresource_filter_match,
            filter_match(&[
                (SubresourceFilterType::BetterAds, warn),
                (SubresourceFilterType::Abusive, enforce),
            ])
        );

        // 3. The same type at two levels: ENFORCE replaces WARN.
        let result = determine_most_severe_threat(&[&bas_warn, &bas_enforce]);
        assert_eq!(result.threat_type, SbThreatType::SubresourceFilter);
        assert_eq!(
            result.metadata.subresource_filter_match,
            filter_match(&[(SubresourceFilterType::BetterAds, enforce)])
        );

        // 4. The same as 3, in the opposite order.
        let result = determine_most_severe_threat(&[&bas_enforce, &bas_warn]);
        assert_eq!(result.threat_type, SbThreatType::SubresourceFilter);
        assert_eq!(
            result.metadata.subresource_filter_match,
            filter_match(&[(SubresourceFilterType::BetterAds, enforce)])
        );

        // 5. SOCIAL_ENGINEERING is more severe: it wins and the metadata is
        // empty.
        let result = determine_most_severe_threat(&[&bas_enforce, &abs_enforce, &soceng]);
        assert_eq!(result.threat_type, SbThreatType::UrlPhishing);
        assert_eq!(result.metadata, ThreatMetadata::default());
    }
}
