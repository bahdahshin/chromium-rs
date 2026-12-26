// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `components/history/core/browser/history_types.{h,cc}`, in [`history_types`]
//! - `components/history/core/browser/history_backend_notifier.h`, in
//!   [`history_backend_notifier`]
//! - `components/history/core/browser/history_backend_observer.h`, in
//!   [`history_backend_observer`]
//! - `components/history/core/browser/history_service_observer.h`, in
//!   [`history_service_observer`]
//! - `components/history/core/browser/keyword_search_term.{h,cc}`, in
//!   [`keyword_search_term`]
//! - `components/sync/base/sync_util.{h,cc}`, in [`base::sync_util`]
//! - `components/sync/model/entity_change.{h,cc}`, in [`model::entity_change`]
//! - `components/sync/model/mutable_data_batch.{h,cc}`, in
//!   [`model::mutable_data_batch`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `sync_util.cc`: the Windows, macOS, Android, iOS, FreeBSD and OpenBSD
//!   branches of `GetSystemString()` and the Android form factor code that uses
//!   `ui::GetDeviceFormFactor()`. The Linux and ChromeOS strings are in
//!   [`base::sync_util::SyncSystem`].
//! - `sync_util.cc`: the `LOG(WARNING)` for an invalid `--sync-url` value. The
//!   value is ignored, as in C++, but nothing is logged.
//! - `GaiaConfig::GetInstance()` is not ported. [`base::sync_util::GaiaConfig`]
//!   is the lookup that `GetSyncServiceURL()` uses, and the caller supplies it.
//! - `version_info::GetLastChange()`, `IsOfficialBuild()` and
//!   `GetChannelString()` are not in the workspace. The version number comes
//!   from `BaseVersionInfo`. [`base::sync_util::VersionInfo`] holds the other
//!   three calls, and the caller supplies them.
//! - `keyword_search_term.h`: the `friend class URLDatabase` that fills the
//!   enumerators. `URLDatabase` is not in this slice, so the enumerators have
//!   `statement_mut()` and `mark_initialized()` for it.
//! - `history_backend_notifier.h`, `history_backend_observer.h` and
//!   `history_service_observer.h` name `HistoryBackend` and `HistoryService`
//!   by associated types, because those classes are not in this slice.
//! - `DomainDiversityCallback`, a `base::OnceCallback`, is a
//!   `Box<dyn FnOnce(...)>`, as `chromium-base` maps `OnceCallback`.
//! - `entity_change.h` and `mutable_data_batch.h` use `DataBatch` and
//!   `EntityData` from `components-sync-s2` and `components-sync-s5`.
//!
//! ## Tests not ported
//!
//! - `sync_util_unittest.cc`, `SyncUtilTest.MakeUserAgentForSyncAndroidDesktop`:
//!   it is compiled only for Android, and it calls
//!   `base::android::device_info`, which is not ported.
//!
//! Every other test of the three test files is ported: the tests of
//! `history_types_unittest.cc`, `sync_util_unittest.cc` and
//! `mutable_data_batch_unittest.cc`. Additional tests cover `EntityChange` and
//! the `GaiaConfig` and `--sync-url` cases of `GetSyncServiceURL()`.
//!
//! ## Differences from the C++
//!
//! - `base::Time::Now()` and `Time::LocalMidnight()` are arguments:
//!   `QueryOptions::set_recent_day_range()` takes `now`, and
//!   `ExpireHistoryArgs::set_time_range_for_one_day()` takes a
//!   `LocalTimeZone`, which gives only `LocalMidnight()`. The end of the day is
//!   computed as `NextLocalMidnight()` is in C++, from that midnight.
//! - `ClusterId` is a newtype over `u64`, since `base::IdType64` is not in
//!   `chromium-base`.
//! - `QueryResults::back()` and `Cluster::get_most_recent_visit()` return
//!   `None` for an empty list.
//! - `QueryResults::delete_range()` and `MutableDataBatch::next()` panic when
//!   their precondition does not hold. C++ checks these with DCHECK.
//! - `DeletionTimeRange`, `DeletionInfo`, `ClusterKeywordData`, `Cluster` and
//!   `ExpireHistoryArgs` DCHECKs are `debug_assert!`s.
//! - `QueryResults::delete_range()`: a deleted URL that has no index entry is
//!   skipped. A debug assertion reports it.
//! - `AnnotatedVisit::default()` and `VisitedURLInfo::default()` use
//!   `VisitSource::Synced` and `VisitResponseCodeCategory::Not404`, the zero
//!   values, for `source` and `response_code_category`.
//! - `MostVisitedURL`'s equality compares the URLs only, as in C++.
//! - `ClusterKeywordData::operator==` is the same test: the same type and
//!   scores within 1e-8, as `f32`.
//! - `ClusterKeywordData::ToString()` and `operator<<` are one `Display` impl.
//! - `QueryOptions::DuplicateHandling`, `VisitOrder` and the other C++ enum
//!   values have CamelCase names.
//! - `EntityChange::type()` is `change_type()`, because `type` is a keyword.
//! - `GetSystemString()` gives the Linux or ChromeOS string, selected by the
//!   `SyncSystem` argument. Other systems have no string here.
//! - `MakeUserAgentForSync()` takes the version and the system as arguments.
//!   `FormatUserAgentForSync()` is `internal::format_user_agent_for_sync()`.
//! - `SYNC_USER_AGENT_PRODUCT` is `"Chrome"`, as the unit test expects.

pub mod base;
pub mod history_backend_notifier;
pub mod history_backend_observer;
pub mod history_service_observer;
pub mod history_types;
pub mod keyword_search_term;
pub mod model;
