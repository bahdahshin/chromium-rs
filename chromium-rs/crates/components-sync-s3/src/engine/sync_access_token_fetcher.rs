// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_access_token_fetcher.h`.

use components_signin_s1::access_token_info::AccessTokenInfo;

/// `SyncAccessTokenFetcher`.
pub trait SyncAccessTokenFetcher {
    /// `FetchAccessToken`: calls `callback` with the token, when it is fetched.
    fn fetch_access_token(&mut self, callback: Box<dyn FnOnce(AccessTokenInfo)>);
}
