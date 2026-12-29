// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sharing/incoming_password_sharing_invitation_sync_bridge.{h,cc}`.
//!
//! The bridge is a [`DataTypeSyncBridge`] for the incoming password sharing
//! invitations. It stores no data: an invitation is passed to the password
//! receiver and then deleted from the server. Only the sync metadata is stored.
//!
//! The parts that the bridge calls are traits of this module:
//! - [`SyncMetadataStore`] is the part of `syncer::DataTypeStore` that the bridge
//!   uses. The `DataTypeStore` trait of `components-sync-s5` has no write
//!   batch with a metadata change list, so this trait is used instead.
//! - [`IncomingInvitationReceiver`] is the call of `PasswordReceiverService` that
//!   the bridge makes.
//! - The change processor is `DataTypeLocalChangeProcessor`, as in the other
//!   bridges.
//!
//! ## Differences from the C++
//!
//! - The C++ bridge holds a raw pointer to the password receiver service. Here
//!   the bridge shares it, as `Rc<RefCell<_>>`.
//! - The store factory is called with a callback that receives the store. The
//!   `DataType` argument is not needed, since the factory is for this type only.
//! - A null store or receiver is not representable. The C++ `CHECK`s that
//!   guard these calls are `assert!`s with a `# Panics` note.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics;
use components_history_s2::model::entity_change::{ChangeType, EntityChange};
use components_history_s2::model::mutable_data_batch::MutableDataBatch;
use components_sync_s1::base::deletion_origin::DeletionOrigin;
use components_sync_s2::model::data_batch::DataBatch;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::ModelError;
use components_sync_s5::data_type_sync_bridge::{model_starting, DataTypeSyncBridge};
use components_sync_s5::entity_data::EntityData;

/// The callback of the store creation and of the store reads, which get the
/// error or the result.
pub type StoreInitCallback<S> = Box<dyn FnOnce(Option<ModelError>, Option<S>)>;
/// The callback of `ReadAllMetadata`.
pub type ReadMetadataCallback = Box<dyn FnOnce(Option<ModelError>, Option<MetadataBatch>)>;
/// The callback of `CommitWriteBatch` and of `DeleteAllDataAndMetadata`.
pub type CommitCallback = Box<dyn FnOnce(Option<ModelError>)>;

/// The part of `syncer::DataTypeStore` that the bridge uses. The callbacks run
/// later, as the C++ store posts them.
pub trait SyncMetadataStore {
    /// `DataTypeStore::WriteBatch`, which keeps the metadata change list.
    type WriteBatch: SyncWriteBatch;

    /// `ReadAllMetadata(callback)`.
    fn read_all_metadata(&mut self, callback: ReadMetadataCallback);

    /// `CreateWriteBatch(metadata_change_list)`.
    fn create_write_batch(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
    ) -> Self::WriteBatch;

    /// `CommitWriteBatch(batch, callback)`.
    fn commit_write_batch(&mut self, batch: Self::WriteBatch, callback: CommitCallback);

    /// `DeleteAllDataAndMetadata(metadata_change_list, callback)`.
    fn delete_all_data_and_metadata(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        callback: CommitCallback,
    );
}

/// `DataTypeStore::WriteBatch::GetMetadataChangeList()`.
pub trait SyncWriteBatch {
    /// The metadata change list of the batch.
    fn metadata_change_list(&mut self) -> &mut dyn MetadataChangeList;
}

/// The call of `PasswordReceiverService` that the bridge makes.
pub trait IncomingInvitationReceiver {
    /// `ProcessIncomingSharingInvitation(invitation)`.
    fn process_incoming_sharing_invitation(
        &mut self,
        invitation: IncomingPasswordSharingInvitationSpecifics,
    );
}

/// `OnceDataTypeStoreFactory`: creates the store, and calls back once with it.
pub type StoreFactory<S> = Box<dyn FnOnce(StoreInitCallback<S>)>;

/// `IncomingPasswordSharingInvitationSyncBridge`.
pub struct IncomingPasswordSharingInvitationSyncBridge<P, S, R> {
    /// The change processor, which the bridge owns.
    change_processor: P,
    /// `sync_metadata_store_`: stores only the sync metadata.
    sync_metadata_store: Option<S>,
    /// `password_receiver_service_`: processes the incoming invitations.
    password_receiver_service: Option<Rc<RefCell<R>>>,
    /// The bridge as seen by its callbacks, as `weak_ptr_factory_`.
    weak_self: Weak<RefCell<Self>>,
}

impl<P, S, R> IncomingPasswordSharingInvitationSyncBridge<P, S, R>
where
    P: DataTypeLocalChangeProcessor<EntityData = EntityData> + 'static,
    S: SyncMetadataStore + 'static,
    R: IncomingInvitationReceiver + 'static,
{
    /// The constructor. It tells the processor about the bridge, and asks
    /// `create_sync_metadata_store` for the store.
    pub fn new(
        change_processor: P,
        create_sync_metadata_store: StoreFactory<S>,
    ) -> Rc<RefCell<Self>>
    where
        P: DataTypeLocalChangeProcessor<
            Bridge = RefCell<IncomingPasswordSharingInvitationSyncBridge<P, S, R>>,
        >,
    {
        let bridge = Rc::new(RefCell::new(Self {
            change_processor,
            sync_metadata_store: None,
            password_receiver_service: None,
            weak_self: Weak::new(),
        }));
        bridge.borrow_mut().weak_self = Rc::downgrade(&bridge);
        model_starting(&bridge);

        let weak = Rc::downgrade(&bridge);
        create_sync_metadata_store(Box::new(move |error, store| {
            if let Some(bridge) = weak.upgrade() {
                bridge.borrow_mut().on_data_type_store_created(error, store);
            }
        }));
        bridge
    }

    /// `SetPasswordReceiverService`. It must be called before any interaction
    /// with the server has started.
    pub fn set_password_receiver_service(&mut self, service: Rc<RefCell<R>>) {
        self.password_receiver_service = Some(service);
    }

    /// `OnDataTypeStoreCreated`.
    fn on_data_type_store_created(&mut self, error: Option<ModelError>, store: Option<S>) {
        if let Some(error) = error {
            self.change_processor.report_error(&error);
            return;
        }
        let Some(store) = store else {
            return;
        };
        self.sync_metadata_store = Some(store);
        let weak = self.weak_self.clone();
        if let Some(store) = self.sync_metadata_store.as_mut() {
            store.read_all_metadata(Box::new(move |error, metadata_batch| {
                if let Some(bridge) = weak.upgrade() {
                    bridge
                        .borrow_mut()
                        .on_read_all_metadata(error, metadata_batch);
                }
            }));
        }
    }

    /// `OnReadAllMetadata`.
    fn on_read_all_metadata(
        &mut self,
        error: Option<ModelError>,
        metadata_batch: Option<MetadataBatch>,
    ) {
        if let Some(error) = error {
            self.change_processor.report_error(&error);
            return;
        }
        if let Some(batch) = metadata_batch {
            self.change_processor.model_ready_to_sync(Box::new(batch));
        }
    }

    /// `OnCommitSyncMetadata`.
    fn on_commit_sync_metadata(&mut self, error: Option<ModelError>) {
        if let Some(error) = error {
            self.change_processor.report_error(&error);
        }
    }

    /// `CommitSyncMetadata(batch)`.
    fn commit_sync_metadata(&mut self, batch: <S as SyncMetadataStore>::WriteBatch) {
        let weak = self.weak_self.clone();
        let Some(store) = self.sync_metadata_store.as_mut() else {
            panic!("the sync metadata store is created before its batches are committed");
        };
        store.commit_write_batch(
            batch,
            Box::new(move |error| {
                if let Some(bridge) = weak.upgrade() {
                    bridge.borrow_mut().on_commit_sync_metadata(error);
                }
            }),
        );
    }
}

impl<P, S, R> DataTypeSyncBridge for IncomingPasswordSharingInvitationSyncBridge<P, S, R>
where
    P: DataTypeLocalChangeProcessor<EntityData = EntityData> + 'static,
    S: SyncMetadataStore + 'static,
    R: IncomingInvitationReceiver + 'static,
{
    type EntityChange = Box<EntityChange>;
    type CommitError = ();
    type FailedCommitResponse = ();
    type ChangeProcessor = P;

    /// `OnSyncStarting`. The receiver must be set before the sync starts.
    ///
    /// # Panics
    ///
    /// If the password receiver service has not been set.
    fn on_sync_starting(&mut self, _request: &DataTypeActivationRequest) {
        assert!(
            self.password_receiver_service.is_some(),
            "CHECK failed: password_receiver_service_"
        );
    }

    /// `MergeFullSyncData`. There is no local data, so it applies the changes as
    /// incremental ones.
    fn merge_full_sync_data(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_data: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        self.apply_incremental_sync_changes(metadata_change_list, entity_data)
    }

    /// `ApplyIncrementalSyncChanges`. Each invitation is passed to the receiver,
    /// and then deleted from the server. Deletions are ignored.
    ///
    /// # Panics
    ///
    /// If the password receiver service or the sync metadata store is not set.
    fn apply_incremental_sync_changes(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_changes: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        let Some(receiver) = self.password_receiver_service.clone() else {
            panic!("CHECK failed: password_receiver_service_");
        };
        let Some(store) = self.sync_metadata_store.as_mut() else {
            panic!("the sync metadata store is created before changes are applied");
        };
        let mut batch = store.create_write_batch(metadata_change_list);

        for change in &entity_changes {
            if change.change_type() == ChangeType::Delete {
                // The bridge stores no data, so incoming deletions are ignored.
                continue;
            }
            let invitation = change
                .data()
                .specifics
                .incoming_password_sharing_invitation()
                .clone();
            receiver
                .borrow_mut()
                .process_incoming_sharing_invitation(invitation);

            // After the invitation has been processed, delete it from the server,
            // so that no other client will process it.
            self.change_processor.delete(
                change.storage_key(),
                &DeletionOrigin::unspecified(),
                batch.metadata_change_list(),
            );
        }

        self.commit_sync_metadata(batch);
        None
    }

    /// `GetDataForCommit`. The type is never committed.
    ///
    /// # Panics
    ///
    /// Always. The C++ code reaches `NOTREACHED()`.
    fn get_data_for_commit(
        &mut self,
        _storage_keys: Vec<String>,
    ) -> Box<dyn DataBatch<Entity = EntityData>> {
        panic!("This data type does not store or commit any data to the server.");
    }

    /// `GetAllDataForDebugging`. There is no data stored locally, so the result
    /// is empty.
    fn get_all_data_for_debugging(&mut self) -> Box<dyn DataBatch<Entity = EntityData>> {
        Box::new(MutableDataBatch::new())
    }

    /// `GetClientTag`: the GUID of the invitation.
    fn get_client_tag(&self, entity_data: &EntityData) -> String {
        entity_data
            .specifics
            .incoming_password_sharing_invitation()
            .guid()
            .to_string()
    }

    /// `GetStorageKey`: the same as the client tag.
    fn get_storage_key(&self, entity_data: &EntityData) -> String {
        self.get_client_tag(entity_data)
    }

    /// `SupportsGetClientTag`.
    fn supports_get_client_tag(&self) -> bool {
        true
    }

    /// `SupportsGetStorageKey`.
    fn supports_get_storage_key(&self) -> bool {
        true
    }

    /// `ApplyDisableSyncChanges`: deletes all the sync metadata.
    ///
    /// # Panics
    ///
    /// If the sync metadata store is not set.
    fn apply_disable_sync_changes(
        &mut self,
        delete_metadata_change_list: Box<dyn MetadataChangeList>,
    ) {
        let Some(store) = self.sync_metadata_store.as_mut() else {
            panic!("CHECK failed: sync_metadata_store_");
        };
        store.delete_all_data_and_metadata(delete_metadata_change_list, Box::new(|_| {}));
    }

    /// `TrimAllSupportedFieldsFromRemoteSpecifics`. All fields are cleared, to
    /// avoid the memory and I/O overhead of a copy of the data.
    fn trim_all_supported_fields_from_remote_specifics(
        &self,
        _entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics {
        EntitySpecifics::default()
    }

    /// `IsEntityDataValid`. The invitation has a valid GUID, a sender email and
    /// the client only data. The other fields are checked by the receiver.
    fn is_entity_data_valid(&self, entity_data: &EntityData) -> bool {
        if !entity_data
            .specifics
            .has_incoming_password_sharing_invitation()
        {
            return false;
        }
        let specifics = entity_data.specifics.incoming_password_sharing_invitation();
        is_lowercase_uuid(specifics.guid())
            && specifics
                .sender_info
                .as_ref()
                .and_then(|info| info.user_display_info.as_ref())
                .and_then(|display| display.email.as_deref())
                .is_some_and(|email| !email.is_empty())
            && specifics.has_client_only_unencrypted_data()
    }

    fn change_processor(&self) -> &P {
        &self.change_processor
    }

    fn change_processor_mut(&mut self) -> &mut P {
        &mut self.change_processor
    }
}

/// `base::Uuid::ParseLowercase(text).is_valid()`: 36 characters, with hyphens
/// at positions 8, 13, 18 and 23, and lowercase hexadecimal digits elsewhere.
fn is_lowercase_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, &byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
}

#[cfg(test)]
mod tests;
