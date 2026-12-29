// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/load_timing_info.h` and `net/base/load_timing_info.cc`.
//!
//! The times are `TimeTicks` for the points where a request blocks on an
//! event, except `request_start_time`, which is a wall clock `Time`. A time
//! that did not happen is the null value of the type.

use chromium_base::time::{Time, TimeTicks};
use net_log_s1::net_log_source::NetLogSource;

/// `net::LoadTimingInfo::ConnectTiming`: the events of establishing a
/// connection. They are set by the connect jobs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectTiming {
    /// The time spent looking up the host's DNS address. Null for requests
    /// that used proxies, and for SOCKS4 proxies.
    pub domain_lookup_start: TimeTicks,
    pub domain_lookup_end: TimeTicks,
    /// The time spent establishing the connection, including proxy connects,
    /// queue waits, TCP and SSL. Not the proxy resolution or the DNS lookup.
    pub connect_start: TimeTicks,
    pub connect_end: TimeTicks,
    /// The SSL handshake to the final destination. Null for non-HTTPS.
    pub ssl_start: TimeTicks,
    pub ssl_end: TimeTicks,
}

/// `net::LoadTimingInfo`: the timing of a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadTimingInfo {
    /// True if the socket was reused. Then the DNS, connect and SSL times are
    /// null.
    pub socket_reused: bool,
    /// A unique socket ID, for requests served by the same socket. 0 when
    /// there is no socket.
    pub socket_log_id: u32,
    /// The wall clock start of the request.
    pub request_start_time: Time,
    /// Corresponds to `fetchStart` in Resource Timing.
    pub request_start: TimeTicks,
    /// Before the ServiceWorker static routing API matches the request.
    pub service_worker_router_evaluation_start: TimeTicks,
    /// Before the ServiceWorker static routing API looks up the cache storage.
    pub service_worker_cache_lookup_start: TimeTicks,
    /// Before the ServiceWorker starts. Empty if the response was not provided
    /// by the ServiceWorker.
    pub service_worker_start_time: TimeTicks,
    /// Before the fetch event is dispatched in the ServiceWorker.
    pub service_worker_ready_time: TimeTicks,
    /// When the fetch event handler started running in the ServiceWorker.
    pub service_worker_fetch_start: TimeTicks,
    /// When the `respondWith` promise of the fetch event was settled.
    pub service_worker_respond_with_settled: TimeTicks,
    /// The time spent determining which proxy to use. Null without a PAC.
    pub proxy_resolve_start: TimeTicks,
    pub proxy_resolve_end: TimeTicks,
    pub connect_timing: ConnectTiming,
    /// When sending the HTTP request started and ended.
    pub send_start: TimeTicks,
    pub send_end: TimeTicks,
    /// When the first and last bytes of the HTTP headers were received. The
    /// first may be the first byte of an informational (1xx) response.
    pub receive_headers_start: TimeTicks,
    pub receive_headers_end: TimeTicks,
    /// When the first byte of the non-informational (non-1xx) headers arrived.
    pub receive_non_informational_headers_start: TimeTicks,
    /// When the first 103 Early Hints response arrived.
    pub first_early_hints_time: TimeTicks,
    /// When a server push started and ended. `push_end` is null while the
    /// stream is still open.
    pub push_start: TimeTicks,
    pub push_end: TimeTicks,
}

impl Default for LoadTimingInfo {
    /// `LoadTimingInfo::LoadTimingInfo()`: the socket ID is the invalid
    /// NetLog source ID, and every time is null.
    fn default() -> Self {
        LoadTimingInfo {
            socket_reused: false,
            socket_log_id: NetLogSource::INVALID_ID,
            request_start_time: Time::default(),
            request_start: TimeTicks::default(),
            service_worker_router_evaluation_start: TimeTicks::default(),
            service_worker_cache_lookup_start: TimeTicks::default(),
            service_worker_start_time: TimeTicks::default(),
            service_worker_ready_time: TimeTicks::default(),
            service_worker_fetch_start: TimeTicks::default(),
            service_worker_respond_with_settled: TimeTicks::default(),
            proxy_resolve_start: TimeTicks::default(),
            proxy_resolve_end: TimeTicks::default(),
            connect_timing: ConnectTiming::default(),
            send_start: TimeTicks::default(),
            send_end: TimeTicks::default(),
            receive_headers_start: TimeTicks::default(),
            receive_headers_end: TimeTicks::default(),
            receive_non_informational_headers_start: TimeTicks::default(),
            first_early_hints_time: TimeTicks::default(),
            push_start: TimeTicks::default(),
            push_end: TimeTicks::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_invalid_socket_and_null_times() {
        let info = LoadTimingInfo::default();
        assert_eq!(info.socket_log_id, NetLogSource::INVALID_ID);
        assert!(!info.socket_reused);
        assert_eq!(info.connect_timing, ConnectTiming::default());
    }
}
