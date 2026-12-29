// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/sync/visit_id_remapper.{h,cc}`.
//!
//! The visits that sync adds carry the IDs that their originator gave them.
//! The remapper finds the local visits that those IDs refer to, and writes the
//! local referrer and opener IDs to the history backend.

use std::collections::BTreeMap;

use components_history_s1::url_row::VisitId;
use components_history_s2::history_types::VisitRow;

use crate::history_backend_for_sync::HistoryBackendForSync;

/// `VisitIDRemapper::VisitInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VisitInfo {
    local_visit_id: VisitId,
    originator_referring_visit_id: VisitId,
    originator_opener_visit_id: VisitId,
}

/// `history::VisitIDRemapper`. The history backend must outlive the remapper.
pub struct VisitIDRemapper<'a, B: HistoryBackendForSync + ?Sized> {
    history_backend: &'a mut B,
    /// All of the visits with to-be-remapped IDs, indexed by originator cache
    /// guid, and paired with their originator visit ID.
    visits: BTreeMap<String, Vec<(VisitId, VisitInfo)>>,
}

impl<'a, B: HistoryBackendForSync + ?Sized> VisitIDRemapper<'a, B> {
    /// `VisitIDRemapper(history_backend)`.
    pub fn new(history_backend: &'a mut B) -> Self {
        Self {
            history_backend,
            visits: BTreeMap::new(),
        }
    }

    /// `RegisterVisit`: registers a visit for remapping. A visit whose
    /// originator visit ID is 0 is not registered, because the client that
    /// sent it did not fill in that ID, so it cannot be remapped.
    ///
    /// # Panics
    ///
    /// Panics if `local_visit_id` is 0 or `originator_cache_guid` is empty.
    /// These are `DCHECK`s of the C++.
    pub fn register_visit(
        &mut self,
        local_visit_id: VisitId,
        originator_cache_guid: &str,
        originator_visit_id: VisitId,
        originator_referring_visit_id: VisitId,
        originator_opener_visit_id: VisitId,
    ) {
        debug_assert_ne!(local_visit_id, 0);
        debug_assert!(!originator_cache_guid.is_empty());

        // An old client does not populate `originator_visit_id`. Then the
        // referring and opener IDs are empty too, and nothing can be remapped.
        if originator_visit_id == 0 {
            return;
        }
        self.visits
            .entry(originator_cache_guid.to_string())
            .or_default()
            .push((
                originator_visit_id,
                VisitInfo {
                    local_visit_id,
                    originator_referring_visit_id,
                    originator_opener_visit_id,
                },
            ));
    }

    /// `RemapIDs`: remaps all the visits registered so far, and writes the
    /// results into the history backend. Afterwards nothing is registered.
    pub fn remap_ids(&mut self) {
        let visits = std::mem::take(&mut self.visits);
        // For each originator:
        for (originator_cache_guid, originator_visit_ids_and_visits) in visits {
            // Build a lookup table of this originator's visits, indexed by
            // originator visit ID. As `base::flat_map` does, the entries are
            // sorted by key (stably), and of equal keys the first one is kept.
            let visits_by_originator_id = flat_map_from_entries(originator_visit_ids_and_visits);

            // For each visit from this originator:
            for visit in visits_by_originator_id.values() {
                // Find the local referrer and opener IDs, if any.
                let local_referrer_id = self.find_local_visit_id(
                    &originator_cache_guid,
                    &visits_by_originator_id,
                    visit.originator_referring_visit_id,
                );
                let local_opener_id = self.find_local_visit_id(
                    &originator_cache_guid,
                    &visits_by_originator_id,
                    visit.originator_opener_visit_id,
                );

                // If either of the local IDs was found, write them to the DB.
                if local_referrer_id != 0 || local_opener_id != 0 {
                    self.history_backend.update_visit_referrer_opener_ids(
                        visit.local_visit_id,
                        local_referrer_id,
                        local_opener_id,
                    );
                }
                // Note: the remapping might also need to be done the other way
                // round, when an existing visit's originator referring or
                // opener visit links to the visit just added. That case is
                // rare, so it is not handled here (see the History.ForeignVisits
                // histograms of the C++).
            }
        }
    }

    /// `FindLocalVisitID`: the local ID of the visit that `originator_visit_id`
    /// names, or 0. The registered visits are searched first, then the
    /// history database.
    fn find_local_visit_id(
        &mut self,
        originator_cache_guid: &str,
        visits_by_originator_id: &BTreeMap<VisitId, VisitInfo>,
        originator_visit_id: VisitId,
    ) -> VisitId {
        if originator_visit_id == 0 {
            return 0;
        }

        // Try to find the matching visit in the in-memory cache.
        if let Some(visit) = visits_by_originator_id.get(&originator_visit_id) {
            // Found it.
            return visit.local_visit_id;
        }

        // Not in the cache: try the database instead.
        let mut row = VisitRow::default();
        if self.history_backend.get_foreign_visit(
            originator_cache_guid,
            originator_visit_id,
            &mut row,
        ) {
            return row.visit_id;
        }

        // Not in the database either.
        0
    }
}

/// `base::flat_map(std::move(vector))`: sorts the entries by key, keeping the
/// order of equal keys, and keeps only the first entry of each key.
fn flat_map_from_entries(entries: Vec<(VisitId, VisitInfo)>) -> BTreeMap<VisitId, VisitInfo> {
    let mut map = BTreeMap::new();
    let mut entries = entries;
    entries.sort_by_key(|(key, _)| *key);
    for (key, value) in entries {
        map.entry(key).or_insert(value);
    }
    map
}

#[cfg(test)]
mod tests;
