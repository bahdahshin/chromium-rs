// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/contextual_tasks/internal/gemini_thread_sync_bridge.h` and `.cc`.
//!
//! The bridge keeps the Gemini threads in memory, stores them in a data type
//! store, and reports the changes to its observers.
//!
//! ## Differences from the C++
//!
//! - The store is a trait of this file, [`GeminiThreadDataStore`], with the
//!   calls that the bridge makes on a `syncer::DataTypeStore` and its write
//!   batch. The `WriteBatch` of `components/sync/model/data_type_store_base.h`
//!   has no methods in `components-sync-s5`, so the store of the sync model
//!   cannot be used here. The factory is [`GeminiThreadStoreFactory`].
//! - The store calls back through a queue. A callback that the store runs
//!   stores its result and calls the poster set by
//!   `set_store_results_poster`. The owner posts a task that runs
//!   `process_store_results` on the bridge, so a late answer is processed
//!   without another call. The bridge also processes the queue when one of its
//!   methods that call the store returns. So the bridge never runs inside a store call, and the
//!   change processor and the observers are only called from the bridge. In
//!   C++ the callbacks are posted to the same sequence.
//! - `InvalidateWeakPtrs()` of `ApplyDisableSyncChanges` is the replacement of
//!   the queue: the queue is replaced, and the callbacks that are still pending
//!   write to the old queue, which is not processed any more.
//! - The observers are `Weak` pointers to `RefCell`s. A dropped observer is
//!   skipped, as an `ObserverList` does.
//! - On a bridge whose store has not been created, `ApplyIncrementalSyncChanges`
//!   returns a model error and `DeleteThread` does nothing.
//! - A record whose data cannot be parsed reports
//!   `ModelErrorType::DataTypeStoreFailedToDeserializeEntityMetadata`, and the
//!   other records are still read. No entry of `ModelErrorType` names Gemini
//!   thread data.
//! - `base::Uuid::ParseCaseInsensitive` is [`parse_case_insensitive`]: the text
//!   is lowercased, then parsed with `Uuid::parse_lowercase`.
//! - `ApplyDisableSyncChanges` does not notify the observers, as the C++ does
//!   not.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::gemini_thread_specifics::GeminiThreadSpecifics;
use chromium_proto::wire::Message;
use components_bookmarks_s2::base_uuid::Uuid;
use components_history_s2::model::entity_change::{ChangeType, EntityChange};
use components_history_s2::model::mutable_data_batch::MutableDataBatch;
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::deletion_origin::{DeletionOrigin, Location};
use components_sync_s2::model::data_batch::DataBatch;
use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::{ModelError, ModelErrorType};
use components_sync_s5::data_type_store::{
    CallbackWithResult, ReadAllDataCallback, ReadMetadataCallback, RecordList,
};
use components_sync_s5::data_type_sync_bridge::DataTypeSyncBridge;
use components_sync_s5::entity_data::EntityData;
use components_user_education_s2::contextual_task::{Thread, ThreadType};

/// One write batch of [`GeminiThreadDataStore`].
pub trait GeminiThreadWriteBatch {
    /// `WriteData(storage_key, data)`: `data` is a serialized message.
    fn write_data(&mut self, storage_key: &str, data: &[u8]);
    /// `DeleteData(storage_key)`.
    fn delete_data(&mut self, storage_key: &str);
    /// `GetMetadataChangeList()`.
    fn metadata_change_list(&mut self) -> &mut dyn MetadataChangeList;
}

/// The calls that the bridge makes on its data type store.
pub trait GeminiThreadDataStore {
    /// `CreateWriteBatch(metadata_change_list)`. `None` is `CreateWriteBatch()`.
    fn create_write_batch(
        &mut self,
        metadata_change_list: Option<Box<dyn MetadataChangeList>>,
    ) -> Box<dyn GeminiThreadWriteBatch>;

    /// `CommitWriteBatch`: writes the batch, then runs `callback`.
    fn commit_write_batch(
        &mut self,
        write_batch: Box<dyn GeminiThreadWriteBatch>,
        callback: CallbackWithResult,
    );

    /// `ReadAllData`.
    fn read_all_data(&mut self, callback: ReadAllDataCallback);

    /// `ReadAllMetadata`.
    fn read_all_metadata(&mut self, callback: ReadMetadataCallback);

    /// `DeleteAllDataAndMetadata`.
    fn delete_all_data_and_metadata(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        callback: CallbackWithResult,
    );
}

/// The callback of [`GeminiThreadStoreFactory`]: the error, and the store if it
/// was created.
pub type GeminiThreadStoreInitCallback =
    Box<dyn FnOnce(Option<ModelError>, Option<Box<dyn GeminiThreadDataStore>>)>;

/// `syncer::OnceDataTypeStoreFactory` for the store of [`GeminiThreadDataStore`].
pub type GeminiThreadStoreFactory = Box<dyn FnOnce(DataType, GeminiThreadStoreInitCallback)>;

/// `GeminiThreadSyncBridge::Observer`.
pub trait Observer {
    /// `OnGeminiThreadDataStoreLoaded`.
    fn on_gemini_thread_data_store_loaded(&mut self);

    /// `OnGeminiThreadAddedOrUpdatedRemotely`.
    fn on_gemini_thread_added_or_updated_remotely(&mut self, specifics: &[GeminiThreadSpecifics]);

    /// `OnGeminiThreadRemovedRemotely`.
    fn on_gemini_thread_removed_remotely(&mut self, thread_ids: &[Uuid]);
}

/// A result that the store reports. The bridge processes it in [`GeminiThreadSyncBridge::process_store_results`].
enum StoreEvent {
    StoreCreated(Option<ModelError>, Option<Box<dyn GeminiThreadDataStore>>),
    ReadAllData(Option<ModelError>, Option<RecordList>),
    ReadAllMetadata(Option<ModelError>, Option<Box<MetadataBatch>>),
    Committed(Option<ModelError>),
}

/// The results that the store gives, and how the owner learns of them.
#[derive(Default)]
struct StoreEvents {
    queue: RefCell<VecDeque<StoreEvent>>,
    // Set by the owner through `set_store_results_poster`. Called after each
    // result is queued, and must arrange for `process_store_results` to run.
    wake: RefCell<Option<Rc<dyn Fn()>>>,
}

impl StoreEvents {
    /// Queues `event`, then calls the poster. No borrow is held during the call.
    fn push(&self, event: StoreEvent) {
        self.queue.borrow_mut().push_back(event);
        self.wake();
    }

    fn wake(&self) {
        let wake = self.wake.borrow().clone();
        if let Some(wake) = wake {
            wake();
        }
    }
}

type EventQueue = Rc<StoreEvents>;

/// `GeminiThreadSyncBridge`. `P` is the change processor.
pub struct GeminiThreadSyncBridge<P: DataTypeLocalChangeProcessor<EntityData = EntityData>> {
    change_processor: P,
    // In charge of actually persisting data to disk, or loading previous data.
    data_type_store: Option<Box<dyn GeminiThreadDataStore>>,
    // Maps `conversation_id` to the GeminiThreadSpecifics proto.
    gemini_thread_specifics: HashMap<String, GeminiThreadSpecifics>,
    observers: Vec<Weak<RefCell<dyn Observer>>>,
    events: EventQueue,
}

impl<P: DataTypeLocalChangeProcessor<EntityData = EntityData>> GeminiThreadSyncBridge<P> {
    /// `GeminiThreadSyncBridge(change_processor, store_factory)`: asks the
    /// factory for the store. The store is read when it is created.
    pub fn new(change_processor: P, store_factory: GeminiThreadStoreFactory) -> Self {
        let mut bridge = Self {
            change_processor,
            data_type_store: None,
            gemini_thread_specifics: HashMap::new(),
            observers: Vec::new(),
            events: Rc::new(StoreEvents::default()),
        };
        let queue = Rc::clone(&bridge.events);
        store_factory(
            DataType::GeminiThread,
            Box::new(move |error, store| {
                queue.push(StoreEvent::StoreCreated(error, store));
            }),
        );
        bridge.process_store_results();
        bridge
    }

    /// Sets how the owner learns that the store has answered. `post` is called
    /// after each result is queued, with no borrow of the bridge held. It must
    /// arrange for [`Self::process_store_results`] to run on the bridge later,
    /// for example in a task of a `TaskQueue` that holds the bridge weakly. A
    /// result that is already queued is posted at once.
    pub fn set_store_results_poster(&mut self, post: impl Fn() + 'static) {
        *self.events.wake.borrow_mut() = Some(Rc::new(post));
        if !self.events.queue.borrow().is_empty() {
            self.events.wake();
        }
    }

    /// `GetThreads`: all threads, in no particular order.
    pub fn get_threads(&self) -> Vec<Thread> {
        self.gemini_thread_specifics
            .iter()
            .map(|(conversation_id, specifics)| {
                Thread::new(
                    ThreadType::Gemini,
                    conversation_id,
                    specifics.title(),
                    specifics.last_turn_time_unix_epoch_millis(),
                    None,
                )
            })
            .collect()
    }

    /// `DeleteThread`: deletes the thread from the store and from the change
    /// processor, if the processor tracks metadata.
    pub fn delete_thread(&mut self, thread: &Thread) {
        if !self.change_processor.is_tracking_metadata() {
            return;
        }
        let Some(store) = self.data_type_store.as_mut() else {
            return;
        };
        let mut batch = store.create_write_batch(None);

        self.change_processor.delete(
            &thread.server_id,
            &DeletionOrigin::unspecified(),
            batch.metadata_change_list(),
        );

        self.gemini_thread_specifics.remove(&thread.server_id);
        batch.delete_data(&thread.server_id);

        let queue = Rc::clone(&self.events);
        store.commit_write_batch(
            batch,
            Box::new(move |error| {
                queue.push(StoreEvent::Committed(error));
            }),
        );
        self.process_store_results();
    }

    /// `AddObserver`.
    pub fn add_observer(&mut self, observer: Weak<RefCell<dyn Observer>>) {
        self.observers.push(observer);
    }

    /// `RemoveObserver`: removes the observer that `observer` points to.
    pub fn remove_observer(&mut self, observer: &Weak<RefCell<dyn Observer>>) {
        self.observers.retain(|o| !Weak::ptr_eq(o, observer));
    }

    /// `gemini_thread_specifics_for_testing()`: the threads by conversation ID.
    pub fn gemini_thread_specifics_for_testing(
        &mut self,
    ) -> &mut HashMap<String, GeminiThreadSpecifics> {
        &mut self.gemini_thread_specifics
    }

    /// Processes the results that the store has given, until there are none
    /// left. The results may start more store calls, which are processed too.
    ///
    /// A store that answers after a bridge method has returned is processed
    /// when the owner runs this method, which the poster set with
    /// [`Self::set_store_results_poster`] arranges. Until a poster is set, the
    /// results wait for the next call of a bridge method.
    pub fn process_store_results(&mut self) {
        loop {
            let event = self.events.queue.borrow_mut().pop_front();
            let Some(event) = event else {
                break;
            };
            match event {
                StoreEvent::StoreCreated(error, store) => {
                    self.on_data_type_store_created(error, store)
                }
                StoreEvent::ReadAllData(error, entries) => self.on_read_all_data(error, entries),
                StoreEvent::ReadAllMetadata(error, batch) => {
                    self.on_read_all_metadata(error, batch)
                }
                StoreEvent::Committed(error) => self.on_data_type_store_commit(error),
            }
        }
    }

    /// `OnDataTypeStoreCreated`.
    fn on_data_type_store_created(
        &mut self,
        error: Option<ModelError>,
        store: Option<Box<dyn GeminiThreadDataStore>>,
    ) {
        if let Some(error) = error {
            self.change_processor.report_error(&error);
            return;
        }

        self.data_type_store = store;
        let queue = Rc::clone(&self.events);
        let Some(store) = self.data_type_store.as_mut() else {
            return;
        };
        store.read_all_data(Box::new(move |error, entries| {
            queue.push(StoreEvent::ReadAllData(error, entries));
        }));
    }

    /// `OnReadAllData`.
    fn on_read_all_data(&mut self, error: Option<ModelError>, entries: Option<RecordList>) {
        if let Some(error) = error {
            self.change_processor.report_error(&error);
            return;
        }

        for record in entries.unwrap_or_default() {
            let entity = match GeminiThreadSpecifics::decode(&record.data) {
                Ok(entity) => entity,
                Err(_) => {
                    let error = ModelError::new(
                        here(),
                        ModelErrorType::DataTypeStoreFailedToDeserializeEntityMetadata,
                    );
                    self.change_processor.report_error(&error);
                    continue;
                }
            };
            let conversation_id = entity.conversation_id().to_owned();
            self.gemini_thread_specifics.insert(conversation_id, entity);
        }

        self.notify_observers(|observer| observer.on_gemini_thread_data_store_loaded());

        let queue = Rc::clone(&self.events);
        if let Some(store) = self.data_type_store.as_mut() {
            store.read_all_metadata(Box::new(move |error, batch| {
                queue.push(StoreEvent::ReadAllMetadata(error, batch));
            }));
        }
    }

    /// `OnReadAllMetadata`.
    fn on_read_all_metadata(
        &mut self,
        error: Option<ModelError>,
        metadata_batch: Option<Box<MetadataBatch>>,
    ) {
        if let Some(error) = error {
            self.change_processor.report_error(&error);
            return;
        }
        self.change_processor
            .model_ready_to_sync(metadata_batch.unwrap_or_default());
    }

    /// `OnDataTypeStoreCommit`.
    fn on_data_type_store_commit(&mut self, error: Option<ModelError>) {
        if let Some(error) = error {
            self.change_processor.report_error(&error);
        }
    }

    /// Calls every live observer, in order, with no borrow of `self` held.
    fn notify_observers(&self, mut call: impl FnMut(&mut dyn Observer)) {
        let live: Vec<Rc<RefCell<dyn Observer>>> =
            self.observers.iter().filter_map(Weak::upgrade).collect();
        for observer in live {
            call(&mut *observer.borrow_mut());
        }
    }
}

/// `FROM_HERE` of this file.
fn here() -> Location {
    Location {
        file_name: file!(),
        line_number: line!() as i32,
    }
}

/// `base::Uuid::ParseCaseInsensitive`. Uppercase hexadecimal digits are
/// accepted, and any other text gives an invalid UUID.
pub fn parse_case_insensitive(text: &str) -> Uuid {
    Uuid::parse_lowercase(&text.to_ascii_lowercase())
}

/// `CreateEntityDataFromSpecifics`.
fn create_entity_data_from_specifics(specifics: &GeminiThreadSpecifics) -> EntityData {
    let mut entity_data = EntityData::default();
    with_mutable_gemini_thread(&mut entity_data.specifics, |gemini_thread| {
        *gemini_thread = specifics.clone();
    });
    entity_data.name = specifics.conversation_id().to_owned();
    entity_data
}

/// `ApplyEntityProtoToTrimmedSpecifics`: copies the fields that are synced
/// from the specifics into `base`.
fn apply_entity_proto_to_trimmed_specifics(
    specifics: &GeminiThreadSpecifics,
    base: &mut GeminiThreadSpecifics,
) {
    base.conversation_id = Some(specifics.conversation_id().to_owned());
    base.title = Some(specifics.title().to_owned());
    base.last_turn_time_unix_epoch_millis = Some(specifics.last_turn_time_unix_epoch_millis());
}

/// `specifics->mutable_gemini_thread()`: makes the Gemini thread the set variant
/// of the oneof if it is not, then runs `f` on it.
fn with_mutable_gemini_thread(
    specifics: &mut EntitySpecifics,
    f: impl FnOnce(&mut GeminiThreadSpecifics),
) {
    if !specifics.has_gemini_thread() {
        specifics.specifics_variant = Some(EntitySpecifics_SpecificsVariantOneof::GeminiThread(
            GeminiThreadSpecifics::default(),
        ));
    }
    if let Some(EntitySpecifics_SpecificsVariantOneof::GeminiThread(gemini_thread)) =
        &mut specifics.specifics_variant
    {
        f(gemini_thread);
    }
}

impl<P: DataTypeLocalChangeProcessor<EntityData = EntityData>> DataTypeSyncBridge
    for GeminiThreadSyncBridge<P>
{
    type EntityChange = Box<EntityChange>;
    type CommitError = ();
    type FailedCommitResponse = ();
    type ChangeProcessor = P;

    fn merge_full_sync_data(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_change_list: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        self.apply_incremental_sync_changes(metadata_change_list, entity_change_list)
    }

    fn apply_incremental_sync_changes(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_changes: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        let result = self.write_changes(metadata_change_list, entity_changes);
        self.process_store_results();
        result
    }

    fn get_data_for_commit(
        &mut self,
        storage_keys: Vec<String>,
    ) -> Box<dyn DataBatch<Entity = EntityData>> {
        let mut batch = MutableDataBatch::new();
        for key in storage_keys {
            if let Some(specifics) = self.gemini_thread_specifics.get(&key) {
                let mut entity_data = EntityData {
                    specifics: self
                        .change_processor
                        .get_possibly_trimmed_remote_specifics(&key)
                        .clone(),
                    ..Default::default()
                };
                with_mutable_gemini_thread(&mut entity_data.specifics, |gemini_thread| {
                    apply_entity_proto_to_trimmed_specifics(specifics, gemini_thread);
                });
                batch.put(&key, Box::new(entity_data));
            }
        }
        Box::new(batch)
    }

    fn get_all_data_for_debugging(&mut self) -> Box<dyn DataBatch<Entity = EntityData>> {
        let mut batch = MutableDataBatch::new();
        for (conversation_id, specifics) in &self.gemini_thread_specifics {
            batch.put(
                conversation_id,
                Box::new(create_entity_data_from_specifics(specifics)),
            );
        }
        Box::new(batch)
    }

    fn get_client_tag(&self, entity_data: &EntityData) -> String {
        self.get_storage_key(entity_data)
    }

    fn get_storage_key(&self, entity_data: &EntityData) -> String {
        entity_data
            .specifics
            .gemini_thread()
            .conversation_id()
            .to_owned()
    }

    fn apply_disable_sync_changes(
        &mut self,
        delete_metadata_change_list: Box<dyn MetadataChangeList>,
    ) {
        self.gemini_thread_specifics.clear();
        if let Some(store) = self.data_type_store.as_mut() {
            store.delete_all_data_and_metadata(delete_metadata_change_list, Box::new(|_| {}));
        }
        // InvalidateWeakPtrs(): the callbacks that are still pending write to
        // the old queue, which is not processed any more. The old queue loses
        // its poster, so they do not post either. The owner's poster stays.
        let poster = self.events.wake.borrow_mut().take();
        self.events = Rc::new(StoreEvents::default());
        *self.events.wake.borrow_mut() = poster;
        self.process_store_results();
    }

    fn is_entity_data_valid(&self, entity_data: &EntityData) -> bool {
        !entity_data
            .specifics
            .gemini_thread()
            .conversation_id()
            .is_empty()
    }

    fn trim_all_supported_fields_from_remote_specifics(
        &self,
        entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics {
        // LINT.IfChange(TrimAllSupportedFieldsFromRemoteSpecifics)
        let mut trimmed_specifics = entity_specifics.gemini_thread().clone();
        trimmed_specifics.conversation_id = None;
        trimmed_specifics.title = None;
        trimmed_specifics.last_turn_time_unix_epoch_millis = None;
        // LINT.ThenChange(//components/sync/protocol/gemini_thread_specifics.proto)

        let mut trimmed_entity_specifics = EntitySpecifics::default();
        if !trimmed_specifics.encode().is_empty() {
            trimmed_entity_specifics.specifics_variant = Some(
                EntitySpecifics_SpecificsVariantOneof::GeminiThread(trimmed_specifics),
            );
        }
        trimmed_entity_specifics
    }

    fn change_processor(&self) -> &P {
        &self.change_processor
    }

    fn change_processor_mut(&mut self) -> &mut P {
        &mut self.change_processor
    }
}

impl<P: DataTypeLocalChangeProcessor<EntityData = EntityData>> GeminiThreadSyncBridge<P> {
    /// `ApplyIncrementalSyncChanges` without the processing of the store results.
    fn write_changes(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_changes: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        let Some(store) = self.data_type_store.as_mut() else {
            return Some(ModelError::new(
                here(),
                ModelErrorType::DataTypeStoreFailedToDeserializeEntityMetadata,
            ));
        };
        let mut batch = store.create_write_batch(Some(metadata_change_list));
        let mut added_or_updated: Vec<GeminiThreadSpecifics> = Vec::new();
        let mut removed: Vec<Uuid> = Vec::new();

        for change in &entity_changes {
            let storage_key = change.storage_key().to_owned();
            match change.change_type() {
                ChangeType::Add | ChangeType::Update => {
                    let entity_specifics = &change.data().specifics;
                    assert!(
                        entity_specifics.has_gemini_thread(),
                        "a Gemini thread change must have Gemini thread specifics"
                    );
                    let specifics = entity_specifics.gemini_thread().clone();
                    let data = specifics.encode();
                    self.gemini_thread_specifics
                        .insert(storage_key.clone(), specifics.clone());
                    batch.write_data(&storage_key, &data);
                    added_or_updated.push(specifics);
                }
                ChangeType::Delete => {
                    self.gemini_thread_specifics.remove(&storage_key);
                    batch.delete_data(&storage_key);
                    removed.push(parse_case_insensitive(&storage_key));
                }
            }
        }

        let queue = Rc::clone(&self.events);
        store.commit_write_batch(
            batch,
            Box::new(move |error| {
                queue.push(StoreEvent::Committed(error));
            }),
        );

        self.notify_observers(|observer| {
            observer.on_gemini_thread_added_or_updated_remotely(&added_or_updated);
            observer.on_gemini_thread_removed_remotely(&removed);
        });
        None
    }
}
