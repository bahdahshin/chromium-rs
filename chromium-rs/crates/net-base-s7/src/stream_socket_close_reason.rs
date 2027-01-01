// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/stream_socket_close_reason.{h,cc}`.

/// `net::StreamSocketCloseReason`: why a stream socket was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum StreamSocketCloseReason {
    #[default]
    Unspecified = 0,
    CloseAllConnections = 1,
    IpAddressChanged = 2,
    SslConfigChanged = 3,
    CannotUseTcpBasedProtocols = 4,
    SpdySessionCreated = 5,
    QuicSessionCreated = 6,
    UsingExistingSpdySession = 7,
    UsingExistingQuicSession = 8,
    Abort = 9,
    AttemptManagerDraining = 10,
}

/// The largest value of `StreamSocketCloseReason` (`kMaxValue`).
pub const STREAM_SOCKET_CLOSE_REASON_MAX_VALUE: StreamSocketCloseReason =
    StreamSocketCloseReason::AttemptManagerDraining;

/// `StreamSocketCloseReasonToString`: the name that is used in histograms.
pub fn stream_socket_close_reason_to_string(reason: StreamSocketCloseReason) -> &'static str {
    match reason {
        StreamSocketCloseReason::Unspecified => "Unspecified",
        StreamSocketCloseReason::CloseAllConnections => "CloseAllConnections",
        StreamSocketCloseReason::IpAddressChanged => "IpAddressChanged",
        StreamSocketCloseReason::SslConfigChanged => "SslConfigChanged",
        StreamSocketCloseReason::CannotUseTcpBasedProtocols => "CannotUseTcpBasedProtocols",
        StreamSocketCloseReason::SpdySessionCreated => "SpdySessionCreated",
        StreamSocketCloseReason::QuicSessionCreated => "QuicSessionCreated",
        StreamSocketCloseReason::UsingExistingSpdySession => "UsingExistingSpdySession",
        StreamSocketCloseReason::UsingExistingQuicSession => "UsingExistingQuicSession",
        StreamSocketCloseReason::Abort => "Abort",
        StreamSocketCloseReason::AttemptManagerDraining => "AttemptManagerDraining",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enum() {
        assert_eq!(StreamSocketCloseReason::Unspecified as u8, 0);
        assert_eq!(StreamSocketCloseReason::Abort as u8, 9);
        assert_eq!(STREAM_SOCKET_CLOSE_REASON_MAX_VALUE as u8, 10);
    }

    #[test]
    fn to_string_gives_the_histogram_names() {
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::Unspecified),
            "Unspecified"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::CloseAllConnections),
            "CloseAllConnections"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::IpAddressChanged),
            "IpAddressChanged"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::SslConfigChanged),
            "SslConfigChanged"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(
                StreamSocketCloseReason::CannotUseTcpBasedProtocols
            ),
            "CannotUseTcpBasedProtocols"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::SpdySessionCreated),
            "SpdySessionCreated"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::QuicSessionCreated),
            "QuicSessionCreated"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::UsingExistingSpdySession),
            "UsingExistingSpdySession"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::UsingExistingQuicSession),
            "UsingExistingQuicSession"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::Abort),
            "Abort"
        );
        assert_eq!(
            stream_socket_close_reason_to_string(StreamSocketCloseReason::AttemptManagerDraining),
            "AttemptManagerDraining"
        );
    }
}
