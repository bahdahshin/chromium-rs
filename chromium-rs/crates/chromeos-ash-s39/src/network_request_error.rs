// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/network_request_error.h` and
//! `.cc`: the errors of a device sync network request.

use std::fmt;

/// `device_sync::NetworkRequestError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NetworkRequestError {
    /// The device is offline or has issues sending the HTTP request.
    Offline,
    /// The server endpoint could not be found.
    EndpointNotFound,
    /// Authentication error contacting the back end.
    AuthenticationError,
    /// The request was invalid.
    BadRequest,
    /// The server responded, but the response was not formatted correctly.
    ResponseMalformed,
    /// Internal server error.
    InternalServerError,
    /// Unknown result.
    Unknown,
}

/// `operator<<` of `NetworkRequestError`. Writes the text in brackets.
impl fmt::Display for NetworkRequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Offline => "[offline]",
            Self::EndpointNotFound => "[endpoint not found]",
            Self::AuthenticationError => "[authentication error]",
            Self::BadRequest => "[bad request]",
            Self::ResponseMalformed => "[response malformed]",
            Self::InternalServerError => "[internal server error]",
            Self::Unknown => "[unknown]",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_writes_each_error_in_brackets() {
        assert_eq!(NetworkRequestError::Offline.to_string(), "[offline]");
        assert_eq!(
            NetworkRequestError::EndpointNotFound.to_string(),
            "[endpoint not found]"
        );
        assert_eq!(
            NetworkRequestError::AuthenticationError.to_string(),
            "[authentication error]"
        );
        assert_eq!(NetworkRequestError::BadRequest.to_string(), "[bad request]");
        assert_eq!(
            NetworkRequestError::ResponseMalformed.to_string(),
            "[response malformed]"
        );
        assert_eq!(
            NetworkRequestError::InternalServerError.to_string(),
            "[internal server error]"
        );
        assert_eq!(NetworkRequestError::Unknown.to_string(), "[unknown]");
    }
}
