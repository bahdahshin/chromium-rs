// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/feed_store_unittest.cc`.
//!
//! The C++ tests compare the stored records with protocol buffer text dumps.
//! Here the stored records are compared with the expected structs, which the
//! tests build with the helpers below. The helpers are the parts of
//! `components/feed/core/v2/test/stream_builder.cc` that these tests use, and
//! the fake database is `components/leveldb_proto/testing/fake_db.h`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_proto::components::feed::core::proto::v2::store::{
    Content, DataOperation, DocView, Metadata, Record, Record_DataOneof, StoredAction,
    StreamSharedState, StreamStructure, StreamStructureSet, StreamStructure_Operation,
    StreamStructure_Type,
};
use chromium_proto::components::feed::core::proto::v2::wire::content_id::{
    ContentId, ContentId_Type,
};
use chromium_proto::components::feed::core::proto::v2::wire::eventid::EventIdMessage;
use chromium_proto::components::feed::core::proto::v2::wire::stream_structure::PrefetchMetadata;
use chromium_proto::wire::Message;
use components_feed_s1::feedstore_util::{
    content_hash_from_prefetch_metadata, set_last_added_time,
};
use components_feed_s1::protocol_translator::{
    StreamModelUpdateRequest, StreamModelUpdateRequestSource,
};
use components_history_s1::proto_database::{
    DestroyCallback, InitStatus, InitStatusCallback, InternalGetCallback, InternalLoadCallback,
    InternalLoadKeysAndEntriesCallback, KeyEntryVector, KeyFilter, KeyIteratorController,
    LoadKeysCallback, ProtoDatabase, UpdateCallback,
};
use components_leveldb_proto_s1::leveldb::ReadOptions;
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::StreamKind;

use super::*;

/// `base::Time` of the test epoch, `kTestTimeEpoch`.
fn test_time_epoch() -> Time {
    Time::UNIX_EPOCH
}

/// The entries of the fake database, by key. Shared with the test, as the C++
/// test holds `db_entries_`.
type Entries = Rc<RefCell<BTreeMap<Vec<u8>, Record>>>;

/// The callbacks that the fake database has not run yet.
#[derive(Default)]
struct FakeState {
    init_status_callback: Option<InitStatusCallback>,
    update_callback: Option<UpdateCallback>,
    load_callback: Option<Box<dyn FnOnce(bool)>>,
    load_keys_callback: Option<Box<dyn FnOnce(bool)>>,
    get_callback: Option<Box<dyn FnOnce(bool)>>,
    destroy_callback: Option<DestroyCallback>,
}

/// `leveldb_proto::test::FakeDB<feedstore::Record>`. It applies every write at
/// once, and the test runs the callback of each call with the handle.
struct FakeDb {
    entries: Entries,
    state: Rc<RefCell<FakeState>>,
}

/// The test's side of the fake database.
#[derive(Clone)]
struct FakeDbHandle(Rc<RefCell<FakeState>>);

impl FakeDbHandle {
    fn init_status_callback(&self, status: InitStatus) {
        let callback = self.0.borrow_mut().init_status_callback.take();
        callback.expect("InitStatusCallback is not present")(status);
    }
    fn update_callback(&self, success: bool) {
        let callback = self.0.borrow_mut().update_callback.take();
        callback.expect("UpdateCallback is not present")(success);
    }
    fn load_callback(&self, success: bool) {
        let callback = self.0.borrow_mut().load_callback.take();
        callback.expect("LoadCallback is not present")(success);
    }
    fn get_callback(&self, success: bool) {
        let callback = self.0.borrow_mut().get_callback.take();
        callback.expect("GetCallback is not present")(success);
    }
}

impl FakeDb {
    fn new(entries: Entries) -> (FakeDb, FakeDbHandle) {
        let state = Rc::new(RefCell::new(FakeState::default()));
        (
            FakeDb {
                entries,
                state: state.clone(),
            },
            FakeDbHandle(state),
        )
    }

    /// The entries whose keys pass the filter and start with the prefix.
    fn matching(&self, filter: Option<&KeyFilter>, prefix: &[u8]) -> Vec<(Vec<u8>, Record)> {
        self.entries
            .borrow()
            .iter()
            .filter(|(key, _)| filter.is_none_or(|f| f(key.as_slice())) && key.starts_with(prefix))
            .map(|(key, record)| (key.clone(), record.clone()))
            .collect()
    }

    fn keys_and_entries(
        &self,
        filter: Option<&KeyFilter>,
        prefix: &[u8],
    ) -> BTreeMap<Vec<u8>, Record> {
        self.matching(filter, prefix).into_iter().collect()
    }
}

impl ProtoDatabase<Record, Record> for FakeDb {
    type ReadOptions = ReadOptions;
    type DbOptions = ();

    fn init(&mut self, callback: InitStatusCallback) {
        self.state.borrow_mut().init_status_callback = Some(callback);
    }

    fn init_with_options(&mut self, _unique_db_options: &(), callback: InitStatusCallback) {
        self.init(callback);
    }

    fn update_entries(
        &mut self,
        entries_to_save: KeyEntryVector<Record>,
        keys_to_remove: Vec<Vec<u8>>,
        callback: UpdateCallback,
    ) {
        {
            let mut entries = self.entries.borrow_mut();
            for (key, record) in entries_to_save {
                entries.insert(key, record);
            }
            for key in keys_to_remove {
                entries.remove(&key);
            }
        }
        self.state.borrow_mut().update_callback = Some(callback);
    }

    fn update_entries_with_remove_filter(
        &mut self,
        entries_to_save: KeyEntryVector<Record>,
        delete_key_filter: &KeyFilter,
        callback: UpdateCallback,
    ) {
        {
            let mut entries = self.entries.borrow_mut();
            entries.retain(|key, _| !delete_key_filter(key.as_slice()));
            for (key, record) in entries_to_save {
                entries.insert(key, record);
            }
        }
        self.state.borrow_mut().update_callback = Some(callback);
    }

    fn load_entries(&mut self, callback: InternalLoadCallback<Record>) {
        let records: Vec<Record> = self
            .matching(None, b"")
            .into_iter()
            .map(|(_, r)| r)
            .collect();
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(records))));
    }

    fn load_entries_with_filter(
        &mut self,
        filter: &KeyFilter,
        callback: InternalLoadCallback<Record>,
    ) {
        self.load_entries_with_filter_and_options(filter, &ReadOptions::default(), b"", callback);
    }

    fn load_entries_with_filter_and_options(
        &mut self,
        key_filter: &KeyFilter,
        _options: &ReadOptions,
        target_prefix: &[u8],
        callback: InternalLoadCallback<Record>,
    ) {
        let records: Vec<Record> = self
            .matching(Some(key_filter), target_prefix)
            .into_iter()
            .map(|(_, r)| r)
            .collect();
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(records))));
    }

    fn load_keys_and_entries(&mut self, callback: InternalLoadKeysAndEntriesCallback<Record>) {
        let map = self.keys_and_entries(None, b"");
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(map))));
    }

    fn load_keys_and_entries_with_filter(
        &mut self,
        filter: &KeyFilter,
        callback: InternalLoadKeysAndEntriesCallback<Record>,
    ) {
        let map = self.keys_and_entries(Some(filter), b"");
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(map))));
    }

    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        filter: &KeyFilter,
        _options: &ReadOptions,
        target_prefix: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<Record>,
    ) {
        let map = self.keys_and_entries(Some(filter), target_prefix);
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(map))));
    }

    fn load_keys_and_entries_in_range(
        &mut self,
        start: &[u8],
        end: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<Record>,
    ) {
        let map: BTreeMap<Vec<u8>, Record> = self
            .entries
            .borrow()
            .iter()
            .filter(|(key, _)| key.as_slice() >= start && key.as_slice() <= end)
            .map(|(key, record)| (key.clone(), record.clone()))
            .collect();
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(map))));
    }

    fn load_keys_and_entries_while(
        &mut self,
        start: &[u8],
        controller: &KeyIteratorController,
        callback: InternalLoadKeysAndEntriesCallback<Record>,
    ) {
        use components_history_s1::proto_database::KeyIteratorAction as A;
        let mut map = BTreeMap::new();
        for (key, record) in self.entries.borrow().iter() {
            if key.as_slice() < start {
                continue;
            }
            let action = controller(key.as_slice());
            if matches!(action, A::LoadAndContinue | A::LoadAndStop) {
                map.insert(key.clone(), record.clone());
            }
            if matches!(action, A::SkipAndStop | A::LoadAndStop) {
                break;
            }
        }
        self.state.borrow_mut().load_callback =
            Some(Box::new(move |success| callback(success, Some(map))));
    }

    fn load_keys(&mut self, callback: LoadKeysCallback) {
        let keys: Vec<Vec<u8>> = self.entries.borrow().keys().cloned().collect();
        self.state.borrow_mut().load_keys_callback =
            Some(Box::new(move |success| callback(success, Some(keys))));
    }

    fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<Record>) {
        let entry = self.entries.borrow().get(key).cloned();
        self.state.borrow_mut().get_callback =
            Some(Box::new(move |success| callback(success, entry)));
    }

    fn destroy(&mut self, callback: DestroyCallback) {
        self.entries.borrow_mut().clear();
        self.state.borrow_mut().destroy_callback = Some(callback);
    }
}

/// `CallbackReceiver<T>`: remembers the result of a callback.
type Received<T> = Rc<RefCell<Option<T>>>;

fn receiver<T: 'static>() -> (Box<dyn FnOnce(T)>, Received<T>) {
    let slot: Received<T> = Rc::new(RefCell::new(None));
    let inner = slot.clone();
    (
        Box::new(move |value| {
            *inner.borrow_mut() = Some(value);
        }),
        slot,
    )
}

/// The result slot of a callback with two results.
type Received2<A, B> = Rc<RefCell<Option<(A, B)>>>;

/// A callback with two results and the slot where its result is stored.
type Receiver2<A, B> = (Box<dyn FnOnce(A, B)>, Received2<A, B>);

/// `CallbackReceiver` for callbacks with two results.
fn receiver2<A: 'static, B: 'static>() -> Receiver2<A, B> {
    let slot = Rc::new(RefCell::new(None));
    let inner = slot.clone();
    (
        Box::new(move |first, second| {
            *inner.borrow_mut() = Some((first, second));
        }),
        slot,
    )
}

/// `MakeFeedStore`: a store on a fake database with `entries`, initialized.
fn make_feed_store(entries: Entries) -> (FeedStore<FakeDb>, FakeDbHandle) {
    make_feed_store_with_status(entries, InitStatus::Ok)
}

fn make_feed_store_with_status(
    entries: Entries,
    init_status: InitStatus,
) -> (FeedStore<FakeDb>, FakeDbHandle) {
    let (db, handle) = FakeDb::new(entries);
    let store = FeedStore::new(db);
    store.initialize(Box::new(|| {}));
    handle.init_status_callback(init_status);
    (store, handle)
}

fn empty_entries() -> Entries {
    Rc::new(RefCell::new(BTreeMap::new()))
}

fn entries_from<K: AsRef<str>>(list: Vec<(K, Record)>) -> Entries {
    Rc::new(RefCell::new(
        list.into_iter()
            .map(|(key, record)| (key.as_ref().as_bytes().to_vec(), record))
            .collect(),
    ))
}

fn stored_keys(entries: &Entries) -> BTreeSet<String> {
    entries
        .borrow()
        .keys()
        .map(|key| String::from_utf8_lossy(key).into_owned())
        .collect()
}

/// `KeyForContentId`.
fn key_for_content_id(prefix: &str, content_id: &ContentId) -> String {
    format!(
        "{}{},{},{}",
        prefix,
        content_id.content_domain(),
        content_id.r#type(),
        content_id.id()
    )
}

fn record_for_content(content: Content) -> Record {
    Record {
        data: Some(Record_DataOneof::Content(content)),
        unknown_fields: Vec::new(),
    }
}

fn record_for_shared_state(shared_state: StreamSharedState) -> Record {
    Record {
        data: Some(Record_DataOneof::SharedState(shared_state)),
        unknown_fields: Vec::new(),
    }
}

fn record_for_action(action: StoredAction) -> Record {
    Record {
        data: Some(Record_DataOneof::LocalAction(action)),
        unknown_fields: Vec::new(),
    }
}

fn make_action(id: i32) -> StoredAction {
    StoredAction {
        id,
        ..StoredAction::default()
    }
}

fn create_doc_view(docid: u64, view_time_millis: i64) -> DocView {
    DocView {
        docid,
        view_time_millis,
        unknown_fields: Vec::new(),
    }
}

fn record_for_doc_view(doc_view: DocView) -> Record {
    Record {
        data: Some(Record_DataOneof::DocView(doc_view)),
        unknown_fields: Vec::new(),
    }
}

fn record_for_metadata(metadata: Metadata) -> Record {
    Record {
        data: Some(Record_DataOneof::Metadata(metadata)),
        unknown_fields: Vec::new(),
    }
}

/// A record with a local action with ID 6, used as junk in the tests.
fn junk() -> Record {
    record_for_action(make_action(6))
}

/// The record at `key`, which the test has inserted. A key with no record
/// gives a record with no data.
fn entry(entries: &Entries, key: &str) -> Record {
    entries
        .borrow()
        .get(key.as_bytes())
        .cloned()
        .unwrap_or(Record {
            data: None,
            unknown_fields: Vec::new(),
        })
}

// --- Stream builder: the parts of components/feed/core/v2/test/stream_builder.cc
// that the tests use. ---

/// `MakeContentId`.
fn make_content_id(id_type: ContentId_Type, content_domain: &str, id_number: u64) -> ContentId {
    ContentId {
        content_domain: Some(content_domain.to_string()),
        r#type: Some(id_type.0),
        id: Some(id_number),
        unknown_fields: Vec::new(),
    }
}

/// `MakeClusterId`.
fn make_cluster_id(id_number: u64) -> ContentId {
    make_content_id(ContentId_Type::CLUSTER, "content", id_number)
}

/// `MakeContentContentId`.
fn make_content_content_id(id_number: u64) -> ContentId {
    make_content_id(ContentId_Type::FEATURE, "stories", id_number)
}

/// `MakeSharedStateContentId`.
fn make_shared_state_content_id(id_number: u64) -> ContentId {
    make_content_id(ContentId_Type::TYPE_UNDEFINED, "shared", id_number)
}

/// `MakeRootId`.
fn make_root_id(id_number: u64) -> ContentId {
    make_content_id(ContentId_Type::TYPE_UNDEFINED, "root", id_number)
}

/// `MakeSharedStateId`.
fn make_shared_state_id(id_number: u64) -> ContentId {
    make_content_id(ContentId_Type::TYPE_UNDEFINED, "render_data", id_number)
}

/// `MakeRootEventId`: the serialized `EventIdMessage` with the time.
fn make_root_event_id(id_number: i64) -> Vec<u8> {
    EventIdMessage {
        time_usec: Some(id_number),
        unknown_fields: Vec::new(),
    }
    .encode()
}

/// `MakeStream`.
fn make_stream(id_number: u64) -> StreamStructure {
    StreamStructure {
        r#type: StreamStructure_Type::STREAM,
        operation: StreamStructure_Operation::UPDATE_OR_APPEND,
        is_root: true,
        content_id: Some(make_root_id(id_number)),
        ..StreamStructure::default()
    }
}

/// `MakeCluster`.
fn make_cluster(id_number: u64, parent: ContentId) -> StreamStructure {
    StreamStructure {
        r#type: StreamStructure_Type::GROUP,
        operation: StreamStructure_Operation::UPDATE_OR_APPEND,
        content_id: Some(make_cluster_id(id_number)),
        parent_id: Some(parent),
        ..StreamStructure::default()
    }
}

/// `MakeContentNode`.
fn make_content_node(id_number: u64, parent: ContentId) -> StreamStructure {
    StreamStructure {
        r#type: StreamStructure_Type::CONTENT,
        operation: StreamStructure_Operation::UPDATE_OR_APPEND,
        content_id: Some(make_content_content_id(id_number)),
        parent_id: Some(parent),
        ..StreamStructure::default()
    }
}

/// `MakeClearAll`.
fn make_clear_all() -> StreamStructure {
    StreamStructure {
        operation: StreamStructure_Operation::CLEAR_ALL,
        ..StreamStructure::default()
    }
}

/// `MakeSharedState`.
fn make_shared_state(id_number: u64) -> StreamSharedState {
    StreamSharedState {
        content_id: Some(make_shared_state_id(id_number)),
        shared_state_data: format!("ss:{id_number}").into_bytes(),
        ..StreamSharedState::default()
    }
}

/// `MakeContent`.
fn make_content(id_number: u64) -> Content {
    let suffix = id_number.to_string();
    let prefetch = PrefetchMetadata {
        uri: Some(format!("http://content{suffix}")),
        title: Some(format!("title{suffix}")),
        publisher: Some(format!("publisher{suffix}")),
        snippet: Some(format!("snippet{suffix}")),
        image_url: Some(format!("http://image{suffix}")),
        favicon_url: Some(format!("http://favicon{suffix}")),
        badge_id: Some(format!("app/badge{suffix}")),
        ..PrefetchMetadata::default()
    };
    Content {
        content_id: Some(make_content_content_id(id_number)),
        frame: format!("f:{suffix}").into_bytes(),
        prefetch_metadata: vec![prefetch],
        ..Content::default()
    }
}

/// `MakeOperation` for a structure.
fn make_operation_structure(structure: StreamStructure) -> DataOperation {
    DataOperation {
        structure: Some(structure),
        ..DataOperation::default()
    }
}

/// `StreamModelUpdateRequestGenerator::MakeFirstPage` with the defaults of
/// `MakeTypicalInitialModelState`: the first cluster ID, two cards, signed in,
/// logging enabled and no privacy notice.
fn make_typical_initial_model_state(
    first_cluster_id: u64,
    num_cards: u64,
) -> StreamModelUpdateRequest {
    let stream_key = "i";
    let last_added_time = test_time_epoch();
    let id_numbers: Vec<u64> = (first_cluster_id..first_cluster_id + num_cards).collect();
    let mut initial_update = StreamModelUpdateRequest {
        source: StreamModelUpdateRequestSource::InitialLoadFromStore,
        stream_structures: vec![make_clear_all(), make_stream(0)],
        ..StreamModelUpdateRequest::default()
    };
    if let Some(&first) = id_numbers.first() {
        for &i in &id_numbers {
            initial_update.content.push(make_content(i));
            initial_update
                .stream_structures
                .push(make_cluster(i, make_root_id(0)));
            initial_update
                .stream_structures
                .push(make_content_node(i, make_cluster_id(i)));
        }
        initial_update.shared_states.push(make_shared_state(first));
        initial_update
            .stream_data
            .shared_state_ids
            .push(make_shared_state_id(first));
    }
    initial_update.stream_data.content_id = Some(make_root_id(0));
    initial_update.stream_data.root_event_id = make_root_event_id(123);
    initial_update.stream_data.next_page_token = b"page-2".to_vec();
    initial_update.stream_data.signed_in = true;
    initial_update.stream_data.gaia = "gaia".to_string();
    initial_update.stream_data.email = "user@foo".to_string();
    initial_update.stream_data.logging_enabled = true;
    initial_update.stream_data.privacy_notice_fulfilled = false;
    initial_update.stream_data.stream_key = stream_key.to_string();
    for content in &initial_update.content {
        for metadata in &content.prefetch_metadata {
            initial_update.stream_data.content_hashes.push(
                chromium_proto::components::feed::core::proto::v2::store::StreamContentHashList {
                    hashes: vec![content_hash_from_prefetch_metadata(metadata) as u32],
                    unknown_fields: Vec::new(),
                },
            );
        }
    }
    set_last_added_time(last_added_time, &mut initial_update.stream_data);
    initial_update
}

fn for_you() -> StreamType {
    StreamType::new(StreamKind::ForYou)
}

fn structure_set(sequence_number: i32, structures: Vec<StreamStructure>) -> StreamStructureSet {
    StreamStructureSet {
        stream_key: "i".to_string(),
        sequence_number,
        structures,
        unknown_fields: Vec::new(),
    }
}

fn structure_record(sequence_number: i32, structures: Vec<StreamStructure>) -> Record {
    record_for_structures(structure_set(sequence_number, structures))
}

fn record_for_structures(set: StreamStructureSet) -> Record {
    Record {
        data: Some(Record_DataOneof::StreamStructures(set)),
        unknown_fields: Vec::new(),
    }
}

/// The records of the typical initial model state after an overwrite, by key.
fn expected_typical_initial_records() -> BTreeMap<String, Record> {
    let update = make_typical_initial_model_state(0, 2);
    let mut expected = BTreeMap::new();
    expected.insert(
        "S/i".to_string(),
        Record {
            data: Some(Record_DataOneof::StreamData(update.stream_data.clone())),
            unknown_fields: Vec::new(),
        },
    );
    expected.insert(
        "T/i/0".to_string(),
        structure_record(
            0,
            vec![
                make_clear_all(),
                make_stream(0),
                make_cluster(0, make_root_id(0)),
                make_content_node(0, make_cluster_id(0)),
                make_cluster(1, make_root_id(0)),
                make_content_node(1, make_cluster_id(1)),
            ],
        ),
    );
    for i in 0..2 {
        let mut content = make_content(i);
        content.stream_key = "i".to_string();
        expected.insert(format!("c/i/stories,4,{i}"), record_for_content(content));
    }
    expected.insert(
        "s/i/render_data,0,0".to_string(),
        Record {
            data: Some(Record_DataOneof::SharedState(StreamSharedState {
                stream_key: "i".to_string(),
                ..make_shared_state(0)
            })),
            unknown_fields: Vec::new(),
        },
    );
    expected
}

/// The stored records, by key.
fn stored_records(entries: &Entries) -> BTreeMap<String, Record> {
    entries
        .borrow()
        .iter()
        .map(|(key, record)| (String::from_utf8_lossy(key).into_owned(), record.clone()))
        .collect()
}

#[test]
fn init_success() {
    let (store, _handle) = make_feed_store(empty_entries());
    assert!(store.is_initialized_for_testing());
}

#[test]
fn init_failure() {
    let entries = empty_entries();
    let (db, handle) = FakeDb::new(entries);
    let store = FeedStore::new(db);
    store.initialize(Box::new(|| {}));
    assert!(!store.is_initialized_for_testing());
    handle.init_status_callback(InitStatus::Error);
    assert!(!store.is_initialized_for_testing());
}

#[test]
fn overwrite_stream() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    let (callback, result) = receiver::<bool>();
    store.overwrite_stream(
        &for_you(),
        Box::new(make_typical_initial_model_state(0, 2)),
        callback,
    );
    handle.update_callback(true);
    assert_eq!(Some(true), *result.borrow());
    assert_eq!(expected_typical_initial_records(), stored_records(&entries));
    // The C++ expected text lists these two content hashes of the stream data.
    let stored = stored_records(&entries);
    let Some(Record_DataOneof::StreamData(stream_data)) =
        stored.get("S/i").and_then(|record| record.data.as_ref())
    else {
        panic!("expected stream data under S/i");
    };
    let hashes: Vec<Vec<u32>> = stream_data
        .content_hashes
        .iter()
        .map(|list| list.hashes.clone())
        .collect();
    assert_eq!(vec![vec![1403410510], vec![1084072211]], hashes);
}

#[test]
fn overwrite_stream_overwrites_data() {
    let entries = entries_from(vec![
        ("S/i", junk()),
        ("T/i/0", junk()),
        ("T/i/73", junk()),
        ("c/i/stories,4,0", junk()),
        ("c/i/stories,4,1", junk()),
        ("c/i/garbage", junk()),
        ("s/i/render_data,0,0", junk()),
        ("s/i/garbage,0,0", junk()),
        // Some junk that should NOT be removed.
        ("s/1/stories,0,0", junk()),
        ("S/1", junk()),
        ("T/1", junk()),
        ("T/1/0", junk()),
        ("m", junk()),
    ]);
    let (store, handle) = make_feed_store(entries.clone());
    let (callback, result) = receiver::<bool>();
    store.overwrite_stream(
        &for_you(),
        Box::new(make_typical_initial_model_state(0, 2)),
        callback,
    );
    handle.update_callback(true);
    assert_eq!(Some(true), *result.borrow());
    assert_eq!(
        BTreeSet::from(
            [
                "S/i",
                "T/i/0",
                "c/i/stories,4,0",
                "c/i/stories,4,1",
                "s/i/render_data,0,0",
                "s/1/stories,0,0",
                "S/1",
                "T/1",
                "T/1/0",
                "m",
            ]
            .map(String::from)
        ),
        stored_keys(&entries)
    );
}

#[test]
fn load_stream_success() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    store.overwrite_stream(
        &for_you(),
        Box::new(make_typical_initial_model_state(0, 2)),
        Box::new(|_| {}),
    );
    handle.update_callback(true);
    let (callback, result) = receiver::<LoadStreamResult>();
    store.load_stream(&for_you(), callback);
    handle.load_callback(true);
    let result = result.borrow().clone();
    let Some(result) = result else {
        panic!("LoadStream did not call back");
    };
    assert!(!result.read_error);
    assert_eq!(make_root_id(0), *result.stream_data.content_id());
    assert_eq!(
        vec![structure_set(
            0,
            vec![
                make_clear_all(),
                make_stream(0),
                make_cluster(0, make_root_id(0)),
                make_content_node(0, make_cluster_id(0)),
                make_cluster(1, make_root_id(0)),
                make_content_node(1, make_cluster_id(1)),
            ],
        )],
        result.stream_structures
    );
    assert!(result.pending_actions.is_empty());
}

#[test]
fn load_stream_fail() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    store.overwrite_stream(
        &for_you(),
        Box::new(make_typical_initial_model_state(0, 2)),
        Box::new(|_| {}),
    );
    handle.update_callback(true);
    let (callback, result) = receiver::<LoadStreamResult>();
    store.load_stream(&for_you(), callback);
    handle.load_callback(false);
    let result = result.borrow().clone();
    let Some(result) = result else {
        panic!("LoadStream did not call back");
    };
    assert!(result.read_error);
}

#[test]
fn load_stream_no_data() {
    let (store, handle) = make_feed_store(empty_entries());
    let (callback, result) = receiver::<LoadStreamResult>();
    store.load_stream(&for_you(), callback);
    handle.load_callback(true);
    let result = result.borrow().clone();
    let Some(result) = result else {
        panic!("LoadStream did not call back");
    };
    assert!(result.stream_data.content_id.is_none());
}

#[test]
fn write_operations() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    let operations = vec![
        make_operation_structure(make_cluster(2, make_root_id(0))),
        make_operation_structure(make_cluster(6, make_root_id(0))),
    ];
    store.write_operations(&for_you(), 5, operations);
    handle.update_callback(true);
    let expected = BTreeMap::from([(
        "T/i/5".to_string(),
        Record {
            data: Some(Record_DataOneof::StreamStructures(StreamStructureSet {
                stream_key: "i".to_string(),
                sequence_number: 5,
                structures: vec![
                    make_cluster(2, make_root_id(0)),
                    make_cluster(6, make_root_id(0)),
                ],
                unknown_fields: Vec::new(),
            })),
            unknown_fields: Vec::new(),
        },
    )]);
    assert_eq!(expected, stored_records(&entries));
}

#[test]
fn read_nonexistent_content_and_shared_states() {
    let (store, handle) = make_feed_store(empty_entries());
    let (callback, result) = receiver2::<Vec<Content>, Vec<StreamSharedState>>();
    store.read_content(
        &for_you(),
        vec![make_content_content_id(0)],
        vec![make_shared_state_content_id(0)],
        callback,
    );
    handle.load_callback(true);
    let Some((content, shared_states)) = result.borrow_mut().take() else {
        panic!("ReadContent did not call back");
    };
    assert_eq!(0, content.len());
    assert_eq!(0, shared_states.len());
}

#[test]
fn read_content_and_shared_states() {
    let content1 = make_content(1);
    let content2 = make_content(2);
    let shared1 = make_shared_state(1);
    let shared2 = make_shared_state(2);
    let entries = entries_from(vec![
        (
            &key_for_content_id("c/i/", content1.content_id()),
            record_for_content(content1.clone()),
        ),
        (
            &key_for_content_id("c/i/", content2.content_id()),
            record_for_content(content2.clone()),
        ),
        (
            &key_for_content_id("s/i/", shared1.content_id()),
            record_for_shared_state(shared1.clone()),
        ),
        (
            &key_for_content_id("s/i/", shared2.content_id()),
            record_for_shared_state(shared2.clone()),
        ),
    ]);
    let (store, handle) = make_feed_store(entries);
    let content_ids = vec![content1.content_id().clone(), content2.content_id().clone()];
    let shared_state_ids = vec![shared1.content_id().clone(), shared2.content_id().clone()];
    // Successful read
    let (callback, result) = receiver2::<Vec<Content>, Vec<StreamSharedState>>();
    store.read_content(
        &for_you(),
        content_ids.clone(),
        shared_state_ids.clone(),
        callback,
    );
    handle.load_callback(true);
    let Some((content, shared_states)) = result.borrow_mut().take() else {
        panic!("ReadContent did not call back");
    };
    assert_eq!(2, content.len());
    assert_eq!(content1.content_id(), content[0].content_id());
    assert_eq!(content1.frame, content[0].frame);
    assert_eq!(2, shared_states.len());
    assert_eq!(shared1.content_id(), shared_states[0].content_id());
    assert_eq!(
        shared1.shared_state_data,
        shared_states[0].shared_state_data
    );

    // Failed read
    let (callback, result) = receiver2::<Vec<Content>, Vec<StreamSharedState>>();
    store.read_content(&for_you(), content_ids, shared_state_ids, callback);
    handle.load_callback(false);
    let Some((content, shared_states)) = result.borrow_mut().take() else {
        panic!("ReadContent did not call back");
    };
    assert_eq!(0, content.len());
    assert_eq!(0, shared_states.len());
}

#[test]
fn read_actions() {
    let entries = entries_from(vec![
        ("a/0", record_for_action(make_action(0))),
        ("a/1", record_for_action(make_action(1))),
        ("a/2", record_for_action(make_action(2))),
    ]);
    let (store, handle) = make_feed_store(entries);
    // Successful read
    let (callback, result) = receiver::<Vec<StoredAction>>();
    store.read_actions(callback);
    handle.load_callback(true);
    let Some(actions) = result.borrow_mut().take() else {
        panic!("ReadActions did not call back");
    };
    assert_eq!(3, actions.len());
    assert_eq!(2, actions[2].id);

    // Failed read
    let (callback, result) = receiver::<Vec<StoredAction>>();
    store.read_actions(callback);
    handle.load_callback(false);
    let Some(actions) = result.borrow_mut().take() else {
        panic!("ReadActions did not call back");
    };
    assert_eq!(0, actions.len());
}

#[test]
fn write_actions() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    let action = StoredAction::default();
    let (callback, result) = receiver::<bool>();
    store.write_actions(vec![action.clone()], callback);
    handle.update_callback(true);
    assert_eq!(Some(true), *result.borrow());
    assert_eq!(1, entries.borrow().len());
    assert_eq!(
        0,
        match entry(&entries, "a/0").data {
            Some(Record_DataOneof::LocalAction(a)) => a.id,
            _ => -1,
        }
    );

    let (callback, result) = receiver::<bool>();
    store.write_actions(vec![action], callback);
    handle.update_callback(false);
    assert_eq!(Some(false), *result.borrow());
}

#[test]
fn remove_actions() {
    let entries = entries_from(vec![
        ("a/0", record_for_action(make_action(0))),
        ("a/1", record_for_action(make_action(1))),
        ("a/2", record_for_action(make_action(2))),
    ]);
    let (store, handle) = make_feed_store(entries.clone());
    let ids = vec![
        LocalActionId::from_unsafe_value(0),
        LocalActionId::from_unsafe_value(1),
        LocalActionId::from_unsafe_value(2),
    ];
    let (callback, result) = receiver::<bool>();
    store.remove_actions(ids.clone(), callback);
    handle.update_callback(true);
    assert_eq!(Some(true), *result.borrow());
    assert_eq!(0, entries.borrow().len());

    let (callback, result) = receiver::<bool>();
    store.remove_actions(ids, callback);
    handle.update_callback(false);
    assert_eq!(Some(false), *result.borrow());
}

#[test]
fn clear_all_success() {
    // Write at least one record of each type.
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    store.overwrite_stream(
        &for_you(),
        Box::new(make_typical_initial_model_state(0, 2)),
        Box::new(|_| {}),
    );
    handle.update_callback(true);
    store.write_actions(vec![make_action(0)], Box::new(|_| {}));
    handle.update_callback(true);
    assert!(!entries.borrow().is_empty());

    // ClearAll() and verify the DB is empty.
    let (callback, result) = receiver::<bool>();
    store.clear_all(callback);
    handle.update_callback(true);
    assert_eq!(Some(true), *result.borrow());
    assert!(entries.borrow().is_empty());
}

#[test]
fn clear_all_fail() {
    // Just verify that we can handle a storage failure. Note that the fake
    // database performs the operation even when the callback reports failure.
    let (store, handle) = make_feed_store(empty_entries());
    let (callback, result) = receiver::<bool>();
    store.clear_all(callback);
    handle.update_callback(false);
    assert_eq!(Some(false), *result.borrow());
}

#[test]
fn read_metadata() {
    let metadata = Metadata {
        consistency_token: b"token".to_vec(),
        next_action_id: 20,
        ..Metadata::default()
    };
    let entries = entries_from(vec![("m", record_for_metadata(metadata))]);
    let (store, handle) = make_feed_store(entries);
    let (callback, result) = receiver::<Option<Metadata>>();
    store.read_metadata(callback);
    handle.get_callback(true);
    let Some(Some(metadata)) = result.borrow_mut().take() else {
        panic!("ReadMetadata did not return metadata");
    };
    assert_eq!(b"token".to_vec(), metadata.consistency_token);
    assert_eq!(20, metadata.next_action_id);

    let (callback, result) = receiver::<Option<Metadata>>();
    store.read_metadata(callback);
    handle.get_callback(false);
    assert_eq!(Some(None), *result.borrow());
}

#[test]
fn write_metadata() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    let metadata = Metadata {
        consistency_token: b"token".to_vec(),
        next_action_id: 20,
        ..Metadata::default()
    };
    let (callback, result) = receiver::<bool>();
    store.write_metadata(metadata.clone(), callback);
    handle.update_callback(true);
    assert_eq!(Some(true), *result.borrow());
    assert_eq!(1, entries.borrow().len());
    assert_eq!(
        Some(Record_DataOneof::Metadata(metadata)),
        entry(&entries, "m").data
    );
}

#[test]
fn upgrade_from_stream_schema_v0() {
    // Insert some junk with version 0 keys. It should be removed.
    let entries = entries_from(vec![
        ("S/0", junk()),
        ("T/0/0", junk()),
        ("T/0/73", junk()),
        ("c/stories,4,0", junk()),
        ("c/stories,4,1", junk()),
        ("c/garbage", junk()),
        ("s/render_data,0,0", junk()),
        ("s/garbage,0,0", junk()),
        // Actions should be retained.
        ("a/someaction", junk()),
    ]);
    let (store, handle) = make_feed_store(entries.clone());
    let old_metadata = Metadata {
        consistency_token: b"token-1".to_vec(),
        ..Metadata::default()
    };
    let (callback, result) = receiver::<Metadata>();
    store.upgrade_from_stream_schema_v0(old_metadata, callback);
    handle.update_callback(true);
    let Some(metadata) = result.borrow_mut().take() else {
        panic!("UpgradeFromStreamSchemaV0 did not call back");
    };
    assert_eq!(b"token-1".to_vec(), metadata.consistency_token);
    assert_eq!(
        CURRENT_STREAM_SCHEMA_VERSION,
        metadata.stream_schema_version
    );
    assert_eq!(
        BTreeSet::from(["m", "a/someaction"].map(String::from)),
        stored_keys(&entries)
    );
}

#[test]
fn write_doc_view() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    let doc_view = create_doc_view(10, 11);
    store.write_doc_view(doc_view.clone());
    handle.update_callback(true);
    assert_eq!(
        BTreeMap::from([("v/10/11".to_string(), record_for_doc_view(doc_view))]),
        stored_records(&entries)
    );
}

#[test]
fn remove_doc_views_not_exist() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    let doc_view = create_doc_view(10, 11);
    store.write_doc_view(doc_view.clone());
    handle.update_callback(true);
    // docid doesn't match
    store.remove_doc_views(vec![create_doc_view(11, 11)]);
    handle.update_callback(true);
    assert_eq!(
        BTreeMap::from([("v/10/11".to_string(), record_for_doc_view(doc_view))]),
        stored_records(&entries)
    );
}

#[test]
fn remove_doc_views_does_exist() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries.clone());
    let mut doc_view = create_doc_view(10, 9000);
    store.write_doc_view(doc_view.clone());
    handle.update_callback(true);
    doc_view.docid = 11;
    store.write_doc_view(doc_view.clone());
    handle.update_callback(true);
    doc_view.docid = 12;
    store.write_doc_view(doc_view.clone());
    handle.update_callback(true);
    store.remove_doc_views(vec![create_doc_view(10, 9000), create_doc_view(12, 9000)]);
    handle.update_callback(true);
    doc_view.docid = 11;
    assert_eq!(
        BTreeMap::from([("v/11/9000".to_string(), record_for_doc_view(doc_view))]),
        stored_records(&entries)
    );
}

#[test]
fn read_doc_views() {
    let entries = empty_entries();
    let (store, handle) = make_feed_store(entries);
    let mut doc_view = DocView {
        docid: 0,
        view_time_millis: 11,
        unknown_fields: Vec::new(),
    };
    store.write_doc_view(doc_view.clone());
    handle.update_callback(true);
    doc_view.docid = u64::MAX;
    store.write_doc_view(doc_view);
    handle.update_callback(true);
    let (callback, result) = receiver::<Vec<DocView>>();
    store.read_doc_views(callback);
    handle.load_callback(true);
    let Some(doc_views) = result.borrow_mut().take() else {
        panic!("ReadDocViews did not call back");
    };
    assert_eq!(
        vec![
            DocView {
                docid: 0,
                view_time_millis: 11,
                unknown_fields: Vec::new(),
            },
            DocView {
                docid: u64::MAX,
                view_time_millis: 11,
                unknown_fields: Vec::new(),
            },
        ],
        doc_views
    );
}
