// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/private_insights` slice.
//!
//! C++ files covered:
//!
//! - `components/private_insights/fcp_utils.h` and `fcp_utils.cc` as
//!   [`fcp_utils`]
//! - `components/private_insights/fcp_http_client.h` and `.cc` as
//!   [`fcp_http_client`]
//! - `components/allocation_recorder/crash_handler/payload.h` and `.cc` as
//!   [`payload`]
//! - `components/cast/message_port/cast/message_port_cast.h` and `.cc` as
//!   [`message_port_cast`]
//! - `components/origin_gating/core/origin_gating_cache.h` and `.cc` as
//!   [`origin_gating_cache`]
//! - `components/page_info/core/about_this_site_validation.h` and `.cc` as
//!   [`about_this_site_validation`]
//! - `components/tabs/public/tab_handle_factory.h` and
//!   `components/tabs/impl/tab_handle_factory.cc` as [`tab_handle_factory`]
//! - `components/safe_search_api/safe_search_util.h` and `.cc` as
//!   [`safe_search_util`]
//! - `components/prefs/in_memory_pref_store.h` and `.cc` as
//!   [`in_memory_pref_store`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/proto_extras/proto_matchers.h`. It holds gMock matchers for
//!   protocol buffers, which exist only for the C++ tests. The Rust tests
//!   compare the values with `assert_eq!`.
//!
//! ## Tests not ported
//!
//! None of the C++ unit tests of these files is left out. The tests of
//! `components/private_insights/fcp_http_client_unittest.cc` (21 tests) and
//! `components/allocation_recorder/crash_handler/payload_unittest.cc` (5 tests)
//! are in [`fcp_http_client`] and [`payload`]. The other test files are in their
//! modules, as before. `components/cast/message_port/cast` has no unit test of its
//! own: its tests in [`message_port_cast`] are new.
//!
//! ## Differences from the C++
//!
//! - The FCP library is not in the tree, so [`fcp_utils`] has its own
//!   [`fcp_utils::FcpMethod`], [`fcp_utils::HeaderList`],
//!   [`fcp_utils::FcpHttpRequest`] and [`fcp_utils::Status`] in place of
//!   `fcp::client::http` and `absl::Status`. The status keeps the codes that
//!   the helpers use, with the names of absl's codes.
//! - `CountdownLatch` is an atomic count with a `Mutex` and a `Condvar`, in
//!   place of `base::WaitableEvent`.
//! - Header values and other text from the network are bytes (`Vec<u8>`), not
//!   `String`.
//! - The Google URL checks read a [`components_regional_capabilities_s1::google_util::GoogleEnv`]
//!   instead of the C++ globals. The public suffix list is a parameter.
//! - `origin_gating_cache` computes the site of an origin with the URL functions
//!   and the suffix list passed to each call. The C++ uses the built-in list.
//! - `about_this_site_validation` reads the messages through traits, since the
//!   `about_this_site_metadata` messages are not generated in `chromium-proto`.
//! - For a YouTube url, `YouTubeRestrictMode::Off` and `Count` panic in
//!   [`safe_search_util::force_youtube_restrict`], as the C++ `NOTREACHED()` of
//!   that switch does. The header's comment says that `Off` is not supported.
//! - `InMemoryPrefStore` uses `RefCell`. Observers are copied before each
//!   notification. An observer that an earlier call of the same notification
//!   removed is skipped, as `ObserverList` does; an observer added during a
//!   notification is not called in it. A `visit` passed to `get_mutable_value`
//!   runs while the values are borrowed.
//! - `fcp_http_client`: the FCP interfaces are traits of this module, and
//!   `FcpHttpClient`, `FcpHttpRequestHandle` and `FcpHttpRequestManager` are
//!   concrete types. The network is [`fcp_http_client::UrlLoaderFactory`], which
//!   gets a [`fcp_http_client::ResourceRequestSpec`] with the FCP settings (no-CORS
//!   mode, redirects followed, no credentials) and reports the events of a
//!   request to a [`fcp_http_client::RequestSink`].
//!   The UI sequence is a `TaskQueue`, reached through a `RemotePoster`, and
//!   every call of the C++ on that sequence runs as a task of it. The runners
//!   are behind a `Mutex`, and their completion closures run after the lock is
//!   released. The histograms go to a [`fcp_http_client::HistogramRecorder`].
//!   The debug checks of sequences (`DCHECK_CALLED_ON_VALID_SEQUENCE`),
//!   `DETACH_FROM_SEQUENCE` and the `VLOG` lines are not ported. The traffic
//!   annotation is a [`net_log_s1`] tag with the unique ID of the C++ annotation;
//!   its text is not kept.
//! - `fcp_http_client`: the loader does not wait for `resume` between chunks:
//!   each chunk is handled in its own task, in order.
//! - `payload`: the protocol buffer `allocation_recorder.Payload` is written as
//!   Rust types with the presence rules of proto3. The recorder is the trait
//!   [`payload::AllocationTraceRecorder`]. `total_number_of_collisions` is set
//!   only when the recorder reports collisions, which is the recorder's choice
//!   in place of the C++ build flag.
//! - `message_port_cast`: the message codec and the Mojo connector are passed in,
//!   since the C++ uses process-wide ones. A port is found in the ports made on
//!   the same thread. A receiver runs with no borrow of its port held, so it may
//!   post, close or check `can_post_message` on that port during a message or a
//!   pipe error, as in C++. The connector factory is called with no borrow of
//!   the port held, since `set_receiver` takes the port out while it binds.
//!   Incoming messages are read with the steps of
//!   `WebMessagePort::accept_incoming` of `third_party_blink_s4`, which is not
//!   called because it runs the receiver inside its `&mut` borrow. A pipe error
//!   is recorded in the port object of this module, not in the `WebMessagePort`.
//! - `tab_handle_factory`: `SessionMappedTabHandleFactory::get_instance` keeps one
//!   factory per object type for each thread, since an `Rc` cannot be a process
//!   static. It is generic over the object type, as no crate has `TabInterface`.

pub mod about_this_site_validation;
pub mod fcp_http_client;
pub mod fcp_utils;
pub mod in_memory_pref_store;
pub mod message_port_cast;
pub mod origin_gating_cache;
pub mod payload;
pub mod safe_search_util;
pub mod tab_handle_factory;
