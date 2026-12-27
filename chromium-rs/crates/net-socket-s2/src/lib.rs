// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the server and client TCP sockets of `net/socket` (slice
//! `net-socket-s2`), with the WebSocket handshake stream base and the ash
//! paths, for Linux and ChromeOS.
//!
//! ## State
//!
//! This crate has not been accepted, because the sequence-bound helper and 25
//! C++ tests that use sockets are not ported.
//!
//! ## C++ files covered
//!
//! - `net/socket/datagram_server_socket.h`
//! - `net/socket/tcp_client_socket.h`, `net/socket/tcp_client_socket.cc`
//! - `net/socket/tcp_server_socket.h`, `net/socket/tcp_server_socket.cc`
//! - `net/socket/udp_server_socket.h`, `net/socket/udp_server_socket.cc`
//! - `net/socket/tcp_socket.h` and `net/socket/udp_socket.h`: their typedefs of
//!   the platform sockets are the traits [`tcp_socket::TcpSocket`] and
//!   [`udp_socket::UdpSocket`].
//! - `net/websockets/websocket_handshake_stream_base.h`,
//!   `net/websockets/websocket_handshake_stream_base.cc`
//! - `ash/constants/ash_paths.h`, `ash/constants/ash_paths.cc`
//!
//! `net/socket/server_socket.h` and the two non-pure functions of
//! `net/socket/server_socket.cc` are not in this slice. They are ported here
//! as the trait [`server_socket::ServerSocket`], because no crate has them.
//!
//! ## Not ported
//!
//! - `net/disk_cache/sql/sql_tracked_sequence_bound.h`: not ported. Its class
//!   wraps `base::SequenceBound` (`base/threading/sequence_bound.h`), and it
//!   calls `SqlAsyncTaskManager` and `SqlAsyncTaskToken`
//!   (`net/disk_cache/sql/sql_async_task_manager.h` and
//!   `sql_async_task_token.h`). None of these is in a crate, and the wrapper
//!   cannot be written without them. Its rows in `PORTED.tsv` say so.
//! - `TCPClientSocket(NetLog*, const NetLogSource&, ...)` and
//!   `TCPServerSocket(NetLog*, const NetLogSource&)`: they create the platform
//!   socket with `TCPSocket::Create`, in `net/socket/tcp_socket_posix.cc`, which
//!   is in no slice. The caller creates the socket and passes it in, to
//!   [`tcp_client_socket::TcpClientSocket::from_socket_for_network`] or
//!   [`tcp_server_socket::TCPServerSocket::new`].
//! - `UDPServerSocket(NetLog*, ...)`: the same, for `UDPSocketPosix`
//!   (`net/socket/udp_socket_posix.cc`).
//! - `net/socket/tcp_socket.h` and `net/socket/udp_socket.h` name the posix
//!   and Windows socket classes, which are in no crate. The traits hold the
//!   calls that this crate makes on them. The implementation is the caller's.
//! - `TCPServerSocket::Accept` overloads: the one with a `peer_address` output
//!   and the one without. The Rust method always returns the peer address.
//! - `TCPClientSocket::EmitTCPMetricsHistogramsOnDisconnect` is declared in the
//!   header, but `tcp_client_socket.cc` does not define it. Nothing to port.
//! - The power-monitor observer of `TCPClientSocket`
//!   (`TCP_CLIENT_SOCKET_OBSERVES_SUSPEND`): the constructors do not register
//!   it, and the destructor does not remove it. The caller calls
//!   [`tcp_client_socket::TcpClientSocket::on_suspend`] on suspend.
//! - `WebSocketHandshakeStreamBase` derives from `HttpStream`
//!   (`net/http/http_stream.h`), which is in no crate. The trait does not
//!   inherit from one.
//!
//! ## Tests not ported
//!
//! Every C++ test below runs through real loopback sockets, with
//! `TCPServerSocket` and `TCPClientSocket` on the posix `TCPSocket`. That
//! class is in `net/socket/tcp_socket_posix.cc`, which is in no slice, so
//! these tests cannot run in this crate. They are not ported:
//!
//! - `net/socket/tcp_client_socket_unittest.cc`: all 18 tests
//!   (`TCPClientSocketTest` BindLoopbackToLoopback, BindLoopbackToExternal,
//!   BindLoopbackToIPv6, WasEverUsed, DnsAliasesPersistForReuse,
//!   BlockRestrictedAddress, MAYBE_TestSocketPerformanceWatcher, Tag,
//!   TagAfterConnect, SuspendBeforeConnect, SuspendDuringConnect,
//!   SuspendDuringConnectMultipleAddresses, SuspendWhileIdle,
//!   SuspendDuringRead, SuspendDuringWrite, SuspendDuringReadAndWrite,
//!   ClosedLoopbackPortFailsFast, and `TCPClientSocketMockTimeTest`
//!   NoConnectAttemptTimeoutByDefault).
//! - `net/socket/tcp_server_socket_unittest.cc`: all 7 tests (Accept,
//!   AcceptAsync, AcceptClientDisconnectAfterConnect, Accept2Connections,
//!   AcceptIPv6, `TCPServerSocketTestWithIPv6Only` AcceptIPv6Only, AcceptIO).
//! - `net/socket/tcp_socket_unittest.cc`: all 37 tests. They test the posix
//!   `TCPSocket` (`net/socket/tcp_socket_posix.cc`) itself.
//! - `net/socket/udp_socket_unittest.cc`: all 70 tests. They test the posix
//!   `UDPSocket` and `UDPServerSocket`, with real sockets.
//! - `net/disk_cache/sql/sql_tracked_sequence_bound_unittest.cc`: all 9 tests.
//!   Their class is not ported (see above).
//!
//! `net/websockets/websocket_handshake_stream_base.cc` and `ash/constants/
//! ash_paths.cc` have no unit test in the source tree.
//!
//! The tests in `tcp_client_socket.rs` and `tcp_server_socket.rs` are the
//! crate's own. They use a scripted fake `TcpSocket` to check the connect
//! fallback, the suspend behaviour, the reads and writes, and the order of
//! the calls. They are not ports of C++ tests. The tests of
//! `websocket_handshake_stream_base.rs` and `ash_paths.rs` are also the
//! crate's own, derived from the C++ code.
//!
//! ## Differences from the C++
//!
//! - The state of a `TcpClientSocket` lives in an `Rc<RefCell<...>>`. The
//!   socket's callbacks hold a `Weak` to it, and each callback runs the user's
//!   callback after the borrow has ended. The C++ `base::Unretained(this)`
//!   becomes this `Weak`.
//! - The C++ `base::WeakPtr` checks become a generation counter. It changes
//!   where the C++ invalidates its weak pointers, in `DoDisconnect`.
//! - The C++ `NetworkQualityEstimator` argument of the constructors is not
//!   taken. The C++ never uses it in `tcp_client_socket.cc`.
//! - `TcpClientSocket` uses the feature list and the histograms that were set
//!   with `set_features_and_histograms`. The C++ reads the global ones. The
//!   default list has no port restrictions.
//! - The latency histograms record milliseconds, through `Histograms::record`.
//!   The C++ records them with `DEPRECATED_UMA_HISTOGRAM_MEDIUM_TIMES`.
//! - `TcpSocket::net_log` returns a `NetLogWithSource<'static>`, so that
//!   `TcpClientSocket` can return a reference to it from `StreamSocket::net_log`.
//!   The NetLog of a socket must therefore live for the whole program.
//! - `TCPServerSocket::new` takes only the socket. Accepted connections are
//!   wrapped with `TcpClientSocket::from_connected_socket` inside `accept`.
//! - `TCPServerSocket::accept` shares a `pending` flag with its callback
//!   through `Rc<Cell<bool>>`, because the callback cannot hold `&mut self`.
//! - Calling `accept` while another accept is pending panics. In the C++ this
//!   is `NOTREACHED()`, which is fatal in Chromium builds.
//! - `TcpClientSocket::bind` after a connect has started panics, as the C++
//!   `NOTREACHED()` does.
//! - `TCPServerSocket::listen` with `ipv6_only` panics when the address is not
//!   the IPv6 all-zeros address. The C++ does `CHECK_EQ`.
//! - Callbacks are `Box<dyn FnOnce(...)>`. A pending accept or receive gives
//!   its result to a callback that carries the value, instead of writing to
//!   output pointers, so no caller buffer is kept by the object.
//! - `ash_paths`: `base::PathService` is in no crate, so the path service is
//!   a small one in `ash_paths::path_service`, per thread. `Override` creates
//!   the directory and makes the path absolute, as the C++ does. The
//!   `GOOGLE_CHROME_BRANDING` and `IS_CHROMEOS_DEVICE` build flags are the
//!   Cargo features `google-chrome-branding` and `chromeos-device`, both off by
//!   default. `base::DIR_ASSETS` has no provider here: the caller registers one.
//!   `RegisterStubPathOverrides` takes the result of
//!   `SysInfo::IsRunningOnChromeOS()` as a parameter.
//! - `websocket_handshake_stream_base`: the UMA values go to the `Histograms`
//!   that the caller passes, since `chromium-base` has no global one.
//!   `ValidateExtensions` changes its `params` only when it succeeds. The C++
//!   may leave a partly read `permessage-deflate` in them when it fails.
//!   `CreateHelper` has no `SupportsUserData` base: the caller owns it.
//!   `GetWeakPtr` is `WebSocketHandshakeStreamBase::get_weak_ptr(&Rc<Self>)`,
//!   an associated function that returns the implementation's `Weak`, so the
//!   object must be held by an `Rc`.
//!   Strings of the headers are bytes (`Vec<u8>`), and the protocol and
//!   extension lists of the request are `String`.

pub mod ash_paths;
pub mod datagram_server_socket;
pub mod server_socket;
pub mod tcp_client_socket;
pub mod tcp_server_socket;
pub mod tcp_socket;
pub mod udp_server_socket;
pub mod udp_socket;
pub mod websocket_handshake_stream_base;
