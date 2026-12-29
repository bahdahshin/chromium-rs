// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_access_params.h` and `cookie_access_params.cc`.

use crate::cookie_constants::{CookieAccessSemantics, CookieScopeSemantics};

/// `net::CookieAccessParams`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CookieAccessParams {
    pub access_semantics: CookieAccessSemantics,
    pub scope_semantics: CookieScopeSemantics,
    pub delegate_treats_url_as_trustworthy: bool,
}
