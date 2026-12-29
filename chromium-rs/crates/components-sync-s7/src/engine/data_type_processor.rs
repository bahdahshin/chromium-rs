// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/data_type_processor.h`: the interface of a data type
//! processor.
//!
//! The commit and update types of the C++ come from headers that no crate
//! ports (`commit_queue.h`, and the request and response data headers). They
//! are associated types here, so that an implementation supplies them.

use chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective;
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_Invalidation,
};

use crate::engine::commit_and_get_updates_types::SyncCommitError;

/// `DataTypeProcessor`: the methods that the sync engine calls on a processor.
pub trait DataTypeProcessor {
    /// `CommitQueue`: the channel to the sync engine.
    type CommitQueue;
    /// `CommitRequestDataList`.
    type CommitRequestDataList;
    /// `CommitResponseDataList`.
    type CommitResponseDataList;
    /// `FailedCommitResponseDataList`.
    type FailedCommitResponseDataList;
    /// `UpdateResponseDataList`.
    type UpdateResponseDataList;

    /// Connects this processor to the sync engine via `commit_queue`. Once
    /// called, the processor sends any pending and future commits via this
    /// channel. It can be called again only after a disconnect.
    fn connect_sync(&mut self, commit_queue: Box<Self::CommitQueue>);

    /// Disconnects this processor from the sync engine. Change metadata is
    /// still processed and persisted, but no commits are made until sync is
    /// connected again.
    fn disconnect_sync(&mut self);

    /// Called by the sync engine to request local entities to commit.
    /// `max_entries` and `max_target_specifics_bytes` are strictly positive.
    /// The processor calls `callback` with at most `max_entries` entities, and
    /// with at least one when committable changes exist. The second argument
    /// is true iff committable entities were left behind.
    fn get_local_changes(
        &mut self,
        max_entries: usize,
        max_target_specifics_bytes: usize,
        callback: Box<dyn FnOnce(Self::CommitRequestDataList, bool)>,
    );

    /// Informs this object that some of its commit requests have been serviced,
    /// successfully or not.
    fn on_commit_completed(
        &mut self,
        type_state: &DataTypeState,
        committed_response_list: &Self::CommitResponseDataList,
        error_response_list: &Self::FailedCommitResponseDataList,
    );

    /// Informs this object that a commit attempt failed, for example because of
    /// network or server issues.
    fn on_commit_failed(&mut self, commit_error: SyncCommitError);

    /// Informs this object that there are incoming updates to handle.
    fn on_update_received(
        &mut self,
        type_state: &DataTypeState,
        updates: Self::UpdateResponseDataList,
        gc_directive: Option<GarbageCollectionDirective>,
    );

    /// Informs this object that it should store these invalidations, replacing
    /// any previously stored ones.
    fn store_pending_invalidations(
        &mut self,
        invalidations_to_store: Vec<DataTypeState_Invalidation>,
    );
}
