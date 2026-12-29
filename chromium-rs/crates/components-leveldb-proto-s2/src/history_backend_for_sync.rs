// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/sync/history_backend_for_sync.h`.
//!
//! This is the interface of the history backend that sync uses. The backend
//! itself is not in any crate, so the calls are a trait, and the caller supplies
//! the implementation.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::Time;
use components_history_s1::url_row::{URLRow, UrlId, VisitContentAnnotations, VisitId};
use components_history_s2::history_types::{
    AnnotatedVisit, ClusterId, ClusterVisit, VisitContextAnnotations, VisitQuery404sPolicy,
    VisitRow, VisitSource, VisitVector,
};
use url_s2::gurl::GURL;

/// `history::HistoryBackendForSync`. The C++ pointer types are `&mut`
/// references here, and the out-parameters of the C++ are `&mut` arguments
/// that are written only on success, as in C++.
///
/// `Observer` stands for `HistoryBackendObserver`. The observers are shared
/// (`Rc<RefCell<..>>`), and [`HistoryBackendForSync::remove_observer`] compares
/// them by pointer, as `RemoveObserver` compares raw pointers.
pub trait HistoryBackendForSync {
    /// The observer type of [`HistoryBackendForSync::add_observer`].
    type Observer: ?Sized;

    /// `IsExpiredVisitTime`: whether a visit at `time` is outside the history
    /// retention.
    fn is_expired_visit_time(&self, time: Time) -> bool;

    /// `CanAddURL`: whether the URL may be stored in history.
    fn can_add_url(&self, url: &GURL) -> bool;

    /// `GetURLByID`: fills `url_row` and returns true if the URL exists.
    fn get_url_by_id(&mut self, url_id: UrlId, url_row: &mut URLRow) -> bool;

    /// `GetVisitByID`: fills `visit_row` and returns true if the visit exists.
    fn get_visit_by_id(&mut self, visit_id: VisitId, visit_row: &mut VisitRow) -> bool;

    /// `GetVisitSource`: fills `source` and returns true if the visit has a
    /// source.
    fn get_visit_source(&mut self, visit_id: VisitId, source: &mut VisitSource) -> bool;

    /// `GetMostRecentVisitForURL`.
    fn get_most_recent_visit_for_url(
        &mut self,
        id: UrlId,
        visit_row: &mut VisitRow,
        policy_for_404_visits: VisitQuery404sPolicy,
    ) -> bool;

    /// `GetLastVisitByTime`.
    fn get_last_visit_by_time(&mut self, visit_time: Time, visit_row: &mut VisitRow) -> bool;

    /// `GetRedirectChain`.
    fn get_redirect_chain(&mut self, visit: VisitRow) -> VisitVector;

    /// `ToAnnotatedVisitsFromRows`.
    fn to_annotated_visits_from_rows(
        &mut self,
        visit_rows: &VisitVector,
        compute_redirect_chain_start_properties: bool,
    ) -> Vec<AnnotatedVisit>;

    /// `GetForeignVisit`: finds the visit that `originator_visit_id` names for
    /// the originator `originator_cache_guid`.
    fn get_foreign_visit(
        &mut self,
        originator_cache_guid: &str,
        originator_visit_id: VisitId,
        visit_row: &mut VisitRow,
    ) -> bool;

    /// `AddSyncedVisit`.
    fn add_synced_visit(
        &mut self,
        url: &GURL,
        title: &[u16],
        hidden: bool,
        visit: &VisitRow,
        context_annotations: Option<&VisitContextAnnotations>,
        content_annotations: Option<&VisitContentAnnotations>,
    ) -> VisitId;

    /// `UpdateSyncedVisit`.
    fn update_synced_visit(
        &mut self,
        url: &GURL,
        title: &[u16],
        hidden: bool,
        visit: &VisitRow,
        context_annotations: Option<&VisitContextAnnotations>,
        content_annotations: Option<&VisitContentAnnotations>,
    ) -> VisitId;

    /// `UpdateVisitReferrerOpenerIDs`.
    fn update_visit_referrer_opener_ids(
        &mut self,
        visit_id: VisitId,
        referrer_id: VisitId,
        opener_id: VisitId,
    ) -> bool;

    /// `AddVisitToSyncedCluster`.
    fn add_visit_to_synced_cluster(
        &mut self,
        cluster_visit: &ClusterVisit,
        originator_cache_guid: &str,
        originator_cluster_id: ClusterId,
    );

    /// `GetClusterIdContainingVisit`.
    fn get_cluster_id_containing_visit(&mut self, visit_id: VisitId) -> ClusterId;

    /// `GetFaviconURLsForURL`.
    fn get_favicon_urls_for_url(&mut self, page_url: &GURL) -> Vec<GURL>;

    /// `MarkVisitAsKnownToSync`.
    fn mark_visit_as_known_to_sync(&mut self, visit_id: VisitId);

    /// `DeleteAllForeignVisitsAndResetIsKnownToSync`.
    fn delete_all_foreign_visits_and_reset_is_known_to_sync(&mut self);

    /// `AddObserver`.
    fn add_observer(&mut self, observer: Rc<RefCell<Self::Observer>>);

    /// `RemoveObserver`. The observer is found by pointer identity.
    fn remove_observer(&mut self, observer: &Rc<RefCell<Self::Observer>>);
}
