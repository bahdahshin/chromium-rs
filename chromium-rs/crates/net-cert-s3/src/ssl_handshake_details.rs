// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_handshake_details.h`, the kinds of TLS handshake.

/// The kind of a TLS handshake, `SSLHandshakeDetails`. The values are recorded
/// in histograms, so they must not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SSLHandshakeDetails {
    /// TLS 1.2 (or earlier) full handshake (2-RTT)
    TLS12Full = 0,
    /// TLS 1.2 (or earlier) resumption (1-RTT)
    TLS12Resume = 1,
    /// TLS 1.2 full handshake with False Start (1-RTT)
    TLS12FalseStart = 2,
    // 3 was previously used for TLS 1.3 full handshakes with or without HRR.
    // 4 was previously used for TLS 1.3 resumptions with or without HRR.
    /// TLS 1.3 0-RTT handshake (0-RTT)
    TLS13Early = 5,
    /// TLS 1.3 full handshake without HelloRetryRequest (1-RTT)
    TLS13Full = 6,
    /// TLS 1.3 resumption handshake without HelloRetryRequest (1-RTT)
    TLS13Resume = 7,
    /// TLS 1.3 full handshake with HelloRetryRequest (2-RTT)
    TLS13FullWithHelloRetryRequest = 8,
    /// TLS 1.3 resumption handshake with HelloRetryRequest (2-RTT)
    TLS13ResumeWithHelloRetryRequest = 9,
}

/// `SSLHandshakeDetails::kMaxValue`.
pub const SSL_HANDSHAKE_DETAILS_MAX_VALUE: SSLHandshakeDetails =
    SSLHandshakeDetails::TLS13ResumeWithHelloRetryRequest;
