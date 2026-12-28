// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cross_origin_resource_policy.{h,cc}`.
//!
//! `CrossOriginResourcePolicy` runs the Cross-Origin-Resource-Policy check
//! (https://fetch.spec.whatwg.org/#cross-origin-resource-policy-header), with
//! the COEP and Document-Isolation-Policy upgrades and their violation reports.
//!
//! Differences from the C++:
//! - The C++ static methods are associated functions of the unit struct
//!   [`CrossOriginResourcePolicy`]. The C++ `kHeaderName` is [`HEADER_NAME`].
//! - Functions that use URLs take `deps: &D`, where `D` is [`CorpDeps`]. The
//!   deps give the URL parser (`UrlFunctions`) and the public suffix list. The
//!   C++ uses the built-in suffix list, which is not in any slice, so the caller
//!   supplies it.
//! - The C++ `HttpResponseHeaders` of a `URLResponseHead` is parsed from the
//!   raw header block with [`ParseHeaderDeps`]. Only the normalized
//!   `Cross-Origin-Resource-Policy` value is read from it, so the date and
//!   content-type helpers of that parser are not used here.
//! - Header values and names are `Vec<u8>`, as C++ `std::string`s are.
//! - The C++ `coep_reporter` and `dip_reporter` are nullable pointers, here
//!   `Option<&dyn ...Reporter>`.
//! - The C++ `DocumentIsolationPolicy()` default is built with the `kNone`
//!   values, since the Rust struct has no `Default`.

use net_base_s1::registry_controlled_domain::{
    same_domain_or_host_for_origins, PrivateRegistryFilter, SuffixSet,
};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::blocked_by_response_reason::BlockedByResponseReason;
use chromium_mojom::services::network::public::mojom::cross_origin_embedder_policy::{
    CrossOriginEmbedderPolicyReporter, CrossOriginEmbedderPolicyValue,
};
use chromium_mojom::services::network::public::mojom::document_isolation_policy::{
    DocumentIsolationPolicyReporter, DocumentIsolationPolicyValue,
};
use chromium_mojom::services::network::public::mojom::fetch_api::{
    RequestDestination, RequestMode,
};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use services_network_s3::cross_origin_embedder_policy::CrossOriginEmbedderPolicy;
use services_network_s6::document_isolation_policy::DocumentIsolationPolicy;

/// The header name, `kHeaderName`.
pub const HEADER_NAME: &str = "Cross-Origin-Resource-Policy";

/// The functions of the URL and registry code that the CORP check calls.
pub trait CorpDeps: UrlFunctions {
    /// The public suffix list, the `graph` of the registry lookups.
    fn suffix_set(&self) -> &dyn SuffixSet;
}

/// Parses the raw header block of a response. The only read from it is the
/// normalized `Cross-Origin-Resource-Policy` value. The date, content-type and
/// histogram helpers return empty results, since the CORP check does not use
/// them.
struct ParseHeaderDeps;

impl ResponseHeadersDeps for ParseHeaderDeps {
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

    /// The UMA histogram is not recorded here.
    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// Mirrors `CrossOriginResourcePolicy::ParsedHeader`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParsedHeader {
    NoHeader,
    SameOrigin,
    SameSite,
    CrossOrigin,
    ParsingError,
}

/// `ParseHeaderByString`. `None` is no header.
fn parse_header_by_string(header_value: Option<&[u8]>) -> ParsedHeader {
    let Some(value) = header_value else {
        return ParsedHeader::NoHeader;
    };
    if value == b"same-origin" {
        ParsedHeader::SameOrigin
    } else if value == b"same-site" {
        ParsedHeader::SameSite
    } else if value == b"cross-origin" {
        ParsedHeader::CrossOrigin
    } else {
        // Specific origins are not parsed yet. The C++ has a note on this.
        ParsedHeader::ParsingError
    }
}

/// `ParseHeaderByHttpResponseHeaders`. `headers` is the raw header block of
/// the response, or `None` when the response has no headers.
fn parse_header_by_http_response_headers(headers: Option<&[u8]>) -> ParsedHeader {
    let Some(raw) = headers else {
        return ParsedHeader::NoHeader;
    };
    let parsed = HttpResponseHeaders::new(&ParseHeaderDeps, raw);
    let header_value = parsed.get_normalized_header(HEADER_NAME.as_bytes());
    parse_header_by_string(header_value.as_deref())
}

/// `ShouldAllowSameSite`.
fn should_allow_same_site<D: CorpDeps>(
    deps: &D,
    initiator: &Origin,
    target_origin: &Origin,
) -> bool {
    // Different sites might be served from the same IP address. They are still
    // different sites, and exact same-origin IP requests are allowed earlier.
    if initiator.get_url(deps).host_is_ip_address(deps)
        || target_origin.get_url(deps).host_is_ip_address(deps)
    {
        return false;
    }
    // Step 5 of the fetch spec: the origins must be schemelessly same-site.
    if !same_domain_or_host_for_origins(
        deps,
        deps.suffix_set(),
        initiator,
        target_origin,
        PrivateRegistryFilter::IncludePrivateRegistries,
    ) {
        return false;
    }
    // Step 5 also needs the initiator to be https, or the target not to be.
    initiator.scheme() == b"https" || target_origin.scheme() != b"https"
}

/// `IsBlockedInternal`: the check of the fetch spec, for one COEP value and one
/// DIP value.
#[allow(clippy::too_many_arguments)]
fn is_blocked_internal<D: CorpDeps>(
    deps: &D,
    policy: ParsedHeader,
    request_url: &GURL,
    request_initiator: Option<&Origin>,
    request_mode: RequestMode,
    request_include_credentials: bool,
    embedder_policy: CrossOriginEmbedderPolicyValue,
    document_isolation_policy: DocumentIsolationPolicyValue,
) -> Option<BlockedByResponseReason> {
    // Browser-initiated requests are not subject to Cross-Origin-Resource-Policy.
    let initiator = request_initiator?;

    let require_corp_due_to_coep = match embedder_policy {
        CrossOriginEmbedderPolicyValue::kNone => false,
        CrossOriginEmbedderPolicyValue::kCredentialless => {
            request_mode == RequestMode::kNavigate || request_include_credentials
        }
        CrossOriginEmbedderPolicyValue::kRequireCorp => true,
    };

    let require_corp_due_to_dip = match document_isolation_policy {
        DocumentIsolationPolicyValue::kNone => false,
        DocumentIsolationPolicyValue::kIsolateAndCredentialless => {
            request_mode == RequestMode::kNavigate || request_include_credentials
        }
        DocumentIsolationPolicyValue::kIsolateAndRequireCorp => true,
    };

    // COEP https://mikewest.github.io/corpp/#corp-check
    let mut policy = policy;
    let mut upgrade_to_same_origin_due_to_coep = false;
    let mut upgrade_to_same_origin_due_to_dip = false;
    if (policy == ParsedHeader::NoHeader || policy == ParsedHeader::ParsingError)
        && (require_corp_due_to_coep || require_corp_due_to_dip)
    {
        policy = ParsedHeader::SameOrigin;
        upgrade_to_same_origin_due_to_coep = require_corp_due_to_coep;
        upgrade_to_same_origin_due_to_dip = require_corp_due_to_dip;
    }

    if policy == ParsedHeader::NoHeader
        || policy == ParsedHeader::ParsingError
        || policy == ParsedHeader::CrossOrigin
    {
        // Only steps 4 and 6 block, and they need same-origin or same-site.
        // Step 7 allows the response.
        return None;
    }

    // Step 2: same origin is allowed.
    let target_origin = Origin::create(deps, request_url);
    if *initiator == target_origin {
        return None;
    }

    // Step 4: `same-origin` blocks.
    if policy == ParsedHeader::SameOrigin {
        return Some(match (upgrade_to_same_origin_due_to_coep, upgrade_to_same_origin_due_to_dip) {
            (true, true) => {
                BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByCoepAndDip
            }
            (true, false) => {
                BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByCoep
            }
            (false, true) => {
                BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByDip
            }
            (false, false) => BlockedByResponseReason::kCorpNotSameOrigin,
        });
    }

    // Step 5: same-site origins are allowed.
    if should_allow_same_site(deps, initiator, &target_origin) {
        return None;
    }

    // Step 6: `same-site` blocks. The policy is `SameSite` here, since the other
    // values returned above.
    debug_assert_eq!(policy, ParsedHeader::SameSite);
    Some(BlockedByResponseReason::kCorpNotSameSite)
}

/// Converts a URL for a violation report. The C++ `GURL` is ASCII after
/// canonicalization, so the lossy conversion does not change it.
fn to_mojom_url(url: &GURL) -> MojomUrl {
    MojomUrl {
        url: String::from_utf8_lossy(url.spec()).into_owned(),
    }
}

/// `IsBlockedInternalWithReporting`: runs the check for the report-only values
/// first, then for the enforced values, and queues the violation reports.
#[allow(clippy::too_many_arguments)]
fn is_blocked_internal_with_reporting<D: CorpDeps>(
    deps: &D,
    policy: ParsedHeader,
    request_url: &GURL,
    original_url: &GURL,
    request_initiator: Option<&Origin>,
    request_mode: RequestMode,
    request_destination: RequestDestination,
    request_include_credentials: bool,
    embedder_policy: &CrossOriginEmbedderPolicy,
    coep_reporter: Option<&dyn CrossOriginEmbedderPolicyReporter>,
    document_isolation_policy: &DocumentIsolationPolicy,
    dip_reporter: Option<&dyn DocumentIsolationPolicyReporter>,
) -> Option<BlockedByResponseReason> {
    let blocked_due_to_coep =
        BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByCoep;
    let blocked_due_to_dip =
        BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByDip;
    let blocked_due_to_coep_and_dip =
        BlockedByResponseReason::kCorpNotSameOriginAfterDefaultedToSameOriginByCoepAndDip;

    // First, check whether the report-only COEP or DIP would block the request.
    let report_only_result = is_blocked_internal(
        deps,
        policy,
        request_url,
        request_initiator,
        request_mode,
        request_include_credentials,
        embedder_policy.report_only_value,
        document_isolation_policy.report_only_value,
    );
    let report_only_coep_violation = report_only_result == Some(blocked_due_to_coep)
        || report_only_result == Some(blocked_due_to_coep_and_dip)
        || (report_only_result.is_some()
            && request_mode == RequestMode::kNavigate
            && embedder_policy.report_only_value != CrossOriginEmbedderPolicyValue::kNone);
    if report_only_coep_violation {
        if let Some(reporter) = coep_reporter {
            reporter.queue_corp_violation_report(
                to_mojom_url(original_url),
                request_destination,
                true,
            );
        }
    }
    let report_only_dip_violation = report_only_result == Some(blocked_due_to_dip)
        || report_only_result == Some(blocked_due_to_coep_and_dip);
    if report_only_dip_violation {
        if let Some(reporter) = dip_reporter {
            reporter.queue_corp_violation_report(
                to_mojom_url(original_url),
                request_destination,
                true,
            );
        }
    }

    if request_mode == RequestMode::kNavigate
        && embedder_policy.value == CrossOriginEmbedderPolicyValue::kNone
    {
        return None;
    }

    let result = is_blocked_internal(
        deps,
        policy,
        request_url,
        request_initiator,
        request_mode,
        request_include_credentials,
        embedder_policy.value,
        document_isolation_policy.value,
    );
    let coep_violation = result == Some(blocked_due_to_coep)
        || result == Some(blocked_due_to_coep_and_dip)
        || (result.is_some() && request_mode == RequestMode::kNavigate);
    if coep_violation {
        if let Some(reporter) = coep_reporter {
            reporter.queue_corp_violation_report(
                to_mojom_url(original_url),
                request_destination,
                false,
            );
        }
    }
    let dip_violation =
        result == Some(blocked_due_to_dip) || result == Some(blocked_due_to_coep_and_dip);
    if dip_violation {
        if let Some(reporter) = dip_reporter {
            reporter.queue_corp_violation_report(
                to_mojom_url(original_url),
                request_destination,
                false,
            );
        }
    }
    result
}

/// The Cross-Origin-Resource-Policy check. The C++ class has only static
/// methods, so this is a unit struct with associated functions.
pub struct CrossOriginResourcePolicy;

impl CrossOriginResourcePolicy {
    /// The CORP check. This returns `None` (allowed) when `request_mode` is not
    /// `NoCors`. For `NoCors` fetches, it checks the `Cross-Origin-Resource-Policy`
    /// header of `response`.
    ///
    /// The caller must make sure that `request_initiator` cannot be spoofed by a
    /// compromised renderer.
    #[allow(clippy::too_many_arguments)]
    pub fn is_blocked<D: CorpDeps>(
        deps: &D,
        request_url: &GURL,
        original_url: &GURL,
        request_initiator: Option<&Origin>,
        response: &URLResponseHead,
        request_mode: RequestMode,
        request_destination: RequestDestination,
        embedder_policy: &CrossOriginEmbedderPolicy,
        coep_reporter: Option<&dyn CrossOriginEmbedderPolicyReporter>,
        document_isolation_policy: &DocumentIsolationPolicy,
        dip_reporter: Option<&dyn DocumentIsolationPolicyReporter>,
    ) -> Option<BlockedByResponseReason> {
        // Step 1: only `no-cors` requests are checked.
        if request_mode != RequestMode::kNoCors {
            return None;
        }
        // Steps 2 and 3 are swapped here, as in the C++: the header is parsed
        // first, so that a response without one returns early.
        let raw_headers = response.headers.as_ref().map(|h| h.headers.as_slice());
        let policy = parse_header_by_http_response_headers(raw_headers);
        is_blocked_internal_with_reporting(
            deps,
            policy,
            request_url,
            original_url,
            request_initiator,
            request_mode,
            request_destination,
            response.request_include_credentials,
            embedder_policy,
            coep_reporter,
            document_isolation_policy,
            dip_reporter,
        )
    }

    /// Same as [`CrossOriginResourcePolicy::is_blocked`], but takes the raw
    /// value of the `Cross-Origin-Resource-Policy` header. `None` is no header.
    #[allow(clippy::too_many_arguments)]
    pub fn is_blocked_by_header_value<D: CorpDeps>(
        deps: &D,
        request_url: &GURL,
        original_url: &GURL,
        request_initiator: Option<&Origin>,
        corp_header_value: Option<&[u8]>,
        request_mode: RequestMode,
        request_destination: RequestDestination,
        request_include_credentials: bool,
        embedder_policy: &CrossOriginEmbedderPolicy,
        coep_reporter: Option<&dyn CrossOriginEmbedderPolicyReporter>,
        document_isolation_policy: &DocumentIsolationPolicy,
        dip_reporter: Option<&dyn DocumentIsolationPolicyReporter>,
    ) -> Option<BlockedByResponseReason> {
        if request_mode != RequestMode::kNoCors {
            return None;
        }
        let policy = parse_header_by_string(corp_header_value);
        is_blocked_internal_with_reporting(
            deps,
            policy,
            request_url,
            original_url,
            request_initiator,
            request_mode,
            request_destination,
            request_include_credentials,
            embedder_policy,
            coep_reporter,
            document_isolation_policy,
            dip_reporter,
        )
    }

    /// The CORP check for navigation requests. The navigation algorithm calls
    /// this. The DIP is not checked on navigations, so the default DIP and no
    /// DIP reporter are used.
    #[allow(clippy::too_many_arguments)]
    pub fn is_navigation_blocked<D: CorpDeps>(
        deps: &D,
        request_url: &GURL,
        original_url: &GURL,
        request_initiator: Option<&Origin>,
        response: &URLResponseHead,
        request_destination: RequestDestination,
        embedder_policy: &CrossOriginEmbedderPolicy,
        coep_reporter: Option<&dyn CrossOriginEmbedderPolicyReporter>,
    ) -> Option<BlockedByResponseReason> {
        let raw_headers = response.headers.as_ref().map(|h| h.headers.as_slice());
        let policy = parse_header_by_http_response_headers(raw_headers);
        let default_dip = DocumentIsolationPolicy {
            value: DocumentIsolationPolicyValue::kNone,
            reporting_endpoint: None,
            report_only_value: DocumentIsolationPolicyValue::kNone,
            report_only_reporting_endpoint: None,
        };
        is_blocked_internal_with_reporting(
            deps,
            policy,
            request_url,
            original_url,
            request_initiator,
            RequestMode::kNavigate,
            request_destination,
            response.request_include_credentials,
            embedder_policy,
            coep_reporter,
            &default_dip,
            None,
        )
    }

    /// `ParseHeaderForTesting`: the header parsed from a raw header block.
    pub fn parse_header_for_testing(headers: Option<&[u8]>) -> ParsedHeader {
        parse_header_by_http_response_headers(headers)
    }

    /// `ShouldAllowSameSiteForTesting`.
    pub fn should_allow_same_site_for_testing<D: CorpDeps>(
        deps: &D,
        initiator: &Origin,
        target_origin: &Origin,
    ) -> bool {
        should_allow_same_site(deps, initiator, target_origin)
    }
}

#[cfg(test)]
mod tests;
