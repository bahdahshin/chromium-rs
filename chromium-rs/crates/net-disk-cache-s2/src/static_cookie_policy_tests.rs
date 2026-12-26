// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `static_cookie_policy.rs`, from `static_cookie_policy_unittest.cc`.

use chromium_base::time::Time;
use net_base_s2::net_error_list::{ERR_ACCESS_DENIED, OK};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use url_parse_s1::gurl;

use super::*;
use crate::test_support::Fixture;

struct Setup {
    fixture: Fixture,
    policy: StaticCookiePolicy,
    url_google: url_s2::gurl::GURL,
    url_google_secure: url_s2::gurl::GURL,
    url_google_mail: url_s2::gurl::GURL,
    url_google_analytics: url_s2::gurl::GURL,
}

impl Setup {
    fn new() -> Self {
        Self {
            fixture: Fixture::new(Time::from_time_t(1_700_000_000)),
            policy: StaticCookiePolicy::default(),
            url_google: gurl("http://www.google.izzle"),
            url_google_secure: gurl("https://www.google.izzle"),
            url_google_mail: gurl("http://mail.google.izzle"),
            url_google_analytics: gurl("http://www.googleanalytics.izzle"),
        }
    }

    fn set_policy_type(&mut self, policy_type: Type) {
        self.policy.set_type(policy_type);
    }

    fn can_access_cookies(
        &self,
        url: &url_s2::gurl::GURL,
        first_party: &url_s2::gurl::GURL,
    ) -> i32 {
        let env = self.fixture.env();
        let site = SiteForCookies::from_url(env.deps, env.suffixes, first_party);
        self.policy.can_access_cookies(&env, url, &site)
    }
}

#[test]
fn default_policy_test() {
    let s = Setup::new();
    assert_eq!(s.can_access_cookies(&s.url_google, &s.url_google), OK);
    assert_eq!(
        s.can_access_cookies(&s.url_google, &s.url_google_secure),
        OK
    );
    assert_eq!(s.can_access_cookies(&s.url_google, &s.url_google_mail), OK);
    assert_eq!(
        s.can_access_cookies(&s.url_google, &s.url_google_analytics),
        OK
    );
    assert_eq!(s.can_access_cookies(&s.url_google, &Default::default()), OK);
}

#[test]
fn allow_all_cookies_test() {
    let mut s = Setup::new();
    s.set_policy_type(Type::AllowAllCookies);
    assert_eq!(s.can_access_cookies(&s.url_google, &s.url_google), OK);
    assert_eq!(
        s.can_access_cookies(&s.url_google, &s.url_google_secure),
        OK
    );
    assert_eq!(s.can_access_cookies(&s.url_google, &s.url_google_mail), OK);
    assert_eq!(
        s.can_access_cookies(&s.url_google, &s.url_google_analytics),
        OK
    );
    assert_eq!(s.can_access_cookies(&s.url_google, &Default::default()), OK);
}

#[test]
fn block_all_third_party_cookies_test() {
    let mut s = Setup::new();
    s.set_policy_type(Type::BlockAllThirdPartyCookies);
    assert_eq!(s.can_access_cookies(&s.url_google, &s.url_google), OK);
    assert_eq!(s.can_access_cookies(&s.url_google, &s.url_google_mail), OK);
    assert_ne!(
        s.can_access_cookies(&s.url_google, &s.url_google_secure),
        OK
    );
    assert_ne!(
        s.can_access_cookies(&s.url_google_secure, &s.url_google),
        OK
    );
    assert_ne!(
        s.can_access_cookies(&s.url_google, &s.url_google_analytics),
        OK
    );
    assert_ne!(s.can_access_cookies(&s.url_google, &Default::default()), OK);
}

#[test]
fn block_all_cookies_test() {
    let mut s = Setup::new();
    s.set_policy_type(Type::BlockAllCookies);
    assert_eq!(
        s.can_access_cookies(&s.url_google, &s.url_google),
        ERR_ACCESS_DENIED
    );
    assert_eq!(
        s.can_access_cookies(&s.url_google, &s.url_google_secure),
        ERR_ACCESS_DENIED
    );
    assert_eq!(
        s.can_access_cookies(&s.url_google, &s.url_google_mail),
        ERR_ACCESS_DENIED
    );
    assert_eq!(
        s.can_access_cookies(&s.url_google, &s.url_google_analytics),
        ERR_ACCESS_DENIED
    );
    assert_eq!(
        s.can_access_cookies(&s.url_google, &Default::default()),
        ERR_ACCESS_DENIED
    );
}
