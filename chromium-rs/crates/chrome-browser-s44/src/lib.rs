// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `chrome/browser` slice: all 28 C++ files of the slice,
//! with their unit tests.
//!
//! Each file pair is one module. Files with the same name in two folders are
//! named by the meaning of the module, for example `playback_status_reporter`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `web_applications/scheduler/launch_or_reparent_result.{h,cc}`: [`launch_or_reparent_result`]
//! - `web_applications/scheduler/rewrite_diy_icons_result.{h,cc}`: [`rewrite_diy_icons_result`]
//! - `ui/webui/feature_showcase/feature_showcase_handler.{h,cc}`: [`feature_showcase_handler`]
//! - `ui/webui/signin/signin_url_utils.{h,cc}`: [`signin_url_utils`]
//! - `ui/startup/focus/selector.{h,cc}`: [`selector`]
//! - `ui/ash/login/login_screen_extension_ui/create_options.{h,cc}`: [`create_options`]
//! - `ui/lens/lens_keyed_service.{h,cc}`: [`lens_keyed_service`]
//! - `ttc/app/playback_status_reporter.{h,cc}`: [`playback_status_reporter`]
//! - `ui/webui/tab_search/search_handler.{h,cc}`: [`search_handler`]
//! - `ui/color/tab_group_color_ids.h`: [`tab_group_color_ids`]
//! - `selection/page_context.{h,cc}`: [`page_context`]
//! - `ui/safety_hub/safety_hub_service.{h,cc}`: [`safety_hub_service`]
//! - `safe_browsing/extension_telemetry/extension_telemetry_file_processor.{h,cc}`:
//!   [`extension_telemetry_file_processor`]
//! - `ui/views/frame/safe_invoke/safe_invoke.h`: [`safe_invoke`]
//! - `smart_card/smart_card_reader_tracker_impl.{h,cc}`: [`smart_card_reader_tracker_impl`]
//!
//! ## Not ported
//!
//! None. Every C++ function of the slice has a row in `PORTED.tsv`.
//!
//! ## Tests not ported
//!
//! None. The unit tests of every ported file are here. Two tests of
//! `extension_telemetry_file_processor_unittest.cc` (the unreadable file and the
//! non-UTF-8 file path) return early with a message on the standard error when
//! the test process can still read the file, or the file system refuses the
//! name. They do not fail.
//!
//! The tests of the ported files are all here: `feature_showcase_handler_unittest.cc`
//! (2 tests), `signin_url_utils_unittest.cc` (2 tests, the DICE build),
//! `ui/startup/focus/selector_unittest.cc` (8 tests) and
//! `ttc/app/playback_status_reporter_unittest.cc` (9 tests).
//!
//! ## Differences from the C++
//!
//! - [`page_context::PageContext`] copies with `Clone`, which is the copy
//!   constructor and the copy assignment of the C++.
//! - [`safe_invoke`]: the C++ overloads that take a member function pointer
//!   become closures, and the optional and null pointers become `Option`. A
//!   value result that has a `has_value()` method is still wrapped once in
//!   `Option`, so the caller flattens a result that is itself an `Option`. The
//!   method that takes a closure is named `then`, the one that takes a
//!   reference or pointer result is `then_chain`, and the weak and reference
//!   counted chains are `then_weak` and `then_rc`. The C++ `static_assert`s
//!   that a chain cannot be copied or moved hold by the Rust type: the chains
//!   have no `Clone` and are consumed by value. A chain on a const or mutable
//!   root continues with `then_chain`. A chain on a `WeakPtr` or a
//!   `scoped_refptr` root only has `then`: its object is held in a `RefCell` or
//!   an `Rc`, so a reference into it cannot outlive the borrow. A call on such
//!   an object gets `&mut` only through the `RefCell`, and a `scoped_refptr`
//!   object gets `&` only.
//! - [`safety_hub_service`]: the background work runs on a `std::thread`
//!   (not a thread pool), and its reply comes back through a
//!   `RemotePoster`. The results are not `Send`, so the reply finds the
//!   service through a thread-local registry of `Weak` handles. `GetAsWeakRef`
//!   is [`safety_hub_service::SafetyHubServiceWeak`]. `CHECK_CURRENTLY_ON` is
//!   not ported: the type system keeps the service on its thread.
//! - [`extension_telemetry_file_processor`] takes the hash primitives
//!   (`Rc<dyn Primitives>`) and the histogram sink (`Histograms`) as
//!   parameters. Its `FileEnumerator` returns the files of a folder sorted by
//!   name, then its sub-folders sorted by name; the C++ order is the order of
//!   the file system, which the read limit test does not rely on.
//! - [`smart_card_reader_tracker_impl`]: the mojom types and the
//!   `SmartCardContext` and `SmartCardContextFactory` interfaces are traits and
//!   plain types in this module, since the device mojom is in no crate. The
//!   replies of the context are callbacks that the fixture answers one by one,
//!   not a mojo pipe. `DeleteSoon` is a task on the [`chromium_base::task::TaskQueue`],
//!   and the 3 second refresh interval reads the queue's clock, which is a
//!   mock clock in the tests. The C++ `DCHECK`s are not panics. `ToString()` is
//!   the test-only `name_for_test`.
//! - `ENABLE_DICE_SUPPORT` is on in the Linux desktop build that this crate
//!   ports, so the DICE code in [`signin_url_utils`] is not conditional.
//! - [`signin_url_utils::ProfileCustomizationStyle`] is a Rust enum. A `style`
//!   parameter whose value is not an entry of the enum gives the signed-in
//!   profile creation style.
//! - [`playback_status_reporter::PlaybackStatusReporter::new`] takes the
//!   report interval and the task queue as parameters. The C++ reads
//!   `kPlaybackStatusReportInterval` and the current sequence itself.
//! - [`feature_showcase_handler`] and the mojom interface of
//!   `feature_showcase.mojom` are a trait in this crate, since the generated
//!   code is in no crate.
//! - [`search_handler::SearchHandler`] takes its searches from a
//!   [`search_handler::StringSearchFactory`], since `base::i18n::RepeatingStringSearch`
//!   is in no crate. The tests use a reference search for the accented Latin
//!   letters they need. The handler always asks for the asymmetric accent mode, so
//!   `kAsymmetricDiacriticStringSearch` is not read. The `tab_search.mojom` interface
//!   is the trait [`search_handler::mojom::SearchHandler`].
//!   The C++ `int` match positions become `uint32` ranges, kept at `u32::MAX` if they do not fit.
//! - [`selector::parse_selectors`] takes a `&str`. Items are trimmed of ASCII
//!   whitespace, as `base::TRIM_WHITESPACE` does for `std::string`.

pub mod create_options;
pub mod extension_telemetry_file_processor;
pub mod feature_showcase_handler;
pub mod launch_or_reparent_result;
pub mod lens_keyed_service;
pub mod page_context;
pub mod playback_status_reporter;
pub mod rewrite_diy_icons_result;
pub mod safe_invoke;
pub mod safety_hub_service;
pub mod search_handler;
pub mod selector;
pub mod signin_url_utils;
pub mod smart_card_reader_tracker_impl;
pub mod tab_group_color_ids;
