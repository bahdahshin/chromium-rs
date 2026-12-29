// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `visit_id_remapper_unittest.cc`.
//!
//! `TestHistoryBackendForSync` of the C++ tests is [`FakeBackend`] here. It
//! stores the visits in a list, as the C++ fake does, and counts the calls to
//! `GetForeignVisit`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::Time;
use components_history_s1::url_row::{URLRow, UrlId, VisitContentAnnotations, VisitId};
use components_history_s2::history_types::{
    AnnotatedVisit, ClusterId, ClusterVisit, VisitContextAnnotations, VisitQuery404sPolicy,
    VisitRow, VisitSource, VisitVector,
};
use ui_base_s1::page_transition_types::PageTransition;
use url_s2::gurl::GURL;

use crate::history_backend_for_sync::HistoryBackendForSync;
use crate::visit_id_remapper::VisitIDRemapper;

const ORIGINATOR_CACHE_GUID: &str = "originator";

/// The fake history backend. It keeps the visits in the order they were added.
#[derive(Default)]
struct FakeBackend {
    visits: Vec<VisitRow>,
    get_foreign_visit_call_count: u32,
}

impl FakeBackend {
    /// `AddVisit`: stores the visit and returns its new ID, which is one more
    /// than the number of visits, as the database numbers rows from 1.
    fn add_visit(&mut self, mut row: VisitRow) -> VisitId {
        let id = self.visits.len() as VisitId + 1;
        row.visit_id = id;
        self.visits.push(row);
        id
    }
}

impl HistoryBackendForSync for FakeBackend {
    type Observer = ();

    fn is_expired_visit_time(&self, _time: Time) -> bool {
        unreachable!("not used by the remapper")
    }

    fn can_add_url(&self, _url: &GURL) -> bool {
        unreachable!("not used by the remapper")
    }

    fn get_url_by_id(&mut self, _url_id: UrlId, _url_row: &mut URLRow) -> bool {
        unreachable!("not used by the remapper")
    }

    fn get_visit_by_id(&mut self, _visit_id: VisitId, _visit_row: &mut VisitRow) -> bool {
        unreachable!("not used by the remapper")
    }

    fn get_visit_source(&mut self, _visit_id: VisitId, _source: &mut VisitSource) -> bool {
        unreachable!("not used by the remapper")
    }

    fn get_most_recent_visit_for_url(
        &mut self,
        _id: UrlId,
        _visit_row: &mut VisitRow,
        _policy_for_404_visits: VisitQuery404sPolicy,
    ) -> bool {
        unreachable!("not used by the remapper")
    }

    fn get_last_visit_by_time(&mut self, _visit_time: Time, _visit_row: &mut VisitRow) -> bool {
        unreachable!("not used by the remapper")
    }

    fn get_redirect_chain(&mut self, _visit: VisitRow) -> VisitVector {
        unreachable!("not used by the remapper")
    }

    fn to_annotated_visits_from_rows(
        &mut self,
        _visit_rows: &VisitVector,
        _compute_redirect_chain_start_properties: bool,
    ) -> Vec<AnnotatedVisit> {
        unreachable!("not used by the remapper")
    }

    /// `GetForeignVisit`: finds the visit of the originator, and counts the call.
    fn get_foreign_visit(
        &mut self,
        originator_cache_guid: &str,
        originator_visit_id: VisitId,
        visit_row: &mut VisitRow,
    ) -> bool {
        self.get_foreign_visit_call_count += 1;
        let found = self.visits.iter().find(|visit| {
            visit.originator_cache_guid == originator_cache_guid
                && visit.originator_visit_id == originator_visit_id
        });
        match found {
            Some(visit) => {
                *visit_row = visit.clone();
                true
            }
            None => false,
        }
    }

    fn add_synced_visit(
        &mut self,
        _url: &GURL,
        _title: &[u16],
        _hidden: bool,
        _visit: &VisitRow,
        _context_annotations: Option<&VisitContextAnnotations>,
        _content_annotations: Option<&VisitContentAnnotations>,
    ) -> VisitId {
        unreachable!("not used by the remapper")
    }

    fn update_synced_visit(
        &mut self,
        _url: &GURL,
        _title: &[u16],
        _hidden: bool,
        _visit: &VisitRow,
        _context_annotations: Option<&VisitContextAnnotations>,
        _content_annotations: Option<&VisitContentAnnotations>,
    ) -> VisitId {
        unreachable!("not used by the remapper")
    }

    /// `UpdateVisitReferrerOpenerIDs`: writes the referrer and opener of a
    /// stored visit.
    fn update_visit_referrer_opener_ids(
        &mut self,
        visit_id: VisitId,
        referrer_id: VisitId,
        opener_id: VisitId,
    ) -> bool {
        match self
            .visits
            .iter_mut()
            .find(|visit| visit.visit_id == visit_id)
        {
            Some(visit) => {
                visit.referring_visit = referrer_id;
                visit.opener_visit = opener_id;
                true
            }
            None => false,
        }
    }

    fn add_visit_to_synced_cluster(
        &mut self,
        _cluster_visit: &ClusterVisit,
        _originator_cache_guid: &str,
        _originator_cluster_id: ClusterId,
    ) {
        unreachable!("not used by the remapper")
    }

    fn get_cluster_id_containing_visit(&mut self, _visit_id: VisitId) -> ClusterId {
        unreachable!("not used by the remapper")
    }

    fn get_favicon_urls_for_url(&mut self, _page_url: &GURL) -> Vec<GURL> {
        unreachable!("not used by the remapper")
    }

    fn mark_visit_as_known_to_sync(&mut self, _visit_id: VisitId) {
        unreachable!("not used by the remapper")
    }

    fn delete_all_foreign_visits_and_reset_is_known_to_sync(&mut self) {
        unreachable!("not used by the remapper")
    }

    fn add_observer(&mut self, _observer: Rc<RefCell<()>>) {
        unreachable!("not used by the remapper")
    }

    fn remove_observer(&mut self, _observer: &Rc<RefCell<()>>) {
        unreachable!("not used by the remapper")
    }
}

/// `AddVisitToRemapper`.
fn add_visit_to_remapper(remapper: &mut VisitIDRemapper<'_, FakeBackend>, row: &VisitRow) {
    remapper.register_visit(
        row.visit_id,
        &row.originator_cache_guid,
        row.originator_visit_id,
        row.originator_referring_visit,
        row.originator_opener_visit,
    );
}

/// `VisitIDRemapperTest::AddVisitToBackend`.
fn add_visit_to_backend(
    backend: &mut FakeBackend,
    originator_cache_guid: &str,
    originator_visit_id: VisitId,
    originator_referring_visit_id: VisitId,
    originator_opener_visit_id: VisitId,
    transition: PageTransition,
) -> VisitRow {
    let mut row = VisitRow {
        originator_cache_guid: originator_cache_guid.to_string(),
        originator_visit_id,
        originator_referring_visit: originator_referring_visit_id,
        originator_opener_visit: originator_opener_visit_id,
        transition,
        ..VisitRow::default()
    };
    row.visit_id = backend.add_visit(row.clone());
    row
}

/// The default transition of the fixture: `LINK | CHAIN_START | CHAIN_END`.
fn default_transition() -> PageTransition {
    PageTransition::LINK | PageTransition::CHAIN_START | PageTransition::CHAIN_END
}

#[test]
fn remaps_from_memory() {
    let mut backend = FakeBackend::default();
    // Three visits: the second is referred by the first, and the third is
    // opened by the second.
    let added_visit0 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        101,
        0,
        0,
        default_transition(),
    );
    let added_visit1 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        102,
        added_visit0.originator_visit_id,
        0,
        default_transition(),
    );
    let added_visit2 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        103,
        0,
        added_visit1.originator_visit_id,
        default_transition(),
    );

    {
        // The visits are not guaranteed to be added in order, so add them in an
        // arbitrary order here.
        let mut remapper = VisitIDRemapper::new(&mut backend);
        add_visit_to_remapper(&mut remapper, &added_visit2);
        add_visit_to_remapper(&mut remapper, &added_visit0);
        add_visit_to_remapper(&mut remapper, &added_visit1);
        remapper.remap_ids();
    }

    let visits = &backend.visits;
    assert_eq!(visits.len(), 3);
    // The non-originator referring and opener visits were set.
    assert_eq!(visits[0].visit_id, added_visit0.visit_id);
    assert_eq!(visits[0].referring_visit, 0);
    assert_eq!(visits[0].opener_visit, 0);
    assert_eq!(visits[1].visit_id, added_visit1.visit_id);
    assert_eq!(visits[1].referring_visit, added_visit0.visit_id);
    assert_eq!(visits[1].opener_visit, 0);
    assert_eq!(visits[2].visit_id, added_visit2.visit_id);
    assert_eq!(visits[2].referring_visit, 0);
    assert_eq!(visits[2].opener_visit, added_visit1.visit_id);
    // Nothing was read from the database: the remapping was done in memory.
    assert_eq!(backend.get_foreign_visit_call_count, 0);
}

#[test]
fn remaps_from_db() {
    let mut backend = FakeBackend::default();
    // Two visits already exist in the database.
    let existing_visit0 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        101,
        0,
        0,
        default_transition(),
    );
    let existing_visit1 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        102,
        0,
        0,
        default_transition(),
    );
    // Two visits are newly added, pointing to the two existing visits as their
    // referrer and opener.
    let added_visit0 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        201,
        existing_visit0.originator_visit_id,
        0,
        default_transition(),
    );
    let added_visit1 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        202,
        0,
        existing_visit1.originator_visit_id,
        default_transition(),
    );

    {
        let mut remapper = VisitIDRemapper::new(&mut backend);
        add_visit_to_remapper(&mut remapper, &added_visit1);
        add_visit_to_remapper(&mut remapper, &added_visit0);
        remapper.remap_ids();
    }

    let visits = &backend.visits;
    assert_eq!(visits.len(), 4);
    assert_eq!(visits[0].visit_id, existing_visit0.visit_id);
    assert_eq!(visits[1].visit_id, existing_visit1.visit_id);
    assert_eq!(visits[2].visit_id, added_visit0.visit_id);
    assert_eq!(visits[2].referring_visit, existing_visit0.visit_id);
    assert_eq!(visits[2].opener_visit, 0);
    assert_eq!(visits[3].visit_id, added_visit1.visit_id);
    assert_eq!(visits[3].referring_visit, 0);
    assert_eq!(visits[3].opener_visit, existing_visit1.visit_id);
    // The database was queried, unlike in `remaps_from_memory`.
    assert_ne!(backend.get_foreign_visit_call_count, 0);
}

#[test]
fn remaps_referrer_chain() {
    let mut backend = FakeBackend::default();
    // A redirect chain of three visits. The first visit of the chain was opened
    // by a previous visit. A later visit was opened by the last visit of the
    // chain.
    let visit_first = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        101,
        0,
        0,
        default_transition(),
    );
    let visit_chain0 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        201,
        0,
        visit_first.originator_visit_id,
        PageTransition::LINK | PageTransition::CHAIN_START,
    );
    let visit_chain1 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        202,
        visit_chain0.originator_visit_id,
        0,
        PageTransition::LINK | PageTransition::CLIENT_REDIRECT,
    );
    let visit_chain2 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        203,
        visit_chain1.originator_visit_id,
        0,
        PageTransition::LINK | PageTransition::SERVER_REDIRECT | PageTransition::CHAIN_END,
    );
    let visit_last = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        301,
        0,
        visit_chain2.originator_visit_id,
        default_transition(),
    );

    {
        let mut remapper = VisitIDRemapper::new(&mut backend);
        // The visits are not guaranteed to be added in order, so add them in an
        // arbitrary order here.
        add_visit_to_remapper(&mut remapper, &visit_chain0);
        add_visit_to_remapper(&mut remapper, &visit_chain1);
        add_visit_to_remapper(&mut remapper, &visit_chain2);
        add_visit_to_remapper(&mut remapper, &visit_last);
        add_visit_to_remapper(&mut remapper, &visit_first);
        remapper.remap_ids();
    }

    let visits = &backend.visits;
    assert_eq!(visits.len(), 5);
    assert_eq!(visits[0].visit_id, visit_first.visit_id);
    assert_eq!(visits[1].visit_id, visit_chain0.visit_id);
    assert_eq!(visits[1].referring_visit, 0);
    assert_eq!(visits[1].opener_visit, visit_first.visit_id);
    assert_eq!(visits[2].visit_id, visit_chain1.visit_id);
    assert_eq!(visits[2].referring_visit, visit_chain0.visit_id);
    assert_eq!(visits[2].opener_visit, 0);
    assert_eq!(visits[3].visit_id, visit_chain2.visit_id);
    assert_eq!(visits[3].referring_visit, visit_chain1.visit_id);
    assert_eq!(visits[3].opener_visit, 0);
    assert_eq!(visits[4].visit_id, visit_last.visit_id);
    assert_eq!(visits[4].referring_visit, 0);
    assert_eq!(visits[4].opener_visit, visit_chain2.visit_id);
}

#[test]
fn does_not_remap_across_originators() {
    let mut backend = FakeBackend::default();
    // One existing visit from "originator".
    let existing_visit0 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        101,
        0,
        0,
        default_transition(),
    );
    // Three newly added visits: one from "originator"...
    let added_visit0 = add_visit_to_backend(
        &mut backend,
        ORIGINATOR_CACHE_GUID,
        102,
        0,
        0,
        default_transition(),
    );
    // ...and two from a different originator, whose referrer and opener IDs
    // happen to match the previous visits.
    let added_visit1 = add_visit_to_backend(
        &mut backend,
        "different",
        103,
        existing_visit0.originator_visit_id,
        0,
        default_transition(),
    );
    let added_visit2 = add_visit_to_backend(
        &mut backend,
        "different",
        104,
        0,
        added_visit0.originator_visit_id,
        default_transition(),
    );

    {
        let mut remapper = VisitIDRemapper::new(&mut backend);
        add_visit_to_remapper(&mut remapper, &added_visit0);
        add_visit_to_remapper(&mut remapper, &added_visit1);
        add_visit_to_remapper(&mut remapper, &added_visit2);
        remapper.remap_ids();
    }

    // The referrer IDs were not remapped, because the originator differs.
    let visits = &backend.visits;
    assert_eq!(visits.len(), 4);
    for visit in visits {
        assert_eq!(visit.referring_visit, 0);
        assert_eq!(visit.opener_visit, 0);
    }
}
