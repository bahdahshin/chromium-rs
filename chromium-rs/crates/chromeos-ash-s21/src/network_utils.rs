// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/utils/network_utils.{h,cc}`.
//!
//! `google_apis::GetFresnelAPIKey()` reads the keys of the build. Here the key
//! cache is passed in as an [`ApiKeyCache`].

use chromium_base::time::TimeDelta;
use google_apis_gaia_s1::google_api_keys::{get_fresnel_api_key, ApiKeyCache};
use net_http_s1::http_request_headers::{CONTENT_TYPE, POST_METHOD};
use services_network_s6::resource_request::ResourceRequest;
use url_parse_s1::{gurl, GURL};

/// `kFresnelBaseUrl`.
pub const FRESNEL_BASE_URL: &str = "https://crosfresnel-pa.googleapis.com";

/// `GetAPIKey`: the Fresnel API key.
pub fn get_api_key(cache: &dyn ApiKeyCache) -> String {
    get_fresnel_api_key(cache).to_owned()
}

/// `GetOprfRequestURL`.
pub fn get_oprf_request_url() -> GURL {
    gurl(&format!("{FRESNEL_BASE_URL}/v1/fresnel/psmRlweOprf"))
}

/// `GetQueryRequestURL`.
pub fn get_query_request_url() -> GURL {
    gurl(&format!("{FRESNEL_BASE_URL}/v1/fresnel/psmRlweQuery"))
}

/// `GetImportRequestURL`.
pub fn get_import_request_url() -> GURL {
    gurl(&format!("{FRESNEL_BASE_URL}/v1/fresnel/psmRlweImport"))
}

/// `GetOprfRequestTimeout`.
pub fn get_oprf_request_timeout() -> TimeDelta {
    TimeDelta::from_secs(15)
}

/// `GetQueryRequestTimeout`.
pub fn get_query_request_timeout() -> TimeDelta {
    TimeDelta::from_secs(65)
}

/// `GetImportRequestTimeout`.
pub fn get_import_request_timeout() -> TimeDelta {
    TimeDelta::from_secs(15)
}

/// `GetMaxFresnelResponseSizeBytes`: 5 MiB.
pub fn get_max_fresnel_response_size_bytes() -> usize {
    5 << 20
}

/// `GenerateResourceRequest`: a POST request to `url` with the API key and the
/// protobuf content type.
pub fn generate_resource_request(url: &GURL, cache: &dyn ApiKeyCache) -> Box<ResourceRequest> {
    let mut resource_request = Box::<ResourceRequest>::default();
    resource_request.url = url.clone();
    resource_request.method = POST_METHOD.to_vec();
    resource_request
        .headers
        .set_header(b"x-goog-api-key", get_api_key(cache).as_bytes());
    resource_request
        .headers
        .set_header(CONTENT_TYPE, b"application/x-protobuf");
    resource_request
}

#[cfg(test)]
mod tests {
    use super::*;
    use google_apis_gaia_s1::google_api_keys::OAuth2Client;

    /// A key cache with a fixed Fresnel key. The keys of the build are not in
    /// this tree, so the tests use this cache.
    struct FakeKeyCache;

    impl ApiKeyCache for FakeKeyCache {
        fn has_api_key_configured(&self) -> bool {
            true
        }
        fn api_key(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_non_stable(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_remoting(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_soda(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_partial_translate(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_sharing(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_read_aloud(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_fresnel(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_boca(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_cros_system_geo(&self) -> &str {
            "fake-api-key"
        }
        fn api_key_cros_chrome_geo(&self) -> &str {
            "fake-api-key"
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
    fn get_api_key_returns_fresnel_key() {
        assert_eq!(get_api_key(&FakeKeyCache), "fake-api-key");
    }

    #[test]
    fn validate_fresnel_url_target() {
        assert_eq!(FRESNEL_BASE_URL, "https://crosfresnel-pa.googleapis.com");
    }

    #[test]
    fn request_urls_are_not_empty() {
        assert!(!get_oprf_request_url().is_empty());
        assert!(!get_query_request_url().is_empty());
        assert!(!get_import_request_url().is_empty());
    }

    #[test]
    fn request_urls_have_the_fresnel_paths() {
        assert_eq!(
            get_oprf_request_url().spec(),
            b"https://crosfresnel-pa.googleapis.com/v1/fresnel/psmRlweOprf"
        );
        assert_eq!(
            get_query_request_url().spec(),
            b"https://crosfresnel-pa.googleapis.com/v1/fresnel/psmRlweQuery"
        );
        assert_eq!(
            get_import_request_url().spec(),
            b"https://crosfresnel-pa.googleapis.com/v1/fresnel/psmRlweImport"
        );
    }

    #[test]
    fn request_timeouts() {
        assert_eq!(get_oprf_request_timeout(), TimeDelta::from_secs(15));
        assert_eq!(get_query_request_timeout(), TimeDelta::from_secs(65));
        assert_eq!(get_import_request_timeout(), TimeDelta::from_secs(15));
    }

    #[test]
    fn max_fresnel_response_size_is_positive() {
        assert_eq!(get_max_fresnel_response_size_bytes(), 5 * 1024 * 1024);
    }

    #[test]
    fn generate_resource_request_sets_post_and_headers() {
        let url = gurl(FRESNEL_BASE_URL);
        let resource_request = generate_resource_request(&url, &FakeKeyCache);
        assert_eq!(resource_request.url, url);
        assert_eq!(resource_request.method, POST_METHOD);
        assert_eq!(
            resource_request.headers.get_header(b"x-goog-api-key"),
            Some(get_api_key(&FakeKeyCache).into_bytes())
        );
        assert_eq!(
            resource_request.headers.get_header(CONTENT_TYPE),
            Some(b"application/x-protobuf".to_vec())
        );
    }
}
