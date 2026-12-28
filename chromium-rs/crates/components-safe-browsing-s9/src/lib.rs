// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these Chromium files, for Linux and ChromeOS:
//!
//! - `components/safe_browsing/content/browser/triggers/trigger_throttler.{h,cc}`,
//!   in [`trigger_throttler`]
//! - `components/safe_browsing/core/browser/safe_browsing_hats_delegate.{h,cc}`,
//!   in [`safe_browsing_hats_delegate`]
//! - `components/history/core/browser/visited_link_database.{h,cc}`, in
//!   [`visited_link_database`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/safe_browsing/core/browser/db/v4_update_protocol_manager.{h,cc}`:
//!   the whole file. It derives from `SBUpdateProtocolManager` and issues its
//!   requests with `network::SimpleURLLoader`, whose asynchronous download is
//!   not part of this crate. Every function of the file is `missing` in
//!   `PORTED.tsv`, and its 8 tests are not ported.
//! - `components/safe_browsing/core/browser/metrics_collector/safe_browsing_metrics_collector.{h,cc}`:
//!   the whole file. It stores its events in local state through the pref
//!   service, records histograms and schedules its logging with timers. None
//!   of that is ported yet. Its 40 tests are not ported.
//! - `VisitedLinkDatabase::VisitedLinkTableContainsAutoincrement`: declared in
//!   the header, and defined in no file of the source tree. It is `missing`.
//! - The `VLOG` and `DVLOG` messages of `visited_link_database.cc`, and the
//!   `UMA` histograms of the other files. Logging is not ported.
//!
//! ## Tests not ported
//!
//! - `visited_link_database_unittest.cc`: `AddVisitedLink` and `UpdateVisitedLink`.
//!   They run SQL against a real SQLite file, and read back the ids that
//!   SQLite assigns with AUTOINCREMENT. No SQL engine is in the source tree:
//!   `sql-s2` has the `DatabaseHost` trait and a scripted fake that cannot
//!   execute SQL, and that fake is private to its own tests. The tests also
//!   create the URL row with `URLDatabase` of `components-history-s3`, which
//!   this crate does not depend on.
//! - `v4_update_protocol_manager_unittest.cc`: all 8 tests, see above.
//! - `safe_browsing_metrics_collector_unittest.cc`: all 40 tests, see above.
//!
//! The tests of `trigger_throttler_unittest.cc` and
//! `safe_browsing_hats_delegate_unittest.cc` are all ported, with the same
//! inputs and expected values. The Finch tests use a `FeatureList` that is
//! passed to the constructor, instead of the global feature state.
//!
//! ## Differences from the C++
//!
//! - `TriggerThrottler::new` takes the `FeatureList` of the caller. The C++
//!   reads the field trials of the process in its constructor.
//! - `TriggerThrottler` keeps its pref service and clock in `Rc`, so that the
//!   C++ raw pointers are shared handles. Its trigger events are a `HashMap`,
//!   as the C++ `unordered_map`.
//! - `TriggerThrottler::cleanup_old_events` returns from the loop, as the C++
//!   does, when a trigger type has room in its quota. Trigger types after it
//!   in the map are not cleaned in that call. The order of the map is not
//!   specified, in C++ or here.
//! - `SafeBrowsingHatsDelegate::IsSurveyCandidate` is the free function
//!   `is_survey_candidate`, because a trait has no static function that a
//!   caller can name without a type.
//! - `VisitedLinkDatabase` is a trait whose `get_db` returns a
//!   `VisitedLinkDatabaseHost`, which adds `last_insert_row_id` and
//!   `last_change_count` to `DatabaseHost`. The URL functions that the GURL
//!   conversions need are an associated type, `Deps`.
//! - Visited link rows are read as bytes and turned into `GURL` with
//!   `GURL::from_bytes`, so text that is not UTF-8 keeps its bytes.

pub mod safe_browsing_hats_delegate;
pub mod trigger_throttler;
pub mod visited_link_database;

#[cfg(test)]
mod test_support;
