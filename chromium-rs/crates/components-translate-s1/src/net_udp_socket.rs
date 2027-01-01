// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/openscreen_platform/net_udp_socket.h` and `.cc`.
//!
//! The socket is a [`UdpSocket`] of `net-socket-s2`, made by a
//! [`UdpSocketFactory`] as the C++ constructor makes its `net::UDPSocket`. The
//! client is an [`OpenscreenUdpSocketClient`]. Callbacks of the socket are
//! `Weak` references to this object, and the client is called with no borrow
//! of the socket held, since a client may call back into it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_base_s2::net_errors::error_to_string;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, IOBufferWithSize};
use net_log_s1::net_log_source::NetLogSource;
use net_socket_s2::udp_socket::{UdpSocket, UdpSocketFactory};

use crate::network_util::{to_net_address, to_net_endpoint, to_open_screen_endpoint};
use crate::openscreen_types::{
    DscpMode, ErrorCode, IpAddress, IpEndpoint, OpenscreenError, OpenscreenUdpSocket,
    OpenscreenUdpSocketClient, UdpPacket,
};

/// `openscreen_platform::NetUdpSocket`.
///
/// The object is made in an `Rc` by [`NetUdpSocket::new`], since its callbacks
/// hold `Weak` references to it.
pub struct NetUdpSocket<S: UdpSocket + 'static> {
    self_weak: Weak<Self>,
    client: Rc<dyn OpenscreenUdpSocketClient>,
    /// The local endpoint can change with the `Bind()` calls.
    local_endpoint: RefCell<IpEndpoint>,
    udp_socket: RefCell<S>,
    /// The sender of the last datagram that was read.
    from_address: RefCell<Option<IPEndPoint>>,
    send_pending: Cell<bool>,
    /// The largest packet that is read, `openscreen::UdpPacket::kUdpMaxPacketSize`.
    max_packet_size: usize,
}

impl<S: UdpSocket + 'static> NetUdpSocket<S> {
    /// Creates the socket with the default bind type of `factory`. `max_packet_size`
    /// is the largest packet that is read.
    pub fn new<F: UdpSocketFactory<Socket = S>>(
        factory: &F,
        client: Rc<dyn OpenscreenUdpSocketClient>,
        local_endpoint: IpEndpoint,
        max_packet_size: usize,
    ) -> Rc<Self> {
        let udp_socket = factory.create_default_bind(None, &NetLogSource::default());
        Rc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            client,
            local_endpoint: RefCell::new(local_endpoint),
            udp_socket: RefCell::new(udp_socket),
            from_address: RefCell::new(None),
            send_pending: Cell::new(false),
            max_packet_size,
        })
    }

    /// `RunClientCallback`: runs `callback` on the client, and returns true if
    /// this object is still alive afterwards.
    fn run_client_callback(
        &self,
        callback: impl FnOnce(&dyn OpenscreenUdpSocketClient, &dyn OpenscreenUdpSocket),
    ) -> bool {
        let weak = self.self_weak.clone();
        callback(&*self.client, self);
        weak.strong_count() > 0
    }

    fn send_error_to_client(&self, code: ErrorCode, net_error: i32) {
        let error = OpenscreenError::with_message(code, error_to_string(net_error));
        self.run_client_callback(|client, socket| client.on_error(socket, error));
    }

    /// `DoRead`: reads datagrams until one is pending, or an error or a
    /// destruction stops the loop.
    fn do_read(&self) {
        let weak = self.self_weak.clone();
        while weak.strong_count() > 0 {
            let buffer = Rc::new(FillOnceIOBuffer::new(self.max_packet_size));
            let callback_weak = self.self_weak.clone();
            let callback_buffer = Rc::clone(&buffer);
            let result = self.udp_socket.borrow_mut().recv_from(
                Rc::clone(&buffer) as Rc<dyn IOBuffer>,
                self.max_packet_size_i32(),
                Box::new(move |result| {
                    if let Some(this) = callback_weak.upgrade() {
                        this.on_recv_from_completed(&callback_buffer, result);
                    }
                }),
            );
            let code = self.store_recv_result(result);
            if !self.handle_recv_from_result(code, &buffer) {
                break;
            }
        }
    }

    fn max_packet_size_i32(&self) -> i32 {
        i32::try_from(self.max_packet_size).unwrap_or(i32::MAX)
    }

    /// Stores the sender of a received datagram, and returns the result as the
    /// C++ `int`.
    fn store_recv_result(&self, result: Result<(i32, IPEndPoint), i32>) -> i32 {
        match result {
            Ok((bytes, address)) => {
                *self.from_address.borrow_mut() = Some(address);
                bytes
            }
            Err(code) => code,
        }
    }

    /// `HandleRecvFromResult`: dispatches the data or the error to the client.
    /// Returns true if more data should be read synchronously.
    fn handle_recv_from_result(&self, result: i32, buffer: &FillOnceIOBuffer) -> bool {
        if result == ERR_IO_PENDING {
            return false;
        }
        if result < 0 {
            let error = OpenscreenError::with_message(
                ErrorCode::SocketReadFailure,
                error_to_string(result),
            );
            self.run_client_callback(|client, socket| client.on_read(socket, Err(error)));
            return false;
        }
        debug_assert!(result > 0);
        let length = usize::try_from(result).unwrap_or(0);
        let packet_data = buffer.span().get(..length).unwrap_or_default();
        let mut packet = UdpPacket::new(packet_data.to_vec());
        let from_address = self
            .from_address
            .borrow()
            .clone()
            .expect("a received datagram has a sender");
        packet.set_source(to_open_screen_endpoint(&from_address));
        self.run_client_callback(|client, socket| client.on_read(socket, Ok(packet)))
    }

    /// `OnRecvFromCompleted`: the asynchronous result of a read.
    fn on_recv_from_completed(
        &self,
        buffer: &FillOnceIOBuffer,
        result: Result<(i32, IPEndPoint), i32>,
    ) {
        let code = self.store_recv_result(result);
        if self.handle_recv_from_result(code, buffer) {
            self.do_read();
        }
    }

    /// `OnSendToCompleted`.
    fn on_send_to_completed(&self, result: i32) {
        self.send_pending.set(false);
        if result < 0 {
            let error = OpenscreenError::with_message(
                ErrorCode::SocketSendFailure,
                error_to_string(result),
            );
            self.run_client_callback(|client, socket| client.on_send_error(socket, error));
        }
    }

    fn send_result_code(result: Result<i32, i32>) -> i32 {
        match result {
            Ok(bytes) => bytes,
            Err(code) => code,
        }
    }
}

impl<S: UdpSocket + 'static> OpenscreenUdpSocket for NetUdpSocket<S> {
    fn is_ipv4(&self) -> bool {
        self.local_endpoint.borrow().address.is_v4()
    }

    fn is_ipv6(&self) -> bool {
        self.local_endpoint.borrow().address.is_v6()
    }

    fn get_local_endpoint(&self) -> IpEndpoint {
        *self.local_endpoint.borrow()
    }

    fn bind(&self) {
        let endpoint = to_net_endpoint(&self.get_local_endpoint());
        // Open, bind and read the local address, stopping at the first error.
        let result = {
            let mut udp_socket = self.udp_socket.borrow_mut();
            udp_socket
                .open(endpoint.get_family())
                .and_then(|()| udp_socket.bind(&endpoint))
                .and_then(|()| udp_socket.get_local_address())
        };
        let local_endpoint = match result {
            Ok(local_endpoint) => local_endpoint,
            Err(code) => {
                self.send_error_to_client(ErrorCode::SocketBindFailure, code);
                return;
            }
        };
        *self.local_endpoint.borrow_mut() = to_open_screen_endpoint(&local_endpoint);
        if self.run_client_callback(|client, socket| client.on_bound(socket)) {
            self.do_read();
        }
    }

    fn set_multicast_outbound_interface(&self, ifindex: u32) {
        let result = self
            .udp_socket
            .borrow_mut()
            .set_multicast_interface(ifindex);
        if let Err(code) = result {
            self.send_error_to_client(ErrorCode::SocketOptionSettingFailure, code);
        }
    }

    fn join_multicast_group(&self, address: &IpAddress, ifindex: u32) {
        let mut udp_socket = self.udp_socket.borrow_mut();
        match udp_socket.set_multicast_interface(ifindex) {
            Ok(()) => {
                // The result of the join is not checked, as in the C++.
                let _ = udp_socket.join_group(&to_net_address(address));
            }
            Err(code) => {
                drop(udp_socket);
                self.send_error_to_client(ErrorCode::SocketOptionSettingFailure, code);
            }
        }
    }

    fn send_message(&self, data: &[u8], dest: &IpEndpoint) {
        if self.send_pending.get() {
            let error = OpenscreenError::new(ErrorCode::Again);
            self.run_client_callback(|client, socket| client.on_send_error(socket, error));
            return;
        }
        let mut buffer = IOBufferWithSize::new(data.len());
        buffer.span_mut().copy_from_slice(data);
        let weak = self.self_weak.clone();
        let result = self.udp_socket.borrow_mut().send_to(
            Rc::new(buffer),
            i32::try_from(data.len()).unwrap_or(i32::MAX),
            &to_net_endpoint(dest),
            Box::new(move |result| {
                if let Some(this) = weak.upgrade() {
                    this.on_send_to_completed(result);
                }
            }),
        );
        let code = Self::send_result_code(result);
        self.send_pending.set(true);
        if code != ERR_IO_PENDING && self.self_weak.strong_count() > 0 {
            self.on_send_to_completed(code);
        }
    }

    fn set_dscp(&self, state: DscpMode) {
        // DSCP marking is best effort. A failure here does not end the session,
        // so the result is only logged in the C++.
        let _ = self
            .udp_socket
            .borrow_mut()
            .set_diff_serv_code_point(state.code_point().into());
    }
}
