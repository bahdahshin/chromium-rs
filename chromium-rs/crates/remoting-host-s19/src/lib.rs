// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the C++ files of `remoting/base`, `remoting/host` and
//! `remoting/protocol` that are listed here:
//!
//! - `remoting/base/queued_task_poster.{h,cc}`, in [`base::queued_task_poster`]
//! - `remoting/base/typed_buffer.h`, in [`base::typed_buffer`]
//! - `remoting/host/backoff_timer.{h,cc}`, in [`host::backoff_timer`]
//! - `remoting/host/ftl_signaling_connector.{h,cc}`, in
//!   [`host::ftl_signaling_connector`]
//! - `remoting/host/host_event_logger_posix.cc`, in
//!   [`host::host_event_logger_posix`]
//! - `remoting/host/ipc_peer_session.{h,cc}`, in [`host::ipc_peer_session`]
//! - `remoting/protocol/ice_config_fetcher_default.{h,cc}`, in
//!   [`protocol::ice_config_fetcher_default`]
//! - `remoting/protocol/it2me_host_authenticator_factory.{h,cc}`, in
//!   [`protocol::it2me_host_authenticator_factory`]
//!
//! Every function of these files is ported. `PORTED.tsv` has the Rust name of
//! each one.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The Mojo typemaps of `remoting_mojom_traits.h` are in no crate. The
//!   conversions that `ipc_peer_session` needs are the trait
//!   `ipc_peer_session::MojomTypemaps`, which the caller supplies.
//! - The syslog calls of `host_event_logger_posix` go through the trait
//!   `host_event_logger_posix::SystemLog`, which the caller supplies.
//! - `LOG`, `VLOG` and `DLOG` messages are not ported, except where a message
//!   is the content of the logged event, as in `host_event_logger_posix`.
//! - The `DCHECK`s are not ported as checks. Where a `DCHECK` guards a state
//!   that the code relies on, the port uses `debug_assert!`.
//!
//! ## Tests not ported
//!
//! None. Every TEST and TEST_F of the C++ test files of these files is ported,
//! with the same names in snake case:
//!
//! - `base/queued_task_poster_unittest.cc`, in `base::queued_task_poster`.
//! - `base/typed_buffer_unittest.cc`, in `base::typed_buffer`.
//! - `host/backoff_timer_unittest.cc`, in `host::backoff_timer`.
//! - `host/ftl_signaling_connector_unittest.cc`, in
//!   `host::ftl_signaling_connector`.
//! - `host/ipc_peer_session_unittest.cc`, in `host::ipc_peer_session`. The
//!   tests that create the sessions through `IpcPeerSessionFactory::Create()`
//!   use `create_session`, which keeps the null of the C++ result.
//! - `protocol/ice_config_fetcher_default_unittest.cc`, in
//!   `protocol::ice_config_fetcher_default::tests`. The C++ responder is
//!   replaced by a fake URL loader factory in the test module, which answers
//!   each request with the HTTP status and body of the test.
//!
//! ## Differences from the C++
//!
//! - The task queue of the C++ sequence is a `TaskQueue`. Posted closures
//!   run in order on it, and `Drop` cancels the tasks that an object posted.
//! - Mojo pipes are the queue-based bindings of `chromium_mojom::bindings`.
//!   The associated interfaces of the C++ are plain pipes here.
//! - `typed_buffer::TypedBuffer` has no placement construction. The caller
//!   builds the value with a closure, and dereferencing an empty buffer panics,
//!   where the C++ `DCHECK`s.
//! - `backoff_timer` has no location parameter. Its clock is the queue.
//! - `ftl_signaling_connector`: when the signal strategy is busy in a
//!   notification, the decision after a disconnection is posted as a task.
//! - `ipc_peer_session`: `IpcPeerSessionFactory::create` gives an unbound
//!   session when the C++ `Create()` would return null. Starting that session
//!   reports the error. `create_session` keeps the C++ null.
//! - `it2me_host_authenticator_factory`: `clone` of the C++ returns null, and
//!   here it gives an authenticator factory that creates nothing. A validation
//!   callback that was never set panics when it runs.
//! - `ice_config_fetcher_default`: the API key comes from an `ApiKeyCache`
//!   passed to the constructor.

pub mod base;
pub mod host;
pub mod protocol;
