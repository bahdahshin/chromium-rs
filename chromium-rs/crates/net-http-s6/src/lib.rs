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
//! This crate has not been accepted. Nobody has compared it with the C++, and
//! many functions of `HttpNetworkSession` are missing.
//!
//! ## Not ported
//!
//! - `HttpNetworkSession::GetSocketPool` and `CreateCommonConnectJobParams`:
//!   they return `ClientSocketPool` and `CommonConnectJobParams`, which are not
//!   ported.
//! - `StartResponseDrainer` and `RemoveResponseDrainer`: they own an
//!   `HttpResponseBodyDrainer`, which is not ported.
//! - `QuicInfoToValue`. `ParsedQuicVersionToString`, which it needs, is in
//!   `third-party-api`, but `QuicTagToString` is not ported.
//! - `IsQuicEnabled` through `ShouldForceQuic` are ported, but
//!   `HttpNetworkSession` does not own the `NetworkQualityEstimator`,
//!   `ReportingService`, `NetworkErrorLoggingService`,
//!   `QuicCryptoClientStreamFactory`, `NetLog` or `HttpAuthHandlerFactory`
//!   dependencies. Those are not in [`HttpNetworkSessionContext`].
//! - The pools (`SpdySessionPool`, `QuicSessionPool`, `HttpStreamPool`,
//!   `ClientSocketPoolManager`) are traits here, see
//!   [`http_network_session::SpdySessionPoolOps`] and related traits. The
//!   `HttpAuthCache`, `SSLClientContext`, `SSLClientSessionCache` and
//!   `WebSocketEndpointLockManager` members are owned by the not-ported
//!   pools, not by this crate.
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
//!   mutable pointer. The Rust constructor does not, because the context holds a
//!   shared reference. The caller must set them.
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
//! port's own checks of the defaults, the HTTP/2 settings and the scheme
//! check.
//!
//! ## Known C++ issues
//!
//! None found.

pub mod http_network_session;
