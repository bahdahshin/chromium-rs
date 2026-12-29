// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/history_service_observer.h`.
//!
//! Every notification has an empty default body, as in C++.

use components_history_s1::keyword_id::KeywordId;
use components_history_s1::url_row::{URLRow, UrlId};

use crate::history_types::{DeletionInfo, URLRows, VisitedURLInfo};

/// `history::HistoryServiceObserver`: observes a `HistoryService` on the main
/// thread. Its notifications roughly match `HistoryBackendObserver`.
///
/// The C++ `HistoryService*` argument is the associated type `HistoryService`
/// here, because the service is not in this slice.
pub trait HistoryServiceObserver {
    /// The `HistoryService` that the notifications come from.
    type HistoryService: ?Sized;

    /// `OnURLVisited()`: a new visit was added, by a visit on this device or by
    /// sync from another device.
    fn on_url_visited(
        &mut self,
        _history_service: &Self::HistoryService,
        _visited_url_info: &VisitedURLInfo,
    ) {
    }

    /// `OnURLVisitedWithNavigationId()`: as `on_url_visited`, with the
    /// navigation ID of the underlying navigation.
    fn on_url_visited_with_navigation_id(
        &mut self,
        _history_service: &Self::HistoryService,
        _visited_url_info: &VisitedURLInfo,
    ) {
    }

    /// `OnURLsModified()`: a metadata-only update to URLs, such as a title
    /// change or expiry of some visits.
    fn on_urls_modified(
        &mut self,
        _history_service: &Self::HistoryService,
        _changed_urls: &URLRows,
    ) {
    }

    /// `OnHistoryDeletions()`: one or more URLs or visits were deleted.
    fn on_history_deletions(
        &mut self,
        _history_service: &Self::HistoryService,
        _deletion_info: &DeletionInfo,
    ) {
    }

    /// `OnHistoryServiceLoaded()`: the service finished loading.
    fn on_history_service_loaded(&mut self, _history_service: &Self::HistoryService) {}

    /// `HistoryServiceBeingDeleted()`: the service is being deleted.
    fn history_service_being_deleted(&mut self, _history_service: &Self::HistoryService) {}

    /// `OnKeywordSearchTermUpdated()`: a keyword search term was updated.
    fn on_keyword_search_term_updated(
        &mut self,
        _history_service: &Self::HistoryService,
        _row: &URLRow,
        _keyword_id: KeywordId,
        _term: &[u16],
    ) {
    }

    /// `OnKeywordSearchTermDeleted()`: a keyword search term was deleted.
    fn on_keyword_search_term_deleted(
        &mut self,
        _history_service: &Self::HistoryService,
        _url_id: UrlId,
    ) {
    }
}
