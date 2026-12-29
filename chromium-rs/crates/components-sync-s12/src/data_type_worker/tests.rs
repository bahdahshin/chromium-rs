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
    make_initial_data_type_state, test_histograms, FakeCryptographer, MockInvalidation,
    MockInvalidationTracker, MockNudgeHandler, NoKeysCryptographer, UnusedPrimitives,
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
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics;
use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics;
use chromium_proto::components::sync::protocol::password_specifics::{
    PasswordSpecifics, PasswordSpecificsData, PasswordSpecificsData_Notes,
    PasswordSpecificsData_Notes_Note, PasswordSpecificsMetadata,
};
use chromium_proto::components::sync::protocol::send_tab_to_self_specifics::{
    PageContext, ScrollPosition, SendTabToSelfSpecifics, TextFragmentData,
};
use chromium_proto::components::sync::protocol::sync::ClientToServerMessage;
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::wire::Message;
use components_sync_base_2::data_type::get_specifics_field_number_from_data_type;
use components_sync_base_2::data_type::{add_default_field_value, data_type_histogram_value};
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s10::engine::commit_contribution::CommitContribution;
use components_sync_s10::engine::commit_contribution_impl::CommitContributionImpl;
use components_sync_s10::engine::commit_queue::CommitQueue;
use components_sync_s2::engine::update_handler::UpdateHandler;
use components_sync_s3::engine::commit_contributor::CommitContributor;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::engine::cycle::entity_change_metric_recording::get_entity_change_histogram_name_for_test;
use components_sync_s3::engine::cycle::entity_change_metric_recording::DataTypeEntityChange;
use components_sync_s4::engine::cycle::status_controller::StatusController;
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitRequestDataList, SyncCommitError, UNCOMMITTED_VERSION,
};

use crate::test_support::{MockDataTypeProcessor, ReferenceSha1Primitives, SingleTypeMockServer};
use chromium_base::time::{Clock, TestClock, TimeDelta};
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
    /// `cryptographer_`: shared with the worker, so that the keys can change
    /// while the worker runs.
    cryptographer: Rc<FakeCryptographer>,
    /// `is_encrypted_type_`: whether the worker has access to the cryptographer.
    is_encrypted_type: bool,
    /// The mock time of the test. `FastForwardBy` moves it.
    clock: TestClock,
    /// `encryption_keys_count_`: the keys known so far, numbered from 1.
    encryption_keys_count: usize,
    /// `update_encryption_filter_index_`: the key of the incoming updates. Zero
    /// means no encryption.
    update_encryption_filter_index: usize,
}

impl Fixture {
    /// `DataTypeWorkerTest()`: a preferences worker that is not encrypted.
    pub fn new() -> Self {
        Self::with_data_type(DataType::Preferences)
    }

    /// `DataTypeWorkerTest(data_type, is_encrypted_type = true)`.
    pub fn with_encrypted_type(data_type: DataType) -> Self {
        Fixture {
            is_encrypted_type: true,
            ..Self::with_data_type(data_type)
        }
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
            cryptographer: Rc::new(FakeCryptographer::new()),
            is_encrypted_type: false,
            clock: TestClock::default(),
            encryption_keys_count: 0,
            update_encryption_filter_index: 0,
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
            Rc::new(self.clock.clone()) as Rc<dyn Clock>,
        );
        let worker = DataTypeWorker::new(
            data_type,
            state,
            Rc::clone(&self.cryptographer) as Rc<dyn Cryptographer>,
            Rc::new(ReferenceSha1Primitives),
            self.is_encrypted_type,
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
        let entity = self.filtered_update_from_server(version_offset, tag, value);
        self.deliver(&[&entity], true);
    }

    /// `TriggerTombstoneFromServer(version_offset, tag)`.
    pub fn trigger_tombstone_from_server(&mut self, version_offset: i64, tag: &str) {
        let hash = self.hash(tag);
        let mut entity = self.server.tombstone_from_server(version_offset, &hash);
        self.encrypt_entity_if_filtered(&mut entity);
        self.deliver(&[&entity], true);
    }

    /// `FastForwardBy(delta)`.
    pub fn fast_forward_by(&self, delta: TimeDelta) {
        self.clock.advance(delta);
    }

    /// `InitializeWithInvalidations()`: a saved state with one invalidation.
    pub fn initialize_with_invalidations(&mut self) {
        let initial_state = DataTypeState {
            progress_marker: Some(DataTypeProgressMarker {
                data_type_id: get_specifics_field_number_from_data_type(self.data_type),
                token: Some(b"some_saved_progress_token".to_vec()),
                ..Default::default()
            }),
            invalidations: vec![DataTypeState_Invalidation {
                hint: Some(b"loaded_hint_1".to_vec()),
                version: Some(1),
                ..Default::default()
            }],
            initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
            ..Default::default()
        };
        self.initialize_with_state(self.data_type, &initial_state);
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
        let entity = self.filtered_update_from_server(version_offset, tag, value);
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
        let entity1 = self.filtered_update_from_server(version_offset, tag1, value1);
        let entity2 = self.filtered_update_from_server(version_offset, tag2, value2);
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

/// Port of the `DataTypeWorkerPopulateUpdateResponseDataTest` cases.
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
        populate_with(&NoKeysCryptographer, data_type, entity)
    }

    /// `DataTypeWorker::PopulateUpdateResponseData` with the given cryptographer.
    fn populate_with(
        cryptographer: &dyn Cryptographer,
        data_type: DataType,
        entity: &SyncEntity,
    ) -> (DecryptionStatus, UpdateResponseData) {
        let mut response = UpdateResponseData::default();
        let status = populate_update_response_data(
            &Histograms::default(),
            cryptographer,
            &ReferenceSha1Primitives,
            data_type,
            entity,
            &mut response,
        );
        (status, response)
    }

    /// `EntitySpecifics` of `data_type` with the given encrypted payload.
    fn encrypted_entity_specifics(
        specifics_variant: EntitySpecifics_SpecificsVariantOneof,
        encrypted: EncryptedData,
    ) -> EntitySpecifics {
        EntitySpecifics {
            specifics_variant: Some(specifics_variant),
            encrypted: Some(encrypted),
            ..Default::default()
        }
    }

    /// `TEST(DataTypeWorkerPopulateUpdateResponseDataTest, EncryptedSpecificsWithMismatchedDataTypeFailsToDecrypt)`.
    #[test]
    fn encrypted_specifics_with_mismatched_data_type_fails_to_decrypt() {
        let cryptographer = FakeCryptographer::from_single_primary_key(&Fixture::nth_key_name(1));
        // Encrypt BOOKMARKS specifics inside an entity whose outer specifics claims
        // to be PREFERENCES.
        let bookmark = EntitySpecifics {
            specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(
                BookmarkSpecifics {
                    url: Some("http://www.example.com".to_owned()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        let mut encrypted = EncryptedData::default();
        assert!(cryptographer.encrypt(&bookmark, &mut encrypted));
        let entity = SyncEntity {
            specifics: Some(encrypted_entity_specifics(
                EntitySpecifics_SpecificsVariantOneof::Preference(PreferenceSpecifics::default()),
                encrypted,
            )),
            ..Default::default()
        };
        let (status, _) = populate_with(&cryptographer, DataType::Preferences, &entity);
        assert_eq!(DecryptionStatus::FailedToDecrypt, status);
    }

    /// `TEST(DataTypeWorkerPopulateUpdateResponseDataTest, EncryptedNonEntitySpecificsPayloadFailsToDecrypt)`:
    /// a payload that is not an `EntitySpecifics` is not accepted.
    #[test]
    fn encrypted_non_entity_specifics_payload_fails_to_decrypt() {
        let cryptographer = FakeCryptographer::from_single_primary_key(&Fixture::nth_key_name(1));
        // Encrypt a non-EntitySpecifics proto (e.g., PasswordSpecificsData) whose
        // fields would otherwise parse as unknown fields in EntitySpecifics.
        let password_data = PasswordSpecificsData {
            password_value: Some("secret".to_owned()),
            ..Default::default()
        };
        let mut encrypted = EncryptedData::default();
        assert!(cryptographer.encrypt(&password_data, &mut encrypted));
        let entity = SyncEntity {
            specifics: Some(encrypted_entity_specifics(
                EntitySpecifics_SpecificsVariantOneof::Preference(PreferenceSpecifics::default()),
                encrypted,
            )),
            ..Default::default()
        };
        let (status, _) = populate_with(&cryptographer, DataType::Preferences, &entity);
        assert_eq!(DecryptionStatus::FailedToDecrypt, status);
    }

    /// `TEST(DataTypeWorkerPopulateUpdateResponseDataTest, DoublyEncryptedSpecificsFailsToDecrypt)`.
    #[test]
    fn doubly_encrypted_specifics_fails_to_decrypt() {
        let cryptographer = FakeCryptographer::from_single_primary_key(&Fixture::nth_key_name(1));
        let mut inner_encrypted_payload = EncryptedData::default();
        assert!(cryptographer.encrypt(
            &generate_specifics(TAG1, VALUE1),
            &mut inner_encrypted_payload
        ));
        let inner_encrypted = EntitySpecifics {
            encrypted: Some(inner_encrypted_payload),
            ..Default::default()
        };
        let mut encrypted = EncryptedData::default();
        assert!(cryptographer.encrypt(&inner_encrypted, &mut encrypted));
        let entity = SyncEntity {
            specifics: Some(encrypted_entity_specifics(
                EntitySpecifics_SpecificsVariantOneof::Preference(PreferenceSpecifics::default()),
                encrypted,
            )),
            ..Default::default()
        };
        let (status, _) = populate_with(&cryptographer, DataType::Preferences, &entity);
        assert_eq!(DecryptionStatus::FailedToDecrypt, status);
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

// Encryption of the `DataTypeWorkerTest` fixture: the keys of the fake
// cryptographer, and the encrypted updates that the server sends.
impl Fixture {
    /// `GetNthKeyName(n)`: the key names are `kEncryptionKeyNamePrefix` ("key")
    /// followed by the number.
    fn nth_key_name(n: usize) -> String {
        format!("key{n}")
    }

    /// `primary_encryption_key_name()`.
    pub fn primary_encryption_key_name(&self) -> String {
        self.cryptographer.get_primary_encryption_key_name()
    }

    /// `set_update_encryption_filter(n)`: the incoming updates are encrypted
    /// with the n-th key from now on. Zero means no encryption.
    pub fn set_update_encryption_filter(&mut self, n: usize) {
        self.update_encryption_filter_index = n;
    }

    /// `AddPendingKey()`: a new key arrives that cannot be decrypted yet, and
    /// the worker is told that its type is encrypted.
    pub fn add_pending_key(&mut self) {
        self.add_pending_key_without_enabling_encryption();
        if !self.is_encrypted_type && self.worker.is_some() {
            self.worker().enable_encryption();
        }
        self.is_encrypted_type = true;
    }

    /// `AddPendingKeyWithoutEnablingEncryption()`.
    pub fn add_pending_key_without_enabling_encryption(&mut self) {
        debug_assert!(
            self.encryption_keys_count == 0
                || self.primary_encryption_key_name()
                    == Self::nth_key_name(self.encryption_keys_count)
        );
        self.encryption_keys_count += 1;
        self.cryptographer.invalidate_primary_encryption_key();
        self.notify_cryptographer_change();
    }

    /// `DecryptPendingKey()`: the last pending key becomes usable, and the
    /// primary key.
    pub fn decrypt_pending_key(&mut self) {
        assert!(self.encryption_keys_count > 0);
        assert!(self.primary_encryption_key_name().is_empty());
        let last_key_name = Self::nth_key_name(self.encryption_keys_count);
        self.cryptographer.add_encryption_key(&last_key_name);
        self.cryptographer
            .select_primary_encryption_key(&last_key_name);
        self.notify_cryptographer_change();
    }

    /// `worker()->OnCryptographerChange()`, when there is a worker.
    fn notify_cryptographer_change(&self) {
        if let Some(worker) = &self.worker {
            worker.borrow_mut().on_cryptographer_change();
        }
    }

    /// `EncryptUpdateWithNthKey(n, specifics)`: replaces `specifics` by the
    /// encrypted form, with the data type's field set.
    pub fn encrypt_update_with_nth_key(&self, n: usize, specifics: &mut EntitySpecifics) {
        let plaintext = specifics.encode();
        *specifics = EntitySpecifics::default();
        add_default_field_value(self.data_type, specifics);
        let mut encrypted = EncryptedData::default();
        FakeCryptographer::from_single_primary_key(&Self::nth_key_name(n))
            .encrypt_string(&plaintext, &mut encrypted);
        specifics.encrypted = Some(encrypted);
    }

    /// The update of `tag` that the server sends, encrypted with the update
    /// encryption filter if there is one.
    fn filtered_update_from_server(
        &mut self,
        version_offset: i64,
        tag: &str,
        value: &str,
    ) -> SyncEntity {
        let hash = self.hash(tag);
        let mut entity =
            self.server
                .update_from_server(version_offset, &hash, &generate_specifics(tag, value));
        self.encrypt_entity_if_filtered(&mut entity);
        entity
    }

    /// `entity->mutable_specifics()` encrypted by `EncryptUpdateWithNthKey`,
    /// if the update encryption filter is set.
    fn encrypt_entity_if_filtered(&self, entity: &mut SyncEntity) {
        if self.update_encryption_filter_index != 0 {
            let mut specifics = entity.specifics.take().unwrap_or_default();
            self.encrypt_update_with_nth_key(self.update_encryption_filter_index, &mut specifics);
            entity.specifics = Some(specifics);
        }
    }

    /// `server()->UpdateFromServer(version_offset, hash, specifics)`, for a
    /// hash that is not one of the tags of this fixture.
    fn server_update_for_hash(
        &mut self,
        version_offset: i64,
        hash: &ClientTagHash,
        specifics: &EntitySpecifics,
    ) -> SyncEntity {
        self.server
            .update_from_server(version_offset, hash, specifics)
    }
}

/// `TEST_F(DataTypeWorkerTest, ShouldLimitContributionByMaxBytesWithEncryptionOverhead)`:
/// with encryption, the byte limit of a contribution is scaled down by 3/4.
#[test]
fn should_limit_contribution_by_max_bytes_with_encryption_overhead() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let specifics1 = generate_specifics(TAG1, VALUE1);
    let specifics2 = generate_specifics(TAG2, VALUE2);
    assert!(specifics_bytes(&specifics1) >= 3);
    let max_bytes = specifics_bytes(&specifics1) + 1;
    let processor = fixture.processor().clone();
    processor.append_commit_request(&hash_of(TAG1), &specifics1);
    processor.append_commit_request(&hash_of(TAG2), &specifics2);
    fixture.worker().nudge_for_commit();

    // Without encryption, `max_bytes` (more than one entry's unencrypted size)
    // would gather both entries. With encryption enabled, the target size is
    // scaled down by 3/4 to account for the Base64 overhead, so the first entry
    // already reaches the scaled limit.
    let mut contribution = fixture
        .worker()
        .get_contribution(10, max_bytes)
        .expect("a contribution");
    assert_eq!(1, contribution.get_num_entries());
    fixture.commit_contribution(contribution.as_mut());
    assert!(fixture.worker().has_local_changes());

    let mut contribution = fixture
        .worker()
        .get_contribution(10, max_bytes)
        .expect("a contribution");
    assert_eq!(1, contribution.get_num_entries());
    fixture.commit_contribution(contribution.as_mut());
    assert!(!fixture.worker().has_local_changes());
}

/// `TEST_F(DataTypeWorkerTest, ReceiveUpdates_DuplicateOriginatorClientIdForDistinctOriginatorCacheGuids)`:
/// two updates with the same originator client item ID and different
/// originator cache GUIDs. This only happens for legacy bookmarks from before
/// 2015. Both updates go through.
#[test]
fn receive_updates_duplicate_originator_client_id_for_distinct_originator_cache_guids() {
    let originator_client_item_id = "1".to_owned();
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    // The C++ test takes random UUIDs. Only their inequality matters here.
    let entity1 = SyncEntity {
        id_string: Some("serverid1".to_owned()),
        specifics: Some(bookmark_specifics("http://url1")),
        originator_cache_guid: Some("2c1e6f0a-4d5b-4e7f-9a8b-0c1d2e3f4a5b".to_owned()),
        originator_client_item_id: Some(originator_client_item_id.clone()),
        ..Default::default()
    };
    let entity2 = SyncEntity {
        id_string: Some("serverid2".to_owned()),
        specifics: Some(bookmark_specifics("http://url2")),
        originator_cache_guid: Some("7a6b5c4d-3e2f-4a1b-8c9d-0e1f2a3b4c5d".to_owned()),
        originator_client_item_id: Some(originator_client_item_id),
        ..Default::default()
    };
    fixture.process_raw(&[&entity1, &entity2]);
    fixture.apply_updates();

    // Both updates should have made it through.
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        2,
        fixture
            .processor()
            .with_nth_update_response(0, |list| list.len())
    );
}

/// `TEST_F(DataTypeWorkerTest, EncryptedCommit)`.
#[test]
fn encrypted_commit() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    assert_eq!(0, fixture.processor().num_update_responses());

    // Init the Cryptographer, it'll cause the EKN to be pushed.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        fixture.primary_encryption_key_name(),
        fixture
            .processor()
            .nth_update_state(0)
            .encryption_key_name()
    );

    // Normal commit request stuff.
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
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
    let client_tag_hash = hash_of(TAG1);
    assert!(fixture.server().has_commit_entity(&client_tag_hash));
    let entity = fixture
        .server()
        .last_committed_entity(&client_tag_hash)
        .clone();

    let specifics = entity.specifics.as_ref().expect("specifics are sent");
    assert!(specifics.has_encrypted());
    // The title should be overwritten.
    assert_eq!("encrypted", entity.name());
    // The type should be set, but there should be no non-encrypted contents.
    assert!(specifics.has_preference());
    assert!(!specifics.preference().has_name());
    assert!(!specifics.preference().has_value());
}

/// `TEST_F(DataTypeWorkerTest, EncryptedDelete)`: commit of an encrypted
/// tombstone.
#[test]
fn encrypted_delete() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    assert_eq!(0, fixture.processor().num_update_responses());

    // Init the Cryptographer, it'll cause the EKN to be pushed.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        fixture.primary_encryption_key_name(),
        fixture
            .processor()
            .nth_update_state(0)
            .encryption_key_name()
    );

    // Normal commit request stuff.
    let request = fixture.generate_delete_request(TAG1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(1, fixture.server().num_commit_messages());
    let client_tag_hash = hash_of(TAG1);
    assert!(fixture.server().has_commit_entity(&client_tag_hash));
    let entity = fixture
        .server()
        .last_committed_entity(&client_tag_hash)
        .clone();
    let specifics = entity.specifics.as_ref().expect("specifics are sent");
    assert!(!specifics.has_encrypted());
    // The title should be overwritten.
    assert_eq!("encrypted", entity.name());
}

/// `TEST_F(DataTypeWorkerTest, EncryptionBlocksUpdates)`: updates are not
/// delivered to the processor while encryption is required but unavailable.
#[test]
fn encryption_blocks_updates() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();

    // Update encryption key name, should be blocked.
    fixture.add_pending_key();
    assert_eq!(0, fixture.processor().num_update_responses());

    // Receive an encrypted update with that new key, which we can't access.
    fixture.set_update_encryption_filter(1);
    fixture.trigger_update_from_server(10, TAG1, VALUE1);

    // At this point, the cryptographer does not have access to the key, so the
    // updates will be undecryptable. This should block all updates.
    assert_eq!(0, fixture.processor().num_update_responses());

    // Update local cryptographer, verify everything is pushed to processor.
    fixture.decrypt_pending_key();
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        fixture.server().progress().encode(),
        fixture
            .processor()
            .nth_update_state(0)
            .progress_marker
            .unwrap_or_default()
            .encode()
    );
}

/// `TEST_F(DataTypeWorkerTest, EncryptionBlocksCommits)`: local changes are not
/// committed while encryption is required but unavailable.
#[test]
fn encryption_blocks_commits() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.add_pending_key();

    // We know encryption is in use on this account, but don't have the necessary
    // encryption keys. The worker should refuse to commit.
    fixture.worker().nudge_for_commit();
    assert_eq!(0, fixture.nudge_handler().get_num_commit_nudges());
    assert!(!fixture.will_commit());

    // Once the cryptographer is returned to a normal state, we should be able to
    // commit again.
    fixture.decrypt_pending_key();
    assert_eq!(1, fixture.nudge_handler().get_num_commit_nudges());

    // Verify the committed entity was properly encrypted.
    let request = fixture.generate_commit_request(TAG1, VALUE1);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(1, fixture.server().num_commit_messages());
    let client_tag_hash = hash_of(TAG1);
    assert!(fixture.server().has_commit_entity(&client_tag_hash));
    let entity = fixture
        .server()
        .last_committed_entity(&client_tag_hash)
        .clone();
    let specifics = entity.specifics.as_ref().expect("specifics are sent");
    assert!(specifics.has_encrypted());
    assert_eq!("encrypted", entity.name());
    assert!(specifics.has_preference());
    assert!(!specifics.preference().has_name());
    assert!(!specifics.preference().has_value());
}

/// `TEST_F(DataTypeWorkerTest, ReceiveDecryptableEntities)`.
#[test]
fn receive_decryptable_entities() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();

    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // First, receive an unencrypted entry.
    fixture.trigger_update_from_server(10, TAG1, VALUE1);

    // Test some basic properties regarding the update.
    let hash1 = hash_of(TAG1);
    assert!(fixture.processor().has_update_response(&hash1));
    let (name, value, key_name) = fixture.processor().with_update_response(&hash1, |update| {
        (
            update.entity.specifics.preference().name().to_owned(),
            update.entity.specifics.preference().value().to_owned(),
            update.encryption_key_name.clone(),
        )
    });
    assert_eq!(TAG1, name);
    assert_eq!(VALUE1, value);
    assert!(key_name.is_empty());

    // Set received updates to be encrypted using the new nigori.
    fixture.set_update_encryption_filter(1);

    // This next update will be encrypted.
    fixture.trigger_update_from_server(10, TAG2, VALUE2);

    // Test its basic features and the value of encryption_key_name.
    let hash2 = hash_of(TAG2);
    assert!(fixture.processor().has_update_response(&hash2));
    let (name, value, key_name) = fixture.processor().with_update_response(&hash2, |update| {
        (
            update.entity.specifics.preference().name().to_owned(),
            update.entity.specifics.preference().value().to_owned(),
            update.encryption_key_name.clone(),
        )
    });
    assert_eq!(TAG2, name);
    assert_eq!(VALUE2, value);
    assert!(!key_name.is_empty());
}

/// `TEST_F(DataTypeWorkerTest, ReceiveDecryptableEntitiesShouldWaitTillKeyArrives)`:
/// the worker keeps the entities until the decryption key arrives.
#[test]
fn receive_decryptable_entities_should_wait_till_key_arrives() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();

    // This next update will be encrypted using the second key.
    fixture.set_update_encryption_filter(2);
    fixture.trigger_update_from_server(10, TAG1, VALUE1);

    // Worker cannot decrypt it.
    let hash1 = hash_of(TAG1);
    assert!(!fixture.processor().has_update_response(&hash1));

    // Allow the cryptographer to decrypt using the first key.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Worker still cannot decrypt it.
    assert!(!fixture.processor().has_update_response(&hash1));

    // Allow the cryptographer to decrypt using the second key.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // The worker can now decrypt the update and forward it to the processor.
    assert!(fixture.processor().has_update_response(&hash1));
}

/// `TEST_F(DataTypeWorkerTest, InitializeWithCryptographer)`: a cryptographer
/// that is ready at startup tells the processor about the encryption key.
#[test]
fn initialize_with_cryptographer() {
    let mut fixture = Fixture::new();
    // Set up some encryption state.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Then initialize.
    fixture.normal_initialize();

    // The worker should tell the model thread about encryption as soon as
    // possible, so that it will have the chance to re-encrypt local data if
    // necessary.
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        fixture.primary_encryption_key_name(),
        fixture
            .processor()
            .nth_update_state(0)
            .encryption_key_name()
    );
}

/// `TEST_F(DataTypeWorkerTest, InitializeWithPendingCryptographer)`.
#[test]
fn initialize_with_pending_cryptographer() {
    let mut fixture = Fixture::new();
    // Only add a pending key, cryptographer will not be ready.
    fixture.add_pending_key();

    // Then initialize.
    fixture.normal_initialize();

    // Shouldn't be informed of the EKN, since there's a pending key.
    assert_eq!(0, fixture.processor().num_update_responses());

    // Init the cryptographer, it'll push the EKN.
    fixture.decrypt_pending_key();
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        fixture.primary_encryption_key_name(),
        fixture
            .processor()
            .nth_update_state(0)
            .encryption_key_name()
    );
}

/// `TEST_F(DataTypeWorkerTest, FirstInitializeWithCryptographer)`.
#[test]
fn first_initialize_with_cryptographer() {
    let mut fixture = Fixture::new();
    // Set up a Cryptographer that's good to go.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Initialize with initial sync done to false.
    fixture.first_initialize();

    // Shouldn't be informed of the EKN, since normal activation will drive this.
    assert_eq!(0, fixture.processor().num_update_responses());

    // Now perform first sync and make sure the EKN makes it.
    fixture.trigger_type_root_update_from_server();
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        fixture.primary_encryption_key_name(),
        fixture
            .processor()
            .nth_update_state(0)
            .encryption_key_name()
    );
}

/// `TEST_F(DataTypeWorkerTest, CryptographerDuringInitialization)`.
#[test]
fn cryptographer_during_initialization() {
    let mut fixture = Fixture::new();
    // Initialize with initial sync done to false.
    fixture.first_initialize();

    // Set up the Cryptographer logic after initialization but before first sync.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Shouldn't be informed of the EKN, since normal activation will drive this.
    assert_eq!(0, fixture.processor().num_update_responses());

    // Now perform first sync and make sure the EKN makes it.
    fixture.trigger_type_root_update_from_server();
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        fixture.primary_encryption_key_name(),
        fixture
            .processor()
            .nth_update_state(0)
            .encryption_key_name()
    );
}

/// `TEST_F(DataTypeWorkerTest, ReceiveUndecryptableEntries)`: updates that are
/// undecryptable at first are delivered once decryption becomes possible.
#[test]
fn receive_undecryptable_entries() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();

    // Receive a new foreign encryption key that we can't decrypt.
    fixture.add_pending_key();

    // Receive an encrypted update with that new key, which we can't access.
    fixture.set_update_encryption_filter(1);
    fixture.trigger_update_from_server(10, TAG1, VALUE1);

    // At this point, the cryptographer does not have access to the key, so the
    // updates will be undecryptable. This will block all updates.
    assert_eq!(0, fixture.processor().num_update_responses());

    // The update should indicate that the cryptographer is ready.
    fixture.decrypt_pending_key();
    assert_eq!(1, fixture.processor().num_update_responses());
    let hash1 = hash_of(TAG1);
    assert!(fixture.processor().has_update_response(&hash1));
    let (name, value, key_name) = fixture.processor().with_update_response(&hash1, |update| {
        (
            update.entity.specifics.preference().name().to_owned(),
            update.entity.specifics.preference().value().to_owned(),
            update.encryption_key_name.clone(),
        )
    });
    assert_eq!(TAG1, name);
    assert_eq!(VALUE1, value);
    assert_eq!(fixture.primary_encryption_key_name(), key_name);
}

/// `TEST_F(DataTypeWorkerTest, OverwriteUndecryptableUpdateWithDecryptableOne)`.
#[test]
fn overwrite_undecryptable_update_with_decryptable_one() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();

    // The cryptographer can decrypt data encrypted with key 1.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // The worker receives an update encrypted with an unknown key 2.
    fixture.set_update_encryption_filter(2);
    fixture.trigger_update_from_server(10, TAG1, VALUE1);

    // The data can't be decrypted yet.
    let hash1 = hash_of(TAG1);
    assert!(!fixture.processor().has_update_response(&hash1));

    // The server sends an update for the same server id now encrypted with key 1.
    fixture.set_update_encryption_filter(1);
    fixture.trigger_update_from_server(10, TAG1, VALUE1);

    // The previous undecryptable update should be overwritten, unblocking the
    // worker.
    assert!(fixture.processor().has_update_response(&hash1));
}

/// `TEST_F(DataTypeWorkerTest, ReceiveCorruptEncryption)`: corrupted encrypted
/// updates are dropped.
#[test]
fn receive_corrupt_encryption() {
    // Initialize the worker with basic encryption state.
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Manually create an update.
    let hash1 = hash_of(TAG1);
    let mut entity = SyncEntity {
        client_tag_hash: Some(fixture.hash_text(TAG1)),
        id_string: Some("SomeID".to_owned()),
        version: Some(1),
        ctime: Some(1000),
        mtime: Some(1001),
        name: Some("encrypted".to_owned()),
        deleted: Some(false),
        ..Default::default()
    };
    // Encrypt it.
    let mut specifics = generate_specifics(TAG1, VALUE1);
    fixture.encrypt_update_with_nth_key(1, &mut specifics);
    entity.specifics = Some(specifics);
    // Replace a few bytes to corrupt it.
    let blob = entity
        .specifics
        .as_mut()
        .and_then(|specifics| specifics.encrypted.as_mut())
        .and_then(|encrypted| encrypted.blob.as_mut())
        .expect("the update is encrypted");
    blob.replace_range(0..4, "xyz!");

    // If a corrupt update could trigger a crash, this is where it would happen.
    fixture.deliver_raw(&[&entity]);
    assert!(!fixture.processor().has_update_response(&hash1));

    // Deliver a non-corrupt update to see if everything still works.
    fixture.set_update_encryption_filter(1);
    fixture.trigger_update_from_server(10, TAG1, VALUE1);
    assert!(fixture.processor().has_update_response(&hash1));
}

/// `TEST_F(DataTypeWorkerTest, DecryptUpdateIfPossibleDespiteEncryptionDisabled)`:
/// see crbug.com/1178418.
#[test]
fn decrypt_update_if_possible_despite_encryption_disabled() {
    let mut fixture = Fixture::new();
    // Make key 1 available to the underlying cryptographer without actually
    // enabling encryption for the worker.
    fixture.add_pending_key_without_enabling_encryption();
    fixture.decrypt_pending_key();
    fixture.normal_initialize();
    assert!(!fixture.worker().is_encryption_enabled_for_test());

    // Send an update encrypted with the known key.
    let mut specifics = generate_specifics(TAG1, VALUE1);
    fixture.encrypt_update_with_nth_key(1, &mut specifics);
    let update = SyncEntity {
        id_string: Some("1".to_owned()),
        specifics: Some(specifics),
        ..Default::default()
    };
    fixture.process_raw(&[&update]);
    fixture.apply_updates();

    // Even though encryption is disabled for this worker, it should decrypt the
    // update and pass it on to the processor.
    assert!(!fixture.worker().block_for_encryption());
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        1,
        fixture
            .processor()
            .with_nth_update_response(0, |list| list.len())
    );
}

/// `TEST_F(DataTypeWorkerTest, ReceiveEncryptedEntitiesWithMismatchedDataType)`:
/// an encrypted update of another type waits for its key, then fails to decrypt.
#[test]
fn receive_encrypted_entities_with_mismatched_data_type() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    let decryption_pending = "Sync.DataTypeUpdateDrop.DecryptionPending";
    let failed_to_decrypt = "Sync.DataTypeUpdateDrop.FailedToDecrypt";
    let preferences_value = data_type_histogram_value(DataType::Preferences) as i64;

    let mut encrypted_specifics = EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(
            BookmarkSpecifics {
                url: Some("http://www.example.com".to_owned()),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    fixture.encrypt_update_with_nth_key(1, &mut encrypted_specifics);

    // Receive an encrypted update with a key that is not yet known.
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    // No updates should have reached the processor and worker is blocked for
    // encryption because the cryptographer isn't ready yet.
    assert!(!fixture.processor().has_update_response(&hash1));
    assert!(fixture.worker().block_for_encryption());
    assert_eq!(
        vec![preferences_value],
        fixture.histograms().samples(decryption_pending)
    );

    // Allow the cryptographer to decrypt using the first key.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Still, no updates should have reached the processor and worker is NOT
    // blocked for encryption anymore.
    assert!(!fixture.processor().has_update_response(&hash1));
    assert!(!fixture.worker().block_for_encryption());

    // Receiving another mismatched-type entity when the key is already known
    // should immediately fail decryption and record FailedToDecrypt.
    let hash2 = hash_of(TAG2);
    let entity2 = fixture.server_update_for_hash(10, &hash2, &encrypted_specifics);
    fixture.process_raw(&[&entity2]);
    fixture.apply_updates();

    assert!(!fixture.processor().has_update_response(&hash2));
    assert!(!fixture.worker().block_for_encryption());
    assert_eq!(
        vec![preferences_value],
        fixture.histograms().samples(failed_to_decrypt)
    );
}

/// `TEST_F(DataTypeWorkerTest, IgnoreUpdatesEncryptedWithKeysMissingForTooLong)`:
/// after three GetUpdates, the updates of a missing key stop blocking.
#[test]
fn ignore_updates_encrypted_with_keys_missing_for_too_long() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();

    // Send an update encrypted with a key that shall remain unknown.
    fixture.set_update_encryption_filter(1);
    fixture.trigger_update_from_server(10, TAG1, VALUE1);

    // The undecryptable update has been around for only 1 GetUpdates, so the
    // worker is still blocked.
    assert!(fixture.worker().block_for_encryption());

    // Send a second GetUpdates.
    fixture.trigger_empty_update_from_server();

    // The undecryptable update has been around for only 2 GetUpdates, so the
    // worker is still blocked.
    assert!(fixture.worker().block_for_encryption());

    // Send a third GetUpdates, reaching the threshold.
    fixture.trigger_empty_update_from_server();

    // The undecryptable update should have been dropped and the worker is no
    // longer blocked.
    assert!(!fixture.worker().block_for_encryption());

    // From now on, incoming updates encrypted with the missing key don't block
    // the worker.
    fixture.trigger_update_from_server(10, TAG2, VALUE2);
    assert!(!fixture.worker().block_for_encryption());
}

/// `BuildInvalidation(version, payload)`.
fn build_invalidation(version: i64, payload: &str) -> Box<dyn SyncInvalidation> {
    MockInvalidation::build(version, payload)
}

/// `BuildUnknownVersionInvalidation()`.
fn build_unknown_version_invalidation() -> Box<dyn SyncInvalidation> {
    MockInvalidation::build_unknown_version()
}

/// `CollectPendingInvalidations` into a new `GetUpdateTriggers`.
fn collect_triggers(fixture: &Fixture) -> GetUpdateTriggers {
    let mut trigger = GetUpdateTriggers::default();
    fixture.worker().collect_pending_invalidations(&mut trigger);
    trigger
}

/// `TEST_F(DataTypeWorkerTest, LoadPersistedInvalidations)`.
#[test]
fn load_persisted_invalidations() {
    let mut fixture = Fixture::new();
    fixture.initialize_with_invalidations();
    let trigger = collect_triggers(&fixture);
    assert_eq!(1, trigger.notification_hint.len());
    assert!(!trigger.notification_hint[0].is_empty());
}

/// `TEST_F(DataTypeWorkerTest, StoreInvalidationsCallCount)`: every incoming
/// invalidation is stored.
#[test]
fn store_invalidations_call_count() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    for i in 0..DataTypeWorker::MAX_PENDING_INVALIDATIONS + 2 {
        fixture
            .worker()
            .record_remote_invalidation(build_invalidation(i as i64 + 1, "hint"));
        assert_eq!(i + 1, fixture.processor().store_invalidations_call_count());
    }
}

/// `TEST_F(DataTypeWorkerTest, HintCoalescing)`: the management of invalidation
/// hints and of the GetUpdateTriggers fields.
#[test]
fn hint_coalescing() {
    // Easy case: record one hint.
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture
        .worker()
        .record_remote_invalidation(build_invalidation(1, "bm_hint_1"));
    let gu_trigger = collect_triggers(&fixture);
    assert_eq!(1, gu_trigger.notification_hint.len());
    assert_eq!("bm_hint_1", gu_trigger.notification_hint[0]);
    assert_ne!(Some(true), gu_trigger.client_dropped_hints);

    fixture
        .worker()
        .record_remote_invalidation(build_invalidation(2, "bm_hint_2"));
    let gu_trigger = collect_triggers(&fixture);
    assert_eq!(2, gu_trigger.notification_hint.len());
    // Expect the most hint recent is last in the list.
    assert_eq!("bm_hint_1", gu_trigger.notification_hint[0]);
    assert_eq!("bm_hint_2", gu_trigger.notification_hint[1]);
    assert_ne!(Some(true), gu_trigger.client_dropped_hints);
}

/// `TEST_F(DataTypeWorkerTest, DataTypeStateAfterApplyUpdates)`: the management
/// of pending invalidations and of the DataTypeState.
#[test]
fn data_type_state_after_apply_updates() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    fixture
        .worker()
        .record_remote_invalidation(build_invalidation(1, "bm_hint_1"));
    fixture
        .worker()
        .record_remote_invalidation(build_invalidation(2, "bm_hint_2"));
    fixture
        .worker()
        .record_remote_invalidation(build_invalidation(3, "bm_hint_3"));

    // A GetUpdates request is started (but doesn't finish yet). This causes
    // the existing invalidations to get marked as "processed".
    let gu_trigger = collect_triggers(&fixture);
    assert_eq!(
        vec!["bm_hint_1", "bm_hint_2", "bm_hint_3"],
        gu_trigger.notification_hint
    );
    assert_ne!(Some(true), gu_trigger.client_dropped_hints);

    // While the GetUpdates request is still ongoing, more invalidations come
    // in. These are marked as "unprocessed".
    fixture
        .worker()
        .record_remote_invalidation(build_invalidation(4, "unprocessed_hint_4"));
    fixture
        .worker()
        .record_remote_invalidation(build_invalidation(5, "unprocessed_hint_5"));

    // The GetUpdates request finishes. This should delete the processed
    // invalidations.
    fixture.fast_forward_by(TimeDelta::from_millis(1000));
    fixture.apply_updates();

    // Unprocessed invalidations after ApplyUpdates are in DataTypeState.
    let state = fixture.processor().nth_update_state(0);
    assert_eq!(2, state.invalidations.len());
    assert_eq!(
        b"unprocessed_hint_4".as_slice(),
        state.invalidations[0].hint.as_deref().unwrap_or_default()
    );
    assert_eq!(
        b"unprocessed_hint_5".as_slice(),
        state.invalidations[1].hint.as_deref().unwrap_or_default()
    );
    let latency_histogram = "Sync.NudgedUpdateLatency.PREFERENCE";
    assert_eq!(
        1,
        fixture
            .histograms()
            .count(latency_histogram, TimeDelta::from_millis(1000).in_millis())
    );
}

/// `TEST_F(DataTypeWorkerTest, DropHintsLocally_OneAtATime)`: invalidation hints
/// are dropped locally one at a time, when the buffer is full.
#[test]
fn drop_hints_locally_one_at_a_time() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();
    for i in 0..DataTypeWorker::MAX_PENDING_INVALIDATIONS {
        fixture
            .worker()
            .record_remote_invalidation(build_invalidation(i as i64, "hint"));
    }
    {
        let gu_trigger = collect_triggers(&fixture);
        assert_eq!(
            DataTypeWorker::MAX_PENDING_INVALIDATIONS,
            gu_trigger.notification_hint.len()
        );
        assert_ne!(Some(true), gu_trigger.client_dropped_hints);
    }

    // Force an overflow.
    fixture
        .worker()
        .record_remote_invalidation(build_invalidation(1000, "new_hint"));
    let gu_trigger = collect_triggers(&fixture);
    assert_eq!(Some(true), gu_trigger.client_dropped_hints);
    assert_eq!(
        DataTypeWorker::MAX_PENDING_INVALIDATIONS,
        gu_trigger.notification_hint.len()
    );
    // Verify the newest hint was not dropped and is the last in the list.
    assert_eq!(
        "new_hint",
        gu_trigger.notification_hint[DataTypeWorker::MAX_PENDING_INVALIDATIONS - 1]
    );
    // Verify the oldest hint, too.
    assert_eq!("hint", gu_trigger.notification_hint[0]);
}

/// `TEST_F(DataTypeWorkerTest, DropHintsAtServer_Alone)`: the receipt of an
/// "unknown version" invalidation.
#[test]
fn drop_hints_at_server_alone() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();

    // Record the unknown version invalidation.
    fixture
        .worker()
        .record_remote_invalidation(build_unknown_version_invalidation());
    {
        let gu_trigger = collect_triggers(&fixture);
        assert_eq!(Some(true), gu_trigger.server_dropped_hints);
        assert_ne!(Some(true), gu_trigger.client_dropped_hints);
        assert!(gu_trigger.notification_hint.is_empty());
    }

    // Clear status then verify.
    fixture.apply_updates();
    let gu_trigger = collect_triggers(&fixture);
    assert_ne!(Some(true), gu_trigger.client_dropped_hints);
    assert_ne!(Some(true), gu_trigger.server_dropped_hints);
    assert!(gu_trigger.notification_hint.is_empty());
}

/// `TEST_F(DataTypeWorkerTest, DropHintsAtServer_WithOtherInvalidations)`: an
/// unknown version invalidation next to a known one.
#[test]
fn drop_hints_at_server_with_other_invalidations() {
    let mut fixture = Fixture::new();
    fixture.normal_initialize();

    // Record the two invalidations, one with unknown version, the other known.
    fixture
        .worker()
        .record_remote_invalidation(build_unknown_version_invalidation());
    fixture
        .worker()
        .record_remote_invalidation(build_invalidation(10, "hint"));
    {
        let gu_trigger = collect_triggers(&fixture);
        assert_eq!(Some(true), gu_trigger.server_dropped_hints);
        assert_ne!(Some(true), gu_trigger.client_dropped_hints);
        assert_eq!(vec!["hint"], gu_trigger.notification_hint);
    }

    // Clear status then verify.
    fixture.apply_updates();
    let gu_trigger = collect_triggers(&fixture);
    assert_ne!(Some(true), gu_trigger.client_dropped_hints);
    assert_ne!(Some(true), gu_trigger.server_dropped_hints);
    assert!(gu_trigger.notification_hint.is_empty());
}

/// `DataTypeWorkerAckTrackingTest::SendInvalidation(version, hint)`: issues an
/// invalidation, and records it in the worker. Returns its tracking ID.
fn send_invalidation(
    fixture: &Fixture,
    tracker: &MockInvalidationTracker,
    version: i64,
    hint: &str,
) -> i32 {
    let invalidation = tracker.issue_invalidation(version, hint);
    let id = invalidation.tracking_id();
    fixture.worker().record_remote_invalidation(invalidation);
    id
}

/// `DataTypeWorkerAckTrackingTest::SendUnknownVersionInvalidation()`.
fn send_unknown_version_invalidation(fixture: &Fixture, tracker: &MockInvalidationTracker) -> i32 {
    let invalidation = tracker.issue_unknown_version_invalidation();
    let id = invalidation.tracking_id();
    fixture.worker().record_remote_invalidation(invalidation);
    id
}

/// `TEST_F(DataTypeWorkerAckTrackingTest, SimpleAcknowledgement)`.
#[test]
fn simple_acknowledgement() {
    let mut fixture = Fixture::new();
    let tracker = MockInvalidationTracker::default();
    fixture.normal_initialize();
    let inv_id = send_invalidation(&fixture, &tracker, 10, "hint");
    assert!(tracker.is_unacked(inv_id));

    // Invalidations are acknowledged if they were used in
    // GetUpdates proto message. To check the acknowledged invalidation,
    // force invalidation to be used in proto message.
    collect_triggers(&fixture);
    fixture.apply_updates();

    assert!(tracker.is_acknowledged(inv_id));
    assert!(tracker.all_invalidations_accounted_for());
}

/// `TEST_F(DataTypeWorkerAckTrackingTest, ManyAcknowledgements)`.
#[test]
fn many_acknowledgements() {
    let mut fixture = Fixture::new();
    let tracker = MockInvalidationTracker::default();
    fixture.normal_initialize();
    let inv1_id = send_invalidation(&fixture, &tracker, 10, "hint");
    let inv2_id = send_invalidation(&fixture, &tracker, 14, "hint2");
    assert!(tracker.is_unacked(inv1_id));
    assert!(tracker.is_unacked(inv2_id));

    collect_triggers(&fixture);
    fixture.apply_updates();

    assert!(tracker.is_acknowledged(inv1_id));
    assert!(tracker.is_acknowledged(inv2_id));
    assert!(tracker.all_invalidations_accounted_for());
}

/// `TEST_F(DataTypeWorkerAckTrackingTest, OverflowAndRecover)`: dropping when the
/// buffer overflows, and the recovery after that.
#[test]
fn overflow_and_recover() {
    let mut fixture = Fixture::new();
    let tracker = MockInvalidationTracker::default();
    fixture.normal_initialize();
    let mut invalidation_ids = Vec::new();
    let inv10_id = send_invalidation(&fixture, &tracker, 10, "hint");
    for i in 1..DataTypeWorker::MAX_PENDING_INVALIDATIONS {
        invalidation_ids.push(send_invalidation(&fixture, &tracker, i as i64 + 10, "hint"));
    }
    for &id in &invalidation_ids {
        assert!(tracker.is_unacked(id));
    }

    // This invalidation, though arriving the most recently, has the oldest
    // version number so it should be dropped first.
    let inv5_id = send_invalidation(&fixture, &tracker, 5, "old_hint");
    assert!(tracker.is_dropped(inv5_id));

    // This invalidation has a larger version number, so it will force a
    // previously delivered invalidation to be dropped.
    let inv100_id = send_invalidation(&fixture, &tracker, 100, "new_hint");
    assert!(tracker.is_dropped(inv10_id));

    collect_triggers(&fixture);
    // This should recover from the drop and bring us back into sync.
    fixture.apply_updates();

    for &id in &invalidation_ids {
        assert!(tracker.is_acknowledged(id));
    }
    assert!(tracker.is_acknowledged(inv100_id));
    assert!(tracker.all_invalidations_accounted_for());
}

/// `TEST_F(DataTypeWorkerAckTrackingTest, UnknownVersionFromServer_Simple)`.
#[test]
fn unknown_version_from_server_simple() {
    let mut fixture = Fixture::new();
    let tracker = MockInvalidationTracker::default();
    fixture.normal_initialize();
    let inv_id = send_unknown_version_invalidation(&fixture, &tracker);
    assert!(tracker.is_unacked(inv_id));

    collect_triggers(&fixture);
    fixture.apply_updates();

    assert!(tracker.is_acknowledged(inv_id));
    assert!(tracker.all_invalidations_accounted_for());
}

/// `TEST_F(DataTypeWorkerAckTrackingTest, UnknownVersionFromServer_Complex)`:
/// several unknown version invalidations from the server.
#[test]
fn unknown_version_from_server_complex() {
    let mut fixture = Fixture::new();
    let tracker = MockInvalidationTracker::default();
    fixture.normal_initialize();
    let inv1_id = send_unknown_version_invalidation(&fixture, &tracker);
    let inv2_id = send_invalidation(&fixture, &tracker, 10, "hint");
    let inv3_id = send_unknown_version_invalidation(&fixture, &tracker);
    let inv4_id = send_unknown_version_invalidation(&fixture, &tracker);
    let inv5_id = send_invalidation(&fixture, &tracker, 20, "hint2");

    // These invalidations have been overridden, so they got acked early.
    assert!(tracker.is_acknowledged(inv1_id));
    assert!(tracker.is_acknowledged(inv3_id));
    // These invalidations are still waiting to be used.
    assert!(tracker.is_unacked(inv2_id));
    assert!(tracker.is_unacked(inv4_id));
    assert!(tracker.is_unacked(inv5_id));

    collect_triggers(&fixture);
    // Finish the sync cycle and expect all remaining invalidations to be acked.
    fixture.apply_updates();

    assert!(tracker.is_acknowledged(inv1_id));
    assert!(tracker.is_acknowledged(inv2_id));
    assert!(tracker.is_acknowledged(inv3_id));
    assert!(tracker.is_acknowledged(inv4_id));
    assert!(tracker.is_acknowledged(inv5_id));
    assert!(tracker.all_invalidations_accounted_for());
}

/// `TEST_F(DataTypeWorkerAckTrackingTest, AckInvalidationsAddedDuringSyncCycle)`.
#[test]
fn ack_invalidations_added_during_sync_cycle() {
    let mut fixture = Fixture::new();
    let tracker = MockInvalidationTracker::default();
    fixture.normal_initialize();

    // Invalidations that are not used in CollectPendingInvalidations() persist
    // until next ApplyUpdates().
    let inv1_id = send_invalidation(&fixture, &tracker, 10, "hint");
    let inv2_id = send_invalidation(&fixture, &tracker, 14, "hint2");
    fixture.apply_updates();
    assert!(!tracker.is_acknowledged(inv1_id));
    assert!(!tracker.is_acknowledged(inv2_id));

    // Prepare proto message with the invalidations inv1_id and inv2_id.
    let gu_trigger_1 = collect_triggers(&fixture);
    assert_eq!(2, gu_trigger_1.notification_hint.len());

    let inv3_id = send_invalidation(&fixture, &tracker, 100, "hint3");
    fixture.apply_updates();
    assert!(tracker.is_acknowledged(inv1_id));
    assert!(tracker.is_acknowledged(inv2_id));
    assert!(!tracker.is_acknowledged(inv3_id));

    // Be sure that invalidations are not used twice in proto messages.
    // Invalidations are expected to be deleted in
    // RecordSuccessfulSyncCycleIfNotBlocked after being processed in proto
    // message.
    let gu_trigger_2 = collect_triggers(&fixture);
    assert_eq!(1, gu_trigger_2.notification_hint.len());
    fixture.apply_updates();
    assert!(tracker.all_invalidations_accounted_for());
}

/// `TEST_F(DataTypeWorkerAckTrackingTest, MultipleGetUpdates)`: invalidations
/// that are used in several proto messages.
#[test]
fn multiple_get_updates() {
    let mut fixture = Fixture::new();
    let tracker = MockInvalidationTracker::default();
    fixture.normal_initialize();
    let inv1_id = send_invalidation(&fixture, &tracker, 1, "hint1");
    let inv2_id = send_invalidation(&fixture, &tracker, 2, "hint2");
    fixture.apply_updates();
    assert!(!tracker.is_acknowledged(inv1_id));
    assert!(!tracker.is_acknowledged(inv2_id));

    let gu_trigger_1 = collect_triggers(&fixture);
    assert_eq!(2, gu_trigger_1.notification_hint.len());

    let inv3_id = send_invalidation(&fixture, &tracker, 100, "hint3");
    assert!(!tracker.is_acknowledged(inv1_id));
    assert!(!tracker.is_acknowledged(inv2_id));
    assert!(!tracker.is_acknowledged(inv3_id));

    // As they are not acknowledged yet, inv1_id, inv2_id and inv3_id
    // should be included in next proto message.
    let gu_trigger_2 = collect_triggers(&fixture);
    assert_eq!(3, gu_trigger_2.notification_hint.len());
    fixture.apply_updates();
    assert!(tracker.all_invalidations_accounted_for());
}

/// `TEST_F(DataTypeWorkerHistoryTest, AppliesPartialUpdateImmediately)`: a
/// HISTORY update is sent to the processor before `ApplyUpdates`, because the
/// type is in `ApplyUpdatesImmediatelyTypes()`.
#[test]
fn applies_partial_update_immediately() {
    let mut fixture = Fixture::with_data_type(DataType::History);
    fixture.first_initialize(); // Initialize with no saved sync state.

    // This did not send anything to the processor yet.
    assert_eq!(0, fixture.processor().num_update_responses());
    assert!(!fixture.worker().is_initial_sync_ended());

    let specifics = history_specifics(12345);
    let hash = history_hash("12345");
    let entity = fixture.server_update_for_hash(10, &hash, &specifics);
    fixture.process_raw(&[&entity]);

    // Even though worker()->ApplyUpdates() wasn't called yet, the received entity
    // should've been sent to the processor, and initial sync marked as partially
    // done, because HISTORY is in ApplyUpdatesImmediatelyTypes().
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        1,
        fixture
            .processor()
            .with_nth_update_response(0, |list| list.len())
    );
    assert_eq!(
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_PARTIALLY_DONE),
        fixture.processor().nth_update_state(0).initial_sync_state
    );
    assert!(!fixture.worker().is_initial_sync_ended());

    // Now the GetUpdatesProcessor indicates that the cycle is done.
    fixture.apply_updates();

    // This should've been forwarded to the processor again, with no additional
    // entities, but with initial sync marked as fully done.
    assert_eq!(2, fixture.processor().num_update_responses());
    assert_eq!(
        0,
        fixture
            .processor()
            .with_nth_update_response(1, |list| list.len())
    );
    assert_eq!(
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
        fixture.processor().nth_update_state(1).initial_sync_state
    );
    assert!(fixture.worker().is_initial_sync_ended());
}

/// `TEST_F(DataTypeWorkerHistoryTest, KeepsInitialSyncMarkedAsDone)`: once the
/// initial sync is done, later HISTORY updates keep it marked as done.
#[test]
fn keeps_initial_sync_marked_as_done() {
    let mut fixture = Fixture::with_data_type(DataType::History);
    fixture.first_initialize(); // Initialize with no saved sync state.

    // This did not send anything to the processor yet.
    assert_eq!(0, fixture.processor().num_update_responses());
    assert!(!fixture.worker().is_initial_sync_ended());

    let specifics = history_specifics(12345);
    let hash = history_hash("12345");
    let entity1 = fixture.server_update_for_hash(10, &hash, &specifics);
    fixture.process_raw(&[&entity1]);

    // Even though worker()->ApplyUpdates() wasn't called yet, initial sync
    // should've been marked as partially done, because HISTORY is in
    // ApplyUpdatesImmediatelyTypes().
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_PARTIALLY_DONE),
        fixture.processor().nth_update_state(0).initial_sync_state
    );
    assert!(!fixture.worker().is_initial_sync_ended());

    // Now the GetUpdatesProcessor indicates that the cycle is done.
    fixture.apply_updates();

    // Now initial sync is marked as fully done.
    assert_eq!(2, fixture.processor().num_update_responses());
    assert_eq!(
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
        fixture.processor().nth_update_state(1).initial_sync_state
    );
    assert!(fixture.worker().is_initial_sync_ended());

    // Another update comes in.
    let entity2 = fixture.server_update_for_hash(20, &hash, &specifics);
    fixture.process_raw(&[&entity2]);

    // This again should've been forwarded to the processor immediately, and
    // initial sync should still be marked as fully done.
    assert_eq!(3, fixture.processor().num_update_responses());
    assert_eq!(
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
        fixture.processor().nth_update_state(2).initial_sync_state
    );
    assert!(fixture.worker().is_initial_sync_ended());

    // Again, the GetUpdatesProcessor indicates that the cycle is done.
    fixture.apply_updates();

    // This should send another update to the processor, but not change anything.
    assert_eq!(4, fixture.processor().num_update_responses());
    assert_eq!(
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
        fixture.processor().nth_update_state(3).initial_sync_state
    );
    assert!(fixture.worker().is_initial_sync_ended());
}

/// `EntitySpecifics` with `visit_time_windows_epoch_micros`.
fn history_specifics(visit_time_windows_epoch_micros: i64) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::History(
            HistorySpecifics {
                visit_time_windows_epoch_micros: Some(visit_time_windows_epoch_micros),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

/// `ClientTagHash::FromUnhashed(HISTORY, client_tag)`.
fn history_hash(client_tag: &str) -> ClientTagHash {
    ClientTagHash::from_unhashed(
        &ReferenceSha1Primitives,
        DataType::History,
        client_tag.as_bytes(),
    )
}

/// `EntitySpecifics` of a sent entity.
fn specifics_of(entity: &SyncEntity) -> &EntitySpecifics {
    entity.specifics.as_ref().expect("specifics are sent")
}

/// The password part of `specifics`, which is set if it was not.
fn password_mut(specifics: &mut EntitySpecifics) -> &mut PasswordSpecifics {
    if !matches!(
        specifics.specifics_variant,
        Some(EntitySpecifics_SpecificsVariantOneof::Password(_))
    ) {
        specifics.specifics_variant = Some(EntitySpecifics_SpecificsVariantOneof::Password(
            PasswordSpecifics::default(),
        ));
    }
    match &mut specifics.specifics_variant {
        Some(EntitySpecifics_SpecificsVariantOneof::Password(password)) => password,
        _ => unreachable!("the variant was set above"),
    }
}

impl Fixture {
    /// `NormalInitializeWithCustomPassphrase()`.
    pub fn normal_initialize_with_custom_passphrase(&mut self) {
        self.normal_initialize();
        self.worker()
            .update_passphrase_type(PassphraseType::CustomPassphrase);
    }

    /// `EncryptPasswordSpecificsWithNthKey(n, unencrypted_password)`.
    pub fn encrypt_password_specifics_with_nth_key(
        &self,
        n: usize,
        unencrypted_password: &PasswordSpecificsData,
    ) -> EntitySpecifics {
        let mut encrypted = EncryptedData::default();
        FakeCryptographer::from_single_primary_key(&Self::nth_key_name(n))
            .encrypt_string(&unencrypted_password.encode(), &mut encrypted);
        let mut specifics = EntitySpecifics::default();
        password_mut(&mut specifics).encrypted = Some(encrypted);
        specifics
    }
}

/// `DataTypeWorkerPasswordsTest::kPassword`.
const K_PASSWORD: &str = "SomePassword";

/// The `client_only_encrypted_data` of a password update, or `None`.
fn client_only_password_value(specifics: &EntitySpecifics) -> Option<String> {
    specifics
        .password()
        .client_only_encrypted_data
        .as_ref()
        .map(|data| data.password_value().to_owned())
}

/// `TEST_F(DataTypeWorkerPasswordsTest, PasswordCommit)`: similar to
/// `EncryptedCommit`, for PASSWORDS, which use a different encryption.
#[test]
fn password_commit() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    assert_eq!(0, fixture.processor().num_update_responses());

    // Init the Cryptographer, it'll cause the EKN to be pushed.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        fixture.primary_encryption_key_name(),
        fixture
            .processor()
            .nth_update_state(0)
            .encryption_key_name()
    );

    let specifics = password_specifics_with_url_and_realm();

    // Normal commit request stuff.
    let request = fixture.generate_commit_request_for_hash(&hash_of(TAG1), &specifics);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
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
    let client_tag_hash = hash_of(TAG1);
    assert!(fixture.server().has_commit_entity(&client_tag_hash));
    let entity = fixture
        .server()
        .last_committed_entity(&client_tag_hash)
        .clone();
    let sent = specifics_of(&entity);
    assert!(!sent.has_encrypted());
    assert!(sent.has_password());
    assert!(sent.password().encrypted.is_some());
    assert!(!sent
        .password()
        .encrypted
        .as_ref()
        .is_none_or(|encrypted| encrypted.blob.as_deref().unwrap_or("").is_empty()));
    // The title should be overwritten.
    assert_eq!("encrypted", entity.name());
    // Exhaustively verify the populated SyncEntity.
    assert_eq!(client_tag_hash.value(), entity.client_tag_hash().as_bytes());
    assert!(!entity.deleted());
    assert_eq!(
        "url",
        sent.password()
            .unencrypted_metadata
            .as_ref()
            .map_or("", |metadata| metadata.url())
    );
    assert!(entity.parent_id_string().is_empty());
    assert!(!entity
        .unique_position
        .as_ref()
        .is_some_and(|position| position.has_custom_compressed_v1()));
}

/// The password of `PasswordCommit`: the client-only data, and the URL.
fn password_specifics_with_url_and_realm() -> EntitySpecifics {
    let mut specifics = EntitySpecifics::default();
    let password = password_mut(&mut specifics);
    password.client_only_encrypted_data = Some(PasswordSpecificsData {
        signon_realm: Some("signon_realm".to_owned()),
        ..Default::default()
    });
    password.unencrypted_metadata = Some(PasswordSpecificsMetadata {
        url: Some("url".to_owned()),
        ..Default::default()
    });
    specifics
}

/// `TEST_F(DataTypeWorkerPasswordsTest, PasswordCommitWithCustomPassphrase)`:
/// with a custom passphrase, `unencrypted_metadata` is cleared.
#[test]
fn password_commit_with_custom_passphrase() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize_with_custom_passphrase();
    assert_eq!(0, fixture.processor().num_update_responses());

    // Init the Cryptographer, it'll cause the EKN to be pushed.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();
    assert_eq!(1, fixture.processor().num_update_responses());
    assert_eq!(
        fixture.primary_encryption_key_name(),
        fixture
            .processor()
            .nth_update_state(0)
            .encryption_key_name()
    );

    let specifics = password_specifics_with_url_and_realm();

    // Normal commit request stuff.
    let request = fixture.generate_commit_request_for_hash(&hash_of(TAG1), &specifics);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(1, fixture.server().num_commit_messages());
    let client_tag_hash = hash_of(TAG1);
    assert!(fixture.server().has_commit_entity(&client_tag_hash));
    let entity = fixture
        .server()
        .last_committed_entity(&client_tag_hash)
        .clone();
    let sent = specifics_of(&entity);
    assert!(!sent.has_encrypted());
    assert!(sent.has_password());
    assert!(sent.password().encrypted.is_some());
    assert_eq!("encrypted", entity.name());
    assert_eq!(client_tag_hash.value(), entity.client_tag_hash().as_bytes());
    assert!(!entity.deleted());
    assert!(sent.password().unencrypted_metadata.is_none());
    assert!(entity.parent_id_string().is_empty());
    assert!(!entity
        .unique_position
        .as_ref()
        .is_some_and(|position| position.has_custom_compressed_v1()));
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ReceiveDecryptablePasswordEntities)`:
/// similar to `ReceiveDecryptableEntities`, for PASSWORDS.
#[test]
fn receive_decryptable_password_entities() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);

    // Receive an encrypted password, encrypted with a key that is already known.
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    // Test its basic features and the value of encryption_key_name.
    assert!(fixture.processor().has_update_response(&hash1));
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    assert!(!update_specifics.password().has_encrypted());
    assert!(!update_specifics.has_encrypted());
    assert!(update_specifics
        .password()
        .client_only_encrypted_data
        .is_some());
    assert_eq!(
        Some(K_PASSWORD.to_owned()),
        client_only_password_value(&update_specifics)
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ReceiveDecryptablePasswordWithClientOnlyEncryptedDataOnWire)`:
/// the `client_only_encrypted_data` on the wire is ignored.
#[test]
fn receive_decryptable_password_with_client_only_encrypted_data_on_wire() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    // Simulate a malicious/buggy server setting `client_only_encrypted_data` on
    // the wire. This field should never be set in network communications.
    password_mut(&mut encrypted_specifics).client_only_encrypted_data =
        Some(PasswordSpecificsData {
            password_value: Some("BadPlaintextPassword".to_owned()),
            ..Default::default()
        });

    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    // The update should have been decrypted and forwarded to the processor,
    // containing the properly decrypted password (not the bogus wire value).
    assert!(fixture.processor().has_update_response(&hash1));
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    assert_eq!(
        Some(K_PASSWORD.to_owned()),
        client_only_password_value(&update_specifics)
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ReceiveDecryptablePasswordShouldWaitTillKeyArrives)`.
#[test]
fn receive_decryptable_password_should_wait_till_key_arrives() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();

    // Receive an encrypted password, encrypted with the second encryption key.
    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(2, &unencrypted_password);
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    // Worker cannot decrypt it.
    assert!(!fixture.processor().has_update_response(&hash1));

    // Allow the cryptographer to decrypt using the first key.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Worker still cannot decrypt it.
    assert!(!fixture.processor().has_update_response(&hash1));

    // Allow the cryptographer to decrypt using the second key.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // The worker can now decrypt the update and forward it to the processor.
    assert!(fixture.processor().has_update_response(&hash1));
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ReceiveUndecryptablePasswordEntries)`:
/// similar to `ReceiveUndecryptableEntries`, for PASSWORDS.
#[test]
fn receive_undecryptable_password_entries() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();

    // Receive a new foreign encryption key that we can't decrypt.
    fixture.add_pending_key();
    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);

    // Receive an encrypted update with that new key, which we can't access.
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    // At this point, the cryptographer does not have access to the key, so the
    // updates will be undecryptable. This will block all updates.
    assert_eq!(0, fixture.processor().num_update_responses());

    // The update should indicate that the cryptographer is ready.
    fixture.decrypt_pending_key();
    assert_eq!(1, fixture.processor().num_update_responses());
    assert!(fixture.processor().has_update_response(&hash1));
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());

    // Password should now be decrypted and sent to the processor.
    assert!(update_specifics.has_password());
    assert!(!update_specifics.password().has_encrypted());
    assert!(update_specifics
        .password()
        .client_only_encrypted_data
        .is_some());
    assert_eq!(
        Some(K_PASSWORD.to_owned()),
        client_only_password_value(&update_specifics)
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ReceiveCorruptedPasswordEntities)`:
/// a corrupted password blob keeps the worker blocked until a key arrives.
#[test]
fn receive_corrupted_password_entities() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    // Manipulate the blob to be corrupted.
    password_mut(&mut encrypted_specifics)
        .encrypted
        .as_mut()
        .expect("the password is encrypted")
        .blob = Some("corrupted blob".to_owned());

    // Receive an encrypted password, encrypted with a key that is already known.
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    // No updates should have reached the processor and worker is blocked for
    // encryption because the cryptographer isn't ready yet.
    assert!(!fixture.processor().has_update_response(&hash1));
    assert!(fixture.worker().block_for_encryption());

    // Allow the cryptographer to decrypt using the first key.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Still, no updates should have reached the processor and worker is NOT
    // blocked for encryption anymore.
    assert!(!fixture.processor().has_update_response(&hash1));
    assert!(!fixture.worker().block_for_encryption());
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ReceivePasswordWithClientOnlyEncryptedDataButNoEncryptedField)`:
/// `client_only_encrypted_data` without `encrypted` is stripped.
#[test]
fn receive_password_with_client_only_encrypted_data_but_no_encrypted_field() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Build specifics with only `client_only_encrypted_data` and no `encrypted`.
    let mut specifics = EntitySpecifics::default();
    password_mut(&mut specifics).client_only_encrypted_data = Some(PasswordSpecificsData {
        password_value: Some("PlaintextOnWire".to_owned()),
        ..Default::default()
    });
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    // The update should reach the processor, but `client_only_encrypted_data`
    // must have been cleared since it was set on the wire.
    assert!(fixture.processor().has_update_response(&hash1));
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    assert!(update_specifics
        .password()
        .client_only_encrypted_data
        .is_none());
}

/// `UniquePosition::InitialPosition(UniquePosition::RandomSuffix()).ToProto()`.
fn random_initial_unique_position(
) -> chromium_proto::components::sync::protocol::unique_position::UniquePosition {
    components_sync_s7::base::unique_position::UniquePosition::initial_position(
        &components_sync_s7::base::unique_position::UniquePosition::random_suffix(),
    )
    .to_proto()
}

/// `base::Uuid::ParseLowercase(text).is_valid()`: a lowercase UUID in the
/// 8-4-4-4-12 form.
fn is_valid_lowercase_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, &byte)| {
            if [8, 13, 18, 23].contains(&index) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
}

/// `EntitySpecifics` with a bookmark that has a URL and a title, and no GUID.
fn bookmark_without_guid() -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(
            BookmarkSpecifics {
                url: Some("www.foo.com".to_owned()),
                legacy_canonicalized_title: Some("Title".to_owned()),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

/// `EntitySpecifics` with an empty bookmark, which has no GUID.
fn empty_bookmark() -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(
            BookmarkSpecifics::default(),
        )),
        ..Default::default()
    }
}

/// `TEST_F(DataTypeWorkerBookmarksTest, CanDecryptUpdateWithMissingBookmarkGUID)`.
#[test]
fn can_decrypt_update_with_missing_bookmark_guid() {
    // The C++ test takes a random UUID. Only its validity and equality matter.
    let guid1 = "5b0c7e4d-2a1f-4e3b-8d9c-6f7a8b9c0d1e";
    let mut fixture = Fixture::with_data_type(DataType::Bookmarks);
    // Initialize the worker with basic encryption state.
    fixture.normal_initialize();
    fixture.add_pending_key();
    assert_eq!(0, fixture.processor().num_update_responses());

    // Generate specifics without a GUID, and encrypt them.
    let mut specifics = bookmark_without_guid();
    fixture.encrypt_update_with_nth_key(1, &mut specifics);
    let entity = SyncEntity {
        id_string: Some("testserverid".to_owned()),
        originator_client_item_id: Some(guid1.to_owned()),
        unique_position: Some(random_initial_unique_position()),
        specifics: Some(specifics),
        ..Default::default()
    };
    assert_eq!(0, fixture.processor().num_update_responses());
    fixture.decrypt_pending_key();
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert_eq!(2, fixture.processor().num_update_responses());
    // First response should contain no updates, since ApplyUpdates() was called
    // from within DecryptPendingKey() before any were added.
    assert_eq!(
        0,
        fixture
            .processor()
            .with_nth_update_response(0, |list| list.len())
    );
    assert_eq!(
        1,
        fixture
            .processor()
            .with_nth_update_response(1, |list| list.len())
    );
    let (originator_client_item_id, guid) =
        fixture.processor().with_nth_update_response(1, |list| {
            (
                list[0].entity.originator_client_item_id.clone(),
                list[0].entity.specifics.bookmark().guid().to_owned(),
            )
        });
    assert_eq!(guid1, originator_client_item_id);
    assert_eq!(guid1, guid);
}

/// `TEST_F(DataTypeWorkerBookmarksTest, CanDecryptUpdateWithMissingBookmarkGUIDAndInvalidOCII)`:
/// an originator client item ID that is not a UUID is not used as the GUID.
#[test]
fn can_decrypt_update_with_missing_bookmark_guid_and_invalid_ocii() {
    let invalid_ocii = "INVALID OCII";
    let mut fixture = Fixture::with_data_type(DataType::Bookmarks);
    // Initialize the worker with basic encryption state.
    fixture.normal_initialize();
    fixture.add_pending_key();
    assert_eq!(0, fixture.processor().num_update_responses());

    // Generate specifics without a GUID and with an invalid
    // originator_client_item_id, and encrypt them.
    let mut specifics = bookmark_without_guid();
    fixture.encrypt_update_with_nth_key(1, &mut specifics);
    let entity = SyncEntity {
        id_string: Some("testserverid".to_owned()),
        originator_client_item_id: Some(invalid_ocii.to_owned()),
        unique_position: Some(random_initial_unique_position()),
        specifics: Some(specifics),
        ..Default::default()
    };
    assert_eq!(0, fixture.processor().num_update_responses());
    fixture.decrypt_pending_key();
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert_eq!(2, fixture.processor().num_update_responses());
    // First response should contain no updates, since ApplyUpdates() was called
    // from within DecryptPendingKey() before any were added.
    assert_eq!(
        0,
        fixture
            .processor()
            .with_nth_update_response(0, |list| list.len())
    );
    assert_eq!(
        1,
        fixture
            .processor()
            .with_nth_update_response(1, |list| list.len())
    );
    let (originator_client_item_id, guid) =
        fixture.processor().with_nth_update_response(1, |list| {
            (
                list[0].entity.originator_client_item_id.clone(),
                list[0].entity.specifics.bookmark().guid().to_owned(),
            )
        });
    assert_eq!(invalid_ocii, originator_client_item_id);
    assert!(is_valid_lowercase_uuid(&guid));
}

/// `TEST_F(DataTypeWorkerBookmarksTest, CannotDecryptUpdateWithMissingBookmarkGUID)`:
/// the update waits for the key, and is then delivered with the GUID of its
/// originator client item ID.
#[test]
fn cannot_decrypt_update_with_missing_bookmark_guid() {
    // The C++ test takes a random UUID. Only its equality matters.
    let guid1 = "9e8d7c6b-5a4f-4e3d-8c2b-1a0f9e8d7c6b";
    let mut fixture = Fixture::with_data_type(DataType::Bookmarks);
    // Initialize the worker with basic encryption state.
    fixture.normal_initialize();
    fixture.add_pending_key();
    assert_eq!(0, fixture.processor().num_update_responses());

    // Generate specifics without a GUID, and encrypt them.
    let mut specifics = empty_bookmark();
    let entity_guid = guid1.to_owned();
    fixture.encrypt_update_with_nth_key(1, &mut specifics);
    let entity = SyncEntity {
        id_string: Some("testserverid".to_owned()),
        originator_client_item_id: Some(entity_guid),
        unique_position: Some(random_initial_unique_position()),
        specifics: Some(specifics),
        ..Default::default()
    };
    assert_eq!(0, fixture.processor().num_update_responses());
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();
    fixture.decrypt_pending_key();

    assert_eq!(1, fixture.processor().num_update_responses());
    let (originator_client_item_id, guid) =
        fixture.processor().with_nth_update_response(0, |list| {
            (
                list[0].entity.originator_client_item_id.clone(),
                list[0].entity.specifics.bookmark().guid().to_owned(),
            )
        });
    assert_eq!(guid1, originator_client_item_id);
    assert_eq!(guid1, guid);
}

/// `TEST_F(DataTypeWorkerBookmarksTest, CannotDecryptUpdateWithMissingBookmarkGUIDAndInvalidOCII)`.
#[test]
fn cannot_decrypt_update_with_missing_bookmark_guid_and_invalid_ocii() {
    let invalid_ocii = "INVALID OCII";
    let mut fixture = Fixture::with_data_type(DataType::Bookmarks);
    // Initialize the worker with basic encryption state.
    fixture.normal_initialize();
    fixture.add_pending_key();
    assert_eq!(0, fixture.processor().num_update_responses());

    // Generate specifics without a GUID and with an invalid
    // originator_client_item_id, and encrypt them.
    let mut specifics = empty_bookmark();
    fixture.encrypt_update_with_nth_key(1, &mut specifics);
    let entity = SyncEntity {
        id_string: Some("testserverid".to_owned()),
        originator_client_item_id: Some(invalid_ocii.to_owned()),
        unique_position: Some(random_initial_unique_position()),
        specifics: Some(specifics),
        ..Default::default()
    };
    assert_eq!(0, fixture.processor().num_update_responses());
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();
    fixture.decrypt_pending_key();

    assert_eq!(1, fixture.processor().num_update_responses());
    let (originator_client_item_id, guid) =
        fixture.processor().with_nth_update_response(0, |list| {
            (
                list[0].entity.originator_client_item_id.clone(),
                list[0].entity.specifics.bookmark().guid().to_owned(),
            )
        });
    assert_eq!(invalid_ocii, originator_client_item_id);
    assert!(is_valid_lowercase_uuid(&guid));
}

/// The histogram of the notes state of a password update.
const PASSWORD_NOTES_STATE_HISTOGRAM: &str = "Sync.PasswordNotesStateInUpdate2";

/// `PasswordSpecificsData` with the password and one note in the specifics.
fn password_data_with_note(note_value: &str) -> PasswordSpecificsData {
    PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        notes: Some(PasswordSpecificsData_Notes {
            note: vec![PasswordSpecificsData_Notes_Note {
                value: Some(note_value.to_owned()),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `PasswordSpecificsData_Notes` with the given note values.
fn notes_with_values(values: &[&str]) -> PasswordSpecificsData_Notes {
    PasswordSpecificsData_Notes {
        note: values
            .iter()
            .map(|value| PasswordSpecificsData_Notes_Note {
                value: Some((*value).to_owned()),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

impl Fixture {
    /// The encrypted notes backup of `notes`, with the n-th key, in `specifics`.
    fn set_notes_backup_with_nth_key(
        &self,
        n: usize,
        notes: &PasswordSpecificsData_Notes,
        specifics: &mut EntitySpecifics,
    ) {
        let mut encrypted = EncryptedData::default();
        FakeCryptographer::from_single_primary_key(&Self::nth_key_name(n))
            .encrypt_string(&notes.encode(), &mut encrypted);
        password_mut(specifics).encrypted_notes_backup = Some(encrypted);
    }
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ShouldIgnoreTheEncryptedNotesBackupWhenNotesInPasswordSpecificsData)`:
/// the notes in the specifics win over the backup.
#[test]
fn should_ignore_the_encrypted_notes_backup_when_notes_in_password_specifics_data() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    let password_in_specifics_note = "Note Value";
    let password_note_backup = "Note Backup";
    fixture.normal_initialize();
    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Set a value for the note in the PasswordSpecificsData.
    let unencrypted_password = password_data_with_note(password_in_specifics_note);
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(
        1,
        &notes_with_values(&[password_note_backup]),
        &mut encrypted_specifics,
    );

    // Receive an encrypted password, encrypted with a key that is already known.
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert!(fixture.processor().has_update_response(&hash1));
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    let client_only = update_specifics
        .password()
        .client_only_encrypted_data
        .as_ref()
        .expect("the password is decrypted");
    assert_eq!(
        Some(password_in_specifics_note),
        client_only
            .notes
            .as_ref()
            .and_then(|notes| notes.note.first())
            .and_then(|note| note.value.as_deref())
    );
    assert_eq!(
        vec![PasswordNotesStateForUMA::SetInSpecificsData as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ShouldUseTheEncryptedNotesBackupWhenMissingInPasswordSpecificsData)`.
#[test]
fn should_use_the_encrypted_notes_backup_when_missing_in_password_specifics_data() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    let password_note_backup = "Note Backup";
    fixture.normal_initialize();
    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(
        1,
        &notes_with_values(&[password_note_backup]),
        &mut encrypted_specifics,
    );

    // Receive an encrypted password, encrypted with a key that is already known.
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert!(fixture.processor().has_update_response(&hash1));
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    let client_only = update_specifics
        .password()
        .client_only_encrypted_data
        .as_ref()
        .expect("the password is decrypted");
    assert_eq!(
        Some(password_note_backup),
        client_only
            .notes
            .as_ref()
            .and_then(|notes| notes.note.first())
            .and_then(|note| note.value.as_deref())
    );
    assert_eq!(
        vec![PasswordNotesStateForUMA::SetOnlyInBackupNonEmpty as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ShouldEmitEmptyNotesBackupWhenBackupHasNoNotes)`.
#[test]
fn should_emit_empty_notes_backup_when_backup_has_no_notes() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(
        1,
        &PasswordSpecificsData_Notes::default(),
        &mut encrypted_specifics,
    );

    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert!(fixture.processor().has_update_response(&hash1));
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    let client_only = update_specifics
        .password()
        .client_only_encrypted_data
        .as_ref()
        .expect("the password is decrypted");
    assert!(client_only.notes.is_some());
    assert_eq!(
        0,
        client_only
            .notes
            .as_ref()
            .map_or(0, |notes| notes.note.len())
    );
    assert_eq!(
        vec![PasswordNotesStateForUMA::SetOnlyInBackupEmpty as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ShouldEmitEmptyNotesBackupWhenBackupContainsOnlyEmptyNoteValues)`.
#[test]
fn should_emit_empty_notes_backup_when_backup_contains_only_empty_note_values() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(1, &notes_with_values(&[""]), &mut encrypted_specifics);

    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert_eq!(
        vec![PasswordNotesStateForUMA::SetOnlyInBackupEmpty as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ShouldEmitUnsetWhenNoNotesInUpdate)`.
#[test]
fn should_emit_unset_when_no_notes_in_update() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);

    // Receive an encrypted password, encrypted with a key that is already known.
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert_eq!(
        vec![PasswordNotesStateForUMA::Unset as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ShouldEmitNotesBackupCorrupted)`.
#[test]
fn should_emit_notes_backup_corrupted() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    let password_note_backup = "Note Backup";
    fixture.normal_initialize();
    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(
        1,
        &notes_with_values(&[password_note_backup]),
        &mut encrypted_specifics,
    );
    // Replace a few bytes to corrupt it.
    password_mut(&mut encrypted_specifics)
        .encrypted_notes_backup
        .as_mut()
        .expect("the backup is set")
        .blob
        .as_mut()
        .expect("the backup has a blob")
        .replace_range(0..4, "xyz!");

    // Receive an encrypted password, encrypted with a key that is already known.
    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert_eq!(
        vec![PasswordNotesStateForUMA::SetOnlyInBackupButCorrupted as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ShouldPopulatePasswordNotesBackup)`:
/// a commit carries the notes as an encrypted backup.
#[test]
fn should_populate_password_notes_backup() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    let password_in_specifics_note = "Note Value";
    fixture.normal_initialize();
    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Set a value for the note in the PasswordSpecificsData.
    let mut specifics = EntitySpecifics::default();
    password_mut(&mut specifics).client_only_encrypted_data =
        Some(password_data_with_note(password_in_specifics_note));

    // Normal commit request stuff.
    let request = fixture.generate_commit_request_for_hash(&hash_of(TAG1), &specifics);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(1, fixture.server().num_commit_messages());
    let client_tag_hash = hash_of(TAG1);
    assert!(fixture.server().has_commit_entity(&client_tag_hash));
    let entity = fixture
        .server()
        .last_committed_entity(&client_tag_hash)
        .clone();
    let sent = specifics_of(&entity);
    assert!(sent.has_password());

    // Verify the contents of the encrypted notes backup blob.
    let mut decrypted_notes = PasswordSpecificsData_Notes::default();
    fixture.cryptographer.decrypt(
        sent.password()
            .encrypted_notes_backup
            .as_ref()
            .unwrap_or(&EncryptedData::default()),
        &mut decrypted_notes,
    );
    assert_eq!(1, decrypted_notes.note.len());
    assert_eq!(
        Some(password_in_specifics_note),
        decrypted_notes.note[0].value.as_deref()
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ShouldPopulatePasswordNotesBackupWhenNoLocalNotes)`.
#[test]
fn should_populate_password_notes_backup_when_no_local_notes() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    // Create a new Nigori and allow the cryptographer to decrypt it.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Set only the password, without notes.
    let mut specifics = EntitySpecifics::default();
    password_mut(&mut specifics).client_only_encrypted_data = Some(PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    });

    // Normal commit request stuff.
    let request = fixture.generate_commit_request_for_hash(&hash_of(TAG1), &specifics);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();
    assert_eq!(1, fixture.server().num_commit_messages());
    let client_tag_hash = hash_of(TAG1);
    assert!(fixture.server().has_commit_entity(&client_tag_hash));
    let entity = fixture
        .server()
        .last_committed_entity(&client_tag_hash)
        .clone();
    let sent = specifics_of(&entity);
    assert!(sent.has_password());
    assert!(!sent
        .password()
        .encrypted_notes_backup
        .as_ref()
        .is_none_or(|backup| backup.blob.as_deref().unwrap_or("").is_empty()));
}

/// `ShouldIgnoreNotesBackupEncryptedWithNewerKey`: the backup is encrypted with
/// a key that is newer than the password, and is ignored.
#[test]
fn should_ignore_notes_backup_encrypted_with_newer_key() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    let password_note_backup = "Note Backup";
    fixture.normal_initialize();
    // Install two keys in the cryptographer so both blobs are individually
    // decryptable under different keys.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(
        2,
        &notes_with_values(&[password_note_backup]),
        &mut encrypted_specifics,
    );

    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert!(fixture.processor().has_update_response(&hash1));
    assert!(!fixture.worker().block_for_encryption());
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    assert_eq!(
        Some(K_PASSWORD.to_owned()),
        client_only_password_value(&update_specifics)
    );
    assert!(update_specifics
        .password()
        .client_only_encrypted_data
        .as_ref()
        .is_some_and(|data| data.notes.is_none()));
    assert_eq!(
        vec![PasswordNotesStateForUMA::SetOnlyInBackupWithDifferentKey as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
    assert_eq!(
        0,
        fixture
            .histograms()
            .total("Sync.DataTypeUpdateDrop.FailedToDecrypt")
    );
}

/// `ShouldIgnoreNotesBackupEncryptedWithOlderKey`: the backup is encrypted with
/// an older key than the password, and is ignored.
#[test]
fn should_ignore_notes_backup_encrypted_with_older_key() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    let password_note_backup = "Note Backup";
    fixture.normal_initialize();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(2, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(
        1,
        &notes_with_values(&[password_note_backup]),
        &mut encrypted_specifics,
    );

    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert!(fixture.processor().has_update_response(&hash1));
    assert!(!fixture.worker().block_for_encryption());
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    assert_eq!(
        Some(K_PASSWORD.to_owned()),
        client_only_password_value(&update_specifics)
    );
    assert!(update_specifics
        .password()
        .client_only_encrypted_data
        .as_ref()
        .is_some_and(|data| data.notes.is_none()));
    assert_eq!(
        vec![PasswordNotesStateForUMA::SetOnlyInBackupWithDifferentKey as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
    assert_eq!(
        0,
        fixture
            .histograms()
            .total("Sync.DataTypeUpdateDrop.FailedToDecrypt")
    );
}

/// `TEST_F(DataTypeWorkerPasswordsTest, ShouldIgnoreNotesBackupWithEmptyKeyName)`.
#[test]
fn should_ignore_notes_backup_with_empty_key_name() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(
        1,
        &notes_with_values(&["Note Backup"]),
        &mut encrypted_specifics,
    );
    password_mut(&mut encrypted_specifics)
        .encrypted_notes_backup
        .as_mut()
        .expect("the backup is set")
        .key_name = None;

    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert!(fixture.processor().has_update_response(&hash1));
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    assert_eq!(
        Some(K_PASSWORD.to_owned()),
        client_only_password_value(&update_specifics)
    );
    assert!(update_specifics
        .password()
        .client_only_encrypted_data
        .as_ref()
        .is_some_and(|data| data.notes.is_none()));
    assert_eq!(
        vec![PasswordNotesStateForUMA::SetOnlyInBackupWithDifferentKey as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
}

/// `ShouldIgnoreMismatchedKeyNotesBackupWhenNotesInPasswordSpecificsData`: the
/// notes in the specifics are kept, and the mismatched backup is ignored.
#[test]
fn should_ignore_mismatched_key_notes_backup_when_notes_in_password_specifics_data() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    let password_in_specifics_note = "Note Value";
    let password_note_backup = "Note Backup";
    fixture.normal_initialize();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = password_data_with_note(password_in_specifics_note);
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(
        2,
        &notes_with_values(&[password_note_backup]),
        &mut encrypted_specifics,
    );

    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert!(fixture.processor().has_update_response(&hash1));
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    let client_only = update_specifics
        .password()
        .client_only_encrypted_data
        .as_ref()
        .expect("the password is decrypted");
    assert_eq!(
        1,
        client_only
            .notes
            .as_ref()
            .map_or(0, |notes| notes.note.len())
    );
    assert_eq!(
        Some(password_in_specifics_note),
        client_only
            .notes
            .as_ref()
            .and_then(|notes| notes.note.first())
            .and_then(|note| note.value.as_deref())
    );
    assert_eq!(
        vec![PasswordNotesStateForUMA::SetInSpecificsData as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
}

/// `ShouldIgnoreNotesBackupWithDifferentKeyAfterKeyArrives`: the password is
/// delivered when its key arrives, without the mismatched backup.
#[test]
fn should_ignore_notes_backup_with_different_key_after_key_arrives() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    let password_note_backup = "Note Backup";
    fixture.normal_initialize();
    // Only key 1 is known initially.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    // Encrypt the password specifics without notes using key 2 (not yet known),
    // and encrypt the notes backup using key 1.
    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(2, &unencrypted_password);
    fixture.set_notes_backup_with_nth_key(
        1,
        &notes_with_values(&[password_note_backup]),
        &mut encrypted_specifics,
    );

    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();
    assert!(!fixture.processor().has_update_response(&hash1));
    assert!(fixture.worker().block_for_encryption());

    // Make key 2 available. DecryptStoredEntities() should deliver the password
    // without adopting the mismatched backup and unblock the worker.
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    assert!(fixture.processor().has_update_response(&hash1));
    assert!(!fixture.worker().block_for_encryption());
    let update_specifics = fixture
        .processor()
        .with_update_response(&hash1, |update| update.entity.specifics.clone());
    assert_eq!(
        Some(K_PASSWORD.to_owned()),
        client_only_password_value(&update_specifics)
    );
    assert!(update_specifics
        .password()
        .client_only_encrypted_data
        .as_ref()
        .is_some_and(|data| data.notes.is_none()));
    assert_eq!(
        vec![PasswordNotesStateForUMA::SetOnlyInBackupWithDifferentKey as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
}

/// `ShouldRejectBackupWhenKeyNameDoesNotMatchCiphertextKey`: a backup whose
/// key name does not match its ciphertext is corrupted, and the password is
/// not delivered.
#[test]
fn should_reject_backup_when_key_name_does_not_match_ciphertext_key() {
    let mut fixture = Fixture::with_encrypted_type(DataType::Passwords);
    fixture.normal_initialize();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();

    let unencrypted_password = PasswordSpecificsData {
        password_value: Some(K_PASSWORD.to_owned()),
        ..Default::default()
    };
    let mut encrypted_specifics =
        fixture.encrypt_password_specifics_with_nth_key(1, &unencrypted_password);
    // Encrypt the notes backup with key 2, then overwrite its `key_name` field
    // with key 1 to verify decryption still fails.
    fixture.set_notes_backup_with_nth_key(
        2,
        &notes_with_values(&["Backup Note"]),
        &mut encrypted_specifics,
    );
    password_mut(&mut encrypted_specifics)
        .encrypted_notes_backup
        .as_mut()
        .expect("the backup is set")
        .key_name = Some(Fixture::nth_key_name(1));

    let hash1 = hash_of(TAG1);
    let entity = fixture.server_update_for_hash(10, &hash1, &encrypted_specifics);
    fixture.process_raw(&[&entity]);
    fixture.apply_updates();

    assert!(!fixture.processor().has_update_response(&hash1));
    assert!(!fixture.worker().block_for_encryption());
    assert_eq!(
        vec![PasswordNotesStateForUMA::SetOnlyInBackupButCorrupted as i64],
        fixture.histograms().samples(PASSWORD_NOTES_STATE_HISTOGRAM)
    );
    assert_eq!(
        vec![data_type_histogram_value(DataType::Passwords) as i64],
        fixture
            .histograms()
            .samples("Sync.DataTypeUpdateDrop.FailedToDecrypt")
    );
}

/// `DataTypeWorkerSendTabToSelfTest::GenerateSTTSHash(guid)`.
fn stts_hash(guid: &str) -> ClientTagHash {
    ClientTagHash::from_unhashed(
        &ReferenceSha1Primitives,
        DataType::SendTabToSelf,
        guid.as_bytes(),
    )
}

/// `EntitySpecifics` with the given send-tab-to-self specifics.
fn stts_entity_specifics(stts: SendTabToSelfSpecifics) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::SendTabToSelf(stts)),
        ..Default::default()
    }
}

/// A page context whose scroll position has the given text start.
fn page_context_with_text_start(text_start: &str) -> PageContext {
    PageContext {
        scroll_position: Some(ScrollPosition {
            text_fragment: Some(TextFragmentData {
                text_start: Some(text_start.to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The text start of the page context of `stts`, if it has one.
fn page_context_text_start(stts: &SendTabToSelfSpecifics) -> Option<String> {
    stts.page_context
        .as_ref()?
        .scroll_position
        .as_ref()?
        .text_fragment
        .as_ref()?
        .text_start
        .clone()
}

/// The specifics of `guid` that a commit of the test sends.
fn stts_commit_specifics() -> EntitySpecifics {
    stts_entity_specifics(SendTabToSelfSpecifics {
        guid: Some("guid".to_owned()),
        url: Some("https://example.com".to_owned()),
        page_context: Some(page_context_with_text_start("sensitive context")),
        ..Default::default()
    })
}

/// `TEST_F(DataTypeWorkerSendTabToSelfTest, SendTabToSelfCommitWithPageContext)`:
/// the page context is encrypted, and the URL stays in plaintext.
#[test]
fn send_tab_to_self_commit_with_page_context() {
    let mut fixture = Fixture::with_data_type(DataType::SendTabToSelf);
    fixture.normal_initialize();
    // Init the Cryptographer with a key, but don't enable encryption for the
    // whole type.
    fixture.add_pending_key_without_enabling_encryption();
    fixture.decrypt_pending_key();

    let hash = stts_hash("guid");
    let request = fixture.generate_commit_request_for_hash(&hash, &stts_commit_specifics());
    fixture.processor().set_commit_request(request);
    let mut contribution = fixture
        .worker()
        .get_contribution(usize::MAX, usize::MAX)
        .expect("a contribution");
    fixture.commit_contribution(contribution.as_mut());
    assert_eq!(1, fixture.server().num_commit_messages());
    assert!(fixture.server().has_commit_entity(&hash));
    let entity = fixture.server().last_committed_entity(&hash).clone();
    let sent = specifics_of(&entity);
    assert!(sent.has_send_tab_to_self());
    let committed = sent.send_tab_to_self();
    // URL and Title should remain in plaintext.
    assert_eq!("https://example.com", committed.url());
    // Page context should be encrypted and cleared from plaintext.
    assert!(committed.page_context.is_none());
    let encrypted_page_context = committed
        .encrypted_page_context
        .as_ref()
        .expect("the page context is encrypted");
    assert!(!encrypted_page_context
        .blob
        .as_deref()
        .unwrap_or("")
        .is_empty());
}

/// `TEST_F(DataTypeWorkerSendTabToSelfTest, SendTabToSelfReceiveWithEncryptedPageContext)`:
/// an encrypted page context from another device is decrypted.
#[test]
fn send_tab_to_self_receive_with_encrypted_page_context() {
    let mut fixture = Fixture::with_data_type(DataType::SendTabToSelf);
    fixture.normal_initialize();
    fixture.add_pending_key_without_enabling_encryption();
    fixture.decrypt_pending_key();
    fixture.worker().on_cryptographer_change();

    let guid = "guid";
    let hash = stts_hash(guid);
    // Create an entity with field-level encryption.
    let page_context = page_context_with_text_start("sensitive context");
    // Use a different cryptographer to encrypt, simulating another device.
    let other_cryptographer = FakeCryptographer::from_single_primary_key(&Fixture::nth_key_name(1));
    let mut encrypted_page_context = EncryptedData::default();
    assert!(other_cryptographer.encrypt(&page_context, &mut encrypted_page_context));
    let specifics = stts_entity_specifics(SendTabToSelfSpecifics {
        guid: Some(guid.to_owned()),
        url: Some("https://example.com".to_owned()),
        encrypted_page_context: Some(encrypted_page_context),
        ..Default::default()
    });
    let update = fixture.server_update_for_hash(10, &hash, &specifics);
    fixture.process_raw(&[&update]);
    fixture.apply_updates();

    // Expect at least 1 update response. OnCryptographerChange might have been
    // called multiple times during setup.
    assert!(fixture.processor().num_update_responses() >= 1);
    assert!(fixture.processor().has_update_response(&hash));
    let (encryption_key_name, received_specifics) =
        fixture.processor().with_update_response(&hash, |response| {
            (
                response.encryption_key_name.clone(),
                response.entity.specifics.clone(),
            )
        });
    // Note: Even though the `page_context` is encrypted, the encryption key name
    // (used for full encryption) should not be set.
    assert!(encryption_key_name.is_empty());
    let received_stts = received_specifics.send_tab_to_self();
    assert_eq!("https://example.com", received_stts.url());
    // Page context should be decrypted.
    assert!(received_stts.page_context.is_some());
    assert_eq!(
        Some("sensitive context".to_owned()),
        page_context_text_start(received_stts)
    );
    assert!(received_stts.encrypted_page_context.is_none());
}

/// `TEST_F(DataTypeWorkerSendTabToSelfTest, SendTabToSelfReceiveWithEncryptedPageContextButMissingKeys)`:
/// a page context that cannot be decrypted is dropped, and the rest arrives.
#[test]
fn send_tab_to_self_receive_with_encrypted_page_context_but_missing_keys() {
    let mut fixture = Fixture::with_data_type(DataType::SendTabToSelf);
    fixture.normal_initialize();

    let guid = "guid";
    let hash = stts_hash(guid);
    // Create an entity with field-level encryption.
    let page_context = page_context_with_text_start("sensitive context");
    // Use a different cryptographer to encrypt, simulating another device, using
    // a key that the worker does not have yet.
    let other_cryptographer = FakeCryptographer::from_single_primary_key(&Fixture::nth_key_name(1));
    let mut encrypted_page_context = EncryptedData::default();
    assert!(other_cryptographer.encrypt(&page_context, &mut encrypted_page_context));
    assert!(!fixture.cryptographer.can_decrypt(&encrypted_page_context));
    let specifics = stts_entity_specifics(SendTabToSelfSpecifics {
        guid: Some(guid.to_owned()),
        url: Some("https://example.com".to_owned()),
        encrypted_page_context: Some(encrypted_page_context),
        ..Default::default()
    });
    let update = fixture.server_update_for_hash(10, &hash, &specifics);
    fixture.process_raw(&[&update]);
    fixture.apply_updates();

    // Expect at least 1 update response. OnCryptographerChange might have been
    // called multiple times during setup.
    assert!(fixture.processor().num_update_responses() >= 1);
    assert!(fixture.processor().has_update_response(&hash));
    let received_specifics = fixture
        .processor()
        .with_update_response(&hash, |response| response.entity.specifics.clone());
    let received_stts = received_specifics.send_tab_to_self();
    assert_eq!("https://example.com", received_stts.url());
    // Page context should be absent, since it could not be decrypted.
    assert!(received_stts.page_context.is_none());
    assert!(received_stts.encrypted_page_context.is_none());
}

/// `TEST_F(DataTypeWorkerSendTabToSelfTest, SendTabToSelfCommitWithPageContextAndFullEncryption)`:
/// the whole specifics are encrypted, and the page context is not encrypted
/// again.
#[test]
fn send_tab_to_self_commit_with_page_context_and_full_encryption() {
    let mut fixture = Fixture::with_data_type(DataType::SendTabToSelf);
    fixture.normal_initialize();
    fixture.add_pending_key();
    fixture.decrypt_pending_key();
    fixture.worker().on_cryptographer_change();

    let hash = stts_hash("guid");
    let request = fixture.generate_commit_request_for_hash(&hash, &stts_commit_specifics());
    fixture.processor().set_commit_request(request);
    let mut contribution = fixture
        .worker()
        .get_contribution(usize::MAX, usize::MAX)
        .expect("a contribution");
    fixture.commit_contribution(contribution.as_mut());
    assert_eq!(1, fixture.server().num_commit_messages());
    assert!(fixture.server().has_commit_entity(&hash));
    let entity = fixture.server().last_committed_entity(&hash).clone();

    // The entire specifics should be encrypted.
    // AddDefaultFieldValue re-adds the SendTabToSelfSpecifics after encryption,
    // but it should be empty.
    let sent = specifics_of(&entity);
    assert!(sent.has_send_tab_to_self());
    assert!(sent.send_tab_to_self().url().is_empty());
    assert!(sent.send_tab_to_self().guid().is_empty());
    assert!(sent.has_encrypted());

    // Decrypt the whole thing to verify the contents.
    let mut decrypted_specifics = EntitySpecifics::default();
    assert!(fixture
        .cryptographer
        .decrypt(sent.encrypted(), &mut decrypted_specifics));
    let stts = decrypted_specifics.send_tab_to_self();
    assert_eq!("https://example.com", stts.url());
    // Since the entire specifics was encrypted, the `page_context` field should
    // not be encrypted again.
    assert!(stts.page_context.is_some());
    assert!(stts.encrypted_page_context.is_none());
}

/// `TEST_F(DataTypeWorkerSendTabToSelfTest, SendTabToSelfReceiveWithPageContextAndFullEncryption)`:
/// a fully encrypted send-tab-to-self entity is decrypted, page context included.
#[test]
fn send_tab_to_self_receive_with_page_context_and_full_encryption() {
    let mut fixture = Fixture::with_data_type(DataType::SendTabToSelf);
    fixture.normal_initialize();
    fixture.add_pending_key_without_enabling_encryption();
    fixture.decrypt_pending_key();
    fixture.worker().enable_encryption();
    fixture.worker().on_cryptographer_change();

    let guid = "guid";
    let hash = stts_hash(guid);
    // Create an entity with full encryption.
    let specifics = stts_entity_specifics(SendTabToSelfSpecifics {
        guid: Some(guid.to_owned()),
        url: Some("https://example.com".to_owned()),
        page_context: Some(page_context_with_text_start("sensitive context")),
        ..Default::default()
    });
    // Use a different cryptographer to encrypt, simulating another device.
    // Since the entire specifics is encrypted, the `page_context` field does not
    // get encrypted separately.
    let other_cryptographer = FakeCryptographer::from_single_primary_key(&Fixture::nth_key_name(1));
    let mut encrypted = EncryptedData::default();
    assert!(other_cryptographer.encrypt(&specifics, &mut encrypted));
    assert!(fixture.cryptographer.can_decrypt(&encrypted));
    let encrypted_specifics = EntitySpecifics {
        encrypted: Some(encrypted),
        ..Default::default()
    };
    let update = fixture.server_update_for_hash(10, &hash, &encrypted_specifics);
    fixture.process_raw(&[&update]);
    fixture.apply_updates();

    assert!(fixture.processor().num_update_responses() >= 1);
    let (encryption_key_name, received_specifics) =
        fixture.processor().with_update_response(&hash, |response| {
            (
                response.encryption_key_name.clone(),
                response.entity.specifics.clone(),
            )
        });
    assert!(!encryption_key_name.is_empty());
    // The worker should have decrypted the specifics, and both "regular" fields
    // and the page context should be available.
    let received_stts = received_specifics.send_tab_to_self();
    assert_eq!("https://example.com", received_stts.url());
    assert!(received_stts.page_context.is_some());
    assert_eq!(
        Some("sensitive context".to_owned()),
        page_context_text_start(received_stts)
    );
    assert!(received_stts.encrypted_page_context.is_none());
}

/// `ClientTagHash::FromUnhashed(SHARED_TAB_GROUP_DATA, tag)`.
fn shared_tab_group_tag_hash(tag: &str) -> ClientTagHash {
    ClientTagHash::from_unhashed(
        &ReferenceSha1Primitives,
        DataType::SharedTabGroupData,
        tag.as_bytes(),
    )
}

/// The specifics of a shared tab group with the given GUID.
fn shared_tab_group_specifics(guid: &str) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::SharedTabGroupData(
            chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics {
                guid: Some(guid.to_owned()),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

/// `CollaborationMetadata::ForLocalChange(GaiaId(), CollaborationId(id))`.
fn collaboration_metadata_for_local_change(
    collaboration_id: &str,
) -> components_password_manager_s3::collaboration_metadata::CollaborationMetadata {
    components_password_manager_s3::collaboration_metadata::CollaborationMetadata::for_local_change(
        &Default::default(),
        &components_sync_s4::base::collaboration_id::CollaborationId::new(
            collaboration_id.to_owned(),
        ),
    )
}

// Analogous fixture to DataTypeWorkerTest but uses SHARED_TAB_GROUP_DATA
// instead of PREFERENCES, in order to test special shared types behavior.

#[test]
fn should_clear_updates_for_inactive_collaborations_during_sync_cycle() {
    let mut fixture = Fixture::with_data_type(DataType::SharedTabGroupData);
    fixture.normal_initialize();

    // Simulate multiple GetUpdates requests when a collaboration becomes inactive
    // during the second GetUpdates.
    fixture
        .server_mut()
        .add_collaboration("inactive_collaboration");
    fixture
        .server_mut()
        .add_collaboration("active_collaboration");

    let specifics = shared_tab_group_specifics("guid");
    let entity_inactive = fixture.server_mut().update_from_server_with_collaboration(
        10,
        &shared_tab_group_tag_hash("client_tag_2"),
        &specifics,
        &collaboration_metadata_for_local_change("inactive_collaboration"),
    );
    let entity_active = fixture.server_mut().update_from_server_with_collaboration(
        10,
        &shared_tab_group_tag_hash("client_tag_1"),
        &specifics,
        &collaboration_metadata_for_local_change("active_collaboration"),
    );

    let progress = fixture.server().progress();
    fixture.process_raw_with_progress(&progress, &[&entity_inactive, &entity_active]);
    assert_eq!(0, fixture.processor().num_update_responses());

    // The next GetUpdates does not return new entities but returns only one
    // collaboration.
    fixture
        .server_mut()
        .remove_collaboration("inactive_collaboration");
    let progress = fixture.server().progress();
    fixture.process_raw_with_progress(&progress, &[]);
    assert_eq!(0, fixture.processor().num_update_responses());

    fixture.apply_updates();

    // Only one of the two updates should arrive to the processor, from the
    // active collaboration.
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture
        .processor()
        .with_nth_update_response(0, |list| assert_eq!(1, list.len()));

    let collaboration_metadata = fixture
        .processor()
        .with_nth_update_response(0, |list| list[0].entity.collaboration_metadata.clone());
    let collaboration_metadata =
        collaboration_metadata.expect("the shared entity has collaboration metadata");
    assert_eq!(
        "active_collaboration",
        collaboration_metadata.collaboration_id().value()
    );

    // Verify also that the last GC directive is propagated to the processor.
    let collaboration_gc = fixture
        .processor()
        .nth_gc_directive(0)
        .collaboration_gc
        .expect("the directive has collaboration GC");
    assert_eq!(
        vec!["active_collaboration".to_owned()],
        collaboration_gc.active_collaboration_ids
    );
}

#[test]
fn should_drop_inactive_collaboration_updates_in_same_or_subsequent_response() {
    let mut fixture = Fixture::with_data_type(DataType::SharedTabGroupData);
    fixture.normal_initialize();

    fixture
        .server_mut()
        .add_collaboration("active_collaboration");

    let entity_inactive = fixture.server_mut().update_from_server_with_collaboration(
        10,
        &shared_tab_group_tag_hash("client_tag_inactive"),
        &shared_tab_group_specifics("guid_inactive"),
        &collaboration_metadata_for_local_change("inactive_collaboration"),
    );
    let entity_active = fixture.server_mut().update_from_server_with_collaboration(
        10,
        &shared_tab_group_tag_hash("client_tag_active"),
        &shared_tab_group_specifics("guid_active"),
        &collaboration_metadata_for_local_change("active_collaboration"),
    );

    // Send both entities in the same GetUpdatesResponse whose collaboration_gc
    // only lists `active_collaboration`.
    let progress = fixture.server().progress();
    fixture.process_raw_with_progress(&progress, &[&entity_inactive, &entity_active]);

    // A subsequent GetUpdatesResponse in the same sync cycle without a
    // gc_directive should still filter out inactive-collaboration updates using
    // `pending_gc_directive_`.
    let entity_inactive_2 = fixture.server_mut().update_from_server_with_collaboration(
        10,
        &shared_tab_group_tag_hash("client_tag_inactive_2"),
        &shared_tab_group_specifics("guid_inactive_2"),
        &collaboration_metadata_for_local_change("inactive_collaboration"),
    );
    let mut progress_without_gc = fixture.server().progress();
    progress_without_gc.gc_directive = None;
    fixture.process_raw_with_progress(&progress_without_gc, &[&entity_inactive_2]);

    fixture.apply_updates();

    assert_eq!(1, fixture.processor().num_update_responses());
    fixture
        .processor()
        .with_nth_update_response(0, |list| assert_eq!(1, list.len()));

    let (guid, collaboration_id) = fixture.processor().with_nth_update_response(0, |list| {
        let entity = &list[0].entity;
        let guid = entity
            .specifics
            .shared_tab_group_data()
            .guid
            .clone()
            .unwrap_or_default();
        let collaboration_id = entity
            .collaboration_metadata
            .as_ref()
            .map(|metadata| metadata.collaboration_id().value().to_owned());
        (guid, collaboration_id)
    });
    assert_eq!("guid_active", guid);
    assert_eq!(Some("active_collaboration".to_owned()), collaboration_id);

    let collaboration_gc = fixture
        .processor()
        .nth_gc_directive(0)
        .collaboration_gc
        .expect("the directive has collaboration GC");
    assert_eq!(
        vec!["active_collaboration".to_owned()],
        collaboration_gc.active_collaboration_ids
    );
}

#[test]
fn should_populate_attribution_data() {
    let collaboration_id = "collaboration";
    let mut fixture = Fixture::with_data_type(DataType::SharedTabGroupData);
    fixture.normal_initialize();
    fixture.server_mut().add_collaboration(collaboration_id);

    let mut collaboration_metadata_proto =
        chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata {
            collaboration_id: Some(collaboration_id.to_owned()),
            ..Default::default()
        };
    collaboration_metadata_proto.creation_attribution = Some(
        chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_Attribution {
            obfuscated_gaia_id: Some("creator_user_id".to_owned()),
            ..Default::default()
        },
    );
    collaboration_metadata_proto.last_update_attribution = Some(
        chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_Attribution {
            obfuscated_gaia_id: Some("updater_user_id".to_owned()),
            ..Default::default()
        },
    );

    let entity = fixture.server_mut().update_from_server_with_collaboration(
        10,
        &shared_tab_group_tag_hash("client_tag_2"),
        &shared_tab_group_specifics("guid"),
        &components_password_manager_s3::collaboration_metadata::CollaborationMetadata::from_remote_proto(
            &collaboration_metadata_proto,
        ),
    );

    fixture.process_raw(&[&entity]);
    fixture.apply_updates();
    assert_eq!(1, fixture.processor().num_update_responses());
    fixture
        .processor()
        .with_nth_update_response(0, |list| assert_eq!(1, list.len()));

    let metadata = fixture
        .processor()
        .with_nth_update_response(0, |list| list[0].entity.collaboration_metadata.clone())
        .expect("the shared entity has collaboration metadata");
    assert_eq!("creator_user_id", metadata.created_by().as_str());
    assert_eq!("updater_user_id", metadata.last_updated_by().as_str());
}

// The password sharing invitation tests of `data_type_worker_unittest.cc`.

/// `PublicKeyToProto(raw_public_key, version)`.
fn public_key_to_proto(
    raw_public_key: &[u8],
    version: i32,
) -> chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey {
    chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey {
        x25519_public_key: Some(raw_public_key.to_vec()),
        version: Some(version),
        ..Default::default()
    }
}

/// `CreateIncomingPasswordSharingInvitation`: the unencrypted fields, then the
/// password data encrypted for the cryptographer's own public key.
fn create_incoming_password_sharing_invitation(
    invitation_guid: &str,
    signon_realm: &str,
    username_value: &str,
    password_value: &str,
    sender_name: &str,
    recipient_key_version: u32,
    cryptographer: &FakeCryptographer,
) -> IncomingPasswordSharingInvitationSpecifics {
    use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::{
        PasswordSharingInvitationData, PasswordSharingInvitationData_PasswordGroupData,
        PasswordSharingInvitationData_PasswordGroupElementData, UserDisplayInfo, UserInfo,
    };

    let password_data = PasswordSharingInvitationData {
        password_group_data: Some(PasswordSharingInvitationData_PasswordGroupData {
            username_value: Some(username_value.to_owned()),
            password_value: Some(password_value.to_owned()),
            element_data: vec![PasswordSharingInvitationData_PasswordGroupElementData {
                signon_realm: Some(signon_realm.to_owned()),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let serialized = password_data.encode();
    let raw_public_key = cryptographer.get_cross_user_sharing_raw_public_key();
    let encrypted = cryptographer
        .auth_encrypt_for_cross_user_sharing(&serialized, &raw_public_key)
        .expect("the fake encrypts");

    IncomingPasswordSharingInvitationSpecifics {
        guid: Some(invitation_guid.to_owned()),
        recipient_key_version: Some(recipient_key_version),
        sender_info: Some(UserInfo {
            user_display_info: Some(UserDisplayInfo {
                display_name: Some(sender_name.to_owned()),
                ..Default::default()
            }),
            cross_user_sharing_public_key: Some(public_key_to_proto(&raw_public_key, 0)),
            ..Default::default()
        }),
        encrypted_password_sharing_invitation_data: Some(encrypted.ciphertext),
        ..Default::default()
    }
}

#[test]
fn should_encrypt_outgoing_password_sharing_invitation() {
    use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::{
        OutgoingPasswordSharingInvitationSpecifics, PasswordSharingInvitationData,
        PasswordSharingInvitationData_PasswordGroupData,
    };

    const SENDER_KEY_VERSION: u32 = 5;
    let mut fixture = Fixture::with_data_type(DataType::OutgoingPasswordSharingInvitation);
    fixture.initialize_commit_only(DataType::OutgoingPasswordSharingInvitation);
    fixture
        .cryptographer
        .select_primary_cross_user_sharing_key_version(SENDER_KEY_VERSION);

    let specifics = EntitySpecifics {
        specifics_variant: Some(
            EntitySpecifics_SpecificsVariantOneof::OutgoingPasswordSharingInvitation(
                OutgoingPasswordSharingInvitationSpecifics {
                    client_only_unencrypted_data: Some(PasswordSharingInvitationData {
                        password_group_data: Some(
                            PasswordSharingInvitationData_PasswordGroupData {
                                password_value: Some("password".to_owned()),
                                ..Default::default()
                            },
                        ),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ),
        ),
        ..Default::default()
    };
    let request = fixture.generate_commit_request_for_hash(&fixture.hash(TAG1), &specifics);
    fixture.processor().set_commit_request(request);
    fixture.do_successful_commit();

    assert_eq!(1, fixture.server().num_commit_messages());
    let message = fixture.server().nth_commit_message(0);
    let entries = &message.commit.as_ref().expect("a commit").entries;
    assert_eq!(1, entries.len());
    let sent = entries[0]
        .specifics
        .as_ref()
        .and_then(|s| s.specifics_variant.as_ref());
    let Some(EntitySpecifics_SpecificsVariantOneof::OutgoingPasswordSharingInvitation(sent)) = sent
    else {
        panic!("the specifics must be outgoing password sharing invitations");
    };
    assert!(sent.encrypted_password_sharing_invitation_data.is_some());
    assert!(sent.client_only_unencrypted_data.is_none());
    assert_eq!(Some(SENDER_KEY_VERSION), sent.sender_key_version);
}

#[test]
fn should_decrypt_incoming_password_sharing_invitation() {
    const SIGNON_REALM: &str = "http://www.example.com";
    const USERNAME_VALUE: &str = "good username";
    const PASSWORD_VALUE: &str = "very strong password";
    const INVITATION_GUID: &str = "some guid";
    const SENDER_NAME: &str = "Sender Name";
    const RECIPIENT_KEY_VERSION: u32 = 0;

    let mut fixture = Fixture::with_data_type(DataType::IncomingPasswordSharingInvitation);
    fixture.normal_initialize();

    let invitation = create_incoming_password_sharing_invitation(
        INVITATION_GUID,
        SIGNON_REALM,
        USERNAME_VALUE,
        PASSWORD_VALUE,
        SENDER_NAME,
        RECIPIENT_KEY_VERSION,
        &fixture.cryptographer,
    );
    let specifics = EntitySpecifics {
        specifics_variant: Some(
            EntitySpecifics_SpecificsVariantOneof::IncomingPasswordSharingInvitation(invitation),
        ),
        ..Default::default()
    };
    let hash = fixture.hash(TAG1);
    let entity = fixture
        .server_mut()
        .update_from_server(10, &hash, &specifics);
    fixture.deliver(&[&entity], true);

    assert!(fixture.processor().has_update_response(&hash));
    fixture.processor().with_update_response(&hash, |update| {
        // The encrypted fields are decrypted, and the unencrypted fields are
        // carried over.
        let received = update
            .entity
            .specifics
            .incoming_password_sharing_invitation();
        assert!(!received.has_encrypted_password_sharing_invitation_data());
        assert!(!update.entity.specifics.has_encrypted());
        assert_eq!(INVITATION_GUID, received.guid());
        assert_eq!(RECIPIENT_KEY_VERSION, received.recipient_key_version());
        assert_eq!(
            SENDER_NAME,
            received.sender_info().user_display_info().display_name()
        );

        assert!(received.has_client_only_unencrypted_data());
        let password_data = received.client_only_unencrypted_data();
        let group = password_data.password_group_data();
        assert_eq!(USERNAME_VALUE, group.username_value());
        assert_eq!(PASSWORD_VALUE, group.password_value());
        assert_eq!(
            SIGNON_REALM,
            group.element_data.first().map_or("", |e| e.signon_realm())
        );
    });
}

#[test]
fn should_ignore_corrupted_invitation() {
    let mut fixture = Fixture::with_data_type(DataType::IncomingPasswordSharingInvitation);
    fixture.normal_initialize();

    let mut invitation = create_incoming_password_sharing_invitation(
        "guid",
        "signon_realm",
        "username_value",
        "password_value",
        "sender_name",
        0,
        &fixture.cryptographer,
    );
    invitation.encrypted_password_sharing_invitation_data = Some(b"corrupted blob".to_vec());
    let specifics = EntitySpecifics {
        specifics_variant: Some(
            EntitySpecifics_SpecificsVariantOneof::IncomingPasswordSharingInvitation(invitation),
        ),
        ..Default::default()
    };
    let hash = fixture.hash(TAG1);
    let entity = fixture
        .server_mut()
        .update_from_server(10, &hash, &specifics);
    fixture.deliver(&[&entity], true);

    // No update reaches the processor, and the worker is not blocked for
    // encryption, which invitations never are.
    assert!(!fixture.processor().has_update_response(&hash));
    assert!(!fixture.worker().block_for_encryption());
}

/// `base::UmaHistogramLongTimes` stores the millisecond count as a 32-bit
/// sample (`saturated_cast<Sample32>`). A latency beyond that range saturates.
#[test]
fn nudged_update_latency_saturates_to_32_bit_sample() {
    let histograms = Histograms::default();
    let name = "Sync.NudgedUpdateLatency.PREFERENCE";
    log_nudged_update_latency(
        &histograms,
        DataType::Preferences,
        TimeDelta::from_millis(10_000_000_000),
    );
    log_nudged_update_latency(
        &histograms,
        DataType::Preferences,
        TimeDelta::from_millis(-5),
    );
    log_nudged_update_latency(
        &histograms,
        DataType::Preferences,
        TimeDelta::from_millis(42),
    );
    assert_eq!(vec![i64::from(i32::MAX), -5, 42], histograms.samples(name));
}
