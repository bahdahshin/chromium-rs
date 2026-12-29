// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/supports_loading_mode/supports_loading_mode_parser.{h,cc}`:
//! the `Supports-Loading-Mode` response header.

use chromium_mojom::services::network::public::mojom::supports_loading_mode::{
    LoadingMode, SupportsLoadingMode,
};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::structured_headers::parse_list;

/// The header name, `kSupportsLoadingMode`.
const SUPPORTS_LOADING_MODE: &[u8] = b"Supports-Loading-Mode";

/// `kKnownLoadingModes`: each supported token and the mode it stands for.
const KNOWN_LOADING_MODES: &[(&str, LoadingMode)] = &[
    ("default", LoadingMode::kDefault),
    (
        "uncredentialed-prefetch",
        LoadingMode::kUncredentialedPrefetch,
    ),
    (
        "uncredentialed-prerender",
        LoadingMode::kUncredentialedPrerender,
    ),
    (
        "credentialed-prerender",
        LoadingMode::kCredentialedPrerender,
    ),
    ("fenced-frame", LoadingMode::kFencedFrame),
    (
        "prerender-cross-origin-frames",
        LoadingMode::kPrerenderCrossOriginFrames,
    ),
];

/// `ParseSupportsLoadingMode(std::string_view)`. Returns `None` (a null
/// pointer in C++) when the value is not a valid structured header list.
pub fn parse_supports_loading_mode(header_value: &[u8]) -> Option<SupportsLoadingMode> {
    // A parse error in the structured headers syntax is an error for the value
    // as a whole.
    let list = parse_list(header_value)?;

    // The default loading mode is always supported.
    let mut modes = vec![LoadingMode::kDefault];

    for member in &list {
        // No supported mode is an inner list, and none takes parameters.
        let Some(item) = member.get_if_item() else {
            continue;
        };
        if !item.params.is_empty() {
            continue;
        }

        // All supported modes are tokens.
        let Some(token) = item.item.get_if_token() else {
            continue;
        };

        // Each supported token maps to one enumerator.
        let Some((_, mode)) = KNOWN_LOADING_MODES.iter().find(|(name, _)| *name == token) else {
            continue;
        };
        modes.push(*mode);
    }

    // Order and repetition are not significant: sort and remove duplicates.
    modes.sort();
    modes.dedup();
    Some(SupportsLoadingMode {
        supported_modes: modes,
    })
}

/// `ParseSupportsLoadingMode(const net::HttpResponseHeaders&)`. Returns `None`
/// when the header is absent or is not a valid structured header list.
pub fn parse_supports_loading_mode_from_headers(
    headers: &HttpResponseHeaders,
) -> Option<SupportsLoadingMode> {
    let header_value = headers.get_normalized_header(SUPPORTS_LOADING_MODE)?;
    parse_supports_loading_mode(&header_value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use net_http_s1::http_response_headers::ResponseHeadersDeps;
    use net_http_s1::http_status_code::HttpStatusCode;
    use std::sync::Arc;

    /// Test dependencies for `HttpResponseHeaders::try_to_create`.
    struct TestHeaderDeps;

    impl ResponseHeadersDeps for TestHeaderDeps {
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
        fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }
        fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }
        fn parse_content_type(
            &self,
            value: &[u8],
            mime_type: &mut Vec<u8>,
            _charset: &mut Vec<u8>,
            had_charset: &mut bool,
        ) {
            let end = value.iter().position(|&b| b == b';').unwrap_or(value.len());
            *mime_type = value[..end].trim_ascii().to_vec();
            *had_charset = false;
        }
    }

    /// `TryToCreate` of the test text. Panics if the text is not valid, as the
    /// `*` in the C++ test does.
    fn headers(text: &str) -> Arc<HttpResponseHeaders> {
        HttpResponseHeaders::try_to_create(&TestHeaderDeps, text.as_bytes()).expect("valid headers")
    }

    fn modes(list: &[LoadingMode]) -> Option<SupportsLoadingMode> {
        Some(SupportsLoadingMode {
            supported_modes: list.to_vec(),
        })
    }

    #[test]
    fn valid() {
        assert_eq!(
            parse_supports_loading_mode(b""),
            modes(&[LoadingMode::kDefault])
        );
        assert_eq!(
            parse_supports_loading_mode(b"default"),
            modes(&[LoadingMode::kDefault])
        );
        assert_eq!(
            parse_supports_loading_mode(b"uncredentialed-prefetch"),
            modes(&[LoadingMode::kDefault, LoadingMode::kUncredentialedPrefetch])
        );
        assert_eq!(
            parse_supports_loading_mode(b"fenced-frame"),
            modes(&[LoadingMode::kDefault, LoadingMode::kFencedFrame])
        );
        assert_eq!(
            parse_supports_loading_mode(b"uncredentialed-prefetch, uncredentialed-prefetch"),
            modes(&[LoadingMode::kDefault, LoadingMode::kUncredentialedPrefetch])
        );
        assert_eq!(
            parse_supports_loading_mode(b"prerender-cross-origin-frames"),
            modes(&[
                LoadingMode::kDefault,
                LoadingMode::kPrerenderCrossOriginFrames
            ])
        );
        assert_eq!(
            parse_supports_loading_mode(
                b"uncredentialed-prerender, credentialed-prerender, uncredentialed-prefetch"
            ),
            modes(&[
                LoadingMode::kDefault,
                LoadingMode::kUncredentialedPrefetch,
                LoadingMode::kUncredentialedPrerender,
                LoadingMode::kCredentialedPrerender,
            ])
        );
    }

    #[test]
    fn ignores_unknown() {
        assert_eq!(
            parse_supports_loading_mode(b"quantum-entanglement"),
            modes(&[LoadingMode::kDefault])
        );
        assert_eq!(
            parse_supports_loading_mode(b"quantum-entanglement, uncredentialed-prefetch"),
            modes(&[LoadingMode::kDefault, LoadingMode::kUncredentialedPrefetch])
        );
        assert_eq!(
            parse_supports_loading_mode(b"uncredentialed-prefetch; via=mars"),
            modes(&[LoadingMode::kDefault])
        );
        assert_eq!(
            parse_supports_loading_mode(b"\"uncredentialed-prefetch\""),
            modes(&[LoadingMode::kDefault])
        );
        assert_eq!(
            parse_supports_loading_mode(b"(uncredentialed-prefetch default)"),
            modes(&[LoadingMode::kDefault])
        );
        assert_eq!(
            parse_supports_loading_mode(b"uncredentialed-pre"),
            modes(&[LoadingMode::kDefault])
        );
    }

    #[test]
    fn invalid_http_structured_header_list() {
        assert_eq!(parse_supports_loading_mode(b"---------------"), None);
        assert_eq!(parse_supports_loading_mode(b",,"), None);
    }

    #[test]
    fn valid_from_response_headers() {
        let no_header = headers("HTTP/1.1 200 OK\n");
        assert_eq!(parse_supports_loading_mode_from_headers(&no_header), None);

        let empty = headers("HTTP/1.1 200 OK\nSupports-Loading-Mode: \n");
        assert_eq!(
            parse_supports_loading_mode_from_headers(&empty),
            modes(&[LoadingMode::kDefault])
        );

        let lower = headers("HTTP/1.1 200 OK\nsupports-loading-mode: uncredentialed-prefetch\n");
        assert_eq!(
            parse_supports_loading_mode_from_headers(&lower),
            modes(&[LoadingMode::kDefault, LoadingMode::kUncredentialedPrefetch])
        );

        let fenced = headers("HTTP/1.1 200 OK\nsupports-loading-mode: fenced-frame\n");
        assert_eq!(
            parse_supports_loading_mode_from_headers(&fenced),
            modes(&[LoadingMode::kDefault, LoadingMode::kFencedFrame])
        );

        let folded =
            headers("HTTP/1.1 200 OK\nSupports-Loading-Mode: default,\n  uncredentialed-prerender");
        assert_eq!(
            parse_supports_loading_mode_from_headers(&folded),
            modes(&[LoadingMode::kDefault, LoadingMode::kUncredentialedPrerender])
        );

        let two_headers = headers(
            "HTTP/1.1 200 OK\n\
             Supports-Loading-Mode: uncredentialed-prefetch\n\
             Content-Type: text/html; charset=utf8\n\
             supports-loading-mode: uncredentialed-prerender\n",
        );
        assert_eq!(
            parse_supports_loading_mode_from_headers(&two_headers),
            modes(&[
                LoadingMode::kDefault,
                LoadingMode::kUncredentialedPrefetch,
                LoadingMode::kUncredentialedPrerender,
            ])
        );
    }
}
