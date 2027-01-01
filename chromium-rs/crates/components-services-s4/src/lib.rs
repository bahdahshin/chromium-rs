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
//! This crate has not been accepted, because some of its files are not ported,
//! and most have not been compared with the C++.
//!
//! ## Not ported
//!
//! This crate is not complete. `PORTED.tsv` marks each function of the files
//! below as `missing`, with the reason:
//!
//! - `components/services/storage/public/cpp/big_io_buffer.{h,cc}`. A shared
//!   memory `BigBuffer` has bytes that no crate can map, so the span of the
//!   buffer cannot be ported.
//! - `components/enterprise/net/core/proxy_bypass_url_loader_factory.{h,cc}`.
//!   It needs the mojom `URLLoaderFactory` with the `ResourceRequest` of the C++
//!   interface, and its `Clone` keeps the object alive through the receiver set.
//! - `components/enterprise/platform_auth/url_session_url_loader.h`. Its
//!   platform part is the Apple URL session, which Linux does not build.
//! - `components/performance_manager/`: `owned_objects.h` and
//!   `registered_objects.h` are ported, but these are not: the frame context,
//!   the origin in browsing instance context, the graph change and graph
//!   operations headers, and the site data cache holder.
//!
//! ## Tests not ported
//!
//! - `components/enterprise/net/core/proxy_bypass_url_loader_factory_unittest.cc`.
//!   Its tests need the factory above.
//!
//! All other C++ unit tests of the files that are ported are in their modules:
//! `app_unittest.cc`, `digital_asset_links_handler_unittest.cc`,
//! `http_header_injection_rule_unittest.cc`, `owned_objects_unittest.cc`,
//! `registered_objects_unittest.cc` and `merge_samples_unittest.cc`.
//! `http_header_injection_rule.rs` has the five tests of its C++ file, and
//! `digital_asset_links_handler.rs` has the 17 tests of its file. The 17 cases
//! of the transient error test run in one Rust test.
//!
//! ## Differences from the C++
//!
//! - `App::operator==` is the `PartialEq` implementation. It compares the same
//!   fields in the same order as the C++, and stops at the first difference.
//! - `App::Clone` is [`app::App::clone_app`], which returns a `Box`.
//! - `ProtocolHandlerInfo::AsDebugValue` writes the canonical URL spec as text.
//!   The spec of a `GURL` is ASCII, so the conversion keeps every byte.
//! - `digital_asset_links_handler`: the URL loader is the trait
//!   `SharedUrlLoaderFactory`, and the DevTools console is the trait
//!   `DevToolsConsole`. The handler holds the console weakly, and logs to
//!   stderr when it is gone, as the C++ logs when its `WeakPtr` is null. The
//!   JSON parser of `chromium-base` does not return the error message of
//!   `JSONReader`, so the parse failure message ends after its colon. The
//!   callback of a download runs only while the handler is alive: if the
//!   handler is dropped first, the callback is dropped without running.
//! - `owned_objects` and `registered_objects`: each `CHECK` is an `assert!`.
//!   The death checks of the C++ tests are `catch_unwind` checks. The
//!   `OwnedObjects` values are kept in a `Vec`, and the objects are taken by
//!   address. `RegisteredObjects` holds references, not owning pointers, and
//!   its sorted order is kept by binary search. The sequence checker is not
//!   ported. The methods take `&self` or `&mut self`, so Rust enforces one
//!   thread at a time.
//! - `merge_samples`: `base::SamplingHeapProfiler::Sample` has only the fields
//!   that the merge reads (`size`, `total`, `stack` and `resident_total`). The
//!   stack addresses are `usize`. The sums wrap, as unsigned C++ sums do.
//! - `action_context`: the C++ `component` field exists only on ChromeOS. Here
//!   it exists on every platform, and `ActionDestination::empty` checks it. No
//!   Linux caller sets it, so the result is the same as the Linux branch.
//! - `client_certificates_prefs`: the registrations use no flags, as the C++
//!   defaults do.
//! - `file_patcher_mojom_traits`: the `EnumTraits` specialization is the struct
//!   `EnumTraitsZucchiniStatus` with the functions `to_mojom` and `from_mojom`.

pub mod action_context;
pub mod app;
pub mod cannot_freeze_reason;
pub mod capability_access;
pub mod client_certificates_prefs;
pub mod digital_asset_links_handler;
pub mod file_patcher_mojom_traits;
pub mod http_header_injection_rule;
pub mod merge_samples;
pub mod owned_objects;
pub mod protocol_handler_info;
pub mod registered_objects;
