// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of Chromium's `extensions/browser`, `extensions/renderer` and
//! `cc` in this slice, one module for each file pair.
//!
//! C++ files covered:
//!
//! - `extensions/browser/api/declarative/deduping_factory.h`: [`deduping_factory`].
//! - `extensions/browser/api/declarative_webrequest/request_stage.{h,cc}`: [`request_stage`].
//! - `extensions/browser/api/feedback_private/access_rate_limiter.{h,cc}`: [`access_rate_limiter`].
//! - `extensions/browser/api/file_handlers/non_native_file_system_delegate.h`:
//!   [`non_native_file_system_delegate`].
//! - `extensions/browser/api/file_system/saved_file_entry.{h,cc}`: [`saved_file_entry`].
//! - `extensions/browser/api/printer_provider/printer_provider_print_job.{h,cc}`:
//!   [`printer_provider_print_job`].
//! - `extensions/browser/api/storage/weak_unlimited_settings_storage.{h,cc}`:
//!   [`weak_unlimited_settings_storage`].
//! - `extensions/browser/app_window/size_constraints.{h,cc}`: [`size_constraints`].
//! - `extensions/browser/blob_reader.{h,cc}`: [`blob_reader`].
//! - `extensions/browser/extension_file_task_runner.{h,cc}`: [`extension_file_task_runner`].
//! - `extensions/browser/extension_registry_observer.h`: [`extension_registry_observer`].
//! - `extensions/browser/mime_handler/mime_handler_body_cache.{h,cc}`:
//!   [`mime_handler_body_cache`].
//! - `extensions/browser/guest_view/extension_options/extension_options_guest_delegate.{h,cc}`:
//!   [`extension_options_guest_delegate`].
//! - `extensions/browser/webstore_install_result.{h,cc}`: [`webstore_install_result`].
//! - `extensions/renderer/script_context_set_iterable.{h,cc}`:
//!   [`script_context_set_iterable`].
//! - `cc/paint/skottie_text_property_value.{h,cc}`: [`skottie_text_property_value`].
//! - `cc/paint/target_color_params.{h,cc}`: [`target_color_params`].
//! - `cc/input/overscroll_behavior.h`: [`overscroll_behavior`].
//! - `cc/scheduler/commit_earlyout_reason.h`: [`commit_earlyout_reason`].
//! - `cc/base/unique_notifier.{h,cc}`: [`unique_notifier`].
//! - `cc/benchmarks/micro_benchmark.{h,cc}`: [`micro_benchmark`].
//! - `cc/debug/rendering_stats.{h,cc}`: [`rendering_stats`].
//! - `cc/debug/rendering_stats_instrumentation.{h,cc}`: [`rendering_stats_instrumentation`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in the C++ files of this slice is left out.
//!
//! ## Tests not ported
//!
//! All C++ tests of the files of this slice are ported, in the same modules:
//! `deduping_factory_unittest.cc`, `cc/base/unique_notifier_unittest.cc`,
//! `cc/paint/skottie_text_property_value_unittest.cc`, `blob_reader_unittest.cc`
//! and `mime_handler/mime_handler_body_cache_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - [`mime_handler_body_cache`]: the mojo watchers and the pipe ends are traits,
//!   [`mime_handler_body_cache::SimpleWatcher`], [`mime_handler_body_cache::MojoServices`],
//!   [`mime_handler_body_cache::PipeConsumer`] and
//!   [`mime_handler_body_cache::PipeProducer`]. The pipes of `chromium-mojom` have
//!   no readiness signal, so the caller supplies the watchers. The test file has
//!   an in-memory model of pipes and watchers. The cap on cached bytes is per
//!   thread, since the tests run on several threads.
//! - `scoped_refptr` is `Rc`. Objects that the C++ shares are `Rc` here, and
//!   they are single-threaded, as the C++ objects are on their sequence.
//! - [`deduping_factory::DedupingFactory`] takes the base type as a type
//!   parameter. The `Equals` method of the base type is the trait
//!   [`deduping_factory::Equals`].
//! - The observer, the guest delegate and the script context iterable are traits
//!   with default methods. The browser types they name are associated types.
//! - [`extension_file_task_runner`]: each runner is one background thread that
//!   runs its tasks in the order they were posted. The singleton is created on
//!   first use. The priority of the one-shot runner is accepted and not used.
//! - [`blob_reader`]: the mojo pipes run on a `chromium_base::task::TaskQueue`
//!   given to each call. `mojo::DataPipeDrainer` is a factory supplied by the
//!   caller, because the pipes of `chromium-mojom` have no readiness signal. The
//!   data pipe of a reader has [`blob_reader::PIPE_CAPACITY`] bytes, since the C++
//!   lets the system choose the capacity. A running reader is kept alive by a
//!   registry until it is done, as the C++ object deletes itself.
//! - The destructor of the blob reader is a `Drop`. It runs the callback with the
//!   data read so far and the total size, as the C++ destructor does.
//! - [`skottie_text_property_value`]: `base::FastHash` is not in any crate. The
//!   text hash is `DefaultHasher`, which gives the same equality in a process.
//! - [`rendering_stats::RenderingStats::as_traceable_data`] returns a dictionary,
//!   not a traced value. The two areas are stored as `int`, so they are truncated
//!   to 32 bits.
//! - [`size_constraints`] converts floats to `int` with `as`, which saturates
//!   at the bounds of `i32` where the C++ conversion is undefined.
//! - `TargetColorParams::ToString` is [`target_color_params::TargetColorParams::to_string_with`],
//!   which takes the colour space as an argument.
//! - [`extension_registry_observer::UnloadedExtensionReason`] is ported from
//!   `extensions/browser/unloaded_extension_reason.h`, which no crate has.
//! - [`script_context_set_iterable::HostId`] is ported from
//!   `extensions/common/mojom/host_id.mojom`, which no crate has.
//! - [`webstore_install_result::WebstoreInstallResult`] is the C++ `Result` of
//!   `webstore_install`. It is not named `Result`, so that it does not hide the
//!   standard type.

pub mod access_rate_limiter;
pub mod blob_reader;
pub mod commit_earlyout_reason;
pub mod deduping_factory;
pub mod extension_file_task_runner;
pub mod extension_options_guest_delegate;
pub mod extension_registry_observer;
pub mod micro_benchmark;
pub mod mime_handler_body_cache;
pub mod non_native_file_system_delegate;
pub mod overscroll_behavior;
pub mod printer_provider_print_job;
pub mod rendering_stats;
pub mod rendering_stats_instrumentation;
pub mod request_stage;
pub mod saved_file_entry;
pub mod script_context_set_iterable;
pub mod size_constraints;
pub mod skottie_text_property_value;
pub mod target_color_params;
pub mod unique_notifier;
pub mod weak_unlimited_settings_storage;
pub mod webstore_install_result;
