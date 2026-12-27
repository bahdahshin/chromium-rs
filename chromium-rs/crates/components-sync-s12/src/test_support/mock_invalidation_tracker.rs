// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/test/mock_invalidation_tracker.h` and `.cc`, and
//! `components/sync/test/trackable_mock_invalidation.h` and `.cc`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use components_sync_s1::base::sync_invalidation::SyncInvalidation;

use super::MockInvalidation;

#[derive(Debug, Default)]
struct TrackerState {
    next_id: i32,
    dropped: BTreeSet<i32>,
    acknowledged: BTreeSet<i32>,
}

/// `MockInvalidationTracker`: issues invalidations with tracking IDs, and
/// records which of them were acknowledged or dropped.
///
/// The state is shared, so that the invalidations can report back to the
/// tracker that the test holds.
#[derive(Clone, Debug, Default)]
pub struct MockInvalidationTracker {
    state: Rc<RefCell<TrackerState>>,
}

impl MockInvalidationTracker {
    /// `IssueUnknownVersionInvalidation()`.
    pub fn issue_unknown_version_invalidation(&self) -> Box<TrackableMockInvalidation> {
        let tracking_id = self.next_tracking_id();
        TrackableMockInvalidation::new(
            *MockInvalidation::build_unknown_version(),
            self.clone(),
            tracking_id,
        )
    }

    /// `IssueInvalidation(version, payload)`.
    pub fn issue_invalidation(
        &self,
        version: i64,
        payload: &str,
    ) -> Box<TrackableMockInvalidation> {
        let tracking_id = self.next_tracking_id();
        TrackableMockInvalidation::new(
            *MockInvalidation::build(version, payload),
            self.clone(),
            tracking_id,
        )
    }

    fn next_tracking_id(&self) -> i32 {
        let mut state = self.state.borrow_mut();
        let tracking_id = state.next_id;
        state.next_id += 1;
        tracking_id
    }

    /// `Acknowledge(invalidation_id)`.
    pub fn acknowledge(&self, invalidation_id: i32) {
        self.state.borrow_mut().acknowledged.insert(invalidation_id);
    }

    /// `Drop(invalidation_id)`.
    pub fn drop_invalidation(&self, invalidation_id: i32) {
        self.state.borrow_mut().dropped.insert(invalidation_id);
    }

    /// `IsUnacked(invalidation_id)`: neither acknowledged nor dropped.
    pub fn is_unacked(&self, invalidation_id: i32) -> bool {
        !self.is_acknowledged(invalidation_id) && !self.is_dropped(invalidation_id)
    }

    /// `IsAcknowledged(invalidation_id)`.
    pub fn is_acknowledged(&self, invalidation_id: i32) -> bool {
        self.state.borrow().acknowledged.contains(&invalidation_id)
    }

    /// `IsDropped(invalidation_id)`.
    pub fn is_dropped(&self, invalidation_id: i32) -> bool {
        self.state.borrow().dropped.contains(&invalidation_id)
    }

    /// `AllInvalidationsAccountedFor()`: every issued invalidation is either
    /// acknowledged or dropped.
    pub fn all_invalidations_accounted_for(&self) -> bool {
        let next_id = self.state.borrow().next_id;
        (0..next_id).all(|id| !self.is_unacked(id))
    }
}

/// `TrackableMockInvalidation`: a mock invalidation that reports its
/// acknowledgement and drop to its tracker.
#[derive(Debug)]
pub struct TrackableMockInvalidation {
    invalidation: MockInvalidation,
    tracker: MockInvalidationTracker,
    tracking_id: i32,
}

impl TrackableMockInvalidation {
    fn new(
        invalidation: MockInvalidation,
        tracker: MockInvalidationTracker,
        tracking_id: i32,
    ) -> Box<Self> {
        Box::new(TrackableMockInvalidation {
            invalidation,
            tracker,
            tracking_id,
        })
    }

    /// `GetTrackingId()`.
    pub fn tracking_id(&self) -> i32 {
        self.tracking_id
    }
}

impl SyncInvalidation for TrackableMockInvalidation {
    fn is_unknown_version(&self) -> bool {
        self.invalidation.is_unknown_version()
    }

    fn payload(&self) -> &[u8] {
        self.invalidation.payload()
    }

    fn version(&self) -> i64 {
        self.invalidation.version()
    }

    fn acknowledge(&mut self) {
        self.tracker.acknowledge(self.tracking_id);
    }

    fn drop_invalidation(&mut self) {
        self.tracker.drop_invalidation(self.tracking_id);
    }
}
