// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts that `payments_network_interface_base` and
//! `multiple_request_payments_network_interface_base` share.
//!
//! - [`PaymentsNetworkDeps`] holds what the C++ constructors take from the
//!   browser: the URL loader factory, the identity manager, the account info
//!   getter, the task queue and the process state.
//! - [`VariationsSimpleUrlLoaderFactory`] stands for
//!   `variations::CreateSimpleURLLoaderWithVariationsHeader`, which no crate
//!   exports. The caller supplies it.
//! - Token fetches are routed by an owner tag. The payments access token
//!   fetcher asks the identity manager for a fetch id that starts at 0 in each
//!   fetcher, so two fetchers would collide. [`OwnerTaggedIdentity`] puts the
//!   owner in the high 32 bits of the id that it passes on.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use chromium_base::value::{JsonOptions, Value};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MojomAnnotationTag;
use components_autofill_s10::payments_service_url::get_base_secure_url;
use components_autofill_s11::payments_autofill_client::PaymentsRpcResult;
use components_autofill_s11::payments_request::PaymentsRequest;
use components_search_engines_s1::account_info_getter::AccountInfoGetter;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use net_base_s2::net_error_list::ERR_TIMED_OUT;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use crate::payments_access_token_fetcher::{FetchId, PaymentsIdentityManager};

/// `net::HTTP_OK`.
pub const HTTP_OK: i32 = 200;
/// `net::HTTP_UNAUTHORIZED`.
pub const HTTP_UNAUTHORIZED: i32 = 401;
/// `net::HTTP_REQUEST_TIMEOUT`.
pub const HTTP_REQUEST_TIMEOUT: i32 = 408;

/// The bit at which the owner starts in a fetch id.
pub const FETCH_OWNER_SHIFT: u32 = 32;

/// The part of a fetch id that the fetcher of the owner gave.
const FETCH_LOCAL_MASK: FetchId = (1 << FETCH_OWNER_SHIFT) - 1;

/// Joins an owner and the id that its fetcher gave into one fetch id.
pub fn tagged_fetch_id(owner: u32, local_id: FetchId) -> FetchId {
    (FetchId::from(owner) << FETCH_OWNER_SHIFT) | (local_id & FETCH_LOCAL_MASK)
}

/// The owner of a fetch id made by [`tagged_fetch_id`].
pub fn fetch_owner(fetch_id: FetchId) -> u32 {
    // The shift leaves 32 bits, so the conversion cannot lose anything.
    (fetch_id >> FETCH_OWNER_SHIFT) as u32
}

/// The id that the fetcher of the owner gave.
pub fn fetch_local_id(fetch_id: FetchId) -> FetchId {
    fetch_id & FETCH_LOCAL_MASK
}

/// Passes the calls of a fetcher to the identity manager, and tags the ids
/// that the fetcher starts fetches with.
pub struct OwnerTaggedIdentity<'a> {
    /// The identity manager of the interface.
    pub identity: &'a mut dyn PaymentsIdentityManager,
    /// The owner that the fetch ids get.
    pub owner: u32,
}

impl PaymentsIdentityManager for OwnerTaggedIdentity<'_> {
    fn primary_account_id(&self) -> CoreAccountId {
        self.identity.primary_account_id()
    }

    fn remove_access_token_from_cache(&mut self, account_id: &CoreAccountId, access_token: &str) {
        self.identity
            .remove_access_token_from_cache(account_id, access_token);
    }

    fn start_access_token_fetch(&mut self, account_id: &CoreAccountId, fetch_id: FetchId) {
        self.identity
            .start_access_token_fetch(account_id, tagged_fetch_id(self.owner, fetch_id));
    }
}

/// `variations::CreateSimpleURLLoaderWithVariationsHeader`, with the signed-in
/// state that both C++ callers pass: `variations::SignedIn::kYes`. The caller
/// supplies the implementation, which adds the variations header.
pub trait VariationsSimpleUrlLoaderFactory {
    /// Creates the loader for `resource_request`, which is sent in the
    /// incognito state `is_off_the_record`. The loader is not started.
    fn create_simple_url_loader_with_variations_header(
        &self,
        task_queue: TaskQueue,
        resource_request: Box<ResourceRequest>,
        is_off_the_record: bool,
        annotation: MojomAnnotationTag,
    ) -> SimpleURLLoader;
}

/// What the payments network interfaces take from the browser.
pub struct PaymentsNetworkDeps {
    /// The sequence of the loaders. C++ takes the current sequence.
    pub task_queue: TaskQueue,
    /// `url_loader_factory`.
    pub url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    /// `identity_manager`, which must outlive the interface.
    pub identity_manager: Rc<RefCell<dyn PaymentsIdentityManager>>,
    /// `account_info_getter`, which may be absent.
    pub account_info_getter: Option<Rc<dyn AccountInfoGetter>>,
    /// The variations header that the loaders carry.
    pub variations: Rc<dyn VariationsSimpleUrlLoaderFactory>,
    /// The command line of the process, for the `--sync-url` switch and the
    /// Payments sandbox switch.
    pub command_line: CommandLine,
    /// The feature state of the process (`base::FeatureList`).
    pub features: Rc<FeatureList>,
    /// The histograms that the interface records into.
    pub histograms: Histograms,
    /// True in unit tests. `CHECK_IS_TEST()` is asserted against it.
    pub is_test: bool,
}

/// A traffic annotation tag, as the mojom struct of the network service.
pub fn annotation_tag(unique_name: &str, text: &str) -> MojomAnnotationTag {
    let tag = define_network_traffic_annotation(StringLiteralToHash::new(unique_name), text);
    // The mojom tag keeps the hash as an unsigned number of the same bits.
    MojomAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// `GetRequestUrl`: the Payments base URL resolved with `path`.
///
/// The C++ logs an error when `--sync-url` and the Payments environment do
/// not match. Logging is not ported, so the URL is the same without the log.
pub fn get_request_url(command_line: &CommandLine, path: &str) -> GURL {
    get_base_secure_url(command_line).resolve(&Url::default(), path.as_bytes())
}

/// The response handling of an HTTP 200 response. Parses `data` as JSON,
/// passes the dictionary to the request, and maps the error fields to a result.
///
/// The JSON reader rejects text that is not UTF-8, so such a body is handled
/// as a body without a dictionary, as C++ does.
pub fn rpc_result_for_ok_response(
    request: &mut dyn PaymentsRequest,
    data: &[u8],
) -> PaymentsRpcResult {
    let message = std::str::from_utf8(data)
        .ok()
        .and_then(|text| Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS));
    let mut error_code = String::new();
    let mut error_api_error_reason = String::new();
    if let Some(message) = &message {
        if let Some(dict) = message.as_dict() {
            error_code = message
                .find_path("error.code")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            error_api_error_reason = message
                .find_path("error.api_error_reason")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            request.parse_response(dict);
        }
    }

    // Virtual cards are mapped with the virtual card results. Cards from the
    // vendor (runtime retrieval) are mapped with the generic results.
    let reason = error_api_error_reason.as_str();
    if reason.eq_ignore_ascii_case("virtual_card_temporary_error") {
        PaymentsRpcResult::VcnRetrievalTryAgainFailure
    } else if reason.eq_ignore_ascii_case("virtual_card_permanent_error") {
        PaymentsRpcResult::VcnRetrievalPermanentFailure
    } else if request.is_retryable_failure(&error_code)
        || reason.eq_ignore_ascii_case("card_from_vendor_temporary_error")
    {
        PaymentsRpcResult::TryAgainFailure
    } else if !error_code.is_empty()
        || !request.is_response_complete()
        || reason.eq_ignore_ascii_case("card_from_vendor_permanent_error")
    {
        PaymentsRpcResult::PermanentFailure
    } else {
        PaymentsRpcResult::Success
    }
}

/// The `ResponseHeadersDeps` of a response head that is only read for its
/// status line. Dates, content types and the histograms are not needed for
/// the response code, so they take the empty answers.
struct StatusLineOnlyDeps;

impl ResponseHeadersDeps for StatusLineOnlyDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        mime_type.clear();
        charset.clear();
        *had_charset = false;
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// `response_code()` of the headers of a response, from the serialized
/// header block.
pub fn response_code_of_headers(raw_headers: &[u8]) -> i32 {
    HttpResponseHeaders::new(&StatusLineOnlyDeps, raw_headers).response_code()
}

/// The response code of a loader that has finished: the code of its headers,
/// or `ERR_TIMED_OUT` when it timed out without headers, or -1.
pub fn response_code_of(loader: &SimpleURLLoader) -> i32 {
    let from_headers = loader.with_response_info(|head| {
        head.and_then(|head| head.headers.as_ref())
            .map(|raw| response_code_of_headers(&raw.headers))
    });
    match from_headers {
        Some(code) => code,
        None if loader.net_error() == ERR_TIMED_OUT => ERR_TIMED_OUT,
        None => -1,
    }
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
pub fn new_request_id_string() -> String {
    components_metrics_s2::base_uuid::generate_random_v4_lowercase(
        &chromium_base::token::SystemRandom,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tagged_fetch_ids_round_trip() {
        let id = tagged_fetch_id(3, 7);
        assert_eq!(fetch_owner(id), 3);
        assert_eq!(fetch_local_id(id), 7);
        assert_eq!(id, (3u64 << 32) | 7);
    }

    #[test]
    fn local_id_is_truncated_to_the_low_bits() {
        let id = tagged_fetch_id(1, (1u64 << 32) | 5);
        assert_eq!(fetch_owner(id), 1);
        assert_eq!(fetch_local_id(id), 5);
    }

    #[test]
    fn owner_zero_leaves_the_local_id_unchanged() {
        assert_eq!(tagged_fetch_id(0, 42), 42);
    }
}
