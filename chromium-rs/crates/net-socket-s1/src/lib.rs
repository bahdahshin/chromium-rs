// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of `net/socket` (slice `net-socket-s1`), and
//! `net/proxy_resolution/proxy_resolution_service.{h,cc}`, for Linux and
//! ChromeOS.
//!
//! ## C++ files covered
//!
//! - `net/socket/connection_attempts.h`
//! - `net/socket/socket_descriptor.h`, `net/socket/socket_descriptor.cc`
//! - `net/socket/socket_tag.h`, `net/socket/socket_tag.cc`
//! - `net/socket/socket_performance_watcher.h`
//! - `net/socket/socket_performance_watcher_factory.h`
//! - `net/socket/diff_serv_code_point.h`
//! - `net/socket/datagram_socket.h`
//! - `net/socket/datagram_client_socket.h`
//! - `net/socket/socket.h`, `net/socket/socket.cc`
//! - `net/socket/stream_socket.h`, `net/socket/stream_socket.cc`
//! - `net/socket/ssl_socket.h`
//! - `net/socket/ssl_client_socket.h`, `net/socket/ssl_client_socket.cc`
//! - `net/socket/transport_client_socket.h`, `net/socket/transport_client_socket.cc`
//! - `net/socket/client_socket_factory.h`, `net/socket/client_socket_factory.cc`
//! - `net/socket/connect_job.h`
//! - `net/socket/socket_pool_additional_capacity.h`
//! - `net/socket/client_socket_pool.h`, `net/socket/client_socket_pool.cc`
//! - `net/socket/stream_socket_handle.h`, `net/socket/stream_socket_handle.cc`
//! - `net/proxy_resolution/proxy_resolution_service.h`
//! - `net/proxy_resolution/proxy_resolution_service.cc`
//!
//! The files that are fully ported are those with no `missing` row in
//! `PORTED.tsv`: `connection_attempts.h`, `socket_descriptor.*`,
//! `socket_tag.*`, `stream_socket.*`, `stream_socket_handle.*`, `socket_performance_watcher*.h`, `diff_serv_code_point.h`,
//! `datagram_socket.h`, `datagram_client_socket.h`, `socket.*`, `ssl_socket.h`,
//! `transport_client_socket.*` and `proxy_resolution_service.cc`.
//! `socket_pool_additional_capacity.h` and `socket_pool_additional_capacity.cc`
//! are ported. The feature flags, the random numbers and the UMA histograms are
//! supplied by the caller, see that module.
//!
//! ## Not ported
//!
//! - Most of `ssl_client_socket.{h,cc}`, `SSLClientContext`, and
//!   `AreCertificatesEqual`. They need `CertVerifier`,
//!   `TransportSecurityState`, the session cache and the TLS library, and none
//!   has a crate yet. `SerializeNextProtos` is ported.
//! - `ConnectJob`'s `CommonConnectJobParams`, its delegate, and
//!   `GetResolveErrorInfo`. Their types have no crates yet.
//! - Most of `ClientSocketPool`: the pool needs `ClientSocketHandle` and
//!   `ConnectJobFactory`. `GroupId` and `SocketParams` have what they need in
//!   `net-ssl-s1`, but are not ported.
//! - `ClientSocketFactory::CreateTransportClientSocket` and
//!   `CreateSSLClientSocket`, `DefaultClientSocketFactory`, and
//!   `GetDefaultFactory`. They need the TCP and UDP socket classes, the
//!   network quality estimator and the SSL client context.
//! - `ProxyResolutionService::CastToConfiguredProxyResolutionService`, which
//!   needs `ConfiguredProxyResolutionService`.
//! - `ConnectJob`'s non-pure virtual methods, `Connect`, `PassSocket`,
//!   `SetSocket`, the delegate notifications and the timer. Their bodies are in
//!   `net/socket/connect_job.cc`, of which nothing is ported, and some need
//!   types with no crate. They have `missing` rows in `PORTED.tsv`.
//! - Operating system calls. The socket call goes through [`socket_descriptor::PlatformSocketApi`]
//!   and the caller supplies it.
//!
//! ## Tests not ported
//!
//! - `client_socket_pool_unittest.cc`, `connect_job_unittest.cc`,
//!   `socket_pool_additional_capacity_unittest.cc`, `transport_client_socket_unittest.cc`
//!   and `ssl_client_socket_unittest.cc`. They test the parts that are not
//!   ported yet, or use real sockets and the test server.
//! - `socket_tag_unittest.cc`: the `Compares` test is ported, as a unit test in
//!   `socket_tag.rs`. The `Apply` test is Android only.
//!
//! ## Differences from the C++
//!
//! - Functions that return a net error code return `i32`, or `Result<(), i32>`
//!   for those with no other result. Output parameters become return values.
//! - Callbacks are `Box<dyn FnOnce(i32)>` (`CompletionOnceCallback`), and
//!   `Rc<dyn Fn() -> i32>` for the repeating one.
//! - Socket buffers are `Rc<dyn IOBuffer>`, which the socket keeps while a
//!   read or write is pending.
//! - `base::flat_set<std::string>` is `BTreeSet<String>`. `base::EnumSet` is
//!   `BTreeSet`. `DiffServCodePoint` and `EcnCodePoint` are `i32` constants,
//!   because the C++ enums have aliases.
//! - `DscpAndEcnToTos` returns `None` where the C++ `CHECK`s fail.
//! - `SocketTag::Apply` returns an error on Linux and ChromeOS. The C++ reaches
//!   `NOTREACHED()` there.
//! - `StreamSocket::set_before_connect_callback` is a required method. The C++
//!   base class reaches `NOTREACHED()` for it, so it has no default here.
//! - `SocketPerformanceWatcherFactory` takes the address type as a parameter,
//!   because `IPAddress` is in `net-base-s1`, which this crate does not depend
//!   on.
//! - `ProxyResolutionService` has an associated `Delegate` type, and the
//!   delegate is `Rc<RefCell<_>>`, not a raw pointer.
//! - `process_proxy_retry_info` and `deprioritize_bad_proxy_chains` take the
//!   delegate, and the current time, as parameters. `chromium-base` has no
//!   system clock.
//! - `ProxyDelegate` has associated types, so it is used with generics, not as
//!   a trait object.
//! - `StreamSocketHandle` and `ConnectJob` are a struct with a base struct and a
//!   trait for the pure virtual methods. The base struct holds the state.
//! - `ConnectJob` and `Socket` keep their DNS aliases and state in base structs
//!   that each implementation holds, because Rust traits have no fields.
//! - The `LOG` and `DCHECK` calls are left out, or are `debug_assert!`.

pub mod client_socket_factory;
pub mod client_socket_pool;
pub mod connect_job;
pub mod connection_attempts;
pub mod datagram_client_socket;
pub mod datagram_socket;
pub mod diff_serv_code_point;
pub use net_ssl_s1::next_proto;
pub mod proxy_resolution_service;
pub mod socket;
pub mod socket_descriptor;
pub mod socket_performance_watcher;
pub mod socket_performance_watcher_factory;
pub mod socket_pool_additional_capacity;
pub mod socket_tag;
pub mod ssl_client_socket;
pub mod ssl_socket;
pub mod stream_socket;
pub mod stream_socket_handle;
pub mod transport_client_socket;
