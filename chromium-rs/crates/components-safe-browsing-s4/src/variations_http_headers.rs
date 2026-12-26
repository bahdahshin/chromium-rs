// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/net/variations_http_headers.{h,cc}`, for Linux
//! and ChromeOS.
//!
//! The `X-Client-Data` header carries the variation IDs of a request. It is added
//! only to HTTPS requests to Google-owned domains from non-incognito profiles.
//!
//! C++ reads the Google domain rules, the feature flags and the variation IDs
//! from globals, and records histograms with `base::UmaHistogram*`. Here they
//! come from a [`VariationsEnv`], which the caller builds. The histograms are
//! recorded into its [`Histograms`].
//!
//! The mojom types of `variations.mojom` and the `VariationsIdsProvider` class
//! are not in any crate. [`VariationsHeaders`] and [`GoogleWebVisibility`] are
//! their plain counterparts, and [`VariationsIdsProvider`] is a trait.

use std::collections::BTreeMap;

use chromium_base::metrics::Histograms;
use components_regional_capabilities_s1::google_util::{
    is_google_associated_domain_url, GoogleEnv,
};
use net_base_s4::isolation_info::IsolationInfo;
use net_url_request_s1::url_request::URLRequest;
use services_network_s6::resource_request::ResourceRequest;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// The name of the header for variations information. Before M33 it was named
/// `X-Chrome-Variations`.
pub const CLIENT_DATA_HEADER: &str = "X-Client-Data";

/// The histogram of the request context category.
const REQUEST_CONTEXT_CATEGORY_HISTOGRAM: &str = "Variations.Headers.RequestContextCategory";

/// The histogram of the owner of a domain.
const DOMAIN_OWNER_HISTOGRAM: &str = "Variations.Headers.DomainOwner";

/// `Owner`: the owner of the domain of a subresource request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    /// The owner is unknown, as the renderer reports it.
    UnknownFromRenderer = 0,
    /// The owner is unknown.
    Unknown = 1,
    /// The domain is not owned by Google.
    NotGoogle = 2,
    /// The domain is owned by Google.
    Google = 3,
}

impl Owner {
    /// `Owner::kMaxValue`: the largest value, which the histogram of the owner
    /// uses as its boundary.
    pub const MAX_VALUE: Owner = Owner::Google;
}

/// `InIncognito`: whether the profile is incognito.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InIncognito {
    /// Not incognito.
    No,
    /// Incognito.
    Yes,
}

/// `InIncognitoFromBool`.
pub fn in_incognito_from_bool(is_incognito: bool) -> InIncognito {
    if is_incognito {
        InIncognito::Yes
    } else {
        InIncognito::No
    }
}

/// `SignedIn`: whether the user is signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignedIn {
    /// Not signed in.
    No,
    /// Signed in.
    Yes,
}

/// `SignedIn::kUnknown`. It is treated as [`SignedIn::No`], so
/// `GOOGLE_WEB_PROPERTIES_SIGNED_IN` IDs are left out when the state is not
/// known.
pub const SIGNED_IN_UNKNOWN: SignedIn = SignedIn::No;

/// `variations::mojom::GoogleWebVisibility`: which requests a variation ID is
/// for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GoogleWebVisibility {
    /// Requests from any context.
    Any,
    /// Requests from a first-party context.
    FirstParty,
}

/// `variations::mojom::VariationsHeaders`: the header value for each visibility.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VariationsHeaders {
    /// The header value for each visibility. Every visibility must be present.
    pub headers_map: BTreeMap<GoogleWebVisibility, String>,
}

/// `VariationsIdsProvider`: the variation IDs of the browser process.
pub trait VariationsIdsProvider {
    /// `GetClientDataHeaders(signed_in)`: the headers for the signed-in state,
    /// or `None` when there are none.
    fn get_client_data_headers(&self, signed_in: bool) -> Option<VariationsHeaders>;
}

/// The environment of the variations header functions.
pub struct VariationsEnv<'a> {
    /// The Google domain rules, feature flags and command line.
    pub google: GoogleEnv<'a>,
    /// Where the histograms are recorded.
    pub histograms: &'a Histograms,
    /// The variation IDs of the browser process.
    pub ids_provider: &'a dyn VariationsIdsProvider,
}

/// `URLValidationResult`: whether a URL should get the variations header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UrlValidationResult {
    /// Not a valid URL.
    NotValidInvalidUrl = 0,
    /// Not a Google domain.
    NotValidNotGoogleDomain = 2,
    /// The header is appended.
    ShouldAppend = 3,
    /// Neither HTTP nor HTTPS.
    NotValidNeitherHttpHttps = 4,
    /// A Google domain, but not HTTPS.
    NotValidIsGoogleNotHttps = 5,
}

/// `RequestContextCategory`: the context of a request, for a histogram. The
/// values are persisted, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RequestContextCategory {
    // First-party contexts.
    BrowserInitiated = 0,
    InternalChromePageInitiated = 1,
    GooglePageInitiated = 2,
    GoogleSubFrameOnGooglePageInitiated = 3,
    // Third-party contexts.
    NonGooglePageInitiated = 4,
    // 5 is deprecated: the DomainOwner histogram has more detail.
    NoIsolationInfo = 6,
    GoogleSubFrameOnNonGooglePageInitiated = 7,
    // 8 is deprecated: it is covered by NonGooglePageInitiated.
}

impl RequestContextCategory {
    /// `RequestContextCategory::kMaxValue`: the largest value, which the
    /// histogram uses as its boundary.
    const MAX_VALUE: RequestContextCategory =
        RequestContextCategory::GoogleSubFrameOnNonGooglePageInitiated;
}

fn log_request_context_histogram(env: &VariationsEnv<'_>, result: RequestContextCategory) {
    // The C++ histogram helper checks the sample against kMaxValue.
    debug_assert!(result as i64 <= RequestContextCategory::MAX_VALUE as i64);
    env.histograms
        .record(REQUEST_CONTEXT_CATEGORY_HISTOGRAM, result as i64);
}

/// `GetUrlValidationResult`: whether `url` is an HTTPS URL on a Google-associated
/// domain.
fn get_url_validation_result(env: &VariationsEnv<'_>, url: &GURL) -> UrlValidationResult {
    if !url.is_valid() {
        return UrlValidationResult::NotValidInvalidUrl;
    }
    if !url.scheme_is_http_or_https() {
        return UrlValidationResult::NotValidNeitherHttpHttps;
    }
    if !is_google_associated_domain_url(&env.google, url) {
        return UrlValidationResult::NotValidNotGoogleDomain;
    }
    // HTTPS is checked after the domain, to count how many Google domains the
    // change to HTTPS-only rejects.
    if !url.scheme_is(b"https") {
        return UrlValidationResult::NotValidIsGoogleNotHttps;
    }
    UrlValidationResult::ShouldAppend
}

/// `GetHeaderValue`: the header value for `is_first_party_context`, or `None`
/// when there is none to add.
///
/// # Panics
///
/// Panics if the visibility is missing from `headers_map`, as the C++
/// `flat_map::at` does.
fn get_header_value(
    variations_headers: Option<&VariationsHeaders>,
    is_first_party_context: bool,
) -> Option<String> {
    let headers = variations_headers?;
    let visibility = if is_first_party_context {
        GoogleWebVisibility::FirstParty
    } else {
        GoogleWebVisibility::Any
    };
    let header = match headers.headers_map.get(&visibility) {
        Some(header) => header,
        None => panic!("headers_map has no entry for {visibility:?}"),
    };
    if header.is_empty() {
        // For the X-Client-Data header, only non-empty variation IDs are sent.
        return None;
    }
    Some(header.clone())
}

/// `IsFirstPartyContextImpl`: whether the request comes from a Google web
/// property.
fn is_first_party_context_impl(
    env: &VariationsEnv<'_>,
    request_initiator: Option<&Origin>,
    is_outermost_main_frame: bool,
    isolation_info: Option<&IsolationInfo>,
    owner: Owner,
) -> bool {
    let Some(request_initiator) = request_initiator else {
        // No initiator means the browser made the request, for instance to
        // Autofill when a form is detected.
        log_request_context_histogram(env, RequestContextCategory::BrowserInitiated);
        return true;
    };
    let request_initiator_url = request_initiator.get_url(&Url::default());
    if request_initiator_url.scheme_is(b"chrome-search")
        || request_initiator_url.scheme_is(b"chrome")
    {
        // An internal page, such as the App Launcher resources of the new tab
        // page.
        log_request_context_histogram(env, RequestContextCategory::InternalChromePageInitiated);
        return true;
    }
    if get_url_validation_result(env, &request_initiator_url) != UrlValidationResult::ShouldAppend {
        // A page that is not Google-associated.
        log_request_context_histogram(env, RequestContextCategory::NonGooglePageInitiated);
        return false;
    }
    if is_outermost_main_frame {
        // A Google-associated page, not a subframe.
        log_request_context_histogram(env, RequestContextCategory::GooglePageInitiated);
        return true;
    }
    // A subframe, or an embedded main frame such as a fenced frame. The request
    // context needs the top-level page, from the isolation info when it is there.
    // For subresource requests without it, the owner decides.
    if let Some(isolation_info) = isolation_info {
        if isolation_info.is_empty() {
            log_request_context_histogram(env, RequestContextCategory::NoIsolationInfo);
            // Without isolation info, the request cannot be known as first-party.
            return false;
        }
        let top_is_google = isolation_info.top_frame_origin().is_some_and(|top| {
            get_url_validation_result(env, &top.get_url(&Url::default()))
                == UrlValidationResult::ShouldAppend
        });
        if top_is_google {
            // A Google-associated subframe on a Google-associated page.
            log_request_context_histogram(
                env,
                RequestContextCategory::GoogleSubFrameOnGooglePageInitiated,
            );
            return true;
        }
        // A Google-associated subframe on a page that is not Google-associated.
        log_request_context_histogram(
            env,
            RequestContextCategory::GoogleSubFrameOnNonGooglePageInitiated,
        );
        return false;
    }
    // The C++ histogram helper checks the sample against kMaxValue.
    debug_assert!(owner <= Owner::MAX_VALUE);
    env.histograms.record(DOMAIN_OWNER_HISTOGRAM, owner as i64);
    if owner == Owner::Google {
        log_request_context_histogram(
            env,
            RequestContextCategory::GoogleSubFrameOnGooglePageInitiated,
        );
        return true;
    }
    log_request_context_histogram(
        env,
        RequestContextCategory::GoogleSubFrameOnNonGooglePageInitiated,
    );
    false
}

/// `IsFirstPartyContext(owner, resource_request)`: whether the request comes
/// from a Google web property. `owner` is used for subframe-initiated
/// subresource requests from the renderer, which have no trusted params.
pub fn is_first_party_context(
    env: &VariationsEnv<'_>,
    owner: Owner,
    resource_request: &ResourceRequest,
) -> bool {
    if resource_request.isolated_world_origin.is_some() {
        // A request from an isolated world, such as a content script, is not a
        // first-party Google context, even on a Google page.
        log_request_context_histogram(env, RequestContextCategory::NonGooglePageInitiated);
        return false;
    }
    let isolation_info = resource_request
        .trusted_params
        .as_ref()
        .map(|params| &params.isolation_info);
    is_first_party_context_impl(
        env,
        resource_request.request_initiator.as_ref(),
        resource_request.is_outermost_main_frame,
        isolation_info,
        owner,
    )
}

/// `IsFirstPartyContext(const net::URLRequest*)`: whether the request comes from
/// a Google web property.
pub fn is_first_party_context_for_url_request(
    env: &VariationsEnv<'_>,
    request: &URLRequest,
) -> bool {
    let initiator = request.initiator();
    is_first_party_context_impl(
        env,
        initiator,
        initiator.is_none(),
        Some(request.isolation_info()),
        Owner::Unknown,
    )
}

/// `GetVariationsHeaderValueToAppend`: the header value for a request to `url`,
/// or `None` when no header is appended.
pub fn get_variations_header_value_to_append(
    env: &VariationsEnv<'_>,
    url: &GURL,
    incognito: InIncognito,
    signed_in: SignedIn,
    is_first_party_context: bool,
) -> Option<String> {
    if !should_append_variations_header(env, url, incognito) {
        return None;
    }
    // Only code in the browser process can read the variation IDs.
    let headers = env
        .ids_provider
        .get_client_data_headers(signed_in == SignedIn::Yes);
    get_header_value(headers.as_ref(), is_first_party_context)
}

/// `AppendVariationsHeader(url, incognito, signed_in, ResourceRequest*)`.
/// Returns whether the header was appended.
pub fn append_variations_header(
    env: &VariationsEnv<'_>,
    url: &GURL,
    incognito: InIncognito,
    signed_in: SignedIn,
    request: &mut ResourceRequest,
) -> bool {
    // The owner is `Unknown` here, since the renderer's owner is not known in
    // the browser process.
    let is_first_party = is_first_party_context(env, Owner::Unknown, request);
    if let Some(header) =
        get_variations_header_value_to_append(env, url, incognito, signed_in, is_first_party)
    {
        request
            .cors_exempt_headers
            .set_header_if_missing(CLIENT_DATA_HEADER.as_bytes(), header.as_bytes());
        return true;
    }
    false
}

/// `AppendVariationsHeader(url, incognito, signed_in, net::URLRequest*)`.
/// Returns whether the header was appended.
pub fn append_variations_header_for_url_request(
    env: &VariationsEnv<'_>,
    url: &GURL,
    incognito: InIncognito,
    signed_in: SignedIn,
    request: &mut URLRequest,
) -> bool {
    let is_first_party = is_first_party_context_for_url_request(env, request);
    if let Some(header) =
        get_variations_header_value_to_append(env, url, incognito, signed_in, is_first_party)
    {
        if !request
            .extra_request_headers()
            .has_header(CLIENT_DATA_HEADER.as_bytes())
        {
            request.set_extra_request_header_by_name(
                CLIENT_DATA_HEADER.as_bytes(),
                header.as_bytes(),
                true,
            );
        }
        return true;
    }
    false
}

/// `AppendVariationsHeaderWithCustomValue(url, incognito, headers, owner,
/// ResourceRequest*)`. Returns whether the header was appended.
pub fn append_variations_header_with_custom_value(
    env: &VariationsEnv<'_>,
    url: &GURL,
    incognito: InIncognito,
    variations_headers: Option<&VariationsHeaders>,
    owner: Owner,
    request: &mut ResourceRequest,
) -> bool {
    if variations_headers.is_some() && should_append_variations_header(env, url, incognito) {
        let is_first_party = is_first_party_context(env, owner, request);
        if let Some(header_value) = get_header_value(variations_headers, is_first_party) {
            request
                .cors_exempt_headers
                .set_header_if_missing(CLIENT_DATA_HEADER.as_bytes(), header_value.as_bytes());
            return true;
        }
    }
    false
}

/// `AppendVariationsHeaderWithCustomValue(url, incognito, headers, URLRequest*)`.
/// Returns whether the header was appended.
pub fn append_variations_header_with_custom_value_for_url_request(
    env: &VariationsEnv<'_>,
    url: &GURL,
    incognito: InIncognito,
    variations_headers: Option<&VariationsHeaders>,
    request: &mut URLRequest,
) -> bool {
    if variations_headers.is_some() && should_append_variations_header(env, url, incognito) {
        let is_first_party = is_first_party_context_for_url_request(env, request);
        if let Some(header_value) = get_header_value(variations_headers, is_first_party) {
            if !request
                .extra_request_headers()
                .has_header(CLIENT_DATA_HEADER.as_bytes())
            {
                request.set_extra_request_header_by_name(
                    CLIENT_DATA_HEADER.as_bytes(),
                    header_value.as_bytes(),
                    true,
                );
            }
            return true;
        }
    }
    false
}

/// `ShouldAppendVariationsHeader`: whether a request to `url` should get the
/// header.
///
/// The header goes only to Google-owned domains that can evaluate experiments,
/// such as hosts with the standard suffix of `*.doubleclick.net`, and only from
/// non-incognito profiles.
pub fn should_append_variations_header(
    env: &VariationsEnv<'_>,
    url: &GURL,
    incognito: InIncognito,
) -> bool {
    incognito == InIncognito::No
        && get_url_validation_result(env, url) == UrlValidationResult::ShouldAppend
}

/// `RemoveVariationsHeaderIfNeeded`: adds the header name to
/// `to_be_removed_headers` when a redirect to `new_url` should not get it.
///
/// `new_url` is the redirect's new URL, `redirect_info.new_url`. The C++ response
/// head is not read, so it is not a parameter.
pub fn remove_variations_header_if_needed(
    env: &VariationsEnv<'_>,
    new_url: &GURL,
    incognito: InIncognito,
    to_be_removed_headers: &mut Vec<String>,
) {
    if !should_append_variations_header(env, new_url, incognito) {
        to_be_removed_headers.push(CLIENT_DATA_HEADER.to_string());
    }
}

/// `HasVariationsHeader`: whether the request has the header.
pub fn has_variations_header(request: &ResourceRequest) -> bool {
    request
        .cors_exempt_headers
        .has_header(CLIENT_DATA_HEADER.as_bytes())
}

/// `GetVariationsHeader(request, out)`: stores the header value in `out` and
/// returns true when the request has the header. `out` is unchanged otherwise.
pub fn get_variations_header(request: &ResourceRequest, out: &mut Vec<u8>) -> bool {
    match request
        .cors_exempt_headers
        .get_header(CLIENT_DATA_HEADER.as_bytes())
    {
        Some(value) => {
            *out = value;
            true
        }
        None => false,
    }
}

/// `UpdateCorsExemptHeaderForVariations`: adds the header to the CORS-exempt
/// header list of the network context parameters. `cors_exempt_header_list` is
/// that list.
pub fn update_cors_exempt_header_for_variations(cors_exempt_header_list: &mut Vec<String>) {
    cors_exempt_header_list.push(CLIENT_DATA_HEADER.to_string());
}
