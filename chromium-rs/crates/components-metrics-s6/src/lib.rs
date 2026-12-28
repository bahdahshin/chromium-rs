// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files from `components/metrics` and
//! `components/subresource_filter/tools/ruleset_converter`:
//!
//! - `components/metrics/daily_event.{h,cc}`: in [`daily_event`].
//! - `components/metrics/environment_recorder.{h,cc}`: in
//!   [`environment_recorder`].
//! - `components/metrics/early_metrics_guard.{h,cc}`: in
//!   [`early_metrics_guard`].
//! - `components/metrics/expired_histograms_checker.{h,cc}`: in
//!   [`expired_histograms_checker`].
//! - `components/metrics/serialization/serialization_utils.{h,cc}`: in
//!   [`serialization::serialization_utils`].
//! - `components/metrics/structured/flushed_map.{h,cc}`: in
//!   [`structured::flushed_map`].
//! - `components/metrics/structured/lib/histogram_util.{h,cc}`: in
//!   [`structured::lib::histogram_util`].
//! - `components/subresource_filter/tools/ruleset_converter/rule_stream.{h,cc}`:
//!   in [`subresource_filter::tools::ruleset_converter::rule_stream`].
//!
//! The C++ unit tests of these files are ported as `#[test]` functions in the
//! same modules.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every function of the files above has a row in `PORTED.tsv`, and none is
//! missing.
//!
//! ## Tests not ported
//!
//! None. Every `TEST`, `TEST_F` and `TEST_P` of these C++ unit tests is ported:
//! `daily_event_unittest.cc`, `environment_recorder_unittest.cc`,
//! `early_metrics_guard_unittest.cc`, `expired_histograms_checker_unittest.cc`,
//! `serialization/serialization_utils_unittest.cc`,
//! `structured/flushed_map_unittest.cc` and
//! `subresource_filter/tools/ruleset_converter/rule_stream_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - UMA recording is the `Histograms` of `chromium-base`. `DailyEvent` takes
//!   its time from an `Rc<dyn Clock>`, not from `base::Time::Now()`.
//! - The SHA-1 of the system profile comes from the `ObsoletePrimitives` trait,
//!   which the caller gives.
//! - `EarlyMetricsGuard` keeps its active guard in a thread-local. Its
//!   `get_cached_system_profile` returns a copy of the profile. A second guard
//!   while one is active panics, as the C++ `CHECK` does.
//! - `FlushedMap` runs its file work on one `TaskQueue` of `chromium-base`, not
//!   on a background thread. The creation time of a file is its `ctime`, and
//!   the UUID of a file name comes from `SystemRandom`.
//! - `serialization_utils` locks the file with `std::fs::File::lock`. A file is
//!   opened with `O_APPEND` and mode `0666`. The length prefix of a message is
//!   a native-endian `u32`, as in the C++.
//! - `rule_stream`: a line of a filter list that is not valid UTF-8 is skipped.
//!   The C++ `LOG(ERROR)` of a parse error that is not trivial is a count,
//!   `FilterListRuleInputStream::reported_error_count`. A proto that does not
//!   parse gives `None` from `create_rule_input_stream`, where the C++ `CHECK`
//!   ends the process. An unindexed ruleset that does not parse ends the input
//!   stream, as the C++ reader does, without a `CHECK`. The `CHECK`s that the
//!   C++ makes on the stream itself (not null, not bad) do not exist here: a
//!   `Box` is not null, and a read or write error is reported by the result.
//!   The unindexed output
//!   stream keeps the rules until `finish`, and then passes them in the same
//!   order to the same `UnindexedRulesetWriter`, which the C++ calls chunk by
//!   chunk as the rules arrive.
//! - The unit tests register their preferences on a `PrefRegistry` directly,
//!   because a `PrefRegistrySimple` cannot give the `Rc<PrefRegistry>` a
//!   `PrefService` needs. The in-memory pref store of the tests is a copy of
//!   the one in `components-metrics-s1`.

pub mod daily_event;
pub mod early_metrics_guard;
pub mod environment_recorder;
pub mod expired_histograms_checker;
pub mod serialization;
pub mod structured;
pub mod subresource_filter;

#[cfg(test)]
mod test_support;
