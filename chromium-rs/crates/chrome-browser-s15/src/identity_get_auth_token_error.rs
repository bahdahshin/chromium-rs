// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/identity/identity_get_auth_token_error.{h,cc}`.

use std::fmt;

use crate::identity_constants;

/// `IdentityGetAuthTokenError::State`. The values are persisted to logs, and
/// the deprecated values are not used again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    None = 0,
    InvalidClientId = 1,
    EmptyScopes = 2,
    MintTokenAuthFailure = 5,
    GetAccessTokenAuthFailure = 6,
    NoGrant = 8,
    GaiaConsentInteractionRequired = 9,
    GaiaConsentInteractionAlreadyRunning = 10,
    RemoteConsentFlowRejected = 13,
    UserNotSignedIn = 14,
    NotAllowlistedInPublicSession = 15,
    SignInFailed = 16,
    RemoteConsentUserNotSignedIn = 17,
    UserNonPrimary = 18,
    RemoteConsentUserNonPrimary = 19,
    BrowserSigninNotAllowed = 20,
    OffTheRecord = 22,
    RemoteConsentPageLoadFailure = 24,
    InvalidConsentResult = 26,
    InteractivityDenied = 28,
    CannotCreateWindow = 29,
    BrowserContextShutDown = 30,
    SetRemoteConsentResolutionCookiesFailed = 31,
}

impl State {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::SetRemoteConsentResolutionCookiesFailed;
}

/// `IdentityGetAuthTokenError`: the state of a failed `identity.getAuthToken`
/// call, and the message for the developer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentityGetAuthTokenError {
    state: State,
    error_message: String,
}

impl IdentityGetAuthTokenError {
    /// `FromMintTokenAuthError`: a `MintTokenAuthFailure` with `error_message`.
    pub fn from_mint_token_auth_error(error_message: &str) -> Self {
        Self::with_message(State::MintTokenAuthFailure, error_message)
    }

    /// `FromGetAccessTokenAuthError`: a `GetAccessTokenAuthFailure` with
    /// `error_message`.
    pub fn from_get_access_token_auth_error(error_message: &str) -> Self {
        Self::with_message(State::GetAccessTokenAuthFailure, error_message)
    }

    /// `IdentityGetAuthTokenError(State)`: an error with no message.
    pub fn new(state: State) -> Self {
        Self::with_message(state, "")
    }

    fn with_message(state: State, error_message: &str) -> Self {
        Self {
            state,
            error_message: error_message.to_owned(),
        }
    }

    /// `state()`.
    pub fn state(&self) -> State {
        self.state
    }
}

/// `IdentityGetAuthTokenError()`: a `State::None` error.
impl Default for IdentityGetAuthTokenError {
    fn default() -> Self {
        Self::new(State::None)
    }
}

/// `ToString()`: the message that `chrome.runtime.lastError` shows.
impl fmt::Display for IdentityGetAuthTokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text: String = match self.state {
            State::None => String::new(),
            State::InvalidClientId => identity_constants::INVALID_CLIENT_ID.to_owned(),
            State::EmptyScopes => identity_constants::INVALID_SCOPES.to_owned(),
            State::MintTokenAuthFailure | State::GetAccessTokenAuthFailure => {
                format!("{}{}", identity_constants::AUTH_FAILURE, self.error_message)
            }
            State::NoGrant
            | State::GaiaConsentInteractionRequired
            | State::GaiaConsentInteractionAlreadyRunning => {
                identity_constants::NO_GRANT.to_owned()
            }
            State::RemoteConsentFlowRejected => identity_constants::USER_REJECTED.to_owned(),
            State::UserNotSignedIn
            | State::NotAllowlistedInPublicSession
            | State::SignInFailed
            | State::RemoteConsentUserNotSignedIn => {
                identity_constants::USER_NOT_SIGNED_IN.to_owned()
            }
            State::UserNonPrimary | State::RemoteConsentUserNonPrimary => {
                identity_constants::USER_NON_PRIMARY.to_owned()
            }
            State::BrowserSigninNotAllowed => {
                identity_constants::BROWSER_SIGNIN_NOT_ALLOWED.to_owned()
            }
            State::OffTheRecord => identity_constants::OFF_THE_RECORD.to_owned(),
            State::RemoteConsentPageLoadFailure => identity_constants::PAGE_LOAD_FAILURE.to_owned(),
            State::InvalidConsentResult => identity_constants::INVALID_CONSENT_RESULT.to_owned(),
            State::InteractivityDenied => {
                identity_constants::GET_AUTH_TOKEN_INTERACTIVITY_DENIED_ERROR.to_owned()
            }
            State::CannotCreateWindow => identity_constants::CANNOT_CREATE_WINDOW.to_owned(),
            State::BrowserContextShutDown => {
                identity_constants::BROWSER_CONTEXT_SHUT_DOWN.to_owned()
            }
            State::SetRemoteConsentResolutionCookiesFailed => {
                identity_constants::CANNOT_SET_REMOTE_CONSENT_RESOLUTION_COOKIES.to_owned()
            }
        };
        f.write_str(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_none_with_empty_text() {
        let error = IdentityGetAuthTokenError::default();
        assert_eq!(error.state(), State::None);
        assert_eq!(error.to_string(), "");
    }

    #[test]
    fn auth_failures_keep_their_message() {
        let mint = IdentityGetAuthTokenError::from_mint_token_auth_error("bad token");
        assert_eq!(mint.state(), State::MintTokenAuthFailure);
        assert_eq!(mint.to_string(), "OAuth2 request failed: bad token");

        let access = IdentityGetAuthTokenError::from_get_access_token_auth_error("denied");
        assert_eq!(access.state(), State::GetAccessTokenAuthFailure);
        assert_eq!(access.to_string(), "OAuth2 request failed: denied");
    }

    #[test]
    fn states_map_to_their_messages() {
        let cases = [
            (State::InvalidClientId, "Invalid OAuth2 Client ID."),
            (State::EmptyScopes, "Invalid OAuth2 scopes."),
            (State::GaiaConsentInteractionAlreadyRunning, "OAuth2 not granted or revoked."),
            (State::RemoteConsentFlowRejected, "The user did not approve access."),
            (State::SignInFailed, "The user is not signed in."),
            (State::RemoteConsentUserNonPrimary, "Only the primary user account is allowed"),
            (State::BrowserSigninNotAllowed, "The user turned off browser signin"),
            (State::OffTheRecord, "Identity API is disabled in incognito windows."),
            (State::RemoteConsentPageLoadFailure, "Authorization page could not be loaded."),
            (State::InvalidConsentResult, "Returned an invalid consent result."),
            (
                State::InteractivityDenied,
                "User interaction blocked due to user inactivity.",
            ),
            (State::CannotCreateWindow, "Couldn't create a browser window to display an authorization page."),
            (State::BrowserContextShutDown, "The browser context has been shut down"),
            (
                State::SetRemoteConsentResolutionCookiesFailed,
                "Couldn't set up remote consent resolution cookies to display an authorization page",
            ),
        ];
        for (state, text) in cases {
            assert_eq!(
                IdentityGetAuthTokenError::new(state).to_string(),
                text,
                "{state:?}"
            );
        }
    }

    #[test]
    fn state_values_match_the_logged_numbers() {
        assert_eq!(State::MintTokenAuthFailure as i32, 5);
        assert_eq!(State::SetRemoteConsentResolutionCookiesFailed as i32, 31);
    }
}
