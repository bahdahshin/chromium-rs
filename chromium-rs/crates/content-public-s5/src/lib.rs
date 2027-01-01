// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/public/browser` and
//! `content/common` headers.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `content/public/browser/browsing_data_remover.h`, in
//!   [`browsing_data_remover`].
//! - `content/public/browser/keep_alive_request_tracker.{h,cc}`, in
//!   [`keep_alive_request_tracker`].
//! - `content/public/browser/media_session.h`, in [`media_session`].
//! - `content/public/browser/payment_app_provider.h`, in
//!   [`payment_app_provider`].
//! - `content/public/browser/process_allocation_context.{h,cc}`, in
//!   [`process_allocation_context`].
//! - `content/public/browser/storage_partition.h`, in [`storage_partition`].
//! - `content/public/browser/tracing_controller.h`, in [`tracing_controller`].
//! - `content/public/browser/tts_utterance.h`, in [`tts_utterance`], with
//!   `IsFinalTtsEventType` and `UtteranceContinuousParameters()` from
//!   `content/browser/speech/tts_utterance_impl.cc`.
//! - `content/public/browser/tts_controller.h`, in [`tts_controller`], with
//!   the `VoiceData` constructor of `content/browser/speech/tts_controller_impl.cc`
//!   as the `Default` implementation.
//! - `content/public/browser/web_contents_media_capture_id.{h,cc}`, in
//!   [`web_contents_media_capture_id`].
//! - `content/public/common/result_codes.{h,cc}`, in [`result_codes`].
//! - `content/common/background_fetch/background_fetch_types.{h,cc}`, in
//!   [`background_fetch_types`].
//!
//! ## Not ported
//!
//! - `content/common/content_export.h`: the `CONTENT_EXPORT` macro only sets
//!   symbol visibility, and has no meaning in Rust.
//! - The static functions and the constructors that are defined in files that
//!   are not in this slice are the associated functions of the traits, which
//!   the implementation supplies: `StoragePartition::set_default_quota_settings_for_testing`,
//!   `TracingController::get_instance` and the others listed in each module.
//! - `content/public/browser/tts_utterance.h` and `tts_controller.h`: the
//!   `ScopedObservationTraits` specialization is the pair of functions
//!   [`tts_controller::scoped_observation_add_observer`] and
//!   [`tts_controller::scoped_observation_remove_observer`].
//! - `content/public/browser/payment_app_provider.h`,
//!   `browsing_data_remover.h`, `storage_partition.h` and `tracing_controller.h`
//!   have no code of their own. Their functions are the traits, and the
//!   implementations are in files that are not in this slice.
//! - `base/trace_event/trace_config.h`, `base::FilePath` and `base::CheckedObserver`
//!   are not in any crate. `TraceConfig` is an associated type, and file paths
//!   are `std::path::Path`. Observers are `Weak` pointers that are not checked.
//! - The `storage::mojom` interfaces `LocalStorageControl` and
//!   `CacheStorageControl`, and the `payments.mojom` types, are not in
//!   `chromium-mojom`. They are associated types. `storage::QuotaManager`,
//!   `storage::FileSystemContext` and the other classes of other slices are
//!   associated types too.
//!
//! ## Tests not ported
//!
//! - The slice has no unit tests (its list of tests is empty). The tests in
//!   this crate are written from the C++ code, for the functions that have
//!   logic: result codes, the feature check, the keep-alive stages, the
//!   captured-tab IDs, the voice defaults, and the masks.
//!
//! ## Differences from the C++
//!
//! - Pointers that may be null are `Option`, and the others are references.
//! - Observers and delegates that the C++ holds as raw pointers are `Weak`
//!   pointers, which the owner keeps alive.
//! - `scoped_refptr` is `Rc`, as all these objects are used on one thread.
//! - `SharedURLLoaderFactory` and `PendingSharedURLLoaderFactory` are the
//!   traits of `services-network-s1`.
//! - `std::string` fields that hold text are `String`/`&str`. Binary data is
//!   `Vec<u8>`/`&[u8]`: the trace data, the trace categories and the agent label.
//! - The masks are `u64` and `u32` constants, with the C++ names.
//! - `REMOVE_DATA_MASK_ALL` and the masks compared with `-1` are the all-bits
//!   value of the type, as in C++.
//! - `KeepAliveRequestTracker` is generic over the metrics, which are the
//!   subclass of the C++.
//! - `FeatureList` is passed to `ProcessAllocationContext::is_for_navigation`,
//!   which the C++ reads from the global feature list.
//! - `CrashExitCodeToString` computes the absolute value in 64 bits.
//! - `BackgroundFetchSettledFetch` takes the mojo pipe queue and the body copy
//!   as parameters, as described in its module.

pub mod background_fetch_types;
pub mod browsing_data_remover;
pub mod keep_alive_request_tracker;
pub mod media_session;
pub mod payment_app_provider;
pub mod process_allocation_context;
pub mod result_codes;
pub mod storage_partition;
pub mod tracing_controller;
pub mod tts_controller;
pub mod tts_utterance;
pub mod web_contents_media_capture_id;
