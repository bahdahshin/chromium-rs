// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `components/cbor` (values, reader and writer), plus the
//! small files of the same slice: `paint_preview/common/glyph_usage`,
//! `bookmarks/browser/bookmark_node_children_view.h`,
//! `subresource_filter/core/common/ruleset_dealer` and
//! `subresource_filter/core/common/style_rule_bloom_filter`.
//!
//! ## State
//!
//! This crate has not been accepted, because the C++ tests of `ruleset_dealer`
//! are not ported.
//!
//! ## C++ files covered
//!
//! - `components/cbor/values.h`, `values.cc`: [`values`]
//! - `components/cbor/reader.h`, `reader.cc`: [`reader`]
//! - `components/cbor/writer.h`, `writer.cc`: [`writer`]
//! - `components/paint_preview/common/glyph_usage.h`, `glyph_usage.cc`:
//!   [`glyph_usage`]
//! - `components/bookmarks/browser/bookmark_node_children_view.h`:
//!   [`bookmark_node_children_view`]
//! - `components/subresource_filter/core/common/ruleset_dealer.h`, `.cc`:
//!   [`ruleset_dealer`]
//! - `components/subresource_filter/core/common/style_rule_bloom_filter.h`,
//!   `.cc`: [`style_rule_bloom_filter`]
//!
//! ## Not ported
//!
//! - `components/cbor/diagnostic_writer.h` and `.cc` (the `operator<<`
//!   overloads of `Value`, `ValueView` and `Type`). The file is not in this
//!   slice, and it needs `base::EscapeJSONString`, which no crate provides.
//! - `components/cbor/rust/wrapper/wrapper.h` and the Rust glue around the
//!   parser and writer. There is only one implementation here, so the
//!   `ShouldUseRustParser`, `ShouldUseRustWriter` and `EncodeCBORWithRust`
//!   switches do not exist.
//! - The OnCpu and OffCpu parts of the reader duration metric
//!   (`CanSplitCpuTime`). The standard library has no per-thread CPU clock.
//! - `components/cbor/fuzz_unittest.cc` (fuzz targets) and
//!   `diagnostic_writer_unittest.cc`, which depend on the diagnostic writer.
//!
//! ## Tests not ported
//!
//! - `values_unittest.cc`: `TestNothrow` and `TestNotDefaultConstructible`
//!   are compile-time `static_assert` checks on C++ traits. Rust has no
//!   equivalent to `noexcept` or default constructibility to test.
//!   `SelfSwap` and `SelfSwapOwningValue` call `std::swap` on an object with
//!   itself, which Rust's borrow rules do not allow.
//! - `reader_unittest.cc`: `MetricsSplitDurationIntoOnAndOffCpuTime` needs
//!   per-thread CPU time and the mock elapsed timers, which this port does
//!   not have.
//! - `ruleset_dealer_unittest.cc` (10 tests): they build real indexed rulesets
//!   with `testing::TestRulesetCreator`, which runs `indexed_ruleset.cc`. That
//!   file is in no crate. The tests that use only the dealer's own logic are
//!   in [`ruleset_dealer`]'s own tests.
//! - `style_rule_bloom_filter_unittest.cc` `FalsePositiveRate`: it hashes
//!   names with `GetStyleRuleHash` from `indexed_ruleset.cc`, which is in no
//!   crate.
//! - `bookmark_node_children_view_unittest.cc` (7 tests): they run the view
//!   over `BookmarkNode` objects, whose implementation `bookmark_node.cc` is in
//!   no slice. The view is generic over the node type, so the iterator
//!   behaviour is tested in [`bookmark_node_children_view`] with a plain type
//!   instead.
//!
//! ## Differences from the C++
//!
//! - One reader and one writer. The `Config::use_rust` field only decides
//!   whether UMA metrics are recorded (the metrics are skipped when it is set).
//! - UMA histograms go to a per-thread [`Histograms`] sink returned by
//!   [`uma_histograms`], in place of the global recorder.
//! - The `CBOR.Read.Duration` and `CBOR.Write.Duration` samples are recorded
//!   in microseconds with no bucket layout, so the C++ bucket bounds (1 us to
//!   100 ms, 50 buckets) are not set. The C++ code records them only when
//!   `base::TimeTicks` is high resolution; this port always records them.
//! - `Value::MapValue` is a sorted vector with the same ordering as the C++
//!   `flat_map`, because `Value` has no total order that a `BTreeMap` could
//!   use.
//! - The nesting limit is an `i32`. A limit that does not fit is handled with
//!   the same range checks as the C++ code, so the C++ `size_t`-to-`int`
//!   truncation does not happen.
//! - `NOTREACHED()` is a panic, which matches the C++ fatal behaviour.
//! - Thread-affinity checks (`SEQUENCE_CHECKER`) are not ported. `RulesetDealer`
//!   documents that callers must not share it across threads without a lock.
//! - `ValueView` is a public enum with `From` conversions, in place of the
//!   C++ constructor overloads.
//!
//! ## Modules
//!
//! The C++ unit tests are in `reader_unittest`, `writer_unittest` and
//! `values_unittest`. They are compiled only for tests.

use chromium_base::metrics::Histograms;

pub mod bookmark_node_children_view;
pub mod glyph_usage;
pub mod reader;
pub mod ruleset_dealer;
pub mod style_rule_bloom_filter;
pub mod values;
pub mod writer;

#[cfg(test)]
mod reader_unittest;
#[cfg(test)]
mod values_unittest;
#[cfg(test)]
mod writer_unittest;

thread_local! {
    static UMA_HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that the reader and the writer record to, for this thread.
/// They stand in for the global UMA recorder. Clones share the same samples.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(Histograms::clone)
}
