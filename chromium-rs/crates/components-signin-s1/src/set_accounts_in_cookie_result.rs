// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/identity_manager/set_accounts_in_cookie_result.h`.

/// The result of setting the accounts in the cookie jar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SetAccountsInCookieResult {
    Success,
    TransientError,
    PersistentError,
}
