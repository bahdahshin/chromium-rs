// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_ai/phosphor/data_types.h`.

use chromium_base::time::Time;

/// The result of a fetch of tokens from the auth token server. The values are
/// persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GetAuthnTokensResult {
    /// The request succeeded and resulted in new tokens.
    Success = 0,
    /// No primary account is set.
    FailedNoAccount = 1,
    /// The primary account is not eligible.
    FailedNotEligible = 2,
    /// Deprecated in favor of `FailedOAuthTokenTransient` and
    /// `FailedOAuthTokenPersistent`.
    FailedOAuthTokenDeprecated = 3,
    /// BSA failed with status 400.
    FailedBsa400 = 4,
    /// BSA failed with status 401.
    FailedBsa401 = 5,
    /// BSA failed with status 403.
    FailedBsa403 = 6,
    /// Any other issue calling BSA.
    FailedBsaOther = 7,
    /// A transient failure fetching an OAuth token for the primary account.
    FailedOAuthTokenTransient = 8,
    /// A persistent failure fetching an OAuth token for the primary account.
    FailedOAuthTokenPersistent = 9,
    /// The refresh token of the primary account is in an error state.
    FailedAccountInErrorState = 10,
}

/// A blind-signed auth token for PrivateAI proxies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlindSignedAuthToken {
    /// The token value. It is binary data.
    pub token: Vec<u8>,
    /// The encoded extensions of the token. It is binary data.
    pub encoded_extensions: Vec<u8>,
    /// The expiration time of the token.
    pub expiration: Time,
}
