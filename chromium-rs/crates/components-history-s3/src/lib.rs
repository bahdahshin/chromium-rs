// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/history/core/browser`
//! and two files of `components` that are in the same slice.
//!
//! C++ files covered:
//!
//! - `components/history/core/browser/visit_tracker.{h,cc}`: in
//!   [`visit_tracker`].
//! - `components/history/core/browser/url_database.{h,cc}`: in
//!   [`url_database`]. The `URLDatabase` class is the trait
//!   [`url_database::UrlDatabase`]. The statements run through
//!   `sql-s2`, and the tests run against a scripted model of the SQL
//!   in `url_database_fake`, since no SQLite is in the tree.
//! - `components/metrics/structured/external_metrics.{h,cc}`: in
//!   [`external_metrics`].
//! - `components/content_settings/core/common/content_settings_mojom_traits.{h,cc}`:
//!   in [`content_settings_mojom_traits`]. The `StructTraits` and `EnumTraits`
//!   are functions of the traits structs there. Round trips go through the
//!   mojom structs, not through serialization.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/history/core/browser/url_database.{h,cc}`: `LOG` and `VLOG`
//!   are not ported. The crash key that `RecreateURLTableWithAllContents` sets
//!   on a failed copy is ported as [`url_database::RECREATE_URL_TABLE_DESCRIPTION`].
//! - `components/metrics/structured/external_metrics.{h,cc}`: ported in
//!   full. `flock` is not in `std`, so the caller supplies it as the
//!   [`external_metrics::FileLock`] trait.
//!
//! ## Tests not ported
//!
//! `visit_tracker_unittest.cc`: all 6 TEST are ported, as the tests of
//! [`visit_tracker`].
//!
//! `external_metrics_unittest.cc`: all 9 TEST_F are ported, as the tests of
//! [`external_metrics`]. The C++ fixture's `TaskEnvironment` is a
//! [`chromium_base::task::TaskQueue`], and the temporary directory is a
//! plain directory under `std::env::temp_dir()`, removed when the test ends.
//!
//! `content_settings_mojom_traits_unittest.cc`: all 6 TEST are ported, as the
//! tests of [`content_settings_mojom_traits`]. The round trip is made through the
//! mojom structs of the traits, not through serialization, since the generated
//! Rust mojom types are plain values.
//!
//! `url_database_unittest.cc`: all 18 TEST_F are ported, as the tests of
//! [`url_database`] in `url_database_tests`. They run against the scripted model
//! `url_database_fake`, not SQLite. The model understands only the SQL forms of
//! the URL database, and a statement with other SQL is invalid.
//!
//! ## Differences from the C++
//!
//! - `VisitTracker::Clear` keeps the visit id range, as the C++ does. The
//!   range is reset only when the last context is cleared, or when the tracker
//!   becomes empty and a visit is added.
//! - `VisitTracker::get_last_visit` takes `&self`. The C++ `GetLastVisit` is
//!   not `const`, but it does not change the tracker. `is_empty` takes `&self`,
//!   as the C++ `IsEmpty() const` does.
//! - `ContentSettingEnumTraits::to_mojom` returns `None` for
//!   `CONTENT_SETTING_NUM_SETTINGS`, where the C++ `NOTREACHED()` ends the
//!   process.
//! - `RuleMetaDataTraits::from_mojom` cannot see an invalid enum value,
//!   since the mojom enums are Rust enums. The C++ reads of the enums can
//!   fail there.
//! - `external_metrics`: the C++ reads the directory on a background task
//!   runner. Here the read is done on the calling thread, and the callback
//!   is posted to the task queue. `LOG` and `VLOG` are not ported.
//! - `URLDatabase` is the trait [`url_database::UrlDatabase`]. The C++ fixed
//!   members become trait methods: `GetDB` is `get_db`, the `URLDatabase`
//!   constructor is the implementing struct, and the TextServices, the clock,
//!   the GURL dependencies and IDNToUnicode are trait methods that the
//!   implementor supplies.
//! - `URLDatabase::GetURLRows` returns its rows in a `BTreeMap`. The query
//!   of 12 IDs or fewer is one statement per ID, and larger queries run in
//!   batches of 250 IDs.
//! - The crash key takes the message of `UrlDatabaseHost::get_error_message`.
//!   The test model has no SQLite error text, so its message is the result
//!   code of the failed statement.
//! - `CreateKeywordSearchTermVisitEnumerator` with a prefix leaves the upper
//!   bound empty when the normalized prefix is empty, so no row matches.
//! - The keyword search term tests of `url_database_unittest.cc` compute their
//!   days with `UtcTimeZone`, and the most repeated ranking takes the same
//!   time zone, where the C++ tests use the local midnight. The relative
//!   times and the expected values are the same.

pub mod content_settings_mojom_traits;
pub mod external_metrics;
pub mod url_database;
#[cfg(test)]
mod url_database_fake;
#[cfg(test)]
mod url_database_tests;
pub mod visit_tracker;
