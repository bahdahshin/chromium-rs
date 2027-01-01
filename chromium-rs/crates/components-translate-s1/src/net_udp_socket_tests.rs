// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/openscreen_platform/net_udp_socket_unittest.cc`.
//!
//! The C++ test binds a real socket on the loopback address. The fake socket
//! here keeps the bound address, and gives it the port 40000 in place of the
//! ephemeral port that the operating system would choose.

use std::cell::Cell;
use std::rc::Rc;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_source::NetLogSource;
use net_socket_s1::datagram_socket::DatagramSocket;
use net_socket_s1::diff_serv_code_point::{DiffServCodePoint, DscpAndEcn, EcnCodePoint};
use net_socket_s2::datagram_server_socket::RecvFromCallback;
use net_socket_s2::udp_socket::{UdpSocket, UdpSocketFactory};

use crate::net_udp_socket::NetUdpSocket;
use crate::openscreen_types::{
    DscpMode, IpAddress, IpEndpoint, OpenscreenError, OpenscreenUdpSocket,
    OpenscreenUdpSocketClient, UdpPacket,
};

/// The port that the fake gives a socket that was bound to port 0.
const FAKE_EPHEMERAL_PORT: u16 = 40000;

/// The largest packet that the tests read. The value is not compared with
/// openscreen, which is not in the tree.
const TEST_MAX_PACKET_SIZE: usize = 1500;

/// A `net::UDPSocket` that keeps its bound address, and never receives data.
#[derive(Default)]
struct FakeUdpSocket {
    net_log: NetLogWithSource<'static>,
    bound_address: Option<IPEndPoint>,
}

impl DatagramSocket for FakeUdpSocket {
    fn close(&mut self) {}

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        Err(ERR_IO_PENDING)
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        let address = self.bound_address.clone().ok_or(ERR_IO_PENDING)?;
        if address.port() != 0 {
            return Ok(address);
        }
        Ok(IPEndPoint::new(
            *address.address(),
            FAKE_EPHEMERAL_PORT,
            None,
        ))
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
        DscpAndEcn { dscp: 0, ecn: 0 }
    }
}

impl UdpSocket for FakeUdpSocket {
    fn open(&mut self, _address_family: AddressFamily) -> Result<(), i32> {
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
        self.bound_address = Some(address.clone());
        Ok(())
    }

    fn recv_from(
        &mut self,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: RecvFromCallback,
    ) -> Result<(i32, IPEndPoint), i32> {
        // No datagram arrives in these tests.
        Err(ERR_IO_PENDING)
    }

    fn send_to(
        &mut self,
        _buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        _address: &IPEndPoint,
        _callback: CompletionOnceCallback,
    ) -> Result<i32, i32> {
        Ok(buf_len)
    }

    fn set_receive_buffer_size(&mut self, _size: i32) -> Result<(), i32> {
        Ok(())
    }

    fn set_send_buffer_size(&mut self, _size: i32) -> Result<(), i32> {
        Ok(())
    }

    fn join_group(&self, _group_address: &IPAddress) -> Result<(), i32> {
        Ok(())
    }

    fn leave_group(&self, _group_address: &IPAddress) -> Result<(), i32> {
        Ok(())
    }

    fn set_multicast_interface(&mut self, _interface_index: u32) -> Result<(), i32> {
        Ok(())
    }

    fn set_multicast_time_to_live(&mut self, _time_to_live: i32) -> Result<(), i32> {
        Ok(())
    }

    fn set_multicast_loopback_mode(&mut self, _loopback: bool) -> Result<(), i32> {
        Ok(())
    }

    fn set_diff_serv_code_point(&mut self, _dscp: DiffServCodePoint) -> Result<(), i32> {
        Ok(())
    }

    fn detach_from_thread(&mut self) {}
}

struct FakeUdpSocketFactory;

impl UdpSocketFactory for FakeUdpSocketFactory {
    type Socket = FakeUdpSocket;

    fn create_default_bind(
        &self,
        _net_log: Option<&NetLog>,
        _source: &NetLogSource,
    ) -> FakeUdpSocket {
        FakeUdpSocket::default()
    }
}

/// The `MockUdpSocketClient`. Only `OnBound` is expected in these tests, so
/// any other call fails, as with a `StrictMock`.
#[derive(Default)]
struct MockUdpSocketClient {
    bound_calls: Cell<usize>,
}

impl OpenscreenUdpSocketClient for MockUdpSocketClient {
    fn on_bound(&self, _socket: &dyn OpenscreenUdpSocket) {
        self.bound_calls.set(self.bound_calls.get() + 1);
    }

    fn on_error(&self, _socket: &dyn OpenscreenUdpSocket, error: OpenscreenError) {
        panic!("unexpected OnError: {error:?}");
    }

    fn on_send_error(&self, _socket: &dyn OpenscreenUdpSocket, error: OpenscreenError) {
        panic!("unexpected OnSendError: {error:?}");
    }

    fn on_read(
        &self,
        _socket: &dyn OpenscreenUdpSocket,
        packet: Result<UdpPacket, OpenscreenError>,
    ) {
        panic!("unexpected OnRead: {packet:?}");
    }
}

fn loopback_endpoint() -> IpEndpoint {
    IpEndpoint {
        address: IpAddress::V4([127, 0, 0, 1]),
        port: 0,
    }
}

#[test]
fn set_dscp_before_bind_does_not_call_client_on_error() {
    let client = Rc::new(MockUdpSocketClient::default());
    let net_socket = NetUdpSocket::new(
        &FakeUdpSocketFactory,
        Rc::clone(&client) as Rc<dyn OpenscreenUdpSocketClient>,
        loopback_endpoint(),
        TEST_MAX_PACKET_SIZE,
    );
    let socket: &dyn OpenscreenUdpSocket = &*net_socket;
    socket.set_dscp(DscpMode::Af41);
    assert_eq!(0, client.bound_calls.get());
}

#[test]
fn set_dscp_after_bind_does_not_call_client_on_error() {
    let client = Rc::new(MockUdpSocketClient::default());
    let net_socket = NetUdpSocket::new(
        &FakeUdpSocketFactory,
        Rc::clone(&client) as Rc<dyn OpenscreenUdpSocketClient>,
        loopback_endpoint(),
        TEST_MAX_PACKET_SIZE,
    );
    let socket: &dyn OpenscreenUdpSocket = &*net_socket;
    socket.bind();
    assert_eq!(1, client.bound_calls.get());
    assert_ne!(0, socket.get_local_endpoint().port);
    socket.set_dscp(DscpMode::Af41);
    socket.set_dscp(DscpMode::Ef);
    socket.set_dscp(DscpMode::BestEffort);
}
