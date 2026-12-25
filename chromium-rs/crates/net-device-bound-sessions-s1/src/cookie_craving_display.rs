// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/cookie_craving_display.h` and
//! `cookie_craving_display.cc`.

use net_cookies_s2::cookie_constants::CookieSameSite;

/// `CookieCravingDisplay`: a display-friendly version of a `CookieCraving`, used
/// for DevTools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CookieCravingDisplay {
    pub name: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: CookieSameSite,
}

impl CookieCravingDisplay {
    /// `CookieCravingDisplay(name, domain, path, secure, http_only, same_site)`.
    pub fn new(
        name: String,
        domain: String,
        path: String,
        secure: bool,
        http_only: bool,
        same_site: CookieSameSite,
    ) -> Self {
        Self {
            name,
            domain,
            path,
            secure,
            http_only,
            same_site,
        }
    }
}

impl Default for CookieCravingDisplay {
    fn default() -> Self {
        Self {
            name: String::new(),
            domain: String::new(),
            path: String::new(),
            secure: false,
            http_only: false,
            same_site: CookieSameSite::Unspecified,
        }
    }
}
