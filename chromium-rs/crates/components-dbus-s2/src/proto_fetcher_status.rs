// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/supervised_user/core/browser/proto_fetcher_status.h`
//! and `.cc`.
//!
//! The C++ static constructors `HttpStatusOrNetError` and
//! `GoogleServiceAuthError` have the names of the accessors, which Rust does
//! not allow. They are [`ProtoFetcherStatus::from_http_status_or_net_error`]
//! and [`ProtoFetcherStatus::from_google_service_auth_error`].

use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_http_s1::http_status_code::HttpStatusCode;

/// The state of a fetch, as `ProtoFetcherStatus::State`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    Ok = 0,
    GoogleServiceAuthError = 1,
    HttpStatusOrNetError = 2,
    InvalidResponse = 3,
    /// Not signalled by this fetcher itself, but might be used by callers.
    DataError = 4,
}

/// The largest value of [`State`], as `State::kMaxValue`.
pub const STATE_MAX_VALUE: State = State::DataError;

/// A net error (negative) or an HTTP status code, as the C++
/// `base::StrongAlias<HttpStatusOrNetErrorTag, int>`. Zero is no error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HttpStatusOrNetErrorType(i32);

impl HttpStatusOrNetErrorType {
    /// Creates the value.
    pub fn new(value: i32) -> Self {
        Self(value)
    }

    /// Returns the value.
    pub fn value(self) -> i32 {
        self.0
    }
}

/// The status of a fetch of a proto.
#[derive(Clone, Debug)]
pub struct ProtoFetcherStatus {
    state: State,
    /// Meaningful if `state` is [`State::HttpStatusOrNetError`].
    http_status_or_net_error: HttpStatusOrNetErrorType,
    google_service_auth_error: GoogleServiceAuthError,
}

impl ProtoFetcherStatus {
    /// Creates a status with a state that is not an error with a value.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the state is [`State::GoogleServiceAuthError`],
    /// which needs the error, as the C++ `DCHECK_NE` does.
    fn with_state(state: State) -> Self {
        debug_assert_ne!(state, State::GoogleServiceAuthError);
        Self {
            state,
            http_status_or_net_error: HttpStatusOrNetErrorType::default(),
            google_service_auth_error: GoogleServiceAuthError::default(),
        }
    }

    fn with_http_status_or_net_error(value: HttpStatusOrNetErrorType) -> Self {
        Self {
            state: State::HttpStatusOrNetError,
            http_status_or_net_error: value,
            google_service_auth_error: GoogleServiceAuthError::default(),
        }
    }

    fn with_google_service_auth_error(state: State, error: GoogleServiceAuthError) -> Self {
        Self {
            state,
            http_status_or_net_error: HttpStatusOrNetErrorType::default(),
            google_service_auth_error: error,
        }
    }

    /// Returns a status without an error.
    pub fn ok() -> Self {
        Self::with_state(State::Ok)
    }

    /// Returns a status with the Google service authentication `error`.
    pub fn from_google_service_auth_error(error: GoogleServiceAuthError) -> Self {
        Self::with_google_service_auth_error(State::GoogleServiceAuthError, error)
    }

    /// Returns a status with a net error (negative) or an HTTP status code. The
    /// default is 0, which is no error.
    pub fn from_http_status_or_net_error(value: i32) -> Self {
        Self::with_http_status_or_net_error(HttpStatusOrNetErrorType::new(value))
    }

    /// Returns a status for a response that could not be parsed.
    pub fn invalid_response() -> Self {
        Self::with_state(State::InvalidResponse)
    }

    /// Returns true if the status has no error.
    pub fn is_ok(&self) -> bool {
        self.state == State::Ok
    }

    /// Returns true if the error may go away when the request is retried.
    pub fn is_transient_error(&self) -> bool {
        match self.state {
            State::HttpStatusOrNetError => {
                self.http_status_or_net_error.value() != HttpStatusCode::HTTP_UNAUTHORIZED.0
            }
            State::GoogleServiceAuthError => self.google_service_auth_error.is_transient_error(),
            _ => false,
        }
    }

    /// Returns true if the error does not go away when the request is retried.
    pub fn is_persistent_error(&self) -> bool {
        match self.state {
            State::InvalidResponse | State::DataError => true,
            State::GoogleServiceAuthError => self.google_service_auth_error.is_persistent_error(),
            State::HttpStatusOrNetError => {
                self.http_status_or_net_error.value() == HttpStatusCode::HTTP_UNAUTHORIZED.0
            }
            State::Ok => false,
        }
    }

    /// Returns the status as text, as `ToString()` does.
    pub fn to_string_text(&self) -> String {
        match self.state {
            State::Ok => "ProtoFetcherStatus::OK".to_string(),
            State::GoogleServiceAuthError => format!(
                "ProtoFetcherStatus::GOOGLE_SERVICE_AUTH_ERROR: {}",
                self.google_service_auth_error
            ),
            State::HttpStatusOrNetError => format!(
                "ProtoFetcherStatus::HTTP_STATUS_OR_NET_ERROR: {}",
                self.http_status_or_net_error.value()
            ),
            State::InvalidResponse => "ProtoFetcherStatus::INVALID_RESPONSE".to_string(),
            State::DataError => "ProtoFetcherStatus::DATA_ERROR".to_string(),
        }
    }

    /// Returns the state.
    pub fn state(&self) -> State {
        self.state
    }

    /// Returns the net error or HTTP status code. It is meaningful only for
    /// [`State::HttpStatusOrNetError`].
    pub fn http_status_or_net_error(&self) -> HttpStatusOrNetErrorType {
        self.http_status_or_net_error
    }

    /// Returns the Google service authentication error.
    pub fn google_service_auth_error(&self) -> GoogleServiceAuthError {
        self.google_service_auth_error.clone()
    }
}
