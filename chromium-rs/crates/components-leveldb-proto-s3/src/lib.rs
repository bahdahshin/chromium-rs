// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these Chromium files:
//!
//! - `components/subresource_filter/tools/rule_parser/rule.{h,cc}`: [`rule`].
//! - `components/metrics/serialization/metric_sample.{h,cc}`: [`metric_sample`].
//! - `components/metrics/structured/mojom/event_mojom_traits.{h,cc}`:
//!   [`event_mojom_traits`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/leveldb_proto/internal/proto_database_selector.{h,cc}`: the
//!   `ProtoDatabaseSelector` class is not ported, so these 31 functions are
//!   `missing` in `PORTED.tsv`. Its state machine chooses between a unique and a
//!   shared database, and migrates the data between them. The C++ shared client
//!   derives from `UniqueProtoDatabase`, but `components-leveldb-proto-s2` has
//!   it as a separate type. `components-leveldb-proto-s1`'s
//!   `MigrationDelegate::do_migration` takes a `UniqueProtoDatabase` on both
//!   sides, so the migration of a shared client would have to be written again
//!   in this crate. That is not done in this crate yet. The
//!   `ProtoDatabaseInitState` enum and `record_init_state` are already ported in
//!   `components-leveldb-proto-s2`. The file has no unit test in this slice.
//!
//! ## Tests not ported
//!
//! - `rule_unittest.cc`, `TEST(RuleTest, CanonicalizeUrlPattern)`: this test
//!   parses rule texts with `RuleParser`, whose implementation
//!   `rule_parser.cc` is in no crate. The test is not ported. The function
//!   `canonicalize_url_pattern_expected_values` in `rule/tests.rs` checks the
//!   same expected values, on the fields that the parser gives for those rule
//!   texts. Those fields are written by hand from the rule syntax.
//!
//! The other five TESTs of `rule_unittest.cc` are ported in `rule/tests.rs`:
//! `DefaultUrlRule`, `CanonicalizeDomainList`, `UrlRuleToString`,
//! `StyleRuleToString` and `GetAnchorsIfSupported`.
//!
//! The source tree has no unit test file for `metric_sample`, so its tests in
//! this crate were written from `metric_sample.cc`. For `event_mojom_traits`,
//! `mojom_traits_unittest.cc` has two TESTs, `ValidEvent` and `EventWithUptime`,
//! which are ported in `event_mojom_traits/tests.rs`. The other tests of that
//! module were written from `event_mojom_traits.cc` and
//! `base/strings/string_number_conversions.cc`.
//!
//! ## Differences from the C++
//!
//! - The C++ `ToString` overloads for the protobuf rules are
//!   [`rule::url_rule_to_string`] and [`rule::style_rule_to_string`]. The C++
//!   `operator<<` for the two rule types is the `Display` implementation.
//! - `MetricSample` names and serialized strings are byte strings, `&[u8]` and
//!   `Vec<u8>`, as the C++ `std::string` values are. `ToString` is
//!   `MetricSample::to_serialized`. As in the C++ `%s` format, a name is
//!   written up to its first NUL byte.
//! - The C++ `std::unique_ptr<MetricSample>` is `Box<MetricSample>`.
//! - `MetricSample` is not copyable in C++, and the Rust type does not implement
//!   `Clone`.
//! - The C++ `CHECK` and `LOG(FATAL)` failures are panics, and their functions
//!   document `# Panics`.
//! - In `event_mojom_traits`, the mojom types are plain Rust values, so the
//!   C++ traits are functions. A failed C++ `Read` returns `None`.
//!   `long_value` keeps the value that `base::StringToInt64` writes even when
//!   the text is not a whole number. `base::Value(double)` stores 0.0 for NaN
//!   and the infinities when a double is read.
//! - Rule `UrlRule` equality compares the fields that the C++ `operator==`
//!   compares. It does not compare the anchors, as in C++.

pub mod event_mojom_traits;
pub mod metric_sample;
pub mod rule;
