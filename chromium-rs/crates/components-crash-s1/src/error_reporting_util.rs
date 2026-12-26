// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/crash/content/browser/error_reporting/error_reporting_util.cc`.

use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// Returns the spec of `url` suitable for error reporting, with the username,
/// password, query and fragment removed. Returns an empty string for an
/// invalid URL. The result is bytes, as the spec of a GURL is.
pub fn redact_url_for_error_reports<D: UrlFunctions>(deps: &D, url: &GURL) -> Vec<u8> {
    if !url.is_valid() {
        return Vec::new();
    }
    let mut replacements = Replacements::<u8>::default();
    replacements.clear_username();
    replacements.clear_password();
    replacements.clear_query();
    replacements.clear_ref();
    url.replace_components(deps, &replacements).spec().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn invalid_url_is_empty() {
        let deps = url_parse_s1::Url::default();
        assert_eq!(
            redact_url_for_error_reports(&deps, &gurl("")),
            Vec::<u8>::new()
        );
    }

    #[test]
    fn strips_username_password_query_and_ref() {
        let deps = url_parse_s1::Url::default();
        let url = gurl("https://user:pass@a.com/path/x.js?token=1#frag");
        assert_eq!(
            redact_url_for_error_reports(&deps, &url),
            b"https://a.com/path/x.js".to_vec()
        );
    }

    #[test]
    fn keeps_plain_url() {
        let deps = url_parse_s1::Url::default();
        let url = gurl("https://a.com/");
        assert_eq!(
            redact_url_for_error_reports(&deps, &url),
            b"https://a.com/".to_vec()
        );
    }
}
