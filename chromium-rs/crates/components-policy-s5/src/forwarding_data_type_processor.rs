// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/forwarding_data_type_processor.{h,cc}`.
//!
//! Forwards every call of the sync engine to another processor, which the
//! caller keeps alive for the lifetime `'a`.

use chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective;
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_Invalidation,
};
use components_sync_s7::engine::commit_and_get_updates_types::SyncCommitError;
use components_sync_s7::engine::data_type_processor::DataTypeProcessor;

/// `ForwardingDataTypeProcessor`.
pub struct ForwardingDataTypeProcessor<'a, P: DataTypeProcessor> {
    processor: &'a mut P,
}

impl<'a, P: DataTypeProcessor> ForwardingDataTypeProcessor<'a, P> {
    /// Creates a forwarder to `processor`, which must outlive this object.
    pub fn new(processor: &'a mut P) -> Self {
        Self { processor }
    }
}

impl<P: DataTypeProcessor> DataTypeProcessor for ForwardingDataTypeProcessor<'_, P> {
    type CommitQueue = P::CommitQueue;
    type CommitRequestDataList = P::CommitRequestDataList;
    type CommitResponseDataList = P::CommitResponseDataList;
    type FailedCommitResponseDataList = P::FailedCommitResponseDataList;
    type UpdateResponseDataList = P::UpdateResponseDataList;

    fn connect_sync(&mut self, commit_queue: Box<P::CommitQueue>) {
        self.processor.connect_sync(commit_queue);
    }

    fn disconnect_sync(&mut self) {
        self.processor.disconnect_sync();
    }

    fn get_local_changes(
        &mut self,
        max_entries: usize,
        max_target_specifics_bytes: usize,
        callback: Box<dyn FnOnce(P::CommitRequestDataList, bool)>,
    ) {
        self.processor
            .get_local_changes(max_entries, max_target_specifics_bytes, callback);
    }

    fn on_commit_completed(
        &mut self,
        type_state: &DataTypeState,
        committed_response_list: &P::CommitResponseDataList,
        error_response_list: &P::FailedCommitResponseDataList,
    ) {
        self.processor.on_commit_completed(
            type_state,
            committed_response_list,
            error_response_list,
        );
    }

    fn on_commit_failed(&mut self, commit_error: SyncCommitError) {
        self.processor.on_commit_failed(commit_error);
    }

    fn on_update_received(
        &mut self,
        type_state: &DataTypeState,
        updates: P::UpdateResponseDataList,
        gc_directive: Option<GarbageCollectionDirective>,
    ) {
        self.processor
            .on_update_received(type_state, updates, gc_directive);
    }

    fn store_pending_invalidations(
        &mut self,
        invalidations_to_store: Vec<DataTypeState_Invalidation>,
    ) {
        self.processor
            .store_pending_invalidations(invalidations_to_store);
    }
}
