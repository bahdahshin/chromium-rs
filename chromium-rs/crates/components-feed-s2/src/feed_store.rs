// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/feed/core/v2/feed_store.h` and `feed_store.cc`.
//!
//! The store keeps its records in a [`ProtoDatabase`] of `feedstore::Record`s.
//! The C++ `FeedStore` is a handle on shared state, so that the callbacks that
//! go to the database can hold a [`Weak`] pointer to it, as the C++ code holds
//! a `WeakPtr`. A callback that holds a dead pointer does nothing, and the
//! callback it was given is dropped without being run.
//!
//! Keys are byte vectors, as in the database interface. `StreamModelUpdateRequest`
//! is taken as a `Box`, like the `std::unique_ptr` of the C++ code.
//!
//! The database must not call a callback while one of its methods is still
//! running. The store keeps a borrow of the database for that call.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_proto::components::feed::core::proto::v2::store::{
    Content, DataOperation, DocView, Metadata, Record, Record_DataOneof, StoredAction, StreamData,
    StreamSharedState, StreamStructureSet,
};
use chromium_proto::components::feed::core::proto::v2::wire::content_id::ContentId;
use components_feed_s1::feedstore_util::{stream_key, stream_prefix};
use components_feed_s1::protocol_translator::StreamModelUpdateRequest;
use components_feed_s1::types::LocalActionId;
use components_history_s1::proto_database::{InitStatus, KeyEntryVector, KeyFilter, ProtoDatabase};
use components_leveldb_proto_s1::leveldb::ReadOptions;
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::StreamKind;

/// `FeedStore::kCurrentStreamSchemaVersion`.
pub const CURRENT_STREAM_SCHEMA_VERSION: i32 = 1;

/// The methods that [`FeedStore`] needs from its database: the proto database
/// of `feedstore::Record`s, with the LevelDB read options.
pub trait FeedDatabase: ProtoDatabase<Record, Record, ReadOptions = ReadOptions> {}

impl<T> FeedDatabase for T where T: ProtoDatabase<Record, Record, ReadOptions = ReadOptions> {}

/// `FeedStore::LoadStreamResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadStreamResult {
    pub read_error: bool,
    pub stream_type: StreamType,
    pub stream_data: StreamData,
    pub stream_structures: Vec<StreamStructureSet>,
    /// These are sorted by increasing ID.
    pub pending_actions: Vec<StoredAction>,
}

/// `FeedStore::StartupData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartupData {
    pub metadata: Option<Metadata>,
    pub stream_data: Vec<StreamData>,
}

/// The shared state of a [`FeedStore`]. Callbacks hold a [`Weak`] pointer to it.
pub struct FeedStoreCore<D: FeedDatabase> {
    initialize_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    database_status: Cell<InitStatus>,
    database: RefCell<D>,
}

/// `FeedStore`. Clones share the same store.
pub struct FeedStore<D: FeedDatabase>(Rc<FeedStoreCore<D>>);

impl<D: FeedDatabase> Clone for FeedStore<D> {
    fn clone(&self) -> Self {
        FeedStore(self.0.clone())
    }
}

/// `FeedStore::GetWeakPtr()`.
pub type WeakFeedStore<D> = Weak<FeedStoreCore<D>>;

/// A database callback that runs `f` on the store, if the store is still
/// alive. A dead store drops the callback without running it.
fn guarded<D, A, F>(weak: WeakFeedStore<D>, f: F) -> Box<dyn FnOnce(A)>
where
    D: FeedDatabase + 'static,
    A: 'static,
    F: FnOnce(FeedStore<D>, A) + 'static,
{
    Box::new(move |arg| {
        if let Some(core) = weak.upgrade() {
            f(FeedStore(core), arg);
        }
    })
}

/// [`guarded`] for callbacks with two arguments.
fn guarded2<D, A, B, F>(weak: WeakFeedStore<D>, f: F) -> Box<dyn FnOnce(A, B)>
where
    D: FeedDatabase + 'static,
    A: 'static,
    B: 'static,
    F: FnOnce(FeedStore<D>, A, B) + 'static,
{
    Box::new(move |first, second| {
        if let Some(core) = weak.upgrade() {
            f(FeedStore(core), first, second);
        }
    })
}

/// `DropBoolParam`: a callback that ignores the bool it gets.
fn drop_bool_param(callback: Box<dyn FnOnce()>) -> Box<dyn FnOnce(bool)> {
    Box::new(move |_ok| callback())
}

/// `CreateReadOptions()`: the read options that do not fill the block cache.
fn create_read_options() -> ReadOptions {
    ReadOptions { fill_cache: false }
}

/// A record with the given data, and no unknown fields.
fn record(data: Record_DataOneof) -> Record {
    Record {
        data: Some(data),
        unknown_fields: Vec::new(),
    }
}

/// The stream key of the For You stream, the default of a stream data record.
fn for_you_stream_key() -> String {
    stream_key(&StreamType::new(StreamKind::ForYou))
}

/// `StreamDataKey(std::string_view)`.
fn stream_data_key(stream_key: &str) -> Vec<u8> {
    format!("S/{stream_key}").into_bytes()
}

/// `StreamDataKey(const StreamType&)`.
fn stream_data_key_for_type(stream_type: &StreamType) -> Vec<u8> {
    stream_data_key(&stream_key(stream_type))
}

/// The text that `CONTENT_ID_STRING_PARTS` makes: domain, type and ID.
fn content_id_parts(content_id: &ContentId) -> String {
    format!(
        "{},{},{}",
        content_id.content_domain(),
        content_id.r#type(),
        content_id.id()
    )
}

/// `ContentKey(std::string_view, const ContentId&)`.
fn content_key(stream_type: &str, content_id: &ContentId) -> Vec<u8> {
    format!("c/{}/{}", stream_type, content_id_parts(content_id)).into_bytes()
}

/// `ContentKey(const StreamType&, const ContentId&)`.
fn content_key_for_type(stream_type: &StreamType, content_id: &ContentId) -> Vec<u8> {
    content_key(&stream_key(stream_type), content_id)
}

/// `SharedStateKey(std::string_view, const ContentId&)`.
fn shared_state_key(stream_type: &str, content_id: &ContentId) -> Vec<u8> {
    format!("s/{}/{}", stream_type, content_id_parts(content_id)).into_bytes()
}

/// `SharedStateKey(const StreamType&, const ContentId&)`.
fn shared_state_key_for_type(stream_type: &StreamType, content_id: &ContentId) -> Vec<u8> {
    shared_state_key(&stream_key(stream_type), content_id)
}

/// `LocalActionKey(int64_t)`.
fn local_action_key(id: i64) -> Vec<u8> {
    format!("a/{id}").into_bytes()
}

/// `LocalActionKey(const LocalActionId&)`.
fn local_action_key_for_id(id: LocalActionId) -> Vec<u8> {
    local_action_key(i64::from(id.get_unsafe_value()))
}

/// `DocViewKey`.
fn doc_view_key(doc_view: &DocView) -> Vec<u8> {
    format!("v/{}/{}", doc_view.docid, doc_view.view_time_millis).into_bytes()
}

/// `IsAnyStreamRecordKey`: a stream data, structure, content or shared state
/// key.
fn is_any_stream_record_key(key: &[u8]) -> bool {
    matches!(key, [b'S' | b'T' | b'c' | b's', b'/', ..])
}

/// `StreamKeyMatcher`: tells whether a key belongs to one stream.
struct StreamKeyMatcher {
    stream_key: Vec<u8>,
    stream_key_plus_slash: Vec<u8>,
}

impl StreamKeyMatcher {
    fn new(stream_type: &StreamType) -> Self {
        let stream_key = stream_key(stream_type).into_bytes();
        let mut stream_key_plus_slash = stream_key.clone();
        stream_key_plus_slash.push(b'/');
        StreamKeyMatcher {
            stream_key,
            stream_key_plus_slash,
        }
    }

    /// Returns true if `key` is a key specific to the stream type.
    fn is_key_for_stream(&self, key: &[u8]) -> bool {
        match key {
            [b'S', b'/', suffix @ ..] => suffix == self.stream_key.as_slice(),
            [b'T' | b'c' | b's', b'/', suffix @ ..] => {
                suffix.starts_with(&self.stream_key_plus_slash)
            }
            _ => false,
        }
    }
}

/// `StreamPrefixMatcher`: tells whether a key belongs to a stream kind.
struct StreamPrefixMatcher {
    stream_prefix: Vec<u8>,
}

impl StreamPrefixMatcher {
    fn new(stream_kind: StreamKind) -> Self {
        StreamPrefixMatcher {
            stream_prefix: stream_prefix(stream_kind).as_bytes().to_vec(),
        }
    }

    /// Returns true if `key` is a key specific to the stream kind.
    fn is_key_for_stream(&self, key: &[u8]) -> bool {
        match key {
            [b'S' | b'T' | b'c' | b's', b'/', suffix @ ..] => {
                suffix.starts_with(&self.stream_prefix)
            }
            _ => false,
        }
    }
}

/// `IsLocalActionKey`.
fn is_local_action_key(key: &[u8]) -> bool {
    key.starts_with(b"a/")
}

/// `KeyForRecord`. Gives `None` for a record with no data, where C++ stops the
/// process (`NOTREACHED`). Such a record is skipped when it is written.
fn key_for_record(record: &Record) -> Option<Vec<u8>> {
    match &record.data {
        Some(Record_DataOneof::StreamData(data)) => {
            if data.stream_key.is_empty() {
                Some(stream_data_key(&for_you_stream_key()))
            } else {
                Some(stream_data_key(&data.stream_key))
            }
        }
        Some(Record_DataOneof::StreamStructures(structures)) => {
            Some(format!("T/{}/{}", structures.stream_key, structures.sequence_number).into_bytes())
        }
        Some(Record_DataOneof::Content(content)) => {
            Some(content_key(&content.stream_key, content.content_id()))
        }
        Some(Record_DataOneof::LocalAction(action)) => Some(local_action_key(i64::from(action.id))),
        Some(Record_DataOneof::SharedState(shared_state)) => Some(shared_state_key(
            &shared_state.stream_key,
            shared_state.content_id(),
        )),
        Some(Record_DataOneof::Metadata(_)) => Some(b"m".to_vec()),
        Some(Record_DataOneof::DocView(doc_view)) => Some(doc_view_key(doc_view)),
        None => None,
    }
}

/// `MakeRecord`, and `MakeKeyAndRecord` for the key of the record.
fn make_key_and_record(data: Record_DataOneof) -> (Vec<u8>, Record) {
    let record = record(data);
    let key = key_for_record(&record).unwrap_or_default();
    (key, record)
}

/// `MakeUpdatesForStreamModelUpdateRequest`.
fn make_updates_for_stream_model_update_request(
    structure_set_sequence_number: i32,
    stream_type: &StreamType,
    update_request: Box<StreamModelUpdateRequest>,
) -> Vec<(Vec<u8>, Record)> {
    let stream_key = stream_key(stream_type);
    let StreamModelUpdateRequest {
        mut stream_data,
        content,
        shared_states,
        stream_structures,
        ..
    } = *update_request;
    let mut updates = Vec::new();

    stream_data.stream_key = stream_key.clone();
    updates.push(make_key_and_record(Record_DataOneof::StreamData(
        stream_data,
    )));

    for mut content in content {
        content.stream_key = stream_key.clone();
        updates.push(make_key_and_record(Record_DataOneof::Content(content)));
    }

    for mut shared_state in shared_states {
        shared_state.stream_key = stream_key.clone();
        updates.push(make_key_and_record(Record_DataOneof::SharedState(
            shared_state,
        )));
    }

    let stream_structure_set = StreamStructureSet {
        stream_key,
        sequence_number: structure_set_sequence_number,
        structures: stream_structures,
        unknown_fields: Vec::new(),
    };
    updates.push(make_key_and_record(Record_DataOneof::StreamStructures(
        stream_structure_set,
    )));
    updates
}

/// `SortActions`: sorts by increasing ID.
fn sort_actions(actions: &mut [StoredAction]) {
    actions.sort_by_key(|action| action.id);
}

impl<D: FeedDatabase + 'static> FeedStore<D> {
    /// `FeedStore(std::unique_ptr<ProtoDatabase<feedstore::Record>>)`.
    pub fn new(database: D) -> FeedStore<D> {
        FeedStore(Rc::new(FeedStoreCore {
            initialize_callback: RefCell::new(None),
            database_status: Cell::new(InitStatus::NotInitialized),
            database: RefCell::new(database),
        }))
    }

    /// `FeedStore::GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> WeakFeedStore<D> {
        Rc::downgrade(&self.0)
    }

    /// Runs `f` on the database. Gives access to the database for tests, as
    /// `FeedStore::GetDatabaseForTesting()` does.
    pub fn with_database_for_testing<R>(&self, f: impl FnOnce(&mut D) -> R) -> R {
        f(&mut self.0.database.borrow_mut())
    }

    /// `Initialize`. Runs `initialize_complete` when the database is open, which
    /// may be at once.
    pub fn initialize(&self, initialize_complete: Box<dyn FnOnce()>) {
        if self.is_initialized() {
            initialize_complete();
        } else {
            *self.0.initialize_callback.borrow_mut() = Some(initialize_complete);
            let weak = self.get_weak_ptr();
            self.0
                .database
                .borrow_mut()
                .init(guarded(weak, |store, status| {
                    store.on_database_initialized(status)
                }));
        }
    }

    /// `OnDatabaseInitialized`.
    fn on_database_initialized(&self, status: InitStatus) {
        self.0.database_status.set(status);
        let callback = self.0.initialize_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// `IsInitialized`: the database is open.
    fn is_initialized(&self) -> bool {
        self.0.database_status.get() == InitStatus::Ok
    }

    /// `IsInitializedForTesting`.
    pub fn is_initialized_for_testing(&self) -> bool {
        self.is_initialized()
    }

    /// `ReadSingle`: reads the entry for `key`. Calls back with false when the
    /// database is not open.
    fn read_single(&self, key: &[u8], callback: Box<dyn FnOnce(bool, Option<Record>)>) {
        if !self.is_initialized() {
            callback(false, None);
            return;
        }
        self.0.database.borrow_mut().get_entry(key, callback);
    }

    /// `ReadMany`: reads the entries whose keys are in `key_set`.
    fn read_many(
        &self,
        key_set: BTreeSet<Vec<u8>>,
        callback: Box<dyn FnOnce(bool, Option<Vec<Record>>)>,
    ) {
        if !self.is_initialized() {
            callback(false, None);
            return;
        }
        let filter: KeyFilter = Rc::new(move |key: &[u8]| key_set.contains(key));
        self.0
            .database
            .borrow_mut()
            .load_entries_with_filter_and_options(&filter, &create_read_options(), b"", callback);
    }

    /// `ClearAll`: erases all data in the store.
    pub fn clear_all(&self, callback: Box<dyn FnOnce(bool)>) {
        let filter: KeyFilter = Rc::new(|_key: &[u8]| true);
        self.0
            .database
            .borrow_mut()
            .update_entries_with_remove_filter(Vec::new(), &filter, callback);
    }

    /// `LoadStream`: loads the stream data, structures and pending actions of
    /// `stream_type`.
    pub fn load_stream(
        &self,
        stream_type: &StreamType,
        callback: Box<dyn FnOnce(LoadStreamResult)>,
    ) {
        if !self.is_initialized() {
            callback(LoadStreamResult {
                read_error: true,
                ..LoadStreamResult::default()
            });
            return;
        }
        let stream_data_key = stream_data_key_for_type(stream_type);
        let mut structure_key_prefix = b"T/".to_vec();
        structure_key_prefix.extend_from_slice(stream_key(stream_type).as_bytes());
        structure_key_prefix.push(b'/');
        let filter: KeyFilter = Rc::new(move |key: &[u8]| {
            key == stream_data_key.as_slice()
                || key.starts_with(&structure_key_prefix)
                || is_local_action_key(key)
        });
        let weak = self.get_weak_ptr();
        let stream_type = *stream_type;
        self.0
            .database
            .borrow_mut()
            .load_entries_with_filter_and_options(
                &filter,
                &create_read_options(),
                b"",
                guarded2(weak, move |store, success, records| {
                    store.on_load_stream_finished(&stream_type, callback, success, records)
                }),
            );
    }

    /// `OnLoadStreamFinished`.
    fn on_load_stream_finished(
        &self,
        stream_type: &StreamType,
        callback: Box<dyn FnOnce(LoadStreamResult)>,
        success: bool,
        records: Option<Vec<Record>>,
    ) {
        let mut result = LoadStreamResult {
            stream_type: *stream_type,
            ..LoadStreamResult::default()
        };
        match records {
            Some(records) if success => {
                for record in records {
                    match record.data {
                        Some(Record_DataOneof::StreamData(stream_data)) => {
                            result.stream_data = stream_data;
                        }
                        Some(Record_DataOneof::StreamStructures(structures)) => {
                            result.stream_structures.push(structures);
                        }
                        Some(Record_DataOneof::LocalAction(action)) => {
                            result.pending_actions.push(action);
                        }
                        _ => {}
                    }
                }
            }
            _ => result.read_error = true,
        }
        sort_actions(&mut result.pending_actions);
        callback(result);
    }

    /// `OverwriteStream`: stores `update_request` in place of any existing
    /// stream data.
    pub fn overwrite_stream(
        &self,
        stream_type: &StreamType,
        update_request: Box<StreamModelUpdateRequest>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let updates = make_updates_for_stream_model_update_request(0, stream_type, update_request);
        self.update_full_stream_data(stream_type, updates, callback);
    }

    /// `UpdateFullStreamData`: overwrites all stream data with `updates`.
    fn update_full_stream_data(
        &self,
        stream_type: &StreamType,
        updates: Vec<(Vec<u8>, Record)>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        // Set up a filter to delete all stream-related data.
        // But we need to exclude keys being written right now.
        let updated_keys: BTreeSet<Vec<u8>> = updates.iter().map(|(key, _)| key.clone()).collect();
        let key_matcher = StreamKeyMatcher::new(stream_type);
        let filter: KeyFilter = Rc::new(move |key: &[u8]| {
            key_matcher.is_key_for_stream(key) && !updated_keys.contains(key)
        });
        let weak = self.get_weak_ptr();
        self.0
            .database
            .borrow_mut()
            .update_entries_with_remove_filter(
                updates,
                &filter,
                guarded(weak, |store, ok| {
                    store.on_save_stream_entries_updated(callback, ok)
                }),
            );
    }

    /// `SaveStreamUpdate`: stores `update_request` as an update to the existing
    /// stream data.
    pub fn save_stream_update(
        &self,
        stream_type: &StreamType,
        structure_set_sequence_number: i32,
        update_request: Box<StreamModelUpdateRequest>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let updates = make_updates_for_stream_model_update_request(
            structure_set_sequence_number,
            stream_type,
            update_request,
        );
        let weak = self.get_weak_ptr();
        self.0.database.borrow_mut().update_entries(
            updates,
            Vec::new(),
            guarded(weak, |store, ok| {
                store.on_save_stream_entries_updated(callback, ok)
            }),
        );
    }

    /// `ClearStreamData`.
    pub fn clear_stream_data(&self, stream_type: &StreamType, callback: Box<dyn FnOnce(bool)>) {
        self.update_full_stream_data(stream_type, Vec::new(), callback);
    }

    /// `ClearAllStreamData`: erases the stream data of every stream of the kind.
    pub fn clear_all_stream_data(&self, stream_kind: StreamKind, callback: Box<dyn FnOnce(bool)>) {
        let key_matcher = StreamPrefixMatcher::new(stream_kind);
        let filter: KeyFilter = Rc::new(move |key: &[u8]| key_matcher.is_key_for_stream(key));
        let weak = self.get_weak_ptr();
        self.0
            .database
            .borrow_mut()
            .update_entries_with_remove_filter(
                Vec::new(),
                &filter,
                guarded(weak, |store, ok| {
                    store.on_save_stream_entries_updated(callback, ok)
                }),
            );
    }

    /// `OnSaveStreamEntriesUpdated`.
    fn on_save_stream_entries_updated(&self, complete_callback: Box<dyn FnOnce(bool)>, ok: bool) {
        complete_callback(ok);
    }

    /// `WriteOperations`: stores the structures and the content of `operations`.
    pub fn write_operations(
        &self,
        stream_type: &StreamType,
        sequence_number: i32,
        operations: Vec<DataOperation>,
    ) {
        let stream_key = stream_key(stream_type);
        let mut records = Vec::new();
        let mut structure_set = StreamStructureSet::default();
        for mut operation in operations {
            structure_set
                .structures
                .push(operation.structure.take().unwrap_or_default());
            if let Some(mut content) = operation.content.take() {
                content.stream_key = stream_key.clone();
                records.push(record(Record_DataOneof::Content(content)));
            }
        }
        structure_set.stream_key = stream_key;
        structure_set.sequence_number = sequence_number;
        records.push(record(Record_DataOneof::StreamStructures(structure_set)));
        self.write(records, Box::new(|_ok| {}));
    }

    /// `ReadContent`: reads the content and shared states with the IDs.
    pub fn read_content(
        &self,
        stream_type: &StreamType,
        content_ids: Vec<ContentId>,
        shared_state_ids: Vec<ContentId>,
        content_callback: Box<dyn FnOnce(Vec<Content>, Vec<StreamSharedState>)>,
    ) {
        let mut key_vector: Vec<Vec<u8>> =
            Vec::with_capacity(content_ids.len() + shared_state_ids.len());
        for content_id in &content_ids {
            key_vector.push(content_key_for_type(stream_type, content_id));
        }
        for content_id in &shared_state_ids {
            key_vector.push(shared_state_key_for_type(stream_type, content_id));
        }
        for shared_state_id in &shared_state_ids {
            key_vector.push(shared_state_key_for_type(stream_type, shared_state_id));
        }
        let weak = self.get_weak_ptr();
        self.read_many(
            key_vector.into_iter().collect(),
            guarded2(weak, move |store, success, records| {
                store.on_read_content_finished(content_callback, success, records)
            }),
        );
    }

    /// `OnReadContentFinished`.
    fn on_read_content_finished(
        &self,
        callback: Box<dyn FnOnce(Vec<Content>, Vec<StreamSharedState>)>,
        success: bool,
        records: Option<Vec<Record>>,
    ) {
        let Some(records) = records.filter(|_| success) else {
            callback(Vec::new(), Vec::new());
            return;
        };
        let mut content = Vec::with_capacity(records.len());
        let mut shared_states = Vec::new();
        for record in records {
            match record.data {
                Some(Record_DataOneof::Content(c)) => content.push(c),
                Some(Record_DataOneof::SharedState(s)) => shared_states.push(s),
                _ => {}
            }
        }
        callback(content, shared_states);
    }

    /// `ReadActions`: reads the pending local actions, sorted by ID.
    pub fn read_actions(&self, callback: Box<dyn FnOnce(Vec<StoredAction>)>) {
        let filter: KeyFilter = Rc::new(|key: &[u8]| is_local_action_key(key));
        let weak = self.get_weak_ptr();
        self.0.database.borrow_mut().load_entries_with_filter(
            &filter,
            guarded2(weak, move |store, success, records| {
                store.on_read_actions_finished(callback, success, records)
            }),
        );
    }

    /// `OnReadActionsFinished`. Every record gives one action; a record that
    /// holds no local action gives an empty action.
    fn on_read_actions_finished(
        &self,
        callback: Box<dyn FnOnce(Vec<StoredAction>)>,
        success: bool,
        records: Option<Vec<Record>>,
    ) {
        let Some(records) = records.filter(|_| success) else {
            callback(Vec::new());
            return;
        };
        let mut actions: Vec<StoredAction> = records
            .into_iter()
            .map(|record| match record.data {
                Some(Record_DataOneof::LocalAction(action)) => action,
                _ => StoredAction::default(),
            })
            .collect();
        sort_actions(&mut actions);
        callback(actions);
    }

    /// `WriteActions`.
    pub fn write_actions(&self, actions: Vec<StoredAction>, callback: Box<dyn FnOnce(bool)>) {
        let records = actions
            .into_iter()
            .map(|action| record(Record_DataOneof::LocalAction(action)))
            .collect();
        self.write(records, callback);
    }

    /// `UpdateActions`: saves `actions_to_update` and removes `ids_to_remove`.
    pub fn update_actions(
        &self,
        actions_to_update: Vec<StoredAction>,
        ids_to_remove: Vec<LocalActionId>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let entries_to_save: KeyEntryVector<Record> = actions_to_update
            .into_iter()
            .map(|action| make_key_and_record(Record_DataOneof::LocalAction(action)))
            .collect();
        let keys_to_remove: Vec<Vec<u8>> = ids_to_remove
            .into_iter()
            .map(local_action_key_for_id)
            .collect();
        self.0
            .database
            .borrow_mut()
            .update_entries(entries_to_save, keys_to_remove, callback);
    }

    /// `RemoveActions`.
    pub fn remove_actions(&self, ids: Vec<LocalActionId>, callback: Box<dyn FnOnce(bool)>) {
        let keys: Vec<Vec<u8>> = ids.into_iter().map(local_action_key_for_id).collect();
        self.0
            .database
            .borrow_mut()
            .update_entries(Vec::new(), keys, callback);
    }

    /// `Write`: saves the records under the keys that they have. A record with
    /// no key is not saved.
    fn write(&self, records: Vec<Record>, callback: Box<dyn FnOnce(bool)>) {
        let entries_to_save: KeyEntryVector<Record> = records
            .into_iter()
            .filter_map(|record| {
                let key = key_for_record(&record)?;
                if key.is_empty() {
                    None
                } else {
                    Some((key, record))
                }
            })
            .collect();
        let weak = self.get_weak_ptr();
        self.0.database.borrow_mut().update_entries(
            entries_to_save,
            Vec::new(),
            guarded(weak, |store, success| {
                store.on_write_finished(callback, success)
            }),
        );
    }

    /// `OnWriteFinished`.
    fn on_write_finished(&self, callback: Box<dyn FnOnce(bool)>, success: bool) {
        callback(success);
    }

    /// `ReadMetadata`. Calls back with `None` when there is no metadata.
    pub fn read_metadata(&self, callback: Box<dyn FnOnce(Option<Metadata>)>) {
        let weak = self.get_weak_ptr();
        self.read_single(
            b"m",
            guarded2(weak, move |store, read_ok, record| {
                store.on_read_metadata_finished(callback, read_ok, record)
            }),
        );
    }

    /// `OnReadMetadataFinished`.
    fn on_read_metadata_finished(
        &self,
        callback: Box<dyn FnOnce(Option<Metadata>)>,
        read_ok: bool,
        record: Option<Record>,
    ) {
        match record {
            Some(Record {
                data: Some(Record_DataOneof::Metadata(metadata)),
                ..
            }) if read_ok => callback(Some(metadata)),
            _ => callback(None),
        }
    }

    /// `ReadStartupData`: reads the For You stream data and the metadata.
    pub fn read_startup_data(&self, callback: Box<dyn FnOnce(StartupData)>) {
        if !self.is_initialized() {
            Self::on_read_startup_data_finished(callback, false, None);
            return;
        }
        let key_set: BTreeSet<Vec<u8>> = [stream_data_key(&for_you_stream_key()), b"m".to_vec()]
            .into_iter()
            .collect();
        let filter: KeyFilter = Rc::new(move |key: &[u8]| key_set.contains(key));
        let weak = self.get_weak_ptr();
        self.0.database.borrow_mut().load_entries_with_filter(
            &filter,
            guarded2(weak, move |_store, read_ok, records| {
                FeedStore::<D>::on_read_startup_data_finished(callback, read_ok, records)
            }),
        );
    }

    /// `OnReadStartupDataFinished`. Without records, the result is empty.
    fn on_read_startup_data_finished(
        callback: Box<dyn FnOnce(StartupData)>,
        _read_ok: bool,
        records: Option<Vec<Record>>,
    ) {
        let mut result = StartupData::default();
        for record in records.unwrap_or_default() {
            match record.data {
                Some(Record_DataOneof::StreamData(stream_data)) => {
                    result.stream_data.push(stream_data);
                }
                Some(Record_DataOneof::Metadata(metadata)) => {
                    result.metadata = Some(metadata);
                }
                // The C++ code logs a record with no useful data and goes on.
                _ => {}
            }
        }
        callback(result);
    }

    /// `WriteMetadata`.
    pub fn write_metadata(&self, metadata: Metadata, callback: Box<dyn FnOnce(bool)>) {
        self.write(vec![record(Record_DataOneof::Metadata(metadata))], callback);
    }

    /// `UpgradeFromStreamSchemaV0`: records the metadata with the current schema
    /// version, and deletes all stream data.
    pub fn upgrade_from_stream_schema_v0(
        &self,
        mut metadata: Metadata,
        callback: Box<dyn FnOnce(Metadata)>,
    ) {
        // Migration does two things:
        // 1. Record a new metadata with the new schema version.
        // 2. Delete all stream data.
        metadata.stream_schema_version = CURRENT_STREAM_SCHEMA_VERSION;
        let updates = vec![(
            b"m".to_vec(),
            record(Record_DataOneof::Metadata(metadata.clone())),
        )];
        let filter: KeyFilter = Rc::new(|key: &[u8]| is_any_stream_record_key(key));
        self.0
            .database
            .borrow_mut()
            .update_entries_with_remove_filter(
                updates,
                &filter,
                drop_bool_param(Box::new(move || callback(metadata))),
            );
    }

    /// `WriteDocView`.
    pub fn write_doc_view(&self, doc_view: DocView) {
        self.write(
            vec![record(Record_DataOneof::DocView(doc_view))],
            Box::new(|_ok| {}),
        );
    }

    /// `RemoveDocViews`. Does nothing for an empty list.
    pub fn remove_doc_views(&self, doc_views: Vec<DocView>) {
        if doc_views.is_empty() {
            return;
        }
        let keys_to_remove: Vec<Vec<u8>> = doc_views.iter().map(doc_view_key).collect();
        self.0
            .database
            .borrow_mut()
            .update_entries(Vec::new(), keys_to_remove, Box::new(|_ok| {}));
    }

    /// `ReadDocViews`: reads the document views, in key order.
    pub fn read_doc_views(&self, callback: Box<dyn FnOnce(Vec<DocView>)>) {
        self.0.database.borrow_mut().load_keys_and_entries_in_range(
            b"v/0",
            b"v/~",
            Box::new(move |_ok, results: Option<BTreeMap<Vec<u8>, Record>>| {
                let doc_views = results
                    .unwrap_or_default()
                    .into_values()
                    .map(|record| match record.data {
                        Some(Record_DataOneof::DocView(doc_view)) => doc_view,
                        _ => DocView::default(),
                    })
                    .collect();
                callback(doc_views);
            }),
        );
    }
}

#[cfg(test)]
#[path = "feed_store_tests.rs"]
mod tests;
