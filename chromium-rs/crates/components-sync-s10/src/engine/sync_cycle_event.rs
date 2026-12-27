// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/sync_cycle_event.h` and `.cc`.

use components_sync_s7::engine::cycle::sync_cycle_snapshot::SyncCycleSnapshot;

/// `SyncCycleEvent::EventCause`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventCause {
    /// Sent on entry of Syncer state machine.
    SyncCycleBegin,
    /// Sent any time progress is made during a sync cycle.
    StatusChanged,
    /// We have reached the SYNCER_END state in the main sync loop.
    SyncCycleEnded,
}

/// `SyncCycleEvent`.
#[derive(Clone, Debug)]
pub struct SyncCycleEvent {
    pub what_happened: EventCause,
    /// The last cycle used for syncing.
    pub snapshot: SyncCycleSnapshot,
}

impl SyncCycleEvent {
    /// `SyncCycleEvent(EventCause cause)`: the snapshot starts empty.
    pub fn new(cause: EventCause) -> Self {
        Self {
            what_happened: cause,
            snapshot: SyncCycleSnapshot::default(),
        }
    }
}
