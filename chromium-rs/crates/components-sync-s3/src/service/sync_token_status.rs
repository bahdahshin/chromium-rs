// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/sync_token_status.h`.

use chromium_base::time::Time;
use components_sync_s1::engine::connection_status::ConnectionStatus;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

impl Default for SyncTokenStatus {
    /// The default of the C++ struct: no connection attempt, no token, and no
    /// error.
    fn default() -> Self {
        Self {
            connection_status_update_time: Time::default(),
            connection_status: ConnectionStatus::NotAttempted,
            token_request_time: Time::default(),
            token_response_time: Time::default(),
            last_get_token_error: GoogleServiceAuthError::default(),
            has_token: false,
            next_token_request_time: Time::default(),
        }
    }
}

/// `SyncTokenStatus`: the state of the sync connection and of the OAuth2 token.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncTokenStatus {
    /// The time of the last change of the connection status.
    pub connection_status_update_time: Time,
    /// The sync server connection status that the engine reports.
    pub connection_status: ConnectionStatus,
    /// The last time that an OAuth2 access token was requested.
    pub token_request_time: Time,
    /// The last time that a response was received, successful or not.
    pub token_response_time: Time,
    /// The error of the last token request, or no error if it succeeded.
    pub last_get_token_error: GoogleServiceAuthError,
    /// Whether an OAuth2 access token is held.
    pub has_token: bool,
    /// The time of the next scheduled token request. Null if none is scheduled.
    pub next_token_request_time: Time,
}
