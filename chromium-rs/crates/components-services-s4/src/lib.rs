// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of this slice listed in `PORTED.tsv`: files of
//! `components/services/app_service/public/cpp/`, `components/services/heap_profiling/`,
//! `components/services/storage/`, `components/services/patch/`,
//! `components/content_relationship_verification/`, `components/enterprise/` and
//! `components/performance_manager/`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/enterprise/platform_auth/url_session_url_loader.h`. The
//!   directory is Apple-only: its `BUILD.gn` (`components/enterprise/platform_auth/BUILD.gn`)
//!   starts with `assert(is_mac)`, and the header includes `<Foundation/Foundation.h>`
//!   without a preprocessor condition. Its rows are `other-system Apple`.
//!
//! ## Tests not ported
//!
//! - `components/enterprise/net/core/proxy_bypass_url_loader_factory_unittest.cc`,
//!   `CloneReturnsNullWhenWrappedCloneIsNull`. The `clone_pending` method of
//!   `SharedURLLoaderFactory` in `services-network-s1` returns a `Box`, not an
//!   `Option`, so a wrapped factory whose clone is null cannot be expressed.
//!   The other test, `InjectsLoadFlags`, is ported as three tests. They call
//!   the factory directly, through a pending factory, and through a mojo pipe.
//!
//! The other C++ unit tests of the ported files are in their modules:
//! `app_unittest.cc` in `app.rs`, `digital_asset_links_handler_unittest.cc` in
//! `digital_asset_links_handler.rs` (16 `TEST_F` and one `TEST_P` with 17 cases,
//! which run in one Rust test), `http_header_injection_rule_unittest.cc` in
//! `http_header_injection_rule.rs`, `owned_objects_unittest.cc` in
//! `owned_objects.rs`, `registered_objects_unittest.cc` in `registered_objects.rs`
//! and `merge_samples_unittest.cc` in `merge_samples.rs`.
//!
//! ## Differences from the C++
//!
//! - `App::operator==` is the `PartialEq` implementation. It compares the same
//!   fields in the same order as the C++, and stops at the first difference.
//! - `App::Clone` is [`app::App::clone_app`], which returns a `Box`.
//! - `App::SetExtraField` takes a `base::Value`, not any type that converts to
//!   one.
//! - `ProtocolHandlerInfo::AsDebugValue` writes the canonical URL spec as text.
//!   The spec of a `GURL` is ASCII, so the conversion keeps every byte.
//! - `digital_asset_links_handler`: the URL loader is the trait
//!   `SharedUrlLoaderFactory`, and the DevTools console is the trait
//!   `DevToolsConsole`. The request carries `retry_on_network_change`, which is
//!   `RETRY_ON_NETWORK_CHANGE` of the C++. The JSON parser of `chromium-base`
//!   does not return the error message of `JSONReader`, so the parse failure
//!   message ends after its colon. The callback of a download runs only while
//!   the handler is alive: if the handler is dropped first, the callback is
//!   dropped without running.
//! - `owned_objects`: `OwnedObjectEvents` replaces the member function pointers
//!   of the C++ template. Each `CHECK` is an `assert!`, and the death checks of
//!   the C++ tests are `catch_unwind` checks. The objects are kept in a `Vec`,
//!   and `release_objects` takes them back in the reverse order of passing. The
//!   C++ order is the order of a hash set, which is not specified.
//! - `graph_operations`: the static functions of `GraphOperations` are default
//!   methods of the trait `GraphOperations`, over the traits `PageNode`,
//!   `FrameNode`, `ProcessNode` and `WorkerNode` with the calls that the walks of
//!   `graph_impl_operations.cc` make. The pages and processes come back in the
//!   order of first appearance, not in pointer order. `CHECK(page)` is not
//!   ported, since the page is a reference. `CHECK(!frame_tree_node_id.is_null())`
//!   is an `assert!`. The tests use a small graph of their own.
//! - `registered_objects`: each `CHECK` is an `assert!`. `RegisteredObjects`
//!   holds references, not owning pointers, and its sorted order is kept by
//!   binary search. The sequence checker is not ported. The methods take
//!   `&self` or `&mut self`, so Rust enforces one thread at a time.
//! - `merge_samples`: `base::SamplingHeapProfiler::Sample` has only the fields
//!   that the merge reads (`size`, `total`, `stack` and `resident_total`). The
//!   stack addresses are `usize`. The sums wrap, as unsigned C++ sums do. A
//!   size of 0 gives a saturated count, since the float-to-integer cast of Rust
//!   saturates.
//! - `action_context`: the C++ `component` field of `ActionDestination` exists
//!   only on ChromeOS. Here it exists on every platform, and `empty` checks it.
//!   No Linux caller sets it, so the result is the same as the Linux branch.
//! - `client_certificates_prefs`: the registrations use no flags, as the C++
//!   defaults do.
//! - `big_io_buffer`: the owned buffer is the trait `BigBufferStorage`. The
//!   generated `BigBuffer` gives the bytes of a `Bytes` buffer. `with_size`
//!   gives zero bytes at every size, and the C++ `BigBuffer(size)` leaves
//!   inline bytes uninitialized and uses shared memory above 64 KiB. A
//!   `SharedMemory` buffer has no mapping here, so its span is empty and its
//!   size is 0. It is returned intact by `take_buffer`. After a take, the buffer
//!   is `InvalidBuffer`, as a moved-from `BigBuffer` is in C++.
//! - `file_patcher_mojom_traits`: the `EnumTraits` specialization is the struct
//!   `EnumTraitsZucchiniStatus` with the functions `to_mojom` and `from_mojom`.
//! - `cannot_freeze_reason`: the strings are those of
//!   `components_url_pattern_index_s1::cannot_freeze_reason`, which has the enum.
//! - `graph_change`: the nodes are the type parameters `N` and `P`, and the
//!   C++ null pointers are `None`. `base::Process::Priority` is the enum
//!   `ProcessPriority`, with its values.
//! - `site_data_cache_holder`: the user data of a browser context is the trait
//!   `SupportsSiteDataCache`. The C++ user data holds the cache by a raw
//!   reference, and here it holds an `Rc`, so the attached cache is kept alive
//!   while it is attached. The `DCHECK_CURRENTLY_ON` is not ported.
//! - `frame_context` and `origin_in_browsing_instance_context`: only the members
//!   and the comparisons and hashes of the headers are ported. The `FrameNode`
//!   is the type parameter `N`. The other member functions are in `.cc` files
//!   outside this slice.
//! - `proxy_bypass_url_loader_factory`: the receivers of `Clone(PendingReceiver)`
//!   hold the shared state of the factory, which is the wrapped factory and the
//!   receiver set. While a pipe is open the receiver set and its receivers form
//!   a cycle, as in C++. A pipe that closes removes its receiver, and the cycle
//!   ends. The `Clone()` of `SharedURLLoaderFactory` cannot return null, see the
//!   test above.

pub mod action_context;
pub mod app;
pub mod big_io_buffer;
pub mod cannot_freeze_reason;
pub mod capability_access;
pub mod client_certificates_prefs;
pub mod digital_asset_links_handler;
pub mod file_patcher_mojom_traits;
pub mod frame_context;
pub mod graph_change;
pub mod graph_operations;
pub mod http_header_injection_rule;
pub mod merge_samples;
pub mod origin_in_browsing_instance_context;
pub mod owned_objects;
pub mod protocol_handler_info;
pub mod proxy_bypass_url_loader_factory;
pub mod registered_objects;
pub mod site_data_cache_holder;
