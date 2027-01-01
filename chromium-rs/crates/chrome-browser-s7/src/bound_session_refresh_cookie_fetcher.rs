// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/signin/bound_session_credentials/bound_session_refresh_cookie_fetcher.{h,cc}`.
//!
//! [`BoundSessionRefreshCookieFetcher`] is the interface of the fetcher. The
//! network request itself is made by an implementation of this trait.
//! `kTrafficAnnotation` is [`TRAFFIC_ANNOTATION`], made with
//! `net_log_s1`'s `define_network_traffic_annotation`.

use std::collections::BTreeSet;
use std::fmt;

use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

/// `BoundSessionRefreshCookieFetcher::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum RefreshResult {
    Success = 0,
    ConnectionError = 1,
    ServerTransientError = 2,
    ServerPersistentError = 3,
    ServerUnexpectedResponse = 4,
    ChallengeRequiredUnexpectedFormat = 5,
    ChallengeRequiredLimitExceeded = 6,
    SignChallengeFailed = 7,
    ChallengeRequiredSessionIdMismatch = 8,
}

impl RefreshResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: RefreshResult = RefreshResult::ChallengeRequiredSessionIdMismatch;

    /// `IsPersistentError()`.
    pub fn is_persistent_error(self) -> bool {
        match self {
            RefreshResult::Success
            | RefreshResult::ConnectionError
            | RefreshResult::ServerTransientError
            | RefreshResult::ServerUnexpectedResponse => false,
            RefreshResult::ServerPersistentError
            | RefreshResult::ChallengeRequiredUnexpectedFormat
            | RefreshResult::ChallengeRequiredLimitExceeded
            | RefreshResult::ChallengeRequiredSessionIdMismatch
            | RefreshResult::SignChallengeFailed => true,
        }
    }

    /// `IsTransientError()`.
    pub fn is_transient_error(self) -> bool {
        matches!(
            self,
            RefreshResult::ConnectionError
                | RefreshResult::ServerTransientError
                | RefreshResult::ServerUnexpectedResponse
        )
    }
}

impl fmt::Display for RefreshResult {
    /// `operator<<`: the text of the result, as in C++.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            RefreshResult::Success => "Cookie rotation request finished with success.",
            RefreshResult::ConnectionError => {
                "Cookie rotation request finished with Connection error."
            }
            RefreshResult::ServerTransientError => {
                "Cookie rotation request finished with Server transient error."
            }
            RefreshResult::ServerPersistentError => {
                "Cookie rotation request finished with Server Persistent error."
            }
            RefreshResult::ServerUnexpectedResponse => {
                "Cookie rotation request didn't set the expected cookies."
            }
            RefreshResult::ChallengeRequiredUnexpectedFormat => {
                "Challenge required unexpected format."
            }
            RefreshResult::ChallengeRequiredLimitExceeded => "Challenge required limit exceeded.",
            RefreshResult::SignChallengeFailed => {
                "Sign challenge failed on cookie rotation request."
            }
            RefreshResult::ChallengeRequiredSessionIdMismatch => {
                "Challenge required session ID mismatch."
            }
        };
        f.write_str(text)
    }
}

/// `BoundSessionRefreshCookieFetcher::Trigger`: why a refresh was requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum RefreshTrigger {
    #[default]
    Other,
    NewSession,
    Startup,
    BlockedRequest,
    CookieExpired,
    PreemptiveRefresh,
    RetryWithBackoff,
    ConnectionChanged,
}

/// Header that carries the challenge in a rotation response.
pub const ROTATION_CHALLENGE_HEADER: &str = "Sec-Session-Google-Challenge";
/// Header that carries the signed challenge response in a rotation request.
pub const ROTATION_CHALLENGE_RESPONSE_HEADER: &str = "Sec-Session-Google-Response";
/// Header that carries debug information of the rotation.
pub const ROTATION_DEBUG_HEADER: &str = "Sec-Session-Google-Rotation-Debug-Info";
/// The unique id of `kTrafficAnnotation`, `gaia_auth_rotate_bound_cookies`.
pub const TRAFFIC_ANNOTATION_UNIQUE_ID: &str = "gaia_auth_rotate_bound_cookies";

/// The proto text of `kTrafficAnnotation`, kept as it is in the C++.
const TRAFFIC_ANNOTATION_PROTO: &str = r##"
        semantics {
          sender: "Chrome - Google authentication API"
          description:
            "This request is used to rotate bound Google authentication "
            "cookies."
          trigger:
            "This request is triggered in a bound session when the bound Google"
            " authentication cookies are soon to expire."
          user_data {
            type: ACCESS_TOKEN
          }
          data: "Request includes cookies and a signed token proving that a"
                " request comes from the same device as was registered before."
          destination: GOOGLE_OWNED_SERVICE
          legacy_api_url: "https://accounts.google.com/RotateBoundCookies"
          internal {
            contacts {
                email: "chrome-signin-team@google.com"
            }
          }
          last_reviewed: "2024-05-30"
        }
        policy {
          cookies_allowed: YES
          cookies_store: "user"
          setting:
             "This feature cannot be disabled in settings, but this request "
             "won't be made unless the user signs in to google.com."
          chrome_policy: {
            BoundSessionCredentialsEnabled {
              BoundSessionCredentialsEnabled: false
            }
          }
        }"##;

/// `BoundSessionRefreshCookieFetcher::kTrafficAnnotation`: the network traffic
/// annotation of the rotation request.
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new(TRAFFIC_ANNOTATION_UNIQUE_ID),
    TRAFFIC_ANNOTATION_PROTO,
);

/// `BoundSessionRefreshCookieFetcher`: fetches the rotation of the bound
/// cookies of a session.
pub trait BoundSessionRefreshCookieFetcher {
    /// Starts the network request to the Gaia rotation endpoint. `callback` is
    /// called with the result on completion. Called at most once per instance.
    fn start(
        &mut self,
        callback: Box<dyn FnOnce(RefreshResult)>,
        sec_session_challenge_response: Option<String>,
    );

    /// Whether the fetcher had received a challenge.
    fn is_challenge_received(&self) -> bool;

    /// The challenge response, if one was made, which is handed over once.
    fn take_sec_session_challenge_response_if_any(&mut self) -> Option<String>;

    /// Names of the cookies that this fetcher did not refresh.
    fn get_non_refreshed_cookie_names(&mut self) -> BTreeSet<String>;

    /// The trigger of this refresh.
    fn get_trigger(&self) -> RefreshTrigger;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistent_and_transient_errors() {
        assert!(!RefreshResult::Success.is_persistent_error());
        assert!(!RefreshResult::ServerUnexpectedResponse.is_persistent_error());
        assert!(RefreshResult::SignChallengeFailed.is_persistent_error());
        assert!(RefreshResult::ServerPersistentError.is_persistent_error());
        assert!(RefreshResult::ConnectionError.is_transient_error());
        assert!(RefreshResult::ServerUnexpectedResponse.is_transient_error());
        assert!(!RefreshResult::ServerPersistentError.is_transient_error());
    }

    #[test]
    fn texts_and_values() {
        assert_eq!(
            RefreshResult::ServerUnexpectedResponse.to_string(),
            "Cookie rotation request didn't set the expected cookies."
        );
        assert_eq!(RefreshResult::MAX_VALUE as i32, 8);
        assert_eq!(
            ROTATION_DEBUG_HEADER,
            "Sec-Session-Google-Rotation-Debug-Info"
        );
    }

    #[test]
    fn traffic_annotation_has_the_unique_id_of_the_cpp() {
        assert_eq!(
            TRAFFIC_ANNOTATION.unique_id_hash_code,
            StringLiteralToHash::new("gaia_auth_rotate_bound_cookies").hash_value
        );
        assert!(TRAFFIC_ANNOTATION_PROTO.contains("cookies_allowed: YES"));
        assert!(TRAFFIC_ANNOTATION_PROTO.contains("last_reviewed: \"2024-05-30\""));
    }
}
