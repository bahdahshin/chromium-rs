// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/wifi_lan_server_socket.{h,cc}`.
//!
//! The `network::mojom::TCPServerSocket` and `sharing::mojom::FirewallHole`
//! remotes are the [`TcpServerSocketRemote`] and [`FirewallHoleRemote`] traits.
//! Dropping a remote destroys it, as `reset()` does in C++.
//!
//! `Accept()` makes one call to the TCP server socket, and takes its result in
//! the same call. The mojo call is asynchronous in C++, and the `WaitableEvent`
//! waits for its callback. Here the trait returns the result, so the C++
//! `DoAccept` and `OnAccepted` steps run in order on the calling thread.
//!
//! The C++ `Accept()` calls from several threads, and `Close()` that cancels
//! them, are not ported: the socket holds single-thread types (`Rc`), so the
//! calls cannot be made from other threads. With one caller, a pending accept
//! cannot be cancelled either, because `Accept()` returns before `Close()` can
//! run.
//!
//! `LOG` and `VLOG` are not ported.

use std::cell::RefCell;
use std::rc::Rc;

use chrome_services_s1::sharing::nearby::platform::Exception;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
use net_base_s2::ip_endpoint::IPEndPoint;

use super::wifi_lan_socket::{ConnectedSocketParameters, TcpConnectedSocketRemote, WifiLanSocket};

/// `net::OK`.
pub const NET_OK: i32 = 0;

/// The `TCPConnectedSocket` and streams of an accepted connection.
pub struct AcceptedConnection {
    /// `connected_socket`.
    pub connected_socket: Box<dyn TcpConnectedSocketRemote>,
    /// `receive_stream`.
    pub receive_stream: DataPipeConsumer,
    /// `send_stream`.
    pub send_stream: DataPipeProducer,
}

/// The result of `TCPServerSocket::Accept()`, as its callback gets it.
pub struct AcceptResult {
    /// `net_error`.
    pub net_error: i32,
    /// `remote_addr`, which is set when the connection was accepted.
    pub remote_addr: Option<IPEndPoint>,
    /// The connection, which is set when the connection was accepted.
    pub connection: Option<AcceptedConnection>,
}

/// `network::mojom::TCPServerSocket`: the calls that this class makes.
pub trait TcpServerSocketRemote {
    /// `Accept(NullRemote(), callback)`: waits for one connection.
    fn accept(&self) -> AcceptResult;
}

/// `sharing::mojom::FirewallHole`. The class binds it and resets it.
pub trait FirewallHoleRemote {}

/// `WifiLanServerSocket::ServerSocketParameters`.
pub struct ServerSocketParameters {
    /// `local_end_point`.
    pub local_end_point: IPEndPoint,
    /// `tcp_server_socket`.
    pub tcp_server_socket: Box<dyn TcpServerSocketRemote>,
    /// `firewall_hole`.
    pub firewall_hole: Box<dyn FirewallHoleRemote>,
}

/// `nearby::chrome::WifiLanServerSocket`.
pub struct WifiLanServerSocket {
    /// `local_end_point_`.
    local_end_point: IPEndPoint,
    /// `tcp_server_socket_`. `None` once the socket is closed. The remote is
    /// cloned out of the cell before a call, so no borrow is held during it.
    tcp_server_socket: RefCell<Option<Rc<dyn TcpServerSocketRemote>>>,
    /// `firewall_hole_`. `None` once the socket is closed.
    firewall_hole: RefCell<Option<Box<dyn FirewallHoleRemote>>>,
    /// The queue of the accepted sockets.
    task_queue: TaskQueue,
    /// The histograms of the accepted sockets.
    histograms: Histograms,
}

impl WifiLanServerSocket {
    /// `WifiLanServerSocket(server_socket_parameters)`.
    pub fn new(
        server_socket_parameters: ServerSocketParameters,
        task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self {
            local_end_point: server_socket_parameters.local_end_point,
            tcp_server_socket: RefCell::new(Some(Rc::from(
                server_socket_parameters.tcp_server_socket,
            ))),
            firewall_hole: RefCell::new(Some(server_socket_parameters.firewall_hole)),
            task_queue,
            histograms,
        }
    }

    /// `GetIPAddress()`: the bytes of the local address. The bytes are binary
    /// (4 for IPv4, 16 for IPv6), and are not text.
    pub fn get_ip_address(&self) -> Vec<u8> {
        self.local_end_point.address().bytes().span().to_vec()
    }

    /// `GetPort()`.
    pub fn get_port(&self) -> u16 {
        self.local_end_point.port()
    }

    /// `Accept()`. Returns the next accepted connection, or `None` when the
    /// socket is closed or the accept fails.
    pub fn accept(&self) -> Option<Box<WifiLanSocket>> {
        // DoAccept(): the call is not made once the socket is closed.
        if self.is_closed() {
            return None;
        }
        let remote = self.tcp_server_socket.borrow().clone();
        let remote = remote?;
        let result = remote.accept();
        // OnAccepted(): the result is recorded, and a connection is kept only
        // when the accept succeeded.
        self.histograms.record(
            "Nearby.Connections.WifiLan.Socket.AcceptResult",
            -i64::from(result.net_error),
        );
        if result.net_error != NET_OK {
            return None;
        }
        let connection = result.connection?;
        let parameters = ConnectedSocketParameters {
            tcp_connected_socket: connection.connected_socket,
            receive_stream: connection.receive_stream,
            send_stream: connection.send_stream,
        };
        Some(Box::new(WifiLanSocket::new(
            parameters,
            self.task_queue.clone(),
            self.histograms.clone(),
        )))
    }

    /// `Close()`: closes the TCP server socket and the firewall hole.
    pub fn close(&self) -> Exception {
        self.do_close();
        Exception::Success
    }

    /// `DoClose()`. Resets the remotes, once, outside any borrow.
    fn do_close(&self) {
        if self.is_closed() {
            return;
        }
        let tcp = self.tcp_server_socket.borrow_mut().take();
        drop(tcp);
        let hole = self.firewall_hole.borrow_mut().take();
        drop(hole);
    }

    /// `IsClosed()`: whether the TCP server socket is no longer bound.
    fn is_closed(&self) -> bool {
        let tcp_closed = self.tcp_server_socket.borrow().is_none();
        debug_assert_eq!(
            tcp_closed,
            self.firewall_hole.borrow().is_none(),
            "The TCP server socket and the firewall hole are closed together"
        );
        tcp_closed
    }

    /// `OnTcpServerSocketDisconnected()`: closes this socket.
    pub fn on_tcp_server_socket_disconnected(&self) {
        self.close();
    }

    /// `OnFirewallHoleDisconnected()`: closes this socket.
    pub fn on_firewall_hole_disconnected(&self) {
        self.close();
    }
}

impl Drop for WifiLanServerSocket {
    /// `~WifiLanServerSocket()`.
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::data_pipe;
    use net_base_s1::ip_address::IPAddress;
    use std::cell::Cell;

    const EXPECTED_LOCAL_PORT: u16 = 44444;

    /// `FakeTcpServerSocket`: returns the result that the test sets, and
    /// records the accept calls and the destruction.
    struct FakeTcpServerSocket {
        result: RefCell<Option<AcceptResult>>,
        accept_calls: Cell<usize>,
    }

    impl TcpServerSocketRemote for FakeTcpServerSocket {
        fn accept(&self) -> AcceptResult {
            self.accept_calls.set(self.accept_calls.get() + 1);
            self.result.borrow_mut().take().unwrap_or(AcceptResult {
                net_error: -1,
                remote_addr: None,
                connection: None,
            })
        }
    }

    /// The `TCPConnectedSocket` of an accepted connection. It keeps the other
    /// ends of the data pipes alive, as the C++ fake does.
    struct FakeConnectedSocket {
        _pipes: (DataPipeProducer, DataPipeConsumer),
    }

    impl TcpConnectedSocketRemote for FakeConnectedSocket {}

    struct FakeFirewallHole;

    impl FirewallHoleRemote for FakeFirewallHole {}

    fn local_address() -> IPEndPoint {
        IPEndPoint::new(
            IPAddress::from_ipv4(192, 168, 86, 75),
            EXPECTED_LOCAL_PORT,
            None,
        )
    }

    fn remote_address() -> IPEndPoint {
        IPEndPoint::new(IPAddress::from_ipv4(192, 168, 86, 62), 33333, None)
    }

    fn connection() -> AcceptedConnection {
        let (receive_producer, receive_consumer) = data_pipe(64);
        let (send_producer, send_consumer) = data_pipe(64);
        AcceptedConnection {
            connected_socket: Box::new(FakeConnectedSocket {
                _pipes: (receive_producer, send_consumer),
            }),
            receive_stream: receive_consumer,
            send_stream: send_producer,
        }
    }

    /// A server socket with a fake TCP server socket. `result` is what the
    /// next accept returns. The returned flags are the fake's accept count and
    /// whether it was destroyed.
    fn server_socket(
        result: Option<AcceptResult>,
    ) -> (WifiLanServerSocket, Rc<FakeTcpServerSocket>, Rc<Cell<bool>>) {
        let destroyed = Rc::new(Cell::new(false));
        let fake = Rc::new(FakeTcpServerSocket {
            result: RefCell::new(result),
            accept_calls: Cell::new(0),
        });
        let socket = WifiLanServerSocket::new(
            ServerSocketParameters {
                local_end_point: local_address(),
                tcp_server_socket: Box::new(SharedFake {
                    fake: Rc::clone(&fake),
                    destroyed: Rc::clone(&destroyed),
                }),
                firewall_hole: Box::new(FakeFirewallHole),
            },
            TaskQueue::default(),
            Histograms::default(),
        );
        (socket, fake, destroyed)
    }

    /// The socket's remote. The test keeps a handle on the fake, and the
    /// remote records when it is destroyed.
    struct SharedFake {
        fake: Rc<FakeTcpServerSocket>,
        destroyed: Rc<Cell<bool>>,
    }

    impl TcpServerSocketRemote for SharedFake {
        fn accept(&self) -> AcceptResult {
            self.fake.accept()
        }
    }

    impl Drop for SharedFake {
        fn drop(&mut self) {
            self.destroyed.set(true);
        }
    }

    #[test]
    fn get_address_and_port() {
        let (socket, _fake, _destroyed) = server_socket(None);
        assert_eq!(socket.get_ip_address(), b"\xC0\xA8\x56\x4B".to_vec());
        assert_eq!(socket.get_port(), EXPECTED_LOCAL_PORT);
    }

    #[test]
    fn accept_success() {
        let (socket, fake, _destroyed) = server_socket(Some(AcceptResult {
            net_error: NET_OK,
            remote_addr: Some(remote_address()),
            connection: Some(connection()),
        }));
        assert!(socket.accept().is_some());
        assert_eq!(fake.accept_calls.get(), 1);
        assert!(!socket.is_closed());
    }

    #[test]
    fn accept_failure() {
        let (socket, fake, _destroyed) = server_socket(Some(AcceptResult {
            net_error: -1,
            remote_addr: None,
            connection: None,
        }));
        assert!(socket.accept().is_none());
        assert_eq!(fake.accept_calls.get(), 1);
    }

    #[test]
    fn accept_after_close() {
        let (socket, fake, _destroyed) = server_socket(None);
        assert_eq!(socket.close(), Exception::Success);
        // A closed socket does not call the TCP server socket.
        assert!(socket.accept().is_none());
        assert_eq!(fake.accept_calls.get(), 0);
    }

    #[test]
    fn close_resets_the_tcp_server_socket() {
        let (socket, _fake, destroyed) = server_socket(None);
        assert_eq!(socket.close(), Exception::Success);
        assert!(destroyed.get());
        assert!(socket.is_closed());
        // A second close does nothing.
        assert_eq!(socket.close(), Exception::Success);
    }

    #[test]
    fn destroy_closes_the_socket() {
        let (socket, _fake, destroyed) = server_socket(None);
        drop(socket);
        assert!(destroyed.get());
    }

    #[test]
    fn disconnect_of_the_tcp_server_socket_closes_the_socket() {
        let (socket, _fake, destroyed) = server_socket(None);
        socket.on_tcp_server_socket_disconnected();
        assert!(destroyed.get());
        assert!(socket.is_closed());
    }
}
