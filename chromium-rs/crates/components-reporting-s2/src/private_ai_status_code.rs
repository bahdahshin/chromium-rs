// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_ai/status_code.h`.

/// `private_ai::StatusCode`: the status of a PrivateAI client operation. The
/// values are persisted to logs: do not renumber them or reuse a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum StatusCode {
    /// The request was successful.
    Success = 0,
    /// A non-transient error occurred. The client should not retry the request.
    Error = 1,
    /// Authentication failed, e.g., due to an invalid API key.
    AuthenticationFailed = 2,
    /// A transient network error occurred. The client may retry the request.
    NetworkError = 3,
    /// Attestation failed. The client should not retry the request.
    AttestationFailed = 4,
    /// Handshake or attestation failed. The client should not retry the request.
    HandshakeFailed = 5,
    /// Encryption failed. The client should not retry the request.
    EncryptionFailed = 6,
    /// Decryption failed. The client should not retry the request.
    DecryptionFailed = 7,
    /// Failed to parse the server response.
    ResponseParseError = 8,
    /// The server response did not contain any content.
    NoContent = 9,
    /// The server response did not contain a generate_content_response.
    NoResponse = 10,
    /// The request timed out. The client may retry the request.
    Timeout = 11,
    // 12 is deprecated: it was `kClientAttestationFailed`, replaced by
    // `ClientAttestationFailedRequestNotSent`, `ClientAttestationPresumedRejectedByServer`
    // and `ClientAttestationFailedConnectionAborted`. The value is not reused.
    /// The client is being destroyed before the response is received.
    Destroyed = 13,
    /// The connection is being closed because it has been unused for too long
    /// after creation.
    UnusedConnection = 14,
    /// Failed to create proxy config.
    ProxyConfigFailed = 15,
    /// The connection is closed by the client.
    ConnectionClosedByClient = 16,
    /// Failed to fetch the proxy auth token.
    ProxyTokenFetchFailed = 17,
    /// Unexpected transport error.
    UnexpectedTransportError = 18,
    /// Failed to fetch the client attestation token.
    ClientAttestationTokenFetchFailed = 19,
    /// Failed to decode the client attestation token.
    ClientAttestationTokenDecodeFailed = 20,
    /// The connection was closed by the server.
    ConnectionClosedByServer = 21,
    /// The request was never sent, because client attestation had already failed
    /// on this connection before the request was submitted.
    ClientAttestationFailedRequestNotSent = 22,
    /// The connection was closed by the server before any successful response was
    /// received after the client attestation token was sent. This is presumed to
    /// be a token rejection.
    ClientAttestationPresumedRejectedByServer = 23,
    /// The connection was torn down in response to the presumed rejection above.
    /// Reported for requests that were already in flight at that moment.
    ClientAttestationFailedConnectionAborted = 24,
    /// The user is not signed in or their account is in a persistent error state.
    AccountNotAvailable = 25,
}

impl StatusCode {
    /// `StatusCode::kMaxValue`: the last value.
    pub const MAX_VALUE: StatusCode = StatusCode::AccountNotAvailable;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_enum() {
        assert_eq!(0, StatusCode::Success as i32);
        assert_eq!(25, StatusCode::MAX_VALUE as i32);
        assert_eq!(StatusCode::MAX_VALUE, StatusCode::AccountNotAvailable);
    }
}
