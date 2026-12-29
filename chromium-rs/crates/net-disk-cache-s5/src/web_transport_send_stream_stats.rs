// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/web_transport_send_stream_stats.h`.
//!
//! The `operator<<` that the header declares is defined in
//! `net/quic/web_transport_client.cc`, a file of no slice. It is ported here
//! as the [`std::fmt::Display`] implementation, with the same text.

use std::fmt;

/// `WebTransportSendStreamStats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WebTransportSendStreamStats {
    pub bytes_sent: u64,
    pub bytes_acknowledged: u64,
}

/// The `operator<<` of `net/quic/web_transport_client.cc`: writes
/// `{bytes_sent: N, bytes_acknowledged: M}`.
impl fmt::Display for WebTransportSendStreamStats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{bytes_sent: {}, bytes_acknowledged: {}}}",
            self.bytes_sent, self.bytes_acknowledged
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_matches_the_cpp_stream_output() {
        let stats = WebTransportSendStreamStats {
            bytes_sent: 1234,
            bytes_acknowledged: 99,
        };
        assert_eq!(
            "{bytes_sent: 1234, bytes_acknowledged: 99}",
            stats.to_string()
        );
        assert_eq!(
            "{bytes_sent: 0, bytes_acknowledged: 0}",
            WebTransportSendStreamStats::default().to_string()
        );
        assert_eq!(
            stats,
            WebTransportSendStreamStats {
                bytes_sent: 1234,
                bytes_acknowledged: 99,
            }
        );
    }
}
