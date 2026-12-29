// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/base/bound_session_oauth_multilogin_delegate.h`.
//!
//! `OAuthMultiloginResult` is not in this crate, so the delegate is generic over
//! the result type `R`.

use url_s2::gurl::GURL;

/// Processes the bound sessions around a multilogin.
pub trait BoundSessionOAuthMultiLoginDelegate<R: ?Sized> {
    /// Returns a list of (site_url, session_id) pairs for all sessions.
    fn get_all_sessions(&self) -> Vec<(GURL, String)>;

    /// Processes the bound sessions in `result`, before setting cookies.
    /// The caller must call `on_cookies_set` afterwards.
    fn before_set_cookies(&mut self, result: &R);

    /// Resumes cookie rotation. The caller must call `before_set_cookies` first.
    fn on_cookies_set(&mut self);
}
