// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/stream_packet_socket.{h,cc}`.
//!
//! [`StreamPacketSocket`] is a packet socket on top of a [`StreamSocket`]. It
//! packs outgoing packets with a [`StreamPacketProcessor`] and splits incoming
//! bytes into packets with it.
//!
//! The C++ class is a `webrtc::AsyncPacketSocket` and notifies its listeners
//! through signals. WebRTC is not a crate of this tree, so the interface is the
//! trait [`AsyncPacketSocket`], and the notifications go to one
//! [`AsyncPacketSocketListener`].
//!
//! A listener callback never runs while the socket's state is borrowed. The
//! notifications are queued and run in the order of the C++ code, before the
//! call that produced them returns.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s4::io_buffer::{DrainableIOBuffer, FillOnceIOBuffer, IOBuffer};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use net_socket_s1::stream_socket::StreamSocket;
use remoting_protocol_s3::stream_packet_processor::StreamPacketProcessor;
use remoting_protocol_s3::stun_tcp_packet_processor::StunTcpPacketProcessor;
use remoting_protocol_s5::webrtc_api::SocketAddress;

use chromium_base::time::Clock;

use crate::system_clock::SystemClock;

/// The traffic annotation of the writes. It only names the request for the
/// network stack.
const K_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("stream_packet_socket"),
    "WebRTC TCP socket for Chrome Remote Desktop data transmission.",
);

/// The maximum size of a packet that `send` accepts.
const K_MAX_SEND_BUFFER_SIZE: usize = 65536;

/// The size of each read, and the room that is always left in the read buffer.
const K_READ_BUFFER_SIZE: usize = 4096;

/// `net::OK`.
const OK: i32 = 0;
/// `net::ERR_IO_PENDING`.
const ERR_IO_PENDING: i32 = -1;
/// `net::ERR_SOCKET_NOT_CONNECTED`.
const ERR_SOCKET_NOT_CONNECTED: i32 = -107;
/// `net::ERR_CONNECTION_RESET`.
const ERR_CONNECTION_RESET: i32 = -104;
/// `net::ERR_CONNECTION_CLOSED`.
const ERR_CONNECTION_CLOSED: i32 = -100;

/// The `errno` values that this socket sets. Each is the Linux value.
pub mod errno {
    /// `ENOTCONN`.
    pub const ENOTCONN: i32 = 107;
    /// `EMSGSIZE`.
    pub const EMSGSIZE: i32 = 90;
    /// `EINVAL`.
    pub const EINVAL: i32 = 22;
    /// `ECONNRESET`.
    pub const ECONNRESET: i32 = 104;
}

/// The state of a packet socket (`webrtc::AsyncPacketSocket::State`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// `STATE_CLOSED`.
    Closed,
    /// `STATE_CONNECTING`.
    Connecting,
    /// `STATE_CONNECTED`.
    Connected,
}

/// The options of a send (`webrtc::AsyncSocketPacketOptions`). Only the packet
/// id is used by this socket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AsyncSocketPacketOptions {
    /// `packet_id`, returned in the sent-packet notification.
    pub packet_id: i64,
}

/// `webrtc::SentPacketInfo`, the notification for a packet that was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SentPacketInfo {
    /// The packet id from the send options.
    pub packet_id: i64,
    /// The time the packet was written, in milliseconds.
    pub send_time_ms: i64,
}

/// `webrtc::ReceivedIpPacket`, a packet that was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceivedIpPacket {
    /// The bytes of the packet.
    pub payload: Vec<u8>,
    /// The address the packet came from: the remote address of the socket.
    pub source_address: SocketAddress,
    /// The arrival time in microseconds.
    pub arrival_time_us: i64,
}

/// The options of a TCP client socket (`webrtc::PacketSocketTcpOptions`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PacketSocketTcpOptions {
    /// The option bits, combined from the constants of
    /// [`PacketSocketOptionValues`].
    pub opts: i32,
}

/// The values of the option bits of `webrtc::PacketSocketFactory`. The values
/// come from the WebRTC library, which is not in this tree, so the binding that
/// uses this port supplies them.
pub trait PacketSocketOptionValues {
    /// `PacketSocketFactory::OPT_TLS`.
    const OPT_TLS: i32;
    /// `PacketSocketFactory::OPT_TLS_FAKE`.
    const OPT_TLS_FAKE: i32;
    /// `PacketSocketFactory::OPT_TLS_INSECURE`.
    const OPT_TLS_INSECURE: i32;
    /// `PacketSocketFactory::OPT_STUN`.
    const OPT_STUN: i32;
}

/// The options that `webrtc::AsyncPacketSocket::SetOption` takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketOption {
    /// `OPT_DONTFRAGMENT`.
    DontFragment,
    /// `OPT_RCVBUF`.
    RcvBuf,
    /// `OPT_SNDBUF`.
    SndBuf,
    /// `OPT_NODELAY`.
    NoDelay,
    /// `OPT_IPV6_V6ONLY`.
    Ipv6V6Only,
    /// `OPT_DSCP`.
    Dscp,
    /// `OPT_RTP_SENDTIME_EXTN_ID`.
    RtpSendTimeExtnId,
    /// Any other option.
    Other(i32),
}

/// `webrtc::AsyncPacketSocket`: the calls that [`StreamPacketSocket`]
/// implements.
pub trait AsyncPacketSocket {
    /// The local address, or an empty address when there is no socket.
    fn get_local_address(&self) -> Option<SocketAddress>;
    /// The remote address, or `None` when there is no socket.
    fn get_remote_address(&self) -> Option<SocketAddress>;
    /// Sends a packet. Returns the number of bytes sent, or -1 with the error
    /// set.
    fn send(&self, data: &[u8], options: AsyncSocketPacketOptions) -> i64;
    /// Sends a packet to `address`, which must be the remote address.
    fn send_to(
        &self,
        data: &[u8],
        address: &SocketAddress,
        options: AsyncSocketPacketOptions,
    ) -> i64;
    /// Closes the socket. Returns 0.
    fn close(&self) -> i32;
    /// The state of the socket.
    fn get_state(&self) -> State;
    /// Reads an option. Returns -1, the C++ behaviour: options are not read.
    fn get_option(&self, option: SocketOption, value: &mut i32) -> i32;
    /// Sets an option. Returns 0 on success, -1 otherwise.
    fn set_option(&self, option: SocketOption, value: i32) -> i32;
    /// The error set by the last failed call, an `errno` value.
    fn get_error(&self) -> i32;
    /// Sets the error.
    fn set_error(&self, error: i32);
}

/// Receives the notifications of a [`StreamPacketSocket`]. Each method has an
/// empty default, so a listener implements the ones it needs.
pub trait AsyncPacketSocketListener {
    /// The socket connected.
    fn on_connect(&self) {}
    /// The send queue is empty.
    fn on_ready_to_send(&self) {}
    /// A packet was written.
    fn on_sent_packet(&self, _packet: SentPacketInfo) {}
    /// A packet was read.
    fn on_packet_received(&self, _packet: ReceivedIpPacket) {}
    /// The socket closed with `error`, an `errno` value.
    fn on_closed(&self, _error: i32) {}
}

/// Creates the TCP client socket that [`StreamPacketSocket::init_client_tcp`]
/// connects.
pub trait TcpClientSocketFactory {
    /// Creates a socket that connects to `remote`.
    fn create(&self, remote: IPEndPoint) -> Box<dyn BindableStreamSocket>;
}

/// A stream socket that can be bound and has its Nagle option set, as
/// `net::TCPClientSocket` does.
pub trait BindableStreamSocket: StreamSocket {
    /// Binds the socket to `local`. Returns a net error code.
    fn bind(&mut self, local: IPEndPoint) -> i32;
    /// Sets `TCP_NODELAY`.
    fn set_no_delay(&mut self, no_delay: bool);
}

/// A packet that waits to be written.
struct PendingPacket {
    /// The bytes that are still unsent. It is shared with the `send()` call
    /// that queued the packet, and is kept up to date when the packet is
    /// written, so that the call can tell the state of its own packet after
    /// the packet has left the queue.
    remaining: Rc<Cell<i32>>,
    base: Rc<dyn IOBuffer>,
    data: DrainableIOBuffer,
    options: AsyncSocketPacketOptions,
}

/// A notification that the socket runs after the call that produced it.
enum Event {
    Connect,
    ReadyToSend,
    SentPacket(SentPacketInfo),
    PacketReceived(ReceivedIpPacket),
    Closed(i32),
}

/// The state that the callbacks of the stream socket share.
struct Inner {
    packet_processor: Option<Rc<dyn StreamPacketProcessor>>,
    send_queue: VecDeque<PendingPacket>,
    send_pending: bool,
    in_do_write: bool,
    /// The read buffer. Its length is the capacity of the C++ growable buffer.
    read_buffer: Vec<u8>,
    /// The offset of the C++ read buffer: the position where new data arrives.
    read_offset: usize,
    state: State,
    /// `errno`, not a net error code.
    error: i32,
    /// Changed by every close. A close notification posted with an older value
    /// does nothing, as the C++ weak pointer that `Close()` invalidates does.
    close_generation: u64,
    socket: Option<Box<dyn BindableStreamSocket>>,
    listener: Option<Rc<dyn AsyncPacketSocketListener>>,
    events: VecDeque<Event>,
    task_queue: Rc<TaskQueue>,
}

/// An `AsyncPacketSocket` that runs on top of a [`StreamSocket`]. It is usually
/// used for TCP connections.
pub struct StreamPacketSocket {
    inner: Rc<RefCell<Inner>>,
}

impl StreamPacketSocket {
    /// Creates a socket that is closed. `task_queue` runs the close
    /// notification that a net error posts.
    pub fn new(task_queue: Rc<TaskQueue>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                packet_processor: None,
                send_queue: VecDeque::new(),
                send_pending: false,
                in_do_write: false,
                read_buffer: Vec::new(),
                read_offset: 0,
                state: State::Closed,
                error: 0,
                close_generation: 0,
                socket: None,
                listener: None,
                events: VecDeque::new(),
                task_queue,
            })),
        }
    }

    /// Sets the listener that receives the notifications.
    pub fn set_listener(&self, listener: Rc<dyn AsyncPacketSocketListener>) {
        self.inner.borrow_mut().listener = Some(listener);
    }

    /// Initializes the socket with the stream socket and the packet processor,
    /// and starts the connect. Returns true if the initialization succeeds.
    pub fn init(
        &self,
        socket: Box<dyn BindableStreamSocket>,
        packet_processor: Rc<dyn StreamPacketProcessor>,
    ) -> bool {
        let result = {
            let mut inner = self.inner.borrow_mut();
            inner.socket = Some(socket);
            inner.packet_processor = Some(packet_processor);
            inner.state = State::Connecting;
            let weak = Rc::downgrade(&self.inner);
            match inner.socket.as_mut() {
                Some(socket) => socket.connect(Box::new(move |result| {
                    if let Some(inner) = weak.upgrade() {
                        StreamPacketSocket { inner }.on_connect_completed(result);
                    }
                })),
                None => ERR_SOCKET_NOT_CONNECTED,
            }
        };
        if result != ERR_IO_PENDING {
            self.on_connect_completed(result);
        }
        result == OK || result == ERR_IO_PENDING
    }

    /// Initializes the socket for a client TCP connection, with the STUN/TURN
    /// packet processor. Returns true if the initialization succeeds.
    ///
    /// The TLS options return false. So does an option set without STUN, since
    /// P2P TCP is not supported.
    pub fn init_client_tcp<O: PacketSocketOptionValues>(
        &self,
        factory: &dyn TcpClientSocketFactory,
        local_address: &SocketAddress,
        remote_address: &SocketAddress,
        tcp_options: &PacketSocketTcpOptions,
    ) -> bool {
        let tls_opts = tcp_options.opts & (O::OPT_TLS | O::OPT_TLS_FAKE | O::OPT_TLS_INSECURE);
        if tls_opts != 0 {
            return false;
        }
        if tcp_options.opts & O::OPT_STUN == 0 {
            return false;
        }

        let Some(local_endpoint) = socket_address_to_ip_endpoint(local_address) else {
            return false;
        };
        let Some(remote_endpoint) = socket_address_to_ip_endpoint(remote_address) else {
            return false;
        };

        let mut socket = factory.create(remote_endpoint);
        let result = socket.bind(local_endpoint);
        if result != OK {
            // Binding to the ANY address may fail. Connect binds it later.
            if !local_address.ip().is_zero() {
                return false;
            }
        }
        socket.set_no_delay(true);
        self.init(socket, Rc::new(StunTcpPacketProcessor))
    }

    /// Runs the queued notifications, with no borrow of the state held.
    fn flush_events(&self) {
        loop {
            let (event, listener) = {
                let mut inner = self.inner.borrow_mut();
                let Some(event) = inner.events.pop_front() else {
                    return;
                };
                (event, inner.listener.clone())
            };
            let Some(listener) = listener else {
                continue;
            };
            match event {
                Event::Connect => listener.on_connect(),
                Event::ReadyToSend => listener.on_ready_to_send(),
                Event::SentPacket(packet) => listener.on_sent_packet(packet),
                Event::PacketReceived(packet) => listener.on_packet_received(packet),
                Event::Closed(error) => listener.on_closed(error),
            }
        }
    }

    fn is_connected(&self) -> bool {
        self.inner.borrow().state == State::Connected
    }

    fn on_connect_completed(&self, result: i32) {
        if result != OK {
            self.close_with_net_error(result);
            return;
        }
        {
            let mut inner = self.inner.borrow_mut();
            inner.state = State::Connected;
            inner.events.push_back(Event::Connect);
        }
        self.flush_events();
        if !self.is_connected() {
            return;
        }
        self.do_read();
    }

    /// Writes the queued packets until a write is pending or the queue is
    /// empty, then notifies that the socket is ready to send. A listener may
    /// queue more packets from that notification, so this repeats.
    fn do_write(&self) {
        {
            let mut inner = self.inner.borrow_mut();
            if inner.in_do_write {
                return;
            }
            inner.in_do_write = true;
        }
        loop {
            self.write_queue();
            let ready = {
                let inner = self.inner.borrow();
                inner.socket.is_some() && !inner.send_pending && inner.send_queue.is_empty()
            };
            if ready {
                self.inner.borrow_mut().events.push_back(Event::ReadyToSend);
                self.flush_events();
            }
            let again = {
                let inner = self.inner.borrow();
                inner.socket.is_some() && !inner.send_pending && !inner.send_queue.is_empty()
            };
            if !again {
                break;
            }
        }
        self.inner.borrow_mut().in_do_write = false;
    }

    /// Writes packets from the front of the queue until one is pending, the
    /// queue is empty, or the socket has no stream socket.
    fn write_queue(&self) {
        loop {
            let result = {
                let weak = Rc::downgrade(&self.inner);
                let mut inner = self.inner.borrow_mut();
                if inner.send_pending {
                    return;
                }
                let Some(front) = inner.send_queue.front() else {
                    return;
                };
                let buffer: Rc<dyn IOBuffer> = front.base.clone();
                let len = front.data.bytes_remaining();
                let Some(socket) = inner.socket.as_mut() else {
                    return;
                };
                socket.write(
                    buffer,
                    len,
                    Box::new(move |result| {
                        if let Some(inner) = weak.upgrade() {
                            StreamPacketSocket { inner }.on_async_write_completed(result);
                        }
                    }),
                    &K_TRAFFIC_ANNOTATION,
                )
            };
            if result == ERR_IO_PENDING {
                self.inner.borrow_mut().send_pending = true;
                return;
            }
            if !self.handle_write_result(result) {
                return;
            }
        }
    }

    /// Applies the result of a write. Returns false when writing must stop.
    fn handle_write_result(&self, result: i32) -> bool {
        self.inner.borrow_mut().send_pending = false;
        if result < 0 {
            self.close_with_net_error(result);
            return false;
        }
        let sent = {
            let mut inner = self.inner.borrow_mut();
            let Some(front) = inner.send_queue.front_mut() else {
                return false;
            };
            front.data.did_consume(result);
            front.remaining.set(front.data.bytes_remaining());
            if front.data.bytes_remaining() == 0 {
                let info = SentPacketInfo {
                    packet_id: front.options.packet_id,
                    // `webrtc::TimeMillis()`.
                    send_time_ms: SystemClock.now_ticks().since_origin().in_millis(),
                };
                inner.send_queue.pop_front();
                Some(info)
            } else {
                None
            }
        };
        if let Some(info) = sent {
            // The packet leaves the queue before the notification, which can
            // call back into the socket.
            self.inner
                .borrow_mut()
                .events
                .push_back(Event::SentPacket(info));
            self.flush_events();
            if !self.is_connected() {
                return false;
            }
        }
        true
    }

    fn on_async_write_completed(&self, result: i32) {
        self.inner.borrow_mut().in_do_write = true;
        let ok = self.handle_write_result(result);
        self.inner.borrow_mut().in_do_write = false;
        if ok {
            self.do_write();
        }
    }

    /// Reads from the stream until a read is pending or the socket is closed.
    fn do_read(&self) {
        loop {
            let (buffer, len) = {
                let mut inner = self.inner.borrow_mut();
                if inner.socket.is_none() {
                    return;
                }
                if inner.read_buffer.is_empty() {
                    inner.read_buffer = vec![0; K_READ_BUFFER_SIZE];
                    inner.read_offset = 0;
                } else {
                    // Keep at least `K_READ_BUFFER_SIZE` of room. Packets are
                    // normally smaller than that, so this rarely grows it.
                    let remaining = inner.read_buffer.len() - inner.read_offset;
                    if remaining < K_READ_BUFFER_SIZE {
                        let new_len = inner.read_buffer.len() + K_READ_BUFFER_SIZE - remaining;
                        inner.read_buffer.resize(new_len, 0);
                    }
                }
                let len = inner.read_buffer.len() - inner.read_offset;
                let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(len));
                (buffer, len)
            };
            let weak = Rc::downgrade(&self.inner);
            let callback_buffer = buffer.clone();
            let result = {
                let mut inner = self.inner.borrow_mut();
                let Some(socket) = inner.socket.as_mut() else {
                    return;
                };
                socket.read(
                    buffer.clone(),
                    len as i32,
                    Box::new(move |result| {
                        if let Some(inner) = weak.upgrade() {
                            StreamPacketSocket { inner }
                                .on_async_read_completed(result, &callback_buffer);
                        }
                    }),
                )
            };
            if result == ERR_IO_PENDING {
                return;
            }
            let data = read_data(&buffer, result);
            if !self.handle_read_result(result, &data) {
                return;
            }
        }
    }

    fn on_async_read_completed(&self, result: i32, buffer: &Rc<dyn IOBuffer>) {
        let data = read_data(buffer, result);
        if self.handle_read_result(result, &data) {
            self.do_read();
        }
    }

    /// Stores the `result` bytes of a read, which are `data`, and reads every
    /// complete packet from the buffer. Returns false when reading must stop.
    fn handle_read_result(&self, result: i32, data: &[u8]) -> bool {
        if result < 0 {
            self.close_with_net_error(result);
            return false;
        } else if result == 0 {
            self.close_with_net_error(ERR_CONNECTION_CLOSED);
            return false;
        }
        {
            let mut inner = self.inner.borrow_mut();
            let start = inner.read_offset;
            let end = start + data.len();
            if end > inner.read_buffer.len() {
                return false;
            }
            inner.read_buffer[start..end].copy_from_slice(data);
            inner.read_offset = end;
        }

        let mut start = 0usize;
        loop {
            let (packet, consumed) = {
                let inner = self.inner.borrow();
                let Some(processor) = inner.packet_processor.clone() else {
                    return false;
                };
                if start >= inner.read_offset {
                    break;
                }
                let span = &inner.read_buffer[start..inner.read_offset];
                let mut consumed = 0usize;
                let packet = processor.unpack(span, &mut consumed);
                (packet, consumed)
            };
            if let Some(packet) = packet {
                let source = self.get_remote_address();
                let payload = packet.span().to_vec();
                self.inner
                    .borrow_mut()
                    .events
                    .push_back(Event::PacketReceived(ReceivedIpPacket {
                        payload,
                        source_address: source.unwrap_or_else(empty_address),
                        // `webrtc::TimeMicros()`, read when the packet arrives.
                        arrival_time_us: SystemClock.now_ticks().since_origin().in_micros(),
                    }));
                self.flush_events();
                if !self.is_connected() {
                    return false;
                }
            }
            if consumed == 0 {
                break;
            }
            start += consumed;
        }

        // Move the bytes that are not a complete packet to the head.
        let mut inner = self.inner.borrow_mut();
        let read_offset = inner.read_offset;
        let leftover: Vec<u8> = inner.read_buffer[start..read_offset].to_vec();
        let leftover_len = leftover.len();
        inner.read_buffer[..leftover_len].copy_from_slice(&leftover);
        inner.read_offset = leftover_len;
        true
    }

    /// Translates the net error to `errno` and sets it, closes the socket, and
    /// posts the close notification to run after the current call.
    fn close_with_net_error(&self, net_error: i32) {
        if self.inner.borrow().state == State::Closed {
            return;
        }
        let error = match net_error {
            ERR_SOCKET_NOT_CONNECTED => errno::ENOTCONN,
            ERR_CONNECTION_RESET | ERR_CONNECTION_CLOSED => errno::ECONNRESET,
            _ => errno::EINVAL,
        };
        self.set_error(error);
        self.close_socket();
        let (queue, generation) = {
            let inner = self.inner.borrow();
            (inner.task_queue.clone(), inner.close_generation)
        };
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        queue.post(move || {
            if let Some(inner) = weak.upgrade() {
                StreamPacketSocket { inner }.run_notify_closed(generation, error);
            }
        });
    }

    /// Runs the close notification. Does nothing when a later close cancelled
    /// it.
    fn run_notify_closed(&self, generation: u64, error: i32) {
        {
            let mut inner = self.inner.borrow_mut();
            if inner.close_generation != generation {
                return;
            }
            inner.events.push_back(Event::Closed(error));
        }
        self.flush_events();
    }

    /// `Close()`: drops the stream socket and clears the queues. Cancels the
    /// close notification that is still pending.
    fn close_socket(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.close_generation += 1;
        inner.socket = None;
        inner.state = State::Closed;
        inner.send_queue.clear();
        inner.send_pending = false;
        inner.read_buffer = Vec::new();
        inner.read_offset = 0;
    }
}

impl AsyncPacketSocket for StreamPacketSocket {
    fn get_local_address(&self) -> Option<SocketAddress> {
        let inner = self.inner.borrow();
        let socket = inner.socket.as_ref()?;
        ok_address(socket.get_local_address())
    }

    fn get_remote_address(&self) -> Option<SocketAddress> {
        let inner = self.inner.borrow();
        let socket = inner.socket.as_ref()?;
        ok_address(socket.get_peer_address())
    }

    fn send(&self, data: &[u8], options: AsyncSocketPacketOptions) -> i64 {
        if !self.is_connected() {
            self.set_error(errno::ENOTCONN);
            return -1;
        }
        if data.len() > K_MAX_SEND_BUFFER_SIZE {
            self.set_error(errno::EMSGSIZE);
            return -1;
        }
        let packet = {
            let inner = self.inner.borrow();
            inner.packet_processor.as_ref().and_then(|p| p.pack(data))
        };
        // An empty packet is rejected. `write` needs a positive length.
        let packet = match packet {
            Some(packet) if !packet.span().is_empty() => packet,
            _ => {
                self.set_error(errno::EINVAL);
                return -1;
            }
        };
        let size = packet.span().len();
        let base: Rc<dyn IOBuffer> = packet;
        let remaining = Rc::new(Cell::new(i32::try_from(size).unwrap_or(i32::MAX)));
        self.inner.borrow_mut().send_queue.push_back(PendingPacket {
            remaining: remaining.clone(),
            base: base.clone(),
            data: DrainableIOBuffer::new(base, size),
            options,
        });
        self.do_write();
        // The packet is still queued, or was written, or was dropped by a
        // close. Its own state tells how many bytes are unsent, as the C++
        // `BytesRemaining()` of the buffer does.
        if remaining.get() > 0 && !self.is_connected() {
            return -1;
        }
        data.len() as i64
    }

    fn send_to(
        &self,
        data: &[u8],
        address: &SocketAddress,
        options: AsyncSocketPacketOptions,
    ) -> i64 {
        if !self.is_connected() || self.get_remote_address().as_ref() != Some(address) {
            self.set_error(errno::ENOTCONN);
            return -1;
        }
        self.send(data, options)
    }

    fn close(&self) -> i32 {
        self.close_socket();
        0
    }

    fn get_state(&self) -> State {
        self.inner.borrow().state
    }

    fn get_option(&self, _option: SocketOption, _value: &mut i32) -> i32 {
        // The C++ code does not read options: libjingle never calls it.
        -1
    }

    fn set_option(&self, option: SocketOption, value: i32) -> i32 {
        let mut inner = self.inner.borrow_mut();
        let Some(socket) = inner.socket.as_mut() else {
            return -1;
        };
        match option {
            SocketOption::RcvBuf if socket.set_receive_buffer_size(value) == OK => 0,
            SocketOption::SndBuf if socket.set_send_buffer_size(value) == OK => 0,
            _ => -1,
        }
    }

    fn get_error(&self) -> i32 {
        self.inner.borrow().error
    }

    fn set_error(&self, error: i32) {
        self.inner.borrow_mut().error = error;
    }
}

/// The data a read of `result` bytes gave, from the buffer that the read filled.
fn read_data(buffer: &Rc<dyn IOBuffer>, result: i32) -> Vec<u8> {
    match usize::try_from(result) {
        Ok(count) if count > 0 => buffer.first(count).to_vec(),
        _ => Vec::new(),
    }
}

/// The address of a call that succeeded. A failed call gives no address.
fn ok_address(result: Result<IPEndPoint, i32>) -> Option<SocketAddress> {
    result
        .ok()
        .map(|endpoint| ip_endpoint_to_socket_address(&endpoint))
}

/// The empty address that a notification carries when there is no remote
/// address.
fn empty_address() -> SocketAddress {
    SocketAddress::new(net_base_s1::ip_address::IPAddress::default(), 0)
}

/// `webrtc::SocketAddressToIPEndPoint`.
///
/// Returns `None` where `webrtc::SocketAddressToIPEndPoint` fails: an address
/// that is neither IPv4 nor IPv6, such as an empty one.
fn socket_address_to_ip_endpoint(address: &SocketAddress) -> Option<IPEndPoint> {
    let ip = address.ip();
    if !(ip.is_ipv4() || ip.is_ipv6()) {
        return None;
    }
    Some(IPEndPoint::new(*ip, address.port(), None))
}

/// `webrtc::IPEndPointToSocketAddress`.
fn ip_endpoint_to_socket_address(endpoint: &IPEndPoint) -> SocketAddress {
    SocketAddress::new(*endpoint.address(), endpoint.port())
}

#[cfg(test)]
mod tests;
