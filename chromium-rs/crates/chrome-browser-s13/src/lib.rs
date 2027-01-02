// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `chrome/browser/ash` (chrome-browser-s13).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `chrome/browser/ash/crostini/crostini_pref_names.{h,cc}`
//! - `chrome/browser/ash/file_manager/uma_enums.gen.{h,cc}`
//! - `chrome/browser/ash/file_system_provider/icon_set.{h,cc}`
//! - `chrome/browser/ash/hats/hats_config.{h,cc}`
//! - `chrome/browser/ash/login/quick_unlock/auth_token.{h,cc}`
//! - `chrome/browser/ash/login/screens/oobe_mojo_binder.h`
//! - `chrome/browser/ash/input_method/input_methods_by_language.{h,cc}`
//! - `chrome/browser/ash/input_method/japanese_settings.{h,cc}`
//! - `chrome/browser/ash/input_method/suggestion_enums.h`
//! - `chrome/browser/ash/input_method/suggestion_handler_interface.h`
//! - `chrome/browser/ash/net/network_diagnostics/google_services_connectivity_routine_util.{h,cc}`
//! - `chrome/browser/ash/policy/remote_commands/crd/start_crd_session_job_delegate.{h,cc}`
//! - `chrome/browser/ash/policy/scheduled_task_handler/task_executor_with_retries.{h,cc}`
//! - `chrome/browser/ash/power/auto_screen_brightness/model_config.{h,cc}`
//! - `chrome/browser/ash/power/ml/smart_dim/metrics.{h,cc}`
//!
//! ## Not ported
//!
//! - `chrome/browser/ash/input_method/input_method_settings_consts.h`: only the
//!   `JpPref...` names are copied, into `japanese_settings`. The rest of the
//!   header is not in this slice.
//!
//! ## Tests not ported
//!
//! None. The three unit test files are ported: `input_methods_by_language`
//! (its one parameterised test, over 43 cases), `japanese_settings` (three
//! tests) and `google_services_connectivity_routine_util` (seven tests). The
//! other files have no unit tests, and their tests are written from the C++.
//!
//! ## Differences from the C++
//!
//! - UMA histograms are recorded into a `chromium_base::metrics::Histograms`
//!   passed in by the caller. `UmaHistogramCustomCounts` records the sample
//!   only, without buckets.
//! - `LOG` and `DLOG` are left out. Where the C++ logs and then uses a fallback,
//!   the fallback is used.
//! - Global `HatsConfig` constants are functions, such as `hats_general_survey()`.
//!   The constructors assert the minimum threshold of zero days.
//! - `ash::ime::mojom::JapaneseSettings` is in no crate. Its fields and enums are
//!   written in `japanese_settings`, with the mojom values.
//! - `hosts_connectivity_diagnostics::ConnectivityResultCode` is generated from a
//!   file that is not in the source tree. Its enum has the names but no numbers.
//!   The two `GoogleServicesConnectivity...ProblemType` enums have their numbers
//!   from `network_diagnostics.mojom`.
//! - `SuggestionHandlerInterface` takes the `ui::ime` types as associated types.
//! - `base::FilePath::FinalExtension` in `uma_enums_gen` works on the bytes of
//!   the final path component, without the special cases of Windows.
//! - The C++ test of `ToConnectivityProblemType` passes the out-of-range code 999.
//!   A Rust enum has no such value, so the test uses `Unspecified`, which has no
//!   entry in the table, and checks the same fallback.
//! - `TaskExecutorWithRetries` takes the `TaskQueue` on which it runs its timer.
//!   Callbacks cannot call back into it, since its methods take `&mut self`.
//! - `AuthToken` takes the `TaskQueue` for its expiry task and a `Clock`. Its
//!   accessors return `Ref` and `RefMut` guards, since the state is shared with
//!   the expiry task.
//! - `OobeMojoBinder` takes the page handler as an `Rc`, and its receiver keeps
//!   that `Rc`. The C++ class keeps a raw pointer. If a page handler owns the
//!   binder, the two keep each other alive. `PassPagePendingReceiver
//!   WithCallback` passes `None` once the receiver has been passed on.
//! - The `kMaxValue` enumerators are the `MAX_VALUE` associated constants.
//! - `PortugeseInputMethods` keeps the C++ spelling `Portugese`.

pub mod auth_token;
pub mod crostini_pref_names;
pub mod google_services_connectivity_routine_util;
pub mod hats_config;
pub mod icon_set;
pub mod input_methods_by_language;
pub mod japanese_settings;
pub mod model_config;
pub mod oobe_mojo_binder;
pub mod smart_dim_metrics;
pub mod start_crd_session_job_delegate;
pub mod suggestion_enums;
pub mod suggestion_handler_interface;
pub mod task_executor_with_retries;
pub mod uma_enums_gen;
