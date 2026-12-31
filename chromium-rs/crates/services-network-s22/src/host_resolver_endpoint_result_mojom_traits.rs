// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/host_resolver_endpoint_result_mojom_traits.{h,cc}`.
//!
//! The IP endpoints and the metadata are read by their own traits, which no
//! crate of this slice has, so the caller reads them and passes them in.

use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s5::connection_endpoint_metadata::ConnectionEndpointMetadata;
use net_dns_s1::host_resolver_results::HostResolverEndpointResult;

/// `ip_endpoints(obj)`.
pub fn ip_endpoints(obj: &HostResolverEndpointResult) -> &[IPEndPoint] {
    &obj.ip_endpoints
}

/// `metadata(obj)`.
pub fn metadata(obj: &HostResolverEndpointResult) -> &ConnectionEndpointMetadata {
    &obj.metadata
}

/// `Read`: the result from its two parts, as read from the message.
pub fn read(
    ip_endpoints: Vec<IPEndPoint>,
    metadata: ConnectionEndpointMetadata,
) -> HostResolverEndpointResult {
    HostResolverEndpointResult {
        ip_endpoints,
        metadata,
    }
}
