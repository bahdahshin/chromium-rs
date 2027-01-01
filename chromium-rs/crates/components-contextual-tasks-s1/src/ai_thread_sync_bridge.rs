// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/contextual_tasks/internal/ai_thread_sync_bridge.h` and `.cc`.
//!
//! The bridge keeps the AI threads in memory, stores them in a data type
//! store, and reports the changes to its observers.
//!
//! ## Differences from the C++
//!
//! - The store is a trait of this file, [`AiThreadDataStore`], with the calls
//!   that the bridge makes on a `syncer::DataTypeStore` and its write batch.
//!   The `WriteBatch` of `components/sync/model/data_type_store_base.h` has no
//!   methods in this crate set, so the store of the sync model cannot be used
//!   here. The factory is `AiThreadStoreFactory`.
//! - The store calls back through a queue. A callback that the store runs
//!   stores its result, and the bridge processes the queue when its method
//!   returns. So the bridge never runs inside a store call, and the change
//!   processor and the observers are only called from the bridge. In C++ the
//!   callbacks are posted to the same sequence.
//! - `InvalidateWeakPtrs()` of `ApplyDisableSyncChanges` is the replacement of
//!   the queue: the queue is dropped, and the callbacks that are still
//!   pending write to the old queue and are not processed.
//! - The observers are `Weak` pointers to `RefCell`s. A dropped observer is
//!   skipped, as an `ObserverList` does.
//! - The data-type-store write of a record with data that cannot be parsed
//!   reports `ModelErrorType::DataTypeStoreFailedToDeserializeEntityMetadata`.
//!   The C++ passes the store error, which is empty on this path. No entry of
//!   `ModelErrorType` names AI thread data.
//! - A change for a store that has not been created yet returns a model error
//!   of the same type. In C++ the store pointer is null here.
//! - `CommitAttemptFailedBehavior`, the commit error and the failed commit
//!   response are not used by this bridge. Their associated types are `()`.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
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

use crate::ai_thread_entity::AiThreadEntity;

/// One write batch of [`AiThreadDataStore`].
pub trait AiThreadWriteBatch {
    /// `WriteData(storage_key, data)`: `data` is a serialized message.
    fn write_data(&mut self, storage_key: &str, data: &[u8]);
    /// `DeleteData(storage_key)`.
    fn delete_data(&mut self, storage_key: &str);
    /// `GetMetadataChangeList()`.
    fn metadata_change_list(&mut self) -> &mut dyn MetadataChangeList;
}

/// The calls that the bridge makes on its data type store.
pub trait AiThreadDataStore {
    /// `CreateWriteBatch(metadata_change_list)`. `None` is `CreateWriteBatch()`.
    fn create_write_batch(
        &mut self,
        metadata_change_list: Option<Box<dyn MetadataChangeList>>,
    ) -> Box<dyn AiThreadWriteBatch>;

    /// `CommitWriteBatch`: writes the batch, then runs `callback`.
    fn commit_write_batch(
        &mut self,
        write_batch: Box<dyn AiThreadWriteBatch>,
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

/// The callback of [`AiThreadStoreFactory`]: the error, and the store if it
/// was created.
pub type AiThreadStoreInitCallback =
    Box<dyn FnOnce(Option<ModelError>, Option<Box<dyn AiThreadDataStore>>)>;

/// `syncer::OnceDataTypeStoreFactory` for the store of [`AiThreadDataStore`].
pub type AiThreadStoreFactory = Box<dyn FnOnce(DataType, AiThreadStoreInitCallback)>;

/// `AiThreadSyncBridge::Observer`.
pub trait Observer {
    /// `OnThreadDataStoreLoaded`.
    fn on_thread_data_store_loaded(&mut self);

    /// `OnThreadAddedOrUpdatedRemotely`.
    fn on_thread_added_or_updated_remotely(&mut self, thread_entities: &[AiThreadEntity]);

    /// `OnThreadRemovedRemotely(const std::vector<base::Uuid>&)`.
    fn on_thread_removed_remotely_uuids(&mut self, thread_ids: &[Uuid]);

    /// `OnThreadRemovedRemotely(const std::vector<std::string>&)`. The C++
    /// default body does nothing.
    fn on_thread_removed_remotely(&mut self, _thread_server_ids: &[String]) {}
}

/// A result that the store reports. The bridge processes it in [`AiThreadSyncBridge::pump`].
enum StoreEvent {
    StoreCreated(Option<ModelError>, Option<Box<dyn AiThreadDataStore>>),
    ReadAllData(Option<ModelError>, Option<RecordList>),
    ReadAllMetadata(Option<ModelError>, Option<Box<MetadataBatch>>),
    Committed(Option<ModelError>),
}

type EventQueue = Rc<RefCell<VecDeque<StoreEvent>>>;

/// `AiThreadSyncBridge`. `P` is the change processor.
pub struct AiThreadSyncBridge<P: DataTypeLocalChangeProcessor<EntityData = EntityData>> {
    change_processor: P,
    // In charge of actually persisting data to disk, or loading previous data.
    data_type_store: Option<Box<dyn AiThreadDataStore>>,
    // Maps `server_id` to AiThreadEntity proto.
    ai_thread_entities: HashMap<String, AiThreadEntity>,
    is_data_loaded: bool,
    observers: Vec<Weak<RefCell<dyn Observer>>>,
    events: EventQueue,
}

impl<P: DataTypeLocalChangeProcessor<EntityData = EntityData>> AiThreadSyncBridge<P> {
    /// `AiThreadSyncBridge(change_processor, store_factory)`: asks the factory
    /// for the store. The store is read when it is created.
    pub fn new(change_processor: P, store_factory: AiThreadStoreFactory) -> Self {
        let mut bridge = Self {
            change_processor,
            data_type_store: None,
            ai_thread_entities: HashMap::new(),
            is_data_loaded: false,
            observers: Vec::new(),
            events: Rc::new(RefCell::new(VecDeque::new())),
        };
        let queue = Rc::clone(&bridge.events);
        store_factory(
            DataType::AiThread,
            Box::new(move |error, store| {
                queue
                    .borrow_mut()
                    .push_back(StoreEvent::StoreCreated(error, store));
            }),
        );
        bridge.pump();
        bridge
    }

    /// Returns a thread by its ID: `GetThread`.
    pub fn get_thread(&self, server_id: &str) -> Option<Thread> {
        let entity = self.ai_thread_entities.get(server_id)?;
        let specifics = entity.specifics();
        Some(Thread::new(
            ThreadType::AiMode,
            server_id,
            specifics.title(),
            specifics.last_turn_time_unix_epoch_millis(),
            Some(specifics.conversation_turn_id().to_owned()),
        ))
    }

    /// Returns all threads: `GetThreads`.
    pub fn get_threads(&self) -> Vec<Thread> {
        self.ai_thread_entities
            .iter()
            .map(|(server_id, thread_entity)| {
                let specifics = thread_entity.specifics();
                Thread::new(
                    ThreadType::AiMode,
                    server_id,
                    specifics.title(),
                    specifics.last_turn_time_unix_epoch_millis(),
                    Some(specifics.conversation_turn_id().to_owned()),
                )
            })
            .collect()
    }

    /// Deletes the thread: `DeleteThread`.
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

        self.ai_thread_entities.remove(&thread.server_id);
        batch.delete_data(&thread.server_id);

        let queue = Rc::clone(&self.events);
        store.commit_write_batch(
            batch,
            Box::new(move |error| {
                queue.borrow_mut().push_back(StoreEvent::Committed(error));
            }),
        );
        self.pump();
    }

    /// `AddObserver`.
    pub fn add_observer(&mut self, observer: Weak<RefCell<dyn Observer>>) {
        self.observers.push(observer);
    }

    /// `RemoveObserver`: removes the observer that `observer` points to.
    pub fn remove_observer(&mut self, observer: &Weak<RefCell<dyn Observer>>) {
        self.observers.retain(|o| !Weak::ptr_eq(o, observer));
    }

    /// Processes the results of the store, until there are none left. The
    /// results of the store may start more store calls, which are processed too.
    fn pump(&mut self) {
        loop {
            let event = self.events.borrow_mut().pop_front();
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

    fn on_data_type_store_created(
        &mut self,
        error: Option<ModelError>,
        store: Option<Box<dyn AiThreadDataStore>>,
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
            queue
                .borrow_mut()
                .push_back(StoreEvent::ReadAllData(error, entries));
        }));
    }

    fn on_read_all_data(&mut self, error: Option<ModelError>, entries: Option<RecordList>) {
        if let Some(error) = error {
            self.change_processor.report_error(&error);
            return;
        }

        for record in entries.unwrap_or_default() {
            let entity = match AiThreadEntity::decode(&record.data) {
                Ok(entity) => entity,
                Err(_) => {
                    let error = ModelError::new(
                        here(),
                        ModelErrorType::DataTypeStoreFailedToDeserializeEntityMetadata,
                    );
                    self.change_processor.report_error(&error);
                    return;
                }
            };
            let server_id = entity.specifics().server_id().to_owned();
            self.ai_thread_entities.insert(server_id, entity);
        }

        self.is_data_loaded = true;
        self.notify_observers(|observer| observer.on_thread_data_store_loaded());

        let queue = Rc::clone(&self.events);
        if let Some(store) = self.data_type_store.as_mut() {
            store.read_all_metadata(Box::new(move |error, batch| {
                queue
                    .borrow_mut()
                    .push_back(StoreEvent::ReadAllMetadata(error, batch));
            }));
        }
    }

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

/// `CreateEntityDataFromSpecifics`.
fn create_entity_data_from_specifics(specifics: &AiThreadSpecifics) -> EntityData {
    let mut entity_data = EntityData::default();
    with_mutable_ai_thread(&mut entity_data.specifics, |ai_thread| {
        *ai_thread = specifics.clone();
    });
    entity_data.name = specifics.server_id().to_owned();
    entity_data
}

/// `SpecificsToEntityProto`.
fn specifics_to_entity_proto(specifics: AiThreadSpecifics) -> AiThreadEntity {
    let mut entity = AiThreadEntity::default();
    entity.set_specifics(specifics);
    entity
}

/// `ApplyEntityProtoToTrimmedSpecifics`: copies the fields that are synced
/// from the entity into `base`.
fn apply_entity_proto_to_trimmed_specifics(entity: &AiThreadEntity, base: &mut AiThreadSpecifics) {
    let specifics = entity.specifics();
    base.r#type = Some(specifics.r#type());
    base.server_id = Some(specifics.server_id().to_owned());
    base.conversation_turn_id = Some(specifics.conversation_turn_id().to_owned());
    base.title = Some(specifics.title().to_owned());
    base.last_turn_time_unix_epoch_millis = Some(specifics.last_turn_time_unix_epoch_millis());
}

/// `specifics->mutable_ai_thread()`: makes the AI thread the set variant of
/// the oneof if it is not, then runs `f` on it.
fn with_mutable_ai_thread(specifics: &mut EntitySpecifics, f: impl FnOnce(&mut AiThreadSpecifics)) {
    if !specifics.has_ai_thread() {
        specifics.specifics_variant = Some(EntitySpecifics_SpecificsVariantOneof::AiThread(
            AiThreadSpecifics::default(),
        ));
    }
    if let Some(EntitySpecifics_SpecificsVariantOneof::AiThread(ai_thread)) =
        &mut specifics.specifics_variant
    {
        f(ai_thread);
    }
}

impl<P: DataTypeLocalChangeProcessor<EntityData = EntityData>> DataTypeSyncBridge
    for AiThreadSyncBridge<P>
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
        self.pump();
        result
    }

    fn get_data_for_commit(
        &mut self,
        storage_keys: Vec<String>,
    ) -> Box<dyn DataBatch<Entity = EntityData>> {
        let mut batch = MutableDataBatch::new();
        for key in storage_keys {
            if let Some(entity) = self.ai_thread_entities.get(&key) {
                let mut entity_data = EntityData {
                    specifics: self
                        .change_processor
                        .get_possibly_trimmed_remote_specifics(&key)
                        .clone(),
                    ..Default::default()
                };
                with_mutable_ai_thread(&mut entity_data.specifics, |ai_thread| {
                    apply_entity_proto_to_trimmed_specifics(entity, ai_thread);
                });
                batch.put(&key, Box::new(entity_data));
            }
        }
        Box::new(batch)
    }

    fn get_all_data_for_debugging(&mut self) -> Box<dyn DataBatch<Entity = EntityData>> {
        let mut batch = MutableDataBatch::new();
        for (server_id, entity) in &self.ai_thread_entities {
            batch.put(
                server_id,
                Box::new(create_entity_data_from_specifics(entity.specifics())),
            );
        }
        Box::new(batch)
    }

    fn get_client_tag(&self, entity_data: &EntityData) -> String {
        self.get_storage_key(entity_data)
    }

    fn get_storage_key(&self, entity_data: &EntityData) -> String {
        entity_data.specifics.ai_thread().server_id().to_owned()
    }

    fn apply_disable_sync_changes(
        &mut self,
        delete_metadata_change_list: Box<dyn MetadataChangeList>,
    ) {
        let removed_server_ids: Vec<String> = self.ai_thread_entities.keys().cloned().collect();
        self.ai_thread_entities.clear();
        if let Some(store) = self.data_type_store.as_mut() {
            store.delete_all_data_and_metadata(delete_metadata_change_list, Box::new(|_| {}));
        }
        // InvalidateWeakPtrs(): the callbacks that are still pending write to
        // the old queue, which is not processed any more.
        self.events = Rc::new(RefCell::new(VecDeque::new()));

        self.notify_observers(|observer| observer.on_thread_removed_remotely(&removed_server_ids));
        self.pump();
    }

    fn is_entity_data_valid(&self, entity_data: &EntityData) -> bool {
        !entity_data.specifics.ai_thread().server_id().is_empty()
    }

    fn trim_all_supported_fields_from_remote_specifics(
        &self,
        entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics {
        // LINT.IfChange(TrimAllSupportedFieldsFromRemoteSpecifics)
        let mut trimmed_specifics = entity_specifics.ai_thread().clone();
        trimmed_specifics.r#type = None;
        trimmed_specifics.server_id = None;
        trimmed_specifics.conversation_turn_id = None;
        trimmed_specifics.title = None;
        trimmed_specifics.last_turn_time_unix_epoch_millis = None;
        // LINT.ThenChange(//components/sync/protocol/ai_thread_specifics.proto:AiThreadSpecifics)

        let mut trimmed_entity_specifics = EntitySpecifics::default();
        if !trimmed_specifics.encode().is_empty() {
            trimmed_entity_specifics.specifics_variant = Some(
                EntitySpecifics_SpecificsVariantOneof::AiThread(trimmed_specifics),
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

impl<P: DataTypeLocalChangeProcessor<EntityData = EntityData>> AiThreadSyncBridge<P> {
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
        let mut added_or_updated: Vec<AiThreadEntity> = Vec::new();
        let mut removed_server_ids: Vec<String> = Vec::new();

        for change in &entity_changes {
            let storage_key = change.storage_key().to_owned();
            match change.change_type() {
                ChangeType::Add | ChangeType::Update => {
                    let entity_specifics = &change.data().specifics;
                    assert!(
                        entity_specifics.has_ai_thread(),
                        "an AI thread change must have AI thread specifics"
                    );
                    let entity = specifics_to_entity_proto(entity_specifics.ai_thread().clone());
                    let data = entity.encode();
                    self.ai_thread_entities
                        .insert(storage_key.clone(), entity.clone());
                    batch.write_data(&storage_key, &data);
                    added_or_updated.push(entity);
                }
                ChangeType::Delete => {
                    self.ai_thread_entities.remove(&storage_key);
                    batch.delete_data(&storage_key);
                    removed_server_ids.push(storage_key);
                }
            }
        }

        let queue = Rc::clone(&self.events);
        store.commit_write_batch(
            batch,
            Box::new(move |error| {
                queue.borrow_mut().push_back(StoreEvent::Committed(error));
            }),
        );

        self.notify_observers(|observer| {
            observer.on_thread_added_or_updated_remotely(&added_or_updated);
            observer.on_thread_removed_remotely(&removed_server_ids);
        });
        None
    }
}
