// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/processor_entity.h` and `.cc`.
//!
//! `ProcessorEntityMetadata` is in a header that no crate has. The part that
//! this class uses is the trait [`ProcessorEntityMetadata`], which the caller
//! implements. `ProcessorEntity` is generic over it.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
use components_password_manager_s3::collaboration_metadata::CollaborationMetadata;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::deletion_origin::DeletionOrigin;
use components_sync_s1::base::time::proto_time_to_time;
use components_sync_s5::attachment_metadata::AttachmentMetadata;
use components_sync_s5::entity_data::EntityData;
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitRequestData, CommitResponseData, UpdateResponseData, UNCOMMITTED_VERSION,
};
use url_s2::gurl::GURL;

/// The part of `ProcessorEntityMetadata` that [`ProcessorEntity`] uses. Its
/// methods have the behaviour of the C++ methods of the same names, which the
/// implementation of the caller must keep.
pub trait ProcessorEntityMetadata: Sized {
    /// `ProcessorEntityMetadata::CreateNew`.
    fn create_new(client_tag_hash: &ClientTagHash, server_id: &str, creation_time: Time) -> Self;

    /// `ProcessorEntityMetadata::FromProto`. Returns `None` if the metadata is
    /// invalid.
    fn from_proto(metadata: EntityMetadata) -> Option<Self>;

    /// `proto()`.
    fn proto(&self) -> &EntityMetadata;

    /// `GetClientTagHash`.
    fn get_client_tag_hash(&self) -> ClientTagHash;

    /// `MatchesData`.
    fn matches_data(&self, data: &EntityData) -> bool;

    /// `MatchesOwnBaseData`.
    fn matches_own_base_data(&self) -> bool;

    /// `MatchesBaseData`.
    fn matches_base_data(&self, data: &EntityData) -> bool;

    /// `IsUnsynced`.
    fn is_unsynced(&self) -> bool;

    /// `IsUnsyncedLocalCreation`.
    fn is_unsynced_local_creation(&self) -> bool;

    /// `IsVersionAlreadyKnown`.
    fn is_version_already_known(&self, update_version: i64) -> bool;

    /// `RecordIgnoredRemoteUpdate`.
    fn record_ignored_remote_update(&mut self, update: &UpdateResponseData);

    /// `RecordAcceptedRemoteUpdate`.
    fn record_accepted_remote_update(
        &mut self,
        update: &UpdateResponseData,
        trimmed_specifics: EntitySpecifics,
        unique_position: Option<UniquePosition>,
    );

    /// `RecordForcedRemoteUpdate`.
    fn record_forced_remote_update(
        &mut self,
        update: &UpdateResponseData,
        trimmed_specifics: EntitySpecifics,
        unique_position: Option<UniquePosition>,
    );

    /// `OverrideServerMetadata`.
    fn override_server_metadata(&mut self, server_id: &str, server_version: i64);

    /// `RecordLocalUpdate`.
    fn record_local_update(
        &mut self,
        data: &EntityData,
        trimmed_specifics: EntitySpecifics,
        unique_position: Option<UniquePosition>,
    );

    /// `RecordLocalDeletion`.
    fn record_local_deletion(&mut self, origin: &DeletionOrigin);

    /// `RecordCommitResponse`.
    fn record_commit_response(&mut self, data: &CommitResponseData);

    /// `IncrementSequenceNumber`.
    fn increment_sequence_number(&mut self);

    /// `EstimateMemoryUsage`.
    fn estimate_memory_usage(&self) -> usize;

    /// `HasPendingAttachmentUpload`.
    fn has_pending_attachment_upload(&self) -> bool;

    /// `RecordAttachmentUploadQueued`.
    fn record_attachment_upload_queued(&mut self, file_path: &Path);

    /// `RecordAttachmentUploadResumeUrlReceived`.
    fn record_attachment_upload_resume_url_received(&mut self, upload_url: &GURL);

    /// `RecordAttachmentUploadCompleted`.
    fn record_attachment_upload_completed(&mut self, temporary_blob_id: &str);

    /// `RecordPendingAttachmentUploadCleared`.
    fn record_pending_attachment_upload_cleared(&mut self);
}

/// `base::GetDeleteFileCallback` on the background thread of the C++ thread
/// pool. The caller supplies the deletion, since no thread pool exists here.
pub trait AttachmentFileDeleter {
    /// Deletes the file at `file_path`, some time after this call.
    fn delete_file_async(&self, file_path: &Path);
}

/// `ProcessorEntity::DeleteAttachmentFileAsync`.
///
/// # Panics
///
/// Panics if `file_path` is empty.
pub fn delete_attachment_file_async(deleter: &dyn AttachmentFileDeleter, file_path: &Path) {
    assert!(!file_path.as_os_str().is_empty());
    deleter.delete_file_async(file_path);
}

/// The estimate of a string from its capacity, as `EstimateMemoryUsage` of a
/// `std::string` gives it.
fn string_usage(capacity: usize) -> usize {
    if capacity == 0 {
        0
    } else {
        capacity.saturating_add(1)
    }
}

/// `ProcessorEntity`: the state of one entity for the processor of its type.
/// It keeps the metadata, and the data of a local change until the commit is
/// acknowledged.
pub struct ProcessorEntity<M: ProcessorEntityMetadata> {
    /// `storage_key_`.
    storage_key: String,
    /// `metadata_`: the serializable sync metadata.
    metadata: M,
    /// `commit_data_`: data that exists for items being committed only. It is
    /// moved away when the commit request is sent.
    commit_data: Option<Box<EntityData>>,
    /// `commit_requested_sequence_number_`.
    commit_requested_sequence_number: i64,
    /// `abort_attachment_upload_callback_`.
    abort_attachment_upload_callback: Option<Box<dyn FnOnce()>>,
    /// Deletes the staging files of attachments.
    deleter: Rc<dyn AttachmentFileDeleter>,
}

impl<M: ProcessorEntityMetadata> ProcessorEntity<M> {
    /// `ProcessorEntity::CreateNew`: an item that was created locally or that
    /// was received from the server as new.
    pub fn create_new(
        storage_key: &str,
        client_tag_hash: &ClientTagHash,
        server_id: &str,
        creation_time: Time,
        deleter: Rc<dyn AttachmentFileDeleter>,
    ) -> Box<Self> {
        Box::new(Self::new(
            storage_key,
            M::create_new(client_tag_hash, server_id, creation_time),
            deleter,
        ))
    }

    /// `ProcessorEntity::CreateFromMetadata`: an item loaded from storage. Returns
    /// `None` if `metadata` is invalid.
    ///
    /// # Panics
    ///
    /// Panics if `storage_key` is empty, in debug builds.
    pub fn create_from_metadata(
        storage_key: &str,
        metadata: EntityMetadata,
        deleter: Rc<dyn AttachmentFileDeleter>,
    ) -> Option<Box<Self>> {
        debug_assert!(!storage_key.is_empty());
        let entity_metadata = M::from_proto(metadata)?;
        Some(Box::new(Self::new(storage_key, entity_metadata, deleter)))
    }

    /// `ProcessorEntity::ProcessorEntity`.
    fn new(storage_key: &str, metadata: M, deleter: Rc<dyn AttachmentFileDeleter>) -> Self {
        let commit_requested_sequence_number = metadata.proto().acked_sequence_number();
        Self {
            storage_key: storage_key.to_owned(),
            metadata,
            commit_data: None,
            commit_requested_sequence_number,
            abort_attachment_upload_callback: None,
            deleter,
        }
    }

    /// `storage_key()`.
    pub fn storage_key(&self) -> &str {
        &self.storage_key
    }

    /// `metadata()`.
    pub fn metadata(&self) -> &EntityMetadata {
        self.metadata.proto()
    }

    /// `GetClientTagHash`.
    pub fn get_client_tag_hash(&self) -> ClientTagHash {
        self.metadata.get_client_tag_hash()
    }

    /// `SetStorageKey`.
    ///
    /// # Panics
    ///
    /// Debug builds check that the storage key was empty and is not now.
    pub fn set_storage_key(&mut self, storage_key: &str) {
        debug_assert!(self.storage_key.is_empty());
        debug_assert!(!storage_key.is_empty());
        self.storage_key = storage_key.to_owned();
    }

    /// `ClearStorageKey`.
    pub fn clear_storage_key(&mut self) {
        self.storage_key.clear();
    }

    /// `SetCommitData`. Updates the fields of `data` from the metadata, and
    /// caches it.
    pub fn set_commit_data(&mut self, mut data: Box<EntityData>) {
        let metadata = self.metadata.proto();
        // Updates the fields of `data` from the metadata.
        data.client_tag_hash =
            ClientTagHash::from_hashed(metadata.client_tag_hash().as_bytes().to_vec());
        if !metadata.server_id().is_empty() {
            data.id = metadata.server_id().to_owned();
        }
        data.creation_time = proto_time_to_time(metadata.creation_time());
        data.modification_time = proto_time_to_time(metadata.modification_time());
        let attachment = metadata.attachment_metadata().attachment();
        if attachment.has_temporary_blob_id() {
            data.attachment_metadata = AttachmentMetadata::from_proto(attachment);
        }
        self.commit_data = Some(data);
        // The C++ DCHECK is violated for some types (crbug.com/408182457), so
        // it is a debug assertion here too.
        debug_assert!(self.has_commit_data());
    }

    /// `HasCommitData`.
    pub fn has_commit_data(&self) -> bool {
        self.commit_data
            .as_ref()
            .is_some_and(|data| !data.client_tag_hash.value().is_empty())
    }

    /// `MatchesData`.
    pub fn matches_data(&self, data: &EntityData) -> bool {
        self.metadata.matches_data(data)
    }

    /// `MatchesOwnBaseData`.
    pub fn matches_own_base_data(&self) -> bool {
        self.metadata.matches_own_base_data()
    }

    /// `MatchesBaseData`.
    pub fn matches_base_data(&self, data: &EntityData) -> bool {
        self.metadata.matches_base_data(data)
    }

    /// `IsUnsynced`.
    pub fn is_unsynced(&self) -> bool {
        self.metadata.is_unsynced()
    }

    /// `IsUnsyncedLocalCreation`.
    pub fn is_unsynced_local_creation(&self) -> bool {
        self.metadata.is_unsynced_local_creation()
    }

    /// `RequiresCommitRequest`. The entity is held back from commit while its
    /// attachment is still being uploaded.
    pub fn requires_commit_request(&self) -> bool {
        self.metadata().sequence_number() > self.commit_requested_sequence_number
            && !self.has_pending_attachment_upload()
    }

    /// `RequiresCommitData`.
    pub fn requires_commit_data(&self) -> bool {
        self.requires_commit_request() && !self.has_commit_data() && !self.metadata().is_deleted()
    }

    /// `CanClearMetadata`: the entity is deleted and up to date with the server.
    pub fn can_clear_metadata(&self) -> bool {
        self.metadata().is_deleted() && !self.is_unsynced()
    }

    /// `IsVersionAlreadyKnown`.
    pub fn is_version_already_known(&self, update_version: i64) -> bool {
        self.metadata.is_version_already_known(update_version)
    }

    /// `UpdateCommitDataAndSequenceAfterRemoteUpdate`. Either the commit data
    /// already matched, or the pending commit needs to be requeued.
    fn update_commit_data_and_sequence_after_remote_update(&mut self) {
        self.commit_requested_sequence_number = self.metadata().acked_sequence_number();
        let server_id = self.metadata().server_id().to_owned();
        let has_commit_data = self.has_commit_data();
        // If a local change was made while the server assigned a new ID to the
        // entity, the ID in the cached commit data is updated.
        if let Some(commit_data) = self.commit_data.as_mut() {
            if has_commit_data && commit_data.id != server_id {
                debug_assert!(commit_data.id.is_empty());
                commit_data.id = server_id;
            }
        }
    }

    /// `RecordIgnoredRemoteUpdate`.
    pub fn record_ignored_remote_update(&mut self, update: &UpdateResponseData) {
        debug_assert!(
            self.metadata().server_id().is_empty()
                || self.metadata().server_id() == update.entity.id
        );
        self.metadata.record_ignored_remote_update(update);
        self.update_commit_data_and_sequence_after_remote_update();
    }

    /// `RecordAcceptedRemoteUpdate`: the data of `update` is the new data.
    ///
    /// # Panics
    ///
    /// Panics if the entity is unsynced or has a pending attachment upload.
    pub fn record_accepted_remote_update(
        &mut self,
        update: &UpdateResponseData,
        trimmed_specifics: EntitySpecifics,
        unique_position: Option<UniquePosition>,
    ) {
        assert!(!self.is_unsynced());
        assert!(!self.has_pending_attachment_upload());
        self.metadata
            .record_accepted_remote_update(update, trimmed_specifics, unique_position);
        self.update_commit_data_and_sequence_after_remote_update();
    }

    /// `RecordForcedRemoteUpdate`: the server won a conflict, so the pending
    /// commit is squashed with the update.
    ///
    /// # Panics
    ///
    /// Panics if the entity is not unsynced.
    pub fn record_forced_remote_update(
        &mut self,
        update: &UpdateResponseData,
        trimmed_specifics: EntitySpecifics,
        unique_position: Option<UniquePosition>,
    ) {
        assert!(self.is_unsynced());
        self.clear_pending_attachment_upload();
        self.commit_data = None;
        self.metadata
            .record_forced_remote_update(update, trimmed_specifics, unique_position);
        self.update_commit_data_and_sequence_after_remote_update();
    }

    /// `OverrideServerMetadata`. Used for metadata resets, to force updates.
    pub fn override_server_metadata(&mut self, server_id: &str, server_version: i64) {
        self.metadata
            .override_server_metadata(server_id, server_version);
        if let Some(commit_data) = self.commit_data.as_mut() {
            commit_data.id = server_id.to_owned();
        }
    }

    /// `RecordLocalUpdate`: applies a local change to the item.
    pub fn record_local_update(
        &mut self,
        data: Box<EntityData>,
        trimmed_specifics: EntitySpecifics,
        unique_position: Option<UniquePosition>,
    ) {
        debug_assert!(!self.metadata().client_tag_hash().is_empty());
        // A pending attachment upload is carried over across local specifics
        // updates, unless `record_attachment_upload_queued` replaces it.
        self.metadata
            .record_local_update(&data, trimmed_specifics, unique_position);
        self.set_commit_data(data);
    }

    /// `RecordLocalDeletion`. Returns true if the server might know the entity,
    /// so that a tombstone must be sent.
    pub fn record_local_deletion(&mut self, origin: &DeletionOrigin) -> bool {
        self.clear_pending_attachment_upload();
        self.commit_data = None;
        self.metadata.record_local_deletion(origin);
        // Note (crbug.com/41329567): this check does not send a tombstone in some
        // cases where it should. The legacy behaviour is kept.
        self.metadata().server_version() != UNCOMMITTED_VERSION
            || self.commit_requested_sequence_number > self.metadata().acked_sequence_number()
    }

    /// `InitializeCommitRequestData`: fills `request` with the uncommitted state.
    ///
    /// # Panics
    ///
    /// Panics if an attachment upload is pending.
    pub fn initialize_commit_request_data(&mut self, request: &mut CommitRequestData) {
        assert!(!self.has_pending_attachment_upload());
        if !self.metadata().is_deleted() {
            debug_assert!(self.has_commit_data());
            if let Some(commit_data) = self.commit_data.as_ref() {
                debug_assert_eq!(
                    commit_data.client_tag_hash.value(),
                    self.metadata().client_tag_hash().as_bytes()
                );
                debug_assert_eq!(commit_data.id, self.metadata().server_id());
            }
            request.entity = self.commit_data.take();
        } else {
            // An EntityData with empty specifics marks the deletion. It is made
            // here, so that a pending deletion can be loaded on startup.
            let metadata = self.metadata();
            let mut data = EntityData {
                client_tag_hash: ClientTagHash::from_hashed(
                    metadata.client_tag_hash().as_bytes().to_vec(),
                ),
                id: metadata.server_id().to_owned(),
                creation_time: proto_time_to_time(metadata.creation_time()),
                modification_time: proto_time_to_time(metadata.modification_time()),
                ..EntityData::default()
            };
            if metadata.has_deletion_origin() {
                data.deletion_origin = Some(metadata.deletion_origin().clone());
            }
            if metadata.has_collaboration() {
                data.collaboration_metadata = Some(CollaborationMetadata::from_local_proto(
                    metadata.collaboration(),
                ));
            }
            request.entity = Some(Box::new(data));
        }

        request.sequence_number = self.metadata().sequence_number();
        request.base_version = self.metadata().server_version();
        request.specifics_hash = self.metadata().specifics_hash().as_bytes().to_vec();
        self.commit_requested_sequence_number = self.metadata().sequence_number();
    }

    /// `ReceiveCommitResponse`. `commit_only` is true for types whose version
    /// is not sent to the server.
    ///
    /// # Panics
    ///
    /// Panics if the response is for another entity, or if it does not
    /// acknowledge a new sequence number.
    pub fn receive_commit_response(&mut self, data: &CommitResponseData, commit_only: bool) {
        assert_eq!(
            self.metadata().client_tag_hash().as_bytes(),
            data.client_tag_hash.value()
        );
        assert!(data.sequence_number > self.metadata().acked_sequence_number());
        // The version is not valid for commit-only types, as it is stripped
        // before being sent, so an unexpected version is ignored.
        if !commit_only && data.response_version <= self.metadata().server_version() {
            return;
        }

        // The server can assign a new ID in a commit response.
        self.metadata.record_commit_response(data);
        if !self.is_unsynced() {
            // Clears the pending commit data, as no other commit request came
            // after the one that is being acknowledged.
            self.commit_data = None;
        } else {
            let server_id = self.metadata().server_id().to_owned();
            let has_commit_data = self.has_commit_data();
            // A local change made while the server assigned a new ID.
            if let Some(commit_data) = self.commit_data.as_mut() {
                if has_commit_data && commit_data.id != server_id {
                    commit_data.id = server_id;
                }
            }
        }
    }

    /// `ClearTransientSyncState`. The commit requests that were not acknowledged
    /// were dropped, so they are forgotten.
    pub fn clear_transient_sync_state(&mut self) {
        self.commit_requested_sequence_number = self.metadata().acked_sequence_number();
    }

    /// `IncrementSequenceNumber`.
    pub fn increment_sequence_number(&mut self, _modification_time: Time) {
        self.metadata.increment_sequence_number();
    }

    /// `EstimateMemoryUsage`: an estimate of the dynamically allocated memory.
    pub fn estimate_memory_usage(&self) -> usize {
        let mut memory_usage = self.metadata.estimate_memory_usage();
        memory_usage += string_usage(self.storage_key.capacity());
        memory_usage += self
            .commit_data
            .as_ref()
            .map_or(0, |data| data.estimate_memory_usage());
        memory_usage
    }

    /// `HasPendingAttachmentUpload`.
    pub fn has_pending_attachment_upload(&self) -> bool {
        self.metadata.has_pending_attachment_upload()
    }

    /// `HasAttachmentUploadInProgress`: an abort callback is registered.
    pub fn has_attachment_upload_in_progress(&self) -> bool {
        self.abort_attachment_upload_callback.is_some()
    }

    /// `RecordAttachmentUploadQueued`. Holds the entity back from commit until
    /// [`Self::record_attachment_upload_completed`]. The staging file at
    /// `file_path` belongs to this entity, and is deleted when the upload ends.
    pub fn record_attachment_upload_queued(&mut self, file_path: &Path) {
        self.clear_pending_attachment_upload();
        self.metadata.record_attachment_upload_queued(file_path);
    }

    /// `RecordAttachmentUploadStarted`: the network upload is in flight, and
    /// `abort_attachment_upload_callback` aborts it.
    ///
    /// # Panics
    ///
    /// Panics if there is no pending upload, or if an upload is in progress.
    pub fn record_attachment_upload_started(
        &mut self,
        abort_attachment_upload_callback: Box<dyn FnOnce()>,
    ) {
        assert!(self.has_pending_attachment_upload());
        assert!(self.abort_attachment_upload_callback.is_none());
        self.abort_attachment_upload_callback = Some(abort_attachment_upload_callback);
    }

    /// `RecordAttachmentUploadFailed`: the upload failed, so the entity is
    /// committed without the attachment.
    ///
    /// # Panics
    ///
    /// Panics if there is no upload in progress.
    pub fn record_attachment_upload_failed(&mut self) {
        assert!(self.has_pending_attachment_upload());
        assert!(self.abort_attachment_upload_callback.is_some());
        self.abort_attachment_upload_callback = None;
        self.clear_pending_attachment_upload();
    }

    /// `RecordAttachmentUploadResumeUrlReceived`.
    ///
    /// # Panics
    ///
    /// Panics if there is no pending upload.
    pub fn record_attachment_upload_resume_url_received(&mut self, upload_url: &GURL) {
        assert!(self.has_pending_attachment_upload());
        self.metadata
            .record_attachment_upload_resume_url_received(upload_url);
    }

    /// `RecordAttachmentUploadCompleted`: the upload returned `temporary_blob_id`.
    ///
    /// # Panics
    ///
    /// Panics if there is no pending upload.
    pub fn record_attachment_upload_completed(&mut self, temporary_blob_id: &str) {
        assert!(self.has_pending_attachment_upload());
        self.abort_attachment_upload_callback = None;
        let staging_file = self.pending_upload_file_path();
        delete_attachment_file_async(self.deleter.as_ref(), &staging_file);
        self.metadata
            .record_attachment_upload_completed(temporary_blob_id);
        let attachment = self.metadata().attachment_metadata().attachment().clone();
        if let Some(commit_data) = self.commit_data.as_mut() {
            commit_data.attachment_metadata = AttachmentMetadata::from_proto(&attachment);
        }
    }

    /// `ClearPendingAttachmentUpload`: clears the pending upload, aborts the
    /// network upload if there is one, and deletes the staging file.
    pub fn clear_pending_attachment_upload(&mut self) {
        if let Some(commit_data) = self.commit_data.as_mut() {
            commit_data.attachment_metadata = None;
        }
        if !self.has_pending_attachment_upload() {
            assert!(self.abort_attachment_upload_callback.is_none());
            return;
        }
        let staging_file = self.pending_upload_file_path();
        delete_attachment_file_async(self.deleter.as_ref(), &staging_file);
        self.metadata.record_pending_attachment_upload_cleared();
        if let Some(abort) = self.abort_attachment_upload_callback.take() {
            abort();
        }
    }

    /// `PauseAttachmentUpload`: aborts the network upload, but keeps the pending
    /// upload and the staging file, so that the upload can resume later.
    pub fn pause_attachment_upload(&mut self) {
        if let Some(abort) = self.abort_attachment_upload_callback.take() {
            abort();
        }
    }

    /// `GetCommitDataForTesting`. Returns `None` if there is no commit data.
    pub fn get_commit_data_for_testing(&self) -> Option<&EntityData> {
        self.commit_data.as_deref()
    }

    /// The staging file of the pending upload, from the metadata.
    fn pending_upload_file_path(&self) -> PathBuf {
        let file_path = self
            .metadata()
            .attachment_metadata()
            .pending_upload()
            .file_path();
        PathBuf::from(file_path)
    }
}
