// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/public` headers and sources.
//!
//! ## Files ported
//!
//! - `content/public/browser/allow_service_worker_result.{h,cc}`, in
//!   [`allow_service_worker_result`].
//! - `content/public/common/content_constants.{h,cc}`, in [`content_constants`].
//! - `content/public/common/child_process_id.h`, in [`child_process_id`].
//! - `content/public/browser/global_routing_id.h`, in [`global_routing_id`].
//! - `content/public/browser/back_forward_cache.h`, in [`back_forward_cache`].
//! - `content/public/browser/pre_prefetch_handle.h`, in [`pre_prefetch_handle`].
//! - `content/public/browser/browser_task_traits.h`, in [`browser_task_traits`].
//! - `content/public/browser/browser_thread.h`, in [`browser_thread`].
//! - `content/public/common/btm_utils.h`, in [`btm_utils`].
//! - `content/public/common/content_features.{h,cc}`, in [`content_features`].
//! - `content/public/browser/prefetch_handle.{h,cc}`, in [`prefetch_handle`].
//! - `content/public/browser/prefetch_priority.h`, in [`prefetch_priority`].
//! - `content/public/browser/prefetch_request_status_listener.h`, in
//!   [`prefetch_request_status_listener`].
//! - `content/public/browser/preloading.h`, in [`preloading`].
//! - `content/public/browser/preload_pipeline_info.h`, in
//!   [`preload_pipeline_info`].
//! - `content/public/browser/zoom_level_delegate.h`, in [`zoom_level_delegate`].
//! - `content/public/browser/child_process_host.h`, in [`child_process_host`].
//! - `content/public/browser/editable_level.h`, in [`editable_level`].
//! - `content/public/browser/error_navigation_trigger.h`, in
//!   [`error_navigation_trigger`].
//! - `content/public/browser/frame_tree_node_id.h`, in [`frame_tree_node_id`].
//! - `content/public/common/page_type.h`, in [`page_type`].
//!
//! The ID types of `base/types/id_type.h` that these files use are in
//! [`id_type`].
//!
//! ## Not ported
//!
//! - `content/common/content_export.h`: the export macros only set symbol
//!   visibility.
//! - `base/types/id_type.h`: the ID generator and the extra invalid values.
//! - `content/public/common/content_constants.cc`: `kAndroidMinimumTabletWidthDp`
//!   (Android only).
//! - `content/public/common/content_features.cc`: `IsFluidResizeEnabled`
//!   (Android only).
//! - `content/public/common/content_features.h`: `kFeaturePolicyHeader` is
//!   declared here, but its definition is not in this slice.
//! - `content/public/browser/back_forward_cache.h`: the static functions
//!   `DisableForRenderFrameHost` (both overloads), `SetHadFormDataAssociated`
//!   and `IsBackForwardCacheFeatureEnabled`. Their bodies are not in this slice,
//!   and they need `RenderFrameHost` and `Page`. Also the `operator<=>` and the
//!   constructor of `BackForwardCache::DisabledReason` are only declared here,
//!   so the order of `DisabledReason` is not ported. Its equality is.
//! - `content/public/browser/browser_thread.h`: `GetUIThreadTaskRunner`,
//!   `GetIOThreadTaskRunner` and `GetTaskRunnerForThread`, because
//!   `chromium-base` has no `SingleThreadTaskRunner`; `GetCurrentlyOnErrorMessage`,
//!   whose text is in the `.cc`; the thread-safety annotation macros; and the
//!   `DeleteOnUIThread` and `DeleteOnIOThread` deleter types, which are replaced
//!   by [`browser_thread::destruct_on_thread`].
//! - `content/public/browser/child_process_host.h`: the static functions
//!   `Create`, `GenerateChildProcessUniqueId` and `GetChildPath`, which start
//!   processes.
//! - `content/public/browser/global_routing_id.h`:
//!   `GlobalRenderFrameHostToken::ToPickle` and `FromPickle`, and
//!   `GlobalRenderFrameHostId::WriteIntoTrace`. Their bodies are not in this
//!   slice, and the trace writer is not ported.
//! - `content/public/browser/preload_pipeline_info.h`: `Create` is ported only as
//!   far as its declaration shows, see [`preload_pipeline_info`].
//!
//! ## Tests not ported
//!
//! - None: the C++ directories have no unit tests for these files.
//!
//! ## Differences from the C++
//!
//! - Feature state is passed in as a `FeatureList` argument, not read from a
//!   global. The features and parameters are statics, each with the name and
//!   default of its C++ `BASE_FEATURE` or `FeatureParam`.
//! - The `#if` conditions of `content_features` are not applied: all features
//!   and parameters exist on every platform. Where a default is chosen by a
//!   platform condition, the Linux x86-64 value is used.
//! - `MBIMode` and `PrefetchAheadOfImminentNavigationForceWaitNVSHeaderPolicy`
//!   parameters: the default `MBIMode` is `Legacy`, which is the value when no
//!   MBI build flag is set. The `kMBIMode` feature is off by default.
//! - `kStatsFilename` has the non-branded (Chromium) value.
//! - `GetVideoCaptureServiceConfiguration` covers the Linux branch only. The
//!   C++ enum value `kDisabled` is never returned, so it is not ported.
//! - `ChildProcessId` and `FrameTreeNodeId` use [`id_type::IdType`], which has
//!   the invalid value as a const parameter. `Default` gives the invalid value.
//! - `BrowserTaskTraits` takes its task type and priority as arguments, not as
//!   a variadic list of traits. `TaskPriority` is defined in
//!   [`browser_task_traits`], because `chromium-base` has none.
//! - Interfaces are traits, and their methods take `&self`. An implementation
//!   keeps its state in cells.
//! - `BrowserThread` state is supplied through `BrowserThreadRuntime`. The
//!   `CHECK_CURRENTLY_ON` and `DCHECK_CURRENTLY_ON` macros are functions that
//!   panic or debug-assert. The scoped checkers check when they are created.
//! - `CrossThreadPrefetchHandle::reset` drops the handle where it is called.
//!   The C++ posts the deletion to the UI thread when it runs on another thread.
//!   The C++ UI-thread `CHECK` in `CreateOnUIThread` is not checked here.
//! - `PreloadingPredictor` orders by UKM value in the reverse direction, as the
//!   C++ `operator<=>` does.
//! - `BackForwardCache::DisabledReason` is equal when its source and ID are equal.
//!   Its description, context and report string are ignored, as in C++.

pub mod allow_service_worker_result;
pub mod back_forward_cache;
pub mod browser_task_traits;
pub mod browser_thread;
pub mod btm_utils;
pub mod child_process_host;
pub mod child_process_id;
pub mod content_constants;
pub mod content_features;
pub mod editable_level;
pub mod error_navigation_trigger;
pub mod frame_tree_node_id;
pub mod global_routing_id;
pub mod id_type;
pub mod page_type;
pub mod pre_prefetch_handle;
pub mod prefetch_handle;
pub mod prefetch_priority;
pub mod prefetch_request_status_listener;
pub mod preload_pipeline_info;
pub mod preloading;
pub mod zoom_level_delegate;
