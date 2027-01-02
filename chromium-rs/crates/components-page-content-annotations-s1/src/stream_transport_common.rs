// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/public/common.h`.

/// `kTypeUrlPrefix`.
pub const TYPE_URL_PREFIX: &str = "type.googleapis.com/";

/// `MatchesTypeUrl()`: an empty `type_url` matches every message type. Otherwise
/// the URL must start with [`TYPE_URL_PREFIX`] and be followed by
/// `proto_type_name`.
pub fn matches_type_url(type_url: &str, proto_type_name: &str) -> bool {
    type_url.is_empty()
        || type_url
            .strip_prefix(TYPE_URL_PREFIX)
            .is_some_and(|name| name == proto_type_name)
}

/// `PayloadType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayloadType {
    Unspecified = 0,
    Control = 1,
    ExperimentalTriggering = 2,
    Actuation = 3,
    TaskIngress = 4,
    Probe = 5,
}

/// `FactoryId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactoryId {
    Unset = 0,
    Control = 1,
    ExperimentalTriggering = 2,
    SessionStreamRecorder = 3,
    Actuation = 4,
    TaskIngress = 5,
    Probe = 6,
}

/// `MessageDirection`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageDirection {
    /// Server -> Chrome.
    Downstream,
    /// Chrome -> Server.
    Upstream,
}

/// `SendUpstreamMessageError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendUpstreamMessageError {
    ChannelDisconnected,
    BufferFull,
}

/// `StartClientSessionError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartClientSessionError {
    /// The transport channel is disabled, unavailable, or lacks auth/capacity.
    ChannelUnavailable,
    /// Local concurrent session capacity was reached or the session ID is invalid.
    SessionLimitReached,
    /// The server rejected the session ID because it already exists. Callers may
    /// retry with a fresh session ID.
    SessionIdConflict,
    /// A retryable transport or server failure occurred.
    TransientError,
    /// A non-retryable server rejection occurred.
    PermanentError,
}

/// `StartClientSessionErrorFromHttpStatus()`.
///
/// # Panics
///
/// Panics when `http_status_code` is a success status (2xx), as the C++ `CHECK`
/// does: a success is not an error.
pub fn start_client_session_error_from_http_status(
    http_status_code: i32,
) -> StartClientSessionError {
    assert!(
        !(200..300).contains(&http_status_code),
        "a success status is not an error"
    );
    if http_status_code <= 0 {
        return StartClientSessionError::TransientError;
    }
    if http_status_code == 409 {
        return StartClientSessionError::SessionIdConflict;
    }
    if http_status_code == 429 || (500..600).contains(&http_status_code) {
        return StartClientSessionError::TransientError;
    }
    StartClientSessionError::PermanentError
}

/// `InitIngressSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitIngressSource {
    Unspecified = 0,
    FcmPush = 1,
    WatchSessionsStream = 2,
    LocalChromeIngest = 3,
    Glic = 4,
}

impl InitIngressSource {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Glic;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_http_status_to_error() {
        use StartClientSessionError::*;
        assert_eq!(
            TransientError,
            start_client_session_error_from_http_status(-1)
        );
        assert_eq!(
            TransientError,
            start_client_session_error_from_http_status(0)
        );
        assert_eq!(
            PermanentError,
            start_client_session_error_from_http_status(100)
        );
        assert_eq!(
            PermanentError,
            start_client_session_error_from_http_status(302)
        );
        assert_eq!(
            PermanentError,
            start_client_session_error_from_http_status(304)
        );
        assert_eq!(
            PermanentError,
            start_client_session_error_from_http_status(400)
        );
        assert_eq!(
            PermanentError,
            start_client_session_error_from_http_status(401)
        );
        assert_eq!(
            PermanentError,
            start_client_session_error_from_http_status(403)
        );
        assert_eq!(
            PermanentError,
            start_client_session_error_from_http_status(404)
        );
        assert_eq!(
            SessionIdConflict,
            start_client_session_error_from_http_status(409)
        );
        assert_eq!(
            TransientError,
            start_client_session_error_from_http_status(429)
        );
        assert_eq!(
            TransientError,
            start_client_session_error_from_http_status(500)
        );
        assert_eq!(
            TransientError,
            start_client_session_error_from_http_status(502)
        );
        assert_eq!(
            TransientError,
            start_client_session_error_from_http_status(503)
        );
        assert_eq!(
            TransientError,
            start_client_session_error_from_http_status(599)
        );
        assert_eq!(
            PermanentError,
            start_client_session_error_from_http_status(600)
        );
    }

    #[test]
    #[should_panic(expected = "a success status is not an error")]
    fn success_status_is_a_check_failure() {
        let _ = start_client_session_error_from_http_status(204);
    }

    #[test]
    fn type_url_matches() {
        assert!(matches_type_url("", "example.Proto"));
        assert!(matches_type_url(
            "type.googleapis.com/example.Proto",
            "example.Proto"
        ));
        assert!(!matches_type_url("example.Proto", "example.Proto"));
        assert!(!matches_type_url(
            "type.googleapis.com/other.Proto",
            "example.Proto"
        ));
    }

    #[test]
    fn init_ingress_source_max_value() {
        assert_eq!(InitIngressSource::MAX_VALUE, InitIngressSource::Glic);
        assert_eq!(0, InitIngressSource::Unspecified as i32);
    }
}
