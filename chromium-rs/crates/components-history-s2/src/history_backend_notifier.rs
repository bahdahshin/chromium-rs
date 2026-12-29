// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/history_backend_notifier.h`.

use std::collections::BTreeSet;

use url_s2::gurl::GURL;

use crate::history_types::{
    DeletedVisit, DeletionInfo, URLRows, VisitRow, VisitUpdateReason, VisitedURLInfo,
};

/// `history::HistoryBackendNotifier`: forwards the notifications of the
/// history backend's client to the interested observers.
pub trait HistoryBackendNotifier {
    /// `NotifyFaviconsChanged()`: the favicons for the page URLs and the icon
    /// URL have changed. `page_urls` may be empty when `icon_url` is set, and
    /// the other way round.
    fn notify_favicons_changed(&mut self, page_urls: &BTreeSet<GURL>, icon_url: &GURL);

    /// `NotifyURLVisited()`: a visit to a URL occurred.
    fn notify_url_visited(&mut self, visited_url_info: VisitedURLInfo);

    /// `NotifyURLsModified()`: `changed_urls` have been changed or added.
    fn notify_urls_modified(&mut self, changed_urls: &URLRows, is_from_expiration: bool);

    /// `NotifyDeletions()`: some or all of the URLs have been deleted.
    fn notify_deletions(&mut self, deletion_info: DeletionInfo);

    /// `NotifyVisitUpdated()`: a visit has been updated.
    fn notify_visit_updated(&mut self, visit: &VisitRow, reason: VisitUpdateReason);

    /// `NotifyVisitsDeleted()`: visits have been deleted. The list may also
    /// have the visited links that were deleted with them.
    fn notify_visits_deleted(&mut self, visits: &[DeletedVisit]);
}
