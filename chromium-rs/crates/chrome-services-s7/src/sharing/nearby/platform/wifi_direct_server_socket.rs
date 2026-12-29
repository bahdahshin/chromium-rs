// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/wifi_direct_server_socket.{h,cc}`.
//!
//! Differences from the C++:
//! - The C++ runs the accept on a task runner and waits for it. Here the
//!   [`TcpServerSocketRemote`] trait returns the final accept result, as the
//!   callback would give it, and the accept runs on the calling thread.
//! - The firewall hole disconnect is a call to
//!   [`WifiDirectServerSocket::on_firewall_hole_disconnect`], which the mojo
//!   layer makes. There is no weak pointer: the call after `close` does nothing,
//!   because the socket is already closed.
//! - `Close()` returns `true` where C++ returns `kSuccess`, and `false` where it
//!   returns `kFailed`. The `Exception` enum of `chrome-services-s1` has no
//!   `kFailed`.
//! - The platform handle is not kept. The TCP server socket owns the
//!   descriptor, as in C++ after `handle_.release()`.
//! - `CHECK` is an `assert!`. `LOG` and `VLOG` are not ported.

use std::cell::RefCell;
use std::rc::Rc;

use chrome_services_s3::sharing::nearby::platform::wifi_direct_socket::{
    StreamSocket, WifiDirectSocket,
};
use chromium_base::metrics::Histograms;
use net_base_s2::ip_endpoint::IPEndPoint;

/// `WifiDirectServerSocketError`. Persisted to logs: do not renumber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WifiDirectServerSocketError {
    SocketClosed = 0,
    FirewallHoleDisconnected = 1,
    SocketFailure = 2,
}

/// `Nearby.Connections.WifiDirect.ServerSocket.Accept.Result`.
const ACCEPT_RESULT_HISTOGRAM: &str = "Nearby.Connections.WifiDirect.ServerSocket.Accept.Result";
/// `Nearby.Connections.WifiDirect.ServerSocket.Accept.Error`.
const ACCEPT_ERROR_HISTOGRAM: &str = "Nearby.Connections.WifiDirect.ServerSocket.Accept.Error";

/// `net::TCPServerSocket`: the calls that the socket makes.
pub trait TcpServerSocketRemote {
    /// `GetLocalAddress`.
    fn get_local_address(&self) -> IPEndPoint;

    /// `Accept(&socket, callback, &address)`: the final result. `Ok` holds the
    /// accepted stream and the peer address. `Err` holds the net error.
    fn accept(&self) -> Result<(Rc<RefCell<dyn StreamSocket>>, IPEndPoint), i32>;
}

/// `sharing::mojom::FirewallHole`. The socket holds it and resets it.
pub trait FirewallHoleRemote {}

/// `nearby::chrome::WifiDirectServerSocket`.
pub struct WifiDirectServerSocket {
    /// `firewall_hole_`. `None` once the socket is closed.
    firewall_hole: Option<Box<dyn FirewallHoleRemote>>,
    /// `tcp_server_socket_`. `None` once the socket is closed.
    tcp_server_socket: Option<Box<dyn TcpServerSocketRemote>>,
    /// `is_firewall_hole_disconnected_`.
    is_firewall_hole_disconnected: bool,
    /// The histograms of the accepted sockets.
    histograms: Histograms,
}

impl WifiDirectServerSocket {
    /// `WifiDirectServerSocket(task_runner, handle, firewall_hole, tcp_server_socket)`.
    pub fn new(
        firewall_hole: Option<Box<dyn FirewallHoleRemote>>,
        tcp_server_socket: Option<Box<dyn TcpServerSocketRemote>>,
        histograms: Histograms,
    ) -> Self {
        Self {
            firewall_hole,
            tcp_server_socket,
            is_firewall_hole_disconnected: false,
            histograms,
        }
    }

    /// `GetIPAddress()`: the text form of the local address.
    ///
    /// # Panics
    ///
    /// Panics if the socket is closed (`CHECK(tcp_server_socket_)`).
    pub fn get_ip_address(&self) -> String {
        let tcp = self
            .tcp_server_socket
            .as_ref()
            .expect("GetIPAddress on a closed socket");
        tcp.get_local_address().address().to_string()
    }

    /// `GetPort()`.
    ///
    /// # Panics
    ///
    /// Panics if the socket is closed (`CHECK(tcp_server_socket_)`).
    pub fn get_port(&self) -> u16 {
        let tcp = self
            .tcp_server_socket
            .as_ref()
            .expect("GetPort on a closed socket");
        tcp.get_local_address().port()
    }

    /// `Accept()`: waits for the next connection. `None` when it fails.
    pub fn accept(&mut self) -> Option<Box<WifiDirectSocket>> {
        let accepted = self.do_accept();
        // The result is recorded as `bool`, as `UmaHistogramBoolean` does.
        self.histograms
            .record(ACCEPT_RESULT_HISTOGRAM, i64::from(accepted.is_some()));
        let stream = accepted?;
        Some(Box::new(WifiDirectSocket::new(
            stream,
            self.histograms.clone(),
        )))
    }

    /// `DoAccept()` with its `OnAccept()` step: the accepted stream, when the
    /// accept succeeds.
    fn do_accept(&mut self) -> Option<Rc<RefCell<dyn StreamSocket>>> {
        // No connection can be accepted after the firewall hole has disconnected.
        // This is checked before the socket, because the disconnect also closes it.
        if self.is_firewall_hole_disconnected {
            self.histograms.record(
                ACCEPT_ERROR_HISTOGRAM,
                WifiDirectServerSocketError::FirewallHoleDisconnected as i64,
            );
            return None;
        }
        let Some(tcp) = self.tcp_server_socket.as_ref() else {
            self.histograms.record(
                ACCEPT_ERROR_HISTOGRAM,
                WifiDirectServerSocketError::SocketClosed as i64,
            );
            return None;
        };
        // `OnAccept`: `*did_succeed = (result == net::OK)`. A failed accept
        // records no error histogram here, so `SocketFailure` is never recorded.
        tcp.accept().ok().map(|(stream, _peer)| stream)
    }

    /// `Close()`: returns `true` if the socket was open (`kSuccess`), and
    /// `false` if it was not (`kFailed`).
    pub fn close(&mut self) -> bool {
        self.close_socket()
    }

    /// `CloseSocket(&was_open)`: resets the firewall hole and the TCP server
    /// socket, which also cancels a pending accept.
    fn close_socket(&mut self) -> bool {
        let was_open = self.tcp_server_socket.is_some();
        self.firewall_hole = None;
        self.tcp_server_socket = None;
        was_open
    }

    /// `OnFirewallHoleDisconnect()`: no new connections can come in, so the
    /// socket is closed.
    pub fn on_firewall_hole_disconnect(&mut self) {
        self.is_firewall_hole_disconnected = true;
        self.close_socket();
    }
}

impl Drop for WifiDirectServerSocket {
    /// `~WifiDirectServerSocket()`: `Close()`.
    fn drop(&mut self) {
        self.close();
    }
}

/// Fakes of the platform remotes, shared by the tests of this module and of
/// `wifi_direct_medium`.
#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chrome_services_s3::sharing::nearby::platform::wifi_direct_socket::StreamSocket;
    use net_base_s2::ip_endpoint::IPEndPoint;

    use super::{FirewallHoleRemote, TcpServerSocketRemote};

    /// `net::ERR_ABORTED`: what a pending accept reports when it is cancelled.
    pub(crate) const ERR_ABORTED: i32 = -3;

    /// A stream whose reads and writes are not used by these tests.
    pub(crate) struct FakeStreamSocket;

    impl StreamSocket for FakeStreamSocket {
        fn read(&mut self, _buffer: &mut [u8]) -> i32 {
            0
        }

        fn write(&mut self, buffer: &[u8]) -> i32 {
            i32::try_from(buffer.len()).unwrap_or(i32::MAX)
        }
    }

    /// `TCPServerSocket`: a local address, and an accept that gives `accept_result`.
    pub(crate) struct FakeTcpServerSocket {
        pub(crate) local: IPEndPoint,
        /// `Ok` accepts a connection from the local address. `Err` is the net error.
        pub(crate) accept_result: Result<(), i32>,
    }

    impl TcpServerSocketRemote for FakeTcpServerSocket {
        fn get_local_address(&self) -> IPEndPoint {
            self.local.clone()
        }

        fn accept(&self) -> Result<(Rc<RefCell<dyn StreamSocket>>, IPEndPoint), i32> {
            match self.accept_result {
                Ok(()) => {
                    let stream: Rc<RefCell<dyn StreamSocket>> =
                        Rc::new(RefCell::new(FakeStreamSocket));
                    Ok((stream, self.local.clone()))
                }
                Err(code) => Err(code),
            }
        }
    }

    /// `FirewallHole`. `dropped` is set when the socket resets the hole, which
    /// is when the C++ destroys the mojo remote.
    pub(crate) struct FakeFirewallHole {
        pub(crate) dropped: Rc<Cell<bool>>,
    }

    impl FirewallHoleRemote for FakeFirewallHole {}

    impl Drop for FakeFirewallHole {
        fn drop(&mut self) {
            self.dropped.set(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use chromium_base::metrics::Histograms;
    use net_base_s1::ip_address::IPAddress;
    use net_base_s2::ip_endpoint::IPEndPoint;

    use super::test_support::{FakeFirewallHole, FakeTcpServerSocket, ERR_ABORTED};
    use super::*;

    const TEST_IPV4_ADDRESS: &str = "127.0.0.1";
    const TEST_PORT: u16 = 50123;

    const ACCEPT_RESULT: &str = "Nearby.Connections.WifiDirect.ServerSocket.Accept.Result";
    const ACCEPT_ERROR: &str = "Nearby.Connections.WifiDirect.ServerSocket.Accept.Error";

    /// A server socket with its histograms, and whether its firewall hole was reset.
    struct Fixture {
        socket: WifiDirectServerSocket,
        histograms: Histograms,
        hole_dropped: Rc<Cell<bool>>,
    }

    /// A socket whose accept gives `accept_result`, listening on `TEST_PORT`.
    fn fixture(accept_result: Result<(), i32>) -> Fixture {
        let hole_dropped = Rc::new(Cell::new(false));
        let histograms = Histograms::default();
        let ip = IPAddress::from_ip_literal(TEST_IPV4_ADDRESS).unwrap();
        let local = IPEndPoint::new(ip, TEST_PORT, None);
        let socket = WifiDirectServerSocket::new(
            Some(Box::new(FakeFirewallHole {
                dropped: hole_dropped.clone(),
            })),
            Some(Box::new(FakeTcpServerSocket {
                local,
                accept_result,
            })),
            histograms.clone(),
        );
        Fixture {
            socket,
            histograms,
            hole_dropped,
        }
    }

    fn expect_total(histograms: &Histograms, name: &str, total: usize) {
        assert_eq!(histograms.total(name), total, "total count of {name}");
    }

    fn expect_bucket(histograms: &Histograms, name: &str, sample: i64, count: usize) {
        assert_eq!(
            histograms.count(name, sample),
            count,
            "count of {name} sample {sample}"
        );
    }

    #[test]
    fn close() {
        let mut f = fixture(Ok(()));
        assert!(f.socket.close());
    }

    #[test]
    fn close_multiple_calls() {
        let mut f = fixture(Ok(()));
        assert!(f.socket.close());
        assert!(!f.socket.close());
    }

    #[test]
    fn close_while_accepting() {
        // The accept that is pending when the socket closes fails with the
        // abort. The C++ test runs the two on different threads; here the
        // abort is reported by the fake accept.
        let mut f = fixture(Err(ERR_ABORTED));
        assert!(f.socket.accept().is_none());
        assert!(f.socket.close());
        expect_total(&f.histograms, ACCEPT_RESULT, 1);
        expect_bucket(&f.histograms, ACCEPT_RESULT, 0, 1);
    }

    #[test]
    fn close_on_socket_task_runner() {
        let mut f = fixture(Ok(()));
        assert!(f.socket.close());
        assert!(!f.socket.close());
    }

    #[test]
    fn close_while_accepting_waits_for_socket_cleanup() {
        // The socket is closed before the accept runs. The accept then sees a
        // closed socket and gives no connection.
        let mut f = fixture(Ok(()));
        assert!(f.socket.close());
        assert!(f.hole_dropped.get());
        assert!(f.socket.accept().is_none());
        expect_total(&f.histograms, ACCEPT_RESULT, 1);
        expect_bucket(&f.histograms, ACCEPT_RESULT, 0, 1);
    }

    #[test]
    fn accept_waits_for_queued_do_accept_after_close() {
        let mut f = fixture(Ok(()));
        assert!(f.socket.close());
        assert!(f.socket.accept().is_none());
        expect_total(&f.histograms, ACCEPT_RESULT, 1);
        expect_bucket(&f.histograms, ACCEPT_RESULT, 0, 1);
        expect_total(&f.histograms, ACCEPT_ERROR, 1);
        expect_bucket(
            &f.histograms,
            ACCEPT_ERROR,
            WifiDirectServerSocketError::SocketClosed as i64,
            1,
        );
    }

    #[test]
    fn accept_unblocks_on_firewall_hole_disconnect() {
        // The pending accept is cancelled when the firewall hole disconnects.
        let mut f = fixture(Err(ERR_ABORTED));
        assert!(f.socket.accept().is_none());
        f.socket.on_firewall_hole_disconnect();
        assert!(f.hole_dropped.get());
        expect_total(&f.histograms, ACCEPT_RESULT, 1);
        expect_bucket(&f.histograms, ACCEPT_RESULT, 0, 1);
    }

    #[test]
    fn accept_after_firewall_hole_disconnect() {
        let mut f = fixture(Ok(()));
        f.socket.on_firewall_hole_disconnect();
        assert!(f.socket.accept().is_none());
        expect_total(&f.histograms, ACCEPT_RESULT, 1);
        expect_bucket(&f.histograms, ACCEPT_RESULT, 0, 1);
        expect_total(&f.histograms, ACCEPT_ERROR, 1);
        expect_bucket(
            &f.histograms,
            ACCEPT_ERROR,
            WifiDirectServerSocketError::FirewallHoleDisconnected as i64,
            1,
        );
    }

    #[test]
    fn close_resets_firewall_hole() {
        let mut f = fixture(Ok(()));
        assert!(!f.hole_dropped.get());
        assert!(f.socket.close());
        assert!(f.hole_dropped.get());
    }

    #[test]
    fn destroy_on_task_runner_with_pending_firewall_hole_disconnect() {
        // Dropping the socket after the disconnect resets nothing twice.
        let mut f = fixture(Ok(()));
        f.socket.on_firewall_hole_disconnect();
        let hole_dropped = f.hole_dropped.clone();
        drop(f);
        assert!(hole_dropped.get());
    }

    #[test]
    fn destroy_off_task_runner_with_pending_firewall_hole_disconnect() {
        // The socket holds `Rc`s, so it cannot move to another thread here. The
        // destruction happens after the disconnect, on this thread.
        let mut f = fixture(Ok(()));
        f.socket.on_firewall_hole_disconnect();
        let hole_dropped = f.hole_dropped.clone();
        drop(f);
        assert!(hole_dropped.get());
    }

    #[test]
    fn get_ip_address() {
        let f = fixture(Ok(()));
        assert_eq!(f.socket.get_ip_address(), TEST_IPV4_ADDRESS);
    }

    #[test]
    fn get_port() {
        let f = fixture(Ok(()));
        assert_eq!(f.socket.get_port(), TEST_PORT);
    }

    #[test]
    fn accept_connection_before_accept() {
        let mut f = fixture(Ok(()));
        expect_total(&f.histograms, ACCEPT_RESULT, 0);
        expect_total(&f.histograms, ACCEPT_ERROR, 0);
        assert!(f.socket.accept().is_some());
        expect_total(&f.histograms, ACCEPT_RESULT, 1);
        expect_bucket(&f.histograms, ACCEPT_RESULT, 1, 1);
        expect_total(&f.histograms, ACCEPT_ERROR, 0);
    }

    #[test]
    fn accept_connection_after_accept() {
        // The connection arrives after the accept starts. The fake accept
        // returns it at once, so the result is the same.
        let mut f = fixture(Ok(()));
        expect_total(&f.histograms, ACCEPT_RESULT, 0);
        expect_total(&f.histograms, ACCEPT_ERROR, 0);
        assert!(f.socket.accept().is_some());
        expect_total(&f.histograms, ACCEPT_RESULT, 1);
        expect_bucket(&f.histograms, ACCEPT_RESULT, 1, 1);
        expect_total(&f.histograms, ACCEPT_ERROR, 0);
    }
}
