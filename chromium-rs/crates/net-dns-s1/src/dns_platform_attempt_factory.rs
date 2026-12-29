// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/dns_platform_attempt_factory.h.
//!
//! `DnsAttempt` (net/dns/dns_attempt.h) is not in this crate. The factory
//! returns it through the associated type `Attempt`, which is normally
//! `dyn DnsAttempt`.

use net_base_s3::network_handle::NetworkHandle;
use net_extras_s1::net_log_with_source::NetLogWithSource;

/// `net::DnsPlatformAttemptFactory`: creates DnsAttempt objects for
/// DnsTransactionFactory::AttemptMode::kPlatform.
pub trait DnsPlatformAttemptFactory {
    /// The attempt type, normally `dyn DnsAttempt`.
    type Attempt: ?Sized;

    /// `CreateDnsPlatformAttempt`.
    /// - `server_index` is unused. Platform attempts cannot choose the DNS
    ///   server; it is only kept for the retry logic of DnsAttempt and
    ///   DnsTransaction.
    /// - `hostname` is the hostname to resolve, in DNS wire format.
    /// - `dns_query_type` is the DNS query type to use.
    /// - `target_network` is the network that the attempt targets.
    /// - `parent_net_log` is the NetLog of the calling code.
    fn create_dns_platform_attempt(
        &self,
        server_index: usize,
        hostname: &[u8],
        dns_query_type: u16,
        target_network: NetworkHandle,
        parent_net_log: &NetLogWithSource<'_>,
    ) -> Box<Self::Attempt>;
}
