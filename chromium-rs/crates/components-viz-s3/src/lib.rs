// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/viz/common`,
//! `components/viz/host`, `components/viz/service`, `components/content_capture`,
//! `components/language`, `components/manta`, `components/printing`,
//! `components/captive_portal`, `components/split_tabs`,
//! `components/no_state_prefetch` and `components/personal_context`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/viz/common/gpu/context_lost_reason.{h,cc}`: [`context_lost_reason`].
//! - `components/viz/common/quads/frame_deadline.{h,cc}`: [`frame_deadline`].
//! - `components/viz/common/surfaces/region_capture_bounds.{h,cc}`: [`region_capture_bounds`].
//! - `components/viz/common/surfaces/subtree_capture_id.{h,cc}`: [`subtree_capture_id`].
//! - `components/viz/common/surfaces/video_capture_target.{h,cc}`: [`video_capture_target`].
//! - `components/viz/service/display/pending_swap_params.{h,cc}`: [`pending_swap_params`].
//! - `components/viz/service/frame_sinks/video_capture/in_flight_frame_delivery.{h,cc}`: [`in_flight_frame_delivery`].
//! - `components/content_capture/common/content_capture_features.{h,cc}`: [`content_capture_features`].
//! - `components/manta/features.{h,cc}`: [`manta_features`].
//! - `components/language/core/common/language_experiments.{h,cc}`: [`language_experiments`].
//! - `components/printing/browser/print_to_pdf/pdf_print_result.{h,cc}`: [`pdf_print_result`].
//! - `components/captive_portal/core/captive_portal_types.{h,cc}`: [`captive_portal_types`].
//! - `components/split_tabs/split_tab_visual_data.{h,cc}`: [`split_tab_visual_data`].
//! - `components/no_state_prefetch/common/no_state_prefetch_origin.{h,cc}`: [`no_state_prefetch_origin`].
//! - `components/viz/common/gpu/context_cache_controller.{h,cc}`: [`context_cache_controller`].
//! - `components/viz/host/client_frame_sink_video_capturer.{h,cc}`: [`client_frame_sink_video_capturer`].
//! - `components/viz/service/display/overlay_candidate_temporal_tracker.{h,cc}`: [`overlay_candidate_temporal_tracker`].
//! - `components/viz/service/frame_sinks/frame_counter.{h,cc}`: [`frame_counter`].
//! - `components/account_settings/account_setting_sync_util.{h,cc}`: [`account_setting_sync_util`].
//! - `components/guest_os/guest_os_prefs.{h,cc}`: [`guest_os_prefs`].
//! - `components/activity_reporter/activity_reporter.h`: [`activity_reporter`].
//! - `components/facilitated_payments/core/utils/facilitated_payments_ui_utils.h`:
//!   [`facilitated_payments_ui_utils`].
//! - `components/private_verification_tokens/common/private_verification_tokens_metrics.h`:
//!   [`private_verification_tokens_metrics`].
//! - `components/personal_context/core/personal_context_features.{h,cc}`: [`personal_context_features`].
//!
//! ## Differences from the C++
//!
//! - `FeatureList` is passed to the feature queries, since there is no global
//!   feature list.
//! - `TimeDelta * n` saturates, as `TimeDelta::mul` of `chromium-base` does.
//! - `GetContextLostReason` and `NameFromOrigin` panic
//!   where the C++ hits NOTREACHED.
//! - `ContextCacheController` runs on one thread, so it has no lock or sequence
//!   checker. The lock is a [`context_cache_controller::ContextLock`] trait object,
//!   and the idle callback is posted to a `TaskQueue`.
//! - `ClientFrameSinkVideoCapturer` holds its consumer weakly, and the callbacks
//!   are `Rc<dyn Fn>`. The `NOTIMPLEMENTED` mouse event of the overlay is a no-op.
//! - `FrameCounter` ignores presented frames before its first bucket. A frame of a
//!   frame sink that was not added is a debug assertion failure, and is ignored
//!   in release builds. `FrameCountingData` is a plain struct, since the mojom is
//!   not generated in `chromium-mojom`.
//! - Enum variants keep the C++ `kFoo` names, with `#![allow(non_camel_case_types)]`.
//! - `CreateActivityReporter` is not ported, as its implementation is not in any crate.
//!   Only the disabled reporter is.
//! - Float to integer casts with `as` saturate, where the C++ `static_cast` is
//!   undefined. An integer narrowing such as `int64` to `int` wraps, as the C++
//!   `static_cast<int>` does.
//!
//! ## Not ported
//!
//! - `components/personal_context/core/personal_context_features.{h,cc}`: the
//!   country restriction is not in `chromium-base`, so the features use
//!   [`personal_context_features::FeatureWithCountryRestriction`], whose country is
//!   passed in.
//! - `components/activity_reporter/activity_reporter_impl.cc` and
//!   `CreateActivityReporter`: not in any crate yet.
//! - `components/language/core/common/language_experiments.h`: the definition of
//!   `kUseButtonTranslateBubbleUi` is in no file of the source tree.

pub mod account_setting_sync_util;
pub mod activity_reporter;
pub mod captive_portal_types;
pub mod client_frame_sink_video_capturer;
pub mod content_capture_features;
pub mod context_cache_controller;
pub mod context_lost_reason;
pub mod facilitated_payments_ui_utils;
pub mod frame_counter;
pub mod frame_deadline;
pub mod guest_os_prefs;
pub mod in_flight_frame_delivery;
pub mod language_experiments;
pub mod manta_features;
pub mod no_state_prefetch_origin;
pub mod overlay_candidate_temporal_tracker;
pub mod pdf_print_result;
pub mod pending_swap_params;
pub mod personal_context_features;
pub mod private_verification_tokens_metrics;
pub mod region_capture_bounds;
pub mod split_tab_visual_data;
pub mod subtree_capture_id;
pub mod video_capture_target;
