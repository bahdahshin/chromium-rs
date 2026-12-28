// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `shared_dictionary_storage`. The C++ file has no unit test of its
//! own, so the expected values here are derived from the C++ code.

use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta, TimeTicks};
use chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination;
use components_sync_device_info_s1::simple_url_pattern_matcher::{
    ConstructorStringResult, EncodeKind, Options, UrlPatternEngine,
};
use net_device_bound_sessions_s1::shared_dictionary::SharedDictionary;
use net_device_bound_sessions_s1::shared_dictionary_isolation_key::SharedDictionaryIsolationKey;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use services_network_s4::request_destination::RequestDestinationSet;
use services_network_s4::shared_dictionary_writer::SharedDictionaryWriter;
use services_network_s6::features::COMPRESSION_DICTIONARY_TTL;

use super::*;

/// The deps of the header functions and the clock. The headers of these tests
/// have no date fields, so the date parsers are not reached.
struct TestDeps {
    clock: TestClock,
}

impl Clock for TestDeps {
    fn now(&self) -> Time {
        self.clock.now()
    }

    fn now_ticks(&self) -> TimeTicks {
        self.clock.now_ticks()
    }
}

impl ResponseHeadersDeps for TestDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: net_http_s1::http_status_code::HttpStatusCode,
        _boundary: net_http_s1::http_status_code::HttpStatusCode,
    ) {
    }
}

/// An engine that rejects every pattern. The tests that reach the matcher
/// use it to get the error of the matcher creation. The other methods are never
/// reached with a pattern that the engine accepted, since it accepts none.
#[derive(Default)]
struct RejectingEngine;

impl UrlPatternEngine for RejectingEngine {
    type Pattern = ();
    type Regex = ();

    fn parse_pattern(
        &self,
        _pattern: &str,
        _encode: EncodeKind,
        _options: &Options,
    ) -> Result<(), String> {
        Err("the test engine rejects every pattern".to_owned())
    }

    fn pattern_has_regex_groups(&self, _pattern: &()) -> bool {
        false
    }

    fn pattern_can_direct_match(&self, _pattern: &()) -> bool {
        false
    }

    fn pattern_direct_match(&self, _pattern: &(), _value: &str) -> bool {
        false
    }

    fn pattern_generate_regex_string(&self, _pattern: &()) -> String {
        String::new()
    }

    fn escape_pattern_string(&self, input: &str) -> String {
        input.to_owned()
    }

    fn parse_constructor_string(
        &self,
        _input: &str,
        _on_protocol: &mut dyn FnMut(&str) -> Result<bool, String>,
    ) -> Result<ConstructorStringResult, String> {
        Err("the test engine rejects every pattern".to_owned())
    }

    fn compile_regex(&self, _pattern: &str) -> Option<()> {
        None
    }

    fn regex_full_match(&self, _regex: &(), _value: &str) -> bool {
        false
    }

    fn encode(&self, _kind: EncodeKind, value: &str) -> String {
        value.to_owned()
    }

    fn treat_as_ipv6_hostname(&self, _hostname: &str) -> bool {
        false
    }

    fn default_port_for_scheme(&self, _scheme: &str) -> Option<i32> {
        None
    }
}

/// A registered dictionary without a matcher.
struct FakeInfo {
    url: GURL,
    response_time: Time,
    expiration: TimeDelta,
    last_fetch_time: Time,
    id: String,
    match_pattern: String,
    match_dest: RequestDestinationSet,
}

impl DictionaryInfo<RejectingEngine> for FakeInfo {
    fn url(&self) -> &GURL {
        &self.url
    }
    fn response_time(&self) -> Time {
        self.response_time
    }
    fn expiration(&self) -> TimeDelta {
        self.expiration
    }
    fn last_fetch_time(&self) -> Time {
        self.last_fetch_time
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn match_pattern(&self) -> &str {
        &self.match_pattern
    }
    fn match_dest(&self) -> &RequestDestinationSet {
        &self.match_dest
    }
    fn matcher(&self) -> Option<&SimpleUrlPatternMatcher<RejectingEngine>> {
        None
    }
}

/// A storage that holds no dictionaries. It is only passed as an existing
/// storage, so the tests can reach the checks after the storage check.
struct EmptyStorage {
    key: SharedDictionaryIsolationKey,
}

impl SharedDictionaryStorage<RejectingEngine> for EmptyStorage {
    fn get_dictionary_sync(
        &self,
        _url: &GURL,
        _destination: RequestDestination,
    ) -> Option<Rc<dyn SharedDictionary>> {
        None
    }

    fn get_dictionary(
        &self,
        _url: &GURL,
        _destination: RequestDestination,
        callback: Box<dyn FnOnce(Option<Rc<dyn SharedDictionary>>)>,
    ) {
        callback(None);
    }

    fn isolation_key(&self) -> &SharedDictionaryIsolationKey {
        &self.key
    }

    fn create_writer(
        &self,
        _url: &GURL,
        _last_fetch_time: Time,
        _response_time: Time,
        _expiration: TimeDelta,
        _match_pattern: &str,
        _match_dest: RequestDestinationSet,
        _id: &str,
        _matcher: Box<SimpleUrlPatternMatcher<RejectingEngine>>,
    ) -> Result<Box<dyn SharedDictionaryWriter>, SharedDictionaryError> {
        Err(SharedDictionaryError::kWriteErrorShuttingDown)
    }

    fn update_last_fetch_time_if_already_registered(
        &self,
        _url: &GURL,
        _response_time: Time,
        _expiration: TimeDelta,
        _match_pattern: &str,
        _match_dest: &RequestDestinationSet,
        _id: &str,
        _ttl: Option<TimeDelta>,
        _last_fetch_time: Time,
    ) -> bool {
        false
    }
}

fn url(spec: &str) -> GURL {
    url_parse_s1::gurl(spec)
}

fn now() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_days(100)
}

fn dest_set(dests: &[RequestDestination]) -> RequestDestinationSet {
    dests.iter().copied().collect()
}

fn parse(
    header: &str,
    features: &FeatureList,
) -> Result<DictionaryHeaderInfo, SharedDictionaryError> {
    parse_dictionary_header_info(features, header.as_bytes())
}

fn ttl_features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&COMPRESSION_DICTIONARY_TTL, true);
    features
}

#[test]
fn parse_match_only_takes_the_defaults() {
    let info = parse("match=\"/a*\"", &FeatureList::default()).expect("valid header");
    assert_eq!(
        info,
        DictionaryHeaderInfo {
            match_pattern: "/a*".to_owned(),
            match_dest: RequestDestinationSet::new(),
            dict_type: "raw".to_owned(),
            id: String::new(),
            ttl: None,
        }
    );
}

#[test]
fn parse_reads_match_dest_type_and_id() {
    let info = parse(
        "match=\"/a/*\", match-dest=(\"script\" \"\" \"unknown-dest\"), type=raw, id=\"abc\"",
        &FeatureList::default(),
    )
    .expect("valid header");
    assert_eq!(info.match_pattern, "/a/*");
    // The unknown destination is skipped. The empty string is kEmpty.
    assert_eq!(
        info.match_dest,
        dest_set(&[RequestDestination::kScript, RequestDestination::kEmpty])
    );
    assert_eq!(info.dict_type, "raw");
    assert_eq!(info.id, "abc");
    assert_eq!(info.ttl, None);
}

#[test]
fn parse_ttl_needs_the_feature() {
    let header = "match=\"/a\", ttl=60";
    let off = parse(header, &FeatureList::default()).expect("ttl is ignored");
    assert_eq!(off.ttl, None);
    let on = parse(header, &ttl_features()).expect("valid header");
    assert_eq!(on.ttl, Some(TimeDelta::from_secs(60)));
}

#[test]
fn parse_reports_each_invalid_member() {
    let features = ttl_features();
    let cases: &[(&str, SharedDictionaryError)] = &[
        (
            "match",
            SharedDictionaryError::kWriteErrorNonStringMatchField,
        ),
        (
            "match=\"unterminated",
            SharedDictionaryError::kWriteErrorInvalidStructuredHeader,
        ),
        (
            "match=1",
            SharedDictionaryError::kWriteErrorNonStringMatchField,
        ),
        ("id=\"x\"", SharedDictionaryError::kWriteErrorNoMatchField),
        (
            "match=\"/a\", match-dest=\"script\"",
            SharedDictionaryError::kWriteErrorNonListMatchDestField,
        ),
        (
            "match=\"/a\", match-dest=(1)",
            SharedDictionaryError::kWriteErrorNonStringInMatchDestList,
        ),
        (
            "match=\"/a\", match-dest=(\"bogus\")",
            SharedDictionaryError::kWriteErrorInvalidMatchDestList,
        ),
        (
            "match=\"/a\", type=\"raw\"",
            SharedDictionaryError::kWriteErrorNonTokenTypeField,
        ),
        (
            "match=\"/a\", id=1",
            SharedDictionaryError::kWriteErrorNonStringIdField,
        ),
        (
            "match=\"/a\", ttl=\"5\"",
            SharedDictionaryError::kWriteErrorNonIntegerTTLField,
        ),
        (
            "match=\"/a\", ttl=0",
            SharedDictionaryError::kWriteErrorInvalidTTLField,
        ),
        (
            "match=\"/a\", ttl=-3",
            SharedDictionaryError::kWriteErrorInvalidTTLField,
        ),
    ];
    for (header, expected) in cases {
        assert_eq!(
            parse_dictionary_header_info(&features, header.as_bytes()),
            Err(*expected),
            "header {header}"
        );
    }
}

#[test]
fn parse_id_length_limit_is_in_bytes() {
    let features = FeatureList::default();
    let at_limit = format!("match=\"/a\", id=\"{}\"", "x".repeat(1024));
    assert!(parse(&at_limit, &features).is_ok());
    let over_limit = format!("match=\"/a\", id=\"{}\"", "x".repeat(1025));
    assert_eq!(
        parse(&over_limit, &features),
        Err(SharedDictionaryError::kWriteErrorTooLongIdField)
    );
}

#[test]
fn calculate_expiration_uses_the_ttl_first() {
    let deps = TestDeps {
        clock: TestClock::default(),
    };
    let headers = HttpResponseHeaders::new(&deps, b"HTTP/1.1 200 OK\0\0");
    let t = now();
    assert_eq!(
        calculate_expiration(&deps, &headers, t, t, Some(TimeDelta::from_secs(7))),
        TimeDelta::from_secs(7)
    );
    // Without a ttl and without caching headers, the response is expired at
    // once.
    assert_eq!(
        calculate_expiration(&deps, &headers, t, t, None),
        TimeDelta::ZERO
    );
}

fn fake_info(
    match_pattern: &str,
    id: &str,
    response_time: Time,
    expiration: TimeDelta,
) -> FakeInfo {
    FakeInfo {
        url: url("https://example.test/"),
        response_time,
        expiration,
        last_fetch_time: response_time,
        id: id.to_owned(),
        match_pattern: match_pattern.to_owned(),
        match_dest: RequestDestinationSet::new(),
    }
}

#[test]
fn expired_entries_are_collected_and_not_matched() {
    let clock = TestClock::default();
    clock.set_now(now());
    let url_value = url("https://example.test/a/b");
    let mut map: DictionaryInfoMap<FakeInfo> = BTreeMap::new();
    let old = now() - TimeDelta::from_days(10);
    map.entry(scheme_host_port_of(&url_value))
        .or_default()
        .insert(
            (String::new(), RequestDestinationSet::new()),
            FakeInfo {
                url: url_value.clone(),
                response_time: old,
                expiration: TimeDelta::from_days(1),
                last_fetch_time: old,
                id: String::new(),
                match_pattern: String::new(),
                match_dest: RequestDestinationSet::new(),
            },
        );
    let mut expired: Vec<&mut FakeInfo> = Vec::new();
    let found = get_matching_dictionary_from_dictionary_info_map::<RejectingEngine, FakeInfo, _>(
        &clock,
        &RejectingEngine,
        &mut map,
        &url_value,
        RequestDestination::kEmpty,
        &mut expired,
    );
    assert!(found.is_none());
    assert_eq!(expired.len(), 1);
}

#[test]
fn no_entry_for_the_origin_gives_nothing() {
    let clock = TestClock::default();
    let mut map: DictionaryInfoMap<FakeInfo> = BTreeMap::new();
    let mut expired: Vec<&mut FakeInfo> = Vec::new();
    let found = get_matching_dictionary_from_dictionary_info_map::<RejectingEngine, FakeInfo, _>(
        &clock,
        &RejectingEngine,
        &mut map,
        &url("https://example.test/"),
        RequestDestination::kEmpty,
        &mut expired,
    );
    assert!(found.is_none());
    assert!(expired.is_empty());
}

#[test]
fn find_registered_needs_the_same_fields() {
    let t = now();
    let exp = TimeDelta::from_days(1);
    let target = url("https://example.test/");
    let mut map: DictionaryInfoMap<FakeInfo> = BTreeMap::new();
    map.entry(scheme_host_port_of(&target)).or_default().insert(
        ("/a".to_owned(), RequestDestinationSet::new()),
        fake_info("/a", "id1", t, exp),
    );
    let none_dest = RequestDestinationSet::new();

    // Same fields: found.
    assert!(
        find_registered_in_dictionary_info_map::<RejectingEngine, FakeInfo>(
            &mut map, &target, t, exp, "/a", &none_dest, "id1", None,
        )
        .is_some()
    );
    // Another id: not found.
    assert!(
        find_registered_in_dictionary_info_map::<RejectingEngine, FakeInfo>(
            &mut map, &target, t, exp, "/a", &none_dest, "id2", None,
        )
        .is_none()
    );
    // Another response time, no ttl: not found.
    let later = t + TimeDelta::from_secs(1);
    assert!(
        find_registered_in_dictionary_info_map::<RejectingEngine, FakeInfo>(
            &mut map, &target, later, exp, "/a", &none_dest, "id1", None,
        )
        .is_none()
    );
    // Another response time, with a ttl: found, since the response time of a ttl
    // dictionary changes on every fetch.
    assert!(
        find_registered_in_dictionary_info_map::<RejectingEngine, FakeInfo>(
            &mut map,
            &target,
            later,
            exp,
            "/a",
            &none_dest,
            "id1",
            Some(TimeDelta::from_secs(60)),
        )
        .is_some()
    );
    // Another match-dest is another key: not found.
    let script = dest_set(&[RequestDestination::kScript]);
    assert!(
        find_registered_in_dictionary_info_map::<RejectingEngine, FakeInfo>(
            &mut map, &target, t, exp, "/a", &script, "id1", None,
        )
        .is_none()
    );
}

fn storage() -> EmptyStorage {
    EmptyStorage {
        key: SharedDictionaryIsolationKey::default(),
    }
}

/// Runs `maybe_create_writer` with the common arguments, and the storage and
/// the flags given.
#[allow(clippy::too_many_arguments)]
fn create_writer(
    header: &str,
    features: &FeatureList,
    enabled: bool,
    storage: Option<&dyn SharedDictionaryStorage<RejectingEngine>>,
    request_mode: RequestMode,
    tainting: FetchResponseType,
    access_allowed: bool,
) -> Result<Box<dyn SharedDictionaryWriter>, SharedDictionaryError> {
    let deps = TestDeps {
        clock: TestClock::default(),
    };
    deps.clock.set_now(now());
    let headers = HttpResponseHeaders::new(&deps, b"HTTP/1.1 200 OK\0\0");
    let target = url("https://example.test/");
    let t = now();
    maybe_create_writer(
        &deps,
        &RejectingEngine,
        features,
        header.as_bytes(),
        enabled,
        storage,
        request_mode,
        tainting,
        &target,
        t,
        t,
        &headers,
        false,
        Box::new(move || access_allowed),
    )
}

#[test]
fn maybe_create_writer_checks_in_order() {
    let features = ttl_features();
    let empty = storage();
    let header = "match=\"/a\", ttl=60";

    assert_eq!(
        create_writer(
            header,
            &features,
            true,
            Some(&empty),
            RequestMode::kNoCors,
            FetchResponseType::kCors,
            true
        )
        .err(),
        Some(SharedDictionaryError::kWriteErrorCossOriginNoCorsRequest)
    );
    assert_eq!(
        create_writer(
            header,
            &features,
            false,
            Some(&empty),
            RequestMode::kSameOrigin,
            FetchResponseType::kBasic,
            true
        )
        .err(),
        Some(SharedDictionaryError::kWriteErrorFeatureDisabled)
    );
    assert_eq!(
        create_writer(
            header,
            &features,
            true,
            None,
            RequestMode::kSameOrigin,
            FetchResponseType::kBasic,
            true
        )
        .err(),
        Some(SharedDictionaryError::kWriteErrorNonSecureContext)
    );
    assert_eq!(
        create_writer(
            "match=\"unterminated",
            &features,
            true,
            Some(&empty),
            RequestMode::kSameOrigin,
            FetchResponseType::kBasic,
            true
        )
        .err(),
        Some(SharedDictionaryError::kWriteErrorInvalidStructuredHeader)
    );
    // No caching headers and no ttl: the response is expired.
    assert_eq!(
        create_writer(
            "match=\"/a\"",
            &features,
            true,
            Some(&empty),
            RequestMode::kSameOrigin,
            FetchResponseType::kBasic,
            true
        )
        .err(),
        Some(SharedDictionaryError::kWriteErrorExpiredResponse)
    );
    assert_eq!(
        create_writer(
            "match=\"/a\", ttl=60, type=other",
            &features,
            true,
            Some(&empty),
            RequestMode::kSameOrigin,
            FetchResponseType::kBasic,
            true
        )
        .err(),
        Some(SharedDictionaryError::kWriteErrorUnsupportedType)
    );
    // The access check runs after the checks above.
    assert_eq!(
        create_writer(
            header,
            &features,
            true,
            Some(&empty),
            RequestMode::kSameOrigin,
            FetchResponseType::kBasic,
            false
        )
        .err(),
        Some(SharedDictionaryError::kWriteErrorDisallowedBySettings)
    );
    // A pattern that the engine rejects is an invalid match field.
    assert_eq!(
        create_writer(
            header,
            &features,
            true,
            Some(&empty),
            RequestMode::kSameOrigin,
            FetchResponseType::kBasic,
            true
        )
        .err(),
        Some(SharedDictionaryError::kWriteErrorInvalidMatchField)
    );
}

#[test]
#[should_panic(expected = "opaque responses")]
fn maybe_create_writer_rejects_opaque_responses() {
    let features = ttl_features();
    let empty = storage();
    let _ = create_writer(
        "match=\"/a\", ttl=60",
        &features,
        true,
        Some(&empty),
        RequestMode::kSameOrigin,
        FetchResponseType::kOpaque,
        true,
    );
}

#[test]
fn entries_of_one_match_are_visited_in_cpp_order() {
    // The C++ std::map orders the match-dest sets by their bits: {script} is
    // 1 << 13 and {image, script} is that plus 1 << 8, so {script} comes first.
    // Ordering the sorted destinations lexicographically would put
    // {image, script} first, since image sorts before script.
    let script_only = dest_set(&[RequestDestination::kScript]);
    let image_and_script = dest_set(&[RequestDestination::kImage, RequestDestination::kScript]);
    let info = |match_dest: &RequestDestinationSet| FakeInfo {
        url: url("https://example.test/a"),
        response_time: now(),
        expiration: TimeDelta::from_days(1),
        last_fetch_time: now(),
        id: String::new(),
        match_pattern: "/a".to_owned(),
        match_dest: match_dest.clone(),
    };
    let mut map: BTreeMap<(String, RequestDestinationSet), FakeInfo> = BTreeMap::new();
    map.insert(
        ("/a".to_owned(), image_and_script.clone()),
        info(&image_and_script),
    );
    map.insert(("/a".to_owned(), script_only.clone()), info(&script_only));

    let order: Vec<RequestDestinationSet> = entries_in_cpp_order(&mut map)
        .into_iter()
        .map(|(key, _)| key.1.clone())
        .collect();
    assert_eq!(order, vec![script_only, image_and_script]);
}
