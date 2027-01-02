// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `chrome/browser` that are in slice
//! `chrome-browser-s11`: the agent and actor preferences and tool results, the
//! AI on-device session and decision model schema compiler, the AI and search
//! feature flags, the ARC intent and tracing helpers, the Bruschetta installer,
//! and the image content annotator.
//!
//! The covered C++ files are:
//!
//! - `chrome/browser/actor/tool_result_data.{h,cc}`
//! - `chrome/browser/agents/agent_prefs.{h,cc}`
//! - `chrome/browser/ai/ai_on_device_session.{h,cc}`
//! - `chrome/browser/ai/decision_model_schema_compiler.{h,cc}`
//! - `chrome/browser/ai/features.{h,cc}`
//! - `chrome/browser/ash/app_list/arc/intent.{h,cc}`
//! - `chrome/browser/ash/app_list/search/local_image_search/image_content_annotator.{h,cc}`
//! - `chrome/browser/ash/app_list/search/search_features.{h,cc}`
//! - `chrome/browser/ash/arc/tracing/arc_tracing_event_matcher.{h,cc}`
//! - `chrome/browser/ash/bruschetta/bruschetta_installer.{h,cc}`
//! - `chrome/browser/ash/bruschetta/bruschetta_pref_names.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `chromeos::machine_learning::ServiceConnection` is in `chromeos-components-s2`,
//!   which is still planned. The image content annotator takes its one call as
//!   the trait `image_content_annotator::MachineLearningServiceConnection`.
//! - The generated `blink::mojom` AI decision model types (from
//!   `third_party/blink/public/mojom/ai/ai_decision_model.mojom`) are not in
//!   `chromium-mojom`.
//!   `decision_model_schema_compiler::mojom` holds stand-ins with the same
//!   fields.
//! - Nothing that runs the Chromium UI, the profile manager, the extension
//!   system or the Bruschetta VM installer. `bruschetta_installer` has only the
//!   interface and the result strings.
//!
//! ## Tests not ported
//!
//! None. Every C++ unit test of the slice is ported with the same inputs and
//! expected values.
//!
//! ## Differences from the C++
//!
//! - Preference services, feature lists and histograms are passed in as
//!   arguments, not read from globals. The `base::FeatureList` and `PrefService`
//!   objects are the ones of `chromium-base` and `components-prefs-*`.
//! - The `ShelfGroupId` test of `intent_unittest.cc` takes a stand-in for
//!   `ArcAppListPrefs::GetAppId`, which hashes the package and the activity and
//!   is in no crate. The test checks that the shelf id keeps the app id it is
//!   given. `ArcAppShelfId`, which the test needs, is ported in
//!   `arc_app_shelf_id`, from `chrome/browser/ui/ash/shelf/arc_app_shelf_id.{h,cc}`.
//! - Callbacks are `Box<dyn FnOnce>` or `Rc<dyn Fn>`, and observers are held as
//!   `Weak` references, as the C++ holds `WeakPtr`s. Nothing is thread-safe, as
//!   the C++ code runs on one sequence.
//! - `base::i18n::IsRTL()` is a thread-local flag, set by
//!   `agent_prefs::set_is_rtl_for_testing`. Its default is `false`.
//! - `AIOnDeviceSession::SetMinExecutionTimeForTesting` returns a guard that
//!   restores the previous value when it is dropped, as `base::AutoReset` does.
//! - The C++ `NOTREACHED()` cases that can be reached from data become
//!   `Option`s or `Result`s. Where a value is not one the port knows, such as
//!   the feature-not-supported `LoadModelResult` in `image_content_annotator`,
//!   the port panics as the C++ `NOTREACHED()` does.

pub mod agent_prefs;
pub mod ai_features;
pub mod ai_on_device_session;
pub mod arc_app_shelf_id;
pub mod arc_tracing_event_matcher;
pub mod bruschetta_installer;
pub mod bruschetta_pref_names;
pub mod decision_model_schema_compiler;
pub mod image_content_annotator;
pub mod intent;
pub mod search_features;
pub mod tool_result_data;
