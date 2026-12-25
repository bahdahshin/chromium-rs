// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the declarations in `net/device_bound_sessions/cookie_craving.h`.
//!
//! `CookieCraving` derives from `CookieBase`. Its methods are defined in
//! `cookie_craving.cc`, which is not in this crate, so only the type is here.

use net_cookies_s1::cookie_base::CookieBase;

/// `CookieCraving`: the need for a certain cookie to be present. It is not a
/// cookie. A real cookie can satisfy it. It has the fields of `CookieBase`, and no
/// value and no expiry date.
#[derive(Clone, Debug)]
pub struct CookieCraving {
    base: CookieBase,
}

impl CookieCraving {
    /// Makes a craving from its base fields. The C++ private constructor that
    /// does this is in `cookie_craving.cc`, which is not in this crate.
    pub fn from_base(base: CookieBase) -> Self {
        Self { base }
    }

    /// The `CookieBase` fields of this craving.
    pub fn base(&self) -> &CookieBase {
        &self.base
    }
}
