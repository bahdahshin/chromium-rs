// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/account_info_fetcher.h`.

/// `AccountInfoFetcher`: the interface for fetching account information.
/// Fetching does not start until [`AccountInfoFetcher::start`] is called.
pub trait AccountInfoFetcher {
    /// Starts fetching the account information. Call it once: a second call
    /// is not allowed.
    fn start(&mut self);
}
