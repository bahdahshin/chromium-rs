// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/quic_crypto_client_config_handle.h` and `.cc`.
//!
//! This is an interface. The implementation is elsewhere, so the C++ base
//! constructor and destructor have no Rust counterpart.

use std::cell::RefCell;

use net_cert_s1::quic_context::QuicCryptoClientConfig;
use third_party_api::quiche::QuicServerId;

use crate::quic_zero_rtt_no_ticket_reason::QuicZeroRttNoTicketReason;

/// A handle to a shared QUIC crypto client config,
/// `QuicCryptoClientConfigHandle`.
pub trait QuicCryptoClientConfigHandle {
    /// Returns the config. The config is mutable, so it is in a `RefCell`.
    fn get_config(&self) -> &RefCell<dyn QuicCryptoClientConfig>;

    /// Returns why the last lookup for `server_id` had no 0-RTT ticket, and
    /// clears it. `None` if there is no reason.
    fn take_no_ticket_reason_for_last_lookup(
        &mut self,
        server_id: &QuicServerId,
    ) -> Option<QuicZeroRttNoTicketReason>;
}
