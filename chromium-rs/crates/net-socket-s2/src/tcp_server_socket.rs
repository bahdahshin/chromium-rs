// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/tcp_server_socket.{h,cc}`, for Linux.
//!
//! The C++ class keeps the accepted socket and address in members while an
//! accept is pending. Here they are passed through the completion callback,
//! so the object does not need them. The "pending accept" flag is shared with
//! the callback, as the C++ `Unretained(this)` callback sets it on the object.
//!
//! The C++ `TCPServerSocket` wraps each accepted connection in a
//! `TCPClientSocket`, which this module does with
//! [`TcpClientSocket::from_connected_socket`].

use std::cell::Cell;
use std::rc::Rc;

use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_source::NetLogSource;
use net_socket_s1::socket_descriptor::SocketDescriptor;

use crate::server_socket::{AcceptCallback, AcceptedSocket, ServerSocket};
use crate::tcp_client_socket::TcpClientSocket;
use crate::tcp_socket::{AcceptedTcpSocket, TcpAcceptCallback, TcpSocket, TcpSocketFactory};

/// A listening TCP socket.
pub struct TCPServerSocket {
    socket: Box<dyn TcpSocket>,
    /// True while an accept waits for a connection. The completion callback
    /// clears it.
    pending_accept: Rc<Cell<bool>>,
    adopted_opened_socket: bool,
}

impl TCPServerSocket {
    /// Wraps `socket`, which has not been opened.
    pub fn new(socket: Box<dyn TcpSocket>) -> Self {
        TCPServerSocket {
            socket,
            pending_accept: Rc::new(Cell::new(false)),
            adopted_opened_socket: false,
        }
    }

    /// `TCPServerSocket(net_log, source)`: the socket is made by `factory`
    /// with no socket performance watcher.
    pub fn with_socket_factory(
        factory: &dyn TcpSocketFactory,
        net_log: Option<&NetLog>,
        source: &NetLogSource,
    ) -> Self {
        Self::new(factory.create(None, net_log, source))
    }

    /// Takes ownership of `socket`, which has been opened, but may or may not
    /// be bound or listening. The socket may have connections waiting to be
    /// accepted, but must not be connected.
    pub fn adopt_socket(&mut self, socket: SocketDescriptor) -> Result<(), i32> {
        self.adopted_opened_socket = true;
        self.socket.adopt_unconnected_socket(socket)
    }

    /// Detaches from the current thread, so the socket can move to another
    /// thread. Call only when the old thread no longer uses the object.
    pub fn detach_from_thread(&mut self) {
        self.socket.detach_from_thread();
    }

    /// Closes the socket if `result` is an error, and returns `result`. The
    /// C++ does this after each step of `Listen`, but not after the open.
    fn close_on_error(&mut self, result: Result<(), i32>) -> Result<(), i32> {
        if result.is_err() {
            self.socket.close();
        }
        result
    }
}

/// Wraps an accepted connection in a `TCPClientSocket`, or passes the error.
fn convert_accepted(result: Result<AcceptedTcpSocket, i32>) -> Result<AcceptedSocket, i32> {
    let accepted = result?;
    let socket =
        TcpClientSocket::from_connected_socket(accepted.socket, accepted.peer_address.clone());
    Ok(AcceptedSocket {
        socket: Box::new(socket),
        peer_address: accepted.peer_address,
    })
}

impl ServerSocket for TCPServerSocket {
    fn listen(
        &mut self,
        address: &IPEndPoint,
        backlog: i32,
        ipv6_only: Option<bool>,
    ) -> Result<(), i32> {
        if !self.adopted_opened_socket {
            // The C++ returns the error here without closing the socket.
            self.socket.open(address.get_family())?;
        }
        if let Some(ipv6_only) = ipv6_only {
            // CHECK_EQ: a panic on mismatch, as the C++ crashes.
            assert_eq!(
                address.address(),
                &IPAddress::ipv6_all_zeros(),
                "CHECK_EQ(address.address(), IPv6AllZeros()) failed"
            );
            let result = self.socket.set_ipv6_only(ipv6_only);
            self.close_on_error(result)?;
        }
        let result = self.socket.set_default_options_for_server();
        self.close_on_error(result)?;
        let result = self.socket.bind(address);
        self.close_on_error(result)?;
        let result = self.socket.listen(backlog);
        self.close_on_error(result)?;
        Ok(())
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        self.socket.get_local_address()
    }

    fn accept(&mut self, callback: AcceptCallback) -> Result<AcceptedSocket, i32> {
        if self.pending_accept.get() {
            // NOTREACHED in the C++. It is fatal in Chromium builds.
            panic!("NOTREACHED: Accept called while another Accept is pending");
        }
        let pending = Rc::clone(&self.pending_accept);
        let accept_callback: TcpAcceptCallback = Box::new(move |result| {
            let converted = convert_accepted(result);
            // The C++ OnAcceptCompleted clears the flag before it runs the
            // forwarded callback.
            pending.set(false);
            callback(converted);
        });
        match self.socket.accept(accept_callback) {
            Err(ERR_IO_PENDING) => {
                self.pending_accept.set(true);
                Err(ERR_IO_PENDING)
            }
            result => convert_accepted(result),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use net_base_s2::net_error_list::{
        ERR_ADDRESS_INVALID, ERR_ADDRESS_IN_USE, ERR_CONNECTION_REFUSED, ERR_FAILED, OK,
    };
    use net_base_s3::network_handle::INVALID_NETWORK_HANDLE;
    use net_base_s4::address_list::AddressList;
    use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, StringIOBuffer};
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
    };
    use net_socket_s1::socket::Socket;
    use net_socket_s1::stream_socket::StreamSocket;

    use super::*;
    use crate::fake_tcp_socket::{
        accepted_socket, boxed, complete_accept, connect_pair, ipv4, new_state, SharedState,
    };

    fn annotation() -> &'static NetworkTrafficAnnotationTag {
        Box::leak(Box::new(define_network_traffic_annotation(
            StringLiteralToHash::new("socket_test"),
            "",
        )))
    }

    /// A server socket over a scripted fake, with the state the test checks.
    fn make_server(bind_result: i32) -> (TCPServerSocket, SharedState) {
        let state = new_state();
        state.borrow_mut().bind_result = bind_result;
        (TCPServerSocket::new(boxed(&state)), state)
    }

    /// A client socket that connects to `server`, over a scripted fake.
    fn client_to(server: &IPEndPoint) -> (TcpClientSocket, SharedState) {
        let state = new_state();
        let socket = TcpClientSocket::from_socket_for_network(
            boxed(&state),
            AddressList::from_endpoint(server.clone()),
            INVALID_NETWORK_HANDLE,
        );
        (socket, state)
    }

    /// The result of an accept callback, recorded in the returned cell.
    type Recorded = Rc<RefCell<Option<Result<AcceptedSocket, i32>>>>;

    fn recording_accept() -> (AcceptCallback, Recorded) {
        let cell: Recorded = Rc::new(RefCell::new(None));
        let seen = Rc::clone(&cell);
        (
            Box::new(move |result| *seen.borrow_mut() = Some(result)),
            cell,
        )
    }

    fn take_accepted(cell: &Recorded) -> AcceptedSocket {
        cell.borrow_mut()
            .take()
            .expect("the accept callback ran")
            .expect("the accept succeeded")
    }

    /// The local address of a server listening on the IPv4 loopback.
    fn listen_on_loopback(server: &mut TCPServerSocket) -> IPEndPoint {
        assert_eq!(server.listen(&ipv4(1, 4321), 5, None), Ok(()));
        server.get_local_address().expect("the socket is listening")
    }

    #[test]
    fn listen_opens_sets_options_binds_then_listens() {
        let (mut server, state) = make_server(0);
        assert_eq!(server.listen(&ipv4(1, 8080), 5, None), Ok(()));
        assert_eq!(
            state.borrow().log,
            ["open", "options", "bind 8080", "listen=5"]
        );
    }

    #[test]
    fn listen_sets_ipv6_only_before_the_options() {
        let (mut server, state) = make_server(0);
        let any = IPEndPoint::new(IPAddress::ipv6_all_zeros(), 8080, None);
        assert_eq!(server.listen(&any, 1, Some(true)), Ok(()));
        assert_eq!(
            state.borrow().log,
            ["open", "ipv6_only=true", "options", "bind 8080", "listen=1"]
        );
    }

    #[test]
    fn listen_closes_the_socket_when_bind_fails() {
        let (mut server, state) = make_server(ERR_ADDRESS_IN_USE);
        assert_eq!(
            server.listen(&ipv4(1, 8080), 5, None),
            Err(ERR_ADDRESS_IN_USE)
        );
        assert_eq!(
            state.borrow().log,
            ["open", "options", "bind 8080", "close"]
        );
    }

    #[test]
    fn listen_with_address_and_port_rejects_a_bad_literal() {
        let (mut server, state) = make_server(0);
        assert_eq!(
            server.listen_with_address_and_port("not-an-ip", 80, 5),
            Err(ERR_ADDRESS_INVALID)
        );
        assert!(state.borrow().log.is_empty());
    }

    #[test]
    fn accept_pending_clears_the_flag_when_the_callback_runs() {
        let (mut server, server_state) = make_server(0);
        assert_eq!(server.listen(&ipv4(1, 8080), 5, None), Ok(()));

        let (callback, seen) = recording_accept();
        assert_eq!(server.accept(callback).err(), Some(ERR_IO_PENDING));
        assert!(server.pending_accept.get());

        complete_accept(&server_state, Err(ERR_FAILED));
        assert!(matches!(seen.borrow_mut().take(), Some(Err(ERR_FAILED))));
        assert!(!server.pending_accept.get());

        // A new accept is allowed again, and it waits as before.
        let (callback, _) = recording_accept();
        assert_eq!(server.accept(callback).err(), Some(ERR_IO_PENDING));
    }

    // The tests below are ports of the C++ tests of tcp_server_socket_unittest.cc.
    // The C++ tests use real loopback sockets. Here the kernel's answers are
    // scripted: the test gives the server the accepted sockets, and it completes
    // the pending accepts. The client side is a scripted client socket.

    #[test]
    fn accept() {
        let (mut server, server_state) = make_server(0);
        let local = listen_on_loopback(&mut server);

        let (mut connecting_socket, connecting_state) = client_to(&local);
        connecting_state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(connecting_socket.connect(Box::new(|_| {})), OK);
        assert_eq!(
            connecting_state.borrow().connected_to,
            std::slice::from_ref(&local)
        );

        // The connection is waiting, so the accept returns at once.
        let (peer, _peer_state) = accepted_socket(ipv4(1, 40000));
        server_state.borrow_mut().accept_results.push_back(Ok(peer));
        let (callback, seen) = recording_accept();
        let accepted = server.accept(callback).expect("the accept returns at once");
        assert!(seen.borrow().is_none());

        // |peer_address| should be correctly populated.
        assert_eq!(accepted.peer_address.address(), local.address());

        // Both sockets should be on the loopback network interface.
        assert_eq!(
            accepted.socket.get_peer_address().map(|a| *a.address()),
            Ok(*local.address())
        );
    }

    // Test Accept() callback.
    #[test]
    fn accept_async() {
        let (mut server, server_state) = make_server(0);
        let local = listen_on_loopback(&mut server);

        let (callback, seen) = recording_accept();
        assert_eq!(server.accept(callback).err(), Some(ERR_IO_PENDING));

        let (mut connecting_socket, connecting_state) = client_to(&local);
        connecting_state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(connecting_socket.connect(Box::new(|_| {})), OK);

        // The connection arrives, and the test completes the accept.
        let (peer, _peer_state) = accepted_socket(ipv4(1, 40000));
        complete_accept(&server_state, Ok(peer));

        let accepted = take_accepted(&seen);
        // |peer_address| should be correctly populated.
        assert_eq!(accepted.peer_address.address(), local.address());
        // Both sockets should be on the loopback network interface.
        assert_eq!(
            accepted.socket.get_peer_address().map(|a| *a.address()),
            Ok(*local.address())
        );
    }

    // Test Accept() when client disconnects right after trying to connect.
    #[test]
    fn accept_client_disconnect_after_connect() {
        let (mut server, server_state) = make_server(0);
        let local = listen_on_loopback(&mut server);

        let (mut connecting_socket, connecting_state) = client_to(&local);
        connecting_state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(connecting_socket.connect(Box::new(|_| {})), OK);

        let (peer, _peer_state) = accepted_socket(ipv4(1, 40000));
        server_state.borrow_mut().accept_results.push_back(Ok(peer));
        let (callback, _seen) = recording_accept();
        let accepted = server.accept(callback).expect("the accept returns at once");
        connecting_socket.disconnect();
        assert!(!connecting_socket.is_connected());

        // The accepted connection is still returned, with its peer address.
        assert_eq!(accepted.peer_address.address(), local.address());
        assert!(accepted.socket.is_connected());
    }

    // Accept two connections simultaneously.
    #[test]
    fn accept2_connections() {
        let (mut server, server_state) = make_server(0);
        let local = listen_on_loopback(&mut server);

        let (callback, seen) = recording_accept();
        assert_eq!(server.accept(callback).err(), Some(ERR_IO_PENDING));

        let (mut connecting_socket, connecting_state) = client_to(&local);
        connecting_state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(connecting_socket.connect(Box::new(|_| {})), OK);

        let (mut connecting_socket2, connecting_state2) = client_to(&local);
        connecting_state2.borrow_mut().connect_results.push_back(OK);
        assert_eq!(connecting_socket2.connect(Box::new(|_| {})), OK);

        // The first connection is accepted through the pending callback.
        let (peer, _peer_state) = accepted_socket(ipv4(1, 40001));
        complete_accept(&server_state, Ok(peer));
        let accepted = take_accepted(&seen);

        let (peer2, _peer_state2) = accepted_socket(ipv4(1, 40002));
        server_state
            .borrow_mut()
            .accept_results
            .push_back(Ok(peer2));
        let (callback2, _seen2) = recording_accept();
        let accepted2 = server
            .accept(callback2)
            .expect("the second accept returns at once");

        assert!(accepted.socket.is_connected());
        assert!(accepted2.socket.is_connected());
        // The two accepted sockets are different connections.
        assert_ne!(accepted.peer_address.port(), accepted2.peer_address.port());

        assert_eq!(accepted.peer_address.address(), local.address());
        assert_eq!(
            accepted.socket.get_peer_address().map(|a| *a.address()),
            Ok(*local.address())
        );
        assert_eq!(accepted2.peer_address.address(), local.address());
        assert_eq!(
            accepted2.socket.get_peer_address().map(|a| *a.address()),
            Ok(*local.address())
        );
    }

    #[test]
    fn accept_ipv6() {
        let (mut server, server_state) = make_server(0);
        let local_request = IPEndPoint::new(IPAddress::ipv6_localhost(), 4321, None);
        assert_eq!(server.listen(&local_request, 5, None), Ok(()));
        let local = server.get_local_address().expect("the socket is listening");

        let (mut connecting_socket, connecting_state) = client_to(&local);
        connecting_state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(connecting_socket.connect(Box::new(|_| {})), OK);

        let peer_address = IPEndPoint::new(IPAddress::ipv6_localhost(), 40000, None);
        let (peer, _peer_state) = accepted_socket(peer_address);
        server_state.borrow_mut().accept_results.push_back(Ok(peer));
        let (callback, _seen) = recording_accept();
        let accepted = server.accept(callback).expect("the accept returns at once");

        // |peer_address| should be correctly populated.
        assert_eq!(accepted.peer_address.address(), local.address());

        // Both sockets should be on the loopback network interface.
        assert_eq!(
            accepted.socket.get_peer_address().map(|a| *a.address()),
            Ok(*local.address())
        );
    }

    /// Connects a client to `dest` and, if the connect should succeed, accepts
    /// it. The C++ test checks the peer address, which the scripted peer gives
    /// as `dest` itself, so its IPv4-mapped branch is not reached here.
    fn attempt_to_connect(
        server: &mut TCPServerSocket,
        server_state: &SharedState,
        port: u16,
        dest: IPAddress,
        should_succeed: bool,
    ) {
        let (mut connecting_socket, connecting_state) =
            client_to(&IPEndPoint::new(dest, port, None));
        if !should_succeed {
            connecting_state
                .borrow_mut()
                .connect_results
                .push_back(ERR_CONNECTION_REFUSED);
            assert_eq!(
                connecting_socket.connect(Box::new(|_| {})),
                ERR_CONNECTION_REFUSED
            );
            return;
        }

        connecting_state.borrow_mut().connect_results.push_back(OK);
        let (peer, _peer_state) = accepted_socket(IPEndPoint::new(dest, 40000, None));
        server_state.borrow_mut().accept_results.push_back(Ok(peer));
        assert_eq!(connecting_socket.connect(Box::new(|_| {})), OK);

        let (callback, _seen) = recording_accept();
        let accepted = server.accept(callback).expect("the accept returns at once");
        // |peer_address| should be correctly populated.
        assert_eq!(accepted.peer_address.address(), &dest);
        assert_eq!(
            accepted.socket.get_peer_address().map(|a| *a.address()),
            Ok(dest)
        );
    }

    fn check_accept_ipv6_only(ipv6_only: bool) {
        let (mut server, server_state) = make_server(0);
        let any = IPEndPoint::new(IPAddress::ipv6_all_zeros(), 4321, None);
        assert_eq!(server.listen(&any, 5, Some(ipv6_only)), Ok(()));
        assert!(server_state
            .borrow()
            .log
            .contains(&format!("ipv6_only={ipv6_only}")));
        let local = server.get_local_address().expect("the socket is listening");
        assert!(local.address().is_ipv6());

        // 127.0.0.1 succeeds when |ipv6_only| is false and vice versa.
        attempt_to_connect(
            &mut server,
            &server_state,
            local.port(),
            IPAddress::ipv4_localhost(),
            !ipv6_only,
        );

        // ::1 succeeds regardless of |ipv6_only|.
        attempt_to_connect(
            &mut server,
            &server_state,
            local.port(),
            IPAddress::ipv6_localhost(),
            true,
        );
    }

    #[test]
    fn accept_ipv6_only_false() {
        check_accept_ipv6_only(false);
    }

    #[test]
    fn accept_ipv6_only_true() {
        check_accept_ipv6_only(true);
    }

    #[test]
    fn accept_io() {
        let (mut server, server_state) = make_server(0);
        let local = listen_on_loopback(&mut server);

        let (mut connecting_socket, connecting_state) = client_to(&local);
        connecting_state.borrow_mut().connect_results.push_back(OK);
        assert_eq!(connecting_socket.connect(Box::new(|_| {})), OK);

        // The accepted socket is paired with the client, so that the bytes
        // written on one side arrive on the other.
        let (peer, accepted_state) = accepted_socket(ipv4(1, 40000));
        connect_pair(&connecting_state, &accepted_state);
        server_state.borrow_mut().accept_results.push_back(Ok(peer));
        let (callback, _seen) = recording_accept();
        let mut accepted = server.accept(callback).expect("the accept returns at once");

        // |peer_address| should be correctly populated.
        assert_eq!(accepted.peer_address.address(), local.address());
        // Both sockets should be on the loopback network interface.
        assert_eq!(
            accepted.socket.get_peer_address().map(|a| *a.address()),
            Ok(*local.address())
        );

        let message = b"test message";
        let write_buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(message.to_vec()));
        let written = accepted.socket.write(
            Rc::clone(&write_buffer),
            i32::try_from(message.len()).unwrap_or(i32::MAX),
            Box::new(|_| {}),
            annotation(),
        );
        assert_eq!(written, i32::try_from(message.len()).unwrap_or(i32::MAX));

        let read_buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(message.len()));
        let read = connecting_socket.read(
            Rc::clone(&read_buffer),
            i32::try_from(message.len()).unwrap_or(i32::MAX),
            Box::new(|_| {}),
        );
        assert_eq!(read, i32::try_from(message.len()).unwrap_or(i32::MAX));
        // The bytes must be the ones that were written, not only the count.
        assert_eq!(read_buffer.first(message.len()), &message[..]);
    }
}
