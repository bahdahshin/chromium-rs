// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/udp_socket.{h,cc}`.
//!
//! [`UDPSocket`] is the implementation of the mojom `UDPSocket` interface. It
//! owns one socket that is bound or connected, queues `Send` and `SendTo`
//! requests while one is in flight, and passes received datagrams to the
//! listener.
//!
//! The platform socket is the C++ `net::UDPSocket` (`UDPSocketPosix`), which is
//! in no crate. The caller supplies it as a [`NetUdpSocket`] through the
//! factory that [`UDPSocket::new`] takes. [`SocketWrapper`] is the part of
//! `UDPSocket::SocketWrapper` that the class calls, so a test can replace the
//! socket. [`SocketWrapperImpl`] is the C++ `SocketWrapperImpl`, which turns a
//! [`NetUdpSocket`] into a [`SocketWrapper`].
//!
//! Callbacks of the wrapped socket are run only from the event loop, never
//! from inside a call on the wrapper. A callback holds a `Weak` reference to
//! the socket, so the wrapper and the socket do not form an `Rc` cycle.

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as MojomIPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as MojomIPEndPoint;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MojomMutableTag;
use chromium_mojom::services::network::public::mojom::udp_socket::{
    UDPSocket as MojomUdpSocket, UDPSocketListener, UDPSocketOptions,
};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_errors::{
    ERR_ADDRESS_INVALID, ERR_INSUFFICIENT_RESOURCES, ERR_INVALID_ARGUMENT, ERR_IO_PENDING,
    ERR_MSG_TOO_BIG, ERR_SOCKET_IS_CONNECTED, ERR_UNEXPECTED, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, VectorIOBuffer};
use net_log_s1::net_log::NetLog;
use net_log_s1::network_traffic_annotation::{
    MutableNetworkTrafficAnnotationTag, NetworkTrafficAnnotationTag,
};
use net_socket_s1::diff_serv_code_point::DiffServCodePoint;
use net_socket_s2::datagram_server_socket::RecvFromCallback;

/// `kMaxReadSize`: the most bytes that one receive reads.
const MAX_READ_SIZE: u32 = 64 * 1024;
/// `kMaxPacketSize`. The limit on data length for a UDP packet is 65,507 for
/// IPv4 and 65,535 for IPv6.
const MAX_PACKET_SIZE: u32 = MAX_READ_SIZE - 1;
/// The largest DSCP. DSCP is a 6-bit field.
const MAX_DSCP: u8 = 63;

/// `ClampUDPBufferSize`.
fn clamp_udp_buffer_size(requested_buffer_size: i32) -> i32 {
    const MIN_BUFFER_SIZE: i32 = 0;
    const MAX_BUFFER_SIZE: i32 = 128 * 1024;
    requested_buffer_size.clamp(MIN_BUFFER_SIZE, MAX_BUFFER_SIZE)
}

/// The mojom `IPAddress` as a `net::IPAddress`. The mojom struct holds the
/// bytes as they were sent, so an address of the wrong length stays invalid.
pub fn ip_address_from_mojom(address: &MojomIPAddress) -> IPAddress {
    IPAddress::new(&address.address_bytes)
}

/// The mojom `IPEndPoint` as a `net::IPEndPoint`, without a scope id.
pub fn ip_endpoint_from_mojom(endpoint: &MojomIPEndPoint) -> IPEndPoint {
    IPEndPoint::new(
        ip_address_from_mojom(&endpoint.address),
        endpoint.port,
        None,
    )
}

/// A `net::IPEndPoint` as the mojom struct.
pub fn ip_endpoint_to_mojom(endpoint: &IPEndPoint) -> MojomIPEndPoint {
    MojomIPEndPoint {
        address: MojomIPAddress {
            address_bytes: endpoint.address().bytes().span().to_vec(),
        },
        port: endpoint.port(),
    }
}

/// The mojom annotation tag as a `net::MutableNetworkTrafficAnnotationTag`.
/// The C++ typemap casts the 32-bit hash with `static_cast<int32_t>`.
fn traffic_annotation_from_mojom(tag: &MojomMutableTag) -> MutableNetworkTrafficAnnotationTag {
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as i32,
    }
}

/// The part of `net::UDPSocket` that [`SocketWrapperImpl`] calls. The
/// methods return the C++ `int` results: `OK` or a negative `net::Error`.
///
/// The platform implementation is supplied by the caller. In C++ it is
/// `UDPSocketPosix`, which has no crate. A test supplies a fake.
pub trait NetUdpSocket {
    /// `Open(address_family)`.
    fn open(&mut self, address_family: AddressFamily) -> i32;
    /// `Connect(remote_addr)`.
    fn connect(&mut self, remote_addr: &IPEndPoint) -> i32;
    /// `Bind(local_addr)`.
    fn bind(&mut self, local_addr: &IPEndPoint) -> i32;
    /// `GetLocalAddress(address)`.
    fn get_local_address(&self, address: &mut IPEndPoint) -> i32;
    /// `Close()`.
    fn close(&mut self);
    /// `AllowAddressReuse()`.
    fn allow_address_reuse(&mut self) -> i32;
    /// `AllowAddressSharingForMulticast()`.
    fn allow_address_sharing_for_multicast(&mut self) -> i32;
    /// `SetBroadcast(broadcast)`.
    fn set_broadcast(&mut self, broadcast: bool) -> i32;
    /// `SetMulticastInterface(interface_index)`.
    fn set_multicast_interface(&mut self, interface_index: u32) -> i32;
    /// `SetMulticastLoopbackMode(loopback)`.
    fn set_multicast_loopback_mode(&mut self, loopback: bool) -> i32;
    /// `SetMulticastTimeToLive(time_to_live)`.
    fn set_multicast_time_to_live(&mut self, time_to_live: i32) -> i32;
    /// `SetReceiveBufferSize(size)`.
    fn set_receive_buffer_size(&mut self, size: i32) -> i32;
    /// `SetSendBufferSize(size)`.
    fn set_send_buffer_size(&mut self, size: i32) -> i32;
    /// `SetIPv6Only(ipv6_only)`.
    fn set_ipv6_only(&mut self, ipv6_only: bool) -> i32;
    /// `SetDiffServCodePoint(dscp)`.
    fn set_diff_serv_code_point(&mut self, dscp: DiffServCodePoint) -> i32;
    /// `JoinGroup(group_address)`.
    fn join_group(&mut self, group_address: &IPAddress) -> i32;
    /// `JoinSourceGroup(group_address, source_address)`.
    fn join_source_group(&mut self, group_address: &IPAddress, source_address: &IPAddress) -> i32;
    /// `LeaveGroup(group_address)`.
    fn leave_group(&mut self, group_address: &IPAddress) -> i32;
    /// `LeaveSourceGroup(group_address, source_address)`.
    fn leave_source_group(&mut self, group_address: &IPAddress, source_address: &IPAddress) -> i32;
    /// `SendTo(buf, buf_len, address, callback)`. `ERR_IO_PENDING` means that
    /// `callback` gets the result later, and that the caller keeps `buf` alive.
    fn send_to(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        address: &IPEndPoint,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32;
    /// `Write(buf, buf_len, callback)` on the connected socket.
    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32;
    /// `RecvFrom(buf, buf_len, address, callback)`. `Ok((n, address))` is a
    /// read that finished now. `Err(ERR_IO_PENDING)` means that `callback`
    /// gets the result later.
    fn recv_from(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32>;
}

/// `UDPSocket::SocketWrapper`: the calls that [`UDPSocket`] makes on the
/// socket it wraps. The implementation can be replaced, for tests.
///
/// Each method returns `OK` or a negative error, or `ERR_IO_PENDING` when the
/// result comes later through the callback.
pub trait SocketWrapper {
    /// `Connect(remote_addr, options, local_addr_out)`.
    fn connect(
        &mut self,
        remote_addr: &IPEndPoint,
        options: Option<UDPSocketOptions>,
        local_addr_out: &mut IPEndPoint,
    ) -> i32;
    /// `Bind(local_addr, options, local_addr_out)`.
    fn bind(
        &mut self,
        local_addr: &IPEndPoint,
        options: Option<UDPSocketOptions>,
        local_addr_out: &mut IPEndPoint,
    ) -> i32;
    /// `SendTo(buf, buf_len, dest_addr, callback, traffic_annotation)`.
    fn send_to(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        dest_addr: &IPEndPoint,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32;
    /// `Write(buf, buf_len, callback, traffic_annotation)`.
    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32;
    /// `SetBroadcast(broadcast)`.
    fn set_broadcast(&mut self, broadcast: bool) -> i32;
    /// `SetSendBufferSize(send_buffer_size)`.
    fn set_send_buffer_size(&mut self, send_buffer_size: i32) -> i32;
    /// `SetReceiveBufferSize(receive_buffer_size)`.
    fn set_receive_buffer_size(&mut self, receive_buffer_size: i32) -> i32;
    /// `SetDiffServCodePoint(dscp)`.
    fn set_diff_serv_code_point(&mut self, dscp: DiffServCodePoint) -> i32;
    /// `JoinGroup(group_address, source_address)`. A source makes it a
    /// source-specific join.
    fn join_group(&mut self, group_address: &IPAddress, source_address: Option<&IPAddress>) -> i32;
    /// `LeaveGroup(group_address, source_address)`.
    fn leave_group(&mut self, group_address: &IPAddress, source_address: Option<&IPAddress>)
        -> i32;
    /// `RecvFrom(buf, buf_len, address, callback)`. The same result contract as
    /// [`NetUdpSocket::recv_from`].
    fn recv_from(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32>;
}

/// `UDPSocket::SocketWrapper` implementation: `SocketWrapperImpl`, over a
/// [`NetUdpSocket`].
pub struct SocketWrapperImpl {
    socket: Box<dyn NetUdpSocket>,
}

impl SocketWrapperImpl {
    /// Wraps `socket`. The C++ constructor opens the socket with
    /// `RANDOM_BIND`, which the caller now does when it makes `socket`.
    pub fn new(socket: Box<dyn NetUdpSocket>) -> Self {
        Self { socket }
    }

    /// `SocketWrapperImpl::ConfigureOptions`.
    fn configure_options(&mut self, options: Option<UDPSocketOptions>) -> i32 {
        let Some(options) = options else {
            return OK;
        };
        let mut result = OK;
        if options.allow_address_reuse {
            result = self.socket.allow_address_reuse();
        }
        if result == OK && options.allow_address_sharing_for_multicast {
            result = self.socket.allow_address_sharing_for_multicast();
        }
        if result == OK && options.allow_broadcast {
            result = self.socket.set_broadcast(true);
        }
        if result == OK && options.multicast_interface != 0 {
            result = self
                .socket
                .set_multicast_interface(options.multicast_interface);
        }
        // Always set multicast loopback mode to the requested value.
        if result == OK {
            result = self
                .socket
                .set_multicast_loopback_mode(options.multicast_loopback_mode);
        }
        if result == OK && options.multicast_time_to_live != 1 {
            // base::saturated_cast<int32_t>
            let time_to_live = i32::try_from(options.multicast_time_to_live).unwrap_or(i32::MAX);
            result = self.socket.set_multicast_time_to_live(time_to_live);
        }
        if result == OK && options.receive_buffer_size != 0 {
            result = self
                .socket
                .set_receive_buffer_size(clamp_udp_buffer_size(options.receive_buffer_size));
        }
        if result == OK && options.send_buffer_size != 0 {
            result = self
                .socket
                .set_send_buffer_size(clamp_udp_buffer_size(options.send_buffer_size));
        }
        if result == OK {
            if let Some(ipv6_only) = options.ipv6_only {
                result = self.socket.set_ipv6_only(ipv6_only);
            }
        }
        result
    }
}

impl SocketWrapper for SocketWrapperImpl {
    fn connect(
        &mut self,
        remote_addr: &IPEndPoint,
        options: Option<UDPSocketOptions>,
        local_addr_out: &mut IPEndPoint,
    ) -> i32 {
        let mut result = self.socket.open(remote_addr.get_family());
        if result == OK {
            result = self.configure_options(options);
        }
        if result == OK {
            result = self.socket.connect(remote_addr);
        }
        if result == OK {
            result = self.socket.get_local_address(local_addr_out);
        }
        if result != OK {
            self.socket.close();
        }
        result
    }

    fn bind(
        &mut self,
        local_addr: &IPEndPoint,
        options: Option<UDPSocketOptions>,
        local_addr_out: &mut IPEndPoint,
    ) -> i32 {
        let mut result = self.socket.open(local_addr.get_family());
        if result == OK {
            result = self.configure_options(options);
        }
        if result == OK {
            result = self.socket.bind(local_addr);
        }
        if result == OK {
            result = self.socket.get_local_address(local_addr_out);
        }
        if result != OK {
            self.socket.close();
        }
        result
    }

    fn send_to(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        dest_addr: &IPEndPoint,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        self.socket
            .send_to(buf, buf_len, dest_addr, callback, traffic_annotation)
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        self.socket
            .write(buf, buf_len, callback, traffic_annotation)
    }

    fn set_broadcast(&mut self, broadcast: bool) -> i32 {
        self.socket.set_broadcast(broadcast)
    }

    fn set_send_buffer_size(&mut self, send_buffer_size: i32) -> i32 {
        self.socket
            .set_send_buffer_size(clamp_udp_buffer_size(send_buffer_size))
    }

    fn set_receive_buffer_size(&mut self, receive_buffer_size: i32) -> i32 {
        self.socket
            .set_receive_buffer_size(clamp_udp_buffer_size(receive_buffer_size))
    }

    fn set_diff_serv_code_point(&mut self, dscp: DiffServCodePoint) -> i32 {
        self.socket.set_diff_serv_code_point(dscp)
    }

    fn join_group(&mut self, group_address: &IPAddress, source_address: Option<&IPAddress>) -> i32 {
        match source_address {
            Some(source_address) => self.socket.join_source_group(group_address, source_address),
            None => self.socket.join_group(group_address),
        }
    }

    fn leave_group(
        &mut self,
        group_address: &IPAddress,
        source_address: Option<&IPAddress>,
    ) -> i32 {
        match source_address {
            Some(source_address) => self
                .socket
                .leave_source_group(group_address, source_address),
            None => self.socket.leave_group(group_address),
        }
    }

    fn recv_from(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32> {
        self.socket.recv_from(buf, buf_len, callback)
    }
}

/// `UDPSocket::kMaxPendingSendRequests`: the most `Send` and `SendTo` requests
/// that wait for the socket.
pub const MAX_PENDING_SEND_REQUESTS: u32 = 32;

/// `UDPSocket::PendingSendRequest`: a `Send` or `SendTo` that waits for the
/// socket. For `Send` the address is `None`.
struct PendingSendRequest {
    addr: Option<IPEndPoint>,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
    data: Rc<dyn IOBuffer>,
    callback: Box<dyn FnOnce(i32)>,
}

/// The state of [`UDPSocket`] that changes.
#[derive(Default)]
struct State {
    /// Whether a successful Bind() has been executed.
    is_bound: bool,
    /// Whether a successful Connect() has been executed.
    is_connected: bool,
    wrapped_socket: Option<Box<dyn SocketWrapper>>,
    /// Set while a RecvFrom is pending on the socket.
    recvfrom_buffer: Option<Rc<dyn IOBuffer>>,
    /// Set while a Send or SendTo is pending on the socket.
    send_buffer: Option<Rc<dyn IOBuffer>>,
    send_callback: Option<Box<dyn FnOnce(i32)>>,
    /// How many more packets the client side expects to receive.
    remaining_recv_slots: u32,
    /// The queue owns the requests that wait.
    pending_send_requests: VecDeque<PendingSendRequest>,
}

impl State {
    /// `IsConnectedOrBound`.
    fn is_connected_or_bound(&self) -> bool {
        self.is_connected || self.is_bound
    }
}

/// The objects that the socket and its callbacks share.
struct Shared {
    /// `listener_`. `None` is a null `mojo::Remote`.
    listener: Option<Remote<dyn UDPSocketListener>>,
    /// Makes the platform socket for `CreateSocketWrapper`.
    make_net_socket: Rc<dyn Fn() -> Box<dyn NetUdpSocket>>,
    state: RefCell<State>,
}

/// `network::UDPSocket`. Clones share one socket, as the C++ pointer does.
#[derive(Clone)]
pub struct UDPSocket {
    shared: Rc<Shared>,
}

impl UDPSocket {
    /// `UDPSocket(listener, net_log)`. `listener` is `None` for `mojo::NullRemote()`.
    /// `make_net_socket` makes the platform socket for each Connect() and
    /// Bind(), as `CreateSocketWrapper` does.
    ///
    /// The C++ class keeps `net_log` and never uses it, since `CreateSocketWrapper`
    /// passes a null net log to the socket. So the port does not keep it either.
    pub fn new(
        listener: Option<PendingRemote<dyn UDPSocketListener>>,
        net_log: Option<Rc<NetLog>>,
        make_net_socket: Rc<dyn Fn() -> Box<dyn NetUdpSocket>>,
    ) -> Self {
        drop(net_log);
        Self {
            shared: Rc::new(Shared {
                listener: listener.map(PendingRemote::bind),
                make_net_socket,
                state: RefCell::new(State::default()),
            }),
        }
    }

    /// Whether the socket has a listener. The C++ `!listener_` test.
    fn has_listener(&self) -> bool {
        self.shared.listener.is_some()
    }

    /// Calls `OnReceived` on the listener. Does nothing without a listener.
    fn notify_received(
        &self,
        result: i32,
        src_addr: Option<MojomIPEndPoint>,
        data: Option<Vec<u8>>,
    ) {
        if let Some(listener) = &self.shared.listener {
            listener.call(move |listener| listener.on_received(result, src_addr, data));
        }
    }

    /// `CreateSocketWrapper`.
    fn create_socket_wrapper(&self) -> Box<dyn SocketWrapper> {
        Box::new(SocketWrapperImpl::new((self.shared.make_net_socket)()))
    }

    /// `Connect(remote_addr, options, callback)`, with the mojom types.
    pub fn connect_mojom(
        &self,
        remote_addr: &MojomIPEndPoint,
        options: Option<UDPSocketOptions>,
        callback: Box<dyn FnOnce(i32, Option<MojomIPEndPoint>)>,
    ) {
        self.connect_net(&ip_endpoint_from_mojom(remote_addr), options, callback);
    }

    /// `Connect` with a `net::IPEndPoint`.
    fn connect_net(
        &self,
        remote_addr: &IPEndPoint,
        options: Option<UDPSocketOptions>,
        callback: Box<dyn FnOnce(i32, Option<MojomIPEndPoint>)>,
    ) {
        if self.shared.state.borrow().is_connected_or_bound() {
            callback(ERR_SOCKET_IS_CONNECTED, None);
            return;
        }
        let mut wrapper = self.create_socket_wrapper();
        let mut local_addr_out = IPEndPoint::default();
        let result = wrapper.connect(remote_addr, options, &mut local_addr_out);
        if result != OK {
            // The wrapper is dropped, which closes the socket.
            drop(wrapper);
            callback(result, None);
            return;
        }
        {
            let mut state = self.shared.state.borrow_mut();
            debug_assert!(state.wrapped_socket.is_none());
            state.wrapped_socket = Some(wrapper);
            state.is_connected = true;
        }
        callback(result, Some(ip_endpoint_to_mojom(&local_addr_out)));
    }

    /// `Bind(local_addr, options, callback)`, with the mojom types.
    pub fn bind_mojom(
        &self,
        local_addr: &MojomIPEndPoint,
        options: Option<UDPSocketOptions>,
        callback: Box<dyn FnOnce(i32, Option<MojomIPEndPoint>)>,
    ) {
        self.bind_net(&ip_endpoint_from_mojom(local_addr), options, callback);
    }

    /// `Bind` with a `net::IPEndPoint`.
    fn bind_net(
        &self,
        local_addr: &IPEndPoint,
        options: Option<UDPSocketOptions>,
        callback: Box<dyn FnOnce(i32, Option<MojomIPEndPoint>)>,
    ) {
        if self.shared.state.borrow().is_connected_or_bound() {
            callback(ERR_SOCKET_IS_CONNECTED, None);
            return;
        }
        let mut wrapper = self.create_socket_wrapper();
        let mut local_addr_out = IPEndPoint::default();
        let result = wrapper.bind(local_addr, options, &mut local_addr_out);
        if result != OK {
            drop(wrapper);
            callback(result, None);
            return;
        }
        {
            let mut state = self.shared.state.borrow_mut();
            debug_assert!(state.wrapped_socket.is_none());
            state.wrapped_socket = Some(wrapper);
            state.is_bound = true;
        }
        callback(result, Some(ip_endpoint_to_mojom(&local_addr_out)));
    }

    /// Runs `op` on the wrapped socket, if there is one. `op` is not called
    /// before the socket is bound. The callers check `is_bound` first, so the
    /// wrapper is there whenever `op` runs.
    fn with_wrapper(&self, op: impl FnOnce(&mut dyn SocketWrapper) -> i32) -> i32 {
        let mut state = self.shared.state.borrow_mut();
        match state.wrapped_socket.as_mut() {
            Some(wrapper) => op(wrapper.as_mut()),
            None => ERR_UNEXPECTED,
        }
    }

    /// `ReceiveMoreWithBufferSize`. `buffer_size` is the size of each read.
    fn receive_more_net(&self, num_additional_datagrams: u32, buffer_size: u32) {
        if !self.has_listener() {
            return;
        }
        let connected_or_bound = self.shared.state.borrow().is_connected_or_bound();
        if !connected_or_bound {
            self.notify_received(ERR_UNEXPECTED, None, None);
            return;
        }
        if num_additional_datagrams == 0 {
            return;
        }
        // Check for overflow.
        let new_slots = {
            let state = self.shared.state.borrow();
            match state
                .remaining_recv_slots
                .checked_add(num_additional_datagrams)
            {
                Some(new_slots) => new_slots,
                None => return,
            }
        };
        let no_pending_read = {
            let mut state = self.shared.state.borrow_mut();
            state.remaining_recv_slots = new_slots;
            state.recvfrom_buffer.is_none()
        };
        if no_pending_read {
            debug_assert_eq!(num_additional_datagrams, new_slots);
            self.do_recv_from(buffer_size.min(MAX_READ_SIZE));
        }
    }

    /// `DoRecvFrom(buffer_size)`.
    fn do_recv_from(&self, buffer_size: u32) {
        debug_assert!(self.has_listener());
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(buffer_size as usize));
        let outcome = {
            let mut state = self.shared.state.borrow_mut();
            debug_assert!(state.recvfrom_buffer.is_none());
            debug_assert!(state.remaining_recv_slots > 0);
            debug_assert!(MAX_READ_SIZE >= buffer_size);
            state.recvfrom_buffer = Some(buffer.clone());
            let weak = Rc::downgrade(&self.shared);
            let callback: RecvFromCallback = Box::new(move |result| {
                // The socket owns the wrapper, so the callback is dropped with it.
                if let Some(shared) = weak.upgrade() {
                    UDPSocket { shared }.on_recv_from_completed(buffer_size, result);
                }
            });
            let size = i32::try_from(buffer_size).unwrap_or(i32::MAX);
            match state.wrapped_socket.as_mut() {
                Some(wrapper) => wrapper.recv_from(buffer, size, callback),
                None => Err(ERR_UNEXPECTED),
            }
        };
        if outcome != Err(ERR_IO_PENDING) {
            self.on_recv_from_completed(buffer_size, outcome);
        }
    }

    /// `OnRecvFromCompleted(buffer_size, net_result)`. `result` is `Ok((n,
    /// address))` when `n` bytes were read, and `Err(e)` on error.
    fn on_recv_from_completed(&self, buffer_size: u32, result: Result<(i32, IPEndPoint), i32>) {
        let (buffer, is_bound) = {
            let state = self.shared.state.borrow();
            (state.recvfrom_buffer.clone(), state.is_bound)
        };
        debug_assert!(buffer.is_some());
        match result {
            Ok((net_result, address)) => {
                let src_addr = is_bound.then(|| ip_endpoint_to_mojom(&address));
                let data = buffer.map(|buffer| {
                    let count = usize::try_from(net_result).unwrap_or(0);
                    buffer.first(count).to_vec()
                });
                self.notify_received(OK, src_addr, data);
            }
            Err(net_error) => self.notify_received(net_error, None, None),
        }
        let more = {
            let mut state = self.shared.state.borrow_mut();
            state.recvfrom_buffer = None;
            debug_assert!(state.remaining_recv_slots > 0);
            state.remaining_recv_slots = state.remaining_recv_slots.saturating_sub(1);
            state.remaining_recv_slots > 0
        };
        if more {
            self.do_recv_from(buffer_size);
        }
    }

    /// `SetBroadcast(broadcast, callback)`.
    pub fn set_broadcast_mojom(&self, broadcast: bool, callback: Box<dyn FnOnce(i32)>) {
        let net_result = if !self.shared.state.borrow().is_bound {
            ERR_UNEXPECTED
        } else {
            self.with_wrapper(|wrapper| wrapper.set_broadcast(broadcast))
        };
        callback(net_result);
    }

    /// `SetSendBufferSize(send_buffer_size, callback)`.
    pub fn set_send_buffer_size_mojom(
        &self,
        send_buffer_size: i32,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        let net_result = if !self.shared.state.borrow().is_bound {
            ERR_UNEXPECTED
        } else {
            self.with_wrapper(|wrapper| wrapper.set_send_buffer_size(send_buffer_size))
        };
        callback(net_result);
    }

    /// `SetReceiveBufferSize(receive_buffer_size, callback)`.
    pub fn set_receive_buffer_size_mojom(
        &self,
        receive_buffer_size: i32,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        let net_result = if !self.shared.state.borrow().is_bound {
            ERR_UNEXPECTED
        } else {
            self.with_wrapper(|wrapper| wrapper.set_receive_buffer_size(receive_buffer_size))
        };
        callback(net_result);
    }

    /// `SetDiffServCodePoint(dscp, callback)`.
    pub fn set_diff_serv_code_point_mojom(&self, dscp: u8, callback: Box<dyn FnOnce(i32)>) {
        if !self.shared.state.borrow().is_connected_or_bound() {
            callback(ERR_UNEXPECTED);
            return;
        }
        // DSCP is a 6-bit field.
        if dscp > MAX_DSCP {
            callback(ERR_INVALID_ARGUMENT);
            return;
        }
        let net_result = self.with_wrapper(|wrapper| {
            wrapper.set_diff_serv_code_point(DiffServCodePoint::from(dscp))
        });
        callback(net_result);
    }

    /// `JoinGroup(group_address, source_address, callback)`, with the mojom types.
    pub fn join_group_mojom(
        &self,
        group_address: &MojomIPAddress,
        source_address: Option<&MojomIPAddress>,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        self.join_group_net(
            ip_address_from_mojom(group_address),
            source_address.map(ip_address_from_mojom),
            callback,
        );
    }

    /// `JoinGroup` with `net::IPAddress` values.
    pub(crate) fn join_group_net(
        &self,
        group_address: IPAddress,
        source_address: Option<IPAddress>,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        if !self.shared.state.borrow().is_bound {
            callback(ERR_UNEXPECTED);
            return;
        }
        if !group_address.is_valid() {
            callback(ERR_ADDRESS_INVALID);
            return;
        }
        let net_result = self
            .with_wrapper(|wrapper| wrapper.join_group(&group_address, source_address.as_ref()));
        callback(net_result);
    }

    /// `LeaveGroup(group_address, source_address, callback)`, with the mojom types.
    pub fn leave_group_mojom(
        &self,
        group_address: &MojomIPAddress,
        source_address: Option<&MojomIPAddress>,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        self.leave_group_net(
            ip_address_from_mojom(group_address),
            source_address.map(ip_address_from_mojom),
            callback,
        );
    }

    /// `LeaveGroup` with `net::IPAddress` values.
    pub(crate) fn leave_group_net(
        &self,
        group_address: IPAddress,
        source_address: Option<IPAddress>,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        if !self.shared.state.borrow().is_bound {
            callback(ERR_UNEXPECTED);
            return;
        }
        if !group_address.is_valid() {
            callback(ERR_ADDRESS_INVALID);
            return;
        }
        let net_result = self
            .with_wrapper(|wrapper| wrapper.leave_group(&group_address, source_address.as_ref()));
        callback(net_result);
    }

    /// `SendTo(dest_addr, data, traffic_annotation, callback)`, with the mojom types.
    pub fn send_to_mojom(
        &self,
        dest_addr: &MojomIPEndPoint,
        data: Vec<u8>,
        traffic_annotation: &MojomMutableTag,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        self.send_to_net(
            ip_endpoint_from_mojom(dest_addr),
            data,
            traffic_annotation_from_mojom(traffic_annotation),
            callback,
        );
    }

    /// `SendTo` with `net` values.
    pub(crate) fn send_to_net(
        &self,
        dest_addr: IPEndPoint,
        data: Vec<u8>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        if !self.shared.state.borrow().is_bound {
            callback(ERR_UNEXPECTED);
            return;
        }
        self.do_send_to_or_write(Some(dest_addr), data, traffic_annotation, callback);
    }

    /// `Send(data, traffic_annotation, callback)`, with the mojom types.
    pub fn send_mojom(
        &self,
        data: Vec<u8>,
        traffic_annotation: &MojomMutableTag,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        self.send_net(
            data,
            traffic_annotation_from_mojom(traffic_annotation),
            callback,
        );
    }

    /// `Send` with `net` values.
    pub(crate) fn send_net(
        &self,
        data: Vec<u8>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        if !self.shared.state.borrow().is_connected {
            callback(ERR_UNEXPECTED);
            return;
        }
        self.do_send_to_or_write(None, data, traffic_annotation, callback);
    }

    /// `DoSendToOrWrite`: sends now, or queues the request while a send is pending.
    fn do_send_to_or_write(
        &self,
        dest_addr: Option<IPEndPoint>,
        data: Vec<u8>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        let pending_count = self.shared.state.borrow().pending_send_requests.len();
        if pending_count >= MAX_PENDING_SEND_REQUESTS as usize {
            callback(ERR_INSUFFICIENT_RESOURCES);
            return;
        }
        if data.len() > MAX_PACKET_SIZE as usize {
            callback(ERR_MSG_TOO_BIG);
            return;
        }
        // The data is copied now: it may be freed when the caller returns.
        let buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(data));
        let busy = self.shared.state.borrow().send_buffer.is_some();
        if busy {
            self.shared
                .state
                .borrow_mut()
                .pending_send_requests
                .push_back(PendingSendRequest {
                    addr: dest_addr,
                    traffic_annotation,
                    data: buffer,
                    callback,
                });
            return;
        }
        self.do_send_to_or_write_buffer(dest_addr, buffer, traffic_annotation, callback);
    }

    /// `DoSendToOrWriteBuffer`: starts one send on the wrapped socket.
    fn do_send_to_or_write_buffer(
        &self,
        dest_addr: Option<IPEndPoint>,
        buffer: Rc<dyn IOBuffer>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        {
            let mut state = self.shared.state.borrow_mut();
            debug_assert!(state.send_buffer.is_none());
            debug_assert!(state.send_callback.is_none());
            state.send_buffer = Some(buffer.clone());
            state.send_callback = Some(callback);
        }
        let size = buffer.size();
        let tag = traffic_annotation.to_tag();
        let weak: Weak<Shared> = Rc::downgrade(&self.shared);
        let on_done: CompletionOnceCallback = Box::new(move |net_result| {
            if let Some(shared) = weak.upgrade() {
                UDPSocket { shared }.on_send_to_completed(net_result);
            }
        });
        let net_result = self.with_wrapper(|wrapper| match dest_addr {
            Some(dest_addr) => wrapper.send_to(buffer, size, &dest_addr, on_done, &tag),
            None => wrapper.write(buffer, size, on_done, &tag),
        });
        if net_result != ERR_IO_PENDING {
            self.on_send_to_completed(net_result);
        }
    }

    /// `OnSendToCompleted(net_result)`.
    fn on_send_to_completed(&self, net_result: i32) {
        let net_result = net_result.min(OK);
        let callback = {
            let mut state = self.shared.state.borrow_mut();
            debug_assert!(state.send_buffer.is_some());
            debug_assert!(state.send_callback.is_some());
            state.send_buffer = None;
            state.send_callback.take()
        };
        if let Some(callback) = callback {
            callback(net_result);
        }
        let next = self
            .shared
            .state
            .borrow_mut()
            .pending_send_requests
            .pop_front();
        if let Some(request) = next {
            self.do_send_to_or_write_buffer(
                request.addr,
                request.data,
                request.traffic_annotation,
                request.callback,
            );
        }
    }

    /// `Close()`.
    pub fn close(&self) {
        let (callback, buffer, send_buffer, wrapper) = {
            let mut state = self.shared.state.borrow_mut();
            if !state.is_connected_or_bound() {
                return;
            }
            state.is_connected = false;
            state.is_bound = false;
            state.remaining_recv_slots = 0;
            (
                state.send_callback.take(),
                state.recvfrom_buffer.take(),
                state.send_buffer.take(),
                state.wrapped_socket.take(),
            )
        };
        // The callbacks and the wrapper are dropped outside the borrow, since
        // dropping them can run code.
        drop(callback);
        drop(buffer);
        drop(send_buffer);
        drop(wrapper);
    }
}

impl MojomUdpSocket for UDPSocket {
    fn bind(
        &self,
        local_addr: MojomIPEndPoint,
        socket_options: Option<UDPSocketOptions>,
        callback: Box<dyn FnOnce(i32, Option<MojomIPEndPoint>)>,
    ) {
        self.bind_mojom(&local_addr, socket_options, callback);
    }

    fn connect(
        &self,
        remote_addr: MojomIPEndPoint,
        socket_options: Option<UDPSocketOptions>,
        callback: Box<dyn FnOnce(i32, Option<MojomIPEndPoint>)>,
    ) {
        self.connect_mojom(&remote_addr, socket_options, callback);
    }

    fn set_broadcast(&self, broadcast: bool, callback: Box<dyn FnOnce(i32)>) {
        self.set_broadcast_mojom(broadcast, callback);
    }

    fn set_send_buffer_size(&self, send_buffer_size: i32, callback: Box<dyn FnOnce(i32)>) {
        self.set_send_buffer_size_mojom(send_buffer_size, callback);
    }

    fn set_receive_buffer_size(&self, receive_buffer_size: i32, callback: Box<dyn FnOnce(i32)>) {
        self.set_receive_buffer_size_mojom(receive_buffer_size, callback);
    }

    fn set_diff_serv_code_point(&self, dscp: u8, callback: Box<dyn FnOnce(i32)>) {
        self.set_diff_serv_code_point_mojom(dscp, callback);
    }

    fn join_group(
        &self,
        group_address: MojomIPAddress,
        source_address: Option<MojomIPAddress>,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        self.join_group_mojom(&group_address, source_address.as_ref(), callback);
    }

    fn leave_group(
        &self,
        group_address: MojomIPAddress,
        source_address: Option<MojomIPAddress>,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        self.leave_group_mojom(&group_address, source_address.as_ref(), callback);
    }

    fn receive_more(&self, num_additional_datagrams: u32) {
        self.receive_more_net(num_additional_datagrams, MAX_READ_SIZE);
    }

    fn receive_more_with_buffer_size(&self, num_additional_datagrams: u32, buffer_size: u32) {
        self.receive_more_net(num_additional_datagrams, buffer_size);
    }

    fn send_to(
        &self,
        dest_addr: MojomIPEndPoint,
        data: Vec<u8>,
        traffic_annotation: MojomMutableTag,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        self.send_to_mojom(&dest_addr, data, &traffic_annotation, callback);
    }

    fn send(
        &self,
        data: Vec<u8>,
        traffic_annotation: MojomMutableTag,
        callback: Box<dyn FnOnce(i32)>,
    ) {
        self.send_mojom(data, &traffic_annotation, callback);
    }

    fn close(&self) {
        UDPSocket::close(self);
    }
}
