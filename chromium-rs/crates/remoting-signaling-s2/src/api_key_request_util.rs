// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/common/api_key_request_util.h` and
//! `google_apis/common/api_key_request_util.cc`.
//!
//! The C++ `AddDefaultAPIKeyToRequest(request, channel)` reads the key of the
//! channel from the process-wide key cache. The build-time default keys are not
//! ported (see `google_apis::google_api_keys`), so the caller passes the key
//! that `GetAPIKey(channel)` gives: [`add_default_api_key_to_request`] takes it
//! as `api_key`.

use google_apis_gaia_s1::google_api_keys::{get_api_key_for_channel, ApiKeyCache};
use net_base_s1::url_util::get_value_for_key_in_query;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;

/// `internal::kApiKeyQueryParameterName`: the API key can be a URL parameter.
pub const API_KEY_QUERY_PARAMETER_NAME: &str = "key";

/// `internal::kApiKeyHeaderName`: the header that the key is set with.
pub const API_KEY_HEADER_NAME: &[u8] = b"X-Goog-Api-Key";

/// `AddDefaultAPIKeyToRequest`: adds the API key to the request. `api_key` is
/// the key that the C++ `GetAPIKey(channel)` returns for the channel.
pub fn add_default_api_key_to_request(request: &mut ResourceRequest, api_key: &str) {
    add_api_key_to_request(request, api_key);
}

/// `AddDefaultAPIKeyToRequest(request, channel)` with the key of the cache.
/// `is_stable_channel` is true for the stable channel, as in the C++
/// `GetAPIKey(channel)`: it selects `api_key()`, and otherwise
/// `api_key_non_stable()`.
pub fn add_default_api_key_to_request_from_cache(
    request: &mut ResourceRequest,
    cache: &dyn ApiKeyCache,
    is_stable_channel: bool,
) {
    let api_key = get_api_key_for_channel(cache, is_stable_channel);
    add_api_key_to_request(request, api_key);
}

/// `AddAPIKeyToRequest(network::ResourceRequest&, std::string_view)`.
///
/// # Panics
///
/// In debug builds, panics if the URL already has the key as a query
/// parameter, as the C++ `DLOG_ASSERT` does.
pub fn add_api_key_to_request(request: &mut ResourceRequest, api_key: &str) {
    debug_assert!(
        get_api_key_from_url(&request.url).is_none(),
        "API key already present in URL query parameter."
    );
    add_api_key_to_request_headers(&mut request.headers, api_key);
}

/// `AddAPIKeyToRequest(net::HttpRequestHeaders&, std::string_view)`.
///
/// An empty key is a misuse of the API. In debug builds it panics, as the C++
/// `DLOG(FATAL)` does. In other builds the headers are left unchanged.
///
/// # Panics
///
/// In debug builds, panics if the key is empty, or if the header is already
/// present, as the C++ `DLOG(FATAL)` and `DLOG_ASSERT` do.
pub fn add_api_key_to_request_headers(request_headers: &mut HttpRequestHeaders, api_key: &str) {
    // The C++ does not check yet that no Authorization header is present.
    // Don't use CHECK for validation, to make migrating to this API less risky.
    if api_key.is_empty() {
        debug_assert!(false, "API key cannot be empty.");
        return;
    }
    debug_assert!(
        get_api_key_from_headers(request_headers).is_none(),
        "API key already present in request header."
    );

    request_headers.set_header(API_KEY_HEADER_NAME, api_key.as_bytes());
}

/// `internal::GetAPIKey(const GURL&)`: the API key in the URL query, if any.
pub fn get_api_key_from_url(url: &GURL) -> Option<Vec<u8>> {
    get_value_for_key_in_query(url, API_KEY_QUERY_PARAMETER_NAME)
}

/// `internal::GetAPIKey(const net::HttpRequestHeaders&)`: the API key in the
/// request headers, if any.
pub fn get_api_key_from_headers(request_headers: &HttpRequestHeaders) -> Option<Vec<u8>> {
    request_headers.get_header(API_KEY_HEADER_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use google_apis_gaia_s1::google_api_keys::OAuth2Client;
    use url_parse_s1::gurl;

    /// A key cache with fixed keys, for the channel tests. The keys that the
    /// tests do not use are empty.
    struct FixedKeys;

    impl ApiKeyCache for FixedKeys {
        fn has_api_key_configured(&self) -> bool {
            true
        }
        fn api_key(&self) -> &str {
            "stable_key"
        }
        fn api_key_non_stable(&self) -> &str {
            "non_stable_key"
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

    #[test]
    fn add_default_api_key_to_request_sets_the_header() {
        let mut request = ResourceRequest::default();

        add_default_api_key_to_request(&mut request, "stable_key");

        assert!(request.headers.has_header(API_KEY_HEADER_NAME));
        assert_eq!(
            get_api_key_from_headers(&request.headers),
            Some(b"stable_key".to_vec())
        );
    }

    #[test]
    fn add_default_api_key_to_request_from_cache_uses_the_channel_key() {
        let mut stable = ResourceRequest::default();
        add_default_api_key_to_request_from_cache(&mut stable, &FixedKeys, true);
        assert_eq!(
            get_api_key_from_headers(&stable.headers),
            Some(b"stable_key".to_vec())
        );

        let mut other = ResourceRequest::default();
        add_default_api_key_to_request_from_cache(&mut other, &FixedKeys, false);
        assert_eq!(
            get_api_key_from_headers(&other.headers),
            Some(b"non_stable_key".to_vec())
        );
    }

    #[test]
    fn add_api_key_to_request_sets_the_header() {
        let mut request = ResourceRequest::default();

        add_api_key_to_request(&mut request, "test_api_key");

        assert!(request.headers.has_header(API_KEY_HEADER_NAME));
        assert_eq!(
            request.headers.get_header(API_KEY_HEADER_NAME),
            Some(b"test_api_key".to_vec())
        );
    }

    #[test]
    fn api_key_in_url_is_read_from_the_key_parameter() {
        let url = gurl("https://a.com/?foo=1&key=url_key");
        assert_eq!(get_api_key_from_url(&url), Some(b"url_key".to_vec()));

        let without_key = gurl("https://a.com/?foo=1");
        assert_eq!(get_api_key_from_url(&without_key), None);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "API key cannot be empty.")]
    fn add_api_key_to_request_headers_rejects_an_empty_key() {
        let mut headers = HttpRequestHeaders::new();
        add_api_key_to_request_headers(&mut headers, "");
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn add_api_key_to_request_headers_ignores_an_empty_key() {
        let mut headers = HttpRequestHeaders::new();
        add_api_key_to_request_headers(&mut headers, "");
        assert!(!headers.has_header(API_KEY_HEADER_NAME));
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "API key already present in request header.")]
    fn add_api_key_to_request_rejects_an_existing_header() {
        let mut request = ResourceRequest::default();
        request
            .headers
            .set_header(API_KEY_HEADER_NAME, b"existing_api_key");
        add_api_key_to_request(&mut request, "test_api_key");
    }
}
