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
//! - `net/socket/next_proto.h`, `net/socket/next_proto.cc`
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
//! `PORTED.tsv`: `connection_attempts.h`, `next_proto.*`, `socket_descriptor.*`,
//! `socket_tag.h`, `socket_performance_watcher*.h`, `diff_serv_code_point.h`,
//! `datagram_socket.h`, `datagram_client_socket.h`, `socket.*`, `ssl_socket.h`,
//! `transport_client_socket.*` and `proxy_resolution_service.cc`.
//! `socket_pool_additional_capacity.h` has its type and getter, but not the
//! methods listed below, so it is only partly ported.
//!
//! ## Not ported
//!
//! - Most of `ssl_client_socket.{h,cc}`, `SSLClientContext`, and
//!   `AreCertificatesEqual`. They need `SSLConfig`, `CertVerifier`,
//!   `TransportSecurityState`, the session cache, `X509Certificate` and the TLS
//!   library, and none has a crate yet. `SerializeNextProtos` is ported.
//! - `GetSSLInfo` and `GetSSLCertRequestInfo` of `StreamSocket`, which need
//!   `net/ssl` types.
//! - `ConnectJob`'s `CommonConnectJobParams`, its delegate, and
//!   `GetResolveErrorInfo`. Their types have no crates yet.
//! - Most of `ClientSocketPool`: `GroupId` needs `SecureDnsPolicy`, and the
//!   pool needs `ClientSocketHandle` and `ConnectJobFactory`.
//! - `ClientSocketFactory::CreateTransportClientSocket` and
//!   `CreateSSLClientSocket`, `DefaultClientSocketFactory`, and
//!   `GetDefaultFactory`. They need the TCP and UDP socket classes, the
//!   network quality estimator and the SSL client context.
//! - `StreamSocketHandle::resolution_details`, which needs `ResolutionDetails`.
//! - `ProxyResolutionService::CastToConfiguredProxyResolutionService`, which
//!   needs `ConfiguredProxyResolutionService`.
//! - `SocketPoolAdditionalCapacity::Create`, `CreateEmpty`, `CreateForTest`,
//!   the expandability methods and the logging. The header declares them, but
//!   their bodies are in `net/socket/socket_pool_additional_capacity.cc`, which
//!   is not in any slice. They have `missing` rows in `PORTED.tsv`.
//! - `ConnectJob`'s non-pure virtual methods, `Connect`, `PassSocket`,
//!   `SetSocket`, the delegate notifications and the timer. Their bodies are in
//!   `net/socket/connect_job.cc`, which is not in any slice, and some need types
//!   with no crate. They have `missing` rows in `PORTED.tsv`.
//! - `SocketTag::Apply`, which the C++ reaches `NOTREACHED()` for on Linux and
//!   ChromeOS. So `socket_tag.cc` is only partly ported.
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
//! - `SocketTag::Apply` is not ported. The C++ reaches `NOTREACHED()` for it on
//!   Linux and ChromeOS.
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
pub mod next_proto;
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
