// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/cookie_access_details.{h,cc}`.
//!
//! The C++ `net::SiteForCookies` is `net_cookies_s2::site_for_cookies`, and
//! `net::CookieSettingOverrides` is `net_url_request_s3::cookie_setting_override`.

use chromium_mojom::services::network::public::mojom::cookie_access_observer::CookieAccessDetails_Type;
use net_cookies_s1::canonical_cookie::CookieAccessResultList;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_url_request_s3::cookie_setting_override::CookieSettingOverrides;
use url_s2::gurl::GURL;

/// `CookieAccessDetails::Source`: where the cookie access came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// Cookies were read to send in an HTTP request, or written because of an
    /// HTTP response, as part of a navigation. This includes subframe
    /// navigations.
    Navigation,
    /// Cookies were accessed for any other reason, including subresource
    /// requests, prefetches, and JavaScript.
    #[default]
    NonNavigation,
}

/// `content::CookieAccessDetails`. There is no `PartialEq`, as in C++, because
/// `SiteForCookies` has none.
#[derive(Clone, Debug, Default)]
pub struct CookieAccessDetails {
    /// `CookieAccessDetails::Type`, the mojom type of the access.
    pub r#type: CookieAccessDetails_Type,
    pub url: GURL,
    pub first_party_url: GURL,
    pub cookie_access_result_list: CookieAccessResultList,
    pub blocked_by_policy: bool,
    pub is_ad_tagged: bool,
    pub cookie_setting_overrides: CookieSettingOverrides,
    /// `SiteForCookies` is propagated to `PageSpecificContentSettings`, which
    /// checks whether same-site cookies accessed under a cross-site ancestor
    /// are blocked by third-party cookie blocking.
    pub site_for_cookies: SiteForCookies,
    pub source: Source,
}

impl CookieAccessDetails {
    /// The nine-argument constructor of the C++ class. The default of
    /// `blocked_by_policy` is false here.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        r#type: CookieAccessDetails_Type,
        url: GURL,
        first_party_url: GURL,
        cookie_access_result_list: CookieAccessResultList,
        blocked_by_policy: bool,
        is_ad_tagged: bool,
        cookie_setting_overrides: CookieSettingOverrides,
        site_for_cookies: SiteForCookies,
        source: Source,
    ) -> Self {
        Self {
            r#type,
            url,
            first_party_url,
            cookie_access_result_list,
            blocked_by_policy,
            is_ad_tagged,
            cookie_setting_overrides,
            site_for_cookies,
            source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::Time;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_cookies_s1::canonical_cookie::{CanonicalCookie, CookieWithAccessResult};
    use net_cookies_s1::cookie_util::CookieEnv;
    use net_cookies_s2::cookie_access_result::CookieAccessResult;
    use net_cookies_s2::cookie_constants::CookieSourceType;
    use third_party_api::icu::Idna;
    use url_parse_s1::Url;

    /// A fixed clock, as the C++ tests read the time only to create a cookie.
    fn fixed_now() -> Time {
        Time::from_time_t(1_700_000_000)
    }

    const URL: &str = "https://example.test/path";
    const FIRST_PARTY_URL: &str = "https://top.test/";

    /// IDNA without ICU: no host that is not ASCII can be converted.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    /// The state that a `CookieEnv` borrows, as in the C++ cookie tests.
    struct Fixture {
        features: FeatureList,
        histograms: Histograms,
        now: Time,
        deps: Url<'static>,
        idna: NoIdna,
        suffixes: RuleList,
        should_record: Box<dyn Fn() -> bool>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                features: FeatureList::default(),
                histograms: Histograms::default(),
                now: fixed_now(),
                deps: Url::default(),
                idna: NoIdna,
                suffixes: RuleList::new(&["com", "test"], &[]),
                should_record: Box::new(|| true),
            }
        }

        fn env(&self) -> CookieEnv<'_, Url<'static>> {
            CookieEnv {
                deps: &self.deps,
                idna: &self.idna,
                suffixes: &self.suffixes,
                features: &self.features,
                now: self.now,
                histograms: &self.histograms,
                should_record_subsampled: &*self.should_record,
            }
        }
    }

    /// `CreateDetails()` of the C++ test.
    fn create_details(fx: &Fixture) -> CookieAccessDetails {
        let url = url_parse_s1::gurl(URL);
        let first_party = url_parse_s1::gurl(FIRST_PARTY_URL);
        let cookie = CanonicalCookie::create_for_testing(
            &fx.env(),
            &url,
            "name=value",
            fixed_now(),
            CookieSourceType::HTTP,
            None,
            None,
            None,
        )
        .expect("the cookie line is valid");
        let cookies: CookieAccessResultList = vec![CookieWithAccessResult {
            cookie,
            access_result: CookieAccessResult::default(),
        }];
        CookieAccessDetails::new(
            CookieAccessDetails_Type::kRead,
            url,
            first_party.clone(),
            cookies,
            true,
            true,
            CookieSettingOverrides::new(),
            SiteForCookies::from_url(&fx.deps, &fx.suffixes, &first_party),
            Source::Navigation,
        )
    }

    /// `ExpectDetailsFromCreateDetails()` of the C++ test.
    fn expect_details_from_create_details(fx: &Fixture, details: &CookieAccessDetails) {
        assert_eq!(details.r#type, CookieAccessDetails_Type::kRead);
        assert_eq!(details.url, url_parse_s1::gurl(URL));
        assert_eq!(details.first_party_url, url_parse_s1::gurl(FIRST_PARTY_URL));
        assert_eq!(details.cookie_access_result_list.len(), 1);
        assert_eq!(details.cookie_access_result_list[0].cookie.name(), "name");
        assert_eq!(details.cookie_access_result_list[0].cookie.value(), "value");
        assert!(details.blocked_by_policy);
        assert!(details.is_ad_tagged);
        assert!(details
            .site_for_cookies
            .is_equivalent(&SiteForCookies::from_url(
                &fx.deps,
                &fx.suffixes,
                &url_parse_s1::gurl(FIRST_PARTY_URL),
            )));
        assert_eq!(details.source, Source::Navigation);
    }

    // The C++ tests check that a move keeps the heap buffer of the cookie list
    // (a copy would allocate a new one). A Rust move also keeps the buffer.

    #[test]
    fn move_construction_keeps_the_cookie_list() {
        let fx = Fixture::new();
        let details = create_details(&fx);
        let cookies = details.cookie_access_result_list.as_ptr();

        let moved = details;

        assert_eq!(moved.cookie_access_result_list.as_ptr(), cookies);
        expect_details_from_create_details(&fx, &moved);
    }

    #[test]
    fn move_assignment_keeps_the_cookie_list() {
        let fx = Fixture::new();
        let details = create_details(&fx);
        let cookies = details.cookie_access_result_list.as_ptr();

        let mut moved = CookieAccessDetails::default();
        drop(std::mem::replace(&mut moved, details));

        assert_eq!(moved.cookie_access_result_list.as_ptr(), cookies);
        expect_details_from_create_details(&fx, &moved);
    }

    #[test]
    fn vector_growth_moves_elements() {
        let fx = Fixture::new();
        let mut accesses: Vec<CookieAccessDetails> = vec![create_details(&fx)];
        let cookies = accesses[0].cookie_access_result_list.as_ptr();

        // Force a reallocation.
        accesses.reserve(accesses.capacity() + 1);

        assert_eq!(accesses[0].cookie_access_result_list.as_ptr(), cookies);
        expect_details_from_create_details(&fx, &accesses[0]);
    }

    #[test]
    fn copy_still_copies() {
        let fx = Fixture::new();
        let details = create_details(&fx);

        let copy = details.clone();

        assert_ne!(
            copy.cookie_access_result_list.as_ptr(),
            details.cookie_access_result_list.as_ptr()
        );
        expect_details_from_create_details(&fx, &copy);
        expect_details_from_create_details(&fx, &details);
    }

    #[test]
    fn default_source_is_non_navigation() {
        assert_eq!(Source::default(), Source::NonNavigation);
        assert_eq!(CookieAccessDetails::default().source, Source::NonNavigation);
    }

    #[test]
    fn default_has_no_cookies_and_is_not_blocked() {
        let details = CookieAccessDetails::default();
        assert!(details.cookie_access_result_list.is_empty());
        assert!(!details.blocked_by_policy);
        assert!(!details.is_ad_tagged);
        assert_eq!(details.r#type, CookieAccessDetails_Type::kRead);
    }

    #[test]
    fn constructor_keeps_the_fields() {
        let url = url_parse_s1::gurl("https://example.test/path");
        let top = url_parse_s1::gurl("https://top.test/");
        let details = CookieAccessDetails::new(
            CookieAccessDetails_Type::kChange,
            url.clone(),
            top.clone(),
            Vec::new(),
            true,
            true,
            CookieSettingOverrides::default(),
            SiteForCookies::default(),
            Source::Navigation,
        );
        assert_eq!(details.r#type, CookieAccessDetails_Type::kChange);
        assert_eq!(details.url, url);
        assert_eq!(details.first_party_url, top);
        assert!(details.blocked_by_policy);
        assert!(details.is_ad_tagged);
        assert_eq!(details.source, Source::Navigation);
    }
}
