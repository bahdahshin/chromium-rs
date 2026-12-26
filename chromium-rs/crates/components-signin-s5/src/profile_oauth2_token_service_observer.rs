// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/profile_oauth2_token_service_observer.h`.
//!
//! `base::CheckedObserver` is not modeled here: the observer is a trait with
//! default methods, which do nothing, as the C++ virtual methods do. The
//! iOS-only methods are left out.

use components_signin_s2::signin_metrics::SourceForRefreshTokenOperation;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// `ProfileOAuth2TokenServiceObserver`. Every method has the empty default body
/// of the C++.
pub trait ProfileOAuth2TokenServiceObserver {
    /// Called whenever a new login-scoped refresh token is available for
    /// `account_id`. Any pending token request is canceled and needs to be
    /// retried.
    fn on_refresh_token_available(&mut self, account_id: &CoreAccountId) {
        let _ = account_id;
    }

    /// Called whenever the login-scoped refresh token becomes unavailable for
    /// `account_id`.
    fn on_refresh_token_revoked(&mut self, account_id: &CoreAccountId) {
        let _ = account_id;
    }

    /// Called after all refresh tokens are loaded during startup.
    fn on_refresh_tokens_loaded(&mut self) {}

    /// Sent after a batch of refresh token changes.
    fn on_end_batch_changes(&mut self) {}

    /// Called when the authentication error state for `account_id` has changed.
    fn on_auth_error_changed(
        &mut self,
        account_id: &CoreAccountId,
        auth_error: &GoogleServiceAuthError,
        source: SourceForRefreshTokenOperation,
    ) {
        let _ = (account_id, auth_error, source);
    }
}
