// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `remoting/protocol/chromium_socket_factory_unittest.cc`.
//!
//! The C++ tests send real packets over 127.0.0.1. Here the platform UDP
//! socket is a fake: a network in memory. A send to a bound port of the same
//! family is delivered to the pending read of that socket, or queued for the
//! next read. A callback runs as a task of the queue, never inside the call
//! that starts the read or the send, as in the C++.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::token::TestRandom;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    ERR_ADDRESS_INVALID, ERR_ADDRESS_IN_USE, ERR_FAILED, ERR_IO_PENDING, ERR_NOT_IMPLEMENTED,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_socket_s1::datagram_socket::DatagramSocket;
use net_socket_s1::diff_serv_code_point::{
    DiffServCodePoint, DscpAndEcn, EcnCodePoint, DSCP_DEFAULT, ECN_DEFAULT,
};
use net_socket_s2::datagram_server_socket::RecvFromCallback;
use net_socket_s2::udp_socket::UdpSocket;
use remoting_protocol_s5::webrtc_api::SocketAddress;
use remoting_protocol_s6::stream_packet_socket::{
    AsyncPacketSocketListener, AsyncSocketPacketOptions, BindableStreamSocket,
    PacketSocketOptionValues, ReceivedIpPacket, SentPacketInfo, SocketOption,
    TcpClientSocketFactory,
};

use super::{
    AsyncDnsResolverInterface, AsyncPacketSocket, ChromiumPacketSocketFactory, PacketSocketState,
    SocketBackend,
};
use crate::webrtc_time;

/// `kMaxAttempts`: UDP packets may be lost, so a send is retried.
const K_MAX_ATTEMPTS: u32 = 3;

/// The address of the loopback interface, with `port`.
fn loopback(port: u16) -> SocketAddress {
    SocketAddress::new(IPAddress::from_ipv4(127, 0, 0, 1), port)
}

/// The network of the test: the bound fake sockets.
#[derive(Default)]
struct Network {
    sockets: Vec<Weak<RefCell<FakeSocketState>>>,
    /// The next port that a bind to port 0 takes.
    next_ephemeral_port: u16,
}

impl Network {
    /// The open socket that is bound to `endpoint`, if any.
    fn find(&self, endpoint: &IPEndPoint) -> Option<Rc<RefCell<FakeSocketState>>> {
        self.sockets
            .iter()
            .filter_map(Weak::upgrade)
            .find(|socket| {
                let socket = socket.borrow();
                socket.open && socket.local.as_ref() == Some(endpoint)
            })
    }

    /// Whether an open socket uses `port`.
    fn port_in_use(&self, port: u16) -> bool {
        self.sockets.iter().filter_map(Weak::upgrade).any(|socket| {
            let socket = socket.borrow();
            socket.open
                && socket
                    .local
                    .as_ref()
                    .is_some_and(|local| local.port() == port)
        })
    }
}

struct FakeSocketState {
    local: Option<IPEndPoint>,
    open: bool,
    /// Datagrams that arrived when no read was pending.
    inbox: VecDeque<(Vec<u8>, IPEndPoint)>,
    /// The read that waits for a datagram.
    pending_read: Option<(Rc<dyn IOBuffer>, RecvFromCallback)>,
}

/// The platform UDP socket of the test. It is made by the backend and binds
/// with the default bind type, as the `UDPServerSocket` expects.
struct FakeUdpSocket {
    network: Rc<RefCell<Network>>,
    queue: TaskQueue,
    state: Rc<RefCell<FakeSocketState>>,
    net_log: NetLogWithSource<'static>,
}

impl FakeUdpSocket {
    fn new(network: Rc<RefCell<Network>>, queue: TaskQueue) -> Self {
        Self {
            network,
            queue,
            state: Rc::new(RefCell::new(FakeSocketState {
                local: None,
                open: false,
                inbox: VecDeque::new(),
                pending_read: None,
            })),
            net_log: NetLogWithSource::default(),
        }
    }
}

impl DatagramSocket for FakeUdpSocket {
    fn close(&mut self) {
        self.state.borrow_mut().open = false;
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        Err(ERR_NOT_IMPLEMENTED)
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        self.state.borrow().local.clone().ok_or(ERR_FAILED)
    }

    fn use_non_blocking_io(&mut self) {}

    fn set_do_not_fragment(&mut self) -> Result<(), i32> {
        Ok(())
    }

    fn set_recv_tos(&mut self) -> Result<(), i32> {
        Ok(())
    }

    fn set_tos(&mut self, _dscp: DiffServCodePoint, _ecn: EcnCodePoint) -> Result<(), i32> {
        Ok(())
    }

    fn set_msg_confirm(&mut self, _confirm: bool) {}

    fn net_log(&self) -> &NetLogWithSource<'_> {
        &self.net_log
    }

    fn get_last_tos(&self) -> DscpAndEcn {
        DscpAndEcn {
            dscp: DSCP_DEFAULT,
            ecn: ECN_DEFAULT,
        }
    }
}

impl UdpSocket for FakeUdpSocket {
    fn open(&mut self, _address_family: AddressFamily) -> Result<(), i32> {
        self.state.borrow_mut().open = true;
        Ok(())
    }

    fn allow_address_reuse(&mut self) -> Result<(), i32> {
        Ok(())
    }

    fn set_broadcast(&mut self, _broadcast: bool) -> Result<(), i32> {
        Ok(())
    }

    fn allow_address_sharing_for_multicast(&mut self) -> Result<(), i32> {
        Ok(())
    }

    fn bind(&mut self, address: &IPEndPoint) -> Result<(), i32> {
        let mut network = self.network.borrow_mut();
        let port = if address.port() == 0 {
            // Take the next port that is free, as the operating system does.
            let mut port = network.next_ephemeral_port.max(40_000);
            while network.port_in_use(port) {
                port = port.wrapping_add(1);
            }
            network.next_ephemeral_port = port.wrapping_add(1);
            port
        } else {
            address.port()
        };
        if network.port_in_use(port) {
            return Err(ERR_ADDRESS_IN_USE);
        }
        let local = IPEndPoint::new(*address.address(), port, None);
        self.state.borrow_mut().local = Some(local);
        network.sockets.push(Rc::downgrade(&self.state));
        Ok(())
    }

    fn join_group(&self, _group_address: &IPAddress) -> Result<(), i32> {
        Err(ERR_NOT_IMPLEMENTED)
    }

    fn leave_group(&self, _group_address: &IPAddress) -> Result<(), i32> {
        Err(ERR_NOT_IMPLEMENTED)
    }

    fn set_multicast_interface(&mut self, _interface_index: u32) -> Result<(), i32> {
        Err(ERR_NOT_IMPLEMENTED)
    }

    fn set_multicast_time_to_live(&mut self, _time_to_live: i32) -> Result<(), i32> {
        Err(ERR_NOT_IMPLEMENTED)
    }

    fn set_multicast_loopback_mode(&mut self, _loopback: bool) -> Result<(), i32> {
        Err(ERR_NOT_IMPLEMENTED)
    }

    fn set_diff_serv_code_point(&mut self, _dscp: DiffServCodePoint) -> Result<(), i32> {
        Err(ERR_NOT_IMPLEMENTED)
    }

    fn detach_from_thread(&mut self) {}

    fn recv_from(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32> {
        let next = self.state.borrow_mut().inbox.pop_front();
        match next {
            Some((data, from)) => {
                let length = data.len().min(usize::try_from(buf_len).unwrap_or(0));
                buf.fill(data.get(..length).unwrap_or(&data));
                let length = i32::try_from(length).unwrap_or(i32::MAX);
                Ok((length, from))
            }
            None => {
                self.state.borrow_mut().pending_read = Some((buf, callback));
                Err(ERR_IO_PENDING)
            }
        }
    }

    fn send_to(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        address: &IPEndPoint,
        callback: CompletionOnceCallback,
    ) -> Result<i32, i32> {
        // The send completes at once, so the callback is not used.
        drop(callback);
        let length = usize::try_from(buf_len).unwrap_or(0);
        let data = buf.first(length).to_vec();
        let sent = i32::try_from(data.len()).unwrap_or(i32::MAX);
        let from = self.state.borrow().local.clone().ok_or(ERR_FAILED)?;
        if from.get_family() != address.get_family() {
            return Err(ERR_ADDRESS_INVALID);
        }
        let target = self.network.borrow().find(address);
        if let Some(target) = target {
            let pending = target.borrow_mut().pending_read.take();
            match pending {
                Some((buffer, callback)) => {
                    buffer.fill(&data);
                    self.queue.post(move || callback(Ok((sent, from))));
                }
                None => target.borrow_mut().inbox.push_back((data, from)),
            }
        }
        // A datagram to a port that nobody has bound is dropped, as in UDP.
        Ok(sent)
    }

    fn set_receive_buffer_size(&mut self, _size: i32) -> Result<(), i32> {
        Ok(())
    }

    fn set_send_buffer_size(&mut self, _size: i32) -> Result<(), i32> {
        Ok(())
    }
}

/// The TCP client factory of the test. The tests make no TCP socket.
struct UnusedTcpFactory;

impl TcpClientSocketFactory for UnusedTcpFactory {
    fn create(&self, _remote: IPEndPoint) -> Box<dyn BindableStreamSocket> {
        unreachable!("the tests make no TCP socket")
    }
}

/// The option bits of the test. The tests make no TCP socket, so these values
/// are not used. They are not the WebRTC values, which are not in this tree.
struct UnusedTcpOptions;

impl PacketSocketOptionValues for UnusedTcpOptions {
    const OPT_TLS: i32 = 1;
    const OPT_TLS_FAKE: i32 = 2;
    const OPT_TLS_INSECURE: i32 = 4;
    const OPT_STUN: i32 = 8;
}

/// The resolver of the test. No test starts a lookup.
struct UnusedResolver;

impl AsyncDnsResolverInterface for UnusedResolver {
    fn start(&mut self, _address: &SocketAddress, _family: i32, _done: Box<dyn FnOnce()>) {
        unreachable!("no test starts a lookup")
    }

    fn resolved_address(&self, _family: i32) -> Option<SocketAddress> {
        None
    }
}

struct TestBackend {
    network: Rc<RefCell<Network>>,
    queue: TaskQueue,
    random: TestRandom,
    tcp_factory: UnusedTcpFactory,
}

impl SocketBackend for TestBackend {
    type UdpSocket = FakeUdpSocket;
    type TcpClientFactory = UnusedTcpFactory;
    type TcpOptions = UnusedTcpOptions;

    fn new_udp_socket(&self) -> FakeUdpSocket {
        FakeUdpSocket::new(self.network.clone(), self.queue.clone())
    }

    fn tcp_client_socket_factory(&self) -> &UnusedTcpFactory {
        &self.tcp_factory
    }

    fn task_queue(&self) -> Rc<TaskQueue> {
        Rc::new(self.queue.clone())
    }

    fn random(&self) -> &dyn chromium_base::token::Random {
        &self.random
    }

    fn new_async_dns_resolver(&self) -> Box<dyn AsyncDnsResolverInterface> {
        Box::new(UnusedResolver)
    }
}

/// The listener of the tests. It keeps what the socket reports.
#[derive(Default)]
struct Recorder {
    /// The payloads received since the last clear.
    received: RefCell<Vec<Vec<u8>>>,
    /// The source of the last datagram that was received.
    last_source: RefCell<Option<SocketAddress>>,
    /// The arrival time of the last datagram, in microseconds.
    last_packet_time_us: Cell<Option<i64>>,
    /// The sent notifications.
    sent: RefCell<Vec<SentPacketInfo>>,
}

impl AsyncPacketSocketListener for Recorder {
    fn on_sent_packet(&self, packet: SentPacketInfo) {
        self.sent.borrow_mut().push(packet);
    }

    fn on_packet_received(&self, packet: ReceivedIpPacket) {
        self.received.borrow_mut().push(packet.payload);
        *self.last_source.borrow_mut() = Some(packet.source_address);
        self.last_packet_time_us.set(Some(packet.arrival_time_us));
    }
}

/// The state of a test: a factory, and the socket that receives the packets.
struct Fixture {
    queue: TaskQueue,
    factory: ChromiumPacketSocketFactory<TestBackend>,
    socket: Box<dyn AsyncPacketSocket>,
    recorder: Rc<Recorder>,
    /// `ConstantScopedFakeClock`: the clock is 1337 ms for the whole test.
    _clock: webrtc_time::ClockGuard,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let network = Rc::new(RefCell::new(Network::default()));
        let backend = TestBackend {
            network,
            queue: queue.clone(),
            random: TestRandom(Cell::new(1)),
            tcp_factory: UnusedTcpFactory,
        };
        let factory = ChromiumPacketSocketFactory::new(None, backend);
        let socket = factory
            .create_udp_socket(&loopback(0), 0, 0)
            .expect("the receiving socket is created");
        let recorder = Rc::new(Recorder::default());
        socket.set_listener(recorder.clone());
        assert_eq!(socket.get_state(), PacketSocketState::Bound);
        Self {
            queue,
            factory,
            socket,
            recorder,
            _clock: webrtc_time::set_nanos_for_testing(1_337_000_000),
        }
    }

    fn create_sender(&self) -> Box<dyn AsyncPacketSocket> {
        let sender = self
            .factory
            .create_udp_socket(&loopback(0), 0, 0)
            .expect("the sending socket is created");
        assert_eq!(sender.get_state(), PacketSocketState::Bound);
        sender
    }

    /// Sends `packet_count` packets from `sender`, retrying until every packet
    /// has arrived, and checks that the source is the sender.
    fn verify_can_send_and_receive(&self, sender: &dyn AsyncPacketSocket, packet_count: u32) {
        assert!(packet_count > 0);

        let mut packets_to_send: BTreeSet<Vec<u8>> = BTreeSet::new();
        for i in 0..packet_count {
            packets_to_send.insert(format!("TEST PACKET {i}").into_bytes());
        }

        let mut attempts = 0;
        while !packets_to_send.is_empty() && attempts < K_MAX_ATTEMPTS {
            attempts += 1;
            self.recorder.received.borrow_mut().clear();

            for test_packet in &packets_to_send {
                let result = sender.send_to(
                    test_packet,
                    &self.socket.get_local_address(),
                    AsyncSocketPacketOptions::default(),
                );
                assert!(result >= 0, "the packet was not sent: {result}");
            }

            self.queue.run_until_idle();

            let received = self.recorder.received.borrow().clone();
            for packet_data in received {
                packets_to_send.remove(&packet_data);
            }
        }

        // Every packet must be sent and received.
        assert_eq!(packets_to_send.len(), 0);
        assert_eq!(
            Some(sender.get_local_address()),
            *self.recorder.last_source.borrow()
        );
    }

    /// Sends one packet of `packet_data` until it arrives or the attempts end.
    fn verify_can_send_and_receive_data(&self, sender: &dyn AsyncPacketSocket, packet_data: &[u8]) {
        self.recorder.received.borrow_mut().clear();

        let mut attempts = 0;
        while self.recorder.received.borrow().is_empty() && attempts < K_MAX_ATTEMPTS {
            attempts += 1;
            // The result of the send is not checked, as in the C++.
            let _ = sender.send_to(
                packet_data,
                &self.socket.get_local_address(),
                AsyncSocketPacketOptions::default(),
            );
            self.queue.run_until_idle();
        }
    }
}

#[test]
fn send_and_receive_one_packet() {
    let fixture = Fixture::new();
    let sending_socket = fixture.create_sender();
    fixture.verify_can_send_and_receive(sending_socket.as_ref(), 1);
}

#[test]
fn send_and_receive_one_large_packet() {
    let fixture = Fixture::new();
    let sending_socket = fixture.create_sender();

    let packet_data = vec![b'a'; 1000];
    fixture.verify_can_send_and_receive_data(sending_socket.as_ref(), &packet_data);
}

#[test]
fn send_and_receive_many_packets() {
    let fixture = Fixture::new();
    let sending_socket = fixture.create_sender();
    fixture.verify_can_send_and_receive(sending_socket.as_ref(), 100);
}

#[test]
fn set_options() {
    let fixture = Fixture::new();
    assert_eq!(fixture.socket.set_option(SocketOption::SndBuf, 4096), 0);
    assert_eq!(fixture.socket.set_option(SocketOption::RcvBuf, 4096), 0);
}

#[test]
fn port_range() {
    const K_MIN_PORT: u16 = 12400;
    const K_MAX_PORT: u16 = 12410;

    let fixture = Fixture::new();
    let socket = fixture
        .factory
        .create_udp_socket(&loopback(0), K_MIN_PORT, K_MAX_PORT)
        .expect("a socket in the range is created");
    assert_eq!(socket.get_state(), PacketSocketState::Bound);
    assert!(socket.get_local_address().port() >= K_MIN_PORT);
    assert!(socket.get_local_address().port() <= K_MAX_PORT);
}

#[test]
fn create_multiple_ports_from_port_range() {
    const K_PORT_COUNT: u16 = 5;
    const K_MIN_PORT: u16 = 12400;
    const K_MAX_PORT: u16 = K_MIN_PORT + K_PORT_COUNT - 1;

    let fixture = Fixture::new();
    let mut sockets = Vec::new();
    for _ in 0..K_PORT_COUNT {
        sockets.push(
            fixture
                .factory
                .create_udp_socket(&loopback(0), K_MIN_PORT, K_MAX_PORT),
        );
    }
    let mut assigned_ports = BTreeSet::new();
    for socket in &sockets {
        let socket = socket.as_ref().expect("a socket in the range is created");
        assert_eq!(socket.get_state(), PacketSocketState::Bound);
        let port = socket.get_local_address().port();
        assert!(port >= K_MIN_PORT);
        assert!(port <= K_MAX_PORT);
        assert!(assigned_ports.insert(port), "port {port} was given twice");
    }

    // Another socket fails, because no port is free.
    let extra_socket = fixture
        .factory
        .create_udp_socket(&loopback(0), K_MIN_PORT, K_MAX_PORT);
    assert!(extra_socket.is_none());
}

#[test]
fn transient_error() {
    let fixture = Fixture::new();
    let sending_socket = fixture.create_sender();
    let test_packet = b"TEST";

    // A send to an IPv6 address from a socket that is bound to an IPv4
    // address fails. The socket must still be usable.
    let ipv6 = SocketAddress::new(
        IPAddress::from_ip_literal("::1").expect("::1 is an address"),
        0,
    );
    let _ = sending_socket.send_to(test_packet, &ipv6, AsyncSocketPacketOptions::default());

    // The socket is still usable.
    fixture.verify_can_send_and_receive(sending_socket.as_ref(), 1);
}

#[test]
fn check_send_time() {
    let fixture = Fixture::new();
    let sending_socket = fixture.create_sender();
    let sent_recorder = Rc::new(Recorder::default());
    sending_socket.set_listener(sent_recorder.clone());

    fixture.verify_can_send_and_receive(sending_socket.as_ref(), 1);

    // The send time comes from the clock of webrtc.
    let sent = sent_recorder.sent.borrow();
    assert!(!sent.is_empty());
    for packet in sent.iter() {
        assert_eq!(packet.send_time_ms, webrtc_time::time_millis());
    }

    // The receive time comes from the clock of webrtc as well.
    assert_eq!(
        fixture.recorder.last_packet_time_us.get(),
        Some(webrtc_time::time_micros())
    );
}
