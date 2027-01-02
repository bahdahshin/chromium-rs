// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `signin::IdentityManager` that the stream transport clients
//! call, beyond the calls of `PrimaryAccountAccessTokenFetcher`.

use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s6::primary_account_access_token_fetcher::IdentityManagerForPrimaryFetcher;
use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// The methods of `signin::IdentityManager` that the upstream message client
/// and the OAuth stream delegate call.
pub trait IdentityManagerForStream: IdentityManagerForPrimaryFetcher {
    /// `IdentityManager::HasPrimaryAccount(consent_level)`.
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool;

    /// `IdentityManager::RemoveAccessTokenFromCache(account_id, scopes_consumer,
    /// access_token)`.
    fn remove_access_token_from_cache(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        access_token: &str,
    );
}
