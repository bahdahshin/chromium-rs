// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these Chromium files:
//!
//! - `components/subresource_filter/tools/rule_parser/rule.{h,cc}`: [`rule`].
//! - `components/metrics/serialization/metric_sample.{h,cc}`: [`metric_sample`].
//! - `components/metrics/structured/mojom/event_mojom_traits.{h,cc}`:
//!   [`event_mojom_traits`].
//! - `components/leveldb_proto/internal/proto_database_selector.{h,cc}`:
//!   [`proto_database_selector`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The production wiring of [`proto_database_selector::ProtoDatabaseSelector`].
//!   The selector takes the shared database through the traits
//!   [`proto_database_selector::SharedDatabaseProvider`],
//!   [`proto_database_selector::SharedDatabase`] and
//!   [`proto_database_selector::SharedClient`], since no crate joins them. The
//!   missing accessor is `get_client_async` on the `SharedProtoDatabase` trait of
//!   `components-segmentation-platform-s6`, which the provider gives: that trait
//!   has only `shutdown` and `set_delete_obsolete_delay_for_testing`. The
//!   `SharedProtoDatabase` of `components-leveldb-proto-s2` returns its stripped
//!   client, not the full client of
//!   `components-optimization-guide-s14`, whose `update_client_init_metadata`
//!   takes `&mut self` and so cannot implement [`proto_database_selector::SharedClient`]
//!   as it is.
//! - The C++ `MigrationDelegate` is not used by the selector. Its copy is
//!   `proto_database_selector::do_migration` (private), because
//!   `components-leveldb-proto-s1`'s `MigrationDelegate` takes a
//!   `UniqueProtoDatabase` on both sides and a shared client is not one.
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
//! `proto_database_selector.cc` has no unit test file in the source tree, so
//! the ten tests in `proto_database_selector/tests.rs` are written from the C++
//! code. They use fakes for the shared client, the shared database and its
//! provider, and real unique databases on the in-memory environment.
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
//! - `ProtoDatabaseSelector` is held by an `Rc`, and its callbacks hold clones
//!   of it, as the C++ `this` does. Its databases are `Rc<dyn SelectedDatabase>`,
//!   and a unique database that is still initializing is an
//!   `Rc<RefCell<UniqueProtoDatabase>>`. The C++ `unique_ptr` moves become `Rc`
//!   clones.
//! - `ProtoDatabaseSelector::new` takes the `DbContext` and the `Histograms` that
//!   C++ reads from globals. `RecordInitState` is the associated function
//!   `ProtoDatabaseSelector::record_init_state`, which records into the given
//!   histograms.
//! - `InitWithDatabase` always makes a new unique database and replaces the one in
//!   use. The C++ code reuses it when it is set.
//! - `AddTransaction` takes the oldest pending task out of the queue before it
//!   runs it. The C++ code runs it while it is still queued.
//! - A migration status that the C++ switch does not name is an error, with the
//!   state `BothUniqueAndSharedFailedOpen`. The C++ code has no case for it.
//! - A migration whose load reports success without any entries is a failure.
//!   The C++ code has no branch for it.
//! - The C++ `DCHECK`s are `debug_assert!`s.
//! - Rule `UrlRule` equality compares the fields that the C++ `operator==`
//!   compares. It does not compare the anchors, as in C++.

pub mod event_mojom_traits;
pub mod metric_sample;
pub mod proto_database_selector;
pub mod rule;
