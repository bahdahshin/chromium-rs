// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/public/host_resolver_results.h and host_resolver_results.cc.

use chromium_base::value::{Dict, List, Value};
use net_base_s2::ip_endpoint::{IPEndPoint, InterfaceNames};
use net_base_s5::connection_endpoint_metadata::ConnectionEndpointMetadata;

/// `net::HostResolverEndpointResult`: a single endpoint and the information
/// needed to attempt a connection to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostResolverEndpointResult {
    /// IP endpoints at which to connect to the service.
    pub ip_endpoints: Vec<IPEndPoint>,
    /// Additional metadata for creating connections to the endpoint. Typically
    /// sourced from DNS HTTPS records.
    pub metadata: ConnectionEndpointMetadata,
}

/// `net::HostResolverEndpointResults`.
pub type HostResolverEndpointResults = Vec<HostResolverEndpointResult>;

/// `net::ServiceEndpoint`: a result of a service endpoint resolution. Like
/// HostResolverEndpointResult, but with separate IP endpoints for each family.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServiceEndpoint {
    /// IPv4 endpoints at which to connect to the service.
    pub ipv4_endpoints: Vec<IPEndPoint>,
    /// IPv6 endpoints at which to connect to the service.
    pub ipv6_endpoints: Vec<IPEndPoint>,
    /// Additional metadata for creating connections to the endpoint. Typically
    /// sourced from DNS HTTPS records.
    pub metadata: ConnectionEndpointMetadata,
}

impl ServiceEndpoint {
    /// `ServiceEndpoint(ipv4_endpoints, ipv6_endpoints, metadata)`.
    pub fn new(
        ipv4_endpoints: Vec<IPEndPoint>,
        ipv6_endpoints: Vec<IPEndPoint>,
        metadata: ConnectionEndpointMetadata,
    ) -> Self {
        Self {
            ipv4_endpoints,
            ipv6_endpoints,
            metadata,
        }
    }

    /// `ServiceEndpoint::ToValue()`. The interface names are used to print
    /// scoped IPv6 addresses, as in IPEndPoint::to_value.
    pub fn to_value(&self, names: &dyn InterfaceNames) -> Dict {
        let mut dict = Dict::new();
        let ipv4_endpoints_list: List = self
            .ipv4_endpoints
            .iter()
            .map(|ip_endpoint| ip_endpoint.to_value(names))
            .collect();
        let ipv6_endpoints_list: List = self
            .ipv6_endpoints
            .iter()
            .map(|ip_endpoint| ip_endpoint.to_value(names))
            .collect();
        dict.insert(
            "ipv4_endpoints".to_string(),
            Value::List(ipv4_endpoints_list),
        );
        dict.insert(
            "ipv6_endpoints".to_string(),
            Value::List(ipv6_endpoints_list),
        );
        dict.insert("metadata".to_string(), self.metadata.to_value());
        dict
    }
}
