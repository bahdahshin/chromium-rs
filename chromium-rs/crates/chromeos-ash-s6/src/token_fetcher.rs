// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/token_fetcher.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

use crate::token_data_wrapper::TokenDataWrapper;

/// `ash::babelorca::TokenFetcher::TokenFetchCallback`. `None` means the fetch
/// failed.
pub type TokenFetchCallback = Box<dyn FnOnce(Option<TokenDataWrapper>)>;

/// `ash::babelorca::TokenFetcher`.
pub trait TokenFetcher {
    /// `FetchToken`: calls `callback` with the response.
    fn fetch_token(&mut self, callback: TokenFetchCallback);
}
