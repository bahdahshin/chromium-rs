// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/mdns_client.{h,cc}`: the interfaces of the mDNS client and
//! the socket setup that it needs.
//!
//! The default factory and client ([`create_default_socket_factory`] and
//! [`create_default_client`]) take the platform parts that C++ reads itself: the
//! network interfaces and the UDP socket. Neither is in any crate, so the caller
//! supplies them.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::{get_address_family, AddressFamily};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_ADDRESS_INVALID, OK};
use net_base_s4::io_buffer::IOBuffer;
use net_base_s5::network_interfaces::{HostAddressSelectionPolicy, NetworkInterfaceSource};
use net_dns_14::record_parsed::RecordParsed;

use crate::mdns_client_impl::{MDnsClientImpl, MDnsSocketFactoryImpl};

pub use net_cert_s2::util::{get_mdns_group_end_point, get_mdns_receive_end_point};

/// `MDnsTransaction::kTransactionTimeout`.
pub const TRANSACTION_TIMEOUT: TimeDelta = TimeDelta::from_secs(3);

/// The `MDnsTransaction::Flags` bits. They are combined with `|`, as in C++.
pub mod transaction_flags {
    /// Transaction should return only one result, and stop listening after it.
    /// Single result transactions signal when their timeout is reached, whereas
    /// multi-result transactions do not.
    pub const SINGLE_RESULT: i32 = 1 << 0;
    /// Query the cache. May be combined with `QUERY_NETWORK`. One must be
    /// present.
    pub const QUERY_CACHE: i32 = 1 << 1;
    /// Query the network. May be combined with `QUERY_CACHE`. One must be
    /// present.
    pub const QUERY_NETWORK: i32 = 1 << 2;
    /// Mask of all possible flags on `MDnsTransaction`.
    pub const FLAG_MASK: i32 = (1 << 3) - 1;
}

/// `MDnsTransaction::Result`: what kind of result a transaction has received.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionResult {
    /// Passed whenever a record is found.
    Record,
    /// The transaction is done. Applies to non-single-valued transactions. It is
    /// the last call to the callback.
    Done,
    /// No results have been found. Applies to single-valued transactions. For
    /// network transactions this happens on timeout, for cache-only transactions
    /// when no results are in the cache.
    NoResults,
    /// An NSEC record was read for this transaction's query. There cannot be a
    /// record of the type and name for this transaction.
    Nsec,
}

/// `MDnsTransaction::ResultCallback`. It is repeating, so it is shared.
pub type ResultCallback = Rc<dyn Fn(TransactionResult, Option<&RecordParsed>)>;

/// A one-time record lookup. A transaction calls its callback whenever a
/// matching record has been found, from the cache or from the network. Network
/// transactions time out after [`TRANSACTION_TIMEOUT`].
///
/// Destroying the transaction cancels it.
pub trait MDnsTransaction {
    /// Starts the transaction. Returns true on success. Cache-based transactions
    /// call the callback synchronously.
    fn start(&mut self) -> bool;

    /// The host or service name for the transaction.
    fn get_name(&self) -> &str;

    /// The type for this transaction (SRV, TXT, A, AAAA, and so on).
    fn get_type(&self) -> u16;
}

/// `MDnsListener::UpdateType`: what happened to a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListenerUpdateType {
    RecordAdded,
    RecordChanged,
    RecordRemoved,
}

/// `MDnsListener::Delegate`.
pub trait MDnsListenerDelegate {
    /// Called when a record is added, removed or updated.
    fn on_record_update(&mut self, update: ListenerUpdateType, record: &RecordParsed);

    /// Called when a record is marked nonexistent by an NSEC record.
    fn on_nsec_record(&mut self, name: &str, rtype: u32);

    /// Called when the cache is purged, for example when the network
    /// disconnects.
    fn on_cache_purged(&mut self);
}

/// A listener for updates about a specific record or set of records. The
/// listener stops when it is dropped.
pub trait MDnsListener {
    /// Starts the listener. Returns true on success.
    fn start(&mut self) -> bool;

    /// Actively refreshes any received records.
    fn set_active_refresh(&mut self, active_refresh: bool);

    /// The host or service name for this query. An empty string means no name.
    fn get_name(&self) -> &str;

    /// The type for this query (SRV, TXT, A, AAAA, and so on).
    fn get_type(&self) -> u16;
}

/// The datagram server socket that [`create_and_bind_mdns_socket`] binds. C++
/// `DatagramServerSocket` is not in any crate. This is the part of it that the
/// mDNS code calls.
pub trait DatagramServerSocket {
    /// `AllowAddressSharingForMulticast`.
    fn allow_address_sharing_for_multicast(&mut self);

    /// `SetMulticastInterface`.
    fn set_multicast_interface(&mut self, interface_index: u32);

    /// `Listen`: binds to `local_address`. Returns a net error code, `OK` on
    /// success.
    fn listen(&mut self, local_address: &IPEndPoint) -> i32;

    /// `JoinGroup`: joins the multicast group `group_address`. Returns a net
    /// error code, `OK` on success.
    fn join_group(&mut self, group_address: &IPAddress) -> i32;

    /// `GetLocalAddress`: the address that the socket is bound to.
    fn get_local_address(&self) -> Result<IPEndPoint, i32>;

    /// `RecvFrom`: reads one datagram into `buffer`, at most `size` bytes. If
    /// the read completes now, returns the number of bytes and the sender. If
    /// it is pending, returns `Err(ERR_IO_PENDING)`, and `callback` runs later
    /// with the result and the sender.
    fn recv_from(
        &mut self,
        buffer: Rc<dyn IOBuffer>,
        size: usize,
        callback: Box<dyn FnOnce(i32, IPEndPoint)>,
    ) -> Result<(usize, IPEndPoint), i32>;

    /// `SendTo`: sends `data` to `address`. Returns the number of bytes sent,
    /// or a net error code. If the send is pending, returns `ERR_IO_PENDING`,
    /// and `callback` runs later with the result.
    fn send_to(&mut self, data: &[u8], address: &IPEndPoint, callback: Box<dyn FnOnce(i32)>)
        -> i32;
}

/// Creates the bound datagram sockets that [`MDnsClient`] uses.
pub trait MDnsSocketFactory {
    /// Appends the sockets to `sockets`.
    fn create_sockets(&mut self, sockets: &mut Vec<Box<dyn DatagramServerSocket>>);
}

/// `MDnsSocketFactory::CreateDefault`: a factory that binds the sockets of
/// `interfaces` with the sockets from `make_socket`. C++ uses the platform
/// UDP socket, which is not in any crate, so the caller gives it.
pub fn create_default_socket_factory(
    interfaces: Box<dyn NetworkInterfaceSource>,
    make_socket: Box<dyn Fn(AddressFamily) -> Box<dyn DatagramServerSocket>>,
) -> Box<dyn MDnsSocketFactory> {
    Box::new(MDnsSocketFactoryImpl::new(interfaces, make_socket))
}

/// Listens for Multicast DNS on the local network. Records are read through an
/// [`MDnsListener`] or an [`MDnsTransaction`]. When all listeners and active
/// transactions are gone, the client stops listening and drops its cache.
pub trait MDnsClient {
    /// Creates a listener for records of type `rrtype` and name `name`. The
    /// delegate is shared with the caller, which keeps it alive.
    fn create_listener(
        &mut self,
        rrtype: u16,
        name: &str,
        delegate: Rc<RefCell<dyn MDnsListenerDelegate>>,
    ) -> Box<dyn MDnsListener>;

    /// Creates a transaction that queries the cache, the network, or both for
    /// records of type `rrtype` and name `name`. `flags` is made of
    /// [`transaction_flags`].
    fn create_transaction(
        &mut self,
        rrtype: u16,
        name: &str,
        flags: i32,
        callback: ResultCallback,
    ) -> Box<dyn MDnsTransaction>;

    /// Starts listening with the sockets of `factory`. Returns a net error code.
    fn start_listening(&mut self, factory: &mut dyn MDnsSocketFactory) -> i32;

    /// Stops listening. Do not call this inside callbacks from related
    /// listeners and transactions.
    fn stop_listening(&mut self);

    fn is_listening(&self) -> bool;
}

/// `MDnsClient::CreateDefault`: an [`MDnsClientImpl`] that uses the clock and
/// the cleanup timer of `tasks`.
pub fn create_default_client(tasks: TaskQueue) -> Box<dyn MDnsClient> {
    Box::new(MDnsClientImpl::new(tasks))
}

/// `(interface index, address family)` pairs.
pub type InterfaceIndexFamilyList = Vec<(u32, AddressFamily)>;

/// Returns the pairs of interface and address family to bind. The current
/// implementation returns a unique list of all available interfaces, sorted.
///
/// `source` is the operating system call `GetNetworkList`. If it fails, the
/// list is empty, as in C++.
pub fn get_mdns_interfaces_to_bind(
    source: &dyn NetworkInterfaceSource,
) -> InterfaceIndexFamilyList {
    let Some(network_list) =
        source.get_network_list(HostAddressSelectionPolicy::IncludeHostScopeVirtualInterfaces)
    else {
        return Vec::new();
    };

    let mut interfaces: InterfaceIndexFamilyList = Vec::new();
    for network_interface in &network_list {
        let family = get_address_family(&network_interface.address);
        if family == AddressFamily::Ipv4 || family == AddressFamily::Ipv6 {
            interfaces.push((network_interface.interface_index, family));
        }
    }

    interfaces.sort();
    // Interfaces could have multiple addresses. Filter out duplicate entries.
    interfaces.dedup();
    interfaces
}

/// Sets up `socket` for mDNS: shares the address for multicast, sets the
/// multicast interface, binds to the receive endpoint and joins the group.
/// Returns a net error code, `OK` on success.
fn bind(
    address_family: AddressFamily,
    interface_index: u32,
    socket: &mut dyn DatagramServerSocket,
) -> i32 {
    socket.allow_address_sharing_for_multicast();
    socket.set_multicast_interface(interface_index);
    // An address family that is neither IPv4 nor IPv6 has no mDNS endpoint. This
    // port returns ERR_ADDRESS_INVALID for it. The C++ result for an invalid
    // endpoint was not traced through `UDPSocket::Listen`. The factory only
    // passes IPv4 and IPv6, so this does not happen in practice.
    let Some(receive_endpoint) = get_mdns_receive_end_point(address_family) else {
        return ERR_ADDRESS_INVALID;
    };
    let rv = socket.listen(&receive_endpoint);
    if rv < OK {
        return rv;
    }
    let Some(group_endpoint) = get_mdns_group_end_point(address_family) else {
        return ERR_ADDRESS_INVALID;
    };
    socket.join_group(group_endpoint.address())
}

/// Creates a socket with `create_socket`, binds it for mDNS, and sets the
/// multicast interface and joins the multicast group for `interface_index`.
/// Returns `None` if the binding fails, and the socket is dropped.
pub fn create_and_bind_mdns_socket(
    address_family: AddressFamily,
    interface_index: u32,
    create_socket: impl FnOnce() -> Box<dyn DatagramServerSocket>,
) -> Option<Box<dyn DatagramServerSocket>> {
    let mut socket = create_socket();
    let rv = bind(address_family, interface_index, socket.as_mut());
    if rv != OK {
        return None;
    }
    Some(socket)
}

#[cfg(test)]
mod tests;
