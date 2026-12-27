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
//! - `net/ssl/ssl_client_auth_cache.h`, `net/ssl/ssl_client_auth_cache.cc`, which
//!   are in no slice of `INDEX.tsv`. They are ported here, as
//!   [`ssl_client_auth_cache`], because `SSLClientContext` holds one.
//!
//! The files that are fully ported are those with no `missing` row in
//! `PORTED.tsv`: `connection_attempts.h`, `socket_descriptor.*`,
//! `socket_tag.*`, `stream_socket.*`, `stream_socket_handle.*`, `socket_performance_watcher*.h`, `diff_serv_code_point.h`,
//! `datagram_socket.h`, `datagram_client_socket.h`, `socket.*`, `ssl_socket.h`,
//! `ssl_client_socket.*`, `transport_client_socket.*` and `proxy_resolution_service.cc`.
//! `socket_pool_additional_capacity.h` and `socket_pool_additional_capacity.cc`
//! are ported. The feature flags, the random numbers and the UMA histograms are
//! supplied by the caller, see that module.
//!
//! ## Not ported
//!
//! - `ClientSocketFactory::CreateTransportClientSocket`, `DefaultClientSocketFactory`
//!   and `GetDefaultFactory`. They need `TCPClientSocket` (net-socket-s2, only
//!   planned) and `UDPClientSocket` (no crate). `CreateTransportClientSocket` also
//!   needs `NetworkQualityEstimator`, which is in `net-nqe-s2`, a crate that
//!   depends on this one.
//! - `ClientSocketFactory::CreateSSLClientSocket` is not in the trait: adding a
//!   required method would break `net-http-s6` (the `NoSockets` test factory) and
//!   `net-disk-cache-s3` (`FakeSocketFactory`). The work is in
//!   [`ssl_client_socket::SSLClientContext::create_ssl_client_socket`].
//! - `SSLClientSocketImpl` (`net/socket/ssl_client_socket_impl.{h,cc}`): no slice
//!   has it. The context takes it as the closure that
//!   [`ssl_client_socket::SSLClientContext::create_ssl_client_socket`] calls.
//! - `ConnectJob`'s `CommonConnectJobParams`, its delegate, and
//!   `GetResolveErrorInfo`. Their types have no crates yet.
//! - Most of `ClientSocketPool`: the pool needs `ClientSocketHandle` and
//!   `ConnectJobFactory`. `GroupId` and `SocketParams` have what they need in
//!   `net-ssl-s1`, but are not ported.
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
//! - `ssl_client_socket_unittest.cc`: 149 of its 151 TESTs. Ported in
//!   `ssl_client_socket.rs` are `SSLClientSocket.SerializeNextProtos` and
//!   `SSLClientSocketMockTimeTest.ClearClientCertificatesInTimeRange`, which only
//!   runs the context. The others use the fixtures of that file
//!   (`SSLClientSocketTest` and its subclasses). Those create their sockets with
//!   `SSLClientSocketImpl`, the class whose `.cc` (`net/socket/ssl_client_socket_impl.cc`)
//!   is in no slice. This slice has only the interface of that class. The five
//!   `SSLClientSocketFalseStartTest` TESTs reach their socket through
//!   `TestFalseStart`, which creates it the same way.
//! - `client_socket_pool_unittest.cc`, `connect_job_unittest.cc`,
//!   `socket_pool_additional_capacity_unittest.cc`, `transport_client_socket_unittest.cc`.
//!   They test the parts that are not ported yet, or use real sockets and the test server.
//! - `socket_tag_unittest.cc`: the `Compares` test is ported, as a unit test in
//!   `socket_tag.rs`. The `Apply` test is Android only.
//! - `net/ssl/ssl_client_auth_cache_unittest.cc`: all five TESTs are ported in
//!   `ssl_client_auth_cache.rs`. The C++ imports PEM certificates and makes a
//!   real key, which the cache does not use: the tests use fake certificates and
//!   keys that are compared by identity.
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
//! - `SSLClientContext` takes its config service, cert verifier, transport
//!   security state, session cache and SCT delegate as references with a
//!   lifetime, not as raw pointers. The cert verifier is a type parameter,
//!   because `CertVerifier` has an associated type.
//! - `SSLClientContext` does not register itself with the config service, the
//!   cert verifier or the `CertDatabase` singleton, and so does not unregister
//!   in its destructor. The owner calls `on_ssl_context_config_changed`,
//!   `on_cert_verifier_changed`, `on_trust_store_changed` and
//!   `on_client_cert_store_changed` when those change.
//! - Times that the C++ reads from `base::Time::Now()` are parameters, because
//!   `chromium-base` has no system clock: `SSLClientAuthCache::add` and
//!   `SSLClientContext::set_client_certificate`.
//! - The session cache is the trait `ssl_client_socket::SSLClientSessionCache`,
//!   because `net-http-s8` depends on this crate through `net-http-s4`. `NetLogX509CertificateList` is
//!   a function pointer, for the same reason (`net-cert-s2`). The decoding of
//!   `SSLInfo::connection_status` is the trait
//!   `ssl_client_socket::SSLConnectionStatusFlags` (`net-http-s4`).
//! - The client private key of the cache is `Arc<dyn Any + Send + Sync>`:
//!   `SSLPrivateKey` is in `net-url-request-s3`, which depends on this crate.
//! - `SSLClientContext::Observer` is the trait
//!   `ssl_client_socket::SSLClientContextObserver`, held as `Rc` in an
//!   `ObserverList`, which keeps a weak reference.
//! - The UMA histograms with a range (`Net.SSL_Connection_Latency_2`,
//!   `Net.SSL_Connection_Latency_ServerPadding`) or with an enum maximum
//!   (`Net.SSLVersion`, `Net.SSL.ECHResult`) are recorded with
//!   `Histograms::record`, which keeps each sample as it is. The bucket layout
//!   of the C++ macros is not applied.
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
pub mod ssl_client_auth_cache;
pub mod ssl_client_socket;
pub mod ssl_socket;
pub mod stream_socket;
pub mod stream_socket_handle;
pub mod transport_client_socket;
