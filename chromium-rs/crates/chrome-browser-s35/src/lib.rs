// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `chrome/browser` from the `chrome-browser-s35` slice.
//!
//! Each C++ file below has a module of the same name.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chrome/browser/context_hub/topics/topics_feedback_exporter.{h,cc}` as
//!   [`topics_feedback_exporter`]
//! - `chrome/browser/device_identity/chromeos/token_encryptor.{h,cc}` as
//!   [`token_encryptor`]
//! - `chrome/browser/enterprise/connectors/analysis/content_analysis_sdk_manager.{h,cc}`
//!   as [`content_analysis_sdk_manager`]
//! - `chrome/browser/enterprise/reporting/browser_launch/scoped_initial_command_line.{h,cc}`
//!   as [`scoped_initial_command_line`]
//! - `chrome/browser/extensions/api/identity/extension_token_key.{h,cc}` as
//!   [`extension_token_key`]
//! - `chrome/browser/extensions/api/identity/identity_mint_queue.{h,cc}` as
//!   [`identity_mint_queue`]
//! - `chrome/browser/extensions/api/messaging/native_message_echo_host.{h,cc}` as
//!   [`native_message_echo_host`]
//! - `chrome/browser/extensions/extension_view.h` as [`extension_view`]
//! - `chrome/browser/glic/common/observable_value.h` as [`observable_value`]
//! - `chrome/browser/glic/glic_tab_restore_data.{h,cc}` as
//!   [`glic_tab_restore_data`]
//! - `chrome/browser/glic/media/glic_media_page_cache.{h,cc}` as
//!   [`glic_media_page_cache`]
//! - `chrome/browser/lifetime/termination_notification.{h,cc}` as
//!   [`termination_notification`]
//! - `chrome/browser/media/media_engagement_preloaded_list.{h,cc}` as
//!   [`media_engagement_preloaded_list`]
//! - `chrome/browser/media/mirroring_service_host.{h,cc}` as
//!   [`mirroring_service_host`]
//! - `chrome/browser/media/webrtc/webrtc_log_buffer.{h,cc}` as
//!   [`webrtc_log_buffer`]
//! - `chrome/browser/metrics/tab_stats/tab_stats_observer.h` as
//!   [`tab_stats_observer`]
//!
//! ## Not ported
//!
//! Nothing in the slice is left out, except the parts named in "Tests not
//! ported" below.
//!
//! ## Tests not ported
//!
//! - `media_engagement_preloaded_list_unittest.cc`: `CheckOriginIsPresent` and
//!   `CheckOriginIsPresent_UnsecureSchemes`. They load the preloaded list from
//!   `test.pb` in `DIR_GEN_TEST_DATA_ROOT`, which is generated at build time
//!   and is not in the tree, so they cannot run here.
//! - `media_engagement_preloaded_list_unittest.cc`: `ParseFromFileAndLoadFromData`
//!   is ported without its part that checks the sample data of `test.pb`, for the
//!   same reason.
//!
//! All other TEST and TEST_F counterparts of the files above are ported in the
//! `tests` module of their file.
//!
//! ## Differences from the C++
//!
//! - Thread checks (`DCHECK_CURRENTLY_ON`, `SEQUENCE_CHECKER`) are not ported.
//!   Objects that hold `Rc` or `RefCell` are used on one thread only.
//! - [`termination_notification`] keeps its callback list and its "already
//!   notified" flag per thread (`thread_local!`), since its callbacks are not
//!   `Send`. The C++ keeps them once per process.
//! - [`extension_token_key::ExtensionTokenKey`] has `Ord` and `Eq` in addition
//!   to `operator<`. Both use the same key as `operator<`.
//! - [`observable_value`]: the receiver overloads that take a callback with a
//!   parameter or without one are closures (`add_observer`,
//!   `add_observer_closure`, and so on). `Set` returns whether the value
//!   changed, where the C++ returns nothing. The ParamType `static_assert`s are
//!   not ported: Rust always passes `&T`. Callers get `Rc<T>` from `get` and
//!   `value`.
//! - [`identity_mint_queue`]: requests are `Rc<dyn IdentityMintRequest>`, since
//!   the queue keeps them after the caller drops its handle.
//! - [`scoped_initial_command_line`]: `GetInitialBrowserCommandLine` takes the
//!   process command line as an argument. `chromium-base` has no
//!   `CommandLine::ForCurrentProcess`.
//! - [`content_analysis_sdk_manager`]: the SDK client is a trait
//!   ([`content_analysis_sdk_manager::SdkClientFactory`]). The default factory
//!   creates no clients. The C++ `FakeContentAnalysisSdkManager` is in
//!   `chrome/browser/enterprise/connectors/test/`, outside this slice, so the
//!   tests use a local fake. The default and testing managers are `thread_local!`.
//! - [`token_encryptor`]: the weak-encryption entry points take an `is_test` flag
//!   and panic when it is false. The hex helpers are local, since the crate has
//!   no hex module.
//! - [`media_engagement_preloaded_list`]: the `PreloadedData` proto from
//!   `media_engagement_preload.proto` is written by hand in this crate, because
//!   the proto is not in `chromium-proto`. The list uses `RefCell` and `Cell`
//!   fields and `&self` methods, and `get_weak_ptr` takes `&Rc<Self>`.
//!   `get_instance` is one list per thread.
//! - [`mirroring_service_host`]: the mirroring mojom types are not in
//!   `chromium-mojom`, so the host's types are associated types of the trait.
//! - [`native_message_echo_host`]: the C++ `GetDict()` CHECK on a non-dictionary
//!   message is replaced by closing the channel with
//!   `K_HOST_INPUT_OUTPUT_ERROR`.
//! - [`webrtc_log_buffer`]: only the Linux buffer size is ported. The Android
//!   size is not, because the slice builds for Linux.
//! - [`topics_feedback_exporter`]: the context_hub mojom types are written as
//!   local structs and enums in its `mojom` module, since they are not in
//!   `chromium-mojom`. The bundle is compact JSON. The C++ pretty-prints it,
//!   and `chromium-base` has no pretty printer. The keys and values are the
//!   same, only the whitespace differs. Counts that do not fit in `u32` or `i32`
//!   saturate rather than CHECK. The nested `TopicsFeedbackExportContext::FinchGroup`
//!   is the top-level struct [`topics_feedback_exporter::FinchGroup`].
//! - [`tab_stats_observer`]: `base::CheckedObserver` is not ported. The
//!   observer is a trait with default methods.
pub mod content_analysis_sdk_manager;
pub mod extension_token_key;
pub mod extension_view;
pub mod glic_media_page_cache;
pub mod glic_tab_restore_data;
pub mod identity_mint_queue;
pub mod media_engagement_preloaded_list;
pub mod mirroring_service_host;
pub mod native_message_echo_host;
pub mod observable_value;
pub mod scoped_initial_command_line;
pub mod tab_stats_observer;
pub mod termination_notification;
pub mod token_encryptor;
pub mod topics_feedback_exporter;
pub mod webrtc_log_buffer;
