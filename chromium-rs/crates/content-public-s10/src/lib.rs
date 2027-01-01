// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/public/browser`,
//! `content/public/common`, `content/public/utility`, `content/common` and
//! `content/services` trees.
//!
//! ## State
//!
//! This crate has not been accepted, because some functions are not ported,
//! and no reviewer has compared its files with the C++ yet.
//!
//! ## Files ported
//!
//! - `content/public/browser/attribution_data_model.h` and `.cc`, in
//!   [`attribution_data_model`].
//! - `content/public/browser/origin_trial_status_change_details.h` and `.cc`,
//!   in [`origin_trial_status_change_details`].
//! - `content/public/browser/service_worker_registration_information.h` and
//!   `.cc`, in [`service_worker_registration_information`].
//! - `content/public/browser/ssl_status.h` and `.cc`, in [`ssl_status`].
//! - `content/common/input/synthetic_pinch_gesture_params.h` and `.cc`, in
//!   [`synthetic_pinch_gesture_params`].
//! - `content/public/common/child_process_id_util.h` and `.cc`, in
//!   [`child_process_id_util`].
//! - `content/public/common/referrer_type_converters.h` and `.cc`, in
//!   [`referrer_type_converters`].
//! - `content/public/utility/utility_thread.h` and `.cc`, in
//!   [`utility_thread`].
//! - `content/services/resource_broker/body_pump.h` and `.cc`, in
//!   [`body_pump`]. The pipe helpers it needs are in `mojo_pipe`.
//! - `content/common/service_worker/forwarded_race_network_request_url_loader_factory.h`
//!   and `.cc`, in [`service_worker_forwarded_race`].
//! - `content/common/trace_utils.h`, in [`trace_utils`].
//! - `content/public/browser/document_ref.h` and `.cc`, in [`document_ref`].
//! - `content/public/browser/browsing_data_remover_delegate.h`, in
//!   [`browsing_data_remover_delegate`].
//! - `content/public/browser/shared_cors_origin_access_list.h`, in
//!   [`shared_cors_origin_access_list`].
//! - `content/public/browser/cors_origin_pattern_setter.h` and `.cc`, in
//!   [`cors_origin_pattern_setter`].
//! - `content/public/browser/download_item_utils.h`, in [`download_item_utils`].
//! - `content/public/browser/manifest_icon_downloader.h`, in
//!   [`manifest_icon_downloader`].
//! - `content/public/browser/origin_trials_controller_delegate.h`, in
//!   [`origin_trials_controller_delegate`].
//! - `content/public/browser/preloading_data.h`, in [`preloading_data`].
//! - `content/public/browser/smart_card_delegate.h`, in [`smart_card_delegate`].
//! - `content/public/browser/spare_render_process_host_manager.h`, in
//!   [`spare_render_process_host_manager`].
//! - `content/public/browser/surface_embed_connector.h`, in
//!   [`surface_embed_connector`].
//! - `content/public/browser/url_loader_throttles.h`, in [`url_loader_throttles`].
//! - `content/public/browser/web_contents_based_canceller.h`, in
//!   [`web_contents_based_canceller`].
//! - `content/public/browser/webid/federated_embedder_login_request.h`, in
//!   [`federated_embedder_login_request`].
//!
//! The headers of the browser classes that the crate has no types for are
//! ported as traits (for example [`smart_card_delegate::SmartCardDelegate`]).
//! Their functions are declared in the header and defined in a `.cc` file
//! outside this slice, so the embedder implements them.
//!
//! ## Not ported
//!
//! - `content/public/browser/manifest_icon_downloader.cc` is outside this
//!   slice. Its bodies of `Download`, `PadIconToSquare`, and `IsUsableIconSize`
//!   are declared as trait methods only, and the private helpers are not
//!   ported.
//! - `content/public/browser/webid/federated_embedder_login_request.h`:
//!   `Set`, `Get`, `Remove`, the `WebContentsObserver` overrides,
//!   `RegisterCompletion`, and the timeout timer are not ported. They need
//!   `WebContentsUserData`, `WebContentsObserver`, and `OneShotTimer`, which are
//!   not wired to this crate.
//! - `content/public/browser/download_item_utils.h`: the functions are
//!   declared as trait methods only, and `DownloadItem` is not ported.
//! - `content/services/resource_broker/body_pump.cc`: `ThreadCpuTimeNow` is not
//!   ported. The standard library has no per-thread CPU clock, so
//!   `BodyPumpResult::pump_cpu_time` is always zero.
//! - `content/public/browser/cors_origin_pattern_setter.cc` and
//!   `shared_cors_origin_access_list.h`: the factory `Create` is a trait of
//!   its own, [`shared_cors_origin_access_list::SharedCorsOriginAccessListFactory`].
//!
//! ## Tests not ported
//!
//! - The unit tests of `body_pump_unittest.cc` and
//!   `forwarded_race_network_request_url_loader_factory_unittest.cc` are ported
//!   in [`body_pump_tests`] and [`service_worker_forwarded_race_tests`].
//! - The C++ directories have no unit tests for the other headers above.
//!
//! ## Differences from the C++
//!
//! - `AttributionDataModel` is a trait. Its methods take `&mut self`, and the
//!   callbacks are boxed `FnOnce`.
//! - `OriginTrialStatusChangeDetails::operator<<` is the `Display` trait. It
//!   writes the same text.
//! - The C++ `bool` members that the default constructor leaves unset start
//!   as `false`.
//! - `SSLStatus` is a `Clone` struct with `Option<Arc<dyn X509Certificate>>`
//!   for `scoped_refptr<net::X509Certificate>`. Its constructor from
//!   `net::SSLInfo` is the function `SSLStatus::from_ssl_info`.
//! - `ServiceWorkerRegistrationInformation` is not `Clone`, as in C++.
//! - The `ContentStatusFlags` values are associated constants of `SSLStatus`.
//! - `BodyPump` takes the `Primitives` of `crypto-s1` for hashing, and its
//!   handles are always valid, so the C++ `CHECK(is_valid)` calls are not
//!   needed. `BodyPumpResult` is a named struct instead of a nested `Result`.
//! - `FusePipes` and `MakeSelfOwnedReceiver` are emulated in `pipe_fusing`: a
//!   receiver is bound to a forwarding target, and it is kept alive until its
//!   disconnect handler releases it.
//! - `take_url_loader` returns `Option`, and `SafeRef` is a `Weak` reference.
//!   `DocumentRef::as_render_frame_host` panics if the frame was destroyed, as
//!   `base::SafeRef` does.
//! - `UtilityThread` and `ChildThread` are traits. `UtilityThread::Get` reads
//!   a thread-local weak reference, and `UtilityThreadRegistration` restores the
//!   previous value on drop.
//! - `TraceReturnReason` takes its sink as a `TraceEventSink` trait, and its drop
//!   asserts that a return reason was set.

pub mod attribution_data_model;
pub mod body_pump;
#[cfg(test)]
mod body_pump_tests;
pub mod browsing_data_remover_delegate;
pub mod child_process_id_util;
pub mod cors_origin_pattern_setter;
pub mod document_ref;
pub mod download_item_utils;
pub mod federated_embedder_login_request;
pub mod manifest_icon_downloader;
pub mod mojo_pipe;
#[cfg(test)]
pub mod mojo_pipe_fake;
pub mod origin_trial_status_change_details;
pub mod origin_trials_controller_delegate;
pub mod pipe_fusing;
pub mod preloading_data;
pub mod referrer_type_converters;
pub mod service_worker_forwarded_race;
#[cfg(test)]
mod service_worker_forwarded_race_tests;
pub mod service_worker_registration_information;
pub mod shared_cors_origin_access_list;
pub mod smart_card_delegate;
pub mod spare_render_process_host_manager;
pub mod ssl_status;
pub mod surface_embed_connector;
pub mod synthetic_pinch_gesture_params;
pub mod trace_utils;
pub mod url_loader_throttles;
pub mod utility_thread;
pub mod web_contents_based_canceller;
