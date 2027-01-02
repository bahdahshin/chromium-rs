// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/lens/lens_request_construction.{h,cc}`.
//!
//! Builds the headers of the Lens requests. Headers are byte strings, as in
//! C++, and are in the form `Headers`: a name followed by its value, in pairs.

use chromium_base::metrics::Histograms;
use chromium_mojom::components::variations::variations::GoogleWebVisibility;
use components_endpoint_fetcher_s1::endpoint_fetcher::EndpointResponse;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_variations_s1::variations_client::VariationsClient;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

use crate::lens_identity_delegation_helper::Headers;

/// The header that carries the developer key, `X-Developer-Key`.
pub const DEVELOPER_KEY_HEADER: &[u8] = b"X-Developer-Key";
/// The header that carries the variations, `X-Client-Data`.
pub const CLIENT_DATA_HEADER: &[u8] = b"X-Client-Data";
/// `net::HttpRequestHeaders::kAuthorization`.
pub const AUTHORIZATION_HEADER: &[u8] = b"Authorization";
/// `UMA` name of the retry with no authorization header after a 401.
pub const RETRIED_WITHOUT_AUTH_ON_401_HISTOGRAM: &str =
    "Lens.IdentityDelegation.RetriedWithoutAuthOn401";

/// `lens::LensIdentityDelegationRetryRequestType`. Its values are persisted to
/// logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensIdentityDelegationRetryRequestType {
    ComposeboxClusterInfo = 0,
    ComposeboxFetchRequest = 1,
    OverlayClusterInfo = 2,
    OverlayFetchRequest = 3,
}

impl LensIdentityDelegationRetryRequestType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::OverlayFetchRequest;
}

/// `CreateOAuthHeader()`: the developer key and the bearer token, when the
/// error state is `NONE`. Otherwise no headers.
///
/// `oauth2_chrome_client_id` is `GaiaUrls::oauth2_chrome_client_id()`, given by
/// the caller.
pub fn create_oauth_header(
    error: &GoogleServiceAuthError,
    access_token_info: &AccessTokenInfo,
    oauth2_chrome_client_id: &str,
) -> Headers {
    let mut headers = Headers::new();
    if error.state() == State::None {
        headers.push(DEVELOPER_KEY_HEADER.to_vec());
        headers.push(oauth2_chrome_client_id.as_bytes().to_vec());
        headers.push(AUTHORIZATION_HEADER.to_vec());
        headers.push(format!("Bearer {}", access_token_info.token).into_bytes());
    }
    headers
}

/// `CreateVariationsHeaders()` found no first-party entry in the variations
/// headers map. The C++ `std::map::at()` fails here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingFirstPartyVariationsHeader;

/// `CreateVariationsHeaders()`: the `X-Client-Data` header with the first-party
/// variations, unless the client is off the record or has no variations
/// headers. In that case the result is empty.
pub fn create_variations_headers(
    variations_client: &dyn VariationsClient,
) -> Result<Headers, MissingFirstPartyVariationsHeader> {
    let mut headers = Headers::new();
    let variations = variations_client.get_variations_headers();
    let Some(variations) = variations else {
        return Ok(headers);
    };
    if variations_client.is_off_the_record() {
        return Ok(headers);
    }
    // The endpoint is always a Google property.
    let first_party = variations
        .headers_map
        .get(&GoogleWebVisibility::FIRST_PARTY)
        .ok_or(MissingFirstPartyVariationsHeader)?;
    headers.push(CLIENT_DATA_HEADER.to_vec());
    headers.push(first_party.as_bytes().to_vec());
    Ok(headers)
}

/// `StripAuthorizationHeader()`: removes every `Authorization` header and its
/// value. The name is compared ignoring ASCII case. Returns whether a header
/// was removed. A name at the end without its value is kept.
pub fn strip_authorization_header(headers: &mut Headers) -> bool {
    let mut removed = false;
    let mut i = 0;
    while i + 1 < headers.len() {
        let is_authorization = headers
            .get(i)
            .is_some_and(|name| name.eq_ignore_ascii_case(AUTHORIZATION_HEADER));
        if is_authorization {
            headers.drain(i..i + 2);
            removed = true;
        } else {
            i += 2;
        }
    }
    removed
}

/// `ShouldRetryRequestWithoutAuthOn401()`.
///
/// `use_identity_delegation` is the value of the feature
/// `UseIdentityDelegationForLensComposeboxRequests`, given by the caller. If it
/// is set, the response is a 401, and the `Authorization` header was removed,
/// the retry is recorded and `true` is returned.
pub fn should_retry_request_without_auth_on_401(
    response: Option<&EndpointResponse>,
    use_identity_delegation: bool,
    headers: &mut Headers,
    request_type: LensIdentityDelegationRetryRequestType,
    metrics: &Histograms,
) -> bool {
    if use_identity_delegation
        && response.is_some_and(|response| response.http_status_code == HTTP_UNAUTHORIZED)
        && strip_authorization_header(headers)
    {
        metrics.record(RETRIED_WITHOUT_AUTH_ON_401_HISTOGRAM, request_type as i64);
        return true;
    }
    false
}

/// `google_apis::ApiErrorCode::HTTP_UNAUTHORIZED`.
const HTTP_UNAUTHORIZED: i32 = 401;
