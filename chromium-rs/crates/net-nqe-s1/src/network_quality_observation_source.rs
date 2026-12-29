// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/network_quality_observation_source.h`.

/// `NETWORK_QUALITY_OBSERVATION_SOURCE_MAX`: the number of observation sources.
pub const NETWORK_QUALITY_OBSERVATION_SOURCE_MAX: usize = 9;

/// `NetworkQualityObservationSource`: where an observation was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum NetworkQualityObservationSource {
    /// The observation was taken at the request layer, e.g., a round trip time
    /// is recorded as the time between the request being sent and the first
    /// byte being received.
    Http = 0,
    /// The observation is taken from TCP statistics maintained by the kernel.
    Tcp = 1,
    /// The observation is taken at the QUIC layer.
    Quic = 2,
    /// A previously cached estimate of the metric. The metric was computed at
    /// the HTTP layer.
    HttpCachedEstimate = 3,
    /// Derived from network connection information provided by the platform.
    /// The metric was provided for use at the HTTP layer.
    DefaultHttpFromPlatform = 4,
    /// Came from a Chromium-external source. Deprecated since the external
    /// estimate provider is not currently queried.
    DeprecatedHttpExternalEstimate = 5,
    /// A previously cached estimate of the metric. The metric was computed at
    /// the transport layer.
    TransportCachedEstimate = 6,
    /// Derived from network connection information provided by the platform.
    /// The metric was provided for use at the transport layer.
    DefaultTransportFromPlatform = 7,
    /// Round trip ping latency reported by H2 connections.
    H2Pings = 8,
}

/// `ObservationCategory`: the categories to which an observation source can
/// belong. Each source belongs to one or more of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ObservationCategory {
    /// HTTP RTT observations measure the RTT from this device taken at the HTTP
    /// layer. With an HTTP-layer proxy, they measure the RTT to the proxy.
    Http = 0,
    /// Transport RTT observations measure the RTT from this device taken at the
    /// transport layer. With a transport-layer proxy, they measure the RTT to
    /// the proxy.
    Transport = 1,
    /// End to end RTT observations measure the RTT from this device to the
    /// remote web server. Currently, only QUIC connections provide them.
    EndToEnd = 2,
}

/// `OBSERVATION_CATEGORY_COUNT`: the number of observation categories.
pub const OBSERVATION_CATEGORY_COUNT: usize = 3;
