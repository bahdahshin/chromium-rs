// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/test/mock_data_type_processor.cc`.
//!
//! The processor records what the worker sends it. The worker owns the
//! processor, so the test keeps a [`MockDataTypeProcessor`] handle, which
//! shares the state with the processor in the worker.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics_Type;
use chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective;
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_Invalidation,
};
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::wire::Message;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s5::entity_data::EntityData;
use components_sync_s7::base::unique_position::UniquePosition;
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitRequestData, CommitRequestDataList, CommitResponseData, CommitResponseDataList,
    FailedCommitResponseDataList, SyncCommitError, UpdateResponseData, UpdateResponseDataList,
    UNCOMMITTED_VERSION,
};
use components_sync_s7::engine::data_type_processor::DataTypeProcessor;
use third_party_api::Decompressor;

use crate::data_type_worker::CommitQueueProxy;

/// A decompressor that accepts no input. The positions of the tests are not
/// compressed.
struct NoDecompressor;

impl Decompressor for NoDecompressor {
    fn decompress(&self, _data: &[u8], _max_size: usize) -> Option<Vec<u8>> {
        None
    }
}

#[derive(Default)]
struct MockProcessorState {
    commit_request: CommitRequestDataList,
    received_commit_responses: Vec<CommitResponseDataList>,
    type_states_received_on_commit: Vec<DataTypeState>,
    received_update_responses: Vec<UpdateResponseDataList>,
    type_states_received_on_update: Vec<DataTypeState>,
    received_gc_directives: Vec<GarbageCollectionDirective>,
    commit_failures_count: usize,
    /// The latest commit response of each tag hash.
    commit_response_items: HashMap<ClientTagHash, CommitResponseData>,
    /// The latest update response of each tag hash, as (list index, item index).
    update_response_items: HashMap<ClientTagHash, (usize, usize)>,
    sequence_numbers: HashMap<ClientTagHash, i64>,
    base_versions: HashMap<ClientTagHash, i64>,
    assigned_ids: HashMap<ClientTagHash, String>,
    /// Tag hashes that were deleted with `DeleteRequest` and are not yet
    /// committed.
    pending_deleted_hashes: HashSet<ClientTagHash>,
    disconnect_count: usize,
    store_invalidations_call_count: usize,
    /// The number of random IDs generated so far. The C++ uses random UUIDs.
    generated_ids: usize,
}

/// The handle of a [`MockDataTypeProcessor`]. The clones share one state.
#[derive(Clone)]
pub struct MockDataTypeProcessor {
    state: Rc<RefCell<MockProcessorState>>,
}

impl Default for MockDataTypeProcessor {
    fn default() -> Self {
        Self::new()
    }
}

/// The processor that the worker owns. It forwards to the shared state.
pub struct MockProcessorForWorker {
    state: Rc<RefCell<MockProcessorState>>,
}

impl MockDataTypeProcessor {
    /// `MockDataTypeProcessor::MockDataTypeProcessor`. The calls of the worker
    /// run at once: the C++ mock's deferred mode is not ported.
    pub fn new() -> Self {
        MockDataTypeProcessor {
            state: Rc::new(RefCell::new(MockProcessorState::default())),
        }
    }

    /// The processor to give to the worker. It shares the state of this handle.
    pub fn processor_for_worker(&self) -> Box<MockProcessorForWorker> {
        Box::new(MockProcessorForWorker {
            state: Rc::clone(&self.state),
        })
    }

    /// `GetStoreInvalidationsCallCount()`.
    pub fn store_invalidations_call_count(&self) -> usize {
        self.state.borrow().store_invalidations_call_count
    }

    /// True once the worker has called `DisconnectSync`. The C++ test passes a
    /// callback instead.
    pub fn is_disconnected(&self) -> bool {
        self.state.borrow().disconnect_count > 0
    }

    /// `CommitRequest(tag_hash, specifics)`: the server ID is the one that the
    /// processor has for the tag, or a new random one.
    pub fn commit_request(
        &self,
        tag_hash: &ClientTagHash,
        specifics: &EntitySpecifics,
    ) -> Box<CommitRequestData> {
        let server_id = self.server_id_for_commit(tag_hash);
        self.commit_request_with_id(tag_hash, specifics, &server_id)
    }

    /// `CommitRequest(tag_hash, specifics, server_id)`.
    pub fn commit_request_with_id(
        &self,
        tag_hash: &ClientTagHash,
        specifics: &EntitySpecifics,
        server_id: &str,
    ) -> Box<CommitRequestData> {
        let mut state = self.state.borrow_mut();
        let base_version = state.get_base_version(tag_hash);
        let creation_time = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let data = EntityData {
            id: server_id.to_owned(),
            client_tag_hash: tag_hash.clone(),
            specifics: specifics.clone(),
            creation_time,
            modification_time: creation_time + TimeDelta::from_secs(base_version),
            name: format!("Name: {}", String::from_utf8_lossy(tag_hash.value())),
            ..Default::default()
        };
        let mut request_data = CommitRequestData {
            entity: Some(Box::new(data)),
            sequence_number: state.get_next_sequence_number(tag_hash),
            base_version,
            specifics_hash: b"fake_specifics_hash".to_vec(),
            ..Default::default()
        };
        if let Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(bookmark)) =
            &specifics.specifics_variant
        {
            request_data.deprecated_bookmark_folder =
                bookmark.r#type() == BookmarkSpecifics_Type::FOLDER;
            request_data.deprecated_bookmark_unique_position = UniquePosition::from_proto(
                &NoDecompressor,
                &bookmark.unique_position.clone().unwrap_or_default(),
            );
        }
        Box::new(request_data)
    }

    /// `DeleteRequest(tag_hash)`.
    pub fn delete_request(&self, tag_hash: &ClientTagHash) -> Box<CommitRequestData> {
        let mut state = self.state.borrow_mut();
        let base_version = state.get_base_version(tag_hash);
        let creation_time = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let data = EntityData {
            id: state.server_id_or_empty(tag_hash),
            client_tag_hash: tag_hash.clone(),
            creation_time,
            name: "Name deleted".to_owned(),
            modification_time: creation_time + TimeDelta::from_secs(base_version),
            ..Default::default()
        };
        let sequence_number = state.get_next_sequence_number(tag_hash);
        state.pending_deleted_hashes.insert(tag_hash.clone());
        Box::new(CommitRequestData {
            entity: Some(Box::new(data)),
            sequence_number,
            base_version,
            ..Default::default()
        })
    }

    /// `SetCommitRequest`: the requests that `GetLocalChanges` returns.
    pub fn set_commit_request(&self, commit_request: CommitRequestDataList) {
        self.state.borrow_mut().commit_request = commit_request;
    }

    /// `AppendCommitRequest(tag_hash, specifics)`.
    pub fn append_commit_request(&self, tag_hash: &ClientTagHash, specifics: &EntitySpecifics) {
        let server_id = self.server_id_for_commit(tag_hash);
        self.append_commit_request_with_id(tag_hash, specifics, &server_id);
    }

    /// `AppendCommitRequest(tag_hash, specifics, server_id)`.
    pub fn append_commit_request_with_id(
        &self,
        tag_hash: &ClientTagHash,
        specifics: &EntitySpecifics,
        server_id: &str,
    ) {
        let request = self.commit_request_with_id(tag_hash, specifics, server_id);
        self.state.borrow_mut().commit_request.push(request);
    }

    /// `GetNumCommitFailures`.
    pub fn num_commit_failures(&self) -> usize {
        self.state.borrow().commit_failures_count
    }

    /// `GetNumUpdateResponses`.
    pub fn num_update_responses(&self) -> usize {
        self.state.borrow().received_update_responses.len()
    }

    /// `GetNthUpdateResponse(n)`: calls `f` with the items of the n-th update.
    pub fn with_nth_update_response<R>(
        &self,
        n: usize,
        f: impl FnOnce(&UpdateResponseDataList) -> R,
    ) -> R {
        let state = self.state.borrow();
        assert!(n < state.received_update_responses.len());
        f(&state.received_update_responses[n])
    }

    /// `GetNthUpdateState(n)`.
    pub fn nth_update_state(&self, n: usize) -> DataTypeState {
        let state = self.state.borrow();
        assert!(n < state.received_update_responses.len());
        state.type_states_received_on_update[n].clone()
    }

    /// `GetNthGcDirective(n)`.
    pub fn nth_gc_directive(&self, n: usize) -> GarbageCollectionDirective {
        let state = self.state.borrow();
        assert!(n < state.received_gc_directives.len());
        state.received_gc_directives[n].clone()
    }

    /// `GetNumCommitResponses`.
    pub fn num_commit_responses(&self) -> usize {
        self.state.borrow().received_commit_responses.len()
    }

    /// `GetNthCommitResponse(n)`.
    pub fn nth_commit_response(&self, n: usize) -> CommitResponseDataList {
        let state = self.state.borrow();
        assert!(n < state.received_commit_responses.len());
        state.received_commit_responses[n].clone()
    }

    /// `HasUpdateResponse(tag_hash)`.
    pub fn has_update_response(&self, tag_hash: &ClientTagHash) -> bool {
        self.state
            .borrow()
            .update_response_items
            .contains_key(tag_hash)
    }

    /// `GetUpdateResponse(tag_hash)`: calls `f` with the latest update response
    /// of the tag. The tag must have one.
    pub fn with_update_response<R>(
        &self,
        tag_hash: &ClientTagHash,
        f: impl FnOnce(&UpdateResponseData) -> R,
    ) -> R {
        let state = self.state.borrow();
        let &(list, item) = state
            .update_response_items
            .get(tag_hash)
            .expect("the tag must have an update response");
        f(&state.received_update_responses[list][item])
    }

    /// `HasCommitResponse(tag_hash)`.
    pub fn has_commit_response(&self, tag_hash: &ClientTagHash) -> bool {
        self.state
            .borrow()
            .commit_response_items
            .contains_key(tag_hash)
    }

    /// `GetCommitResponse(tag_hash)`: the latest commit response of the tag.
    pub fn commit_response(&self, tag_hash: &ClientTagHash) -> CommitResponseData {
        let state = self.state.borrow();
        state
            .commit_response_items
            .get(tag_hash)
            .cloned()
            .expect("the tag must have a commit response")
    }

    fn server_id_for_commit(&self, tag_hash: &ClientTagHash) -> String {
        let mut state = self.state.borrow_mut();
        match state.assigned_ids.get(tag_hash) {
            Some(id) => id.clone(),
            None => state.random_id(),
        }
    }
}

impl MockProcessorState {
    fn random_id(&mut self) -> String {
        self.generated_ids += 1;
        format!("uuid-{}", self.generated_ids)
    }

    fn server_id_or_empty(&self, tag_hash: &ClientTagHash) -> String {
        self.assigned_ids.get(tag_hash).cloned().unwrap_or_default()
    }

    fn get_current_sequence_number(&self, tag_hash: &ClientTagHash) -> i64 {
        self.sequence_numbers.get(tag_hash).copied().unwrap_or(0)
    }

    fn get_next_sequence_number(&mut self, tag_hash: &ClientTagHash) -> i64 {
        let sequence_number = self.get_current_sequence_number(tag_hash) + 1;
        self.sequence_numbers
            .insert(tag_hash.clone(), sequence_number);
        sequence_number
    }

    fn get_base_version(&self, tag_hash: &ClientTagHash) -> i64 {
        self.base_versions
            .get(tag_hash)
            .copied()
            .unwrap_or(UNCOMMITTED_VERSION)
    }
}

/// `OnCommitCompletedImpl`.
impl MockProcessorState {
    /// `OnCommitCompletedImpl`.
    fn on_commit_completed(
        &mut self,
        type_state: &DataTypeState,
        committed_response_list: &CommitResponseDataList,
    ) {
        for response in committed_response_list {
            let tag_hash = response.client_tag_hash.clone();
            // `std::map::insert` keeps the first entry for a tag, as the C++ does.
            self.commit_response_items
                .entry(tag_hash.clone())
                .or_insert_with(|| response.clone());
            if self.pending_deleted_hashes.contains(&tag_hash) {
                self.sequence_numbers.remove(&tag_hash);
                self.base_versions.remove(&tag_hash);
                self.assigned_ids.remove(&tag_hash);
                self.pending_deleted_hashes.remove(&tag_hash);
            } else {
                self.base_versions
                    .insert(tag_hash.clone(), response.response_version);
                self.assigned_ids.insert(tag_hash, response.id.clone());
            }
        }
        self.received_commit_responses
            .push(committed_response_list.clone());
        self.type_states_received_on_commit.push(type_state.clone());
    }

    /// `OnUpdateReceivedImpl`.
    fn on_update_received(
        &mut self,
        type_state: &DataTypeState,
        response_list: UpdateResponseDataList,
        gc_directive: Option<GarbageCollectionDirective>,
    ) {
        self.type_states_received_on_update.push(type_state.clone());
        let list_index = self.received_update_responses.len();
        for (item_index, response) in response_list.iter().enumerate() {
            let tag_hash = response.entity.client_tag_hash.clone();
            self.base_versions
                .insert(tag_hash.clone(), response.response_version);
            self.assigned_ids
                .insert(tag_hash.clone(), response.entity.id.clone());
            // `std::map::insert` keeps the first entry for a tag, as the C++ does.
            self.update_response_items
                .entry(tag_hash)
                .or_insert((list_index, item_index));
        }
        self.received_update_responses.push(response_list);
        self.received_gc_directives
            .push(gc_directive.unwrap_or_default());
    }
}

impl DataTypeProcessor for MockProcessorForWorker {
    type CommitQueue = CommitQueueProxy;
    type CommitRequestDataList = CommitRequestDataList;
    type CommitResponseDataList = CommitResponseDataList;
    type FailedCommitResponseDataList = FailedCommitResponseDataList;
    type UpdateResponseDataList = UpdateResponseDataList;

    fn connect_sync(&mut self, _commit_queue: Box<CommitQueueProxy>) {}

    fn disconnect_sync(&mut self) {
        self.state.borrow_mut().disconnect_count += 1;
    }

    fn get_local_changes(
        &mut self,
        max_entries: usize,
        max_target_specifics_bytes: usize,
        callback: Box<dyn FnOnce(CommitRequestDataList, bool)>,
    ) {
        assert!(max_entries > 0);
        assert!(max_target_specifics_bytes > 0);
        let (returned_changes, has_more) = {
            let mut state = self.state.borrow_mut();
            let mut returned_changes = CommitRequestDataList::new();
            let mut specifics_bytes = 0;
            let mut taken = 0;
            for request in &state.commit_request {
                let entity_bytes = request
                    .entity
                    .as_ref()
                    .map_or(0, |entity| entity.specifics.encode().len());
                specifics_bytes += entity_bytes;
                taken += 1;
                if taken >= max_entries || specifics_bytes >= max_target_specifics_bytes {
                    break;
                }
            }
            let rest = state.commit_request.split_off(taken);
            returned_changes.append(&mut state.commit_request);
            state.commit_request = rest;
            let has_more = !state.commit_request.is_empty();
            (returned_changes, has_more)
        };
        // The state is not borrowed here, so the callback may use the handle.
        callback(returned_changes, has_more);
    }

    fn on_commit_completed(
        &mut self,
        type_state: &DataTypeState,
        committed_response_list: &CommitResponseDataList,
        _error_response_list: &FailedCommitResponseDataList,
    ) {
        self.state
            .borrow_mut()
            .on_commit_completed(type_state, committed_response_list);
    }

    fn on_commit_failed(&mut self, _commit_error: SyncCommitError) {
        self.state.borrow_mut().commit_failures_count += 1;
    }

    fn on_update_received(
        &mut self,
        type_state: &DataTypeState,
        updates: UpdateResponseDataList,
        gc_directive: Option<GarbageCollectionDirective>,
    ) {
        self.state
            .borrow_mut()
            .on_update_received(type_state, updates, gc_directive);
    }

    fn store_pending_invalidations(
        &mut self,
        _invalidations_to_store: Vec<DataTypeState_Invalidation>,
    ) {
        self.state.borrow_mut().store_invalidations_call_count += 1;
    }
}
