// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `GetLocalChangesRequestTest` cases of
//! `components/sync/engine/data_type_worker_unittest.cc`.

use std::sync::Arc;
use std::thread;

use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s7::engine::commit_and_get_updates_types::CommitRequestData;

use super::GetLocalChangesRequest;
use super::*;
use crate::test_support::{
    make_initial_data_type_state, test_histograms, MockNudgeHandler, NoKeysCryptographer,
    UnusedPrimitives,
};

#[test]
fn get_local_changes_request_cancelation_signaled_before_request() {
    let cancelation_signal = Arc::new(CancelationSignal::new());
    cancelation_signal.signal();
    let request = Arc::new(GetLocalChangesRequest::new());
    request.wait_for_response_or_cancelation(&cancelation_signal);
    assert!(cancelation_signal.is_signalled());
}

#[test]
fn get_local_changes_request_cancelation_signaled_after_request() {
    let cancelation_signal = Arc::new(CancelationSignal::new());
    let request = Arc::new(GetLocalChangesRequest::new());
    let waiting_request = Arc::clone(&request);
    let waiting_signal = Arc::clone(&cancelation_signal);
    let waiter = thread::spawn(move || {
        waiting_request.wait_for_response_or_cancelation(&waiting_signal);
    });
    // The waiting call returns once the signal is sent, whether or not it had
    // already registered as an observer.
    cancelation_signal.signal();
    waiter.join().expect("the waiting thread must not panic");
    assert!(cancelation_signal.is_signalled());
    assert!(request.extract_response().is_empty());
}

#[test]
fn get_local_changes_request_successful_request() {
    let hash1 = b"SomeHash".to_vec();
    let cancelation_signal = Arc::new(CancelationSignal::new());
    let request = Arc::new(GetLocalChangesRequest::new());
    let waiting_request = Arc::clone(&request);
    let waiting_signal = Arc::clone(&cancelation_signal);
    let waiter = thread::spawn(move || {
        waiting_request.wait_for_response_or_cancelation(&waiting_signal);
    });

    let response = vec![Box::new(CommitRequestData {
        specifics_hash: hash1.clone(),
        ..Default::default()
    })];
    request.set_response(response, /*has_more_local_changes=*/ true);
    waiter.join().expect("the waiting thread must not panic");

    let response = request.extract_response();
    assert_eq!(1, response.len());
    assert_eq!(hash1, response[0].specifics_hash);
    assert!(request.has_more_local_changes());
    assert!(!cancelation_signal.is_signalled());
}

/// A processor that nudges for a commit while it is connected. The worker is
/// borrowed during `connect_sync`, so the nudge is delivered when the call
/// returns.
#[derive(Debug, Default)]
struct NudgingProcessor;

impl DataTypeProcessor for NudgingProcessor {
    type CommitQueue = CommitQueueProxy;
    type CommitRequestDataList = CommitRequestDataList;
    type CommitResponseDataList = CommitResponseDataList;
    type FailedCommitResponseDataList = FailedCommitResponseDataList;
    type UpdateResponseDataList = UpdateResponseDataList;

    fn connect_sync(&mut self, mut commit_queue: Box<CommitQueueProxy>) {
        commit_queue.nudge_for_commit();
    }

    fn disconnect_sync(&mut self) {}

    fn get_local_changes(
        &mut self,
        _max_entries: usize,
        _max_target_specifics_bytes: usize,
        callback: Box<dyn FnOnce(CommitRequestDataList, bool)>,
    ) {
        callback(CommitRequestDataList::new(), false);
    }

    fn on_commit_completed(
        &mut self,
        _type_state: &DataTypeState,
        _committed_response_list: &CommitResponseDataList,
        _error_response_list: &FailedCommitResponseDataList,
    ) {
    }

    fn on_commit_failed(&mut self, _commit_error: SyncCommitError) {}

    fn on_update_received(
        &mut self,
        _type_state: &DataTypeState,
        _updates: UpdateResponseDataList,
        _gc_directive: Option<GarbageCollectionDirective>,
    ) {
    }

    fn store_pending_invalidations(
        &mut self,
        _invalidations_to_store: Vec<DataTypeState_Invalidation>,
    ) {
    }
}

#[test]
fn nudge_posted_during_connect_sync_is_delivered() {
    let nudge_handler = Rc::new(RefCell::new(MockNudgeHandler::default()));
    let (histograms, clock) = test_histograms();
    let mut state = make_initial_data_type_state(DataType::Themes);
    state.initial_sync_state = Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE);
    let worker = DataTypeWorker::new(
        DataType::Themes,
        &state,
        Rc::new(NoKeysCryptographer),
        Rc::new(UnusedPrimitives),
        false,
        PassphraseType::ImplicitPassphrase,
        Rc::clone(&nudge_handler) as Rc<RefCell<dyn NudgeHandler>>,
        Arc::new(CancelationSignal::new()),
        histograms,
        clock,
    );
    worker.borrow_mut().connect_sync(Box::new(NudgingProcessor));
    assert_eq!(nudge_handler.borrow().num_commit_nudges, 1);
}
