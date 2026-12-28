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
//! - `components/metrics/structured/external_metrics.{h,cc}`: in
//!   [`external_metrics`].
//! - `components/content_settings/core/common/content_settings_mojom_traits.{h,cc}`:
//!   partly, in [`content_settings_mojom_traits`]. `PatternParts`,
//!   `ContentSetting` and `RuleMetaData` are ported. The traits of
//!   `ContentSettingsPattern`, `ContentSettingPatternSource` and
//!   `RendererContentSettingRules` are not, see "Not ported".
//!
//! ## State
//!
//! This crate has not been accepted, because the URL database and the mojom
//! traits of the content settings are not ported, with 21 of their C++ tests.
//!
//! ## Not ported
//!
//! - `components/history/core/browser/url_database.{h,cc}`: not started in
//!   this crate. It needs the SQLite statement and database API of `sql-s2`
//!   for every query it runs (see `sql_s2::database::DatabaseHost` and
//!   `SqliteStatement`), and the real SQL results of these queries.
//! - `components/content_settings/core/common/content_settings_mojom_traits.{h,cc}`:
//!   the traits of `ContentSettingsPattern` (`StructTraits` `parts` and
//!   `is_valid`, and `Read`), of `ContentSettingPatternSource` (`Read`), and
//!   of `RendererContentSettingRules` (`Read`) are missing. `ContentSettingsPattern`
//!   in `components-content-settings-s1` has no accessor for its `parts_`, no
//!   public constructor from parts with a validity flag (`from_parts` is
//!   private). `ContentSettingsPattern` does have `PartialEq`. These are needed
//!   to read and write the private fields that the C++ traits access. The fix
//!   is one accessor, `ContentSettingsPattern::parts`, and one public
//!   constructor from parts and a validity flag, in that crate.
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
//! `content_settings_mojom_traits_unittest.cc`: 3 of the 6 TEST are ported:
//! `Roundtrips_PatternParts`, `Roundtrips_ContentSetting` and
//! `Roundtrips_RuleMetadata`. The round trip is made through the mojom
//! structs of the traits, not through serialization, since the generated
//! Rust mojom types are plain values. Not ported, with the reason of the
//! section above: `Roundtrips_ContentSettingsPattern`,
//! `Roundtrips_ContentSettingPatternSource` and
//! `Roundtrips_RendererContentSettingRules`. They need
//! the accessor and the public constructor of `ContentSettingsPattern` named above.
//!
//! `url_database_unittest.cc`: none of the 18 TEST_F is ported, since
//! `URLDatabase` is not ported yet: `AddAndUpdateURL`,
//! `KeywordSearchTerms_Prefix`, `KeywordSearchTerms_ZeroPrefix`,
//! `KeywordSearchTerms_MostRepeated`, `DeleteURLDeletesKeywordSearchTermVisit`,
//! `EnumeratorForSignificant`, `EnumeratorForTypedOrSearched`,
//! `KeywordSearchTermRowEnumerator`, `InsertKeywordSearchTermRow`,
//! `GetAndDeleteKeywordSearchTermByTerm`, `MigrationURLTableForAddingAUTOINCREMENT`,
//! `URLTableContainsAUTOINCREMENTTest`, `CreateTemporaryURLTableDropsExistingTable`,
//! `GetURLCountAndLastVisitForPrefix`, `GetURLRows_EmptyInput`,
//! `GetURLRows_NonExistentAndCorrupt`, `GetURLRows_DuplicateIDs` and
//! `GetURLRows_BatchChunking`.
//!
//! ## Differences from the C++
//!
//! - `VisitTracker::Clear` keeps the visit id range, as the C++ does. The
//!   range is reset only when the last context is cleared, or when the tracker
//!   becomes empty and a visit is added.
//! - `VisitTracker::GetLastVisit` and `VisitTracker::IsEmpty` take `&self`.
//!   The C++ member functions are not `const`, but they do not change the
//!   tracker.
//! - `ContentSettingEnumTraits::to_mojom` returns `None` for
//!   `CONTENT_SETTING_NUM_SETTINGS`, where the C++ `NOTREACHED()` ends the
//!   process.
//! - `RuleMetaDataTraits::from_mojom` cannot see an invalid enum value,
//!   since the mojom enums are Rust enums. The C++ reads of the enums can
//!   fail there.
//! - `external_metrics`: the C++ reads the directory on a background task
//!   runner. Here the read is done on the calling thread, and the callback
//!   is posted to the task queue. `LOG` and `VLOG` are not ported.

pub mod visit_tracker;

pub mod content_settings_mojom_traits;
pub mod external_metrics;
