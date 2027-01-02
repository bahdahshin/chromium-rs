// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `hash_affiliation_fetcher.rs`, ported from
//! `hash_affiliation_fetcher_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_proto::components::affiliations::core::browser::affiliation_api as affiliation_pb;
use chromium_proto::wire::Message as _;
use components_enterprise_s2::affiliations_affiliation_fetcher_interface::{
    AffiliationFetcherInterface, FetchResult, RequestInfo,
};
use components_regional_capabilities_s1::affiliation_utils::{Facet, FacetBrandingInfo, FacetUri};
use crypto_s1::reference::ReferencePrimitives;
use google_apis_gaia_s1::google_api_keys::{ApiKeyCache, OAuth2Client};
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::net_error_list::{ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_NETWORK_CHANGED, OK};
use net_http_s1::http_status_code::HttpStatusCode;
use third_party_api::icu::Idna;
use url_parse_s1::gurl;

use crate::hash_affiliation_fetcher::{
    build_query_url, compute_hash_prefix, FetcherDeps, HashAffiliationFetcher, LookupRequest,
    LookupResponse, LookupTransport, PREFIX_LENGTH, PROTOBUF_CONTENT_TYPE, QOS_EXTENSION_HEADER,
    SHEDDABLE_PLUS_CRITICALITY_HASH,
};

const EXAMPLE_ANDROID_FACET_URI: &str = "android://hash@com.example";
const EXAMPLE_ANDROID_PLAY_NAME: &str = "Example Android App";
const EXAMPLE_ANDROID_ICON_URL: &str = "https://example.com/icon.png";
const EXAMPLE_WEB_FACET_1_URI: &str = "https://www.example.com";
const EXAMPLE_WEB_FACET_2_URI: &str = "https://www.example.org";
const EXAMPLE_WEB_FACET_1_CHANGE_PASSWORD_URI: &str =
    "https://www.example.com/.well-known/change-password";
const EXAMPLE_WEB_FACET_2_CHANGE_PASSWORD_URI: &str = "https://www.example.org/settings/passwords";
const K1_EXAMPLE_URL: &str = "https://1.example.com";
const K1_EXAMPLE_HASH_16_LEN_PREFIX: u64 = 10506334980701945856;
const K2_EXAMPLE_URL: &str = "https://2.example.com";
const K2_EXAMPLE_HASH_16_LEN_PREFIX: u64 = 9324421553493901312;

/// `kChangePasswordUrlRequestInfo` of `affiliation_service_impl.h`.
const CHANGE_PASSWORD_URL_REQUEST_INFO: RequestInfo = RequestInfo {
    branding_info: true,
    change_password_info: true,
    psl_extension_list: true,
    fetch_patterns: false,
};

/// A key cache with one key for the query URL.
struct FakeApiKeys;

impl ApiKeyCache for FakeApiKeys {
    fn has_api_key_configured(&self) -> bool {
        true
    }
    fn api_key(&self) -> &str {
        "test_api_key"
    }
    fn api_key_non_stable(&self) -> &str {
        ""
    }
    fn api_key_remoting(&self) -> &str {
        ""
    }
    fn api_key_soda(&self) -> &str {
        ""
    }
    fn api_key_partial_translate(&self) -> &str {
        ""
    }
    fn api_key_sharing(&self) -> &str {
        ""
    }
    fn api_key_read_aloud(&self) -> &str {
        ""
    }
    fn api_key_fresnel(&self) -> &str {
        ""
    }
    fn api_key_boca(&self) -> &str {
        ""
    }
    fn api_key_cros_system_geo(&self) -> &str {
        ""
    }
    fn api_key_cros_chrome_geo(&self) -> &str {
        ""
    }
    fn cdm_server_certificate(&self) -> &str {
        ""
    }
    fn metrics_key(&self) -> &str {
        ""
    }
    fn has_oauth_client_configured(&self) -> bool {
        false
    }
    fn get_client_id(&self, _client: OAuth2Client) -> &str {
        ""
    }
    fn get_client_secret(&self, _client: OAuth2Client) -> &str {
        ""
    }
    fn is_google_chrome_api_key_used(&self) -> bool {
        false
    }
    fn set_api_key(&mut self, _api_key: &str) {}
    fn set_client_id(&mut self, _client: OAuth2Client, _client_id: &str) {}
    fn set_client_secret(&mut self, _client: OAuth2Client, _client_secret: &str) {}
}

/// The IDNA support of these tests: a name that is not ASCII is not valid.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The completion callback of a pending request.
type PendingCallback = Box<dyn FnOnce(LookupResponse)>;

/// A transport that keeps the request and the completion callback until the
/// test answers it, as the network does.
#[derive(Default)]
struct FakeTransport {
    requests: RefCell<Vec<LookupRequest>>,
    pending: RefCell<Option<PendingCallback>>,
}

impl FakeTransport {
    /// Answers the pending request. Runs the callback after the borrow ends.
    fn respond(&self, response: LookupResponse) {
        let callback = self.pending.borrow_mut().take();
        if let Some(callback) = callback {
            callback(response);
        }
    }

    fn last_request(&self) -> LookupRequest {
        self.requests
            .borrow()
            .last()
            .cloned()
            .expect("a request was sent")
    }
}

impl LookupTransport for FakeTransport {
    fn send(&self, request: LookupRequest, on_complete: Box<dyn FnOnce(LookupResponse)>) {
        self.requests.borrow_mut().push(request);
        *self.pending.borrow_mut() = Some(on_complete);
    }
}

/// The fixture: the transport, the histograms and the fetcher factory.
struct Fixture {
    transport: Rc<FakeTransport>,
    histograms: Histograms,
    primitives: Rc<ReferencePrimitives>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            transport: Rc::new(FakeTransport::default()),
            histograms: Histograms::default(),
            primitives: Rc::new(ReferencePrimitives),
        }
    }

    fn fetcher(&self) -> HashAffiliationFetcher {
        let suffixes: Rc<dyn net_base_s1::registry_controlled_domain::SuffixSet> =
            Rc::new(RuleList::new(&["com"], &[]));
        HashAffiliationFetcher::new(Rc::new(FetcherDeps {
            transport: self.transport.clone(),
            api_keys: Rc::new(FakeApiKeys),
            idna: Rc::new(NoIdna),
            suffixes,
            primitives: self.primitives.clone(),
            histograms: self.histograms.clone(),
        }))
    }

    /// `WaitForResponse()`: answers the pending request with a successful HTTP
    /// response and the serialized `response`.
    fn respond_successfully(&self, response: &[u8]) {
        self.transport.respond(LookupResponse {
            net_error: OK,
            http_status_code: Some(HttpStatusCode::HTTP_OK),
            body: Some(response.to_vec()),
        });
    }
}

/// Answers the pending request with a successful response, as
/// `SetupSuccessfulResponse` and `WaitForResponse` do in the C++ test.
fn respond_and_wait(fixture: &Fixture, response: &[u8]) {
    fixture.respond_successfully(response);
}

/// The result of a fetch, as the test callback receives it.
type ResultSlot = Rc<RefCell<Option<FetchResult>>>;

fn result_slot() -> (ResultSlot, Box<dyn FnOnce(FetchResult)>) {
    let slot: ResultSlot = Rc::new(RefCell::new(None));
    let writer = slot.clone();
    (
        slot,
        Box::new(move |result| {
            *writer.borrow_mut() = Some(result);
        }),
    )
}

fn uri(spec: &str) -> FacetUri {
    FacetUri::from_canonical_spec(spec.as_bytes())
}

fn uris(specs: &[&str]) -> Vec<FacetUri> {
    specs.iter().map(|spec| uri(spec)).collect()
}

/// `ComputeHashes`: the hash prefixes of the facet URIs.
fn compute_hashes(fixture: &Fixture, facet_uris: &[FacetUri]) -> Vec<u64> {
    facet_uris
        .iter()
        .map(|facet_uri| compute_hash_prefix(&*fixture.primitives, facet_uri))
        .collect()
}

/// `VerifyRequestPayload`: checks the request that the transport received.
fn verify_request_payload(
    fixture: &Fixture,
    expected_hash_prefixes: &[u64],
    request_info: RequestInfo,
) {
    let request = fixture.transport.last_request();
    let decoded = affiliation_pb::LookupAffiliationByHashPrefixRequest::decode(&request.body)
        .expect("the body is a request");
    assert_eq!(decoded.hash_prefixes, expected_hash_prefixes);
    assert_eq!(
        header(&request, "Content-Type"),
        Some(PROTOBUF_CONTENT_TYPE)
    );
    assert_eq!(
        header(&request, QOS_EXTENSION_HEADER),
        Some(SHEDDABLE_PLUS_CRITICALITY_HASH)
    );
    assert_eq!(
        decoded.mask().change_password_info(),
        request_info.change_password_info
    );
}

fn header<'a>(request: &'a LookupRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// Sorts facets by their URI, so that a comparison ignores the order, as
/// `UnorderedElementsAre` does.
fn sorted(mut facets: Vec<Facet>) -> Vec<Facet> {
    facets.sort_by(|a, b| a.uri.cmp(&b.uri));
    facets
}

/// A facet with the URI and the other fields empty.
fn plain_facet(spec: &str) -> Facet {
    Facet {
        uri: uri(spec),
        ..Default::default()
    }
}

/// A facet with the given branding.
fn facet_with_branding(spec: &str, name: &str, icon_url: &str) -> Facet {
    Facet {
        uri: uri(spec),
        branding_info: FacetBrandingInfo {
            name: name.to_string(),
            icon_url: gurl(icon_url),
        },
        ..Default::default()
    }
}

fn lookup_response(
    affiliations: Vec<affiliation_pb::Affiliation>,
) -> affiliation_pb::LookupAffiliationResponse {
    affiliation_pb::LookupAffiliationResponse {
        affiliation: affiliations,
        ..Default::default()
    }
}

fn affiliation(ids: &[&str]) -> affiliation_pb::Affiliation {
    affiliation_pb::Affiliation {
        facet: ids
            .iter()
            .map(|id| affiliation_pb::Facet {
                id: Some(id.to_string()),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn build_query_url_test() {
    let url = build_query_url(&FakeApiKeys);
    assert_eq!(url.get_scheme(), b"https");
    assert_eq!(url.get_host(), b"www.googleapis.com");
    assert_eq!(
        url.get_path(),
        b"/affiliation/v1/affiliation:lookupByHashPrefix"
    );
}

#[test]
fn get_requested_facet_uris() {
    let fixture = Fixture::new();
    let mut fetcher = fixture.fetcher();
    let requested = uris(&[K1_EXAMPLE_URL, K2_EXAMPLE_URL]);
    fetcher.start_request(
        &requested,
        CHANGE_PASSWORD_URL_REQUEST_INFO,
        Box::new(|_| {}),
    );
    assert_eq!(fetcher.get_requested_facet_uris(), requested.as_slice());
}

#[test]
fn verify_payload_for_multiple_hashes_request_with_16_length_prefix() {
    let fixture = Fixture::new();
    let mut fetcher = fixture.fetcher();
    let requested = uris(&[K1_EXAMPLE_URL, K2_EXAMPLE_URL]);
    fetcher.start_request(
        &requested,
        CHANGE_PASSWORD_URL_REQUEST_INFO,
        Box::new(|_| {}),
    );
    assert_eq!(PREFIX_LENGTH, 16);
    let request = fixture.transport.last_request();
    let decoded =
        affiliation_pb::LookupAffiliationByHashPrefixRequest::decode(&request.body).unwrap();
    assert_eq!(decoded.hash_prefix_length, Some(16));
    verify_request_payload(
        &fixture,
        &[K1_EXAMPLE_HASH_16_LEN_PREFIX, K2_EXAMPLE_HASH_16_LEN_PREFIX],
        CHANGE_PASSWORD_URL_REQUEST_INFO,
    );
}

#[test]
fn basic_request_and_response() {
    let fixture = Fixture::new();
    let request_info = RequestInfo {
        branding_info: true,
        ..Default::default()
    };
    let not_example_android_facet_uri = "android://hash1234@com.example.not";
    let not_example_web_facet_uri = "https://not.example.com";
    let test_response = lookup_response(vec![
        affiliation(&[
            EXAMPLE_WEB_FACET_1_URI,
            EXAMPLE_WEB_FACET_2_URI,
            EXAMPLE_ANDROID_FACET_URI,
        ]),
        affiliation(&[not_example_web_facet_uri, not_example_android_facet_uri]),
    ]);
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI, not_example_android_facet_uri]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, request_info, callback);
    respond_and_wait(&fixture, &test_response.encode());
    let result = slot.borrow_mut().take().unwrap().data.unwrap();
    verify_request_payload(
        &fixture,
        &compute_hashes(&fixture, &requested),
        request_info,
    );
    assert_eq!(result.affiliations.len(), 2);
    assert_eq!(
        sorted(result.affiliations[0].clone()),
        sorted(vec![
            plain_facet(EXAMPLE_WEB_FACET_1_URI),
            plain_facet(EXAMPLE_WEB_FACET_2_URI),
            plain_facet(EXAMPLE_ANDROID_FACET_URI),
        ])
    );
    assert_eq!(
        sorted(result.affiliations[1].clone()),
        sorted(vec![
            plain_facet(not_example_web_facet_uri),
            plain_facet(not_example_android_facet_uri),
        ])
    );
}

#[test]
fn android_branding_info_is_returned_if_present() {
    let fixture = Fixture::new();
    let request_info = RequestInfo {
        branding_info: true,
        ..Default::default()
    };
    let test_response = lookup_response(vec![affiliation_pb::Affiliation {
        facet: vec![
            affiliation_pb::Facet {
                id: Some(EXAMPLE_WEB_FACET_1_URI.to_string()),
                ..Default::default()
            },
            affiliation_pb::Facet {
                id: Some(EXAMPLE_WEB_FACET_2_URI.to_string()),
                ..Default::default()
            },
            affiliation_pb::Facet {
                id: Some(EXAMPLE_ANDROID_FACET_URI.to_string()),
                branding_info: Some(affiliation_pb::BrandingInfo {
                    name: Some(EXAMPLE_ANDROID_PLAY_NAME.to_string()),
                    icon_url: Some(EXAMPLE_ANDROID_ICON_URL.to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, request_info, callback);
    respond_and_wait(&fixture, &test_response.encode());
    let result = slot.borrow_mut().take().unwrap().data.unwrap();
    verify_request_payload(
        &fixture,
        &compute_hashes(&fixture, &requested),
        request_info,
    );
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(
        sorted(result.affiliations[0].clone()),
        sorted(vec![
            plain_facet(EXAMPLE_WEB_FACET_1_URI),
            plain_facet(EXAMPLE_WEB_FACET_2_URI),
            facet_with_branding(
                EXAMPLE_ANDROID_FACET_URI,
                EXAMPLE_ANDROID_PLAY_NAME,
                EXAMPLE_ANDROID_ICON_URL,
            ),
        ])
    );
}

#[test]
fn change_password_info_is_returned_if_present() {
    let fixture = Fixture::new();
    let test_response = affiliation_pb::LookupAffiliationResponse {
        group: vec![affiliation_pb::FacetGroup {
            facet: vec![
                affiliation_pb::Facet {
                    id: Some(EXAMPLE_WEB_FACET_1_URI.to_string()),
                    change_password_info: Some(affiliation_pb::ChangePasswordInfo {
                        change_password_url: Some(
                            EXAMPLE_WEB_FACET_1_CHANGE_PASSWORD_URI.to_string(),
                        ),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                affiliation_pb::Facet {
                    id: Some(EXAMPLE_WEB_FACET_2_URI.to_string()),
                    change_password_info: Some(affiliation_pb::ChangePasswordInfo {
                        change_password_url: Some(
                            EXAMPLE_WEB_FACET_2_CHANGE_PASSWORD_URI.to_string(),
                        ),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, CHANGE_PASSWORD_URL_REQUEST_INFO, callback);
    respond_and_wait(&fixture, &test_response.encode());
    let result = slot.borrow_mut().take().unwrap().data.unwrap();
    verify_request_payload(
        &fixture,
        &compute_hashes(&fixture, &requested),
        CHANGE_PASSWORD_URL_REQUEST_INFO,
    );
    assert_eq!(result.groupings.len(), 1);
    assert_eq!(
        sorted(result.groupings[0].facets.clone()),
        sorted(vec![
            Facet {
                uri: uri(EXAMPLE_WEB_FACET_1_URI),
                change_password_url: gurl(EXAMPLE_WEB_FACET_1_CHANGE_PASSWORD_URI),
                ..Default::default()
            },
            Facet {
                uri: uri(EXAMPLE_WEB_FACET_2_URI),
                change_password_url: gurl(EXAMPLE_WEB_FACET_2_CHANGE_PASSWORD_URI),
                ..Default::default()
            },
        ])
    );
}

/// The server does not return facets that are not affiliated with any other
/// facet. Each of them gets a class of its own.
#[test]
fn missing_equivalence_classes_are_created() {
    let fixture = Fixture::new();
    let request_info = RequestInfo {
        branding_info: true,
        ..Default::default()
    };
    let empty_test_response = lookup_response(vec![]);
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, request_info, callback);
    respond_and_wait(&fixture, &empty_test_response.encode());
    let result = slot.borrow_mut().take().unwrap().data.unwrap();
    verify_request_payload(
        &fixture,
        &compute_hashes(&fixture, &requested),
        request_info,
    );
    let expected = Facet {
        is_facet_synthesized: true,
        ..plain_facet(EXAMPLE_WEB_FACET_1_URI)
    };
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(result.affiliations[0], vec![expected]);
}

#[test]
fn duplicate_equivalence_classes_are_ignored() {
    let fixture = Fixture::new();
    let test_response = lookup_response(vec![
        affiliation(&[
            EXAMPLE_WEB_FACET_1_URI,
            EXAMPLE_WEB_FACET_2_URI,
            EXAMPLE_ANDROID_FACET_URI,
        ]),
        affiliation(&[
            EXAMPLE_WEB_FACET_2_URI,
            EXAMPLE_ANDROID_FACET_URI,
            EXAMPLE_WEB_FACET_1_URI,
        ]),
    ]);
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    respond_and_wait(&fixture, &test_response.encode());
    let result = slot.borrow_mut().take().unwrap().data.unwrap();
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(
        sorted(result.affiliations[0].clone()),
        sorted(vec![
            plain_facet(EXAMPLE_WEB_FACET_1_URI),
            plain_facet(EXAMPLE_WEB_FACET_2_URI),
            plain_facet(EXAMPLE_ANDROID_FACET_URI),
        ])
    );
}

#[test]
fn non_requested_equivalence_classes_are_ignored() {
    let fixture = Fixture::new();
    // An equivalence class that was not requested, which the response holds
    // because of some error (for example a hash collision).
    let test_response = lookup_response(vec![
        affiliation(&[EXAMPLE_WEB_FACET_1_URI]),
        affiliation(&[EXAMPLE_WEB_FACET_2_URI, EXAMPLE_ANDROID_FACET_URI]),
    ]);
    let requested = uris(&[EXAMPLE_WEB_FACET_2_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    respond_and_wait(&fixture, &test_response.encode());
    let result = slot.borrow_mut().take().unwrap().data.unwrap();
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(
        sorted(result.affiliations[0].clone()),
        sorted(vec![
            plain_facet(EXAMPLE_WEB_FACET_2_URI),
            plain_facet(EXAMPLE_ANDROID_FACET_URI),
        ])
    );
}

#[test]
fn empty_equivalence_classes_are_ignored() {
    let fixture = Fixture::new();
    // The second class is empty.
    let test_response = lookup_response(vec![
        affiliation(&[EXAMPLE_WEB_FACET_1_URI]),
        affiliation_pb::Affiliation::default(),
    ]);
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    respond_and_wait(&fixture, &test_response.encode());
    let result = slot.borrow_mut().take().unwrap().data.unwrap();
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(
        result.affiliations[0],
        vec![plain_facet(EXAMPLE_WEB_FACET_1_URI)]
    );
}

#[test]
fn unrecognized_facet_uris_are_ignored() {
    let fixture = Fixture::new();
    // The first class holds a facet URI of a platform that this version does
    // not know. The second class has only such a URI.
    let test_response = lookup_response(vec![
        affiliation(&[
            EXAMPLE_WEB_FACET_1_URI,
            EXAMPLE_WEB_FACET_2_URI,
            EXAMPLE_ANDROID_FACET_URI,
            "new-platform://app-id-on-new-platform",
        ]),
        affiliation(&["new-platform2://app2-id-on-new-platform2"]),
    ]);
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    respond_and_wait(&fixture, &test_response.encode());
    let result = slot.borrow_mut().take().unwrap().data.unwrap();
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(
        sorted(result.affiliations[0].clone()),
        sorted(vec![
            plain_facet(EXAMPLE_WEB_FACET_1_URI),
            plain_facet(EXAMPLE_WEB_FACET_2_URI),
            plain_facet(EXAMPLE_ANDROID_FACET_URI),
        ])
    );
}

#[test]
fn failure_because_response_is_not_a_protobuf() {
    let fixture = Fixture::new();
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    respond_and_wait(&fixture, b"This is not a protocol buffer!");
    let result = slot.borrow_mut().take().unwrap();
    assert_eq!(result.http_status_code, Some(HttpStatusCode::HTTP_OK));
    assert_eq!(result.network_status, OK);
    assert!(result.data.is_none());
}

/// Partially overlapping equivalence classes violate the invariant that
/// affiliations form an equivalence relation. Such a response is malformed.
#[test]
fn failure_because_partially_overlapping_equivalence_classes() {
    let fixture = Fixture::new();
    let test_response = lookup_response(vec![
        affiliation(&[EXAMPLE_WEB_FACET_1_URI, EXAMPLE_WEB_FACET_2_URI]),
        affiliation(&[EXAMPLE_WEB_FACET_1_URI, EXAMPLE_ANDROID_FACET_URI]),
    ]);
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    respond_and_wait(&fixture, &test_response.encode());
    let result = slot.borrow_mut().take().unwrap();
    assert_eq!(result.http_status_code, Some(HttpStatusCode::HTTP_OK));
    assert_eq!(result.network_status, OK);
    assert!(result.data.is_none());
}

#[test]
fn fail_on_server_error() {
    let fixture = Fixture::new();
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    fixture.transport.respond(LookupResponse {
        net_error: ERR_HTTP_RESPONSE_CODE_FAILURE,
        http_status_code: Some(HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR),
        body: None,
    });
    let result = slot.borrow_mut().take().unwrap();
    assert_eq!(
        result.http_status_code,
        Some(HttpStatusCode::HTTP_INTERNAL_SERVER_ERROR)
    );
    assert_eq!(result.network_status, ERR_HTTP_RESPONSE_CODE_FAILURE);
}

#[test]
fn fail_on_network_error() {
    let fixture = Fixture::new();
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    fixture.transport.respond(LookupResponse {
        net_error: ERR_NETWORK_CHANGED,
        http_status_code: None,
        body: None,
    });
    let result = slot.borrow_mut().take().unwrap();
    assert_eq!(result.network_status, ERR_NETWORK_CHANGED);
    assert!(result.http_status_code.is_none());
}

#[test]
fn metrics_when_success() {
    let fixture = Fixture::new();
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    respond_and_wait(
        &fixture,
        &affiliation_pb::LookupAffiliationResponse::default().encode(),
    );
    assert!(slot.borrow().is_some());
    let h = &fixture.histograms;
    assert_eq!(
        h.total("PasswordManager.AffiliationFetcher.FetchTime.Success"),
        1
    );
    assert_eq!(
        h.total("PasswordManager.AffiliationFetcher.ResponseSize.Success"),
        1
    );
    assert_eq!(
        h.total("PasswordManager.AffiliationFetcher.FetchTime.Malformed"),
        0
    );
    assert_eq!(
        h.total("PasswordManager.AffiliationFetcher.ResponseSize.Malformed"),
        0
    );
}

#[test]
fn metrics_when_failed() {
    let fixture = Fixture::new();
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, RequestInfo::default(), callback);
    respond_and_wait(&fixture, b"This is not a protocol buffer!");
    assert!(slot.borrow().is_some());
    let h = &fixture.histograms;
    assert_eq!(
        h.total("PasswordManager.AffiliationFetcher.FetchTime.Success"),
        0
    );
    assert_eq!(
        h.total("PasswordManager.AffiliationFetcher.ResponseSize.Success"),
        0
    );
    assert_eq!(
        h.total("PasswordManager.AffiliationFetcher.FetchTime.Malformed"),
        1
    );
    assert_eq!(
        h.total("PasswordManager.AffiliationFetcher.ResponseSize.Malformed"),
        1
    );
}

#[test]
fn group_branding_info_is_returned_if_present() {
    let fixture = Fixture::new();
    let test_response = affiliation_pb::LookupAffiliationResponse {
        group: vec![
            affiliation_pb::FacetGroup {
                facet: vec![affiliation_pb::Facet {
                    id: Some(EXAMPLE_ANDROID_FACET_URI.to_string()),
                    ..Default::default()
                }],
                group_branding_info: Some(affiliation_pb::GroupBrandingInfo {
                    name: Some(EXAMPLE_ANDROID_PLAY_NAME.to_string()),
                    icon_url: Some(EXAMPLE_ANDROID_ICON_URL.to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            affiliation_pb::FacetGroup {
                facet: vec![affiliation_pb::Facet {
                    id: Some(EXAMPLE_WEB_FACET_1_URI.to_string()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let request_info = RequestInfo {
        branding_info: true,
        ..Default::default()
    };
    let requested = uris(&[EXAMPLE_WEB_FACET_1_URI, EXAMPLE_ANDROID_FACET_URI]);
    let mut fetcher = fixture.fetcher();
    let (slot, callback) = result_slot();
    fetcher.start_request(&requested, request_info, callback);
    respond_and_wait(&fixture, &test_response.encode());
    let result = slot.borrow_mut().take().unwrap().data.unwrap();
    verify_request_payload(
        &fixture,
        &compute_hashes(&fixture, &requested),
        request_info,
    );
    assert_eq!(result.groupings.len(), 2);
    assert_eq!(
        result.groupings[0].branding_info,
        FacetBrandingInfo {
            name: EXAMPLE_ANDROID_PLAY_NAME.to_string(),
            icon_url: gurl(EXAMPLE_ANDROID_ICON_URL),
        }
    );
    assert_eq!(
        result.groupings[1].branding_info,
        FacetBrandingInfo::default()
    );
}
