// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/common/web_ui_constants.{h,cc}`.

use url_s2::gurl::GURL;

pub const CHROME_UI_SAFE_BROWSING_URL: &str = "chrome://safe-browsing/";
pub const CHROME_UI_SAFE_BROWSING_HOST: &str = "safe-browsing";
pub const CHROME_UI_SAFE_BROWSING_MATCH_BILLING_URL: &str =
    "chrome://safe-browsing/match?type=billing";
pub const CHROME_UI_SAFE_BROWSING_MATCH_MALWARE_URL: &str =
    "chrome://safe-browsing/match?type=malware";
pub const CHROME_UI_SAFE_BROWSING_MATCH_PHISHING_URL: &str =
    "chrome://safe-browsing/match?type=phishing";
pub const CHROME_UI_SAFE_BROWSING_MATCH_UNWANTED_URL: &str =
    "chrome://safe-browsing/match?type=unwanted";

/// Returns true if `url` is one of the four `match` pages. The page at
/// `chrome://safe-browsing/` itself is not included.
///
/// The URLs are parsed the way the C++ `GURL` constructor parses them, and
/// compared by spec.
pub fn is_safe_browsing_web_ui_url(url: &GURL) -> bool {
    *url == url_parse_s1::gurl(CHROME_UI_SAFE_BROWSING_MATCH_MALWARE_URL)
        || *url == url_parse_s1::gurl(CHROME_UI_SAFE_BROWSING_MATCH_PHISHING_URL)
        || *url == url_parse_s1::gurl(CHROME_UI_SAFE_BROWSING_MATCH_BILLING_URL)
        || *url == url_parse_s1::gurl(CHROME_UI_SAFE_BROWSING_MATCH_UNWANTED_URL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_urls_are_web_ui_urls() {
        for spec in [
            CHROME_UI_SAFE_BROWSING_MATCH_BILLING_URL,
            CHROME_UI_SAFE_BROWSING_MATCH_MALWARE_URL,
            CHROME_UI_SAFE_BROWSING_MATCH_PHISHING_URL,
            CHROME_UI_SAFE_BROWSING_MATCH_UNWANTED_URL,
        ] {
            assert!(
                is_safe_browsing_web_ui_url(&url_parse_s1::gurl(spec)),
                "{spec}"
            );
        }
    }

    #[test]
    fn other_urls_are_not_web_ui_urls() {
        assert!(!is_safe_browsing_web_ui_url(&url_parse_s1::gurl(
            CHROME_UI_SAFE_BROWSING_URL
        )));
        assert!(!is_safe_browsing_web_ui_url(&url_parse_s1::gurl(
            "https://example.com/"
        )));
        assert!(!is_safe_browsing_web_ui_url(&GURL::default()));
    }
}
