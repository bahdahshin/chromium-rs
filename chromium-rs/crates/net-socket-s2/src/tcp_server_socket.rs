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
use net_socket_s1::socket_descriptor::SocketDescriptor;

use crate::server_socket::{AcceptCallback, AcceptedSocket, ServerSocket};
use crate::tcp_client_socket::TcpClientSocket;
use crate::tcp_socket::{AcceptedTcpSocket, TcpAcceptCallback, TcpSocket};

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

    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::net_error_list::{ERR_ADDRESS_INVALID, ERR_ADDRESS_IN_USE, ERR_FAILED};
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s3::network_handle::NetworkHandle;
    use net_base_s4::address_list::AddressList;
    use net_base_s4::io_buffer::IOBuffer;
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
    use net_socket_s1::socket_performance_watcher::SocketPerformanceWatcher;
    use net_socket_s1::socket_tag::SocketTag;

    use super::*;

    /// Records the calls and returns the results that the test sets.
    struct FakeTcpSocket {
        log: Rc<RefCell<Vec<String>>>,
        bind_result: i32,
        pending_callback: Rc<RefCell<Option<TcpAcceptCallback>>>,
    }

    fn ok_or(code: i32) -> Result<(), i32> {
        if code == 0 {
            Ok(())
        } else {
            Err(code)
        }
    }

    impl TcpSocket for FakeTcpSocket {
        fn adopt_unconnected_socket(&mut self, _socket: SocketDescriptor) -> Result<(), i32> {
            self.log.borrow_mut().push("adopt".to_string());
            Ok(())
        }
        fn open(&mut self, _family: net_base_s2::address_family::AddressFamily) -> Result<(), i32> {
            self.log.borrow_mut().push("open".to_string());
            Ok(())
        }
        fn set_ipv6_only(&mut self, ipv6_only: bool) -> Result<(), i32> {
            self.log.borrow_mut().push(format!("ipv6_only={ipv6_only}"));
            Ok(())
        }
        fn set_default_options_for_server(&mut self) -> Result<(), i32> {
            self.log.borrow_mut().push("options".to_string());
            Ok(())
        }
        fn bind(&mut self, _address: &IPEndPoint) -> Result<(), i32> {
            self.log.borrow_mut().push("bind".to_string());
            ok_or(self.bind_result)
        }
        fn listen(&mut self, backlog: i32) -> Result<(), i32> {
            self.log.borrow_mut().push(format!("listen={backlog}"));
            Ok(())
        }
        fn close(&mut self) {
            self.log.borrow_mut().push("close".to_string());
        }
        fn get_local_address(&self) -> Result<IPEndPoint, i32> {
            Ok(IPEndPoint::new(
                IPAddress::from_ipv4(127, 0, 0, 1),
                80,
                None,
            ))
        }
        fn accept(&mut self, callback: TcpAcceptCallback) -> Result<AcceptedTcpSocket, i32> {
            *self.pending_callback.borrow_mut() = Some(callback);
            Err(ERR_IO_PENDING)
        }
        fn detach_from_thread(&mut self) {}
        fn net_log(&self) -> NetLogWithSource<'static> {
            NetLogWithSource::default()
        }
        fn is_valid(&self) -> bool {
            false
        }
        fn set_default_options_for_client(&mut self) {}
        fn bind_to_network(&mut self, _network: NetworkHandle) -> Result<(), i32> {
            Ok(())
        }
        fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
            Err(ERR_FAILED)
        }
        fn connect(&mut self, _endpoint: &IPEndPoint, _callback: CompletionOnceCallback) -> i32 {
            ERR_FAILED
        }
        fn is_connected(&self) -> bool {
            false
        }
        fn is_connected_and_idle(&self) -> bool {
            false
        }
        fn set_keep_alive(&mut self, _enable: bool, _delay: i32) -> bool {
            false
        }
        fn set_no_delay(&mut self, _no_delay: bool) -> bool {
            false
        }
        fn socket_performance_watcher(&mut self) -> Option<&mut dyn SocketPerformanceWatcher> {
            None
        }
        fn start_logging_multiple_connect_attempts(&mut self, _addresses: &AddressList) {}
        fn end_logging_multiple_connect_attempts(&mut self, _result: i32) {}
        fn read(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_FAILED
        }
        fn read_if_ready(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            ERR_FAILED
        }
        fn cancel_read_if_ready(&mut self) -> i32 {
            ERR_FAILED
        }
        fn write(
            &mut self,
            _buf: Rc<dyn IOBuffer>,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
            _traffic_annotation: &NetworkTrafficAnnotationTag,
        ) -> i32 {
            ERR_FAILED
        }
        fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
            ERR_FAILED
        }
        fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
            ERR_FAILED
        }
        fn socket_descriptor_for_testing(&self) -> SocketDescriptor {
            -1
        }
        fn apply_socket_tag(&mut self, _tag: &SocketTag) {}
    }

    type CallLog = Rc<RefCell<Vec<String>>>;
    type PendingAccept = Rc<RefCell<Option<TcpAcceptCallback>>>;

    fn make_server(bind_result: i32) -> (TCPServerSocket, CallLog, PendingAccept) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let pending_callback = Rc::new(RefCell::new(None));
        let socket = FakeTcpSocket {
            log: Rc::clone(&log),
            bind_result,
            pending_callback: Rc::clone(&pending_callback),
        };
        (
            TCPServerSocket::new(Box::new(socket)),
            log,
            pending_callback,
        )
    }

    fn v4_endpoint() -> IPEndPoint {
        IPEndPoint::new(IPAddress::from_ipv4(127, 0, 0, 1), 8080, None)
    }

    #[test]
    fn listen_opens_sets_options_binds_then_listens() {
        let (mut server, log, _) = make_server(0);
        assert_eq!(server.listen(&v4_endpoint(), 5, None), Ok(()));
        assert_eq!(*log.borrow(), ["open", "options", "bind", "listen=5"]);
    }

    #[test]
    fn listen_sets_ipv6_only_before_the_options() {
        let (mut server, log, _) = make_server(0);
        let any = IPEndPoint::new(IPAddress::ipv6_all_zeros(), 8080, None);
        assert_eq!(server.listen(&any, 1, Some(true)), Ok(()));
        assert_eq!(
            *log.borrow(),
            ["open", "ipv6_only=true", "options", "bind", "listen=1"]
        );
    }

    #[test]
    fn listen_closes_the_socket_when_bind_fails() {
        let (mut server, log, _) = make_server(ERR_ADDRESS_IN_USE);
        assert_eq!(
            server.listen(&v4_endpoint(), 5, None),
            Err(ERR_ADDRESS_IN_USE)
        );
        assert_eq!(*log.borrow(), ["open", "options", "bind", "close"]);
    }

    #[test]
    fn listen_with_address_and_port_rejects_a_bad_literal() {
        let (mut server, log, _) = make_server(0);
        assert_eq!(
            server.listen_with_address_and_port("not-an-ip", 80, 5),
            Err(ERR_ADDRESS_INVALID)
        );
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn accept_pending_clears_the_flag_when_the_callback_runs() {
        let (mut server, _log, pending_callback) = make_server(0);
        let results = Rc::new(RefCell::new(Vec::new()));

        let seen = Rc::clone(&results);
        assert_eq!(
            server
                .accept(Box::new(move |result| {
                    seen.borrow_mut().push(result.err());
                }))
                .err(),
            Some(ERR_IO_PENDING)
        );
        assert!(server.pending_accept.get());

        let callback = pending_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(Err(ERR_FAILED));
        }
        assert_eq!(*results.borrow(), [Some(ERR_FAILED)]);
        assert!(!server.pending_accept.get());

        // A new accept is allowed again, and it waits as before.
        assert_eq!(server.accept(Box::new(|_| {})).err(), Some(ERR_IO_PENDING));
    }
}
