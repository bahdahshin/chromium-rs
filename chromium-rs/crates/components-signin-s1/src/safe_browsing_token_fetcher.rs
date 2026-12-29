// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/safe_browsing_token_fetcher.h`.
//!
//! The access token is text, as it is sent in an HTTP header.

/// The callback that receives an access token.
pub type Callback = Box<dyn FnOnce(&str)>;

/// Fetches an OAuth access token for Safe Browsing requests.
pub trait SafeBrowsingTokenFetcher {
    /// `Start`: calls `callback` with a token, now or later.
    fn start(&mut self, callback: Callback);

    /// `OnInvalidAccessToken`: the token was identified as invalid, so the
    /// embedder can act on it.
    fn on_invalid_access_token(&mut self, invalid_access_token: &str);
}
