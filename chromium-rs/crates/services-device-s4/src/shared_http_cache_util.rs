// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/shared_http_cache_util.{h,cc}`.

use chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE, LOAD_VALIDATE_CACHE};
use net_http_s1::http_request_headers::{GET_METHOD, RANGE};
use services_network_s6::resource_request::ResourceRequest;

/// `url::kHttpsScheme`.
const HTTPS_SCHEME: &[u8] = b"https";

/// `IsRequestEligibleForSharedHttpCacheWrite`: whether `request` is eligible
/// for writing to, and storing in, the Renderer Accessible HTTP Cache.
///
/// Only static subresources (images, scripts, styles and fonts) fetched by GET
/// over HTTPS, without a Range header and without `LOAD_DISABLE_CACHE`, are
/// eligible.
pub fn is_request_eligible_for_shared_http_cache_write(request: &ResourceRequest) -> bool {
    // Only HTTPS requests can be cached in the Renderer Accessible HTTP Cache.
    // Plain HTTP requests are excluded for security.
    if !request.url.scheme_is(HTTPS_SCHEME) {
        return false;
    }

    // Only GET requests without Range headers can be cached. Non-GET or range
    // requests must not be stored.
    if request.method != GET_METHOD || request.headers.has_header(RANGE) {
        return false;
    }

    // Only static subresources (images, scripts, styles and fonts) are
    // supported for the initial launch.
    if !matches!(
        request.destination,
        RequestDestination::kImage
            | RequestDestination::kScript
            | RequestDestination::kStyle
            | RequestDestination::kFont
    ) {
        return false;
    }

    // Requests that disable the HTTP cache must not be written to cache.
    // LOAD_BYPASS_CACHE (shift-reload) still writes the fetched response.
    if request.load_flags & LOAD_DISABLE_CACHE != 0 {
        return false;
    }

    true
}

/// `IsRequestEligibleForSharedHttpCacheLookup`: whether `request` is eligible
/// for a cache lookup in the Renderer Accessible HTTP Cache.
///
/// On top of write eligibility, the request must not bypass or force
/// validation of the cache, and must not be a revalidation request.
pub fn is_request_eligible_for_shared_http_cache_lookup(request: &ResourceRequest) -> bool {
    if !is_request_eligible_for_shared_http_cache_write(request) {
        return false;
    }

    // Requests that bypass the HTTP cache or force validation must not be read
    // directly from the cache without network validation.
    if request.load_flags & (LOAD_BYPASS_CACHE | LOAD_VALIDATE_CACHE) != 0 {
        return false;
    }

    // Revalidation requests cannot be served directly from the shared cache.
    if request.is_revalidating() {
        return false;
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::load_flags::{LOAD_NORMAL, LOAD_ONLY_FROM_CACHE};
    use net_http_s1::http_request_headers::GET_METHOD;
    use url_parse_s1::gurl;

    fn create_valid_request() -> ResourceRequest {
        ResourceRequest {
            url: gurl("https://example.com/script.js"),
            method: b"GET".to_vec(),
            destination: RequestDestination::kScript,
            ..Default::default()
        }
    }

    #[test]
    fn valid_requests() {
        let mut request = create_valid_request();
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(is_request_eligible_for_shared_http_cache_lookup(&request));

        request.url = gurl("https://example.com/style.css");
        request.destination = RequestDestination::kStyle;
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(is_request_eligible_for_shared_http_cache_lookup(&request));

        request.url = gurl("https://example.com/image.png");
        request.destination = RequestDestination::kImage;
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(is_request_eligible_for_shared_http_cache_lookup(&request));

        request.url = gurl("https://example.com/font.woff2");
        request.destination = RequestDestination::kFont;
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(is_request_eligible_for_shared_http_cache_lookup(&request));
    }

    #[test]
    fn ineligible_destinations() {
        let mut request = create_valid_request();
        let ineligible = [
            RequestDestination::kEmpty,
            RequestDestination::kAudio,
            RequestDestination::kAudioWorklet,
            RequestDestination::kDocument,
            RequestDestination::kEmbed,
            RequestDestination::kFrame,
            RequestDestination::kIframe,
            RequestDestination::kManifest,
            RequestDestination::kObject,
            RequestDestination::kPaintWorklet,
            RequestDestination::kReport,
            RequestDestination::kServiceWorker,
            RequestDestination::kSharedWorker,
            RequestDestination::kTrack,
            RequestDestination::kVideo,
            RequestDestination::kWebBundle,
            RequestDestination::kWorker,
            RequestDestination::kXslt,
            RequestDestination::kFencedframe,
            RequestDestination::kWebIdentity,
            RequestDestination::kCompressionDictionary,
            RequestDestination::kSpeculationRules,
            RequestDestination::kJson,
            RequestDestination::kEmailVerification,
        ];
        for destination in ineligible {
            request.destination = destination;
            assert!(!is_request_eligible_for_shared_http_cache_write(&request));
            assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));
        }
    }

    #[test]
    fn ineligible_methods() {
        let mut request = create_valid_request();
        for method in ["POST", "PUT", "DELETE", "HEAD", "OPTIONS", "PATCH"] {
            request.method = method.as_bytes().to_vec();
            assert!(!is_request_eligible_for_shared_http_cache_write(&request));
            assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));
        }
        // The method is compared as bytes, so the GET constant is the only match.
        request.method = GET_METHOD.to_vec();
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
    }

    #[test]
    fn ineligible_schemes() {
        let mut request = create_valid_request();
        for url in [
            "http://example.com/script.js",
            "data:text/javascript,console.log('hi')",
            "blob:https://example.com/uuid",
            "file:///path/to/file.js",
            "chrome://settings",
            "about:blank",
            "",
        ] {
            request.url = gurl(url);
            assert!(!is_request_eligible_for_shared_http_cache_write(&request));
            assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));
        }
    }

    #[test]
    fn range_header() {
        let mut request = create_valid_request();
        request.headers.set_header(RANGE, b"bytes=0-100");
        assert!(!is_request_eligible_for_shared_http_cache_write(&request));
        assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));
    }

    #[test]
    fn load_flags() {
        let mut request = create_valid_request();

        // LOAD_DISABLE_CACHE disables both read and write.
        request.load_flags = LOAD_DISABLE_CACHE;
        assert!(!is_request_eligible_for_shared_http_cache_write(&request));
        assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));

        // LOAD_BYPASS_CACHE (shift-reload) bypasses the cache read, but the
        // fresh response is written to the cache.
        request.load_flags = LOAD_BYPASS_CACHE;
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));

        request.load_flags = LOAD_DISABLE_CACHE | LOAD_BYPASS_CACHE;
        assert!(!is_request_eligible_for_shared_http_cache_write(&request));
        assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));

        request.load_flags = LOAD_NORMAL;
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(is_request_eligible_for_shared_http_cache_lookup(&request));

        // LOAD_VALIDATE_CACHE forces network validation: the response can be
        // written, but not read without validation.
        request.load_flags = LOAD_VALIDATE_CACHE;
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));

        request.load_flags = LOAD_ONLY_FROM_CACHE;
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(is_request_eligible_for_shared_http_cache_lookup(&request));
    }

    #[test]
    fn revalidation() {
        // Revalidation requests cannot be served from the shared cache, but the
        // network response can be written to it.
        let mut request = create_valid_request();
        request.revalidation_etag = Some(b"etag-123".to_vec());
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));

        let mut request = create_valid_request();
        request.revalidation_last_modified = Some(b"Wed, 21 Oct 2015 07:28:00 GMT".to_vec());
        assert!(is_request_eligible_for_shared_http_cache_write(&request));
        assert!(!is_request_eligible_for_shared_http_cache_lookup(&request));
    }
}
