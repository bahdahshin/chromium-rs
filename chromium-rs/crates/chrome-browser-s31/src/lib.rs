// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `chrome/browser`: the actor task metadata,
//! the agent pane host, the AI utilities, the ARC code (auth context, Bluetooth
//! task queue, input method bridge, terms of service negotiator, pref update),
//! the app list search utilities, the kiosk periodic metrics, the EDU
//! coexistence store, the on-device app controls, the parent access code
//! authenticator and the crostini baguette download.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `actor/actor_task_metadata.{h,cc}`
//! - `actor/ui/actor_ui_metrics_types.h`
//! - `actor/ui/states/handoff_button_state.h`
//! - `agents/agent_pane_host.{h,cc}`
//! - `ai/ai_utils.{h,cc}`
//! - `ai/semantic_embedder_spaces.{h,cc}`
//! - `ash/app_list/arc/arc_app_scoped_pref_update.{h,cc}`
//! - `ash/app_list/search/files/file_title.{h,cc}`
//! - `ash/app_list/search/util/ftrl_optimizer.{h,cc}`
//! - `ash/app_list/search/util/mrfu_cache.{h,cc}`
//! - `ash/app_list/search/util/score_normalizer.{h,cc}`
//! - `ash/app_mode/metrics/periodic_metrics_service.{h,cc}`
//! - `ash/arc/auth/arc_auth_context.{h,cc}`
//! - `ash/arc/bluetooth/arc_bluetooth_task_queue.{h,cc}`
//! - `ash/arc/input_method_manager/arc_input_method_manager_bridge.h`
//! - `ash/arc/optin/arc_terms_of_service_negotiator.{h,cc}`
//! - `ash/child_accounts/edu_coexistence_tos_store_utils.{h,cc}`
//! - `ash/child_accounts/on_device_controls/blocked_app_types.{h,cc}`
//! - `ash/child_accounts/parent_access_code/authenticator.{h,cc}`
//! - `ash/crostini/baguette_download.{h,cc}`
//!
//! ## Not ported
//!
//! - `ArcAppScopedPrefUpdate::operator->` (`arc_app_scoped_pref_update.h`) is
//!   `missing`. The dictionary of a `ScopedDictPrefUpdate` cannot be borrowed past
//!   one call in this crate, so the Rust API takes a closure in `get`.
//! - `components/optimization_guide/proto/features/actions_data.proto` is not
//!   generated in `chromium-proto`. `actor_task_metadata` writes only the `Actions`
//!   (its `task_metadata` field), `TaskMetadata` and `SecurityMetadata` messages
//!   that it reads. The other messages of that file are not ported.
//! - `arc_input_method_manager_bridge.h` is an interface only. Its Mojo types are
//!   not in `chromium-mojom`, so the module declares traits with associated types.
//! - The `NetworkTrafficAnnotationTag` text of `baguette_download.cc` is data for
//!   the annotation checker. Only its unique id is kept.
//!
//! ## Tests not ported
//!
//! None. Every test of `ash/child_accounts/parent_access_code/authenticator_unittest.cc`
//! is ported in `authenticator.rs`, with the same expected codes. The tests use
//! the reference SHA-1 and HMAC-SHA1 of `crypto-s1` (test code only), and the
//! instants of `base::Time::FromString` as epoch milliseconds.
//!
//! ## Differences from the C++
//!
//! - `ArcAuthContext` is created with `ArcAuthContext::new`, which returns an
//!   `Rc<RefCell<_>>`, because its observer and its timer refer to the context.
//!   The identity manager is a trait with associated types.
//! - `SimpleURLLoaderDownload` runs its blocking steps (the temp directory and
//!   the hash) on the calling thread, where C++ uses the thread pool. Its
//!   callbacks can therefore run before `start_download` returns. The network is
//!   the trait `SimpleUrlDownloader`. The hash uses the `Primitives` that the
//!   caller passes.
//! - `PeriodicMetricsService` reads `/proc/meminfo` through `ProcMeminfoSource`,
//!   where C++ uses `base::SysInfo`. The timer is a task of the `TaskQueue`.
//! - Log messages (`LOG`, `VLOG`) are not written.
//! - `ActorTaskMetadata` keeps its origins in a `Vec` without duplicates.
//! - A pref value that is not a string is read as an empty string by
//!   `get_user_consent_info_list`.

#[cfg(test)]
mod test_util;

pub mod actor_task_metadata;
pub mod actor_ui_metrics_types;
pub mod agent_pane_host;
pub mod ai_utils;
pub mod arc_app_scoped_pref_update;
pub mod arc_auth_context;
pub mod arc_bluetooth_task_queue;
pub mod arc_input_method_manager_bridge;
pub mod arc_terms_of_service_negotiator;
pub mod authenticator;
pub mod baguette_download;
pub mod blocked_app_types;
pub mod edu_coexistence_tos_store_utils;
pub mod file_title;
pub mod ftrl_optimizer;
pub mod handoff_button_state;
pub mod mrfu_cache;
pub mod periodic_metrics_service;
pub mod score_normalizer;
pub mod semantic_embedder_spaces;
pub mod time_util;
