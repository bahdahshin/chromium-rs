// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/data_type_local_change_processor.h`.
//!
//! The C++ `EntityData` and `DataTypeSyncBridge` classes are not in this slice.
//! The trait takes them as the associated types `EntityData` and `Bridge`. The
//! bridge is held through a `Weak` pointer, which is the non-owning pointer of
//! the C++ code.

use std::rc::{Rc, Weak};

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::deletion_origin::DeletionOrigin;
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::data_type_controller_delegate::DataTypeControllerDelegate;
use super::metadata_batch::MetadataBatch;
use super::metadata_change_list::MetadataChangeList;
use super::model_error::ModelError;

/// `DataTypeLocalChangeProcessor`: the interface that the bridge uses to tell
/// sync about the local changes. It lives on the model sequence.
pub trait DataTypeLocalChangeProcessor {
    /// `EntityData`: the data of one entity.
    type EntityData;
    /// `DataTypeSyncBridge`.
    type Bridge: ?Sized;
    /// The delegate of the controller of this processor.
    type ControllerDelegate: DataTypeControllerDelegate + ?Sized;

    /// Informs the processor of a new or updated entity. The `entity_data` does
    /// not need to be fully set. It should have at least the specifics and a
    /// non-unique name. The processor fills in the rest if the bridge does not
    /// need to. If `client_tag_hash` is not set, the bridge's `GetClientTag()`
    /// is used, and it must be supported.
    fn put(
        &mut self,
        storage_key: &str,
        entity_data: Box<Self::EntityData>,
        metadata_change_list: &mut dyn MetadataChangeList,
    );

    /// Informs the processor of a deleted entity. The call is ignored if
    /// `storage_key` is unknown. `origin` says which code path the deletion
    /// comes from.
    fn delete(
        &mut self,
        storage_key: &str,
        origin: &DeletionOrigin,
        metadata_change_list: &mut dyn MetadataChangeList,
    );

    /// Sets the storage key of a new entity, for the data types that cannot
    /// generate a storage key from the `EntityData`. The bridge calls this when it
    /// handles `MergeFullSyncData` or `ApplyIncrementalSyncChanges`.
    fn update_storage_key(
        &mut self,
        entity_data: &Self::EntityData,
        storage_key: &str,
        metadata_change_list: &mut dyn MetadataChangeList,
    );

    /// Removes the entity metadata and stops tracking the entity. This is for the
    /// local deletions that must not be synced up. The call is ignored if
    /// `storage_key` is unknown.
    fn untrack_entity_for_storage_key(&mut self, storage_key: &str);

    /// Like [`DataTypeLocalChangeProcessor::untrack_entity_for_storage_key`], but
    /// the entity is found by its client tag hash. The call is ignored if the
    /// hash is unknown.
    fn untrack_entity_for_client_tag_hash(&mut self, client_tag_hash: &ClientTagHash);

    /// The storage keys of all tracked entities, including the tombstones.
    fn get_all_tracked_storage_keys(&self) -> Vec<String>;

    /// Whether a tracked entity has local changes. A commit may be in progress.
    fn is_entity_unsynced(&self, storage_key: &str) -> bool;

    /// The creation time of the sync entity, or a null time if it is not tracked.
    fn get_entity_creation_time(&self, storage_key: &str) -> Time;

    /// The modification time of the sync entity, or a null time if it is not
    /// tracked.
    fn get_entity_modification_time(&self, storage_key: &str) -> Time;

    /// Passes the bridge to the processor, so that the processor can notify the
    /// bridge of events. The bridge must outlive this object.
    fn on_model_starting(&mut self, bridge: Weak<Self::Bridge>);

    /// Called once by the bridge during initialization, unless it reports an
    /// error. The bridge must be able to handle `MergeFullSyncData` and
    /// `ApplyIncrementalSyncChanges` synchronously after this.
    fn model_ready_to_sync(&mut self, batch: Box<MetadataBatch>);

    /// Whether the processor's metadata tracks the data of the type. If false,
    /// `put` and `delete` do nothing.
    fn is_tracking_metadata(&self) -> bool;

    /// The Gaia ID whose metadata is tracked, or empty if none is tracked.
    fn tracked_gaia_id(&self) -> GaiaId;

    /// The cache GUID whose metadata is tracked, or empty if none is tracked.
    fn tracked_cache_guid(&self) -> String;

    /// Reports an error in the model to sync. Outstanding callbacks are not
    /// expected to be called after an error. Sync is then disabled for the type,
    /// usually until the next restart.
    fn report_error(&mut self, error: &ModelError);

    /// The error that the processor has encountered, if any.
    fn get_error(&self) -> Option<ModelError>;

    /// The delegate of the controller.
    fn get_controller_delegate(&mut self) -> Weak<Self::ControllerDelegate>;

    /// The cached remote specifics of `storage_key`, possibly trimmed. If the
    /// storage key is unknown, or the trimmed specifics are not available, the
    /// empty specifics are returned.
    fn get_possibly_trimmed_remote_specifics(&self, storage_key: &str) -> &EntitySpecifics;

    /// A unique position after the entity `storage_key_before` for the entity
    /// `target_client_tag_hash`. The storage key must be tracked, and in order.
    fn unique_position_after(
        &self,
        storage_key_before: &str,
        target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition;

    /// A unique position before the entity `storage_key_after`.
    fn unique_position_before(
        &self,
        storage_key_after: &str,
        target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition;

    /// A unique position between `storage_key_before` and `storage_key_after`.
    fn unique_position_between(
        &self,
        storage_key_before: &str,
        storage_key_after: &str,
        target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition;

    /// A unique position for the first entity of a type.
    fn unique_position_for_initial_entity(
        &self,
        target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition;

    /// The current unique position of a tracked entity. This may be the default
    /// proto, if the entity had no unique position before.
    fn get_unique_position_for_storage_key(&self, storage_key: &str) -> UniquePosition;

    /// A weak pointer to the processor, which the processor owns through `this`.
    fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self>
    where
        Self: Sized;
}
