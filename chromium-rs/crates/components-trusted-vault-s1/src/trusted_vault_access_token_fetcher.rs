// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_access_token_fetcher.h`.
//!
//! `signin::AccessTokenInfo` is in `components-signin-s1`, which this crate
//! does not depend on, so the trait takes it as the associated type
//! `AccessTokenInfo`.

use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// `TrustedVaultAccessTokenFetcher::FetchingError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchingError {
    TransientAuthError,
    PersistentAuthError,
    NotPrimaryAccount,
}

/// `TrustedVaultAccessTokenFetcher::AccessTokenInfoOrError`, as a `Result`.
pub type AccessTokenInfoOrError<T> = Result<T, FetchingError>;

/// `TrustedVaultAccessTokenFetcher::TokenCallback`.
pub type TokenCallback<T> = Box<dyn FnOnce(AccessTokenInfoOrError<T>)>;

/// `TrustedVaultAccessTokenFetcher`: fetches access tokens for trusted vault
/// requests.
pub trait TrustedVaultAccessTokenFetcher {
    /// `signin::AccessTokenInfo`.
    type AccessTokenInfo;

    /// `FetchAccessToken`: calls `callback` with the token or the error.
    fn fetch_access_token(
        &mut self,
        account_id: &CoreAccountId,
        callback: TokenCallback<Self::AccessTokenInfo>,
    );

    /// `Clone`: a new fetcher of the same kind.
    fn clone_fetcher(
        &self,
    ) -> Box<dyn TrustedVaultAccessTokenFetcher<AccessTokenInfo = Self::AccessTokenInfo>>;
}
