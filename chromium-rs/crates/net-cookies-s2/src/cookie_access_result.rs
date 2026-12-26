// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_access_result.h` and `cookie_access_result.cc`.

use crate::cookie_constants::{
    CookieAccessSemantics, CookieEffectiveSameSite, CookieScopeSemantics,
};
use crate::cookie_inclusion_status::CookieInclusionStatus;

/// `net::CookieAccessResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CookieAccessResult {
    pub status: CookieInclusionStatus,
    pub effective_same_site: CookieEffectiveSameSite,
    pub access_semantics: CookieAccessSemantics,
    pub scope_semantics: CookieScopeSemantics,
    pub is_allowed_to_access_secure_cookies: bool,
}

impl Default for CookieAccessResult {
    fn default() -> Self {
        Self::from(CookieInclusionStatus::default())
    }
}

/// `CookieAccessResult(CookieInclusionStatus)`.
impl From<CookieInclusionStatus> for CookieAccessResult {
    fn from(status: CookieInclusionStatus) -> Self {
        Self {
            status,
            effective_same_site: CookieEffectiveSameSite::Undefined,
            access_semantics: CookieAccessSemantics::Unknown,
            scope_semantics: CookieScopeSemantics::Unknown,
            is_allowed_to_access_secure_cookies: false,
        }
    }
}
