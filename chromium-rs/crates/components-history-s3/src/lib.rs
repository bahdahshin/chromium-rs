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
//!
//! ## State
//!
//! This crate has not been accepted, because the URL database, the mojom
//! traits of the content settings and the external metrics are not ported,
//! with 33 of their C++ tests.
//!
//! ## Not ported
//!
//! - `components/history/core/browser/url_database.{h,cc}`: not started in
//!   this crate. It needs the SQLite statement and database API of `sql-s2`
//!   for every query it runs, and the real SQL results of these queries.
//! - `components/content_settings/core/common/content_settings_mojom_traits.{h,cc}`:
//!   not started in this crate.
//! - `components/metrics/structured/external_metrics.{h,cc}`: not started in
//!   this crate.
//!
//! ## Tests not ported
//!
//! The tests of `visit_tracker_unittest.cc` are ported: `SimpleTransitions`,
//! `Frames`, `MultiProcess`, `ProcessRemove`, `RemoveVisitById` and `Clear`.
//!
//! The tests of `url_database_unittest.cc`, `content_settings_mojom_traits_unittest.cc`
//! and `external_metrics_unittest.cc` are not ported yet.
//!
//! ## Differences from the C++
//!
//! - `VisitTracker::Clear` keeps the visit id range, as the C++ does. The
//!   range is reset only when the last context is cleared, or when the tracker
//!   becomes empty and a visit is added.
//! - `VisitTracker::GetLastVisit` and `VisitTracker::IsEmpty` take `&self`.
//!   The C++ member functions are not `const`, but they do not change the
//!   tracker.

pub mod visit_tracker;
