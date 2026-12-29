// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Small classes of `net` that the network session and the URL request job need.
//!
//! ## C++ files covered
//!
//! - `net/base/port_util.{h,cc}`: [`port_util`]
//! - `net/base/transport_info.{h,cc}`: [`transport_info`]
//! - `net/http/http_auth_cache.{h,cc}`: [`http_auth_cache`]
//! - `net/http/http_response_body_drainer.{h,cc}`: [`http_response_body_drainer`]
//! - `net/socket/connect_job_params.{h,cc}`: [`connect_job_params`]
//! - `net/socket/websocket_endpoint_lock_manager.{h,cc}`: [`websocket_endpoint_lock_manager`]
//! - `net/ssl/ssl_client_session_cache.{h,cc}`: [`ssl_client_session_cache`]
//!
//! ## State
//!
//! Every function was compared with the C++.
//!
//! ## Not ported
//!
//! - `HttpAuthCache` uses the `Clock` of `chromium_base`, and `DefaultClock` is
//!   the system clock. The C++ `base::MemoryPressureListener` is not ported.
//! - `SSLClientSessionCache` does not register with the memory consumer. The
//!   caller passes the scaled size and the memory pressure threshold to
//!   `on_update_memory_limit` and `on_release_memory`. The platform tests of
//!   the C++ unittest are not ported.
//! - The `HttpStream`, `HttpNetworkSession` and the parameter classes of
//!   `ConnectJobParams` are traits or generic parameters, not types of this crate.
//!
//! ## Tests not ported
//!
//! - The platform-specific tests of `ssl_client_session_cache_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `port_util` gets the feature list and the histograms as parameters.
//! - `WebSocketEndpointLockManager` uses ids and weak references instead of
//!   intrusive lists. The unlock delay is a posted task of a `TaskRunner`.
//! - `HttpResponseBodyDrainer` takes its stream and timer as traits. The read
//!   buffer is not kept, because the drainer never reads the bytes.
//! - `ConnectJobParams` is generic over the four parameter classes.
//! - `port_util` reads the feature parameters on each call. The C++ reads them
//!   once per process, so `ReloadLocalhostRestrictedPortsForTesting` does
//!   nothing here.
//! - The scoped allowable port of `port_util` is per thread, so tests on
//!   different threads do not affect each other.
//! - `TransportInfo` displays the ACCEPT_CH frame with invalid UTF-8 bytes
//!   replaced by U+FFFD. The C++ copies the bytes as they are.

pub mod http_auth_cache;
pub mod port_util;
pub mod transport_info;

pub mod connect_job_params;
#[cfg(test)]
mod http_auth_cache_tests;
pub mod http_response_body_drainer;
#[cfg(test)]
mod http_response_body_drainer_tests;
pub mod ssl_client_session_cache;
#[cfg(test)]
mod ssl_client_session_cache_tests;
pub mod websocket_endpoint_lock_manager;
#[cfg(test)]
mod websocket_endpoint_lock_manager_tests;
