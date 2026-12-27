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
    make_initial_data_type_state, test_histograms, FixedClock, MockNudgeHandler,
    NoKeysCryptographer, UnusedPrimitives,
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
    // The C++ test waits for `start_event_` before it signals the cancelation.
    let (start_sender, start_receiver) = std::sync::mpsc::channel();
    let waiter = thread::spawn(move || {
        start_sender
            .send(())
            .expect("the test is waiting for the start");
        waiting_request.wait_for_response_or_cancelation(&waiting_signal);
    });
    start_receiver.recv().expect("the waiting thread starts");
    cancelation_signal.signal();
    waiter.join().expect("the waiting thread must not panic");
    assert!(cancelation_signal.is_signalled());
}

#[test]
fn get_local_changes_request_successful_request() {
    let hash1 = b"SomeHash".to_vec();
    let cancelation_signal = Arc::new(CancelationSignal::new());
    let request = Arc::new(GetLocalChangesRequest::new());
    let waiting_request = Arc::clone(&request);
    let waiting_signal = Arc::clone(&cancelation_signal);
    let (start_sender, start_receiver) = std::sync::mpsc::channel();
    let waiter = thread::spawn(move || {
        start_sender
            .send(())
            .expect("the test is waiting for the start");
        waiting_request.wait_for_response_or_cancelation(&waiting_signal);
    });
    start_receiver.recv().expect("the waiting thread starts");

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

/// A processor that keeps its commit queue, and nudges for a commit when a
/// commit fails. The worker is borrowed during that call.
#[derive(Default)]
struct NudgeOnCommitFailureProcessor {
    commit_queue: Option<Box<CommitQueueProxy>>,
}

impl DataTypeProcessor for NudgeOnCommitFailureProcessor {
    type CommitQueue = CommitQueueProxy;
    type CommitRequestDataList = CommitRequestDataList;
    type CommitResponseDataList = CommitResponseDataList;
    type FailedCommitResponseDataList = FailedCommitResponseDataList;
    type UpdateResponseDataList = UpdateResponseDataList;

    fn connect_sync(&mut self, commit_queue: Box<CommitQueueProxy>) {
        self.commit_queue = Some(commit_queue);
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

    fn on_commit_failed(&mut self, _commit_error: SyncCommitError) {
        if let Some(queue) = self.commit_queue.as_mut() {
            queue.nudge_for_commit();
        }
    }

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
fn nudge_posted_during_commit_failure_is_delivered() {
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
    worker
        .borrow_mut()
        .connect_sync(Box::new(NudgeOnCommitFailureProcessor::default()));
    // The connection itself does not nudge.
    assert_eq!(nudge_handler.borrow().num_commit_nudges, 0);

    // The processor nudges while the worker handles the failure, and the nudge
    // reaches the nudge handler before the failure call returns.
    worker
        .borrow_mut()
        .on_full_commit_failure(SyncCommitError::NetworkError);
    assert_eq!(nudge_handler.borrow().num_commit_nudges, 1);
}

// The fixture of `DataTypeWorkerTest` in data_type_worker_unittest.cc. It
// starts with no cryptographer keys: the encrypted tests are not ported yet.

use std::cell::RefMut;

use chromium_base::metrics::Histograms;
use chromium_proto::components::sync::protocol::sync::ClientToServerMessage;
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::wire::Message;
use components_sync_base_2::data_type::get_specifics_field_number_from_data_type;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s10::engine::commit_contribution::CommitContribution;
use components_sync_s10::engine::commit_contribution_impl::CommitContributionImpl;
use components_sync_s10::engine::commit_queue::CommitQueue;
use components_sync_s2::engine::update_handler::UpdateHandler;
use components_sync_s3::engine::commit_contributor::CommitContributor;
use components_sync_s3::engine::cycle::entity_change_metric_recording::get_entity_change_histogram_name_for_test;
use components_sync_s3::engine::cycle::entity_change_metric_recording::DataTypeEntityChange;
use components_sync_s4::engine::cycle::status_controller::StatusController;
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitRequestDataList, SyncCommitError, UNCOMMITTED_VERSION,
};

use crate::test_support::{MockDataTypeProcessor, ReferenceSha1Primitives, SingleTypeMockServer};
use chromium_base::time::Clock;
use chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics;
use chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeProgressMarker;
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_InitialSyncState,
};
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics;
use chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics;
use components_sync_base_2::data_type::get_data_type_from_specifics;
use components_sync_base_2::data_type::DataTypeSet;
use components_sync_base_2::DataType;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use std::cell::RefCell;
use std::rc::Rc;

const TAG1: &str = "tag1";
const TAG2: &str = "tag2";
const TAG3: &str = "tag3";
const VALUE1: &str = "value1";
const VALUE2: &str = "value2";
const VALUE3: &str = "value3";

/// `GenerateSpecifics(tag, value)`: a preference with the name and value.
fn generate_specifics(tag: &str, value: &str) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Preference(
            PreferenceSpecifics {
                name: Some(tag.to_owned()),
                value: Some(value.to_owned()),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

/// `GeneratePreferenceTagHash(tag)`: the empty tag gives the empty hash.
fn generate_preference_tag_hash(tag: &str) -> ClientTagHash {
    if tag.is_empty() {
        return ClientTagHash::default();
    }
    ClientTagHash::from_unhashed(
        &ReferenceSha1Primitives,
        DataType::Preferences,
        tag.as_bytes(),
    )
}

/// `GeneratePreferenceTagHash(tag)`, for a test that holds the fixture mutably.
fn hash_of(tag: &str) -> ClientTagHash {
    generate_preference_tag_hash(tag)
}

/// The state of `DataTypeWorkerTest`.
pub struct Fixture {
    data_type: DataType,
    server: SingleTypeMockServer,
    nudge_handler: Rc<RefCell<MockNudgeHandler>>,
    processor: MockDataTypeProcessor,
    worker: Option<WorkerRef>,
    cancelation_signal: Arc<CancelationSignal>,
    histograms: Histograms,
    status_controller: StatusController,
}

impl Fixture {
    /// `DataTypeWorkerTest()`: a preferences worker that is not encrypted.
    pub fn new() -> Self {
        Self::with_data_type(DataType::Preferences)
    }

    pub fn with_data_type(data_type: DataType) -> Self {
        Fixture {
            data_type,
            server: SingleTypeMockServer::new(data_type),
            nudge_handler: Rc::new(RefCell::new(MockNudgeHandler::default())),
            processor: MockDataTypeProcessor::new(),
            worker: None,
            cancelation_signal: Arc::new(CancelationSignal::new()),
            histograms: Histograms::default(),
            status_controller: StatusController::new(),
        }
    }

    /// `kHash1`, `kHash2` and `kHash3`, and any other tag.
    pub fn hash(&self, tag: &str) -> ClientTagHash {
        generate_preference_tag_hash(tag)
    }

    /// `FirstInitialize()`: no saved sync state.
    pub fn first_initialize(&mut self) {
        let initial_state = DataTypeState {
            progress_marker: Some(DataTypeProgressMarker {
                data_type_id: get_specifics_field_number_from_data_type(self.data_type),
                ..Default::default()
            }),
            ..Default::default()
        };
        self.initialize_with_state(self.data_type, &initial_state);
    }

    /// `NormalInitialize()`: a saved token, and the initial sync is done.
    pub fn normal_initialize(&mut self) {
        let initial_state = DataTypeState {
            progress_marker: Some(DataTypeProgressMarker {
                data_type_id: get_specifics_field_number_from_data_type(self.data_type),
                token: Some(b"some_saved_progress_token".to_vec()),
                ..Default::default()
            }),
            initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
            ..Default::default()
        };
        self.initialize_with_state(self.data_type, &initial_state);
        self.nudge_handler.borrow_mut().clear_counters();
    }

    /// `InitializeWithState(type, state)`: makes the worker and connects its
    /// processor.
    pub fn initialize_with_state(&mut self, data_type: DataType, state: &DataTypeState) {
        assert!(self.worker.is_none());
        let (histograms, clock) = (
            self.histograms.clone(),
            Rc::new(FixedClock) as Rc<dyn Clock>,
        );
        let worker = DataTypeWorker::new(
            data_type,
            state,
            Rc::new(NoKeysCryptographer),
            Rc::new(ReferenceSha1Primitives),
            false,
            PassphraseType::ImplicitPassphrase,
            Rc::clone(&self.nudge_handler) as Rc<RefCell<dyn NudgeHandler>>,
            Arc::clone(&self.cancelation_signal),
            histograms,
            clock,
        );
        worker
            .borrow_mut()
            .connect_sync(self.processor.processor_for_worker());
        self.worker = Some(worker);
    }

    /// `worker()`.
    pub fn worker(&self) -> RefMut<'_, DataTypeWorker> {
        self.worker
            .as_ref()
            .expect("the worker is initialized")
            .borrow_mut()
    }

    pub fn processor(&self) -> &MockDataTypeProcessor {
        &self.processor
    }

    pub fn server(&self) -> &SingleTypeMockServer {
        &self.server
    }

    pub fn server_mut(&mut self) -> &mut SingleTypeMockServer {
        &mut self.server
    }

    pub fn nudge_handler(&self) -> RefMut<'_, MockNudgeHandler> {
        self.nudge_handler.borrow_mut()
    }

    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// `GetEntityChangeHistogramNameForTest(worker()->GetDataType())`.
    pub fn entity_change_histogram(&self) -> String {
        get_entity_change_histogram_name_for_test(self.data_type)
    }

    /// `GenerateCommitRequest(name, value)`.
    pub fn generate_commit_request(&self, name: &str, value: &str) -> CommitRequestDataList {
        self.generate_commit_request_for_hash(&self.hash(name), &generate_specifics(name, value))
    }

    /// `GenerateCommitRequest(tag_hash, specifics)`.
    pub fn generate_commit_request_for_hash(
        &self,
        tag_hash: &ClientTagHash,
        specifics: &EntitySpecifics,
    ) -> CommitRequestDataList {
        vec![self.processor.commit_request(tag_hash, specifics)]
    }

    /// `GenerateDeleteRequest(tag)`.
    pub fn generate_delete_request(&self, tag: &str) -> CommitRequestDataList {
        vec![self.processor.delete_request(&self.hash(tag))]
    }

    /// `DoSuccessfulCommit()`: all outstanding items commit in one message.
    pub fn do_successful_commit(&mut self) {
        let contribution = self.worker().get_contribution(usize::MAX, usize::MAX);
        let contribution = contribution.expect("the worker has something to commit");
        self.do_successful_commit_with(contribution);
    }

    fn do_successful_commit_with(&mut self, mut contribution: Box<CommitContributionImpl>) {
        self.commit_contribution(&mut contribution);
    }

    /// `ProcessGetUpdatesResponse` of one entity, then `ApplyUpdates`.
    fn deliver(&mut self, entities: &[&SyncEntity], cycle_done: bool) {
        let progress = self.server.progress();
        let context = self.server.context();
        let worker = self.worker_rc();
        let mut worker = worker.borrow_mut();
        worker.process_get_updates_response(
            &progress,
            &context,
            entities,
            &mut self.status_controller,
        );
        worker.apply_updates(&mut self.status_controller, cycle_done);
    }

    /// The shared worker, for a call that also needs the status controller.
    fn worker_rc(&self) -> WorkerRef {
        Rc::clone(self.worker.as_ref().expect("the worker is initialized"))
    }

    /// `TriggerTypeRootUpdateFromServer()`.
    pub fn trigger_type_root_update_from_server(&mut self) {
        let entity = self.server.type_root_update();
        self.deliver(&[&entity], true);
    }

    /// `TriggerEmptyUpdateFromServer()`.
    pub fn trigger_empty_update_from_server(&mut self) {
        self.deliver(&[], true);
    }

    /// `TriggerUpdateFromServer(version_offset, tag, value)`.
    pub fn trigger_update_from_server(&mut self, version_offset: i64, tag: &str, value: &str) {
        let hash = self.hash(tag);
        let entity =
            self.server
                .update_from_server(version_offset, &hash, &generate_specifics(tag, value));
        self.deliver(&[&entity], true);
    }

    /// `TriggerTombstoneFromServer(version_offset, tag)`.
    pub fn trigger_tombstone_from_server(&mut self, version_offset: i64, tag: &str) {
        let hash = self.hash(tag);
        let entity = self.server.tombstone_from_server(version_offset, &hash);
        self.deliver(&[&entity], true);
    }

    /// `ApplyUpdates()`.
    pub fn apply_updates(&mut self) {
        let worker = self.worker_rc();
        let mut worker = worker.borrow_mut();
        worker.apply_updates(&mut self.status_controller, true);
    }

    /// `WillCommit()`.
    pub fn will_commit(&self) -> bool {
        self.worker()
            .get_contribution(usize::MAX, usize::MAX)
            .is_some()
    }
}

/// Counts the entity changes of one kind that the worker recorded.
fn entity_change_count(fixture: &Fixture, change: DataTypeEntityChange) -> usize {
    fixture
        .histograms()
        .count(&fixture.entity_change_histogram(), change as i64)
}

#[test]
fn simple_commit() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    assert_eq!(0, fixture.nudge_handler().get_num_commit_nudges());
    assert!(fixture
        .worker()
        .get_contribution(usize::MAX, usize::MAX)
        .is_none());
    assert_eq!(0, fixture.server().num_commit_messages());
    assert_eq!(0, fixture.processor().num_commit_responses());
    assert_eq!(
        0,
        entity_change_count(&fixture, DataTypeEntityChange::LocalCreation)
    );
    assert_eq!(
        0,
        entity_change_count(&fixture, DataTypeEntityChange::LocalDeletion)
    );

    fixture.worker().nudge_for_commit();
    assert_eq!(1, fixture.nudge_handler().get_num_commit_nudges());

    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();

    let client_tag_hash = hash_of(TAG1);
    // Exhaustively verify the SyncEntity sent in the commit message.
    assert_eq!(1, fixture.server().num_commit_messages());
    assert_eq!(
        1,
        fixture
            .server()
            .nth_commit_message(0)
            .commit
            .as_ref()
            .map_or(0, |commit| commit.entries.len())
    );
    assert!(fixture.server().has_commit_entity(&client_tag_hash));
    let entity = fixture
        .server()
        .last_committed_entity(&client_tag_hash)
        .clone();
    assert!(!entity.id_string().is_empty());
    assert_eq!(0, entity.version());
    assert_ne!(0, entity.mtime());
    assert_ne!(0, entity.ctime());
    assert!(!entity.name().is_empty());
    assert_eq!(client_tag_hash.value(), entity.client_tag_hash().as_bytes());
    let specifics = entity.specifics.as_ref().expect("specifics are sent");
    assert_eq!(TAG1, specifics.preference().name());
    assert!(!entity.deleted());
    assert_eq!(VALUE1, specifics.preference().value());
    assert_eq!(
        1,
        entity_change_count(&fixture, DataTypeEntityChange::LocalCreation)
    );
    assert_eq!(
        0,
        entity_change_count(&fixture, DataTypeEntityChange::LocalDeletion)
    );

    // Exhaustively verify the commit response returned to the model thread.
    assert_eq!(0, fixture.processor().num_commit_failures());
    assert_eq!(1, fixture.processor().num_commit_responses());
    assert_eq!(1, fixture.processor().nth_commit_response(0).len());
    assert!(fixture.processor().has_commit_response(&client_tag_hash));
    let commit_response = fixture.processor().commit_response(&client_tag_hash);
    // The ID changes in a commit response to initial commit.
    assert!(!commit_response.id.is_empty());
    assert_ne!(entity.id_string(), commit_response.id);
    assert_eq!(client_tag_hash, commit_response.client_tag_hash);
    assert!(0 < commit_response.response_version);
    assert!(0 < commit_response.sequence_number);
    assert!(!commit_response.specifics_hash.is_empty());
}

#[test]
fn simple_delete() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();

    // We can't delete an entity that was never committed.
    // Step 1 is to create and commit a new entity.
    assert_eq!(
        0,
        entity_change_count(&fixture, DataTypeEntityChange::LocalCreation)
    );
    assert_eq!(
        0,
        entity_change_count(&fixture, DataTypeEntityChange::LocalDeletion)
    );
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(
        1,
        entity_change_count(&fixture, DataTypeEntityChange::LocalCreation)
    );
    assert_eq!(
        0,
        entity_change_count(&fixture, DataTypeEntityChange::LocalDeletion)
    );
    assert!(fixture.processor().has_commit_response(&hash_of(TAG1)));
    let initial_commit_response = fixture.processor().commit_response(&hash_of(TAG1));
    let base_version = initial_commit_response.response_version;

    // Now that we have an entity, we can delete it.
    let request = fixture.generate_delete_request(TAG1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(
        1,
        entity_change_count(&fixture, DataTypeEntityChange::LocalCreation)
    );
    assert_eq!(
        1,
        entity_change_count(&fixture, DataTypeEntityChange::LocalDeletion)
    );

    // Verify the SyncEntity sent in the commit message.
    assert_eq!(2, fixture.server().num_commit_messages());
    assert_eq!(
        1,
        fixture
            .server()
            .nth_commit_message(1)
            .commit
            .as_ref()
            .map_or(0, |commit| commit.entries.len())
    );
    let client_tag_hash = hash_of(TAG1);
    assert!(fixture.server().has_commit_entity(&client_tag_hash));
    let entity = fixture
        .server()
        .last_committed_entity(&client_tag_hash)
        .clone();
    assert!(!entity.id_string().is_empty());
    assert_eq!(hash_of(TAG1).value(), entity.client_tag_hash().as_bytes());
    assert_eq!(base_version, entity.version());
    assert!(entity.deleted());
    // Deletions should contain enough specifics to identify the type.
    assert!(entity.specifics.is_some());
    assert_eq!(
        DataType::Preferences,
        get_data_type_from_specifics(entity.specifics.as_ref().expect("checked above"))
    );

    // Verify the commit response returned to the model thread.
    assert_eq!(2, fixture.processor().num_commit_responses());
    assert_eq!(1, fixture.processor().nth_commit_response(1).len());
    assert!(fixture.processor().has_commit_response(&client_tag_hash));
    let commit_response = fixture.processor().commit_response(&client_tag_hash);
    assert_eq!(entity.id_string(), commit_response.id);
    assert_eq!(
        entity.client_tag_hash().as_bytes(),
        commit_response.client_tag_hash.value()
    );
    assert_eq!(entity.version(), commit_response.response_version);
}

impl Fixture {
    /// `TriggerPartialUpdateFromServer(version_offset, tag, value)`: processes
    /// the update, without applying it.
    pub fn trigger_partial_update_from_server(
        &mut self,
        version_offset: i64,
        tag: &str,
        value: &str,
    ) {
        let hash = self.hash(tag);
        let entity =
            self.server
                .update_from_server(version_offset, &hash, &generate_specifics(tag, value));
        self.process_raw(&[&entity]);
    }

    /// `TriggerPartialUpdateFromServer` with two entities.
    pub fn trigger_partial_update_from_server_two(
        &mut self,
        version_offset: i64,
        tag1: &str,
        value1: &str,
        tag2: &str,
        value2: &str,
    ) {
        let hash1 = self.hash(tag1);
        let entity1 = self.server.update_from_server(
            version_offset,
            &hash1,
            &generate_specifics(tag1, value1),
        );
        let hash2 = self.hash(tag2);
        let entity2 = self.server.update_from_server(
            version_offset,
            &hash2,
            &generate_specifics(tag2, value2),
        );
        self.process_raw(&[&entity1, &entity2]);
    }

    /// `ProcessGetUpdatesResponse` with the given entities, without applying.
    pub fn process_raw(&mut self, entities: &[&SyncEntity]) {
        let progress = self.server.progress();
        let context = self.server.context();
        let worker = self.worker_rc();
        worker.borrow_mut().process_get_updates_response(
            &progress,
            &context,
            entities,
            &mut self.status_controller,
        );
    }

    /// `DeliverRawUpdates(list)`: processes the entities, then applies them.
    pub fn deliver_raw(&mut self, entities: &[&SyncEntity]) {
        self.deliver(entities, true);
    }

    /// `status_controller()->get_updated_types()`.
    pub fn status_updated_types(&self) -> DataTypeSet {
        self.status_controller.get_updated_types()
    }

    /// The text of a tag hash, as the protocol carries it.
    pub fn hash_text(&self, tag: &str) -> String {
        String::from_utf8_lossy(self.hash(tag).value()).into_owned()
    }
}

#[test]
fn send_initial_sync_done() {
    let mut fixture = Fixture::new();
    fixture.first_initialize(); // Initialize with no saved sync state.
    assert_eq!(0, fixture.processor().num_update_responses());
    assert_eq!(1, fixture.nudge_handler().get_num_initial_download_nudges());
    assert!(!fixture.worker().is_initial_sync_ended());
    fixture.trigger_type_root_update_from_server();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture
        .processor()
        .with_nth_update_response(0, |list| assert_eq!(1, list.len()));
    let state = fixture.processor().nth_update_state(0);
    let token = state
        .progress_marker
        .as_ref()
        .and_then(|marker| marker.token.clone());
    assert!(token.is_some_and(|token| !token.is_empty()));
    assert_eq!(
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
        state.initial_sync_state
    );
    assert!(fixture.worker().is_initial_sync_ended());
}

#[test]
fn two_new_items_committed_separately() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(1, fixture.server().num_commit_messages());
    assert_eq!(1, commit_entries_count(&fixture, 0));
    assert!(fixture.server().has_commit_entity(&hash_of(TAG1)));
    let tag1_entity_id = fixture
        .server()
        .last_committed_entity(&hash_of(TAG1))
        .id_string()
        .to_owned();

    let request = fixture.generate_commit_request(TAG2, VALUE2);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(2, fixture.server().num_commit_messages());
    assert_eq!(1, commit_entries_count(&fixture, 1));
    assert!(fixture.server().has_commit_entity(&hash_of(TAG2)));
    let tag2_entity = fixture
        .server()
        .last_committed_entity(&hash_of(TAG2))
        .clone();

    assert!(!fixture.will_commit());
    assert_ne!(tag1_entity_id, tag2_entity.id_string());
    assert_eq!(
        Some(VALUE1),
        preference_value(fixture.server().last_committed_entity(&hash_of(TAG1))).as_deref()
    );
    assert_eq!(Some(VALUE2), preference_value(&tag2_entity).as_deref());
    assert_eq!(2, fixture.processor().num_commit_responses());
}

/// The number of entries in the commit message `n`.
fn commit_entries_count(fixture: &Fixture, n: usize) -> usize {
    fixture
        .server()
        .nth_commit_message(n)
        .commit
        .as_ref()
        .map_or(0, |commit| commit.entries.len())
}

/// The preference value of a committed or received entity.
fn preference_value(entity: &SyncEntity) -> Option<String> {
    match entity.specifics.as_ref()?.specifics_variant.as_ref()? {
        EntitySpecifics_SpecificsVariantOneof::Preference(preference) => preference.value.clone(),
        _ => None,
    }
}

#[test]
fn receive_updates() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let histogram_name = fixture.entity_change_histogram();
    assert_eq!(
        0,
        fixture.histograms().count(
            &histogram_name,
            DataTypeEntityChange::RemoteNonInitialUpdate as i64
        )
    );
    let tag_hash = hash_of(TAG1);
    fixture.trigger_update_from_server(10, TAG1, VALUE1);
    assert_eq!(
        DataTypeSet::from_types(&[DataType::Preferences]),
        fixture.status_updated_types()
    );
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture
        .processor()
        .with_nth_update_response(0, |list| assert_eq!(1, list.len()));
    assert!(fixture.processor().has_update_response(&tag_hash));
    fixture
        .processor()
        .with_update_response(&tag_hash, |update| {
            let entity = &update.entity;
            assert!(!entity.id.is_empty());
            assert_eq!(tag_hash, entity.client_tag_hash);
            assert!(0 < update.response_version);
            assert!(!entity.creation_time.is_null());
            assert!(!entity.modification_time.is_null());
            assert!(!entity.name.is_empty());
            assert!(!entity.is_deleted());
            assert_eq!(
                Some(VALUE1.to_owned()),
                preference_value_of_specifics(&entity.specifics)
            );
            let specifics = &entity.specifics;
            assert_eq!(TAG1, preference_name_of_specifics(specifics));
        });
    assert_eq!(
        1,
        fixture.histograms().count(
            &histogram_name,
            DataTypeEntityChange::RemoteNonInitialUpdate as i64
        )
    );
}

/// The preference value of an entity's specifics.
fn preference_value_of_specifics(specifics: &EntitySpecifics) -> Option<String> {
    match specifics.specifics_variant.as_ref()? {
        EntitySpecifics_SpecificsVariantOneof::Preference(preference) => preference.value.clone(),
        _ => None,
    }
}

/// The preference name of an entity's specifics.
fn preference_name_of_specifics(specifics: &EntitySpecifics) -> String {
    match specifics.specifics_variant.as_ref() {
        Some(EntitySpecifics_SpecificsVariantOneof::Preference(preference)) => {
            preference.name.clone().unwrap_or_default()
        }
        _ => String::new(),
    }
}

#[test]
fn receive_updates_should_not_populate_updated_types_on_tombstone() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.trigger_tombstone_from_server(10, TAG1);
    assert_eq!(DataTypeSet::new(), fixture.status_updated_types());
}

#[test]
fn receive_updates_should_drop_uncommitted_version() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let entity = SyncEntity {
        id_string: Some("SomeID".to_owned()),
        folder: Some(false),
        version: Some(UNCOMMITTED_VERSION),
        client_tag_hash: Some(fixture.hash_text(TAG1)),
        deleted: Some(false),
        specifics: Some(generate_specifics(TAG1, VALUE1)),
        ..Default::default()
    };
    fixture.deliver_raw(&[&entity]);
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture
        .processor()
        .with_nth_update_response(0, |list| assert_eq!(0, list.len()));
}

#[test]
fn receive_updates_no_duplicate_hash() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.trigger_partial_update_from_server_two(10, TAG1, VALUE1, TAG2, VALUE2);
    fixture.trigger_partial_update_from_server(10, TAG3, VALUE3);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |list| {
        assert_eq!(3, list.len());
        assert_eq!(hash_of(TAG1), list[0].entity.client_tag_hash);
        assert_eq!(hash_of(TAG2), list[1].entity.client_tag_hash);
        assert_eq!(hash_of(TAG3), list[2].entity.client_tag_hash);
    });
}

#[test]
fn receive_updates_duplicate_hash_within_partial_update() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.trigger_partial_update_from_server_two(10, TAG1, VALUE1, TAG1, VALUE2);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |list| {
        assert_eq!(1, list.len());
        assert_eq!(hash_of(TAG1), list[0].entity.client_tag_hash);
        assert_eq!(
            Some(VALUE2.to_owned()),
            preference_value_of_specifics(&list[0].entity.specifics)
        );
    });
}

#[test]
fn receive_updates_duplicate_hash_across_partial_updates() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.trigger_partial_update_from_server(10, TAG1, VALUE1);
    fixture.trigger_partial_update_from_server(10, TAG1, VALUE2);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |list| {
        assert_eq!(1, list.len());
        assert_eq!(hash_of(TAG1), list[0].entity.client_tag_hash);
        assert_eq!(
            Some(VALUE2.to_owned()),
            preference_value_of_specifics(&list[0].entity.specifics)
        );
    });
}

#[test]
fn receive_updates_empty_hash_not_considered_duplicate_if_for_distinct_server_ids() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let mut entity1 = fixture.server_mut().update_from_server(
        10,
        &hash_of(TAG1),
        &generate_specifics("key1", "value1"),
    );
    let mut entity2 = fixture.server_mut().update_from_server(
        10,
        &hash_of(TAG2),
        &generate_specifics("key2", "value2"),
    );
    entity1.client_tag_hash = Some(String::new());
    entity2.client_tag_hash = Some(String::new());
    fixture.process_raw(&[&entity1, &entity2]);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |list| {
        assert_eq!(2, list.len());
        assert_eq!(entity1.id_string(), list[0].entity.id);
        assert_eq!(entity2.id_string(), list[1].entity.id);
    });
}

#[test]
fn receive_updates_multiple_duplicate_hashes() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.trigger_partial_update_from_server(10, TAG1, VALUE3);
    fixture.trigger_partial_update_from_server(10, TAG2, VALUE3);
    fixture.trigger_partial_update_from_server(10, TAG3, VALUE3);
    fixture.trigger_partial_update_from_server(10, TAG1, VALUE2);
    fixture.trigger_partial_update_from_server(10, TAG2, VALUE2);
    fixture.trigger_partial_update_from_server(10, TAG1, VALUE1);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |list| {
        assert_eq!(3, list.len());
        assert_eq!(hash_of(TAG1), list[0].entity.client_tag_hash);
        assert_eq!(hash_of(TAG2), list[1].entity.client_tag_hash);
        assert_eq!(hash_of(TAG3), list[2].entity.client_tag_hash);
        assert_eq!(
            Some(VALUE1.to_owned()),
            preference_value_of_specifics(&list[0].entity.specifics)
        );
        assert_eq!(
            Some(VALUE2.to_owned()),
            preference_value_of_specifics(&list[1].entity.specifics)
        );
        assert_eq!(
            Some(VALUE3.to_owned()),
            preference_value_of_specifics(&list[2].entity.specifics)
        );
    });
}

#[test]
fn receive_updates_duplicate_client_tag_hashes_for_distinct_server_ids() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let oldest_entity = fixture.server_mut().update_from_server(
        10,
        &hash_of(TAG1),
        &generate_specifics("key1", "value1"),
    );
    let mut second_newest_entity = fixture.server_mut().update_from_server(
        11,
        &hash_of(TAG2),
        &generate_specifics("key2", "value2"),
    );
    let mut newest_entity = fixture.server_mut().update_from_server(
        12,
        &hash_of(TAG3),
        &generate_specifics("key3", "value3"),
    );
    let shared_hash = oldest_entity.client_tag_hash.clone();
    second_newest_entity.client_tag_hash = shared_hash.clone();
    newest_entity.client_tag_hash = shared_hash;
    fixture.process_raw(&[&oldest_entity, &newest_entity, &second_newest_entity]);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |list| {
        assert_eq!(1, list.len());
        assert_eq!(newest_entity.id_string(), list[0].entity.id);
    });
}

/// A bookmark with `url`, in the specifics of an entity.
fn bookmark_specifics(url: &str) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(
            BookmarkSpecifics {
                url: Some(url.to_owned()),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

#[test]
fn receive_updates_duplicate_originator_client_id_for_distinct_server_ids() {
    // The UUID of the C++ test is random. Only its equality matters here.
    let originator_client_item_id = "9f1c2a4e-0b3d-4c5e-8f6a-7b8c9d0e1f2a".to_owned();
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let oldest_entity = SyncEntity {
        version: Some(1000),
        id_string: Some("serverid1".to_owned()),
        specifics: Some(bookmark_specifics("http://url1")),
        originator_client_item_id: Some(originator_client_item_id.clone()),
        ..Default::default()
    };
    let second_newest_entity = SyncEntity {
        version: Some(1001),
        id_string: Some("serverid2".to_owned()),
        specifics: Some(bookmark_specifics("http://url2")),
        originator_client_item_id: Some(originator_client_item_id.clone()),
        ..Default::default()
    };
    let newest_entity = SyncEntity {
        version: Some(1002),
        id_string: Some("serverid3".to_owned()),
        specifics: Some(bookmark_specifics("http://url3")),
        originator_client_item_id: Some(originator_client_item_id),
        ..Default::default()
    };
    fixture.process_raw(&[&oldest_entity, &newest_entity, &second_newest_entity]);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |list| {
        assert_eq!(1, list.len());
        assert_eq!(newest_entity.id_string(), list[0].entity.id);
    });
}

#[test]
fn receive_multi_part_updates() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.trigger_partial_update_from_server(10, TAG1, VALUE1);
    assert_eq!(0, fixture.processor().num_update_responses());
    fixture.trigger_update_from_server(10, TAG2, VALUE2);
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |updates| {
        assert_eq!(2, updates.len());
        assert_eq!(hash_of(TAG1), updates[0].entity.client_tag_hash);
        assert_eq!(hash_of(TAG2), updates[1].entity.client_tag_hash);
    });
    fixture.trigger_update_from_server(10, TAG3, VALUE3);
    assert_eq!(2, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(1, |updates| {
        assert_eq!(1, updates.len());
        assert_eq!(hash_of(TAG3), updates[0].entity.client_tag_hash);
    });
}

#[test]
fn empty_updates() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.server_mut().set_progress_marker_token("token2");
    fixture.deliver_raw(&[]);
    assert_eq!(1, fixture.processor().num_update_responses());
    let expected = fixture.server().progress().encode();
    let actual = fixture
        .processor()
        .nth_update_state(0)
        .progress_marker()
        .encode();
    assert_eq!(expected, actual);
}

impl Fixture {
    /// `ProcessGetUpdatesResponse` with the given progress marker, without
    /// applying.
    pub fn process_raw_with_progress(
        &mut self,
        progress: &DataTypeProgressMarker,
        entities: &[&SyncEntity],
    ) {
        let context = self.server.context();
        let worker = self.worker_rc();
        worker.borrow_mut().process_get_updates_response(
            progress,
            &context,
            entities,
            &mut self.status_controller,
        );
    }

    /// `ResetWorker()`: the worker is destroyed, and disconnects its processor.
    pub fn reset_worker(&mut self) {
        self.worker = None;
    }

    /// `InitializeCommitOnly(data_type)`: a commit-only type, with no progress
    /// marker.
    pub fn initialize_commit_only(&mut self, data_type: DataType) {
        self.server = SingleTypeMockServer::new(data_type);
        let initial_state = DataTypeState {
            initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
            ..Default::default()
        };
        self.initialize_with_state(data_type, &initial_state);
    }

    /// `DoSuccessfulCommit(std::move(contribution))`: the server commits the
    /// contribution's message.
    pub fn commit_contribution(&mut self, contribution: &mut CommitContributionImpl) {
        let mut message = ClientToServerMessage::default();
        contribution.add_to_commit_message(&mut message);
        let response = self.server.do_successful_commit(&message);
        contribution.process_commit_response(&response, &mut self.status_controller);
    }

    /// `DoCommitFailure()`: the contribution fails with a network error.
    pub fn do_commit_failure(&mut self) {
        let contribution = self.worker().get_contribution(usize::MAX, usize::MAX);
        let mut contribution = contribution.expect("the worker has something to commit");
        contribution.process_commit_failure(SyncCommitError::NetworkError);
    }
}

#[test]
fn disconnect_processor_from_sync_test() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    assert!(!fixture.processor().is_disconnected());
    fixture.reset_worker();
    assert!(fixture.processor().is_disconnected());
}

#[test]
fn recreate_deleted_entity() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    let request = fixture.generate_delete_request(TAG1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert!(fixture
        .server()
        .last_committed_entity(&hash_of(TAG1))
        .deleted());
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert!(!fixture
        .server()
        .last_committed_entity(&hash_of(TAG1))
        .deleted());
}

#[test]
fn commit_only() {
    let mut fixture = Fixture::new();
    let data_type = DataType::UserEvents;
    let histogram_name = get_entity_change_histogram_name_for_test(data_type);
    fixture.initialize_commit_only(data_type);
    let id: i64 = 123_456_789;
    let specifics = EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::UserEvent(
            UserEventSpecifics {
                event_time_usec: Some(id),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    let request = fixture.generate_commit_request_for_hash(&hash_of(TAG1), &specifics);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(1, fixture.server().num_commit_messages());
    assert_eq!(1, commit_entries_count(&fixture, 0));
    let entity = fixture
        .server()
        .nth_commit_message(0)
        .commit
        .as_ref()
        .expect("a commit")
        .entries[0]
        .clone();
    assert!(entity.folder.is_none());
    assert!(entity.ctime.is_some());
    assert!(entity.deleted.is_some());
    assert!(entity.mtime.is_some());
    assert!(entity.version.is_some());
    assert!(entity.name.is_some());
    assert!(entity.id_string.is_some());
    match entity
        .specifics
        .as_ref()
        .and_then(|s| s.specifics_variant.as_ref())
    {
        Some(EntitySpecifics_SpecificsVariantOneof::UserEvent(event)) => {
            assert_eq!(Some(id), event.event_time_usec);
        }
        _ => panic!("the specifics must be user events"),
    }
    assert_eq!(
        1,
        fixture
            .histograms()
            .count(&histogram_name, DataTypeEntityChange::LocalCreation as i64)
    );
    assert_eq!(
        0,
        fixture
            .histograms()
            .count(&histogram_name, DataTypeEntityChange::LocalDeletion as i64)
    );
    assert_eq!(1, fixture.processor().num_commit_responses());
    assert_eq!(1, fixture.processor().nth_commit_response(0).len());
    assert!(fixture.processor().has_commit_response(&hash_of(TAG1)));
    let commit_response = fixture.processor().commit_response(&hash_of(TAG1));
    assert_eq!(hash_of(TAG1), commit_response.client_tag_hash);
    assert!(!commit_response.specifics_hash.is_empty());
}

#[test]
fn should_propagate_commit_failure() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.do_commit_failure();
    assert_eq!(1, fixture.processor().num_commit_failures());
    assert_eq!(0, fixture.processor().num_commit_responses());
}

#[test]
fn should_keep_gc_directive_during_sync_cycle() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture
        .server_mut()
        .set_return_gc_directive_version_watermark(true);
    fixture.trigger_partial_update_from_server(10, TAG1, VALUE1);
    fixture
        .server_mut()
        .set_return_gc_directive_version_watermark(false);
    fixture.trigger_empty_update_from_server();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture
        .processor()
        .with_nth_update_response(0, |list| assert_eq!(1, list.len()));
    assert!(fixture
        .processor()
        .nth_gc_directive(0)
        .has_version_watermark());
    fixture.trigger_empty_update_from_server();
    assert_eq!(2, fixture.processor().num_update_responses());
    fixture
        .processor()
        .with_nth_update_response(1, |list| assert_eq!(0, list.len()));
    assert!(!fixture
        .processor()
        .nth_gc_directive(1)
        .has_version_watermark());
}

#[test]
fn should_clean_up_pending_updates_on_gc_directive() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture
        .server_mut()
        .set_return_gc_directive_version_watermark(true);
    fixture.trigger_partial_update_from_server(10, TAG1, VALUE1);
    fixture
        .server_mut()
        .set_return_gc_directive_version_watermark(true);
    fixture.trigger_partial_update_from_server_two(10, TAG2, VALUE2, TAG3, VALUE3);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |list| {
        // The C++ test expects these two, in any order.
        assert_eq!(2, list.len());
        let tags: Vec<&ClientTagHash> = list
            .iter()
            .map(|update| &update.entity.client_tag_hash)
            .collect();
        assert!(tags.contains(&&hash_of(TAG2)));
        assert!(tags.contains(&&hash_of(TAG3)));
    });
    assert!(fixture
        .processor()
        .nth_gc_directive(0)
        .has_version_watermark());
}

#[test]
fn should_ignore_collaboration_gc_for_non_shared_types() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let entity = fixture.server_mut().update_from_server(
        10,
        &hash_of(TAG1),
        &generate_specifics(TAG1, VALUE1),
    );
    let mut progress_marker = fixture.server().progress();
    progress_marker
        .gc_directive
        .get_or_insert_with(Default::default)
        .collaboration_gc
        .get_or_insert_with(Default::default)
        .active_collaboration_ids
        .push("active_collaboration".to_owned());
    fixture.process_raw_with_progress(&progress_marker, &[&entity]);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(0, |list| {
        assert_eq!(1, list.len());
        assert_eq!(hash_of(TAG1), list[0].entity.client_tag_hash);
    });
    assert!(fixture
        .processor()
        .nth_gc_directive(0)
        .collaboration_gc
        .is_none());
    assert!(!fixture
        .processor()
        .nth_gc_directive(0)
        .has_version_watermark());

    let entity2 = fixture.server_mut().update_from_server(
        10,
        &hash_of(TAG2),
        &generate_specifics(TAG2, VALUE2),
    );
    let mut progress_with_watermark = fixture.server().progress();
    let gc = progress_with_watermark
        .gc_directive
        .get_or_insert_with(Default::default);
    gc.version_watermark = Some(123);
    gc.collaboration_gc
        .get_or_insert_with(Default::default)
        .active_collaboration_ids
        .push("active_collaboration".to_owned());
    fixture.process_raw_with_progress(&progress_with_watermark, &[&entity2]);
    fixture.apply_updates();
    assert_eq!(2, fixture.processor().num_update_responses());
    fixture.processor().with_nth_update_response(1, |list| {
        assert_eq!(1, list.len());
        assert_eq!(hash_of(TAG2), list[0].entity.client_tag_hash);
    });
    assert!(fixture
        .processor()
        .nth_gc_directive(1)
        .has_version_watermark());
    assert!(fixture
        .processor()
        .nth_gc_directive(1)
        .collaboration_gc
        .is_none());
}

/// `GenerateSpecifics` with the length of the encoded message, for the byte
/// limits of the contributions.
fn specifics_bytes(specifics: &EntitySpecifics) -> usize {
    specifics.encode().len()
}

#[test]
fn should_not_have_local_changes_on_successful_last_commit() {
    const MAX_ENTITIES: usize = 5;
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    assert!(!fixture.worker().has_local_changes());
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.worker().nudge_for_commit();
    assert!(fixture.worker().has_local_changes());
    let contribution = fixture.worker().get_contribution(MAX_ENTITIES, usize::MAX);
    let mut contribution = contribution.expect("a contribution");
    assert_eq!(1, contribution.get_num_entries());
    assert!(fixture.worker().has_local_changes());
    fixture.commit_contribution(contribution.as_mut());
    assert!(!fixture.worker().has_local_changes());
}

#[test]
fn should_have_local_changes_on_commit_failure() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    assert!(!fixture.worker().has_local_changes());
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.worker().nudge_for_commit();
    assert!(fixture.worker().has_local_changes());
    fixture.do_commit_failure();
    assert!(fixture.worker().has_local_changes());
}

#[test]
fn should_have_local_changes_on_successful_not_last_commit() {
    const MAX_ENTITIES: usize = 2;
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let specifics = EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(
            BookmarkSpecifics::default(),
        )),
        ..Default::default()
    };
    assert!(!fixture.worker().has_local_changes());
    let processor = fixture.processor().clone();
    processor.append_commit_request(&hash_of(TAG1), &specifics);
    processor.append_commit_request(&hash_of(TAG2), &specifics);
    processor.append_commit_request(&hash_of(TAG3), &specifics);
    fixture.worker().nudge_for_commit();
    assert!(fixture.worker().has_local_changes());
    let contribution = fixture.worker().get_contribution(MAX_ENTITIES, usize::MAX);
    let mut contribution = contribution.expect("a contribution");
    assert_eq!(MAX_ENTITIES, contribution.get_num_entries());
    fixture.commit_contribution(contribution.as_mut());
    assert!(fixture.worker().has_local_changes());
    fixture.do_successful_commit();
    assert!(!fixture.worker().has_local_changes());
}

#[test]
fn should_have_local_changes_when_nudged_while_in_flight() {
    const MAX_ENTITIES: usize = 5;
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    assert!(!fixture.worker().has_local_changes());
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.worker().nudge_for_commit();
    assert!(fixture.worker().has_local_changes());
    let contribution = fixture.worker().get_contribution(MAX_ENTITIES, usize::MAX);
    let mut contribution = contribution.expect("a contribution");
    assert_eq!(1, contribution.get_num_entries());
    let request = fixture.generate_commit_request(TAG2, VALUE2);
    fixture.processor().set_commit_request(request);
    fixture.worker().nudge_for_commit();
    assert!(fixture.worker().has_local_changes());
    fixture.commit_contribution(contribution.as_mut());
    assert!(fixture.worker().has_local_changes());
    fixture.do_successful_commit();
    assert!(!fixture.worker().has_local_changes());
}

#[test]
fn should_not_have_local_changes_when_contributed_max_entities() {
    const MAX_ENTITIES: usize = 2;
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    assert!(!fixture.worker().has_local_changes());
    let processor = fixture.processor().clone();
    processor.append_commit_request(&hash_of(TAG1), &generate_specifics(TAG1, VALUE1));
    processor.append_commit_request(&hash_of(TAG2), &generate_specifics(TAG2, VALUE2));
    fixture.worker().nudge_for_commit();
    assert!(fixture.worker().has_local_changes());
    let contribution = fixture.worker().get_contribution(MAX_ENTITIES, usize::MAX);
    let mut contribution = contribution.expect("a contribution");
    assert_eq!(MAX_ENTITIES, contribution.get_num_entries());
    fixture.commit_contribution(contribution.as_mut());
    assert!(!fixture.worker().has_local_changes());
}

#[test]
fn should_limit_contribution_by_max_bytes() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let specifics1 = generate_specifics(TAG1, VALUE1);
    let specifics2 = generate_specifics(TAG2, VALUE2);
    let specifics3 = generate_specifics(TAG3, VALUE3);
    let two_entries_bytes = specifics_bytes(&specifics1) + specifics_bytes(&specifics2);
    let processor = fixture.processor().clone();
    processor.append_commit_request(&hash_of(TAG1), &specifics1);
    processor.append_commit_request(&hash_of(TAG2), &specifics2);
    processor.append_commit_request(&hash_of(TAG3), &specifics3);
    fixture.worker().nudge_for_commit();
    let contribution = fixture.worker().get_contribution(10, two_entries_bytes);
    let mut contribution = contribution.expect("a contribution");
    assert_eq!(2, contribution.get_num_entries());
    assert_eq!(
        two_entries_bytes,
        contribution.get_post_encryption_specifics_byte_size()
    );
    fixture.commit_contribution(contribution.as_mut());
    assert!(fixture.worker().has_local_changes());
    let contribution = fixture.worker().get_contribution(10, two_entries_bytes);
    let mut contribution = contribution.expect("a contribution");
    assert_eq!(1, contribution.get_num_entries());
    assert_eq!(
        specifics_bytes(&specifics3),
        contribution.get_post_encryption_specifics_byte_size()
    );
    fixture.commit_contribution(contribution.as_mut());
    assert!(!fixture.worker().has_local_changes());
}

#[test]
fn should_commit_single_oversized_entry() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let specifics1 = generate_specifics(TAG1, VALUE1);
    let specifics2 = generate_specifics(TAG2, VALUE2);
    assert!(specifics_bytes(&specifics1) > 1);
    let processor = fixture.processor().clone();
    processor.append_commit_request(&hash_of(TAG1), &specifics1);
    processor.append_commit_request(&hash_of(TAG2), &specifics2);
    fixture.worker().nudge_for_commit();
    let contribution = fixture.worker().get_contribution(10, 1);
    let mut contribution = contribution.expect("a contribution");
    assert_eq!(1, contribution.get_num_entries());
    fixture.commit_contribution(contribution.as_mut());
    assert!(fixture.worker().has_local_changes());
    let contribution = fixture.worker().get_contribution(10, 1);
    let mut contribution = contribution.expect("a contribution");
    assert_eq!(1, contribution.get_num_entries());
    fixture.commit_contribution(contribution.as_mut());
    assert!(!fixture.worker().has_local_changes());
}

/// Port of the `DataTypeWorkerPopulateUpdateResponseDataTest` cases that do
/// not encrypt anything. The three cases that decrypt with the fake
/// cryptographer are not ported yet.
mod populate_update_response_data_tests {
    use super::*;
    use chromium_base::strings::hex_encode;
    use chromium_proto::components::sync::protocol::autofill_specifics::{
        AutofillWalletSpecifics, AutofillWalletSpecifics_WalletInfoType,
    };
    use chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics;
    use chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics;
    use components_sync_s7::base::unique_position::UniquePosition;
    use third_party_api::Decompressor;

    /// The positions of the tests are not compressed.
    struct NoDecompressor;

    impl Decompressor for NoDecompressor {
        fn decompress(&self, _data: &[u8], _max_size: usize) -> Option<Vec<u8>> {
            None
        }
    }

    /// `DataTypeWorker::PopulateUpdateResponseData` with no keys.
    fn populate(
        data_type: DataType,
        entity: &SyncEntity,
    ) -> (DecryptionStatus, UpdateResponseData) {
        let mut response = UpdateResponseData::default();
        let status = populate_update_response_data(
            &Histograms::default(),
            &NoKeysCryptographer,
            &ReferenceSha1Primitives,
            data_type,
            entity,
            &mut response,
        );
        (status, response)
    }

    /// The specifics of a bookmark, with `guid` when it is not empty.
    fn bookmark_entity_specifics(guid: Option<&str>) -> EntitySpecifics {
        EntitySpecifics {
            specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(
                BookmarkSpecifics {
                    guid: guid.map(str::to_owned),
                    ..Default::default()
                },
            )),
            ..Default::default()
        }
    }

    /// The unique position of a bookmark of the update, decoded.
    fn bookmark_unique_position(data: &EntityData) -> UniquePosition {
        UniquePosition::from_proto(
            &NoDecompressor,
            &data
                .specifics
                .bookmark()
                .unique_position
                .clone()
                .unwrap_or_default(),
        )
    }

    /// A fresh random-suffix position, as the C++ tests build it.
    fn initial_proto_position(
    ) -> chromium_proto::components::sync::protocol::unique_position::UniquePosition {
        UniquePosition::initial_position(&UniquePosition::random_suffix()).to_proto()
    }

    /// Whether `text` is a lowercase UUID in the canonical 8-4-4-4-12 form.
    fn is_lowercase_uuid(text: &str) -> bool {
        let groups: Vec<&str> = text.split('-').collect();
        let lengths = [8, 4, 4, 4, 12];
        groups.len() == 5
            && groups.iter().zip(lengths).all(|(group, length)| {
                group.len() == length
                    && group
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            })
    }

    #[test]
    fn non_bookmark_nor_wallet_succeeds() {
        let entity = SyncEntity {
            id_string: Some("SomeID".to_owned()),
            parent_id_string: Some("ParentID".to_owned()),
            folder: Some(false),
            version: Some(1),
            client_tag_hash: Some("CLIENT_TAG".to_owned()),
            server_defined_unique_tag: Some("SERVER_TAG".to_owned()),
            deleted: Some(false),
            specifics: Some(generate_specifics(TAG1, VALUE1)),
            ..Default::default()
        };
        let (status, response) = populate(DataType::Preferences, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        let data = &response.entity;
        assert!(!data.id.is_empty());
        assert!(!data.legacy_parent_id.is_empty());
        assert_eq!(b"CLIENT_TAG", data.client_tag_hash.value());
        assert_eq!("SERVER_TAG", data.server_defined_unique_tag);
        assert!(!data.is_deleted());
        assert_eq!(TAG1, preference_name_of_specifics(&data.specifics));
        assert_eq!(
            Some(VALUE1.to_owned()),
            preference_value_of_specifics(&data.specifics)
        );
    }

    #[test]
    fn bookmark_tombstone() {
        let entity = SyncEntity {
            name: Some("tombstone".to_owned()),
            id_string: Some("SomeID".to_owned()),
            parent_id_string: Some("ParentID".to_owned()),
            folder: Some(false),
            unique_position: Some(initial_proto_position()),
            version: Some(1),
            server_defined_unique_tag: Some("SERVER_TAG".to_owned()),
            deleted: Some(true),
            specifics: Some(bookmark_entity_specifics(None)),
            ..Default::default()
        };
        let (status, response) = populate(DataType::Bookmarks, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert!(response.entity.is_deleted());
    }

    #[test]
    fn bookmark_with_unique_position_in_sync_entity() {
        let unique_position = UniquePosition::initial_position(&UniquePosition::random_suffix());
        let entity = SyncEntity {
            unique_position: Some(unique_position.to_proto()),
            client_tag_hash: Some("CLIENT_TAG".to_owned()),
            specifics: Some(bookmark_entity_specifics(None)),
            ..Default::default()
        };
        let (status, response) = populate(DataType::Bookmarks, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert!(bookmark_unique_position(&response.entity).equals(&unique_position));
    }

    #[test]
    fn bookmark_with_position_in_parent() {
        let entity = SyncEntity {
            position_in_parent: Some(5),
            client_tag_hash: Some("CLIENT_TAG".to_owned()),
            specifics: Some(bookmark_entity_specifics(None)),
            ..Default::default()
        };
        let (status, response) = populate(DataType::Bookmarks, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert!(bookmark_unique_position(&response.entity).is_valid());
    }

    #[test]
    fn bookmark_with_insert_after_item_id() {
        let entity = SyncEntity {
            insert_after_item_id: Some("ITEM_ID".to_owned()),
            client_tag_hash: Some("CLIENT_TAG".to_owned()),
            specifics: Some(bookmark_entity_specifics(None)),
            ..Default::default()
        };
        let (status, response) = populate(DataType::Bookmarks, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert!(bookmark_unique_position(&response.entity).is_valid());
    }

    #[test]
    fn bookmark_with_missing_position_falls_back_to_random() {
        let entity = SyncEntity {
            client_tag_hash: Some("CLIENT_TAG".to_owned()),
            specifics: Some(bookmark_entity_specifics(None)),
            ..Default::default()
        };
        let (status, response) = populate(DataType::Bookmarks, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert!(bookmark_unique_position(&response.entity).is_valid());
    }

    #[test]
    fn bookmark_with_guid() {
        // The C++ test takes random UUIDs. Any distinct values test the same.
        let guid1 = "3f2b1c0d-9e8f-4a7b-8c6d-5e4f3a2b1c0d";
        let guid2 = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
        let entity = SyncEntity {
            specifics: Some(bookmark_entity_specifics(Some(guid1))),
            originator_client_item_id: Some(guid2.to_owned()),
            unique_position: Some(initial_proto_position()),
            ..Default::default()
        };
        let (status, response) = populate(DataType::Bookmarks, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert_eq!(guid1, response.entity.specifics.bookmark().guid());
        assert_eq!(guid2, response.entity.originator_client_item_id);
    }

    #[test]
    fn bookmark_with_missing_guid() {
        let guid1 = "3f2b1c0d-9e8f-4a7b-8c6d-5e4f3a2b1c0d";
        let entity = SyncEntity {
            specifics: Some(bookmark_entity_specifics(None)),
            originator_client_item_id: Some(guid1.to_owned()),
            unique_position: Some(initial_proto_position()),
            ..Default::default()
        };
        let (status, response) = populate(DataType::Bookmarks, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert_eq!(guid1, response.entity.originator_client_item_id);
        assert_eq!(guid1, response.entity.specifics.bookmark().guid());
    }

    #[test]
    fn bookmark_with_missing_guid_and_invalid_ocii() {
        let invalid_ocii = "INVALID OCII";
        let entity = SyncEntity {
            specifics: Some(bookmark_entity_specifics(None)),
            originator_client_item_id: Some(invalid_ocii.to_owned()),
            unique_position: Some(initial_proto_position()),
            ..Default::default()
        };
        let (status, response) = populate(DataType::Bookmarks, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert_eq!(invalid_ocii, response.entity.originator_client_item_id);
        assert!(is_lowercase_uuid(
            response.entity.specifics.bookmark().guid()
        ));
    }

    /// Wallet specifics of the given type, with no client tag hash.
    fn wallet_entity_specifics(
        wallet_type: Option<AutofillWalletSpecifics_WalletInfoType>,
    ) -> EntitySpecifics {
        EntitySpecifics {
            specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::AutofillWallet(
                AutofillWalletSpecifics {
                    r#type: wallet_type,
                    ..Default::default()
                },
            )),
            ..Default::default()
        }
    }

    #[test]
    fn wallet_data_with_missing_client_tag_hash() {
        let entity = SyncEntity {
            specifics: Some(wallet_entity_specifics(Some(
                AutofillWalletSpecifics_WalletInfoType::POSTAL_ADDRESS,
            ))),
            ..Default::default()
        };
        let (status, response) = populate(DataType::AutofillWalletData, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert!(!response.entity.client_tag_hash.value().is_empty());
    }

    #[test]
    fn wallet_data_tombstone_with_missing_client_tag_hash() {
        let entity = SyncEntity {
            deleted: Some(true),
            specifics: Some(wallet_entity_specifics(None)),
            ..Default::default()
        };
        let (status, response) = populate(DataType::AutofillWalletData, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert!(response.entity.is_deleted());
        assert!(response.entity.client_tag_hash.value().is_empty());
    }

    #[test]
    fn wallet_data_including_client_tag_hash() {
        let tag_hash = ClientTagHash::from_unhashed(
            &ReferenceSha1Primitives,
            DataType::AutofillWalletData,
            b"12345",
        );
        let entity = SyncEntity {
            client_tag_hash: Some(String::from_utf8_lossy(tag_hash.value()).into_owned()),
            specifics: Some(wallet_entity_specifics(Some(
                AutofillWalletSpecifics_WalletInfoType::POSTAL_ADDRESS,
            ))),
            ..Default::default()
        };
        let (status, response) = populate(DataType::AutofillWalletData, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert_eq!(tag_hash.value(), response.entity.client_tag_hash.value());
    }

    #[test]
    fn webauthn_credential_with_legacy_client_tag_hash() {
        // The C++ test takes random bytes. Any 16 bytes test the same.
        let sync_id: Vec<u8> = (0u8..16)
            .map(|i| i.wrapping_mul(37).wrapping_add(200))
            .collect();
        let entity = SyncEntity {
            specifics: Some(EntitySpecifics {
                specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::WebauthnCredential(
                    WebauthnCredentialSpecifics {
                        sync_id: Some(sync_id.clone()),
                        ..Default::default()
                    },
                )),
                ..Default::default()
            }),
            client_tag_hash: Some(hex_encode(&sync_id)),
            ..Default::default()
        };
        let (status, response) = populate(DataType::WebauthnCredential, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert_eq!(
            ClientTagHash::from_unhashed(
                &ReferenceSha1Primitives,
                DataType::WebauthnCredential,
                &sync_id
            ),
            response.entity.client_tag_hash
        );
    }

    #[test]
    fn webauthn_credential_with_legacy_client_tag_hash_for_deletion() {
        let entity = SyncEntity {
            client_tag_hash: Some("7c37c66ec1f6febff2afc15638803a79".to_owned()),
            deleted: Some(true),
            ..Default::default()
        };
        let (status, response) = populate(DataType::WebauthnCredential, &entity);
        assert_eq!(DecryptionStatus::Success, status);
        assert_eq!(
            b"FCQMkPplvLlt4RPilbF12na9/AU=",
            response.entity.client_tag_hash.value()
        );
    }
}
