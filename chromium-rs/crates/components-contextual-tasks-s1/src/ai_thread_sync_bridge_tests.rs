// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `ai_thread_sync_bridge_unittest.cc`.
//!
//! The C++ fixture uses an in-memory `DataTypeStore` and a mock change
//! processor. The store here is [`FakeStore`], which answers at once, and the
//! processor is [`FakeProcessor`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
use components_history_s2::model::entity_change::EntityChange;
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::deletion_origin::DeletionOrigin;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::model::data_batch::DataBatch;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::{ModelError, ModelErrorType};
use components_sync_s5::data_type_store::{
    CallbackWithResult, ReadAllDataCallback, ReadMetadataCallback, Record, RecordList,
};
use components_sync_s5::data_type_sync_bridge::DataTypeSyncBridge;
use components_sync_s5::entity_data::EntityData;
use components_sync_s5::in_memory_metadata_change_list::InMemoryMetadataChangeList;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::ai_thread_sync_bridge::{
    AiThreadDataStore, AiThreadStoreFactory, AiThreadStoreInitCallback, AiThreadSyncBridge,
    AiThreadWriteBatch,
};

const INIT_SERVER_ID: &str = "00000000-0000-0000-0000-00000000001";
const INIT_CONVERSATION_ID: &str = "init_conversation_id";
const INIT_TITLE: &str = "init_title";
const INIT_LAST_TURN_TIME_UNIX_EPOCH_MILLIS: i64 = 52;

/// The change processor of the tests. The bridge owns it.
#[derive(Default)]
struct FakeProcessor {
    remote_specifics: EntitySpecifics,
    errors: Vec<ModelErrorType>,
}

impl DataTypeLocalChangeProcessor for FakeProcessor {
    type EntityData = EntityData;
    type Bridge = ();
    type ControllerDelegate = StubControllerDelegate;

    fn put(
        &mut self,
        _storage_key: &str,
        _entity_data: Box<EntityData>,
        _metadata_change_list: &mut dyn MetadataChangeList,
    ) {
        unreachable!("not used by the AI thread bridge")
    }

    fn delete(
        &mut self,
        _storage_key: &str,
        _origin: &DeletionOrigin,
        _metadata_change_list: &mut dyn MetadataChangeList,
    ) {
        // The mock processor of the C++ test has no expectation for Delete().
    }

    fn update_storage_key(
        &mut self,
        _entity_data: &EntityData,
        _storage_key: &str,
        _metadata_change_list: &mut dyn MetadataChangeList,
    ) {
        unreachable!("not used by the AI thread bridge")
    }

    fn untrack_entity_for_storage_key(&mut self, _storage_key: &str) {
        unreachable!("not used by the AI thread bridge")
    }

    fn untrack_entity_for_client_tag_hash(&mut self, _client_tag_hash: &ClientTagHash) {
        unreachable!("not used by the AI thread bridge")
    }

    fn get_all_tracked_storage_keys(&self) -> Vec<String> {
        unreachable!("not used by the AI thread bridge")
    }

    fn is_entity_unsynced(&self, _storage_key: &str) -> bool {
        unreachable!("not used by the AI thread bridge")
    }

    fn get_entity_creation_time(&self, _storage_key: &str) -> Time {
        unreachable!("not used by the AI thread bridge")
    }

    fn get_entity_modification_time(&self, _storage_key: &str) -> Time {
        unreachable!("not used by the AI thread bridge")
    }

    fn on_model_starting(&mut self, _bridge: std::rc::Weak<Self::Bridge>) {
        unreachable!("not used by the AI thread bridge")
    }

    fn model_ready_to_sync(&mut self, _batch: Box<MetadataBatch>) {}

    fn is_tracking_metadata(&self) -> bool {
        // ON_CALL(mock_processor_, IsTrackingMetadata()).WillByDefault(true).
        true
    }

    fn tracked_gaia_id(&self) -> GaiaId {
        unreachable!("not used by the AI thread bridge")
    }

    fn tracked_cache_guid(&self) -> String {
        unreachable!("not used by the AI thread bridge")
    }

    fn report_error(&mut self, error: &ModelError) {
        self.errors.push(error.type_());
    }

    fn get_error(&self) -> Option<ModelError> {
        unreachable!("not used by the AI thread bridge")
    }

    fn get_controller_delegate(&mut self) -> std::rc::Weak<StubControllerDelegate> {
        unreachable!("not used by the AI thread bridge")
    }

    fn get_possibly_trimmed_remote_specifics(&self, _storage_key: &str) -> &EntitySpecifics {
        // ON_CALL(..., GetPossiblyTrimmedRemoteSpecifics(_)).WillByDefault(ReturnRef(default_instance)).
        &self.remote_specifics
    }

    fn unique_position_after(
        &self,
        _storage_key_before: &str,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        unreachable!("not used by the AI thread bridge")
    }

    fn unique_position_before(
        &self,
        _storage_key_after: &str,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        unreachable!("not used by the AI thread bridge")
    }

    fn unique_position_between(
        &self,
        _storage_key_before: &str,
        _storage_key_after: &str,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        unreachable!("not used by the AI thread bridge")
    }

    fn unique_position_for_initial_entity(
        &self,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        unreachable!("not used by the AI thread bridge")
    }

    fn get_unique_position_for_storage_key(&self, _storage_key: &str) -> UniquePosition {
        unreachable!("not used by the AI thread bridge")
    }

    fn get_weak_ptr(this: &Rc<Self>) -> std::rc::Weak<Self> {
        Rc::downgrade(this)
    }
}

/// The controller delegate of the processor. The bridge does not use it.
struct StubControllerDelegate;

impl DataTypeControllerDelegate for StubControllerDelegate {
    type ActivationResponse = ();

    fn on_sync_starting(
        &mut self,
        _request: &DataTypeActivationRequest,
        _callback: Box<dyn FnOnce(Box<()>)>,
    ) {
        unreachable!("not used by this test")
    }

    fn on_sync_stopping(&mut self, _metadata_fate: SyncStopMetadataFate) {
        unreachable!("not used by this test")
    }

    fn get_unsynced_data_count(&mut self, _callback: Box<dyn FnOnce(usize)>) {
        unreachable!("not used by this test")
    }

    fn get_all_nodes_for_debugging(
        &mut self,
        _callback: Box<dyn FnOnce(chromium_base::value::List)>,
    ) {
        unreachable!("not used by this test")
    }

    fn get_type_entities_count_for_debugging(
        &self,
        _callback: Box<dyn FnOnce(&TypeEntitiesCount)>,
    ) {
        unreachable!("not used by this test")
    }

    fn record_memory_usage_and_counts_histograms(&mut self) {
        unreachable!("not used by this test")
    }

    fn clear_metadata_if_stopped(&mut self) {
        unreachable!("not used by this test")
    }

    fn report_bridge_error_for_test(&mut self) {
        unreachable!("not used by this test")
    }
}

/// The records of [`FakeStore`], shared with its write batches.
type Records = Rc<RefCell<BTreeMap<String, Vec<u8>>>>;

/// The write batch of [`FakeStore`]. Its writes go to the records at once:
/// the store answers without a delay, so no read sees a batch in between.
struct FakeWriteBatch {
    records: Records,
    metadata: Box<dyn MetadataChangeList>,
}

impl AiThreadWriteBatch for FakeWriteBatch {
    fn write_data(&mut self, storage_key: &str, data: &[u8]) {
        self.records
            .borrow_mut()
            .insert(storage_key.to_owned(), data.to_vec());
    }

    fn delete_data(&mut self, storage_key: &str) {
        self.records.borrow_mut().remove(storage_key);
    }

    fn metadata_change_list(&mut self) -> &mut dyn MetadataChangeList {
        self.metadata.as_mut()
    }
}

/// An in-memory store that answers at once.
#[derive(Default)]
struct FakeStore {
    records: Records,
}

impl AiThreadDataStore for FakeStore {
    fn create_write_batch(
        &mut self,
        metadata_change_list: Option<Box<dyn MetadataChangeList>>,
    ) -> Box<dyn AiThreadWriteBatch> {
        Box::new(FakeWriteBatch {
            records: Rc::clone(&self.records),
            metadata: metadata_change_list
                .unwrap_or_else(|| Box::new(InMemoryMetadataChangeList::new())),
        })
    }

    fn commit_write_batch(
        &mut self,
        _write_batch: Box<dyn AiThreadWriteBatch>,
        callback: CallbackWithResult,
    ) {
        callback(None);
    }

    fn read_all_data(&mut self, callback: ReadAllDataCallback) {
        let records: RecordList = self
            .records
            .borrow()
            .iter()
            .map(|(id, data)| Record {
                id: id.clone(),
                data: data.clone(),
            })
            .collect();
        callback(None, Some(records));
    }

    fn read_all_metadata(&mut self, callback: ReadMetadataCallback) {
        callback(None, Some(Box::new(MetadataBatch::default())));
    }

    fn delete_all_data_and_metadata(
        &mut self,
        _metadata_change_list: Box<dyn MetadataChangeList>,
        callback: CallbackWithResult,
    ) {
        self.records.borrow_mut().clear();
        callback(None);
    }
}

/// The store factory of the fixture: the store is created at once.
fn store_factory() -> AiThreadStoreFactory {
    Box::new(|data_type: DataType, init: AiThreadStoreInitCallback| {
        assert_eq!(data_type, DataType::AiThread);
        init(None, Some(Box::new(FakeStore::default())));
    })
}

fn new_bridge() -> AiThreadSyncBridge<FakeProcessor> {
    AiThreadSyncBridge::new(FakeProcessor::default(), store_factory())
}

fn ai_thread_data(server_id: &str, title: &str, conversation_turn_id: &str) -> EntityData {
    let mut data = EntityData::default();
    let specifics = AiThreadSpecifics {
        server_id: Some(server_id.to_owned()),
        title: Some(title.to_owned()),
        conversation_turn_id: Some(conversation_turn_id.to_owned()),
        ..Default::default()
    };
    data.specifics.specifics_variant =
        Some(EntitySpecifics_SpecificsVariantOneof::AiThread(specifics));
    data
}

fn add_change(storage_key: &str, data: EntityData) -> Box<EntityChange> {
    EntityChange::create_add(storage_key, data)
}

fn title_of(data: &EntityData) -> &str {
    data.specifics.ai_thread().title()
}

fn drain(mut batch: Box<dyn DataBatch<Entity = EntityData>>) -> Vec<(String, Box<EntityData>)> {
    let mut out = Vec::new();
    while batch.has_next() {
        out.push(batch.next());
    }
    out
}

fn millis_since_epoch(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_millis()
}

#[test]
fn get_data_for_commit() {
    let mut bridge = new_bridge();
    let data = ai_thread_data("server_id_1", "Title 1", "turn_id_1");
    let change_list = vec![add_change("server_id_1", data)];
    bridge.merge_full_sync_data(Box::new(InMemoryMetadataChangeList::new()), change_list);

    let data_batch = bridge.get_data_for_commit(vec!["server_id_1".to_owned()]);
    let entries = drain(data_batch);
    assert_eq!(entries.len(), 1);
    let (key, data) = &entries[0];
    assert_eq!(key, "server_id_1");
    assert_eq!(title_of(data), "Title 1");
}

#[test]
fn get_client_tag_and_storage_key() {
    let bridge = new_bridge();
    let mut entity_data = EntityData::default();
    let specifics = AiThreadSpecifics {
        server_id: Some("server_id_1".to_owned()),
        ..Default::default()
    };
    entity_data.specifics.specifics_variant =
        Some(EntitySpecifics_SpecificsVariantOneof::AiThread(specifics));

    assert_eq!(bridge.get_client_tag(&entity_data), "server_id_1");
    assert_eq!(bridge.get_storage_key(&entity_data), "server_id_1");
}

#[test]
fn trim_all_supported_fields_from_remote_specifics() {
    let bridge = new_bridge();
    let mut specifics = EntitySpecifics::default();
    let ai_thread = AiThreadSpecifics {
        server_id: Some("server_id_1".to_owned()),
        title: Some("Title 1".to_owned()),
        conversation_turn_id: Some("turn_id_1".to_owned()),
        ..Default::default()
    };
    specifics.specifics_variant = Some(EntitySpecifics_SpecificsVariantOneof::AiThread(ai_thread));

    let trimmed = bridge.trim_all_supported_fields_from_remote_specifics(&specifics);
    assert!(!trimmed.ai_thread().has_server_id());
    assert!(!trimmed.ai_thread().has_title());
    assert!(!trimmed.ai_thread().has_conversation_turn_id());
}

#[test]
fn merge_full_sync_data_and_get_all_data() {
    let mut bridge = new_bridge();
    let change_list = vec![
        add_change(
            "server_id_1",
            ai_thread_data("server_id_1", "Title 1", "turn_id_1"),
        ),
        add_change(
            "server_id_2",
            ai_thread_data("server_id_2", "Title 2", "turn_id_2"),
        ),
    ];
    let error =
        bridge.merge_full_sync_data(Box::new(InMemoryMetadataChangeList::new()), change_list);
    assert!(error.is_none());

    let entries = drain(bridge.get_all_data_for_debugging());
    let results: BTreeMap<String, String> = entries
        .iter()
        .map(|(key, data)| (key.clone(), title_of(data).to_owned()))
        .collect();
    assert_eq!(results.len(), 2);
    assert_eq!(results["server_id_1"], "Title 1");
    assert_eq!(results["server_id_2"], "Title 2");
}

#[test]
fn apply_incremental_sync_changes() {
    let mut bridge = new_bridge();
    let add = vec![add_change(
        "server_id_1",
        ai_thread_data("server_id_1", "Title 1", "turn_id_1"),
    )];
    let error =
        bridge.apply_incremental_sync_changes(Box::new(InMemoryMetadataChangeList::new()), add);
    assert!(error.is_none());

    let entries = drain(bridge.get_all_data_for_debugging());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].0, "server_id_1");
    assert_eq!(title_of(&entries[0].1), "Title 1");

    let delete = vec![EntityChange::create_delete(
        "server_id_1",
        EntityData::default(),
    )];
    let error =
        bridge.apply_incremental_sync_changes(Box::new(InMemoryMetadataChangeList::new()), delete);
    assert!(error.is_none());

    assert!(drain(bridge.get_all_data_for_debugging()).is_empty());
}

#[test]
fn get_thread() {
    let mut bridge = new_bridge();
    let change_list = vec![add_change(
        "server_id_1",
        ai_thread_data("server_id_1", "Title 1", "turn_id_1"),
    )];
    bridge.merge_full_sync_data(Box::new(InMemoryMetadataChangeList::new()), change_list);

    let thread = bridge.get_thread("server_id_1").expect("thread exists");
    assert_eq!(thread.server_id, "server_id_1");
    assert_eq!(thread.title, "Title 1");
    assert_eq!(thread.conversation_turn_id.as_deref(), Some("turn_id_1"));

    assert!(bridge.get_thread("not_found").is_none());
}

#[test]
fn get_threads() {
    let mut bridge = new_bridge();
    let mut data_1 = ai_thread_data("server_id_1", "Title 1", "turn_id_1");
    set_last_turn(&mut data_1, 42);
    let mut data_2 = ai_thread_data("server_id_2", "Title 2", "turn_id_2");
    set_last_turn(&mut data_2, 43);
    let change_list = vec![
        add_change("server_id_1", data_1),
        add_change("server_id_2", data_2),
    ];
    bridge.merge_full_sync_data(Box::new(InMemoryMetadataChangeList::new()), change_list);

    let threads = bridge.get_threads();
    assert_eq!(threads.len(), 2);

    let thread_1_index = if threads[0].server_id == "server_id_1" {
        0
    } else {
        1
    };
    let thread_2_index = if thread_1_index == 1 { 0 } else { 1 };

    assert_eq!(threads[thread_1_index].server_id, "server_id_1");
    assert_eq!(threads[thread_1_index].title, "Title 1");
    assert_eq!(
        threads[thread_1_index].conversation_turn_id.as_deref(),
        Some("turn_id_1")
    );
    assert_eq!(
        millis_since_epoch(threads[thread_1_index].last_turn_time),
        42
    );

    assert_eq!(threads[thread_2_index].server_id, "server_id_2");
    assert_eq!(threads[thread_2_index].title, "Title 2");
    assert_eq!(
        threads[thread_2_index].conversation_turn_id.as_deref(),
        Some("turn_id_2")
    );
    assert_eq!(
        millis_since_epoch(threads[thread_2_index].last_turn_time),
        43
    );
}

fn set_last_turn(data: &mut EntityData, millis: i64) {
    if let Some(EntitySpecifics_SpecificsVariantOneof::AiThread(specifics)) =
        &mut data.specifics.specifics_variant
    {
        specifics.last_turn_time_unix_epoch_millis = Some(millis);
    }
}

/// The fixture `AiThreadSyncBridgeTestWithInitSpecificsTest`: one thread is added in SetUp.
fn new_bridge_with_init_specifics() -> AiThreadSyncBridge<FakeProcessor> {
    let mut bridge = new_bridge();
    let mut data = ai_thread_data(INIT_SERVER_ID, INIT_TITLE, INIT_CONVERSATION_ID);
    set_last_turn(&mut data, INIT_LAST_TURN_TIME_UNIX_EPOCH_MILLIS);
    add_specifics(&mut bridge, data);
    bridge
}

fn add_specifics(bridge: &mut AiThreadSyncBridge<FakeProcessor>, data: EntityData) {
    let key = data.specifics.ai_thread().server_id().to_owned();
    let error = bridge.apply_incremental_sync_changes(
        Box::new(InMemoryMetadataChangeList::new()),
        vec![add_change(&key, data)],
    );
    assert!(error.is_none());
}

fn verify_init_specifics(bridge: &AiThreadSyncBridge<FakeProcessor>) {
    let threads = bridge.get_threads();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].server_id, INIT_SERVER_ID);
    assert_eq!(
        threads[0].conversation_turn_id.as_deref(),
        Some(INIT_CONVERSATION_ID)
    );
    assert_eq!(threads[0].title, INIT_TITLE);
    assert_eq!(
        millis_since_epoch(threads[0].last_turn_time),
        INIT_LAST_TURN_TIME_UNIX_EPOCH_MILLIS
    );
}

#[test]
fn remove_thread() {
    let mut bridge = new_bridge_with_init_specifics();
    verify_init_specifics(&bridge);

    let mut data = ai_thread_data(
        "00000000-0000-0000-0000-00000000002",
        "new_title",
        "new_conversation_id",
    );
    set_last_turn(&mut data, 999);
    add_specifics(&mut bridge, data);

    let threads = bridge.get_threads();
    assert_eq!(threads.len(), 2);
    let new_idx = if threads[0].server_id == "00000000-0000-0000-0000-00000000002" {
        0
    } else {
        1
    };
    assert_eq!(threads[new_idx].title, "new_title");
    assert_eq!(
        threads[new_idx].conversation_turn_id.as_deref(),
        Some("new_conversation_id")
    );
    assert_eq!(millis_since_epoch(threads[new_idx].last_turn_time), 999);

    let removed = threads[new_idx].clone();
    bridge.delete_thread(&removed);
    assert_eq!(bridge.get_threads().len(), 1);
}
