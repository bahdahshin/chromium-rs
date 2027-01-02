// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these Chromium files:
//!
//! - `chrome/browser/ui/webui/ai_overlay_dialog/markdown_builder.{h,cc}`
//! - `chrome/browser/ui/webui/ash/sys_internals/sys_internals_message_handler.{h,cc}`
//! - `chrome/browser/ui/webui/print_preview/print_preview_metrics.{h,cc}`
//! - `chrome/browser/web_applications/extensions_manager.h`
//! - `chrome/browser/web_applications/jobs/manifest_update_job_result.{h,cc}`
//! - `chrome/browser/web_applications/model/migration_behavior.{h,cc}`
//! - `chrome/browser/web_applications/scheduler/install_migrate_to_app_result.{h,cc}`
//! - `chrome/browser/web_applications/scheduler/manifest_silent_update_result.{h,cc}`
//!
//! The helpers in `base_support` stand for `base::JSONWriter` pretty printing
//! and `base::TimeFormatAsIso8601`, which `chromium-base` does not have.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ExtensionsManager::CreateForProfile` and `ExtensionsManager::GetExtensionSystemSharedFactory`
//!   need the profile and the keyed-service factory, and no crate provides them.
//! - The default constructor of `ManifestSilentUpdateCompletionInfo` is not
//!   ported. The C++ leaves its result uninitialized, and the Rust struct needs
//!   a result. Use `ManifestSilentUpdateCompletionInfo::new`.
//! - The `WebAppMigrationBehavior` values come from `web_app.proto`, which has no
//!   module in `chromium-proto`. They are defined in `migration_behavior`.
//!
//! ## Tests not ported
//!
//! None. The ten TESTs of `markdown_builder_unittest.cc` are in
//! `markdown_builder/tests.rs`. `sys_internals_message_handler.cc`,
//! `print_preview_metrics.cc`, `manifest_update_job_result.cc`,
//! `migration_behavior.cc`, `install_migrate_to_app_result.cc` and
//! `manifest_silent_update_result.cc` have no unit test in the source tree.
//!
//! ## Differences from the C++
//!
//! - `MarkdownBuilder` does not keep the document identifiers of the C++ walk.
//!   They never change the output, so the Rust walk does not carry them.
//! - `MarkdownBuilder::new` sets the list index to 1, as the C++ constructor does.
//! - The persistent hash is the SuperFastHash of `base/third_party/superfasthash`,
//!   written in `markdown_builder`.
//! - Histograms are recorded into a `chromium_base::metrics::Histograms` that the
//!   caller passes in. It keeps only the samples, so the bucket layouts of the
//!   C++ histograms are not recorded. That includes the 1 ms to 1 minute range
//!   of the printer times. User actions go to a `UserActionRecorder` trait.
//! - `record_get_printers_time_histogram` takes the current time as a parameter,
//!   because the C++ calls `TimeTicks::Now()`.
//! - `report_print_settings_stats` takes `is_chromeos`, which the C++ reads from
//!   the build flags. The PIN setting is reported only on ChromeOS.
//! - Dates are formatted by the `ShortDateAndTimeFormatter` trait, which stands
//!   for ICU. The debug value of a silent update uses `base_support`'s ISO 8601 format.
//! - The system reads of the SysInternals page go through the `SysInfoSource`
//!   trait. They run on a background thread, and the reply is posted back with a
//!   `RemotePoster`. The reply is dropped if the handler is gone.
//! - The i915 and NPU busy times are read from files that are given by path.
//!   A counter that is negative panics, as `CHECK_GE` does in the C++.
//! - `ParseProcStatLine` returns false for a malformed line, where the C++ has
//!   `NOTREACHED()`. `GetCpuInfo` then reports no CPU information.
//! - `WebAppMigrationBehavior` conversion from an unspecified or unknown value
//!   panics, as the C++ `NOTREACHED()` does.

pub mod base_support;
pub mod extensions_manager;
pub mod install_migrate_to_app_result;
pub mod manifest_silent_update_result;
pub mod manifest_update_job_result;
pub mod markdown_builder;
pub mod migration_behavior;
pub mod print_preview_metrics;
pub mod sys_internals_message_handler;
