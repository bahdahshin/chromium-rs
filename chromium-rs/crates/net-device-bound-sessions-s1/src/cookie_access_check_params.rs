// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/cookie_access_check_params.h`.

use url_s3::origin::Origin;

/// `CookieAccessCheckParams`: the two origins passed to the
/// `SessionService::CookieAccessCallback`, so that they are not mixed up. The
/// origins are borrowed, as the C++ `raw_ref`s are.
#[derive(Clone, Copy, Debug)]
pub struct CookieAccessCheckParams<'a> {
    pub provider_origin: &'a Origin,
    pub relying_party_origin: &'a Origin,
}
