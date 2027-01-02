// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `gemini_thread_sync_bridge_unittest.cc`.
//!
//! The C++ fixture uses an in-memory `DataTypeStore` and a mock change
//! processor. The store here is [`FakeStore`]. The fixture with the init
//! specifics answers the store's creation later, as a store on a task runner
//! does, and the test runs the answer. The processor is [`FakeProcessor`]. The observer of the C++ tests is
//! [`RecordingObserver`], which records the calls that the C++ mock matches.
//!
//! The SHA-1 of `ClientTagHash::FromUnhashed` is the reference digest of
//! `crypto_s1`, as the tests of the sync model use it.

use std::cell::{RefCell, RefMut};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use chromium_base::value::List;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::gemini_thread_specifics::GeminiThreadSpecifics;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
use chromium_proto::wire::Message;
use components_bookmarks_s2::base_uuid::Uuid;
use components_history_s2::model::entity_change::EntityChange;
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::deletion_origin::DeletionOrigin;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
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
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::gemini_thread_sync_bridge::{
    GeminiThreadDataStore, GeminiThreadStoreFactory, GeminiThreadStoreInitCallback,
    GeminiThreadSyncBridge, GeminiThreadWriteBatch, Observer,
};

const INIT_CONVERSATION_ID: &str = "00000000-0000-0000-0000-000000000001";
const INIT_TITLE: &str = "init_title";
const INIT_LAST_TURN_TIME_UNIX_EPOCH_MILLIS: i64 = 1700000000;
const MOCK_CONVERSATION_ID: &str = "00000000-0000-0000-0000-000000000002";
const MOCK_TITLE: &str = "my_title";
const MOCK_LAST_TURN_TIME_UNIX_EPOCH_MILLIS: i64 = 1771020815;

/// The primitives of the tests. Only SHA-1 is used, and it is the real one.
struct ReferencePrimitives;

/// A SHA-1 in progress, which collects its input.
#[derive(Clone)]
struct ReferenceSha1 {
    data: Vec<u8>,
}

impl HashState for ReferenceSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }
    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.data)
    }
    fn digest_size(&self) -> usize {
        20
    }
    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

impl ObsoletePrimitives for ReferencePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }
    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }
    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by these tests")
    }
}

/// The change processor of the tests. The bridge owns it.
struct FakeProcessor {
    /// `IsTrackingMetadata()`.
    tracking: bool,
    remote_specifics: EntitySpecifics,
    errors: Vec<ModelErrorType>,
}

impl FakeProcessor {
    /// `mock_processor_` of the base fixture: `IsTrackingMetadata()` is false
    /// unless a test sets it.
    fn new(tracking: bool) -> Self {
        Self {
            tracking,
            remote_specifics: EntitySpecifics::default(),
            errors: Vec::new(),
        }
    }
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
        unreachable!("not used by the Gemini thread bridge")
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
        unreachable!("not used by the Gemini thread bridge")
    }

    fn untrack_entity_for_storage_key(&mut self, _storage_key: &str) {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn untrack_entity_for_client_tag_hash(&mut self, _client_tag_hash: &ClientTagHash) {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn get_all_tracked_storage_keys(&self) -> Vec<String> {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn is_entity_unsynced(&self, _storage_key: &str) -> bool {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn get_entity_creation_time(&self, _storage_key: &str) -> Time {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn get_entity_modification_time(&self, _storage_key: &str) -> Time {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn on_model_starting(&mut self, _bridge: Weak<Self::Bridge>) {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn model_ready_to_sync(&mut self, _batch: Box<MetadataBatch>) {}

    fn is_tracking_metadata(&self) -> bool {
        self.tracking
    }

    fn tracked_gaia_id(&self) -> GaiaId {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn tracked_cache_guid(&self) -> String {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn report_error(&mut self, error: &ModelError) {
        self.errors.push(error.type_());
    }

    fn get_error(&self) -> Option<ModelError> {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn get_controller_delegate(&mut self) -> Weak<StubControllerDelegate> {
        unreachable!("not used by the Gemini thread bridge")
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
        unreachable!("not used by the Gemini thread bridge")
    }

    fn unique_position_before(
        &self,
        _storage_key_after: &str,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn unique_position_between(
        &self,
        _storage_key_before: &str,
        _storage_key_after: &str,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn unique_position_for_initial_entity(
        &self,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn get_unique_position_for_storage_key(&self, _storage_key: &str) -> UniquePosition {
        unreachable!("not used by the Gemini thread bridge")
    }

    fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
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

    fn get_all_nodes_for_debugging(&mut self, _callback: Box<dyn FnOnce(List)>) {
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

impl GeminiThreadWriteBatch for FakeWriteBatch {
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
struct FakeStore {
    records: Records,
}

impl GeminiThreadDataStore for FakeStore {
    fn create_write_batch(
        &mut self,
        metadata_change_list: Option<Box<dyn MetadataChangeList>>,
    ) -> Box<dyn GeminiThreadWriteBatch> {
        Box::new(FakeWriteBatch {
            records: Rc::clone(&self.records),
            metadata: metadata_change_list
                .unwrap_or_else(|| Box::new(InMemoryMetadataChangeList::new())),
        })
    }

    fn commit_write_batch(
        &mut self,
        _write_batch: Box<dyn GeminiThreadWriteBatch>,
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

/// The store factory of the fixture: the store is created at once, over
/// `records`.
fn store_factory(records: Records) -> GeminiThreadStoreFactory {
    Box::new(
        move |data_type: DataType, init: GeminiThreadStoreInitCallback| {
            assert_eq!(data_type, DataType::GeminiThread);
            init(None, Some(Box::new(FakeStore { records })));
        },
    )
}

/// Store answers that wait until the test runs them, as a store that answers
/// on a task runner does.
type PendingAnswers = Rc<RefCell<Vec<Box<dyn FnOnce()>>>>;

/// The store factory of the fixture of the C++ `SetUp` that waits for the
/// store: the store is created when the test runs the pending answers.
fn deferred_store_factory(records: Records, pending: PendingAnswers) -> GeminiThreadStoreFactory {
    Box::new(
        move |data_type: DataType, init: GeminiThreadStoreInitCallback| {
            assert_eq!(data_type, DataType::GeminiThread);
            pending.borrow_mut().push(Box::new(move || {
                init(None, Some(Box::new(FakeStore { records })));
            }));
        },
    )
}

/// Shares `bridge`, and posts its store results to `queue` as tasks that run
/// [`GeminiThreadSyncBridge::process_store_results`]. A C++ callback is posted
/// to the sequence in the same way.
fn share_with_queue(
    bridge: GeminiThreadSyncBridge<FakeProcessor>,
    queue: &TaskQueue,
) -> Rc<RefCell<GeminiThreadSyncBridge<FakeProcessor>>> {
    let bridge = Rc::new(RefCell::new(bridge));
    let weak = Rc::downgrade(&bridge);
    let queue = queue.clone();
    bridge.borrow_mut().set_store_results_poster(move || {
        let weak = weak.clone();
        queue.post(move || {
            if let Some(bridge) = weak.upgrade() {
                bridge.borrow_mut().process_store_results();
            }
        });
    });
    bridge
}

/// `MockObserver`: records the calls. The C++ tests match them with
/// `SpecificsMatcher` and `UuidMatcher`, which the tests check by hand.
#[derive(Default)]
struct RecordingObserver {
    loaded: usize,
    added_or_updated: Vec<Vec<GeminiThreadSpecifics>>,
    removed: Vec<Vec<Uuid>>,
}

impl Observer for RecordingObserver {
    fn on_gemini_thread_data_store_loaded(&mut self) {
        self.loaded += 1;
    }

    fn on_gemini_thread_added_or_updated_remotely(&mut self, specifics: &[GeminiThreadSpecifics]) {
        self.added_or_updated.push(specifics.to_vec());
    }

    fn on_gemini_thread_removed_remotely(&mut self, thread_ids: &[Uuid]) {
        self.removed.push(thread_ids.to_vec());
    }
}

/// `SpecificsMatcher(conversation_id, title, last_turn_time)` on `arg[0]`.
fn matches_specifics(
    specifics: &[GeminiThreadSpecifics],
    conversation_id: &str,
    title: &str,
    last_turn_time: i64,
) -> bool {
    specifics.first().is_some_and(|first| {
        first.conversation_id() == conversation_id
            && first.title() == title
            && first.last_turn_time_unix_epoch_millis() == last_turn_time
    })
}

/// `UuidMatcher(uuid)` on `arg[0]`.
fn matches_uuid(thread_ids: &[Uuid], uuid: &str) -> bool {
    thread_ids
        .first()
        .is_some_and(|first| first.as_lowercase_string() == uuid)
}

/// The threads of a bridge, as `time` in milliseconds since the Unix epoch.
fn millis_since_unix_epoch(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_millis()
}

/// The entity of the Gemini thread specifics `conversation_id`, `title` and
/// `last_turn_time`.
fn gemini_specifics(
    conversation_id: &str,
    title: &str,
    last_turn_time: i64,
) -> GeminiThreadSpecifics {
    GeminiThreadSpecifics {
        conversation_id: Some(conversation_id.to_owned()),
        title: Some(title.to_owned()),
        last_turn_time_unix_epoch_millis: Some(last_turn_time),
        unknown_fields: Vec::new(),
    }
}

/// The entity data of a change: the specifics of a Gemini thread.
fn entity_data_with(specifics: GeminiThreadSpecifics) -> EntityData {
    let mut data = EntityData::default();
    data.specifics.specifics_variant = Some(EntitySpecifics_SpecificsVariantOneof::GeminiThread(
        specifics,
    ));
    data
}

/// `AddTestGeminiSpecifics`.
fn add_test_gemini_specifics(bridge: &mut GeminiThreadSyncBridge<FakeProcessor>) {
    let specifics = gemini_specifics(
        MOCK_CONVERSATION_ID,
        MOCK_TITLE,
        MOCK_LAST_TURN_TIME_UNIX_EPOCH_MILLIS,
    );
    let add_changes = vec![EntityChange::create_add(
        MOCK_CONVERSATION_ID,
        entity_data_with(specifics),
    )];

    let error =
        bridge.apply_incremental_sync_changes(bridge.create_metadata_change_list(), add_changes);
    assert!(error.is_none());
}

/// `VerifyTestGeminiSpecifics`.
fn verify_test_gemini_specifics(bridge: &mut GeminiThreadSyncBridge<FakeProcessor>) {
    let mut data_batch = bridge.get_all_data_for_debugging();
    assert!(data_batch.has_next());
    let (key, data) = data_batch.next();
    assert_eq!(key, MOCK_CONVERSATION_ID);
    assert_eq!(data.specifics.gemini_thread().title(), MOCK_TITLE);
    assert_eq!(
        data.specifics
            .gemini_thread()
            .last_turn_time_unix_epoch_millis(),
        MOCK_LAST_TURN_TIME_UNIX_EPOCH_MILLIS
    );

    let delete_changes = vec![EntityChange::create_delete(
        MOCK_CONVERSATION_ID,
        EntityData::default(),
    )];
    let error =
        bridge.apply_incremental_sync_changes(bridge.create_metadata_change_list(), delete_changes);
    assert!(error.is_none());

    let data_batch = bridge.get_all_data_for_debugging();
    assert!(!data_batch.has_next());
}

/// `VerifyTestGeminiSpecificsRemoved`.
fn verify_test_gemini_specifics_removed(bridge: &mut GeminiThreadSyncBridge<FakeProcessor>) {
    let data_batch = bridge.get_all_data_for_debugging();
    assert!(!data_batch.has_next());
}

/// `GeminiThreadSyncBridgeTest`: the bridge with an empty store and a processor
/// that does not track metadata.
fn new_bridge() -> GeminiThreadSyncBridge<FakeProcessor> {
    let records: Records = Rc::default();
    GeminiThreadSyncBridge::new(FakeProcessor::new(false), store_factory(records))
}

/// `GeminiThreadSyncBridgeWithInitSpecificsTest`.
struct WithInitSpecifics {
    bridge: Rc<RefCell<GeminiThreadSyncBridge<FakeProcessor>>>,
    observer: Rc<RefCell<RecordingObserver>>,
    observer_dyn: Rc<RefCell<dyn Observer>>,
}

impl WithInitSpecifics {
    /// `SetUp`: the store holds the init specifics, and the processor tracks
    /// metadata.
    fn new() -> Self {
        let records: Records = Rc::default();
        {
            // AddInitialSpecifics: one write batch, committed at once.
            let mut store = FakeStore {
                records: Rc::clone(&records),
            };
            let mut batch = store.create_write_batch(None);
            let init = gemini_specifics(
                INIT_CONVERSATION_ID,
                INIT_TITLE,
                INIT_LAST_TURN_TIME_UNIX_EPOCH_MILLIS,
            );
            batch.write_data(init.conversation_id(), &init.encode());
            store.commit_write_batch(
                batch,
                Box::new(|error| assert!(error.is_none(), "the commit must succeed")),
            );
        }
        let pending: PendingAnswers = Rc::default();
        let bridge = GeminiThreadSyncBridge::new(
            FakeProcessor::new(true),
            deferred_store_factory(Rc::clone(&records), Rc::clone(&pending)),
        );
        let queue = TaskQueue::default();
        let bridge = share_with_queue(bridge, &queue);
        let observer: Rc<RefCell<RecordingObserver>> = Rc::default();
        let observer_dyn: Rc<RefCell<dyn Observer>> = observer.clone();
        bridge
            .borrow_mut()
            .add_observer(Rc::downgrade(&observer_dyn));

        // The store answers after SetUp has added the observer. No bridge
        // method is called after this: the posted task processes the answer.
        let answers = std::mem::take(&mut *pending.borrow_mut());
        for answer in answers {
            answer();
        }
        assert_eq!(observer.borrow().loaded, 0);
        queue.run_until_idle();
        assert_eq!(observer.borrow().loaded, 1);

        Self {
            bridge,
            observer,
            observer_dyn,
        }
    }

    /// The bridge of the fixture.
    fn bridge(&self) -> RefMut<'_, GeminiThreadSyncBridge<FakeProcessor>> {
        self.bridge.borrow_mut()
    }

    /// `CreateEntityData`.
    fn create_entity_data(
        &self,
        conversation_id: &str,
        title: &str,
        last_turn_time: i64,
    ) -> EntityData {
        let mut data = entity_data_with(gemini_specifics(conversation_id, title, last_turn_time));
        let client_tag = self.bridge().get_client_tag(&data);
        data.client_tag_hash = ClientTagHash::from_unhashed(
            &ReferencePrimitives,
            DataType::GeminiThread,
            client_tag.as_bytes(),
        );
        data
    }

    /// `ThreadExists`.
    fn thread_exists(&self, server_id: &str) -> bool {
        self.bridge()
            .get_threads()
            .iter()
            .any(|thread| server_id == thread.server_id)
    }
}

impl Drop for WithInitSpecifics {
    /// `TearDown`: removes the observer.
    fn drop(&mut self) {
        self.bridge()
            .remove_observer(&Rc::downgrade(&self.observer_dyn));
    }
}

#[test]
fn apply_incremental_sync_changes() {
    let mut bridge = new_bridge();
    add_test_gemini_specifics(&mut bridge);
    verify_test_gemini_specifics(&mut bridge);
}

#[test]
fn disable_sync_changes() {
    let mut bridge = new_bridge();
    add_test_gemini_specifics(&mut bridge);
    verify_test_gemini_specifics(&mut bridge);
    bridge.apply_disable_sync_changes(bridge.create_metadata_change_list());
    verify_test_gemini_specifics_removed(&mut bridge);
}

#[test]
fn trim_all_supported_fields_from_remote_specifics() {
    let bridge = new_bridge();
    let specifics = EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::GeminiThread(
            gemini_specifics(
                MOCK_CONVERSATION_ID,
                MOCK_TITLE,
                MOCK_LAST_TURN_TIME_UNIX_EPOCH_MILLIS,
            ),
        )),
        ..Default::default()
    };

    let trimmed_specifics = bridge.trim_all_supported_fields_from_remote_specifics(&specifics);
    // The checks of the `ai_thread` fields of the result, as in the C++ test.
    assert!(trimmed_specifics.ai_thread().conversation_turn_id.is_none());
    assert!(trimmed_specifics.ai_thread().title.is_none());
    assert!(trimmed_specifics
        .ai_thread()
        .last_turn_time_unix_epoch_millis
        .is_none());
    // What the trimming must do for the Gemini thread fields: all of them are
    // cleared, so no Gemini thread is left in the result.
    assert!(!trimmed_specifics.has_gemini_thread());
}

#[test]
fn test_read_all_data() {
    let fixture = WithInitSpecifics::new();
    let specifics = fixture
        .bridge()
        .gemini_thread_specifics_for_testing()
        .get(INIT_CONVERSATION_ID)
        .cloned();
    assert!(specifics.is_some());
    let gemini_specifics = specifics.unwrap_or_default();
    assert_eq!(gemini_specifics.conversation_id(), INIT_CONVERSATION_ID);
    assert_eq!(gemini_specifics.title(), INIT_TITLE);
    assert_eq!(
        gemini_specifics.last_turn_time_unix_epoch_millis(),
        INIT_LAST_TURN_TIME_UNIX_EPOCH_MILLIS
    );
}

#[test]
fn test_add_observer() {
    let fixture = WithInitSpecifics::new();
    let data = fixture.create_entity_data("add_conversation_id", "add_title", 1);
    let storage_key = fixture.bridge().get_storage_key(&data);
    let entity_change_list = vec![EntityChange::create_add(&storage_key, data)];

    let changes = fixture.bridge().create_metadata_change_list();
    fixture
        .bridge()
        .apply_incremental_sync_changes(changes, entity_change_list);

    // EXPECT_CALL(OnGeminiThreadAddedOrUpdatedRemotely(SpecificsMatcher(...))).Times(1).
    let observer = fixture.observer.borrow();
    assert_eq!(observer.added_or_updated.len(), 1);
    assert!(matches_specifics(
        &observer.added_or_updated[0],
        "add_conversation_id",
        "add_title",
        1
    ));
}

#[test]
fn test_update_observer() {
    let fixture = WithInitSpecifics::new();
    let data = fixture.create_entity_data("update_conversation_id", "update_title", 1);
    let storage_key = fixture.bridge().get_storage_key(&data);
    let entity_change_list = vec![EntityChange::create_update(&storage_key, data)];

    let changes = fixture.bridge().create_metadata_change_list();
    fixture
        .bridge()
        .apply_incremental_sync_changes(changes, entity_change_list);

    // EXPECT_CALL(OnGeminiThreadAddedOrUpdatedRemotely(SpecificsMatcher(...))).Times(1).
    let observer = fixture.observer.borrow();
    assert_eq!(observer.added_or_updated.len(), 1);
    assert!(matches_specifics(
        &observer.added_or_updated[0],
        "update_conversation_id",
        "update_title",
        1
    ));
}

#[test]
fn test_remove_observer() {
    let fixture = WithInitSpecifics::new();
    let delete_changes = vec![EntityChange::create_delete(
        INIT_CONVERSATION_ID,
        EntityData::default(),
    )];

    let changes = fixture.bridge().create_metadata_change_list();
    fixture
        .bridge()
        .apply_incremental_sync_changes(changes, delete_changes);

    // EXPECT_CALL(OnGeminiThreadRemovedRemotely(UuidMatcher(kInitConversationId))).Times(1).
    let observer = fixture.observer.borrow();
    assert_eq!(observer.removed.len(), 1);
    assert!(matches_uuid(&observer.removed[0], INIT_CONVERSATION_ID));
}

#[test]
fn get_threads() {
    let fixture = WithInitSpecifics::new();
    let threads = fixture.bridge().get_threads();
    assert_eq!(1, threads.len());
    assert_eq!(INIT_CONVERSATION_ID, threads[0].server_id);
    assert_eq!(INIT_TITLE, threads[0].title);
    assert_eq!(
        INIT_LAST_TURN_TIME_UNIX_EPOCH_MILLIS,
        millis_since_unix_epoch(threads[0].last_turn_time)
    );
}

#[test]
fn remove_thread() {
    let fixture = WithInitSpecifics::new();
    const NEW_ID: &str = "00000000-0000-0000-0000-000000000003";
    assert!(!fixture.thread_exists(NEW_ID));
    let data = fixture.create_entity_data(NEW_ID, "new_title", 52);
    let storage_key = fixture.bridge().get_storage_key(&data);
    let entity_change_list = vec![EntityChange::create_add(&storage_key, data)];
    let changes = fixture.bridge().create_metadata_change_list();
    fixture
        .bridge()
        .apply_incremental_sync_changes(changes, entity_change_list);
    assert!(fixture.thread_exists(NEW_ID));
    let new_idx = if fixture.bridge().get_threads()[0].server_id == NEW_ID {
        0
    } else {
        1
    };
    assert_eq!(
        52,
        millis_since_unix_epoch(fixture.bridge().get_threads()[new_idx].last_turn_time)
    );
    assert_eq!("new_title", fixture.bridge().get_threads()[new_idx].title);
    let thread = fixture.bridge().get_threads()[new_idx].clone();
    fixture.bridge().delete_thread(&thread);
    assert!(!fixture.thread_exists(NEW_ID));
}

/// A store answer that comes after the bridge has returned from its calls
/// reaches the observer without another call of the bridge.
#[test]
fn late_store_answer_is_processed_by_the_posted_task() {
    let records: Records = Rc::default();
    let pending: PendingAnswers = Rc::default();
    let bridge = GeminiThreadSyncBridge::new(
        FakeProcessor::new(true),
        deferred_store_factory(records, Rc::clone(&pending)),
    );
    let queue = TaskQueue::default();
    let bridge = share_with_queue(bridge, &queue);
    let observer: Rc<RefCell<RecordingObserver>> = Rc::default();
    let observer_dyn: Rc<RefCell<dyn Observer>> = observer.clone();
    bridge
        .borrow_mut()
        .add_observer(Rc::downgrade(&observer_dyn));

    let answers = std::mem::take(&mut *pending.borrow_mut());
    assert_eq!(answers.len(), 1);
    for answer in answers {
        answer();
    }
    assert_eq!(observer.borrow().loaded, 0);
    queue.run_until_idle();
    assert_eq!(observer.borrow().loaded, 1);
}

/// A result that is queued before the poster is set is posted when the poster
/// is set.
#[test]
fn store_answer_given_before_the_poster_is_set_is_posted_at_once() {
    let records: Records = Rc::default();
    let pending: PendingAnswers = Rc::default();
    let mut bridge = GeminiThreadSyncBridge::new(
        FakeProcessor::new(true),
        deferred_store_factory(records, Rc::clone(&pending)),
    );
    for answer in std::mem::take(&mut *pending.borrow_mut()) {
        answer();
    }
    let observer: Rc<RefCell<RecordingObserver>> = Rc::default();
    let observer_dyn: Rc<RefCell<dyn Observer>> = observer.clone();
    bridge.add_observer(Rc::downgrade(&observer_dyn));

    let queue = TaskQueue::default();
    let bridge = share_with_queue(bridge, &queue);
    assert_eq!(observer.borrow().loaded, 0);
    queue.run_until_idle();
    assert_eq!(observer.borrow().loaded, 1);
    assert_eq!(bridge.borrow_mut().get_threads().len(), 0);
}
