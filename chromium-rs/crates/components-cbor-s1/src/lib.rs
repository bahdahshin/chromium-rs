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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `components/cbor/diagnostic_writer.h` and `.cc`, which the `operator<<`
//!   overloads of `Value` and `ValueView` call. The file is planned in
//!   `components-content-settings-s1`, so it is not ported here. The `operator<<`
//!   for `Type` is [`values::Type`]'s `Display` impl.
//! - `components/cbor/rust/wrapper/wrapper.h` and the Rust glue around the
//!   parser and writer. There is only one implementation here, so the
//!   `ShouldUseRustParser`, `ShouldUseRustWriter` and `EncodeCBORWithRust`
//!   switches do not exist.
//! - The OnCpu and OffCpu parts of the reader duration metric
//!   (`CanSplitCpuTime`). The standard library has no per-thread CPU clock.
//! - `components/cbor/fuzz_unittest.cc`, which holds fuzz targets built with
//!   fuzztest and seeds from a corpus directory of the source tree. It has no
//!   `TEST` of its own.
//! - `components/cbor/diagnostic_writer_unittest.cc`, which tests the
//!   diagnostic writer, a file that is not in this crate.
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
//! - `style_rule_bloom_filter_unittest.cc` `FalsePositiveRate`: it hashes
//!   names with `GetStyleRuleHash`, which calls `rapidhash` from
//!   `third_party/rapidhash/rapidhash.h`. That header is not in the source
//!   tree, so the hash cannot be computed and the expected rate cannot be
//!   checked.
//!
//! ## Test stand-ins
//!
//! - `ruleset_dealer_unittest.cc`: all 10 tests are ported in
//!   `ruleset_dealer_unittest`. The C++ fixture builds indexed rulesets with
//!   `testing::TestRulesetCreator`, which runs `indexed_ruleset.cc`, a file in
//!   no crate. The Rust fixture uses a marker per path suffix instead. The
//!   dealer never reads the bytes, so the caching and unmapping rules are
//!   tested as in C++, and the contents are compared as bytes.
//! - `bookmark_node_children_view_unittest.cc`: all 7 tests are ported in
//!   [`bookmark_node_children_view`]. `BookmarkNode` is in no slice, so the
//!   view is run over a test type with an id. The C++ tests compare node
//!   pointers; the Rust tests compare the ids of the same nodes. Reverse
//!   iterators have no `==` here, so `rbegin() == crbegin()` is checked by
//!   comparing the sequences they give, and `rend()` is an empty iterator, as
//!   described in [`bookmark_node_children_view`].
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
//!   takes `&mut self` for `get_ruleset`, so the borrow checker allows only one
//!   caller at a time to change the cached mapping.
//! - `ValueView` is a public enum with `From` conversions, in place of the
//!   C++ constructor overloads.
//! - `RulesetDealer` sets the file offset of each duplicate of the ruleset file
//!   to 0 before it is mapped or handed out. A duplicate shares the offset of
//!   the stored file, and the Rust mapping in `components-trusted-vault-s2`
//!   reads from the current offset, while C++ `mmap` maps the whole file.
//!   Without the rewind, a second mapping of the same file reads nothing.
//! - `Value::invalid_utf8_string_value_for_testing` takes a `&str`, so it can
//!   only make valid UTF-8 bytes. The C++ function takes any bytes, which is
//!   [`values::Value::invalid_utf8_string_value_for_testing_bytes`].
//!
//! ## Modules
//!
//! The C++ unit tests are in `reader_unittest`, `writer_unittest` and
//! `values_unittest`. They are compiled only for tests.

use std::cell::RefCell;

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
mod ruleset_dealer_unittest;
#[cfg(test)]
mod values_unittest;
#[cfg(test)]
mod writer_unittest;

thread_local! {
    static UMA_HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histograms that the reader and the writer record to, for this thread.
/// They stand in for the global UMA recorder. Clones share the same samples.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// Empties the histograms of this thread, so that a test sees only the samples
/// of its own reads and writes, also when tests share a thread.
#[cfg(test)]
pub(crate) fn reset_uma_histograms() {
    UMA_HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
}
