// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/network_quality_estimator_util.h` and `.cc`.

use net_base_s1::ip_address::IPAddress;
use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_dns_s1::host_resolver::{HostResolver, ResolveHostParameters};
use net_dns_s1::host_resolver_source::HostResolverSource;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use url_s3::scheme_host_port::SchemeHostPort;

/// `IPHash`: a unified compact representation of an IPv6 or an IPv4 address.
pub type IPHash = u64;

/// The part of a URL request that the private host check reads. `URLRequest`
/// is not ported yet, so the caller supplies these values.
pub trait RequestForPrivateHostCheck {
    /// `request.context()->host_resolver()`.
    fn host_resolver(&self) -> &dyn HostResolver;
    /// `url::SchemeHostPort(request.url())`.
    fn scheme_host_port(&self) -> SchemeHostPort;
    /// `request.isolation_info().network_anonymization_key()`.
    fn network_anonymization_key(&self) -> NetworkAnonymizationKey;
    /// `request.target_network()`.
    fn target_network(&self) -> NetworkHandle;
}

/// `IsRequestForPrivateHost`: returns true if the host of the request is a host
/// in a private Internet as defined by RFC 1918, or if requests to it are not
/// expected to generate useful network quality information. This includes
/// localhost, hosts on private subnets, and hosts on subnets reserved for
/// specific usage.
///
/// This is a best effort estimate that tries to resolve the host from the
/// HostResolver's cache. It is synchronous.
pub fn is_request_for_private_host(
    request: &dyn RequestForPrivateHostCheck,
    net_log: NetLogWithSource<'_>,
) -> bool {
    // Using the request's NetworkAnonymizationKey is not needed for privacy
    // reasons, but it maximizes the chances of a cache hit.
    is_private_host(
        request.host_resolver(),
        request.scheme_host_port(),
        &request.network_anonymization_key(),
        request.target_network(),
        net_log,
    )
}

/// `IsPrivateHostForTesting`: the method that `IsRequestForPrivateHost` uses,
/// for testing. It logs to no net log.
pub fn is_private_host_for_testing(
    host_resolver: &dyn HostResolver,
    scheme_host_port: SchemeHostPort,
    network_anonymization_key: &NetworkAnonymizationKey,
    target_network: NetworkHandle,
) -> bool {
    is_private_host(
        host_resolver,
        scheme_host_port,
        network_anonymization_key,
        target_network,
        NetLogWithSource::default(),
    )
}

/// `IsPrivateHost` in the C++ anonymous namespace: tries to resolve the host
/// synchronously from the local data only, and returns true if the first
/// address found is not publicly routable.
fn is_private_host(
    host_resolver: &dyn HostResolver,
    scheme_host_port: SchemeHostPort,
    network_anonymization_key: &NetworkAnonymizationKey,
    target_network: NetworkHandle,
    net_log: NetLogWithSource<'_>,
) -> bool {
    // Try resolving the host synchronously.
    let parameters = ResolveHostParameters {
        source: HostResolverSource::LocalOnly,
        ..ResolveHostParameters::default()
    };
    let mut request = host_resolver.create_request(
        scheme_host_port,
        network_anonymization_key.clone(),
        target_network,
        net_log,
        Some(parameters),
    );
    // A LOCAL_ONLY request completes synchronously, so the callback never runs.
    // The C++ callback is NOTREACHED(), and this one does nothing.
    let rv = request.start(Box::new(|_| {}));
    debug_assert_ne!(rv, ERR_IO_PENDING);
    if rv == OK && !request.get_address_results().is_empty() {
        // Checking only the first address should be sufficient.
        if let Some(endpoint) = request.get_address_results().front() {
            let ip_address: &IPAddress = endpoint.address();
            if !ip_address.is_publicly_routable() {
                return true;
            }
        }
    }
    false
}
