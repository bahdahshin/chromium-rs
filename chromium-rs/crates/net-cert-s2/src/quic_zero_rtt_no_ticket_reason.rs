// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/quic_zero_rtt_no_ticket_reason.h`.

/// Why a QUIC connection had no 0-RTT session ticket,
/// `QuicZeroRttNoTicketReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuicZeroRttNoTicketReason {
    /// `kOther`.
    Other = 0,
    /// `kColdStart`.
    ColdStart = 1,
}

impl QuicZeroRttNoTicketReason {
    /// `kMaxValue`, the largest value of the enum.
    pub const MAX_VALUE: QuicZeroRttNoTicketReason = QuicZeroRttNoTicketReason::ColdStart;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_value_is_cold_start() {
        assert_eq!(
            QuicZeroRttNoTicketReason::MAX_VALUE,
            QuicZeroRttNoTicketReason::ColdStart
        );
        assert_eq!(QuicZeroRttNoTicketReason::Other as i32, 0);
    }
}
