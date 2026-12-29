// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these Chromium files, for Linux and ChromeOS:
//!
//! - `components/safe_browsing/content/browser/triggers/trigger_throttler.{h,cc}`,
//!   in [`trigger_throttler`]
//! - `components/safe_browsing/core/browser/safe_browsing_hats_delegate.{h,cc}`,
//!   in [`safe_browsing_hats_delegate`]
//! - `components/safe_browsing/core/browser/metrics_collector/safe_browsing_metrics_collector.{h,cc}`,
//!   in [`safe_browsing_metrics_collector`]
//! - `components/safe_browsing/core/browser/db/v4_update_protocol_manager.{h,cc}`,
//!   in [`v4_update_protocol_manager`]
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
//! - `VisitedLinkDatabase::VisitedLinkTableContainsAutoincrement`: declared in
//!   the header, and defined in no file of the source tree. It is `missing`.
//! - The `VLOG` and `DVLOG` messages of `visited_link_database.cc`. Logging is
//!   not ported.
//!
//! ## Tests not ported
//!
//! The two tests of `visited_link_database_unittest.cc`, `AddVisitedLink` and
//! `UpdateVisitedLink`, are ported in `visited_link_database_tests.rs`. They run
//! against a test-only fake of the connection, which implements exactly the
//! statements of `visited_link_database.rs`: the table and index creation, the
//! insert with four bindings, the two selects, the visit count update, the
//! delete and `does_table_exist`. Other SQL text panics. The fake keeps the
//! AUTOINCREMENT ids and the change count that the tests read. The C++ fixture
//! also creates a URL row with `URLDatabase::AddURL`. The visited link table
//! has no foreign key, so the tests use a `link_url_id` value in its place.
//!
//! The tests of `trigger_throttler_unittest.cc`,
//! `safe_browsing_hats_delegate_unittest.cc`,
//! `safe_browsing_metrics_collector_unittest.cc` (40 tests) and
//! `v4_update_protocol_manager_unittest.cc` (8 tests) are all ported, with the
//! same inputs and expected values. The Finch tests use a `FeatureList` that is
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
//! - The C++ `base::OneShotTimer`s of the metrics collector and of
//!   `V4UpdateProtocolManager` are deadlines on the tick clock. The host runs
//!   them with `run_logging_timer_if_due` and `run_update_timer_if_due`, and
//!   `run_timeout_if_due` runs the request timeout. The C++ task runner is not
//!   needed.
//! - The network request of `V4UpdateProtocolManager` is the
//!   `UpdateRequestFactory` and `UpdateRequest` traits, because
//!   `network::SimpleURLLoader` is not part of this crate. The host passes the
//!   response body to `on_url_loader_complete`.
//! - The update callback of `V4UpdateProtocolManager` cannot call back into the
//!   manager, because the manager is borrowed while the callback runs. The host
//!   schedules the next update after the callback returns.
//! - `SafeBrowsingMetricsCollector` keeps its state in `Rc<RefCell<..>>`, and
//!   its pref observer holds a `Weak` handle, so that the observer does not keep
//!   the collector alive. The C++ uses raw pointers for this.
//! - `SafeBrowsingMetricsCollector` takes a `Histograms` handle. The handle
//!   shares its samples when it is cloned, so the test fixture can read them.
//! - The two C++ overloads of `GetLatestEventTimestamp` are
//!   `get_latest_event_timestamp` and `get_latest_event_timestamp_with_filter`.
//! - `RemoveOldEventsFromPref` skips a state or event entry whose value is not
//!   a dictionary or a list. The C++ `GetDict()` and `GetList()` check that the
//!   value has that type.
//! - The histograms keep the raw samples. The bucket bounds of the C++ macros,
//!   such as the 1 second to 24 hour range of
//!   `SafeBrowsing.V4Update.NextUpdateInterval`, are not applied.
//! - `V4UpdateProtocolManager::handle_timeout` does nothing when no request is
//!   in flight. The C++ `HandleTimeout` does not check this. The C++ timer is
//!   stopped when a request completes, so the case does not occur there either.

pub mod safe_browsing_hats_delegate;
pub mod safe_browsing_metrics_collector;
pub mod trigger_throttler;
pub mod v4_update_protocol_manager;
pub mod visited_link_database;

#[cfg(test)]
mod test_support;
