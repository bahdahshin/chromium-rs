// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/restricted_udp_socket.{h,cc}`.
//!
//! [`RestrictedUDPSocket`] is the implementation of the mojom
//! `RestrictedUDPSocket` interface. It forwards the calls of a renderer to a
//! [`UDPSocket`] after it checks the permissions that the renderer might skip.
//!
//! The C++ `mojo::ReportBadMessage` closes the pipe of the sender. Here the
//! caller supplies the reporter, and it does what the mojo binding does.
//!
//! The ChromeOS side of the class is ported. The connection tracker is kept,
//! as in C++, and nothing reads it.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    DnsQueryType, HostResolverHost, ResolveHostParameters,
};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIPAddress;
use chromium_mojom::services::network::public::mojom::network_anonymization_key::{
    NetworkAnonymizationKey as MojomNetworkAnonymizationKey, NonEmptyNetworkAnonymizationKey,
};
use chromium_mojom::services::network::public::mojom::network_param::HostPortPair;
use chromium_mojom::services::network::public::mojom::restricted_udp_socket::RestrictedUDPSocket as MojomRestrictedUdpSocket;
use chromium_mojom::services::network::public::mojom::socket_connection_tracker::SocketConnectionTracker;
use chromium_mojom::services::network::public::mojom::udp_socket::UDPSocket as MojomUdpSocket;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_errors::{
    ERR_ACCESS_DENIED, ERR_MULTICAST_NOT_ALLOWED, ERR_NAME_NOT_RESOLVED, OK,
};
use net_log_s1::network_traffic_annotation::MutableNetworkTrafficAnnotationTag;
use services_network_s3::simple_host_resolver::SimpleHostResolver;
use services_network_s6::features::DIRECT_SOCKETS_UDP_SEND_REQUIRE_MULTICAST_PERMISSION_POLICY;

use crate::udp_socket::{ip_address_from_mojom, ip_endpoint_from_mojom, UDPSocket};

/// `kDirectSocketsUdpSendRequireMulticastPermissionPolicy` is on, and the
/// request is a multicast send that the permission policy does not allow.
fn multicast_send_refused(
    features: &FeatureList,
    allow_multicast: bool,
    address: &IPAddress,
) -> bool {
    features.is_enabled(&DIRECT_SOCKETS_UDP_SEND_REQUIRE_MULTICAST_PERMISSION_POLICY)
        && !allow_multicast
        && address.is_multicast()
}

/// `network::RestrictedUDPSocket`. Forwards requests from the renderer to the
/// connected UDPSocket. The renderer does not get the UDPSocket itself, since
/// a compromised renderer could contact other end points with it.
pub struct RestrictedUDPSocket {
    udp_socket: UDPSocket,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
    resolver: Box<dyn SimpleHostResolver>,
    allow_multicast: bool,
    allow_source_specific_multicast: bool,
    /// The feature flags, passed in place of the global `base::FeatureList`.
    features: FeatureList,
    /// `mojo::ReportBadMessage`.
    report_bad_message: Rc<dyn Fn(&str)>,
    /// `connection_tracker_`, set by `AttachConnectionTracker`. Nothing reads it.
    connection_tracker: Option<PendingRemote<dyn SocketConnectionTracker>>,
}

impl RestrictedUDPSocket {
    /// `RestrictedUDPSocket(udp_socket, traffic_annotation, resolver,
    /// allow_multicast, allow_source_specific_multicast)`, with the feature flags
    /// and the bad message reporter that the C++ reads from globals.
    pub fn new(
        udp_socket: UDPSocket,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        resolver: Box<dyn SimpleHostResolver>,
        allow_multicast: bool,
        allow_source_specific_multicast: bool,
        features: FeatureList,
        report_bad_message: Rc<dyn Fn(&str)>,
    ) -> Self {
        Self {
            udp_socket,
            traffic_annotation,
            resolver,
            allow_multicast,
            allow_source_specific_multicast,
            features,
            report_bad_message,
            connection_tracker: None,
        }
    }

    /// `AttachConnectionTracker(connection_tracker)`.
    pub fn attach_connection_tracker(
        &mut self,
        connection_tracker: PendingRemote<dyn SocketConnectionTracker>,
    ) {
        self.connection_tracker = Some(connection_tracker);
    }

    /// The checks of `JoinGroup` and `LeaveGroup`. On a refusal it returns the
    /// reason for the bad message report.
    fn check_group_request(
        &self,
        group_address: &IPAddress,
        source_address: Option<&IPAddress>,
    ) -> Result<(), &'static str> {
        if !self.allow_multicast {
            return Err("no permission to use multicast");
        }
        if !group_address.is_multicast() {
            return Err("group_address must be a multicast address");
        }
        if let Some(source_address) = source_address {
            if !self.allow_source_specific_multicast {
                return Err("Source-specific multicast disabled");
            }
            if source_address.is_multicast() || source_address.is_zero() {
                return Err("source_address must be a non-zero unicast address");
            }
        }
        Ok(())
    }

    /// Calls `callback` with `ERR_ACCESS_DENIED`, then reports the bad message.
    fn refuse_group_request(&self, reason: &str, callback: Box<dyn FnOnce(i32)>) {
        callback(ERR_ACCESS_DENIED);
        (self.report_bad_message)(reason);
    }
}

impl MojomRestrictedUdpSocket for RestrictedUDPSocket {
    fn join_group(
        &self,
        group_address: MojomIPAddress,
        source_address: Option<MojomIPAddress>,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        // Re-check preconditions that could be skipped by a compromised renderer.
        let group = ip_address_from_mojom(&group_address);
        let source = source_address.as_ref().map(ip_address_from_mojom);
        if let Err(reason) = self.check_group_request(&group, source.as_ref()) {
            self.refuse_group_request(reason, callback);
            return;
        }
        self.udp_socket.join_group_net(group, source, callback);
    }

    fn leave_group(
        &self,
        group_address: MojomIPAddress,
        source_address: Option<MojomIPAddress>,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        // Re-check preconditions that could be skipped by a compromised renderer.
        let group = ip_address_from_mojom(&group_address);
        let source = source_address.as_ref().map(ip_address_from_mojom);
        if let Err(reason) = self.check_group_request(&group, source.as_ref()) {
            self.refuse_group_request(reason, callback);
            return;
        }
        self.udp_socket.leave_group_net(group, source, callback);
    }

    fn receive_more(&self, num_additional_datagrams: u32) {
        MojomUdpSocket::receive_more(&self.udp_socket, num_additional_datagrams);
    }

    fn send(&self, data: Vec<u8>, callback: Box<dyn FnOnce(i32)>) {
        self.udp_socket
            .send_net(data, self.traffic_annotation, callback);
    }

    fn send_to(
        &self,
        data: Vec<u8>,
        dest_addr: HostPortPair,
        dns_query_type: DnsQueryType,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        // If a raw IP address is supplied, send to it immediately.
        if let Some(address) = IPAddress::from_ip_literal(&dest_addr.host) {
            if multicast_send_refused(&self.features, self.allow_multicast, &address) {
                callback(ERR_MULTICAST_NOT_ALLOWED);
                return;
            }
            self.udp_socket.send_to_net(
                IPEndPoint::new(address, dest_addr.port, None),
                data,
                self.traffic_annotation,
                callback,
            );
            return;
        }

        let params = ResolveHostParameters {
            dns_query_type,
            ..Default::default()
        };
        // The callback runs after this object may have moved on, so it takes
        // copies of what it reads, as the C++ bound state does.
        let udp_socket = self.udp_socket.clone();
        let traffic_annotation = self.traffic_annotation;
        let allow_multicast = self.allow_multicast;
        let features = self.features.clone();
        self.resolver.resolve_host(
            HostResolverHost::HostPortPair(dest_addr),
            // `NetworkAnonymizationKey::CreateTransient()`: an opaque top frame
            // site, no nonce and the general partition. That is the default of
            // the non-empty mojom key.
            MojomNetworkAnonymizationKey::NonEmpty(NonEmptyNetworkAnonymizationKey::default()),
            Some(params),
            Box::new(move |result, _error_info, resolved_addresses, _endpoints| {
                // OnResolveCompleteForSendTo
                if result != OK {
                    callback(result);
                    return;
                }
                let Some(dest_addr) = resolved_addresses
                    .addresses
                    .first()
                    .map(ip_endpoint_from_mojom)
                else {
                    // The resolver returns OK only with addresses.
                    debug_assert!(false, "a successful resolution has addresses");
                    callback(ERR_NAME_NOT_RESOLVED);
                    return;
                };
                if multicast_send_refused(&features, allow_multicast, dest_addr.address()) {
                    callback(ERR_MULTICAST_NOT_ALLOWED);
                    return;
                }
                udp_socket.send_to_net(dest_addr, data, traffic_annotation, callback);
            }),
        );
    }
}
