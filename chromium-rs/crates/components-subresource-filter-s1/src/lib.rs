// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of parts of Chromium's `components/subresource_filter` and
//! `components/paint_preview`.
//!
//! The modules follow the C++ files. Every function of the 32 files in this
//! slice is in the module that the table in `PORTED.tsv` names.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Covered C++ files
//!
//! `components/subresource_filter`:
//! - `content/browser/ad_tagging_utils.{h,cc}`: [`subresource_filter::ad_tagging_utils`]
//! - `core/common/scoped_timers.h`: [`subresource_filter::scoped_timers`]
//! - `core/common/time_measurements.{h,cc}`: [`subresource_filter::time_measurements`]
//! - `content/browser/page_load_statistics.{h,cc}`: [`subresource_filter::page_load_statistics`]
//! - `core/common/activation_list.{h,cc}`: [`subresource_filter::activation_list`]
//! - `core/common/activation_scope.{h,cc}`: [`subresource_filter::activation_scope`]
//! - `core/browser/subresource_filter_features.{h,cc}`: [`subresource_filter::subresource_filter_features`]
//! - `core/common/copying_file_stream.{h,cc}`: [`subresource_filter::copying_file_stream`]
//! - `core/common/first_party_origin.{h,cc}`: [`subresource_filter::first_party_origin`]
//! - `core/common/unindexed_ruleset.{h,cc}`: [`subresource_filter::unindexed_ruleset`]
//! - `tools/ruleset_converter/ruleset_format.{h,cc}`: [`subresource_filter::ruleset_format`]
//!
//! `components/paint_preview`:
//! - `common/file_stream.{h,cc}`: [`paint_preview::file_stream`]
//! - `common/proto_validator.{h,cc}`: [`paint_preview::proto_validator`]
//! - `common/redaction_params.{h,cc}`: [`paint_preview::redaction_params`]
//! - `player/bitmap_request.{h,cc}`: [`paint_preview::bitmap_request`]
//! - `player/compositor_status.h`: [`paint_preview::compositor_status`]
//! - `public/paint_preview_compositor_client.h`: [`paint_preview::paint_preview_compositor_client`]
//! - `public/paint_preview_compositor_service.h`: [`paint_preview::paint_preview_compositor_service`]
//!
//! The trace output that `Configuration::ToTracedValue` writes is a small
//! in-crate writer, [`subresource_filter::trace_value`], since `base::trace_event`
//! is not ported.
//!
//! ## Not ported
//!
//! - The protobuf `CodedInputStream` and `CodedOutputStream` that
//!   `unindexed_ruleset.cc` uses. The varint framing is written by hand in
//!   `unindexed_ruleset`, over `std::io::Read` and `std::io::Write`. The messages
//!   themselves come from `chromium-proto`.
//! - The Skia stream types `SkWStream` and `SkStream`. The traits in
//!   `paint_preview::file_stream` have the methods that `FileWStream` and
//!   `FileRStream` implement.
//! - `base::File`. It is a `std::fs::File`, opened with the same access.
//! - `base::ThreadTicks`. Safe std code has no per-thread CPU clock, so
//!   `ThreadTicksProvider::is_supported` is false, as on a platform without it.
//!   `Configuration::get_activation_state` takes `thread_ticks_supported` as a
//!   parameter, so the caller decides.
//! - `base::TaskRunner` and the `PaintPreviewCompositorService` deleter that runs
//!   on it. The service and client are traits, with the mojo calls left to the
//!   implementation.
//! - The `url_pattern_index` `UrlPattern` class is not ported. The unindexed
//!   ruleset tests build the rule that `MakeUrlRule` builds for a default
//!   `UrlPattern`, field by field, in the test module of `unindexed_ruleset`.
//! - `ScopedSubresourceFilterConfigurator`, a C++ test support header. Its
//!   behaviour is in the test module of `subresource_filter_features`.
//! - Per-platform code that is only compiled on Windows, Apple, Android or
//!   Fuchsia. The slice has none.
//!
//! ## Tests not ported
//!
//! Every `TEST` and `TEST_F` in the eight unit test files of this slice has a
//! Rust test:
//! - `paint_preview/common/file_stream_unittest.cc`: all 8 tests.
//! - `paint_preview/common/proto_validator_unittest.cc`: all 6 tests.
//! - `paint_preview/common/redaction_params_unittest.cc`: all 3 tests.
//! - `subresource_filter/core/browser/subresource_filter_features_unittest.cc`:
//!   all 17 tests.
//! - `subresource_filter/core/common/first_party_origin_unittest.cc`: all 5 tests.
//! - `subresource_filter/core/common/scoped_timers_unittest.cc`: all 8 tests.
//!   Six are in `scoped_timers`. The macros test and the micro-times test are in
//!   `time_measurements`, since they use its functions.
//! - `subresource_filter/core/common/time_measurements_unittest.cc`: both tests.
//! - `subresource_filter/core/common/unindexed_ruleset_unittest.cc`: all 9 tests.
//!
//! ## Differences from the C++
//!
//! - Histograms are not global. Each function that records one takes a
//!   `&chromium_base::metrics::Histograms`, and the tests read the samples from
//!   it. The C++ `base::HistogramTester` is replaced by that.
//! - Feature state is not global. Functions read a `&FeatureList`. The cache of
//!   parsed configurations is a `thread_local!` per thread, with
//!   `testing::get_and_set_activate_configurations` to replace it.
//! - Random draws come from a `&dyn Random` argument, not a global generator.
//! - `Configuration` and `ActivationConditions` use derived `PartialEq`, which
//!   compares every field, as `operator==` does.
//! - The configurations are sorted with a stable sort. C++ `std::sort` does not
//!   promise the order of equal priorities.
//! - `ParseInt` is a best-effort parser written in this crate. The chromium-base
//!   `string_to_int` returns nothing on partial input, and C++ `base::StringToInt`
//!   keeps the valid prefix.
//! - A histogram sample is truncated from `i64` to `i32` when it is added, as C++
//!   `Add(Sample32)` does. `UmaHistogramCustomTimes` saturates milliseconds to
//!   `i32` first.
//! - The ActivationLevel number in the traced configuration is written as text of
//!   the enum value. The C++ `operator<<` of the mojom enum is generated code that
//!   is not in the source tree, so this text is not compared with it. The double
//!   text in the trace may differ from `base::Value` formatting in the last digit.
//! - `FileWStream::bytes_written` keeps counting after a failed write, as the C++
//!   does, so Skia's serialization does not fail on a full disk.
//! - `ActivationList` has no numeric values here. The C++ values are 0, 2, 4 and
//!   5, and nothing in this slice writes them.
//! - Field trial parameter values are `&str`, since the Rust `FeatureList` stores
//!   strings. A value that is not UTF-8 cannot be given to it.
//! - `UnindexedRulesetReader::read_next_chunk` overwrites the chunk only when it
//!   parses. The C++ parser clears the message first, so a failed parse can leave
//!   the C++ chunk partly filled.
//! - The default argument `run_callback_on_default_task_runner = true` of the
//!   `BitmapFor*` methods of `PaintPreviewCompositorClient` is not kept. Callers
//!   pass the value.
//! - `kSuppressNotificationsParameterName` and `kAllowlistSiteOnReloadParameterName`
//!   are declared in `subresource_filter_features.h`, but the `.cc` of this source
//!   tree does not define them. The values in this crate are not compared with the
//!   C++.

pub mod paint_preview;
pub mod subresource_filter;
