// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cookies/cookie_access_delegate.h` and `.cc`.
//!
//! The C++ class has pure virtual methods, so it is a trait. The constructor
//! and destructor have nothing to do in Rust.

use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s2::cookie_constants::{CookieAccessSemantics, CookieScopeSemantics};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `CookieAccessDelegate`: decides which access semantics and which
/// exceptions apply to a cookie or a URL.
pub trait CookieAccessDelegate {
    /// `ShouldTreatUrlAsTrustworthy`: whether `url` may access secure cookies
    /// even though it is not secure by default. The default is false.
    fn should_treat_url_as_trustworthy(&self, _url: &GURL) -> bool {
        false
    }

    /// `GetAccessSemantics`: the access semantics for `cookie`, based on its
    /// domain.
    fn get_access_semantics(&self, cookie: &CanonicalCookie) -> CookieAccessSemantics;

    /// `GetScopeSemantics`: the scope semantics for `domain`.
    fn get_scope_semantics(&self, domain: &str) -> CookieScopeSemantics;

    /// `ShouldIgnoreSameSiteRestrictions`: whether a cookie is attached whatever
    /// its SameSite value is, for this request context.
    fn should_ignore_same_site_restrictions(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_level_origin: &Origin,
    ) -> bool;
}
