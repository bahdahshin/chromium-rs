// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/data_type_processor_proxy.{h,cc}`.
//!
//! The proxy forwards every call of the sync engine to a processor on the
//! task queue of the processor's thread. The processor is held weakly: a call
//! for a processor that has been dropped does nothing, except that
//! `get_local_changes` answers its callback with no changes, so that the sync
//! engine is not blocked.
//!
//! The C++ `WeakPtr` is `Weak<RefCell<P>>` here, and the `SequencedTaskRunner`
//! is a [`TaskQueue`]. Every posted call borrows the processor mutably. A
//! callback that the processor runs synchronously must not call back into the
//! same processor, or the borrow panics.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective;
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_Invalidation,
};
use components_sync_s7::engine::commit_and_get_updates_types::SyncCommitError;
use components_sync_s7::engine::data_type_processor::DataTypeProcessor;

/// `DataTypeProcessorProxy`: a `DataTypeProcessor` that posts every call to
/// `task_runner` and runs it on `processor`.
pub struct DataTypeProcessorProxy<P: DataTypeProcessor> {
    processor: Weak<RefCell<P>>,
    task_runner: Rc<TaskQueue>,
}

impl<P: DataTypeProcessor> DataTypeProcessorProxy<P> {
    /// Creates a proxy for `processor`, which runs on `task_runner`.
    pub fn new(processor: Weak<RefCell<P>>, task_runner: Rc<TaskQueue>) -> Self {
        Self {
            processor,
            task_runner,
        }
    }
}

/// `ForwardGetLocalChangesCall`: runs `GetLocalChanges` on the processor if it
/// still exists, else answers with no changes and `has_more_local_changes`
/// false.
fn forward_get_local_changes<P>(
    processor: &Weak<RefCell<P>>,
    max_entries: usize,
    max_target_specifics_bytes: usize,
    callback: Box<dyn FnOnce(P::CommitRequestDataList, bool)>,
) where
    P: DataTypeProcessor,
    P::CommitRequestDataList: Default,
{
    match processor.upgrade() {
        Some(processor) => processor.borrow_mut().get_local_changes(
            max_entries,
            max_target_specifics_bytes,
            callback,
        ),
        // If the processor is not valid anymore, call the callback to unblock
        // the sync thread.
        None => callback(P::CommitRequestDataList::default(), false),
    }
}

impl<P> DataTypeProcessor for DataTypeProcessorProxy<P>
where
    P: DataTypeProcessor + 'static,
    P::CommitQueue: 'static,
    P::CommitRequestDataList: Default + 'static,
    P::CommitResponseDataList: Clone + 'static,
    P::FailedCommitResponseDataList: Clone + 'static,
    P::UpdateResponseDataList: 'static,
{
    type CommitQueue = P::CommitQueue;
    type CommitRequestDataList = P::CommitRequestDataList;
    type CommitResponseDataList = P::CommitResponseDataList;
    type FailedCommitResponseDataList = P::FailedCommitResponseDataList;
    type UpdateResponseDataList = P::UpdateResponseDataList;

    fn connect_sync(&mut self, commit_queue: Box<P::CommitQueue>) {
        let processor = self.processor.clone();
        self.task_runner.post(move || {
            if let Some(processor) = processor.upgrade() {
                processor.borrow_mut().connect_sync(commit_queue);
            }
        });
    }

    fn disconnect_sync(&mut self) {
        let processor = self.processor.clone();
        self.task_runner.post(move || {
            if let Some(processor) = processor.upgrade() {
                processor.borrow_mut().disconnect_sync();
            }
        });
    }

    fn get_local_changes(
        &mut self,
        max_entries: usize,
        max_target_specifics_bytes: usize,
        callback: Box<dyn FnOnce(P::CommitRequestDataList, bool)>,
    ) {
        let processor = self.processor.clone();
        self.task_runner.post(move || {
            forward_get_local_changes(
                &processor,
                max_entries,
                max_target_specifics_bytes,
                callback,
            );
        });
    }

    fn on_commit_completed(
        &mut self,
        type_state: &DataTypeState,
        committed_response_list: &P::CommitResponseDataList,
        error_response_list: &P::FailedCommitResponseDataList,
    ) {
        let processor = self.processor.clone();
        let type_state = type_state.clone();
        let committed_response_list = committed_response_list.clone();
        let error_response_list = error_response_list.clone();
        self.task_runner.post(move || {
            if let Some(processor) = processor.upgrade() {
                processor.borrow_mut().on_commit_completed(
                    &type_state,
                    &committed_response_list,
                    &error_response_list,
                );
            }
        });
    }

    fn on_commit_failed(&mut self, commit_error: SyncCommitError) {
        let processor = self.processor.clone();
        self.task_runner.post(move || {
            if let Some(processor) = processor.upgrade() {
                processor.borrow_mut().on_commit_failed(commit_error);
            }
        });
    }

    fn on_update_received(
        &mut self,
        type_state: &DataTypeState,
        updates: P::UpdateResponseDataList,
        gc_directive: Option<GarbageCollectionDirective>,
    ) {
        let processor = self.processor.clone();
        let type_state = type_state.clone();
        self.task_runner.post(move || {
            if let Some(processor) = processor.upgrade() {
                processor
                    .borrow_mut()
                    .on_update_received(&type_state, updates, gc_directive);
            }
        });
    }

    fn store_pending_invalidations(
        &mut self,
        invalidations_to_store: Vec<DataTypeState_Invalidation>,
    ) {
        let processor = self.processor.clone();
        self.task_runner.post(move || {
            if let Some(processor) = processor.upgrade() {
                processor
                    .borrow_mut()
                    .store_pending_invalidations(invalidations_to_store);
            }
        });
    }
}
