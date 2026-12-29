// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/gaia_auth_consumer.h` and `.cc`.

use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// `GaiaAuthConsumer::ClientOAuthResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientOAuthResult {
    /// OAuth2 refresh token. Used to mint new access tokens when needed.
    pub refresh_token: String,
    /// OAuth2 access token. Token to pass to endpoints that require oauth2
    /// authentication.
    pub access_token: String,
    /// The lifespan of `access_token` in seconds.
    pub expires_in_secs: i32,
    /// Whether the authenticated user is in advanced protection program.
    pub is_under_advanced_protection: bool,
    /// Whether the refresh token is bound to key.
    pub is_bound_to_key: bool,
    /// Authenticated Gaia ID (`sub` claim) extracted from the ID token, if
    /// present and valid.
    pub gaia_id: Option<GaiaId>,
}

impl ClientOAuthResult {
    /// `ClientOAuthResult(refresh_token, access_token, expires_in_secs, ...)`.
    pub fn new(
        refresh_token: &str,
        access_token: &str,
        expires_in_secs: i32,
        is_under_advanced_protection: bool,
        is_bound_to_key: bool,
        gaia_id: Option<GaiaId>,
    ) -> Self {
        Self {
            refresh_token: refresh_token.to_owned(),
            access_token: access_token.to_owned(),
            expires_in_secs,
            is_under_advanced_protection,
            is_bound_to_key,
            gaia_id,
        }
    }
}

/// `GaiaAuthConsumer::TokenRevocationStatus`. Possible server responses to a
/// token revocation request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenRevocationStatus {
    /// Token revocation succeeded.
    Success,
    /// Network connection was canceled, no response was received.
    ConnectionCanceled,
    /// Network connection failed, no response was received.
    ConnectionFailed,
    /// Network connection timed out, no response was received.
    ConnectionTimeout,
    /// The token is unknown or invalid.
    InvalidToken,
    /// The request was malformed.
    InvalidRequest,
    /// Internal server error.
    ServerError,
    /// Other error.
    UnknownError,
}

/// `GaiaAuthConsumer::ReAuthProofTokenStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ReAuthProofTokenStatus {
    /// Successful request: used only to control FakeGaia response.
    Success = 0,
    /// Request had invalid format.
    InvalidRequest = 1,
    /// Password was incorrect.
    InvalidGrant = 2,
    /// Unauthorized OAuth client.
    UnauthorizedClient = 3,
    /// Scope of OAuth token was insufficient.
    InsufficientScope = 4,
    /// No credential specified.
    CredentialNotSet = 5,
    /// A network error.
    NetworkError = 6,
    /// Other error.
    UnknownError = 7,
}

/// `GaiaAuthConsumer`. An interface that defines the callbacks for objects
/// that GaiaAuthFetcher can return data to. Every method has an empty default,
/// as the virtual methods in C++ do.
///
/// `OAuthMultiloginResult` is declared only as a forward declaration in the C++
/// header, and its definition is in `gaia_auth_fetcher.h`, which no crate has.
/// The consumer takes it as an associated type.
pub trait GaiaAuthConsumer {
    /// The result of a multilogin, `OAuthMultiloginResult`.
    type OAuthMultiloginResult;

    fn on_client_oauth_code(&self, _auth_code: &str) {}

    fn on_client_oauth_success(&self, _result: &ClientOAuthResult) {}

    fn on_client_oauth_failure(&self, _error: &GoogleServiceAuthError) {}

    fn on_oauth2_revoke_token_completed(&self, _status: TokenRevocationStatus) {}

    /// `data` is the response body, which need not be UTF-8.
    fn on_list_accounts_success(&self, _data: &[u8]) {}

    fn on_list_accounts_failure(&self, _error: &GoogleServiceAuthError) {}

    fn on_oauth_multilogin_finished(&self, _result: &Self::OAuthMultiloginResult) {}

    fn on_log_out_success(&self) {}

    fn on_log_out_failure(&self, _error: &GoogleServiceAuthError) {}

    /// `data` is the response body, which need not be UTF-8.
    fn on_get_check_connection_info_success(&self, _data: &[u8]) {}

    fn on_get_check_connection_info_error(&self, _error: &GoogleServiceAuthError) {}

    fn on_re_auth_proof_token_success(&self, _reauth_proof_token: &str) {}

    fn on_re_auth_proof_token_failure(&self, _error: ReAuthProofTokenStatus) {}
}
