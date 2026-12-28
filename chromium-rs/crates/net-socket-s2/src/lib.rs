// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the server and client TCP sockets of `net/socket` (slice
//! `net-socket-s2`), with the WebSocket handshake stream base and the ash
//! paths, for Linux and ChromeOS.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `net/disk_cache/sql/sql_tracked_sequence_bound.h`, in
//!   [`sql_tracked_sequence_bound`]: its calls on `SqlAsyncTaskManager`,
//!   `SqlAsyncTaskToken` and `base::SequenceBound` are the traits there.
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
//! - `TCPClientSocket(NetLog*, const NetLogSource&, ...)`,
//!   `TCPServerSocket(NetLog*, const NetLogSource&)` and
//!   `UDPServerSocket(NetLog*, const NetLogSource&)`: the C++ creates the
//!   platform socket (`TCPSocket::Create`, `UDPSocketPosix`), whose code is in
//!   `net/socket/tcp_socket_posix.cc` and `udp_socket_posix.cc`, which are in
//!   no slice. These constructors are ported with a factory trait for the
//!   socket: [`tcp_socket::TcpSocketFactory`] and
//!   [`udp_socket::UdpSocketFactory`]. The factory is passed in, and it makes
//!   the socket with the same watcher, NetLog, source and bind type as the C++
//!   does. They are [`tcp_client_socket::TcpClientSocket::new_with_socket_factory`],
//!   [`tcp_server_socket::TCPServerSocket::with_socket_factory`] and
//!   [`udp_server_socket::UDPServerSocket::with_socket_factory`].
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
//! The 9 tests of `net/disk_cache/sql/sql_tracked_sequence_bound_unittest.cc`
//! are ported in `sql_tracked_sequence_bound::tests`, with a thread as the
//! sequence and a fake `SqlAsyncTaskManager`.
//!
//! The 15 tests of `net/socket/tcp_client_socket_unittest.cc` that are compiled
//! on Linux are ported in `tcp_client_socket::tests`: the 14 `TEST_P` tests and
//! `TCPClientSocketMockTimeTest` NoConnectAttemptTimeoutByDefault. The 7 tests
//! of `net/socket/tcp_server_socket_unittest.cc` are ported in
//! `tcp_server_socket::tests`, and `AcceptIPv6Only` runs for both of its
//! parameters. They run against the scripted fake socket of
//! `fake_tcp_socket`, which has no network: the test gives the kernel's
//! answers, and it completes the pending operations. Where the C++ test
//! accepts a connection through the server, the Rust test completes the
//! connect itself, or it gives the client the socket that the accept would
//! return. The `TCPClientSocket` observes the power monitor in C++, which
//! the Rust test calls through `on_suspend`.
//!
//! These C++ tests are not ported:
//!
//! - `net/socket/tcp_client_socket_unittest.cc`: `Tag` and `TagAfterConnect`
//!   are compiled for Android only, since they use socket tagging.
//!   `ClosedLoopbackPortFailsFast` is compiled for Windows only.
//! - `net/socket/tcp_socket_unittest.cc`: 37 tests, not ported. They run the
//!   posix `TCPSocket`, whose implementation, `net/socket/tcp_socket_posix.cc`,
//!   is in no slice. Some are inside `#if BUILDFLAG(IS_WIN)` or
//!   `#if BUILDFLAG(IS_ANDROID)` blocks, which are not compiled on Linux.
//! - `net/socket/udp_socket_unittest.cc`: 70 tests, not ported. They run the
//!   posix `UDPSocket` with real sockets, whose implementation,
//!   `net/socket/udp_socket_posix.cc`, is in no slice.
//!
//! `net/websockets/websocket_handshake_stream_base.cc` and `ash/constants/
//! ash_paths.cc` have no unit test in the source tree.
//!
//! The tests of `websocket_handshake_stream_base.rs` and `ash_paths.rs` are
//! the crate's own, derived from the C++ code. The tests of the client and
//! server sockets that are not ports are the crate's own too: they check the
//! connect fallback, the order of the calls, and the received byte count.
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
//! - `sql_tracked_sequence_bound`: the object lives on a sequence, which is a
//!   [`sql_tracked_sequence_bound::SequencedTaskRunner`], and `T` must be
//!   `Send`, since it is moved to the sequence. The `base::SequenceBound`
//!   part is [`sql_tracked_sequence_bound::SequenceBound`], which keeps the
//!   object in a mutex. A call's reply, and a destruction's tracking reply,
//!   reach the caller through `SqlAsyncTaskManager::post_reply`, and run in
//!   `run_until_all_tasks_complete_for_test`. The C++ runs them on the
//!   caller's sequence with `PostTaskAndReply`. `Then` callbacks must be
//!   `Send`, and the manager is shared as an `Arc`, not borrowed.
//!   The C++ const and non-const `AsyncCall` overloads are one Rust method each:
//!   `async_call` for a method without arguments, `async_call_with_args` for
//!   one with one argument. A method with several arguments takes a tuple.
//!   `Then` takes a callback with no argument for a method that returns `()`,
//!   and one with the result otherwise. The C++ `NOTREACHED` checks are panics.
//!   The move constructor and move assignment are Rust moves. The
//!   `base::Location` argument of `AsyncCall` is not taken. `operator bool` is
//!   [`sql_tracked_sequence_bound::SqlTrackedSequenceBound::is_bound`].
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
#[cfg(test)]
mod fake_tcp_socket;
pub mod server_socket;
pub mod sql_tracked_sequence_bound;
pub mod tcp_client_socket;
pub mod tcp_server_socket;
pub mod tcp_socket;
pub mod udp_server_socket;
pub mod udp_socket;
pub mod websocket_handshake_stream_base;
