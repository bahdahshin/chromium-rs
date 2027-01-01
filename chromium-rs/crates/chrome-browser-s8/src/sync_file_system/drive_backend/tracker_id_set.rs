// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/drive_backend/tracker_id_set.{h,cc}`.

use std::collections::BTreeSet;

/// The parts of `FileTracker` (from `metadata_database.proto`, which no crate
/// has) that `TrackerIDSet::Insert` reads.
pub trait FileTrackerInfo {
    /// `FileTracker::active()`.
    fn active(&self) -> bool;
    /// `FileTracker::tracker_id()`.
    fn tracker_id(&self) -> i64;
}

/// `TrackerIDSet::RawTrackerIDSet`.
pub type RawTrackerIDSet = BTreeSet<i64>;

/// `drive_backend::TrackerIDSet`: a set of tracker IDs with at most one active
/// tracker. The active tracker is 0 when there is none, as in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackerIDSet {
    active_tracker: i64,
    tracker_ids: RawTrackerIDSet,
}

impl TrackerIDSet {
    /// `TrackerIDSet()`: an empty set with no active tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// `has_active()`.
    pub fn has_active(&self) -> bool {
        self.active_tracker != 0
    }

    /// `Insert(const FileTracker&)`.
    ///
    /// # Panics
    ///
    /// Panics when the tracker ID is 0 or when a different tracker is already
    /// active, as `CHECK` does.
    pub fn insert<T: FileTrackerInfo + ?Sized>(&mut self, tracker: &T) {
        if tracker.active() {
            self.insert_active_tracker(tracker.tracker_id());
        } else {
            self.insert_inactive_tracker(tracker.tracker_id());
        }
    }

    /// `InsertActiveTracker(int64_t)`.
    ///
    /// # Panics
    ///
    /// Panics when the ID is 0 or another tracker is already active.
    pub fn insert_active_tracker(&mut self, tracker_id: i64) {
        assert!(tracker_id != 0, "CHECK(tracker_id)");
        assert!(self.active_tracker == 0, "CHECK(!active_tracker_)");
        self.active_tracker = tracker_id;
        self.tracker_ids.insert(tracker_id);
    }

    /// `InsertInactiveTracker(int64_t)`.
    ///
    /// # Panics
    ///
    /// Panics when the ID is 0 or is the active tracker.
    pub fn insert_inactive_tracker(&mut self, tracker_id: i64) {
        assert!(tracker_id != 0, "CHECK(tracker_id)");
        assert!(
            self.active_tracker != tracker_id,
            "CHECK_NE(active_tracker_, tracker_id)"
        );
        self.tracker_ids.insert(tracker_id);
    }

    /// `Erase(int64_t)`.
    ///
    /// # Panics
    ///
    /// Panics when the ID is not in the set.
    pub fn erase(&mut self, tracker_id: i64) {
        assert!(self.tracker_ids.contains(&tracker_id), "CHECK(contains)");
        if self.active_tracker == tracker_id {
            self.active_tracker = 0;
        }
        self.tracker_ids.remove(&tracker_id);
    }

    /// `Activate(int64_t)`.
    ///
    /// # Panics
    ///
    /// Panics when another tracker is already active or the ID is not in the set.
    pub fn activate(&mut self, tracker_id: i64) {
        assert!(self.active_tracker == 0, "CHECK(!active_tracker_)");
        assert!(self.tracker_ids.contains(&tracker_id), "CHECK(contains)");
        self.active_tracker = tracker_id;
    }

    /// `Deactivate(int64_t)`.
    ///
    /// # Panics
    ///
    /// Panics when the ID is not the active tracker or not in the set.
    pub fn deactivate(&mut self, tracker_id: i64) {
        assert!(
            self.active_tracker == tracker_id,
            "CHECK_EQ(active_tracker_, tracker_id)"
        );
        assert!(self.tracker_ids.contains(&tracker_id), "CHECK(contains)");
        self.active_tracker = 0;
    }

    /// `active_tracker()`. Zero when there is none.
    pub fn active_tracker(&self) -> i64 {
        self.active_tracker
    }

    /// `tracker_set()`.
    pub fn tracker_set(&self) -> &RawTrackerIDSet {
        &self.tracker_ids
    }

    /// `begin()` and `end()`, as an iterator in ascending order.
    pub fn iter(&self) -> std::collections::btree_set::Iter<'_, i64> {
        self.tracker_ids.iter()
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.tracker_ids.is_empty()
    }

    /// `size()`.
    pub fn len(&self) -> usize {
        self.tracker_ids.len()
    }
}

impl<'a> IntoIterator for &'a TrackerIDSet {
    type Item = &'a i64;
    type IntoIter = std::collections::btree_set::Iter<'a, i64>;

    fn into_iter(self) -> Self::IntoIter {
        self.tracker_ids.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    struct Tracker {
        id: i64,
        active: bool,
    }

    impl FileTrackerInfo for Tracker {
        fn active(&self) -> bool {
            self.active
        }
        fn tracker_id(&self) -> i64 {
            self.id
        }
    }

    #[test]
    fn new_set_is_empty_with_no_active_tracker() {
        let set = TrackerIDSet::new();
        assert!(set.is_empty());
        assert_eq!(set.len(), 0);
        assert!(!set.has_active());
        assert_eq!(set.active_tracker(), 0);
    }

    #[test]
    fn insert_uses_the_tracker_state() {
        let mut set = TrackerIDSet::new();
        set.insert(&Tracker {
            id: 3,
            active: true,
        });
        set.insert(&Tracker {
            id: 5,
            active: false,
        });
        assert!(set.has_active());
        assert_eq!(set.active_tracker(), 3);
        assert_eq!(set.len(), 2);
        let ids: Vec<i64> = set.iter().copied().collect();
        assert_eq!(ids, vec![3, 5]);
        let mut count = 0;
        for id in &set {
            count += *id;
        }
        assert_eq!(count, 8);
    }

    #[test]
    fn erase_clears_the_active_tracker() {
        let mut set = TrackerIDSet::new();
        set.insert_active_tracker(7);
        set.insert_inactive_tracker(9);
        set.erase(7);
        assert!(!set.has_active());
        assert_eq!(set.active_tracker(), 0);
        assert_eq!(
            set.tracker_set().iter().copied().collect::<Vec<_>>(),
            vec![9]
        );
    }

    #[test]
    fn activate_and_deactivate() {
        let mut set = TrackerIDSet::new();
        set.insert_inactive_tracker(4);
        set.activate(4);
        assert_eq!(set.active_tracker(), 4);
        set.deactivate(4);
        assert_eq!(set.active_tracker(), 0);
        assert!(!set.has_active());
    }

    #[test]
    #[should_panic]
    fn zero_id_is_rejected() {
        TrackerIDSet::new().insert_active_tracker(0);
    }

    #[test]
    #[should_panic]
    fn second_active_tracker_is_rejected() {
        let mut set = TrackerIDSet::new();
        set.insert_active_tracker(1);
        set.insert_active_tracker(2);
    }

    #[test]
    #[should_panic]
    fn inactive_insert_of_the_active_tracker_is_rejected() {
        let mut set = TrackerIDSet::new();
        set.insert_active_tracker(1);
        set.insert_inactive_tracker(1);
    }

    #[test]
    #[should_panic]
    fn erase_of_a_missing_tracker_is_rejected() {
        TrackerIDSet::new().erase(1);
    }

    #[test]
    #[should_panic]
    fn deactivate_of_an_inactive_tracker_is_rejected() {
        let mut set = TrackerIDSet::new();
        set.insert_inactive_tracker(2);
        set.deactivate(2);
    }
}
