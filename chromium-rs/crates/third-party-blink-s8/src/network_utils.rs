// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/loader/network_utils.h` and
//! `third_party/blink/common/loader/network_utils.cc`.

use chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination;
use net_http_s1::http_request_headers::{HttpRequestHeaders, ACCEPT};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use services_network_s1::constants::DEFAULT_ACCEPT_HEADER_VALUE;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

const JSON_ACCEPT_HEADER: &str = "application/json,*/*;q=0.5";
const STYLESHEET_ACCEPT_HEADER: &str = "text/css,*/*;q=0.1";
const WEB_BUNDLE_ACCEPT_HEADER: &str = "application/webbundle;v=b2";
const TEXT_ACCEPT_HEADER: &str = "text/plain,*/*;q=0.5";

/// The build and feature inputs of `ImageAcceptHeader()`. The C++ reads them
/// from `BUILDFLAG` and `base::FeatureList` at run time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageAcceptConfig {
    /// `BUILDFLAG(ENABLE_JXL_DECODER)`.
    pub jxl_decoder: bool,
    /// `BUILDFLAG(ENABLE_DAV1D_DECODER)`.
    pub dav1d_decoder: bool,
    /// `base::FeatureList::IsEnabled(features::kJXLImageFormat)`.
    pub jxl_feature_enabled: bool,
}

/// `network_utils::AlwaysAccessNetwork`: the response must not be reused from
/// the cache.
pub fn always_access_network(headers: Option<&HttpResponseHeaders>) -> bool {
    let Some(headers) = headers else {
        return false;
    };
    headers.has_header_value(b"cache-control", b"no-cache")
        || headers.has_header_value(b"cache-control", b"no-store")
        || headers.has_header_value(b"pragma", b"no-cache")
        || headers.has_header_value(b"vary", b"*")
}

/// `network_utils::ImageAcceptHeader`.
pub fn image_accept_header(config: ImageAcceptConfig) -> &'static str {
    match (config.jxl_decoder, config.dav1d_decoder) {
        (true, true) => {
            if config.jxl_feature_enabled {
                "image/jxl,image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8"
            } else {
                "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8"
            }
        }
        (true, false) => {
            if config.jxl_feature_enabled {
                "image/jxl,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8"
            } else {
                "image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8"
            }
        }
        (false, true) => "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8",
        (false, false) => "image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8",
    }
}

/// `network_utils::GetAcceptHeaderForDestination`.
pub fn get_accept_header_for_destination(
    request_destination: RequestDestination,
    image_config: ImageAcceptConfig,
) -> &'static str {
    match request_destination {
        RequestDestination::kStyle | RequestDestination::kXslt => STYLESHEET_ACCEPT_HEADER,
        RequestDestination::kImage => image_accept_header(image_config),
        RequestDestination::kWebBundle => WEB_BUNDLE_ACCEPT_HEADER,
        RequestDestination::kJson => JSON_ACCEPT_HEADER,
        RequestDestination::kText => TEXT_ACCEPT_HEADER,
        _ => DEFAULT_ACCEPT_HEADER_VALUE,
    }
}

/// `network_utils::SetAcceptHeader`. The header is replaced for the
/// destinations that carry a fixed type, and set only if missing otherwise.
pub fn set_accept_header(
    headers: &mut HttpRequestHeaders,
    request_destination: RequestDestination,
    image_config: ImageAcceptConfig,
) {
    let value = get_accept_header_for_destination(request_destination, image_config);
    match request_destination {
        RequestDestination::kJson
        | RequestDestination::kStyle
        | RequestDestination::kText
        | RequestDestination::kWebBundle
        | RequestDestination::kXslt => headers.set_header(ACCEPT, value.as_bytes()),
        _ => headers.set_header_if_missing(ACCEPT, value.as_bytes()),
    }
}

/// `network_utils::ShouldStripPingFromOnRedirect`.
pub fn should_strip_ping_from_on_redirect<D: UrlFunctions>(
    deps: &D,
    ping_from: &str,
    request_initiator: Option<&Origin>,
    new_url: &GURL,
) -> bool {
    let Some(initiator) = request_initiator.filter(|origin| !origin.opaque()) else {
        return true;
    };
    let ping_from_url = url_parse_s1::gurl(ping_from);
    let is_http_ping_from = ping_from_url.is_valid() && ping_from_url.scheme_is(b"http");
    !is_http_ping_from && !initiator.is_same_origin_with_url(deps, new_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_accept_header_without_decoders_is_the_webp_list() {
        let config = ImageAcceptConfig::default();
        assert_eq!(
            "image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8",
            image_accept_header(config)
        );
    }

    #[test]
    fn image_accept_header_with_both_decoders_and_feature_lists_jxl_first() {
        let config = ImageAcceptConfig {
            jxl_decoder: true,
            dav1d_decoder: true,
            jxl_feature_enabled: true,
        };
        assert_eq!(
            "image/jxl,image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8",
            image_accept_header(config)
        );
    }

    #[test]
    fn destinations_map_to_their_accept_headers() {
        let config = ImageAcceptConfig::default();
        assert_eq!(
            JSON_ACCEPT_HEADER,
            get_accept_header_for_destination(RequestDestination::kJson, config)
        );
        assert_eq!(
            STYLESHEET_ACCEPT_HEADER,
            get_accept_header_for_destination(RequestDestination::kStyle, config)
        );
        assert_eq!(
            DEFAULT_ACCEPT_HEADER_VALUE,
            get_accept_header_for_destination(RequestDestination::kScript, config)
        );
    }

    #[test]
    fn always_access_network_is_false_without_headers() {
        assert!(!always_access_network(None));
    }

    /// `JxlImageAcceptHeaderTest.JxlInAcceptHeaderMatchesFeatureFlag`: with the
    /// JXL decoder built in, `image/jxl` is in the header exactly when the
    /// feature is on. Both decoder combinations are checked here, since the
    /// C++ build flags are replaced by the config.
    #[test]
    fn jxl_in_accept_header_matches_feature_flag() {
        for enabled in [false, true] {
            for dav1d_decoder in [false, true] {
                let config = ImageAcceptConfig {
                    jxl_decoder: true,
                    dav1d_decoder,
                    jxl_feature_enabled: enabled,
                };
                assert_eq!(
                    image_accept_header(config).contains("image/jxl"),
                    enabled,
                    "feature {enabled}, dav1d {dav1d_decoder}"
                );
            }
        }
    }

    /// `NetworkUtilsTest.JxlNotInAcceptHeaderWhenDecoderDisabled`: without the
    /// JXL decoder, `image/jxl` is never in the header, whatever the feature.
    #[test]
    fn jxl_not_in_accept_header_when_decoder_disabled() {
        for enabled in [false, true] {
            for dav1d_decoder in [false, true] {
                let config = ImageAcceptConfig {
                    jxl_decoder: false,
                    dav1d_decoder,
                    jxl_feature_enabled: enabled,
                };
                assert!(!image_accept_header(config).contains("image/jxl"));
            }
        }
    }
}
