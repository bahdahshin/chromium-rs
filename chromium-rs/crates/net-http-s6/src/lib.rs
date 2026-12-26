// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's net/http.
//!
//! ## Ported files
//!
//! - `http_network_session.h` and `http_network_session.cc`, in
//!   [`http_network_session`].
//!
//! ## State
//!
//! The functions here were compared with the C++, but this crate has not been
//! accepted, because it is not complete. The functions still missing are listed
//! in `PORTED.tsv`: the `ssl_client_context`, `http_stream_factory`, reporting
//! and network error logging members, `GetSocketPool` and
//! `CreateCommonConnectJobParams`. They need classes that no crate has yet.
//!
//! ## Not ported
//!
//! - `HttpNetworkSession::GetSocketPool` and `CreateCommonConnectJobParams`:
//!   they return `ClientSocketPool` and `CommonConnectJobParams`. The common
//!   parameters point into the session's SPDY and QUIC pools and its
//!   `SSLClientContext`, which the session reaches only through traits, so a
//!   shared borrow of them is not available from `&self`.
//! - `SSLClientContext`, `HttpStreamFactory`, `ReportingService` and
//!   `NetworkErrorLoggingService` are owned by the not-ported parts. They are
//!   not in [`HttpNetworkSessionContext`] or in the session.
//! - `NetworkQualityEstimator`, `SocketPerformanceWatcherFactory` and
//!   `QuicCryptoClientStreamFactory` are not held by this port.
//! - The pools (`SpdySessionPool`, `QuicSessionPool`, `HttpStreamPool`,
//!   `ClientSocketPoolManager`) are traits here, see
//!   [`http_network_session::SpdySessionPoolOps`] and related traits.
//!
//! ## Differences from the C++
//!
//! - The C++ constructor creates the pools. Here an implementation of
//!   [`http_network_session::HttpNetworkSessionPools`] creates them and the
//!   session owns the result.
//! - `HttpNetworkSessionParams::default()` leaves `enable_early_data` false,
//!   because there is no global feature list. Use
//!   [`http_network_session::HttpNetworkSessionParams::from_feature_list`] to
//!   read `kEnableTLS13EarlyData`.
//! - `TimeFunc` is `fn() -> std::time::Instant`, because `base::TimeTicks` is
//!   not ported.
//! - The C++ constructor sets QUIC limits on `HttpServerProperties` through a
//!   mutable pointer. The session holds the properties by shared reference, so
//!   the caller must call
//!   [`http_network_session::apply_quic_limits_to_http_server_properties`]
//!   before it creates the session.
//! - The C++ `WebSocketEndpointLockManager` reads the feature that partitions
//!   its locks. Here `HttpNetworkSession::new` gets the feature list and passes
//!   the state of the feature on.
//! - `HttpAuthCache`, `SSLClientSessionCache`, `WebSocketEndpointLockManager`
//!   and the response drainers come from `net-http-s8`. The response drainers
//!   are kept in a [`http_network_session::ResponseDrainers`] registry that the
//!   drainers remove themselves from.
//! - The C++ constructor takes a `TaskRunner` for the delayed unlocks of the
//!   WebSocket locks; here it is a parameter of `HttpNetworkSession::new`.
//! - The `GreasedHttp2Frame` type is defined here, because
//!   `SpdySessionPool::GreasedHttp2Frame` is not ported.
//! - Null dependencies are `Option` values; the required ones are plain
//!   references, so a null check that C++ DCHECKs is enforced by the type.
//!
//! ## Tests not ported
//!
//! This tree has no `http_network_session_unittest.cc`, so there are no
//! unit tests to port. `http_network_session_peer.cc` is test support for
//! HttpNetworkSession and is not ported. The tests in this crate are the
//! port's own. They run the session with fake pools.
//!
//! ## Known C++ issues
//!
//! None found.

pub mod http_network_session;
