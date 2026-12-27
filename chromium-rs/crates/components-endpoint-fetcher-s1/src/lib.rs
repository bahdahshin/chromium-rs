// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports these Chromium files:
//!
//! - `components/endpoint_fetcher/endpoint_fetcher.{h,cc}`: module
//!   [`endpoint_fetcher`]. The fetcher calls an endpoint with its
//!   authentication. The identity and the network are traits the caller
//!   implements.
//! - `components/services/storage/indexed_db/scopes/leveldb_scopes_coding.{h,cc}`:
//!   module [`leveldb_scopes_coding`]. The keys of the IndexedDB scopes.
//! - `components/policy/core/browser/policy_error_map.{h,cc}`: module
//!   [`policy_error_map`]. The errors and messages of each policy.
//! - `device/fido/cable/websocket_adapter.{h,cc}`: module
//!   [`websocket_adapter`]. The WebSocket to the caBLE tunnel server.
//! - `device/bluetooth/chromeos_platform_features.{h,cc}`: module
//!   [`chromeos_platform_features`].
//! - `device/base/features.{h,cc}`: module [`features`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `websocket_adapter.cc`, `BindNewHandshakeClientPipe`: it creates the Mojo
//!   receiver for the handshake client. The Mojo bindings of this tree have no
//!   `Receiver::Pause` or `Resume` and no `SimpleWatcher`, which the adapter
//!   needs for the client receiver and the data pipe. The caller binds the
//!   handles and implements [`websocket_adapter::TunnelPipes`]. The Mojo
//!   handshake-client methods are not implemented here either. The caller
//!   passes their arguments to the adapter's methods.
//! - Logging: `LOG`, `VLOG` and `FIDO_LOG` lines are not ported. They do not
//!   change any result.
//! - `device/base/features.{h,cc}`: the Windows and Android features
//!   (`kNewBLEGattSessionHandling`, `kUncachedGattDiscoveryForGattConnection`,
//!   `kGmsCoreFailClosedOnPreciseLeak`, `kWebSerialWiredDevicesAndroid`) are
//!   left out.
//! - `policy_error_map.cc`: the messages come from the resource bundle in C++.
//!   Here they come from [`policy_error_map::PolicyStrings`]. The message ids
//!   are the variants of [`policy_error_map::PolicyMessageId`], not the build
//!   numbers. Callers that use other ids must add them to that enum.
//!
//! ## Tests not ported
//!
//! None of the tests of `endpoint_fetcher_unittest.cc` (23),
//! `leveldb_scopes_coding_unittest.cc` (13) or `policy_error_map_unittest.cc`
//! (10 tests, two of them with two parameters each) is left out. The
//! `operator<<` for `leveldb::Slice` in the leveldb test is a printer for test
//! failures, and is not needed.
//!
//! The endpoint fetcher tests use fakes of the identity and of the network,
//! instead of `IdentityTestEnvironment` and `TestURLLoaderFactory`. Their
//! callbacks run at once, not after a run loop.
//!
//! ## Differences from the C++
//!
//! - `EndpointResponse::response`, the error messages and the request
//!   headers hold bytes (`Vec<u8>`). The URL is a `GURL`.
//! - The response headers are the `HttpResponseHeaders` that the loader
//!   returns. The C++ copies their raw headers into a new object. The copy
//!   holds the same content, so it is shared here.
//! - The protected constructor `EndpointFetcher(annotation_tag)` is
//!   `EndpointFetcher::new_for_subclass`. It also takes the loader, because a
//!   Rust value has no null shared pointer.
//! - `OutgoingRequest::max_body_size` carries `kMaxBoundedStringDownloadSize`.
//!   The loader is to stop reading a larger body.
//! - `EndpointFetcher` is used through an `Rc`. Its callbacks hold a `Weak`
//!   reference, as the C++ uses a `WeakPtr`. A dropped fetcher drops the
//!   response, as in C++.
//! - The `OAuth` request without an identity manager fails with "No primary
//!   accounts found". In debug builds the constructor asserts first.
//! - The legacy `SetCorsExemptHeaders(std::vector<std::string>)` adds the pairs
//!   to the ordinary headers, as the C++ does. This is kept.
//! - The loader is given `set_site_for_cookies` as a flag, and derives the
//!   site from the URL. The redirect mode is `None` when the client did not
//!   set one, which means the loader's default, `kFollow`.
//! - `ScopesEncoder` returns slices of its own buffer. Keys that are longer than
//!   the VarInt limit are not checked here. The VarInt encoder panics on a
//!   negative scope number, as its C++ `CHECK` does.
//! - `WebSocketAdapter` records to its own `Histograms`, which the caller can
//!   read. The C++ records to the global UMA system.
//! - `WebSocketAdapter` has no `Reparent` pipe handling: the data callback is
//!   replaced, as in C++.
//! - `GetTunnelIsolationInfo` takes the feature list as a parameter, not from
//!   the global state.
//! - The `Receiver::Pause()` of the client receiver is a trait method of
//!   [`websocket_adapter::TunnelPipes`]. The caller must hold back further
//!   frames until the frame in progress has been read, as the C++ does.

pub mod chromeos_platform_features;
pub mod endpoint_fetcher;
pub mod features;
pub mod leveldb_scopes_coding;
pub mod policy_error_map;
pub mod websocket_adapter;
