// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/affiliations/core/browser/hash_affiliation_fetcher.{h,cc}`.
//!
//! The C++ class sends its request with a `SimpleURLLoader`. Here the request
//! goes to a [`LookupTransport`], which the caller supplies. The request holds
//! the same URL, method, headers, load flags, credentials mode and body as the
//! C++ request. The variations header that the C++ adds is not added here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_proto::components::affiliations::core::browser::affiliation_api as affiliation_pb;
use chromium_proto::wire::Message as _;
use components_enterprise_s2::affiliations_affiliation_fetcher_interface::{
    AffiliationFetcherInterface, FetchResult, ParsedFetchResponse, RequestInfo,
};
use components_regional_capabilities_s1::affiliation_utils::FacetUri;
use components_regional_capabilities_s1::url_env::UrlEnv;
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use google_apis_gaia_s1::google_api_keys::{get_api_key, has_api_key_configured, ApiKeyCache};
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::url_util::append_query_parameter;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_base_s2::net_error_list::{Error, OK};
use net_http_s1::http_status_code::HttpStatusCode;
use third_party_api::icu::Idna;
use url_parse_s1::gurl;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use crate::lookup_affiliation_response_parser::parse_lookup_affiliation_response;

/// `kPrefixLength`: the number of bits of each hash that are sent.
pub const PREFIX_LENGTH: u32 = 16;

/// The header that sets the criticality of the request. 174067345 is the
/// extension tag number of `frameworks.client.data.QosExtension`.
pub const QOS_EXTENSION_HEADER: &str = "x-goog-ext-174067345-bin";

/// The base64 encoding of the SHEDDABLE_PLUS criticality value.
pub const SHEDDABLE_PLUS_CRITICALITY_HASH: &str = "CgIIAQ==";

/// The `Content-Type` of the request body, as `AttachStringForUpload` sets it.
pub const PROTOBUF_CONTENT_TYPE: &str = "application/x-protobuf";

/// Names of the UMA histograms that the fetcher records.
pub mod histogram_names {
    pub const FETCH_RESULT: &str = "PasswordManager.AffiliationFetcher.FetchResult";
    pub const FETCH_TIME_SUCCESS: &str = "PasswordManager.AffiliationFetcher.FetchTime.Success";
    pub const FETCH_TIME_MALFORMED: &str = "PasswordManager.AffiliationFetcher.FetchTime.Malformed";
    pub const FETCH_TIME_FAILURE: &str = "PasswordManager.AffiliationFetcher.FetchTime.Failure";
    pub const RESPONSE_SIZE_SUCCESS: &str =
        "PasswordManager.AffiliationFetcher.ResponseSize.Success";
    pub const RESPONSE_SIZE_MALFORMED: &str =
        "PasswordManager.AffiliationFetcher.ResponseSize.Malformed";
    pub const FAILED_TO_PARSE_RESPONSE: &str =
        "PasswordManager.AffiliationFetcher.FailedToParseResponse";
    pub const FETCH_HTTP_RESPONSE_CODE: &str =
        "PasswordManager.AffiliationFetcher.FetchHttpResponseCode";
    pub const FETCH_ERROR_CODE: &str = "PasswordManager.AffiliationFetcher.FetchErrorCode";
}

/// The outcome of a fetch, as the `FetchResult` histogram records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AffiliationFetchOutcome {
    Success = 0,
    Failure = 1,
    Malformed = 2,
}

/// The request that the fetcher hands to a [`LookupTransport`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupRequest {
    /// The query URL.
    pub url: GURL,
    /// The HTTP method: always `POST`.
    pub method: &'static str,
    /// The request headers, in the order they are set.
    pub headers: Vec<(String, String)>,
    /// `LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE`.
    pub load_flags: i32,
    /// True for `CredentialsMode::kOmit`: no cookies are sent.
    pub omit_credentials: bool,
    /// The serialized `LookupAffiliationByHashPrefixRequest`.
    pub body: Vec<u8>,
}

/// What a [`LookupTransport`] reports when the request is over. It has the
/// fields that `SimpleURLLoader` gives the C++ completion callback.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LookupResponse {
    /// `NetError()`.
    pub net_error: Error,
    /// The status code of the response, when there are response headers.
    pub http_status_code: Option<HttpStatusCode>,
    /// The body. `None` when the body could not be read.
    pub body: Option<Vec<u8>>,
}

/// Sends a [`LookupRequest`] and calls `on_complete` once with the answer. The
/// callback may run later, after `send` has returned. The caller holds no
/// borrow while `send` runs.
pub trait LookupTransport {
    fn send(&self, request: LookupRequest, on_complete: Box<dyn FnOnce(LookupResponse)>);
}

/// What the fetcher needs from the rest of the process. These are the
/// globals of the C++ (the API keys, the IDNA converter, the public suffix
/// list, the crypto primitives and the histograms).
pub struct FetcherDeps {
    /// Sends the requests.
    pub transport: Rc<dyn LookupTransport>,
    /// The API keys. The key is read from here for the query URL.
    pub api_keys: Rc<dyn ApiKeyCache>,
    /// Converts host names for the response parser.
    pub idna: Rc<dyn Idna>,
    /// The public suffix list for the response parser.
    pub suffixes: Rc<dyn SuffixSet>,
    /// Computes SHA-256 for the hash prefixes.
    pub primitives: Rc<dyn Primitives>,
    /// Receives the UMA samples.
    pub histograms: Histograms,
}

/// The state that a pending fetch holds. Shared with the completion callback,
/// which holds only a `Weak` to it.
struct PendingFetch {
    /// `result_callback_`. Taken out before it runs.
    result_callback: Option<Box<dyn FnOnce(FetchResult)>>,
    /// `fetch_timer_`.
    fetch_timer: Instant,
}

/// `HashAffiliationFetcher`: fetches affiliations for hash prefixes of facet
/// URIs.
pub struct HashAffiliationFetcher {
    deps: Rc<FetcherDeps>,
    requested_facet_uris: Vec<FacetUri>,
    pending: Rc<RefCell<PendingFetch>>,
}

/// The value of `ComputeHashPrefix`: the first 16 bits of the SHA-256 of the
/// canonical spec, in the top bits of a `u64`.
pub fn compute_hash_prefix(primitives: &dyn Primitives, uri: &FacetUri) -> u64 {
    let bytes_count = PREFIX_LENGTH / 8 + u32::from(!PREFIX_LENGTH.is_multiple_of(8));
    let hash = sha256(primitives, uri.canonical_spec());
    let mut result: u64 = 0;
    for byte in hash.iter().take(bytes_count as usize) {
        result <<= 8;
        result |= u64::from(*byte);
    }
    let bits_to_clear = PREFIX_LENGTH % 8;
    result &= u64::MAX << bits_to_clear;
    let bits_to_shift = (8 - bytes_count) * 8;
    result <<= bits_to_shift;
    result
}

/// `CreateLookupMask`.
fn create_lookup_mask(request_info: &RequestInfo) -> affiliation_pb::LookupAffiliationMask {
    let mut mask = affiliation_pb::LookupAffiliationMask {
        branding_info: Some(request_info.branding_info),
        grouping_info: Some(true),
        group_branding_info: Some(true),
        change_password_info: Some(request_info.change_password_info),
        psl_extension_list: Some(request_info.psl_extension_list),
        ..Default::default()
    };
    if request_info.fetch_patterns {
        mask.change_password_format = Some(
            affiliation_pb::LookupAffiliationMask_ChangePasswordFormat::PATTERNS_PER_MAIN_DOMAIN,
        );
    }
    mask
}

/// `HashAffiliationFetcher::BuildQueryURL()`: the lookup method with the API key.
pub fn build_query_url(api_keys: &dyn ApiKeyCache) -> GURL {
    let base = gurl("https://www.googleapis.com/affiliation/v1/affiliation:lookupByHashPrefix");
    append_query_parameter(&Url::default(), &base, "key", get_api_key(api_keys))
}

/// `HashAffiliationFetcher::IsFetchPossible()`.
pub fn is_fetch_possible(api_keys: &dyn ApiKeyCache) -> bool {
    has_api_key_configured(api_keys)
}

impl HashAffiliationFetcher {
    /// `HashAffiliationFetcher(url_loader_factory)`.
    pub fn new(deps: Rc<FetcherDeps>) -> Self {
        Self {
            deps,
            requested_facet_uris: Vec::new(),
            pending: Rc::new(RefCell::new(PendingFetch {
                result_callback: None,
                fetch_timer: Instant::now(),
            })),
        }
    }

    /// `FinalizeRequest`: sends the request and records its start time.
    fn finalize_request(&self, payload: Vec<u8>, query_url: GURL) {
        self.pending.borrow_mut().fetch_timer = Instant::now();
        let request = LookupRequest {
            url: query_url,
            method: "POST",
            headers: vec![
                (
                    "Content-Type".to_string(),
                    PROTOBUF_CONTENT_TYPE.to_string(),
                ),
                (
                    QOS_EXTENSION_HEADER.to_string(),
                    SHEDDABLE_PLUS_CRITICALITY_HASH.to_string(),
                ),
            ],
            load_flags: LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE,
            omit_credentials: true,
            body: payload,
        };
        // The callback holds only a `Weak`: once the fetcher is gone, nothing
        // runs, as the C++ request is cancelled with the object.
        let weak_pending: Weak<RefCell<PendingFetch>> = Rc::downgrade(&self.pending);
        let deps = Rc::clone(&self.deps);
        let requested = self.requested_facet_uris.clone();
        self.deps.transport.send(
            request,
            Box::new(move |response| {
                if let Some(pending) = weak_pending.upgrade() {
                    on_simple_loader_complete(&deps, &pending, &requested, response);
                }
            }),
        );
    }
}

/// `ParseResponse`: parses the serialized response for the requested facets.
fn parse_response(
    deps: &FetcherDeps,
    requested: &[FacetUri],
    serialized_response: &[u8],
    result: &mut ParsedFetchResponse,
) -> bool {
    let response =
        match affiliation_pb::LookupAffiliationByHashPrefixResponse::decode(serialized_response) {
            Ok(response) => response,
            Err(_) => {
                deps.histograms
                    .record(histogram_names::FAILED_TO_PARSE_RESPONSE, 1);
                return false;
            }
        };
    let env = UrlEnv::new(&*deps.idna, &*deps.suffixes);
    parse_lookup_affiliation_response(&env, requested, &response, result)
}

/// `LogFetchResult`.
fn log_fetch_result(
    histograms: &Histograms,
    outcome: AffiliationFetchOutcome,
    fetch_time_ms: i64,
    response_size: usize,
) {
    histograms.record(histogram_names::FETCH_RESULT, outcome as i64);
    match outcome {
        AffiliationFetchOutcome::Success => {
            histograms.record(histogram_names::FETCH_TIME_SUCCESS, fetch_time_ms);
            histograms.record(histogram_names::RESPONSE_SIZE_SUCCESS, response_size as i64);
        }
        AffiliationFetchOutcome::Malformed => {
            histograms.record(histogram_names::FETCH_TIME_MALFORMED, fetch_time_ms);
            histograms.record(
                histogram_names::RESPONSE_SIZE_MALFORMED,
                response_size as i64,
            );
        }
        AffiliationFetchOutcome::Failure => {
            histograms.record(histogram_names::FETCH_TIME_FAILURE, fetch_time_ms);
        }
    }
}

/// `OnSimpleLoaderComplete`. No borrow of the pending state is held while the
/// result callback runs.
fn on_simple_loader_complete(
    deps: &FetcherDeps,
    pending: &RefCell<PendingFetch>,
    requested: &[FacetUri],
    response: LookupResponse,
) {
    let (callback, fetch_time) = {
        let mut state = pending.borrow_mut();
        let Some(callback) = state.result_callback.take() else {
            panic!("OnSimpleLoaderComplete called without a pending result callback");
        };
        (callback, state.fetch_timer.elapsed())
    };
    let fetch_time_ms = fetch_time.as_millis() as i64;

    let mut fetch_result = FetchResult {
        network_status: response.net_error,
        http_status_code: response.http_status_code,
        data: None,
    };

    let success = response.body.is_some() && response.net_error == OK;
    if !success || response.http_status_code != Some(HttpStatusCode::HTTP_OK) {
        log_fetch_result(
            &deps.histograms,
            AffiliationFetchOutcome::Failure,
            fetch_time_ms,
            0,
        );
        if let Some(code) = response.http_status_code {
            deps.histograms
                .record(histogram_names::FETCH_HTTP_RESPONSE_CODE, i64::from(code.0));
        }
        // Network error codes are negative.
        deps.histograms.record(
            histogram_names::FETCH_ERROR_CODE,
            -(response.net_error as i64),
        );
        callback(fetch_result);
        return;
    }

    let body = response.body.unwrap_or_default();
    let mut result_data = ParsedFetchResponse::default();
    if parse_response(deps, requested, &body, &mut result_data) {
        log_fetch_result(
            &deps.histograms,
            AffiliationFetchOutcome::Success,
            fetch_time_ms,
            body.len(),
        );
        fetch_result.data = Some(result_data);
    } else {
        log_fetch_result(
            &deps.histograms,
            AffiliationFetchOutcome::Malformed,
            fetch_time_ms,
            body.len(),
        );
    }
    callback(fetch_result);
}

impl Drop for HashAffiliationFetcher {
    /// Runs the callback with an empty result when the fetcher is destroyed
    /// before the fetch finished. The request itself is cancelled.
    fn drop(&mut self) {
        let callback = self.pending.borrow_mut().result_callback.take();
        if let Some(callback) = callback {
            callback(FetchResult::default());
        }
    }
}

impl AffiliationFetcherInterface for HashAffiliationFetcher {
    /// `StartRequest`.
    fn start_request(
        &mut self,
        facet_uris: &[FacetUri],
        request_info: RequestInfo,
        result_callback: Box<dyn FnOnce(FetchResult)>,
    ) {
        self.requested_facet_uris = facet_uris.to_vec();
        self.pending.borrow_mut().result_callback = Some(result_callback);

        // Prepare the payload based on `facet_uris` and `request_info`.
        let hash_prefixes = facet_uris
            .iter()
            .map(|uri| compute_hash_prefix(&*self.deps.primitives, uri))
            .collect();
        let lookup_request = affiliation_pb::LookupAffiliationByHashPrefixRequest {
            hash_prefix_length: Some(PREFIX_LENGTH),
            hash_prefixes,
            mask: Some(create_lookup_mask(&request_info)),
            ..Default::default()
        };
        let payload = lookup_request.encode();
        self.finalize_request(payload, build_query_url(&*self.deps.api_keys));
    }

    fn get_requested_facet_uris(&self) -> &[FacetUri] {
        &self.requested_facet_uris
    }
}
