// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/udp_socket_unittest.cc`, with the helpers of
//! `services/network/test/udp_socket_test_util.cc`.
//!
//! The C++ tests run the socket on real loopback sockets. Here the platform
//! socket is [`StdNetUdpSocket`], which uses `std::net::UdpSocket`, so the
//! tests still send and receive real datagrams, and join real multicast
//! groups. `std` cannot set the socket buffer sizes, the DSCP, the
//! `SO_REUSEADDR` option or `IPV6_V6ONLY`. For those, the fake accepts the
//! value and does not apply it. The tests check only the returned results, as
//! the C++ tests do.
//!
//! Mojo pipes run in one thread here. A call is delivered when the queue runs,
//! so the "Sync" helpers run the queue and the sockets until the reply
//! arrives, as the C++ `TestFuture` runs a `RunLoop`.
//!
//! Each test runs on its own `Env`, so the tests do not share state.

use std::cell::RefCell;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket as StdUdpSocket};
use std::rc::{Rc, Weak};
use std::time::Duration;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MojomMutableTag;
use chromium_mojom::services::network::public::mojom::udp_socket::{
    UDPSocket as MojomUdpSocket, UDPSocketListener, UDPSocketOptions,
};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    ERR_ADDRESS_INVALID, ERR_ADDRESS_IN_USE, ERR_FAILED, ERR_INSUFFICIENT_RESOURCES,
    ERR_INVALID_ARGUMENT, ERR_IO_PENDING, ERR_MSG_TOO_BIG, ERR_NOT_IMPLEMENTED,
    ERR_SOCKET_IS_CONNECTED, ERR_UNEXPECTED, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::diff_serv_code_point::{DiffServCodePoint, DSCP_AF41, DSCP_DEFAULT, DSCP_EF};
use net_socket_s2::datagram_server_socket::RecvFromCallback;

use super::*;

/// `kDatagramSize`.
const DATAGRAM_SIZE: usize = 255;

/// The annotation that the C++ tests pass as `TRAFFIC_ANNOTATION_FOR_TESTS`.
/// The fakes only pass the annotation on, so its value does not matter here.
fn test_traffic_annotation() -> MojomMutableTag {
    MojomMutableTag {
        unique_id_hash_code: 0,
    }
}

/// `GetLocalHostWithAnyPort()`.
fn get_local_host_with_any_port() -> IPEndPoint {
    IPEndPoint::new(IPAddress::from_ipv4(127, 0, 0, 1), 0, None)
}

/// `CreateTestMessage(initial, size)`.
fn create_test_message(initial: u8, size: usize) -> Vec<u8> {
    (0..size)
        .map(|i| ((i + initial as usize) % 256) as u8)
        .collect()
}

/// `net::IPEndPoint` as a `std` socket address. `None` if the address is invalid.
fn to_socket_addr(endpoint: &IPEndPoint) -> Option<SocketAddr> {
    let bytes = endpoint.address().bytes().span();
    let ip = match bytes.len() {
        4 => IpAddr::V4(Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3])),
        16 => {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(bytes);
            IpAddr::V6(Ipv6Addr::from(octets))
        }
        _ => return None,
    };
    Some(SocketAddr::new(ip, endpoint.port()))
}

/// A `std` socket address as `net::IPEndPoint`.
fn to_ip_endpoint(addr: SocketAddr) -> IPEndPoint {
    let address = match addr.ip() {
        IpAddr::V4(ip) => IPAddress::new(&ip.octets()),
        IpAddr::V6(ip) => IPAddress::new(&ip.octets()),
    };
    IPEndPoint::new(address, addr.port(), None)
}

/// The net error for an I/O error of the platform socket.
fn io_error_to_net(error: &io::Error) -> i32 {
    match error.kind() {
        io::ErrorKind::AddrInUse => ERR_ADDRESS_IN_USE,
        io::ErrorKind::AddrNotAvailable => ERR_ADDRESS_INVALID,
        _ => ERR_FAILED,
    }
}

/// Reads one datagram without blocking. A datagram longer than `len` is
/// `ERR_MSG_TOO_BIG`, as the posix socket reports it.
fn try_recv(socket: &StdUdpSocket, len: usize) -> io::Result<Result<(Vec<u8>, SocketAddr), i32>> {
    // One byte more than `len`, so that a longer datagram is seen.
    let mut buf = vec![0u8; len + 1];
    let (count, addr) = socket.recv_from(&mut buf)?;
    if count > len {
        return Ok(Err(ERR_MSG_TOO_BIG));
    }
    buf.truncate(count);
    Ok(Ok((buf, addr)))
}

/// A read that waits for the socket.
struct PendingRead {
    buf: Rc<dyn IOBuffer>,
    len: usize,
    callback: RecvFromCallback,
}

/// The state of one [`StdNetUdpSocket`]. The registry keeps a `Weak`
/// reference, so the socket is closed when its wrapper goes away.
#[derive(Default)]
struct NetCore {
    socket: Option<StdUdpSocket>,
    connected: bool,
    pending_read: Option<PendingRead>,
    /// Options that were set before bind() or connect() made the socket. The
    /// posix socket has them from Open(), so they are applied when it is made.
    settings: PendingSettings,
}

#[derive(Default)]
struct PendingSettings {
    broadcast: Option<bool>,
    multicast_loop: Option<bool>,
    multicast_ttl: Option<u32>,
}

type Registry = Rc<RefCell<Vec<Weak<RefCell<NetCore>>>>>;

/// Runs the reads that wait for the sockets. A callback runs with no borrow
/// held, since it can start another read.
fn poll_pending_reads(registry: &Registry) {
    let cores: Vec<Rc<RefCell<NetCore>>> = {
        let mut list = registry.borrow_mut();
        list.retain(|core| core.strong_count() > 0);
        list.iter().filter_map(Weak::upgrade).collect()
    };
    for core in cores {
        let Some(PendingRead { buf, len, callback }) = core.borrow_mut().pending_read.take() else {
            continue;
        };
        let outcome = {
            let state = core.borrow();
            match state.socket.as_ref() {
                Some(socket) => try_recv(socket, len),
                None => Err(io::Error::from(io::ErrorKind::NotConnected)),
            }
        };
        match outcome {
            Ok(Ok((data, addr))) => {
                fill_buffer(&buf, &data);
                callback(Ok((data.len() as i32, to_ip_endpoint(addr))));
            }
            Ok(Err(net_error)) => callback(Err(net_error)),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                core.borrow_mut().pending_read = Some(PendingRead { buf, len, callback });
            }
            Err(error) => callback(Err(io_error_to_net(&error))),
        }
    }
}

/// Stores the datagram in a buffer that a read shares.
fn fill_buffer(buf: &Rc<dyn IOBuffer>, data: &[u8]) {
    let filled = buf.fill(data);
    debug_assert!(filled, "the buffer holds the datagram");
}

/// The platform socket of the tests: a `std` UDP socket, without blocking.
pub struct StdNetUdpSocket {
    core: Rc<RefCell<NetCore>>,
    registry: Registry,
}

impl StdNetUdpSocket {
    fn new(registry: Registry) -> Self {
        Self {
            core: Rc::new(RefCell::new(NetCore::default())),
            registry,
        }
    }

    /// Keeps `socket` and lets the registry poll its reads. The options that
    /// were set before it existed are applied first.
    fn install(&self, socket: StdUdpSocket) -> i32 {
        let settings = std::mem::take(&mut self.core.borrow_mut().settings);
        let applied = [
            settings
                .broadcast
                .map(|broadcast| socket.set_broadcast(broadcast)),
            settings
                .multicast_loop
                .map(|loopback| socket.set_multicast_loop_v4(loopback)),
            settings
                .multicast_ttl
                .map(|ttl| socket.set_multicast_ttl_v4(ttl)),
        ];
        for result in applied.into_iter().flatten() {
            if let Err(error) = result {
                return io_error_to_net(&error);
            }
        }
        self.core.borrow_mut().socket = Some(socket);
        self.registry.borrow_mut().push(Rc::downgrade(&self.core));
        OK
    }

    /// Sets an option on the socket, or records it until the socket is made.
    fn set_option(
        &self,
        apply: impl FnOnce(&StdUdpSocket) -> io::Result<()>,
        record: impl FnOnce(&mut PendingSettings),
    ) -> i32 {
        let mut core = self.core.borrow_mut();
        let core = &mut *core;
        match core.socket.as_ref() {
            Some(socket) => match apply(socket) {
                Ok(()) => OK,
                Err(error) => io_error_to_net(&error),
            },
            None => {
                record(&mut core.settings);
                OK
            }
        }
    }

    /// Runs `op` on the socket, or returns `ERR_UNEXPECTED` if there is none.
    fn with_socket<T>(&self, op: impl FnOnce(&StdUdpSocket) -> io::Result<T>) -> Result<T, i32> {
        let core = self.core.borrow();
        match core.socket.as_ref() {
            Some(socket) => op(socket).map_err(|error| io_error_to_net(&error)),
            None => Err(ERR_UNEXPECTED),
        }
    }

    /// Runs a `std` call that returns nothing, and gives the net result.
    fn result_of(&self, op: impl FnOnce(&StdUdpSocket) -> io::Result<()>) -> i32 {
        match self.with_socket(op) {
            Ok(()) => OK,
            Err(net_error) => net_error,
        }
    }

    /// Sends a datagram. A send that would block is retried until it works.
    fn send(&self, data: &[u8], target: Option<SocketAddr>) -> i32 {
        loop {
            let outcome = {
                let core = self.core.borrow();
                match (core.socket.as_ref(), target) {
                    (Some(socket), Some(target)) => socket.send_to(data, target),
                    (Some(socket), None) => socket.send(data),
                    (None, _) => return ERR_UNEXPECTED,
                }
            };
            match outcome {
                Ok(count) => return i32::try_from(count).unwrap_or(i32::MAX),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_micros(100));
                }
                Err(error) => return io_error_to_net(&error),
            }
        }
    }
}

impl NetUdpSocket for StdNetUdpSocket {
    fn open(&mut self, _address_family: AddressFamily) -> i32 {
        // The socket is made by bind() or connect(), which know the address.
        OK
    }

    fn connect(&mut self, remote_addr: &IPEndPoint) -> i32 {
        let Some(target) = to_socket_addr(remote_addr) else {
            return ERR_ADDRESS_INVALID;
        };
        let unspecified = if target.is_ipv4() {
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        } else {
            IpAddr::V6(Ipv6Addr::UNSPECIFIED)
        };
        let made = StdUdpSocket::bind(SocketAddr::new(unspecified, 0)).and_then(|socket| {
            socket.connect(target)?;
            socket.set_nonblocking(true)?;
            Ok(socket)
        });
        match made {
            Ok(socket) => {
                let net_error = self.install(socket);
                if net_error == OK {
                    self.core.borrow_mut().connected = true;
                }
                net_error
            }
            Err(error) => io_error_to_net(&error),
        }
    }

    fn bind(&mut self, local_addr: &IPEndPoint) -> i32 {
        let Some(local) = to_socket_addr(local_addr) else {
            return ERR_ADDRESS_INVALID;
        };
        match StdUdpSocket::bind(local).and_then(|socket| {
            socket.set_nonblocking(true)?;
            Ok(socket)
        }) {
            Ok(socket) => self.install(socket),
            Err(error) => io_error_to_net(&error),
        }
    }

    fn get_local_address(&self, address: &mut IPEndPoint) -> i32 {
        match self.with_socket(|socket| socket.local_addr()) {
            Ok(local) => {
                *address = to_ip_endpoint(local);
                OK
            }
            Err(net_error) => net_error,
        }
    }

    fn close(&mut self) {
        let (socket, pending) = {
            let mut core = self.core.borrow_mut();
            core.connected = false;
            (core.socket.take(), core.pending_read.take())
        };
        // A read that was pending is abandoned: its callback does not run.
        drop(pending);
        drop(socket);
    }

    fn allow_address_reuse(&mut self) -> i32 {
        // std cannot set SO_REUSEADDR. The tests bind to port 0 or to a port
        // that was closed, so they do not need it.
        OK
    }

    fn allow_address_sharing_for_multicast(&mut self) -> i32 {
        // As for allow_address_reuse(). Every test socket that joins a group
        // binds to its own port.
        OK
    }

    fn set_broadcast(&mut self, broadcast: bool) -> i32 {
        self.set_option(
            |socket| socket.set_broadcast(broadcast),
            |settings| settings.broadcast = Some(broadcast),
        )
    }

    fn set_multicast_interface(&mut self, interface_index: u32) -> i32 {
        // Index 0 is the default interface. std cannot pick another one by index.
        if interface_index == 0 {
            OK
        } else {
            ERR_NOT_IMPLEMENTED
        }
    }

    fn set_multicast_loopback_mode(&mut self, loopback: bool) -> i32 {
        self.set_option(
            |socket| socket.set_multicast_loop_v4(loopback),
            |settings| settings.multicast_loop = Some(loopback),
        )
    }

    fn set_multicast_time_to_live(&mut self, time_to_live: i32) -> i32 {
        // As UDPSocketPosix::SetMulticastTimeToLive.
        if self.core.borrow().connected {
            return ERR_SOCKET_IS_CONNECTED;
        }
        if !(0..=255).contains(&time_to_live) {
            return ERR_INVALID_ARGUMENT;
        }
        let ttl = time_to_live as u32;
        self.set_option(
            |socket| socket.set_multicast_ttl_v4(ttl),
            |settings| settings.multicast_ttl = Some(ttl),
        )
    }

    fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
        // std cannot set SO_RCVBUF. The value is accepted and not applied.
        OK
    }

    fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
        // std cannot set SO_SNDBUF. The value is accepted and not applied.
        OK
    }

    fn set_ipv6_only(&mut self, _ipv6_only: bool) -> i32 {
        // std cannot set IPV6_V6ONLY. The tests use IPv4 only.
        OK
    }

    fn set_diff_serv_code_point(&mut self, _dscp: DiffServCodePoint) -> i32 {
        // std cannot set IP_TOS. The value is accepted and not applied.
        OK
    }

    fn join_group(&mut self, group_address: &IPAddress) -> i32 {
        match group_address.bytes().span() {
            [a, b, c, d] => {
                let group = Ipv4Addr::new(*a, *b, *c, *d);
                self.result_of(|socket| socket.join_multicast_v4(&group, &Ipv4Addr::UNSPECIFIED))
            }
            span if span.len() == 16 => {
                let mut octets = [0u8; 16];
                octets.copy_from_slice(span);
                let group = Ipv6Addr::from(octets);
                self.result_of(|socket| socket.join_multicast_v6(&group, 0))
            }
            _ => ERR_ADDRESS_INVALID,
        }
    }

    fn join_source_group(
        &mut self,
        _group_address: &IPAddress,
        _source_address: &IPAddress,
    ) -> i32 {
        // std has no source-specific multicast.
        ERR_NOT_IMPLEMENTED
    }

    fn leave_group(&mut self, group_address: &IPAddress) -> i32 {
        match group_address.bytes().span() {
            [a, b, c, d] => {
                let group = Ipv4Addr::new(*a, *b, *c, *d);
                self.result_of(|socket| socket.leave_multicast_v4(&group, &Ipv4Addr::UNSPECIFIED))
            }
            span if span.len() == 16 => {
                let mut octets = [0u8; 16];
                octets.copy_from_slice(span);
                let group = Ipv6Addr::from(octets);
                self.result_of(|socket| socket.leave_multicast_v6(&group, 0))
            }
            _ => ERR_ADDRESS_INVALID,
        }
    }

    fn leave_source_group(
        &mut self,
        _group_address: &IPAddress,
        _source_address: &IPAddress,
    ) -> i32 {
        // std has no source-specific multicast.
        ERR_NOT_IMPLEMENTED
    }

    fn send_to(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        address: &IPEndPoint,
        _callback: CompletionOnceCallback,
        _traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        let Some(target) = to_socket_addr(address) else {
            return ERR_ADDRESS_INVALID;
        };
        // The send finishes now, so the callback is not used.
        self.send(
            buf.first(usize::try_from(buf_len).unwrap_or(0)),
            Some(target),
        )
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        _callback: CompletionOnceCallback,
        _traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        self.send(buf.first(usize::try_from(buf_len).unwrap_or(0)), None)
    }

    fn recv_from(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32> {
        let len = usize::try_from(buf_len).unwrap_or(0);
        let outcome = {
            let core = self.core.borrow();
            match core.socket.as_ref() {
                Some(socket) => try_recv(socket, len),
                None => return Err(ERR_UNEXPECTED),
            }
        };
        match outcome {
            Ok(Ok((data, addr))) => {
                fill_buffer(&buf, &data);
                Ok((data.len() as i32, to_ip_endpoint(addr)))
            }
            Ok(Err(net_error)) => Err(net_error),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                self.core.borrow_mut().pending_read = Some(PendingRead { buf, len, callback });
                Err(ERR_IO_PENDING)
            }
            Err(error) => Err(io_error_to_net(&error)),
        }
    }
}

/// The objects of one test: the queue of the mojo pipes, the sockets, and the
/// pipes that must stay open while the test runs.
struct Env {
    queue: TaskQueue,
    registry: Registry,
    keep_alive: RefCell<Vec<Box<dyn std::any::Any>>>,
}

impl Env {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            queue: TaskQueue::default(),
            registry: Rc::new(RefCell::new(Vec::new())),
            keep_alive: RefCell::new(Vec::new()),
        })
    }

    /// `SocketFactory::CreateUDPSocket`'s platform socket: a real `std` socket.
    fn socket_factory(&self) -> Rc<dyn Fn() -> Box<dyn NetUdpSocket>> {
        let registry = self.registry.clone();
        Rc::new(move || -> Box<dyn NetUdpSocket> {
            Box::new(StdNetUdpSocket::new(registry.clone()))
        })
    }

    /// Runs the queued calls, and the reads of the sockets, until `done` holds.
    fn wait_until(&self, done: impl Fn() -> bool) {
        for _ in 0..20_000 {
            self.flush();
            if done() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the calls did not finish in 20 seconds");
    }

    /// `FlushForTesting`: runs what is due now.
    fn flush(&self) {
        self.queue.run_until_idle();
        poll_pending_reads(&self.registry);
        self.queue.run_until_idle();
    }

    /// Keeps `value` alive until the test ends.
    fn keep(&self, value: impl std::any::Any) {
        self.keep_alive.borrow_mut().push(Box::new(value));
    }

    /// `SocketFactory::CreateUDPSocket`: a socket that is bound to a new pipe.
    /// The pipe stays open until the test ends.
    fn create_udp_socket(
        self: &Rc<Self>,
        listener: Option<PendingRemote<dyn UDPSocketListener>>,
    ) -> (Remote<dyn MojomUdpSocket>, UDPSocket) {
        let socket = UDPSocket::new(listener, None, self.socket_factory());
        let (remote, receiver) = bindings::pipe::<dyn MojomUdpSocket>(&self.queue);
        let target: Rc<dyn MojomUdpSocket> = Rc::new(socket.clone());
        self.keep(receiver.bind(target));
        (remote.bind(), socket)
    }

    /// A socket that is not bound to a pipe, for tests that call the object
    /// directly. The pipe is bound by the caller.
    fn new_socket(&self, listener: Option<PendingRemote<dyn UDPSocketListener>>) -> UDPSocket {
        UDPSocket::new(listener, None, self.socket_factory())
    }

    /// `mojo::Receiver<mojom::UDPSocketListener>` bound to a new pipe.
    fn listener_pipe(&self, listener: &Rc<TestListener>) -> PendingRemote<dyn UDPSocketListener> {
        let (remote, receiver) = bindings::pipe::<dyn UDPSocketListener>(&self.queue);
        let target: Rc<dyn UDPSocketListener> = listener.clone();
        self.keep(receiver.bind(target));
        remote
    }
}

/// `test::UDPSocketTestHelper`: the calls on one socket, run to the end.
struct Helper<'a> {
    env: &'a Env,
    socket: &'a Remote<dyn MojomUdpSocket>,
}

impl<'a> Helper<'a> {
    fn new(env: &'a Env, socket: &'a Remote<dyn MojomUdpSocket>) -> Self {
        Self { env, socket }
    }

    /// Runs `call` on the socket, and returns what the reply carried.
    fn reply<T: 'static>(
        &self,
        call: impl FnOnce(&dyn MojomUdpSocket, Box<dyn FnOnce(T)>) + 'static,
    ) -> T {
        let slot: Rc<RefCell<Option<T>>> = Rc::new(RefCell::new(None));
        let writer = slot.clone();
        self.socket.call(move |socket| {
            call(
                socket,
                Box::new(move |value| {
                    *writer.borrow_mut() = Some(value);
                }),
            )
        });
        self.env.wait_until(|| slot.borrow().is_some());
        let value = slot.borrow_mut().take();
        value.expect("the reply arrived")
    }

    fn net_error(
        &self,
        call: impl FnOnce(&dyn MojomUdpSocket, Box<dyn FnOnce(i32)>) + 'static,
    ) -> i32 {
        self.reply(call)
    }

    /// `ConnectSync`. Writes the local address when there is one.
    fn connect_sync(
        &self,
        remote_addr: &IPEndPoint,
        options: Option<UDPSocketOptions>,
        local_addr_out: &mut IPEndPoint,
    ) -> i32 {
        let remote = ip_endpoint_to_mojom(remote_addr);
        let (net_error, local) = self.reply(move |socket, done| {
            socket.connect(
                remote,
                options,
                Box::new(move |result, local| done((result, local))),
            )
        });
        if let Some(local) = local {
            *local_addr_out = ip_endpoint_from_mojom(&local);
        }
        net_error
    }

    /// `BindSync`. Writes the local address when there is one.
    fn bind_sync(
        &self,
        local_addr: &IPEndPoint,
        options: Option<UDPSocketOptions>,
        local_addr_out: &mut IPEndPoint,
    ) -> i32 {
        let local = ip_endpoint_to_mojom(local_addr);
        let (net_error, bound) = self.reply(move |socket, done| {
            socket.bind(
                local,
                options,
                Box::new(move |result, bound| done((result, bound))),
            )
        });
        if let Some(bound) = bound {
            *local_addr_out = ip_endpoint_from_mojom(&bound);
        }
        net_error
    }

    fn send_to_sync(&self, remote_addr: &IPEndPoint, data: Vec<u8>) -> i32 {
        let dest = ip_endpoint_to_mojom(remote_addr);
        self.net_error(move |socket, done| {
            socket.send_to(dest, data, test_traffic_annotation(), done)
        })
    }

    fn send_sync(&self, data: Vec<u8>) -> i32 {
        self.net_error(move |socket, done| socket.send(data, test_traffic_annotation(), done))
    }

    fn set_broadcast_sync(&self, broadcast: bool) -> i32 {
        self.net_error(move |socket, done| socket.set_broadcast(broadcast, done))
    }

    fn set_send_buffer_size_sync(&self, send_buffer_size: i32) -> i32 {
        self.net_error(move |socket, done| socket.set_send_buffer_size(send_buffer_size, done))
    }

    fn set_receive_buffer_size_sync(&self, receive_buffer_size: i32) -> i32 {
        self.net_error(move |socket, done| {
            socket.set_receive_buffer_size(receive_buffer_size, done)
        })
    }

    fn set_diff_serv_code_point_sync(&self, dscp: u8) -> i32 {
        self.net_error(move |socket, done| socket.set_diff_serv_code_point(dscp, done))
    }

    fn join_group_sync(&self, group_address: &IPAddress) -> i32 {
        let group = ip_address_to_mojom(group_address);
        self.net_error(move |socket, done| socket.join_group(group, None, done))
    }

    fn leave_group_sync(&self, group_address: &IPAddress) -> i32 {
        let group = ip_address_to_mojom(group_address);
        self.net_error(move |socket, done| socket.leave_group(group, None, done))
    }
}

/// A `net::IPAddress` as the mojom struct.
fn ip_address_to_mojom(
    address: &IPAddress,
) -> chromium_mojom::services::network::public::mojom::ip_address::IPAddress {
    chromium_mojom::services::network::public::mojom::ip_address::IPAddress {
        address_bytes: address.bytes().span().to_vec(),
    }
}

/// `test::UDPSocketListenerImpl::ReceivedResult`.
#[derive(Clone, Debug, PartialEq)]
struct ReceivedResult {
    net_error: i32,
    src_addr: Option<IPEndPoint>,
    data: Option<Vec<u8>>,
}

/// `test::UDPSocketListenerImpl`: records what the socket receives.
#[derive(Default)]
struct TestListener {
    results: RefCell<Vec<ReceivedResult>>,
}

impl TestListener {
    fn results(&self) -> Vec<ReceivedResult> {
        self.results.borrow().clone()
    }

    fn result_count(&self) -> usize {
        self.results.borrow().len()
    }
}

impl UDPSocketListener for TestListener {
    fn on_received(
        &self,
        result: i32,
        src_addr: Option<chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint>,
        data: Option<Vec<u8>>,
    ) {
        // OnReceived() is never called with a positive result.
        debug_assert!(result <= 0);
        debug_assert!(result < 0 || data.is_some());
        self.results.borrow_mut().push(ReceivedResult {
            net_error: result,
            src_addr: src_addr.as_ref().map(ip_endpoint_from_mojom),
            data,
        });
    }
}

/// `UDPSocketListenerImpl::WaitForReceivedResults(count)`.
fn wait_for_received_results(env: &Env, listener: &TestListener, count: usize) {
    env.wait_until(|| listener.result_count() >= count);
}

/// `SetWrappedSocket`.
fn set_wrapped_socket(socket: &UDPSocket, wrapper: Box<dyn SocketWrapper>) {
    socket.shared.state.borrow_mut().wrapped_socket = Some(wrapper);
}

/// `GetRemainingRecvSlots`.
fn get_remaining_recv_slots(socket: &UDPSocket) -> u32 {
    socket.shared.state.borrow().remaining_recv_slots
}

/// The state of [`HangingUDPSocket`], shared with the test.
#[derive(Default)]
struct HangingState {
    expected_data: Vec<u8>,
    should_complete_requests: bool,
    pending_io_buffers: Vec<Rc<dyn IOBuffer>>,
    pending_io_buffer_lengths: Vec<i32>,
    pending_send_requests: Vec<CompletionOnceCallback>,
}

/// `HangingUDPSocket`: a mock that returns `ERR_IO_PENDING` for SendTo().
struct HangingUDPSocket {
    state: Rc<RefCell<HangingState>>,
}

impl SocketWrapper for HangingUDPSocket {
    fn bind(&mut self, _: &IPEndPoint, _: Option<UDPSocketOptions>, _: &mut IPEndPoint) -> i32 {
        OK
    }

    fn send_to(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        _address: &IPEndPoint,
        callback: CompletionOnceCallback,
        _traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        let mut state = self.state.borrow_mut();
        let len = usize::try_from(buf_len).unwrap_or(0);
        assert_eq!(state.expected_data.as_slice(), buf.first(len));
        if state.should_complete_requests {
            return OK;
        }
        state.pending_io_buffers.push(buf);
        state.pending_io_buffer_lengths.push(buf_len);
        state.pending_send_requests.push(callback);
        ERR_IO_PENDING
    }

    fn write(
        &mut self,
        _: Rc<dyn IOBuffer>,
        _: i32,
        _: CompletionOnceCallback,
        _: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        unreachable!("Write is not expected")
    }
    fn connect(&mut self, _: &IPEndPoint, _: Option<UDPSocketOptions>, _: &mut IPEndPoint) -> i32 {
        unreachable!("Connect is not expected")
    }
    fn set_broadcast(&mut self, _: bool) -> i32 {
        unreachable!("SetBroadcast is not expected")
    }
    fn set_send_buffer_size(&mut self, _: i32) -> i32 {
        unreachable!("SetSendBufferSize is not expected")
    }
    fn set_receive_buffer_size(&mut self, _: i32) -> i32 {
        unreachable!("SetReceiveBufferSize is not expected")
    }
    fn set_diff_serv_code_point(&mut self, _: DiffServCodePoint) -> i32 {
        unreachable!("SetDiffServCodePoint is not expected")
    }
    fn join_group(&mut self, _: &IPAddress, _: Option<&IPAddress>) -> i32 {
        unreachable!("JoinGroup is not expected")
    }
    fn leave_group(&mut self, _: &IPAddress, _: Option<&IPAddress>) -> i32 {
        unreachable!("LeaveGroup is not expected")
    }
    fn recv_from(
        &mut self,
        _: Rc<dyn IOBuffer>,
        _: i32,
        _: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32> {
        unreachable!("RecvFrom is not expected")
    }
}

/// `HangingUDPSocket::CompleteAllPendingRequests`. The callbacks run with no
/// borrow held, since each one can send the next request.
fn complete_all_pending_requests(state: &Rc<RefCell<HangingState>>) {
    let callbacks = {
        let mut state = state.borrow_mut();
        state.should_complete_requests = true;
        std::mem::take(&mut state.pending_send_requests)
    };
    for callback in callbacks {
        callback(OK);
    }
}

/// `ZeroByteReadUDPSocket`: a mock whose read returns 0 bytes.
struct ZeroByteReadUDPSocket;

impl SocketWrapper for ZeroByteReadUDPSocket {
    fn bind(&mut self, _: &IPEndPoint, _: Option<UDPSocketOptions>, _: &mut IPEndPoint) -> i32 {
        OK
    }

    fn recv_from(
        &mut self,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32> {
        Ok((0, get_local_host_with_any_port()))
    }

    fn connect(&mut self, _: &IPEndPoint, _: Option<UDPSocketOptions>, _: &mut IPEndPoint) -> i32 {
        unreachable!("Connect is not expected")
    }
    fn send_to(
        &mut self,
        _: Rc<dyn IOBuffer>,
        _: i32,
        _: &IPEndPoint,
        _: CompletionOnceCallback,
        _: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        unreachable!("SendTo is not expected")
    }
    fn write(
        &mut self,
        _: Rc<dyn IOBuffer>,
        _: i32,
        _: CompletionOnceCallback,
        _: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        unreachable!("Write is not expected")
    }
    fn set_broadcast(&mut self, _: bool) -> i32 {
        unreachable!("SetBroadcast is not expected")
    }
    fn set_send_buffer_size(&mut self, _: i32) -> i32 {
        unreachable!("SetSendBufferSize is not expected")
    }
    fn set_receive_buffer_size(&mut self, _: i32) -> i32 {
        unreachable!("SetReceiveBufferSize is not expected")
    }
    fn set_diff_serv_code_point(&mut self, _: DiffServCodePoint) -> i32 {
        unreachable!("SetDiffServCodePoint is not expected")
    }
    fn join_group(&mut self, _: &IPAddress, _: Option<&IPAddress>) -> i32 {
        unreachable!("JoinGroup is not expected")
    }
    fn leave_group(&mut self, _: &IPAddress, _: Option<&IPAddress>) -> i32 {
        unreachable!("LeaveGroup is not expected")
    }
}

#[test]
fn settings() {
    let env = Env::new();
    let (socket_remote, _socket) = env.create_udp_socket(None);
    let any_port = get_local_host_with_any_port();
    let helper = Helper::new(&env, &socket_remote);

    let mut local_addr = IPEndPoint::default();
    let options = UDPSocketOptions {
        send_buffer_size: 1024,
        receive_buffer_size: 2048,
        ..Default::default()
    };
    assert_eq!(
        OK,
        helper.bind_sync(&any_port, Some(options), &mut local_addr)
    );
    assert_ne!(local_addr.to_string(), any_port.to_string());
}

// Tests that Send() is used after Bind() is not supported. Send() should only
// be used after Connect().
#[test]
fn test_send_with_bind() {
    let env = Env::new();
    let (socket_remote, _socket) = env.create_udp_socket(None);
    let mut server_addr = get_local_host_with_any_port();

    // Bind() the socket.
    let helper = Helper::new(&env, &socket_remote);
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    // Connect() has not been used, so Send() is not supported.
    let test_msg = vec![1];
    assert_eq!(ERR_UNEXPECTED, helper.send_sync(test_msg));
}

// Tests that when SendTo() is used after Connect() is not supported. SendTo()
// should only be used after Bind().
#[test]
fn test_send_to_with_connect() {
    let env = Env::new();
    // Create a server socket to listen for incoming datagrams.
    let listener = Rc::new(TestListener::default());
    let (server_socket, _server) = env.create_udp_socket(Some(env.listener_pipe(&listener)));
    let mut server_addr = get_local_host_with_any_port();
    let helper = Helper::new(&env, &server_socket);
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    // Create a client socket to send datagrams.
    let (client_socket, _client) = env.create_udp_socket(None);
    let mut client_addr = get_local_host_with_any_port();
    let client_helper = Helper::new(&env, &client_socket);
    assert_eq!(
        OK,
        client_helper.connect_sync(&server_addr, None, &mut client_addr)
    );

    let test_msg = vec![1];
    assert_eq!(
        ERR_UNEXPECTED,
        client_helper.send_to_sync(&server_addr, test_msg)
    );
}

// Tests that the sequence of calling Bind()/Connect() and setters is
// important.
#[test]
fn test_unexpected_sequences() {
    let env = Env::new();
    let (socket_remote, _socket) = env.create_udp_socket(None);
    let helper = Helper::new(&env, &socket_remote);
    let mut local_addr = get_local_host_with_any_port();

    // Now these Setters should not work before Bind().
    assert_eq!(ERR_UNEXPECTED, helper.set_broadcast_sync(true));
    assert_eq!(ERR_UNEXPECTED, helper.set_send_buffer_size_sync(4096));
    assert_eq!(ERR_UNEXPECTED, helper.set_receive_buffer_size_sync(4096));
    assert_eq!(
        ERR_UNEXPECTED,
        helper.set_diff_serv_code_point_sync(DSCP_AF41 as u8)
    );

    // Now Bind() the socket.
    assert_eq!(
        OK,
        helper.bind_sync(&local_addr.clone(), None, &mut local_addr)
    );

    // Setting the buffer size should now succeed.
    assert_eq!(OK, helper.set_send_buffer_size_sync(4096));
    assert_eq!(OK, helper.set_receive_buffer_size_sync(4096));

    // Calling Connect() after Bind() should fail because they can't be both used.
    assert_eq!(
        ERR_SOCKET_IS_CONNECTED,
        helper.connect_sync(&local_addr.clone(), None, &mut local_addr)
    );

    // Now Close() the socket.
    socket_remote.call(|socket| socket.close());

    // Re-Bind() is okay.
    assert_eq!(
        OK,
        helper.bind_sync(&local_addr.clone(), None, &mut local_addr)
    );
}

// Tests that SetDiffServCodePoint() validates its argument and is forwarded to
// the underlying socket once it is bound.
#[test]
fn test_set_diff_serv_code_point() {
    let env = Env::new();
    let (socket_remote, _socket) = env.create_udp_socket(None);
    let helper = Helper::new(&env, &socket_remote);
    let mut local_addr = get_local_host_with_any_port();
    assert_eq!(
        OK,
        helper.bind_sync(&local_addr.clone(), None, &mut local_addr)
    );

    // DSCP is a 6-bit field, so anything above 63 is rejected.
    assert_eq!(
        ERR_INVALID_ARGUMENT,
        helper.set_diff_serv_code_point_sync(64)
    );
    assert_eq!(
        ERR_INVALID_ARGUMENT,
        helper.set_diff_serv_code_point_sync(255)
    );

    // The Windows branch, which uses qWAVE, is not ported.
    assert_eq!(OK, helper.set_diff_serv_code_point_sync(DSCP_AF41 as u8));
    assert_eq!(OK, helper.set_diff_serv_code_point_sync(DSCP_EF as u8));
    assert_eq!(OK, helper.set_diff_serv_code_point_sync(DSCP_DEFAULT as u8));
}

// Tests that if the underlying socket implementation's Send() returned
// ERR_IO_PENDING, udp_socket.cc doesn't free the send buffer.
#[test]
fn test_buffer_valid() {
    let env = Env::new();
    let impl_socket = env.new_socket(None);
    let (socket_remote, receiver) = bindings::pipe::<dyn MojomUdpSocket>(&env.queue);
    let socket_remote = socket_remote.bind();
    let target: Rc<dyn MojomUdpSocket> = Rc::new(impl_socket.clone());
    env.keep(receiver.bind(target));

    let mut server_addr = get_local_host_with_any_port();
    let helper = Helper::new(&env, &socket_remote);
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    let hanging = Rc::new(RefCell::new(HangingState::default()));
    set_wrapped_socket(
        &impl_socket,
        Box::new(HangingUDPSocket {
            state: hanging.clone(),
        }),
    );

    let test_msg = create_test_message(0, DATAGRAM_SIZE);
    hanging.borrow_mut().expected_data = test_msg.clone();
    // The callback is not run, since the send stays pending.
    socket_remote.call({
        let dest = get_local_host_with_any_port();
        let data = test_msg.clone();
        move |socket| {
            socket.send_to(
                ip_endpoint_to_mojom(&dest),
                data,
                test_traffic_annotation(),
                Box::new(|result| assert_eq!(OK, result)),
            )
        }
    });
    env.flush();

    let state = hanging.borrow();
    assert_eq!(1, state.pending_io_buffers.len());
    assert_eq!(1, state.pending_io_buffer_lengths.len());
    // Make sure the caller of HangingUDPSocket doesn't destroy the send buffer,
    // and that buffer still contains the exact same data.
    let buf = &state.pending_io_buffers[0];
    let buf_len = usize::try_from(state.pending_io_buffer_lengths[0]).unwrap_or(0);
    assert_eq!(test_msg.as_slice(), buf.first(buf_len));
}

// Test that exercises the queuing of send requests and makes sure
// ERR_INSUFFICIENT_RESOURCES is returned appropriately.
#[test]
fn test_insufficient_resources() {
    let env = Env::new();
    let impl_socket = env.new_socket(None);
    let (socket_remote, receiver) = bindings::pipe::<dyn MojomUdpSocket>(&env.queue);
    let socket_remote = socket_remote.bind();
    let target: Rc<dyn MojomUdpSocket> = Rc::new(impl_socket.clone());
    env.keep(receiver.bind(target));

    let queue_size = MAX_PENDING_SEND_REQUESTS as usize;

    let mut server_addr = get_local_host_with_any_port();
    let helper = Helper::new(&env, &socket_remote);
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    let hanging = Rc::new(RefCell::new(HangingState::default()));
    set_wrapped_socket(
        &impl_socket,
        Box::new(HangingUDPSocket {
            state: hanging.clone(),
        }),
    );

    let test_msg = create_test_message(0, DATAGRAM_SIZE);
    hanging.borrow_mut().expected_data = test_msg.clone();
    // Send |kQueueSize| + 1 datagrams in a row, so the queue is filled up.
    let results: Rc<RefCell<Vec<Option<i32>>>> = Rc::new(RefCell::new(vec![None; queue_size + 1]));
    for i in 0..queue_size + 1 {
        let writer = results.clone();
        let data = test_msg.clone();
        socket_remote.call(move |socket| {
            socket.send_to(
                ip_endpoint_to_mojom(&get_local_host_with_any_port()),
                data,
                test_traffic_annotation(),
                Box::new(move |result| {
                    assert_eq!(OK, result);
                    writer.borrow_mut()[i] = Some(result);
                }),
            )
        });
    }
    env.flush();

    // SendTo() beyond the queue size should fail.
    assert_eq!(
        ERR_INSUFFICIENT_RESOURCES,
        helper.send_to_sync(&get_local_host_with_any_port(), test_msg.clone())
    );

    // Complete all pending requests. Queued SendTo() should hear back.
    complete_all_pending_requests(&hanging);
    env.wait_until(|| results.borrow().iter().all(Option::is_some));
}

#[test]
fn test_receive_more_overflow() {
    let env = Env::new();
    // Create a server socket to listen for incoming datagrams.
    let listener = Rc::new(TestListener::default());
    let (server_socket, server) = env.create_udp_socket(Some(env.listener_pipe(&listener)));
    let mut server_addr = get_local_host_with_any_port();
    let helper = Helper::new(&env, &server_socket);
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    server_socket.call(|socket| socket.receive_more(u32::MAX));
    env.flush();
    assert_eq!(u32::MAX, get_remaining_recv_slots(&server));
    server_socket.call(|socket| socket.receive_more(1));
    env.flush();
    assert_eq!(u32::MAX, get_remaining_recv_slots(&server));
}

#[test]
fn test_read_send() {
    let env = Env::new();
    // Create a server socket to listen for incoming datagrams.
    let listener = Rc::new(TestListener::default());
    let (server_socket, _server) = env.create_udp_socket(Some(env.listener_pipe(&listener)));
    let mut server_addr = get_local_host_with_any_port();
    let helper = Helper::new(&env, &server_socket);
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    // Create a client socket to send datagrams.
    let (client_socket, _client) = env.create_udp_socket(None);
    let mut client_addr = get_local_host_with_any_port();
    let client_helper = Helper::new(&env, &client_socket);
    assert_eq!(
        OK,
        client_helper.connect_sync(&server_addr, None, &mut client_addr)
    );

    let datagram_count = 6;
    server_socket.call(move |socket| socket.receive_more(datagram_count as u32));

    for i in 0..datagram_count {
        let test_msg = create_test_message(i as u8, DATAGRAM_SIZE);
        assert_eq!(OK, client_helper.send_sync(test_msg));
    }

    wait_for_received_results(&env, &listener, datagram_count);
    assert_eq!(datagram_count, listener.result_count());

    for (i, result) in listener.results().iter().enumerate() {
        assert_eq!(OK, result.net_error);
        assert_eq!(Some(client_addr.clone()), result.src_addr);
        assert_eq!(
            Some(create_test_message(i as u8, DATAGRAM_SIZE)),
            result.data
        );
    }
    // Tests that sending a message that is larger than the specified limit
    // results in an early rejection.
    let large_msg = vec![1u8; 64 * 1024];
    assert_eq!(
        ERR_MSG_TOO_BIG,
        helper.send_to_sync(&client_addr, large_msg)
    );

    // Close and re-Connect client socket.
    client_socket.call(|socket| socket.close());
    env.flush();

    // Make sure datagram can still be sent from the re-connected client socket.
    assert_eq!(
        OK,
        client_helper.connect_sync(&server_addr, None, &mut client_addr)
    );
    server_socket.call(|socket| socket.receive_more(1));
    let msg = create_test_message(0, DATAGRAM_SIZE);
    assert_eq!(OK, client_helper.send_sync(msg.clone()));

    wait_for_received_results(&env, &listener, datagram_count + 1);
    assert_eq!(datagram_count + 1, listener.result_count());

    let result = listener.results()[datagram_count].clone();
    assert_eq!(OK, result.net_error);
    assert_eq!(Some(client_addr.clone()), result.src_addr);
    assert_eq!(Some(msg), result.data);
}

#[test]
fn test_read_send_to() {
    let env = Env::new();
    // Create a server socket to send data.
    let (server_socket, _server) = env.create_udp_socket(None);
    let mut server_addr = get_local_host_with_any_port();
    let helper = Helper::new(&env, &server_socket);
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    // Create a client socket to send datagrams.
    let listener = Rc::new(TestListener::default());
    let (client_socket, _client) = env.create_udp_socket(Some(env.listener_pipe(&listener)));
    let mut client_addr = get_local_host_with_any_port();
    let client_helper = Helper::new(&env, &client_socket);
    assert_eq!(
        OK,
        client_helper.connect_sync(&server_addr, None, &mut client_addr)
    );

    let datagram_count = 6;
    client_socket.call(move |socket| socket.receive_more(datagram_count as u32));

    for i in 0..datagram_count {
        let test_msg = create_test_message(i as u8, DATAGRAM_SIZE);
        assert_eq!(OK, helper.send_to_sync(&client_addr, test_msg));
    }

    wait_for_received_results(&env, &listener, datagram_count);
    assert_eq!(datagram_count, listener.result_count());

    for (i, result) in listener.results().iter().enumerate() {
        assert_eq!(OK, result.net_error);
        assert_eq!(None, result.src_addr);
        assert_eq!(
            Some(create_test_message(i as u8, DATAGRAM_SIZE)),
            result.data
        );
    }

    // Tests that sending a message that is larger than the specified limit
    // results in an early rejection.
    let large_msg = vec![1u8; 64 * 1024];
    assert_eq!(
        ERR_MSG_TOO_BIG,
        helper.send_to_sync(&client_addr, large_msg)
    );

    // Make sure datagram can still be sent from the re-bound server socket.
    server_socket.call(|socket| socket.close());
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );
    client_socket.call(|socket| socket.receive_more(1));
    let msg = create_test_message(0, DATAGRAM_SIZE);
    assert_eq!(OK, helper.send_to_sync(&client_addr, msg.clone()));

    wait_for_received_results(&env, &listener, datagram_count + 1);
    assert_eq!(datagram_count + 1, listener.result_count());

    let result = listener.results()[datagram_count].clone();
    assert_eq!(OK, result.net_error);
    assert_eq!(None, result.src_addr);
    assert_eq!(Some(msg), result.data);
}

#[test]
fn test_receive_more_with_buffer_size() {
    let env = Env::new();
    // Create a server socket to listen for incoming datagrams.
    let listener = Rc::new(TestListener::default());
    let (server_socket, _server) = env.create_udp_socket(Some(env.listener_pipe(&listener)));
    let mut server_addr = get_local_host_with_any_port();
    let helper = Helper::new(&env, &server_socket);
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    // Create a client socket to send datagrams.
    let (client_socket, _client) = env.create_udp_socket(None);
    let mut client_addr = get_local_host_with_any_port();
    let client_helper = Helper::new(&env, &client_socket);
    assert_eq!(
        OK,
        client_helper.connect_sync(&server_addr, None, &mut client_addr)
    );

    // Use a buffer size that is 1 byte smaller than the datagram size.
    // This should result in net::ERR_MSG_TOO_BIG, because the transport can't
    // complete the read with this small buffer size.
    let buffer_size = (DATAGRAM_SIZE - 1) as u32;
    server_socket.call(move |socket| socket.receive_more_with_buffer_size(1, buffer_size));
    let test_msg = create_test_message(0, DATAGRAM_SIZE);
    assert_eq!(OK, client_helper.send_sync(test_msg.clone()));

    wait_for_received_results(&env, &listener, 1);
    assert_eq!(1, listener.result_count());
    let result = listener.results()[0].clone();
    assert_eq!(ERR_MSG_TOO_BIG, result.net_error);
    assert_eq!(None, result.data);

    // Now use a buffer size that is equal to datagram size. This should be okay.
    server_socket.call(move |socket| socket.receive_more_with_buffer_size(1, DATAGRAM_SIZE as u32));
    assert_eq!(OK, client_helper.send_sync(test_msg.clone()));

    wait_for_received_results(&env, &listener, 2);
    assert_eq!(2, listener.result_count());
    let result = listener.results()[1].clone();
    assert_eq!(OK, result.net_error);
    assert_eq!(Some(client_addr.clone()), result.src_addr);
    assert_eq!(Some(test_msg), result.data);
}

#[test]
fn test_read_zero_byte() {
    let env = Env::new();
    let listener = Rc::new(TestListener::default());
    let (socket_remote, receiver) = bindings::pipe::<dyn MojomUdpSocket>(&env.queue);
    let socket_remote = socket_remote.bind();
    let impl_socket = UDPSocket::new(
        Some(env.listener_pipe(&listener)),
        None,
        env.socket_factory(),
    );
    let target: Rc<dyn MojomUdpSocket> = Rc::new(impl_socket.clone());
    env.keep(receiver.bind(target));

    let mut server_addr = get_local_host_with_any_port();
    let helper = Helper::new(&env, &socket_remote);
    assert_eq!(
        OK,
        helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    set_wrapped_socket(&impl_socket, Box::new(ZeroByteReadUDPSocket));

    socket_remote.call(|socket| socket.receive_more(1));

    wait_for_received_results(&env, &listener, 1);
    assert_eq!(1, listener.result_count());

    let result = listener.results()[0].clone();
    assert_eq!(OK, result.net_error);
    assert!(result.data.is_some());
    assert_eq!(Some(Vec::<u8>::new()), result.data);
}

// The Mac-only skip of the C++ test (macOS Sequoia and later) is not ported:
// this port is built for Linux and ChromeOS.
#[test]
fn join_multicast_group() {
    let env = Env::new();
    const GROUP: &str = "237.132.100.17";

    let group_ip = IPAddress::from_ip_literal(GROUP).expect("a valid group address");
    let listener = Rc::new(TestListener::default());
    let (socket_remote, _socket) = env.create_udp_socket(Some(env.listener_pipe(&listener)));
    let helper = Helper::new(&env, &socket_remote);

    let options = UDPSocketOptions {
        allow_address_sharing_for_multicast: true,
        ..Default::default()
    };

    let bind_ip_address = IPAddress::all_zeros(group_ip.bytes().span().len());
    let mut socket_address = IPEndPoint::new(bind_ip_address, 0, None);
    assert_eq!(
        OK,
        helper.bind_sync(&socket_address.clone(), Some(options), &mut socket_address)
    );
    let port = socket_address.port();
    assert_ne!(0, port);
    assert_eq!(OK, helper.join_group_sync(&group_ip));
    // Joining group multiple times.
    assert_ne!(OK, helper.join_group_sync(&group_ip));

    // Receive messages from itself.
    let test_msg = create_test_message(0, DATAGRAM_SIZE);
    let group_alias = IPEndPoint::new(group_ip, port, None);
    assert_eq!(OK, helper.send_to_sync(&group_alias, test_msg.clone()));
    socket_remote.call(|socket| socket.receive_more(1));
    wait_for_received_results(&env, &listener, 1);
    assert_eq!(1, listener.result_count());
    let result = listener.results()[0].clone();
    assert_eq!(OK, result.net_error);
    assert_eq!(port, result.src_addr.expect("a source address").port());
    assert_eq!(Some(test_msg.clone()), result.data);

    // Create a second socket to send a packet to multicast group.
    let (second_socket_remote, _second) = env.create_udp_socket(None);
    let second_socket_helper = Helper::new(&env, &second_socket_remote);
    let mut second_socket_address = IPEndPoint::new(bind_ip_address, 0, None);
    assert_eq!(
        OK,
        second_socket_helper.bind_sync(
            &second_socket_address.clone(),
            None,
            &mut second_socket_address
        )
    );
    let second_port = second_socket_address.port();
    assert_eq!(
        OK,
        second_socket_helper.send_to_sync(&group_alias, test_msg.clone())
    );

    // First socket should receive packet sent by the second socket.
    socket_remote.call(|socket| socket.receive_more(1));
    wait_for_received_results(&env, &listener, 2);
    assert_eq!(2, listener.result_count());
    let result = listener.results()[1].clone();
    assert_eq!(OK, result.net_error);
    assert_eq!(
        second_port,
        result.src_addr.expect("a source address").port()
    );
    assert_eq!(Some(test_msg.clone()), result.data);

    // First socket leaves group multiple times.
    assert_eq!(OK, helper.leave_group_sync(&group_ip));
    assert_ne!(OK, helper.leave_group_sync(&group_ip));

    // No longer can receive messages from itself or from second socket.
    assert_eq!(OK, helper.send_to_sync(&group_alias, test_msg.clone()));
    socket_remote.call(|socket| socket.receive_more(1));
    env.flush();
    assert_eq!(2, listener.result_count());

    assert_eq!(
        OK,
        second_socket_helper.send_to_sync(&group_alias, test_msg)
    );
    socket_remote.call(|socket| socket.receive_more(1));
    env.flush();
    assert_eq!(2, listener.result_count());
}

#[test]
fn join_and_leave_group_reject_invalid_group_address() {
    let env = Env::new();
    let (socket_remote, _socket) = env.create_udp_socket(None);
    let helper = Helper::new(&env, &socket_remote);

    let mut socket_address = IPEndPoint::new(IPAddress::ipv4_localhost(), 0, None);
    assert_eq!(
        OK,
        helper.bind_sync(&socket_address.clone(), None, &mut socket_address)
    );

    assert_eq!(
        ERR_ADDRESS_INVALID,
        helper.join_group_sync(&IPAddress::new(&[]))
    );
    assert_eq!(
        ERR_ADDRESS_INVALID,
        helper.leave_group_sync(&IPAddress::new(&[]))
    );
}

#[test]
fn error_happens_during_socket_options_configuration() {
    let env = Env::new();
    let (server_socket_remote, _server) = env.create_udp_socket(None);
    let mut server_addr = get_local_host_with_any_port();
    let server_helper = Helper::new(&env, &server_socket_remote);
    assert_eq!(
        OK,
        server_helper.bind_sync(&server_addr.clone(), None, &mut server_addr)
    );

    let (socket_remote, _socket) = env.create_udp_socket(None);
    let helper = Helper::new(&env, &socket_remote);

    // Invalid options.
    let options = UDPSocketOptions {
        multicast_time_to_live: 256,
        ..Default::default()
    };

    let mut local_addr = IPEndPoint::default();
    assert_eq!(
        ERR_INVALID_ARGUMENT,
        helper.connect_sync(&server_addr, Some(options), &mut local_addr)
    );

    // It's legal to retry Connect() with valid options.
    let valid_options = UDPSocketOptions {
        multicast_time_to_live: 255,
        ..Default::default()
    };
    assert_eq!(
        OK,
        helper.connect_sync(&server_addr, Some(valid_options), &mut local_addr)
    );
    assert_ne!(0, local_addr.port());
}
