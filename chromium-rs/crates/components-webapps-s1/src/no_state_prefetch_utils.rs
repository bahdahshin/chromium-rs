// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/no_state_prefetch/common/no_state_prefetch_utils.{h,cc}`.
//!
//! The C++ file is compiled only with `ENABLE_EXTENSIONS_CORE`, which is set on
//! desktop Linux, so the extension scheme and the `data` scheme are allowed.

use extensions_common_s1::constants::EXTENSION_SCHEME;
use url_4::url_constants::DATA_SCHEME;
use url_s2::gurl::GURL;

/// `prerender::kFollowOnlyWhenPrerenderShown`.
pub const FOLLOW_ONLY_WHEN_PRERENDER_SHOWN: &str = "follow-only-when-prerender-shown";

/// `kValidHttpMethods`.
const VALID_HTTP_METHODS: [&str; 2] = ["GET", "HEAD"];

/// `url::kAboutBlankURL`.
const ABOUT_BLANK_URL: &[u8] = b"about:blank";

/// `prerender::DoesURLHaveValidScheme`: HTTP, HTTPS, extension and data URLs.
pub fn does_url_have_valid_scheme(url: &GURL) -> bool {
    url.scheme_is_http_or_https()
        || url.scheme_is(EXTENSION_SCHEME.as_bytes())
        || url.scheme_is(DATA_SCHEME.as_bytes())
}

/// `prerender::DoesSubresourceURLHaveValidScheme`: a valid scheme, or
/// `about:blank`.
pub fn does_subresource_url_have_valid_scheme(url: &GURL) -> bool {
    does_url_have_valid_scheme(url) || url.spec() == ABOUT_BLANK_URL
}

/// `prerender::IsValidHttpMethod`. The method must already be upper case, as
/// the C++ `DCHECK` says.
pub fn is_valid_http_method(method: &str) -> bool {
    debug_assert_eq!(method, method.to_ascii_uppercase());
    VALID_HTTP_METHODS.contains(&method)
}

/// `prerender::ComposeHistogramName`: `Prerender.<name>`, or
/// `Prerender.<prefix_type>_<name>` when the prefix is not empty.
pub fn compose_histogram_name(prefix_type: &str, name: &str) -> String {
    if prefix_type.is_empty() {
        return format!("Prerender.{name}");
    }
    format!("Prerender.{prefix_type}_{name}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn valid_schemes() {
        assert!(does_url_have_valid_scheme(&gurl("https://a.com/")));
        assert!(does_url_have_valid_scheme(&gurl("http://a.com/")));
        assert!(does_url_have_valid_scheme(&gurl(
            "chrome-extension://abc/x.js"
        )));
        assert!(does_url_have_valid_scheme(&gurl("data:text/plain,hi")));
        assert!(!does_url_have_valid_scheme(&gurl("ftp://a.com/")));
        assert!(!does_url_have_valid_scheme(&gurl("about:blank")));
    }

    #[test]
    fn subresource_schemes_also_allow_about_blank() {
        assert!(does_subresource_url_have_valid_scheme(&gurl("about:blank")));
        assert!(does_subresource_url_have_valid_scheme(&gurl(
            "https://a.com/"
        )));
        assert!(!does_subresource_url_have_valid_scheme(&gurl(
            "ftp://a.com/"
        )));
        assert!(!does_subresource_url_have_valid_scheme(&gurl(
            "about:version"
        )));
    }

    #[test]
    fn http_methods() {
        assert!(is_valid_http_method("GET"));
        assert!(is_valid_http_method("HEAD"));
        assert!(!is_valid_http_method("POST"));
        assert!(!is_valid_http_method(""));
    }

    #[test]
    fn histogram_names() {
        assert_eq!(compose_histogram_name("", "Name"), "Prerender.Name");
        assert_eq!(
            compose_histogram_name("Prefix", "Name"),
            "Prerender.Prefix_Name"
        );
        assert_eq!(
            FOLLOW_ONLY_WHEN_PRERENDER_SHOWN,
            "follow-only-when-prerender-shown"
        );
    }
}
