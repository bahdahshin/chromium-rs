// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cookies/static_cookie_policy.h` and `.cc`.
//!
//! `CanAccessCookies` needs the URL functions and the public suffix list, to tell
//! whether a URL is first-party. They are passed in through `CookieEnv`.

use net_base_s2::net_error_list::{ERR_ACCESS_DENIED, OK};
use net_cookies_s1::cookie_util::CookieEnv;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// `StaticCookiePolicy::Type`. The order is persisted in preferences, so it must
/// not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Type {
    /// Do not block any cookie.
    #[default]
    AllowAllCookies = 0,
    /// Block all cookies, third-party or not, from being set or read.
    BlockAllCookies = 1,
    /// Block only third-party cookies from being set or read.
    BlockAllThirdPartyCookies = 2,
}

/// `StaticCookiePolicy`: the user's third-party cookie blocking preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaticCookiePolicy {
    policy_type: Type,
}

impl Default for StaticCookiePolicy {
    /// `StaticCookiePolicy()`: allows all cookies.
    fn default() -> Self {
        Self::new(Type::AllowAllCookies)
    }
}

impl StaticCookiePolicy {
    /// `StaticCookiePolicy(Type type)`.
    pub fn new(policy_type: Type) -> Self {
        Self { policy_type }
    }

    /// `set_type`: sets the policy to enforce. Call it when the preferences change.
    pub fn set_type(&mut self, policy_type: Type) {
        self.policy_type = policy_type;
    }

    /// `type()`.
    pub fn r#type(&self) -> Type {
        self.policy_type
    }

    /// `CanAccessCookies`: `OK` if the cookies of `url` can be read or set in
    /// `site_for_cookies`, else `ERR_ACCESS_DENIED`.
    pub fn can_access_cookies<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
    ) -> i32 {
        match self.policy_type {
            Type::AllowAllCookies => OK,
            Type::BlockAllThirdPartyCookies => {
                if site_for_cookies.is_first_party(env.deps, env.suffixes, url) {
                    OK
                } else {
                    ERR_ACCESS_DENIED
                }
            }
            Type::BlockAllCookies => ERR_ACCESS_DENIED,
        }
    }
}

#[cfg(test)]
#[path = "static_cookie_policy_tests.rs"]
mod tests;
