// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/history_backend_observer.h`.

use std::collections::BTreeSet;

use url_s2::gurl::GURL;

use crate::history_types::{URLRows, VisitRow, VisitUpdateReason};
use components_history_s1::url_row::URLRow;

/// `history::HistoryBackendObserver`: observes a history backend on the backend
/// task runner. Classes outside History use `HistoryServiceObserver`.
///
/// The C++ `HistoryBackend*` argument is the associated type `HistoryBackend`
/// here, because the backend is not in this slice.
pub trait HistoryBackendObserver {
    /// The `HistoryBackend` that the notifications come from.
    type HistoryBackend: ?Sized;

    /// `OnURLVisited()`: the user visited a URL. The IDs in the rows are the
    /// ones in effect in the main history database.
    fn on_url_visited(
        &mut self,
        history_backend: &Self::HistoryBackend,
        url_row: &URLRow,
        visit_row: &VisitRow,
    );

    /// `OnURLsModified()`: URLs were added or modified. `is_from_expiration` is
    /// true when expiration reduced the visit count.
    fn on_urls_modified(
        &mut self,
        history_backend: &Self::HistoryBackend,
        changed_urls: &URLRows,
        is_from_expiration: bool,
    );

    /// `OnHistoryDeletions()`: one or more URLs were deleted. When `all_history`
    /// is true, `deleted_rows` and `favicon_urls` have no
    /// meaning.
    fn on_history_deletions(
        &mut self,
        history_backend: &Self::HistoryBackend,
        all_history: bool,
        expired: bool,
        deleted_rows: &URLRows,
        favicon_urls: &BTreeSet<GURL>,
    );

    /// `OnVisitUpdated()`: a visit, or some of its annotations, was updated.
    fn on_visit_updated(&mut self, visit: &VisitRow, reason: VisitUpdateReason);

    /// `OnVisitDeleted()`: a visit was deleted, by expiry or by the user.
    fn on_visit_deleted(&mut self, visit: &VisitRow);
}
