// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/chromium_socket_factory.{h,cc}`.
//!
//! [`ChromiumPacketSocketFactory`] makes the packet sockets of the transport:
//! UDP sockets that bind to a port in a range, and TCP client sockets through
//! [`StreamPacketSocket`]. The `webrtc::PacketSocketFactory` interface is not
//! in any crate, so its methods are inherent methods here.
//!
//! The platform sockets are the calls of [`SocketBackend`]: the UDP socket of
//! `net::UDPServerSocket` (the trait [`UdpSocket`] of `net-socket-s2`), the TCP
//! client factory, the task queue and the random numbers. The caller supplies
//! them.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::token::Random;
use components_autofill_s13::net_address_utils::{
    ip_endpoint_to_socket_address, socket_address_to_ip_endpoint,
};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, IOBufferWithSize};
use net_socket_s1::datagram_socket::DatagramSocket;
use net_socket_s2::datagram_server_socket::{DatagramServerSocket, RecvFromCallback};
use net_socket_s2::udp_server_socket::UDPServerSocket;
use net_socket_s2::udp_socket::UdpSocket;
use remoting_protocol_s1::session_options_provider::SessionOptionsProvider;
use remoting_protocol_s3::socket_util::{get_socket_error_action, SocketErrorAction};
use remoting_protocol_s5::webrtc_api::{SocketAddress, SocketAddressTypes};
use remoting_protocol_s6::stream_packet_socket::{
    errno, AsyncPacketSocket as StreamPacketSocketTrait, AsyncPacketSocketListener,
    AsyncSocketPacketOptions, PacketSocketOptionValues, PacketSocketTcpOptions, ReceivedIpPacket,
    SentPacketInfo, SocketOption, State as StreamSocketState, StreamPacketSocket,
    TcpClientSocketFactory,
};

use crate::webrtc_time;

/// `kReceiveBufferSize`: the size of the buffer of each RecvFrom().
const K_RECEIVE_BUFFER_SIZE: usize = 65536;

/// `kMaxSendBufferSize`: the most data that the send queue holds. The limit
/// stops a caller that sends faster than the socket can send from running out
/// of memory.
const K_MAX_SEND_BUFFER_SIZE: usize = 256 * 1024;

/// `EWOULDBLOCK` on Linux.
const EWOULDBLOCK: i32 = 11;

/// `EINVAL` on Linux.
const EINVAL: i32 = errno::EINVAL;

/// `webrtc::AsyncPacketSocket::State`. Unlike the state of
/// `remoting_protocol_s6`, this one has the bound state of a UDP socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketSocketState {
    /// `STATE_CLOSED`.
    Closed,
    /// `STATE_BOUND`: a UDP socket that has a local address.
    Bound,
    /// `STATE_CONNECTING`.
    Connecting,
    /// `STATE_CONNECTED`.
    Connected,
}

/// `webrtc::AsyncPacketSocket`: the calls that the transport makes on a packet
/// socket. The listener gets the packets and the sent notifications through
/// [`AsyncPacketSocket::set_listener`].
pub trait AsyncPacketSocket {
    /// The local address. An empty address before the socket is bound.
    fn get_local_address(&self) -> SocketAddress;

    /// The remote address.
    fn get_remote_address(&self) -> SocketAddress;

    /// Sends a packet on a connected socket.
    fn send(&self, data: &[u8], options: AsyncSocketPacketOptions) -> i64;

    /// Sends a packet to `address`. Returns the size of the packet, or a
    /// negative value with the error set.
    fn send_to(
        &self,
        data: &[u8],
        address: &SocketAddress,
        options: AsyncSocketPacketOptions,
    ) -> i64;

    /// Closes the socket. Returns 0.
    fn close(&self) -> i32;

    /// The state of the socket.
    fn get_state(&self) -> PacketSocketState;

    /// Reads an option. Returns -1 when the option is not supported.
    fn get_option(&self, option: SocketOption, value: &mut i32) -> i32;

    /// Sets an option. Returns 0 on success, -1 when the option is not
    /// supported.
    fn set_option(&self, option: SocketOption, value: i32) -> i32;

    /// The error that the socket keeps.
    fn get_error(&self) -> i32;

    /// Sets the error that the socket keeps.
    fn set_error(&self, error: i32);

    /// Sets the listener that gets the received packets and the sent
    /// notifications.
    fn set_listener(&self, listener: Rc<dyn AsyncPacketSocketListener>);
}

/// `webrtc::AsyncDnsResolverInterface`: the calls that the transport makes on
/// the resolver of [`ChromiumPacketSocketFactory::create_async_dns_resolver`].
pub trait AsyncDnsResolverInterface {
    /// Starts a lookup of `address` for `family`. `done` runs when the lookup
    /// ends.
    fn start(&mut self, address: &SocketAddress, family: i32, done: Box<dyn FnOnce()>);

    /// The address that the lookup found for `family`, once `done` has run.
    fn resolved_address(&self, family: i32) -> Option<SocketAddress>;
}

/// The platform calls that the factory makes.
pub trait SocketBackend {
    /// The UDP socket that `UDPServerSocket` wraps. It is made with the
    /// default bind type.
    type UdpSocket: UdpSocket + 'static;

    /// The factory of the TCP client sockets.
    type TcpClientFactory: TcpClientSocketFactory;

    /// The option bits of the TCP packet sockets.
    type TcpOptions: PacketSocketOptionValues;

    /// Makes a UDP socket with the default bind type.
    fn new_udp_socket(&self) -> Self::UdpSocket;

    /// The factory that connects the TCP client sockets.
    fn tcp_client_socket_factory(&self) -> &Self::TcpClientFactory;

    /// The task queue of the packet sockets.
    fn task_queue(&self) -> Rc<TaskQueue>;

    /// The random numbers that pick a port in a range.
    fn random(&self) -> &dyn Random;

    /// Makes a resolver for the addresses of the transport.
    fn new_async_dns_resolver(&self) -> Box<dyn AsyncDnsResolverInterface>;
}

/// Creates a UDP socket that listens at `local_address` and `port`. Returns
/// `None` if the socket fails to listen.
fn create_udp_socket_and_listen<B: SocketBackend>(
    backend: &B,
    local_address: &IPAddress,
    port: u16,
) -> Option<UDPServerSocket<B::UdpSocket>> {
    let mut socket = UDPServerSocket::new(backend.new_udp_socket());
    socket
        .listen(&IPEndPoint::new(*local_address, port, None))
        .ok()?;
    Some(socket)
}

/// `UdpPacketSocket`: a UDP socket that a [`ChromiumPacketSocketFactory`]
/// makes. The state is shared with the callbacks of the socket, which hold a
/// `Weak` reference, so a callback after the socket is closed does nothing.
pub struct UdpPacketSocket<S: UdpSocket + 'static> {
    inner: Rc<UdpInner<S>>,
}

struct UdpInner<S: UdpSocket + 'static> {
    /// The socket. `None` once the socket is closed.
    socket: RefCell<Option<UDPServerSocket<S>>>,
    state: Cell<PacketSocketState>,
    error: Cell<i32>,
    local_address: RefCell<SocketAddress>,
    send: RefCell<SendQueue>,
    listener: RefCell<Option<Rc<dyn AsyncPacketSocketListener>>>,
}

/// The packets that wait to be sent, in order.
#[derive(Default)]
struct SendQueue {
    /// True while the socket has a send that has not completed.
    send_pending: bool,
    queue: VecDeque<PendingPacket>,
    /// The total size of the packets in `queue`.
    queue_size: usize,
}

struct PendingPacket {
    data: Rc<dyn IOBuffer>,
    address: IPEndPoint,
    retried: bool,
    options: AsyncSocketPacketOptions,
}

impl<S: UdpSocket + 'static> UdpPacketSocket<S> {
    fn new() -> Self {
        Self {
            inner: Rc::new(UdpInner {
                socket: RefCell::new(None),
                state: Cell::new(PacketSocketState::Closed),
                error: Cell::new(0),
                local_address: RefCell::new(SocketAddress::default()),
                send: RefCell::new(SendQueue::default()),
                listener: RefCell::new(None),
            }),
        }
    }

    fn with_inner(inner: Rc<UdpInner<S>>) -> Self {
        Self { inner }
    }

    /// `UdpPacketSocket::Init()`: binds the socket to `local_address`, to any
    /// port when both `min_port` and `max_port` are 0, else to a port in the
    /// range. Returns false if the socket cannot be bound.
    fn init<B: SocketBackend<UdpSocket = S>>(
        &self,
        backend: &B,
        local_address: &SocketAddress,
        min_port: u16,
        max_port: u16,
    ) -> bool {
        debug_assert!(min_port <= max_port);
        let mut local_endpoint = IPEndPoint::new(IPAddress::default(), 0, None);
        if !socket_address_to_ip_endpoint(&SocketAddressTypes, local_address, &mut local_endpoint) {
            return false;
        }

        let socket = if min_port == 0 && max_port == 0 {
            // Listen to any port that is available.
            create_udp_socket_and_listen(backend, local_endpoint.address(), 0)
        } else {
            // Start at a random port, so that two sockets are less likely to
            // pick the same port for a relay. A TURN server does not allow a
            // new relay session on a port until the old one has timed out.
            let port_count = u32::from(max_port) - u32::from(min_port) + 1;
            let starting_offset = (backend.random().next_u64() % u64::from(port_count)) as u32;
            let mut socket = None;
            for i in 0..port_count {
                let port = (u32::from(min_port) + ((starting_offset + i) % port_count)) as u16;
                socket = create_udp_socket_and_listen(backend, local_endpoint.address(), port);
                if socket.is_some() {
                    break;
                }
            }
            socket
        };

        let Some(socket) = socket else {
            // Failed to bind the socket.
            return false;
        };

        let Ok(bound_endpoint) = socket.get_local_address() else {
            return false;
        };
        let mut bound_address = SocketAddress::default();
        if !ip_endpoint_to_socket_address(&SocketAddressTypes, &bound_endpoint, &mut bound_address)
        {
            return false;
        }

        *self.inner.local_address.borrow_mut() = bound_address;
        self.inner.state.set(PacketSocketState::Bound);
        *self.inner.socket.borrow_mut() = Some(socket);
        self.do_read();
        true
    }

    /// `DoSend()`: sends the packets of the queue, in order, until the socket
    /// has a send that is pending.
    fn do_send(&self) {
        loop {
            let (data, address) = {
                let send = self.inner.send.borrow();
                if send.send_pending || self.inner.error.get() != 0 {
                    return;
                }
                match send.queue.front() {
                    Some(front) => (front.data.clone(), front.address.clone()),
                    None => return,
                }
            };

            // SendTo() usually completes at once. If the socket cannot send,
            // it returns ERR_IO_PENDING, and the send loop stops until the
            // socket calls back.
            let weak = Rc::downgrade(&self.inner);
            let callback: CompletionOnceCallback = Box::new(move |result| {
                if let Some(inner) = weak.upgrade() {
                    UdpPacketSocket::with_inner(inner).on_send_completed(result);
                }
            });
            let result = {
                let mut socket = self.inner.socket.borrow_mut();
                let Some(socket) = socket.as_mut() else {
                    return;
                };
                let size = data.size();
                match socket.send_to(data, size, &address, callback) {
                    Ok(bytes) => bytes,
                    Err(error) => error,
                }
            };

            if result != ERR_IO_PENDING {
                self.on_send_completed(result);
            } else {
                self.inner.send.borrow_mut().send_pending = true;
                return;
            }
        }
    }

    /// `OnSendCompleted()`: pops the packet that was sent, and tells the
    /// listener.
    fn on_send_completed(&self, result: i32) {
        // If `send_pending` is set, this call came from the callback of the
        // socket. Then the packets that were queued while the socket was busy
        // are sent at once.
        let run_from_callback = {
            let mut send = self.inner.send.borrow_mut();
            std::mem::replace(&mut send.send_pending, false)
        };

        if result < 0 {
            match get_socket_error_action(result) {
                SocketErrorAction::Fail => {
                    self.inner.error.set(EINVAL);
                    return;
                }
                SocketErrorAction::Retry => {
                    // Resend only once.
                    let retry = {
                        let mut send = self.inner.send.borrow_mut();
                        match send.queue.front_mut() {
                            Some(front) if !front.retried => {
                                front.retried = true;
                                true
                            }
                            _ => false,
                        }
                    };
                    if retry {
                        if run_from_callback {
                            self.do_send();
                        }
                        return;
                    }
                }
                SocketErrorAction::Ignore => {}
            }
        }

        // A datagram is never partly sent, so the whole packet is removed.
        let sent = {
            let mut send = self.inner.send.borrow_mut();
            match send.queue.pop_front() {
                Some(packet) => {
                    send.queue_size = send.queue_size.saturating_sub(packet.data.span().len());
                    Some(SentPacketInfo {
                        packet_id: packet.options.packet_id,
                        send_time_ms: webrtc_time::time_millis(),
                    })
                }
                None => None,
            }
        };
        if let Some(sent) = sent {
            if let Some(listener) = self.listener() {
                listener.on_sent_packet(sent);
            }
        }
        if run_from_callback {
            self.do_send();
        }
    }

    /// `DoRead()`: reads datagrams until a read is pending, or fails.
    fn do_read(&self) {
        let mut result = 0;
        while result >= 0 {
            let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(K_RECEIVE_BUFFER_SIZE));
            let weak = Rc::downgrade(&self.inner);
            let callback_buffer = buffer.clone();
            let callback: RecvFromCallback = Box::new(move |outcome| {
                if let Some(inner) = weak.upgrade() {
                    UdpPacketSocket::with_inner(inner).on_read_completed(outcome, &callback_buffer);
                }
            });
            let outcome = {
                let mut socket = self.inner.socket.borrow_mut();
                let Some(socket) = socket.as_mut() else {
                    return;
                };
                let buffer_size = i32::try_from(K_RECEIVE_BUFFER_SIZE).unwrap_or(i32::MAX);
                socket.recv_from(buffer.clone(), buffer_size, callback)
            };
            match outcome {
                Ok((bytes, source)) => {
                    result = bytes;
                    self.handle_read_result(bytes, Some(&source), &buffer);
                }
                Err(error) => {
                    result = error;
                    self.handle_read_result(error, None, &buffer);
                }
            }
        }
    }

    /// `OnReadCompleted()`: handles a datagram that a pending read got, and
    /// reads again.
    fn on_read_completed(
        &self,
        outcome: Result<(i32, IPEndPoint), i32>,
        buffer: &Rc<dyn IOBuffer>,
    ) {
        if self.inner.socket.borrow().is_none() {
            return;
        }
        let (result, source) = match outcome {
            Ok((bytes, source)) => (bytes, Some(source)),
            Err(error) => (error, None),
        };
        self.handle_read_result(result, source.as_ref(), buffer);
        if result >= 0 {
            self.do_read();
        }
    }

    /// `HandleReadResult()`: passes a datagram to the listener. Other results
    /// are only logged in the C++.
    fn handle_read_result(
        &self,
        result: i32,
        source: Option<&IPEndPoint>,
        buffer: &Rc<dyn IOBuffer>,
    ) {
        if result == ERR_IO_PENDING {
            return;
        }
        if result > 0 {
            let Some(source) = source else {
                unreachable!("a read with bytes has a source address");
            };
            let mut source_address = SocketAddress::default();
            if !ip_endpoint_to_socket_address(&SocketAddressTypes, source, &mut source_address) {
                unreachable!("Failed to convert address received from RecvFrom().");
            }
            let length = usize::try_from(result).unwrap_or(0);
            let packet = ReceivedIpPacket {
                payload: buffer.first(length).to_vec(),
                source_address,
                arrival_time_us: webrtc_time::time_micros(),
            };
            if let Some(listener) = self.listener() {
                listener.on_packet_received(packet);
            }
        }
    }

    fn listener(&self) -> Option<Rc<dyn AsyncPacketSocketListener>> {
        self.inner.listener.borrow().clone()
    }
}

impl<S: UdpSocket + 'static> AsyncPacketSocket for UdpPacketSocket<S> {
    fn get_local_address(&self) -> SocketAddress {
        debug_assert_eq!(self.inner.state.get(), PacketSocketState::Bound);
        self.inner.local_address.borrow().clone()
    }

    fn get_remote_address(&self) -> SocketAddress {
        // UDP sockets are not connected. This method is never called.
        unreachable!("UDP sockets are not connected");
    }

    fn send(&self, _data: &[u8], _options: AsyncSocketPacketOptions) -> i64 {
        // UDP sockets are not connected. This method is never called.
        unreachable!("UDP sockets are not connected");
    }

    fn send_to(
        &self,
        data: &[u8],
        address: &SocketAddress,
        options: AsyncSocketPacketOptions,
    ) -> i64 {
        if self.inner.state.get() != PacketSocketState::Bound {
            unreachable!("send_to on a socket that is not bound");
        }
        let error = self.inner.error.get();
        if error != 0 {
            return i64::from(error);
        }

        let mut endpoint = IPEndPoint::new(IPAddress::default(), 0, None);
        if !socket_address_to_ip_endpoint(&SocketAddressTypes, address, &mut endpoint) {
            return i64::from(EINVAL);
        }

        if self.inner.send.borrow().queue_size >= K_MAX_SEND_BUFFER_SIZE {
            return i64::from(EWOULDBLOCK);
        }

        let mut buffer = IOBufferWithSize::new(data.len());
        buffer.span_mut().copy_from_slice(data);
        let size = data.len();
        {
            let mut send = self.inner.send.borrow_mut();
            send.queue.push_back(PendingPacket {
                data: Rc::new(buffer),
                address: endpoint,
                retried: false,
                options,
            });
            send.queue_size += size;
        }

        self.do_send();
        i64::try_from(size).unwrap_or(i64::MAX)
    }

    fn close(&self) -> i32 {
        self.inner.state.set(PacketSocketState::Closed);
        // Dropping the socket cancels its pending reads and sends.
        let socket = self.inner.socket.borrow_mut().take();
        drop(socket);
        0
    }

    fn get_state(&self) -> PacketSocketState {
        self.inner.state.get()
    }

    fn get_option(&self, _option: SocketOption, _value: &mut i32) -> i32 {
        // This method is never called by the transport.
        -1
    }

    fn set_option(&self, option: SocketOption, value: i32) -> i32 {
        if self.inner.state.get() != PacketSocketState::Bound {
            unreachable!("set_option on a socket that is not bound");
        }
        let mut socket = self.inner.socket.borrow_mut();
        let Some(socket) = socket.as_mut() else {
            unreachable!("a bound socket has a UDP socket");
        };
        match option {
            SocketOption::RcvBuf => match socket.set_receive_buffer_size(value) {
                Ok(()) => 0,
                Err(_) => -1,
            },
            SocketOption::SndBuf => match socket.set_send_buffer_size(value) {
                Ok(()) => 0,
                Err(_) => -1,
            },
            // OPT_NODELAY is only for TCP sockets.
            SocketOption::NoDelay => unreachable!("OPT_NODELAY is only for TCP sockets"),
            // Not supported: the C++ logs that and returns -1.
            SocketOption::DontFragment
            | SocketOption::Ipv6V6Only
            | SocketOption::Dscp
            | SocketOption::RtpSendTimeExtnId
            | SocketOption::Other(_) => -1,
        }
    }

    fn get_error(&self) -> i32 {
        self.inner.error.get()
    }

    fn set_error(&self, error: i32) {
        self.inner.error.set(error);
    }

    fn set_listener(&self, listener: Rc<dyn AsyncPacketSocketListener>) {
        *self.inner.listener.borrow_mut() = Some(listener);
    }
}

/// A TCP client socket made with [`StreamPacketSocket`], seen through the
/// webrtc interface of this module.
struct ClientTcpSocket {
    socket: StreamPacketSocket,
}

impl AsyncPacketSocket for ClientTcpSocket {
    fn get_local_address(&self) -> SocketAddress {
        StreamPacketSocketTrait::get_local_address(&self.socket).unwrap_or_default()
    }

    fn get_remote_address(&self) -> SocketAddress {
        StreamPacketSocketTrait::get_remote_address(&self.socket).unwrap_or_default()
    }

    fn send(&self, data: &[u8], options: AsyncSocketPacketOptions) -> i64 {
        StreamPacketSocketTrait::send(&self.socket, data, options)
    }

    fn send_to(
        &self,
        data: &[u8],
        address: &SocketAddress,
        options: AsyncSocketPacketOptions,
    ) -> i64 {
        StreamPacketSocketTrait::send_to(&self.socket, data, address, options)
    }

    fn close(&self) -> i32 {
        StreamPacketSocketTrait::close(&self.socket)
    }

    fn get_state(&self) -> PacketSocketState {
        match StreamPacketSocketTrait::get_state(&self.socket) {
            StreamSocketState::Closed => PacketSocketState::Closed,
            StreamSocketState::Connecting => PacketSocketState::Connecting,
            StreamSocketState::Connected => PacketSocketState::Connected,
        }
    }

    fn get_option(&self, option: SocketOption, value: &mut i32) -> i32 {
        StreamPacketSocketTrait::get_option(&self.socket, option, value)
    }

    fn set_option(&self, option: SocketOption, value: i32) -> i32 {
        StreamPacketSocketTrait::set_option(&self.socket, option, value)
    }

    fn get_error(&self) -> i32 {
        StreamPacketSocketTrait::get_error(&self.socket)
    }

    fn set_error(&self, error: i32) {
        StreamPacketSocketTrait::set_error(&self.socket, error)
    }

    fn set_listener(&self, listener: Rc<dyn AsyncPacketSocketListener>) {
        self.socket.set_listener(listener)
    }
}

/// `ChromiumPacketSocketFactory`: makes the packet sockets of the transport.
pub struct ChromiumPacketSocketFactory<B: SocketBackend> {
    session_options_provider: Option<Weak<dyn SessionOptionsProvider>>,
    backend: B,
}

impl<B: SocketBackend> ChromiumPacketSocketFactory<B> {
    /// Makes a factory. `session_options_provider` gives the session options,
    /// for the experiment that turns UDP off. `None` is a null pointer in the
    /// C++.
    pub fn new(
        session_options_provider: Option<Weak<dyn SessionOptionsProvider>>,
        backend: B,
    ) -> Self {
        Self {
            session_options_provider,
            backend,
        }
    }

    /// `CreateUdpSocket()`: a UDP socket bound to `local_address`, with a port
    /// in `min_port..=max_port`, or any port when both are 0. Returns `None`
    /// when UDP is disabled by the session options or the socket cannot be
    /// bound.
    pub fn create_udp_socket(
        &self,
        local_address: &SocketAddress,
        min_port: u16,
        max_port: u16,
    ) -> Option<Box<dyn AsyncPacketSocket>> {
        let provider = self
            .session_options_provider
            .as_ref()
            .and_then(Weak::upgrade);
        if let Some(provider) = provider {
            if provider.session_options().disable_udp.unwrap_or(false) {
                // The Disable-UDP experiment is on, so no UDP socket is made.
                return None;
            }
        }

        let socket = UdpPacketSocket::<B::UdpSocket>::new();
        if !socket.init(&self.backend, local_address, min_port, max_port) {
            return None;
        }
        Some(Box::new(socket))
    }

    /// `CreateServerTcpSocket()`: TCP server sockets are not supported, so this
    /// always returns `None`.
    pub fn create_server_tcp_socket(
        &self,
        _local_address: &SocketAddress,
        _min_port: u16,
        _max_port: u16,
        _opts: i32,
    ) -> Option<Box<dyn AsyncPacketSocket>> {
        None
    }

    /// `CreateClientTcpSocket()`: a TCP client socket to `remote_address`,
    /// from `local_address`. Returns `None` if the socket cannot be made.
    pub fn create_client_tcp_socket(
        &self,
        local_address: &SocketAddress,
        remote_address: &SocketAddress,
        opts: &PacketSocketTcpOptions,
    ) -> Option<Box<dyn AsyncPacketSocket>> {
        let socket = StreamPacketSocket::new(self.backend.task_queue());
        if !socket.init_client_tcp::<B::TcpOptions>(
            self.backend.tcp_client_socket_factory(),
            local_address,
            remote_address,
            opts,
        ) {
            return None;
        }
        Some(Box::new(ClientTcpSocket { socket }))
    }

    /// `CreateAsyncDnsResolver()`.
    pub fn create_async_dns_resolver(&self) -> Box<dyn AsyncDnsResolverInterface> {
        self.backend.new_async_dns_resolver()
    }
}

#[cfg(test)]
mod tests;
