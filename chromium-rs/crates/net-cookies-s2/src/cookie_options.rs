// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_options.h` and `cookie_options.cc`: how a request may use
//! cookies.

/// `SameSiteCookieContext::ContextType`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContextType {
    #[default]
    CrossSite = 0,
    SameSiteLaxMethodUnsafe = 1,
    SameSiteLax = 2,
    SameSiteStrict = 3,
}

/// `ContextDowngradeType`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContextDowngradeType {
    #[default]
    NoDowngrade = 0,
    StrictToLax = 1,
    StrictToCross = 2,
    LaxToCross = 3,
}

/// `ContextRedirectTypeBug1221316`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContextRedirectTypeBug1221316 {
    #[default]
    Unset = 0,
    NoRedirect = 1,
    CrossSiteRedirect = 2,
    PartialSameSiteRedirect = 3,
    AllSameSiteRedirect = 4,
}

/// `HttpMethod`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HttpMethod {
    #[default]
    Unset = -1,
    Unknown = 0,
    Get = 1,
    Head = 2,
    Post = 3,
    Put = 4,
    Delete = 5,
    Connect = 6,
    Options = 7,
    Trace = 8,
    Patch = 9,
}

/// `SameSiteCookieContext::ContextMetadata`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContextMetadata {
    pub cross_site_redirect_downgrade: ContextDowngradeType,
    pub has_null_initiator: bool,
    pub redirect_type_bug_1221316: ContextRedirectTypeBug1221316,
}

/// `CookieOptions::SameSiteCookieContext`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SameSiteCookieContext {
    pub context: ContextType,
    pub schemeful_context: ContextType,
    pub metadata: ContextMetadata,
    pub schemeful_metadata: ContextMetadata,
}

/// `net::CookieOptions`.
#[derive(Clone, Copy, Debug)]
pub struct CookieOptions {
    pub exclude_httponly: bool,
    pub same_site_cookie_context: SameSiteCookieContext,
    pub update_access_time: bool,
    pub return_excluded_cookies: bool,
}

impl Default for CookieOptions {
    fn default() -> Self {
        Self {
            exclude_httponly: true,
            same_site_cookie_context: SameSiteCookieContext::default(),
            update_access_time: true,
            return_excluded_cookies: false,
        }
    }
}
