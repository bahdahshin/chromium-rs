// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files from Chromium's `net/cookies`. In work.

pub mod cookie_access_params;
pub mod cookie_access_result;
pub mod cookie_constants;
pub mod cookie_inclusion_status;
pub mod cookie_options;
pub mod cookie_partition_key;
pub mod site_for_cookies;

#[cfg(test)]
mod tests {
    use chromium_base::time::Time;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::{gurl, Url};

    use crate::cookie_constants::*;
    use crate::site_for_cookies::SiteForCookies;

    #[test]
    fn numbers() {
        assert_eq!(
            CookieSourceSchemeName::HttpsScheme,
            get_scheme_name_enum(&gurl("https://a.b"))
        );
        assert_eq!(
            CookieSourceSchemeName::Other,
            get_scheme_name_enum(&gurl("x:y"))
        );
        assert_eq!(
            CookiePort::Port443,
            reduce_port_range_for_cookie_histogram(443)
        );
        assert_eq!(
            CookiePort::Other,
            reduce_port_range_for_cookie_histogram(-1)
        );
        assert_eq!(
            (CookieSameSite::LaxMode, CookieSameSiteString::Lax),
            string_to_cookie_same_site("LaX")
        );
        assert!(Time::default().is_null());
    }

    /// From `SiteForCookiesTest` in `site_for_cookies_unittest.cc`.
    #[test]
    fn site() {
        let deps = &Url::default();
        let graph = &RuleList::new(&["com", "co.uk"], &[]);
        let mut site = SiteForCookies::from_url(deps, graph, &gurl("wss://www.example.com/x"));
        let first_party = |site: &SiteForCookies, url| site.is_first_party(deps, graph, &gurl(url));
        assert!(first_party(&site, "https://sub.example.com:1234/"));
        assert!(first_party(&site, "wss://example.com"));
        assert!(!first_party(&site, "http://example.com"));
        assert!(!first_party(&site, "https://other.com"));
        let loose = |site: &SiteForCookies, url| {
            site.is_first_party_with_schemeful_mode(deps, graph, &gurl(url), false)
        };
        assert!(loose(&site, "http://example.com"));
        assert_eq!(
            b"https://example.com/",
            site.representative_url(deps).spec()
        );
        assert_eq!(
            "SiteForCookies: {site=https://example.com; schemefully_same=true}",
            site.to_debug_string()
        );
        let frame = SiteForCookies::from_url(deps, graph, &gurl("http://a.example.com"));
        assert!(site.compare_with_frame_tree_site_and_revise(frame.site()));
        assert!(site.is_null() && loose(&site, "http://example.com"));
        assert!(site.is_equivalent(&SiteForCookies::default()));
    }
}
