// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/processor_entity_metadata.h` and `.cc`.
//!
//! The class keeps the `EntityMetadata` proto of one entity. Its methods
//! change the proto the way the C++ methods do.
//!
//! The SHA-1 of the specifics is computed with the
//! [`ObsoletePrimitives`] that the caller passes in, as everywhere else in
//! this tree. `version_info::GetVersionNumber()` is not ported, so the
//! version is a parameter of [`ProcessorEntityMetadata::record_local_deletion`].
//!
//! The proto stores text, so a value that the C++ keeps as bytes must be
//! valid UTF-8 here. See the `# Panics` notes.

use std::path::Path;

use chromium_base::strings::base64_encode;
use chromium_base::time::Clock;
use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::attachment::Attachment_BlobRefOneof;
use chromium_proto::components::sync::protocol::entity_metadata::{
    EntityMetadata, EntityMetadata_AttachmentMetadata_PendingUpload,
};
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
use chromium_proto::wire::Message;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::deletion_origin::DeletionOrigin;
use components_sync_s1::base::time::time_to_proto_time;
use components_sync_s4::clock::SystemClock;
use components_sync_s5::entity_data::EntityData;
use components_sync_s5::proto_memory_estimations::EstimateMemoryUsage;
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitResponseData, UpdateResponseData, UNCOMMITTED_VERSION,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;
use url_s2::gurl::GURL;

/// `Sha1AsBase64ForEntitySpecificsHash`: the base64 text of the SHA-1 of the
/// serialized specifics.
pub fn sha1_as_base64_for_entity_specifics_hash(
    primitives: &dyn ObsoletePrimitives,
    data: &[u8],
) -> String {
    base64_encode(&Sha1::hash(primitives, data))
}

/// `HashSpecifics`. The specifics must not be empty, as the C++ `DCHECK` says.
fn hash_specifics(primitives: &dyn ObsoletePrimitives, specifics: &EntitySpecifics) -> String {
    let serialized = specifics.encode();
    debug_assert!(!serialized.is_empty());
    sha1_as_base64_for_entity_specifics_hash(primitives, &serialized)
}

/// `IsValidPendingUpload`.
fn is_valid_pending_upload(
    pending_upload: &EntityMetadata_AttachmentMetadata_PendingUpload,
) -> bool {
    !pending_upload.file_path().is_empty()
}

/// The text of a value that the proto stores as a string.
///
/// # Panics
///
/// Panics if `bytes` is not UTF-8. Every value that reaches this function is
/// base64 text, or a client tag hash, which is base64 text too.
fn proto_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => panic!("the proto stores text, and this value is not UTF-8"),
    }
}

/// `base::PersistentHash` (`base/hash/hash.cc`): SuperFastHash. Its values are
/// stored on disk, so they must not change.
pub(crate) fn persistent_hash(data: &[u8]) -> u32 {
    if data.is_empty() {
        return 0;
    }
    // Reads a 16-bit little-endian value from the first two bytes of `b`.
    fn get16(b: &[u8]) -> u32 {
        let lo = u32::from(b.first().copied().unwrap_or(0));
        let hi = u32::from(b.get(1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    let mut hash = data.len() as u32;
    let mut chunks = data.chunks_exact(4);
    for chunk in &mut chunks {
        hash = hash.wrapping_add(get16(chunk));
        let tmp = (get16(chunk.get(2..).unwrap_or(&[])) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }
    // Handle the end of the data.
    let rem = chunks.remainder();
    match rem.len() {
        3 => {
            hash = hash.wrapping_add(get16(rem));
            hash ^= hash << 16;
            let last = rem.get(2).copied().unwrap_or(0) as i8 as i32 as u32;
            hash ^= last << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(rem));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            let first = rem.first().copied().unwrap_or(0) as i8 as i32 as u32;
            hash = hash.wrapping_add(first);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    // Force avalanching of the final 127 bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

/// `ProcessorEntityMetadata`: the metadata of one sync entity, which a
/// processor keeps in memory. The proto is the stored form.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessorEntityMetadata {
    /// `metadata_`.
    metadata: EntityMetadata,
}

impl ProcessorEntityMetadata {
    /// `ProcessorEntityMetadata::IsValid`: checks that `metadata` can be kept.
    pub fn is_valid(metadata: &EntityMetadata) -> bool {
        // Reject corrupted metadata where `pending_upload` is present without a
        // local staging `file_path`.
        if metadata.attachment_metadata().has_pending_upload()
            && !is_valid_pending_upload(metadata.attachment_metadata().pending_upload())
        {
            return false;
        }
        !metadata.client_tag_hash().is_empty()
            && metadata.has_creation_time()
            && metadata.sequence_number() >= metadata.acked_sequence_number()
    }

    /// `ProcessorEntityMetadata::CreateNew`: an entity with default values.
    ///
    /// # Panics
    ///
    /// Panics if the client tag hash is not UTF-8, or if it is empty, as the C++
    /// `CHECK` in the constructor says.
    pub fn create_new(
        client_tag_hash: &ClientTagHash,
        server_id: &str,
        creation_time: Time,
    ) -> Self {
        let metadata = EntityMetadata {
            client_tag_hash: Some(proto_text(client_tag_hash.value())),
            server_id: (!server_id.is_empty()).then(|| server_id.to_owned()),
            sequence_number: Some(0),
            acked_sequence_number: Some(0),
            server_version: Some(UNCOMMITTED_VERSION),
            creation_time: Some(time_to_proto_time(creation_time)),
            ..EntityMetadata::default()
        };
        Self::new(metadata)
    }

    /// `ProcessorEntityMetadata::FromProto`. Returns `None` if the proto is
    /// invalid.
    pub fn from_proto(metadata: EntityMetadata) -> Option<Box<Self>> {
        if !Self::is_valid(&metadata) {
            return None;
        }
        Some(Box::new(Self::new(metadata)))
    }

    /// The constructor. It is private, as in C++.
    ///
    /// # Panics
    ///
    /// Panics if `metadata` is not valid.
    fn new(metadata: EntityMetadata) -> Self {
        assert!(Self::is_valid(&metadata));
        Self { metadata }
    }

    /// `proto()`: the underlying proto metadata.
    pub fn proto(&self) -> &EntityMetadata {
        &self.metadata
    }

    /// `IsDeleted`.
    pub fn is_deleted(&self) -> bool {
        self.metadata.is_deleted()
    }

    /// `IsUnsynced`: there are local changes that the server has not
    /// acknowledged.
    pub fn is_unsynced(&self) -> bool {
        self.metadata.sequence_number() > self.metadata.acked_sequence_number()
    }

    /// `IsUnsyncedLocalCreation`.
    pub fn is_unsynced_local_creation(&self) -> bool {
        self.metadata.server_version() == UNCOMMITTED_VERSION && self.is_unsynced()
    }

    /// `IsVersionAlreadyKnown`: the server version is at least `update_version`.
    pub fn is_version_already_known(&self, update_version: i64) -> bool {
        self.metadata.server_version() >= update_version
    }

    /// `OverrideServerMetadata`.
    pub fn override_server_metadata(&mut self, server_id: &str, server_version: i64) {
        self.metadata.server_id = Some(server_id.to_owned());
        self.metadata.server_version = Some(server_version);
    }

    /// `EstimateMemoryUsage`: the estimate of the dynamically allocated memory.
    pub fn estimate_memory_usage(&self) -> usize {
        EstimateMemoryUsage::estimate_memory_usage(&self.metadata)
    }

    /// `GetClientTagHash`.
    pub fn get_client_tag_hash(&self) -> ClientTagHash {
        ClientTagHash::from_hashed(self.metadata.client_tag_hash().as_bytes().to_vec())
    }

    /// `IncrementSequenceNumber`. An entity that was in sync takes its current
    /// specifics hash as the base hash.
    ///
    /// # Panics
    ///
    /// Panics if the sequence number has no value, or overflows, as the C++
    /// `CHECK` does.
    pub fn increment_sequence_number(&mut self) {
        assert!(self.metadata.has_sequence_number());
        if !self.is_unsynced() {
            // Update the base specifics hash if this entity wasn't already out of
            // sync.
            self.metadata.base_specifics_hash = Some(self.metadata.specifics_hash().to_owned());
        }
        let Some(next) = self.metadata.sequence_number().checked_add(1) else {
            panic!("the sequence number overflows");
        };
        self.metadata.sequence_number = Some(next);
        assert!(self.is_unsynced());
    }

    /// `MatchesData`: the specifics hash, or the deletion status, matches `data`.
    pub fn matches_data(&self, primitives: &dyn ObsoletePrimitives, data: &EntityData) -> bool {
        if self.metadata.is_deleted() || data.is_deleted() {
            // If either of them is deleted, the data matches only if both are
            // deleted.
            return self.metadata.is_deleted() == data.is_deleted();
        }
        // The unique position is in the specifics, so it is not compared apart.
        self.matches_specifics_hash(primitives, &data.specifics)
    }

    /// `MatchesBaseData`: the base specifics hash matches the specifics of
    /// `data`.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the entity is not unsynced.
    pub fn matches_base_data(
        &self,
        primitives: &dyn ObsoletePrimitives,
        data: &EntityData,
    ) -> bool {
        debug_assert!(self.is_unsynced());
        if data.is_deleted() || self.metadata.base_specifics_hash().is_empty() {
            return false;
        }
        hash_specifics(primitives, &data.specifics) == self.metadata.base_specifics_hash()
    }

    /// `MatchesOwnBaseData`: the specifics hash matches the base hash.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the entity is not unsynced, or has no specifics
    /// hash while it is not deleted.
    pub fn matches_own_base_data(&self) -> bool {
        debug_assert!(self.is_unsynced());
        if self.metadata.is_deleted() {
            return false;
        }
        debug_assert!(!self.metadata.specifics_hash().is_empty());
        self.metadata.specifics_hash() == self.metadata.base_specifics_hash()
    }

    /// `MatchesSpecificsHash`: the specifics hash matches `specifics`. The entity
    /// must not be deleted.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the entity is deleted, or if `specifics` is empty.
    pub fn matches_specifics_hash(
        &self,
        primitives: &dyn ObsoletePrimitives,
        specifics: &EntitySpecifics,
    ) -> bool {
        debug_assert!(!self.metadata.is_deleted());
        hash_specifics(primitives, specifics) == self.metadata.specifics_hash()
    }

    /// `MatchesFaviconHash`: the tracked favicon hash matches `favicon_png_bytes`.
    /// The entity must not be deleted.
    pub fn matches_favicon_hash(&self, favicon_png_bytes: &[u8]) -> bool {
        debug_assert!(!self.metadata.is_deleted());
        self.metadata.bookmark_favicon_hash() == persistent_hash(favicon_png_bytes)
    }

    /// `UpdateSpecificsHash`: sets the specifics hash and the favicon hash from
    /// `specifics`, or clears them when `specifics` is empty.
    fn update_specifics_hash(
        &mut self,
        primitives: &dyn ObsoletePrimitives,
        specifics: &EntitySpecifics,
    ) {
        let serialized = specifics.encode();
        if !serialized.is_empty() {
            self.metadata.specifics_hash = Some(sha1_as_base64_for_entity_specifics_hash(
                primitives,
                &serialized,
            ));
            if specifics.has_bookmark() {
                self.metadata.bookmark_favicon_hash =
                    Some(persistent_hash(specifics.bookmark().favicon()));
            }
        } else {
            self.metadata.specifics_hash = None;
            self.metadata.bookmark_favicon_hash = None;
        }
    }

    /// Stores the specifics that are kept for the base of the next change, if
    /// there are any.
    fn set_possibly_trimmed_base_specifics(&mut self, trimmed_specifics: EntitySpecifics) {
        self.metadata.possibly_trimmed_base_specifics = if trimmed_specifics.encode().is_empty() {
            None
        } else {
            Some(trimmed_specifics)
        };
    }

    /// `RecordIgnoredRemoteUpdate`: updates the server ID and the version.
    pub fn record_ignored_remote_update(&mut self, update: &UpdateResponseData) {
        self.metadata.server_id = Some(update.entity.id.clone());
        self.metadata.server_version = Some(update.response_version);
    }

    /// `RecordAcceptedRemoteUpdate`: updates all the metadata fields from
    /// `update`.
    pub fn record_accepted_remote_update(
        &mut self,
        primitives: &dyn ObsoletePrimitives,
        update: &UpdateResponseData,
        trimmed_specifics: EntitySpecifics,
        unique_position: Option<UniquePosition>,
    ) {
        self.record_ignored_remote_update(update);
        self.metadata.is_deleted = Some(update.entity.is_deleted());
        self.metadata.modification_time = Some(time_to_proto_time(update.entity.modification_time));
        if let Some(collaboration) = &update.entity.collaboration_metadata {
            let proto = self
                .metadata
                .collaboration
                .get_or_insert_with(Default::default);
            proto.collaboration_id = Some(collaboration.collaboration_id().value().to_owned());
            if !collaboration.created_by().empty() {
                proto
                    .creation_attribution
                    .get_or_insert_with(Default::default)
                    .obfuscated_gaia_id = Some(collaboration.created_by().as_str().to_owned());
            }
            if !collaboration.last_updated_by().empty() {
                proto
                    .last_update_attribution
                    .get_or_insert_with(Default::default)
                    .obfuscated_gaia_id = Some(collaboration.last_updated_by().as_str().to_owned());
            }
        }
        self.update_specifics_hash(primitives, &update.entity.specifics);
        self.set_possibly_trimmed_base_specifics(trimmed_specifics);
        self.metadata.unique_position = unique_position;
    }

    /// `RecordForcedRemoteUpdate`: the server won a conflict. All pending commits
    /// are acknowledged, and the update is accepted.
    ///
    /// # Panics
    ///
    /// Panics if an attachment upload is pending.
    pub fn record_forced_remote_update(
        &mut self,
        primitives: &dyn ObsoletePrimitives,
        update: &UpdateResponseData,
        trimmed_specifics: EntitySpecifics,
        unique_position: Option<UniquePosition>,
    ) {
        assert!(!self.has_pending_attachment_upload());
        self.metadata.acked_sequence_number = Some(self.metadata.sequence_number());
        self.metadata.attachment_metadata = None;
        self.record_accepted_remote_update(primitives, update, trimmed_specifics, unique_position);
    }

    /// `RecordCommitResponse`.
    ///
    /// # Panics
    ///
    /// Panics if the entity is not unsynced and an upload is pending, or if the
    /// commit response carries an empty attachment ID, as the C++ `CHECK`s say.
    /// Also panics if the specifics hash of the response is not UTF-8, which
    /// cannot happen for a hash that this client computed.
    pub fn record_commit_response(&mut self, data: &CommitResponseData) {
        self.metadata.server_id = Some(data.id.clone());
        self.metadata.acked_sequence_number = Some(data.sequence_number);
        self.metadata.server_version = Some(data.response_version);
        if !self.is_unsynced() {
            assert!(!self.has_pending_attachment_upload());
            self.metadata.base_specifics_hash = None;
            if let Some(attachment_metadata) = self.metadata.attachment_metadata.as_mut() {
                // Open item crbug.com/568634932: also handle `data.attachment_id` while
                // `IsUnsynced()` is true, as the C++ does.
                let attachment = attachment_metadata
                    .attachment
                    .get_or_insert_with(Default::default);
                match &data.attachment_id {
                    Some(attachment_id) => {
                        assert!(!attachment_id.value().is_empty());
                        attachment.blob_ref = Some(Attachment_BlobRefOneof::AttachmentId(
                            attachment_id.value().to_owned(),
                        ));
                    }
                    None => {
                        // `clear_temporary_blob_id()`: only a temporary blob ID is
                        // cleared, as the field is a oneof in the C++ proto.
                        if matches!(
                            attachment.blob_ref,
                            Some(Attachment_BlobRefOneof::TemporaryBlobId(_))
                        ) {
                            attachment.blob_ref = None;
                        }
                    }
                }
            }
        } else {
            self.metadata.base_specifics_hash = Some(proto_text(&data.specifics_hash));
        }
    }

    /// `RecordLocalUpdate`: applies a local change based on `data`.
    ///
    /// # Panics
    ///
    /// Panics if the collaboration ID of `data` differs from the stored one,
    /// since it must never change, as the C++ `CHECK_EQ` says.
    pub fn record_local_update(
        &mut self,
        primitives: &dyn ObsoletePrimitives,
        data: &EntityData,
        trimmed_specifics: EntitySpecifics,
        unique_position: Option<UniquePosition>,
    ) {
        let modification_time = if data.modification_time.is_null() {
            SystemClock.now()
        } else {
            data.modification_time
        };

        self.increment_sequence_number();
        self.update_specifics_hash(primitives, &data.specifics);
        self.metadata.modification_time = Some(time_to_proto_time(modification_time));
        self.metadata.is_deleted = Some(false);
        self.metadata.unique_position = unique_position;
        self.set_possibly_trimmed_base_specifics(trimmed_specifics);

        if !data.creation_time.is_null() {
            self.metadata.creation_time = Some(time_to_proto_time(data.creation_time));
        }

        // Collaboration metadata is updated only on creation (i.e. for the first
        // time). Only `last_updated` field can be changed on local updates.
        if let Some(collaboration) = &data.collaboration_metadata {
            if self.metadata.collaboration.is_none() {
                let proto = self
                    .metadata
                    .collaboration
                    .get_or_insert_with(Default::default);
                proto.collaboration_id = Some(collaboration.collaboration_id().value().to_owned());
                proto
                    .creation_attribution
                    .get_or_insert_with(Default::default)
                    .obfuscated_gaia_id = Some(collaboration.created_by().as_str().to_owned());
            }
            self.metadata
                .collaboration
                .get_or_insert_with(Default::default)
                .last_update_attribution
                .get_or_insert_with(Default::default)
                .obfuscated_gaia_id = Some(collaboration.last_updated_by().as_str().to_owned());

            // Collaboration ID must never change.
            assert_eq!(
                self.metadata.collaboration().collaboration_id(),
                collaboration.collaboration_id().value()
            );
        }
    }

    /// `RecordLocalDeletion`. `chromium_version` is the value of
    /// `version_info::GetVersionNumber()`.
    ///
    /// # Panics
    ///
    /// Panics if an attachment upload is pending, as the C++ `CHECK` says.
    pub fn record_local_deletion(&mut self, origin: &DeletionOrigin, chromium_version: &str) {
        self.increment_sequence_number();
        self.metadata.modification_time = Some(time_to_proto_time(SystemClock.now()));
        self.metadata.is_deleted = Some(true);
        self.metadata.specifics_hash = None;
        self.metadata.bookmark_favicon_hash = None;
        self.metadata.possibly_trimmed_base_specifics = None;
        self.metadata.unique_position = None;
        assert!(!self.has_pending_attachment_upload());
        self.metadata.attachment_metadata = None;

        if origin.is_specified() {
            self.metadata.deletion_origin = Some(origin.to_proto(chromium_version));
        }

        self.metadata.deleted_by_version = Some(chromium_version.to_owned());
    }

    /// `HasPendingAttachmentUpload`: an upload is queued or in progress, and has
    /// not yet produced a temporary blob ID.
    pub fn has_pending_attachment_upload(&self) -> bool {
        self.metadata.attachment_metadata().has_pending_upload()
    }

    /// `RecordAttachmentUploadQueued`: an upload of `file_path` is queued for this
    /// entity. It clears any previous attachment and upload URL. The entity must
    /// already be unsynced.
    ///
    /// # Panics
    ///
    /// Panics if the entity is deleted or not unsynced, if `file_path` is empty,
    /// or if `file_path` is not UTF-8, which the proto cannot store.
    pub fn record_attachment_upload_queued(&mut self, file_path: &Path) {
        assert!(!self.is_deleted());
        assert!(self.is_unsynced());
        assert!(!file_path.as_os_str().is_empty());
        let Some(text) = file_path.to_str() else {
            panic!("the proto stores text, and this path is not UTF-8");
        };
        let attachment_metadata = self
            .metadata
            .attachment_metadata
            .get_or_insert_with(Default::default);
        attachment_metadata.attachment = None;
        let pending_upload = attachment_metadata
            .pending_upload
            .get_or_insert_with(Default::default);
        pending_upload.upload_url = None;
        pending_upload.file_path = Some(text.to_owned());
    }

    /// `RecordAttachmentUploadResumeUrlReceived`: the handshake returned the
    /// resumable session `upload_url`.
    ///
    /// # Panics
    ///
    /// Panics if the entity is deleted, if no upload is pending, or if the URL is
    /// not valid.
    pub fn record_attachment_upload_resume_url_received(&mut self, upload_url: &GURL) {
        assert!(!self.is_deleted());
        assert!(self.has_pending_attachment_upload());
        assert!(upload_url.is_valid());
        let pending_upload = self
            .metadata
            .attachment_metadata
            .get_or_insert_with(Default::default)
            .pending_upload
            .get_or_insert_with(Default::default);
        pending_upload.upload_url = Some(proto_text(upload_url.spec()));
    }

    /// `RecordAttachmentUploadCompleted`: the upload returned `temporary_blob_id`,
    /// and the pending upload is cleared.
    ///
    /// # Panics
    ///
    /// Panics if the entity is deleted, if no upload is pending, or if
    /// `temporary_blob_id` is empty.
    pub fn record_attachment_upload_completed(&mut self, temporary_blob_id: &str) {
        assert!(!self.is_deleted());
        assert!(self.has_pending_attachment_upload());
        assert!(!temporary_blob_id.is_empty());
        let attachment_metadata = self
            .metadata
            .attachment_metadata
            .get_or_insert_with(Default::default);
        attachment_metadata.pending_upload = None;
        attachment_metadata
            .attachment
            .get_or_insert_with(Default::default)
            .blob_ref = Some(Attachment_BlobRefOneof::TemporaryBlobId(
            temporary_blob_id.to_owned(),
        ));
    }

    /// `RecordPendingAttachmentUploadCleared`: clears the pending upload, and the
    /// attachment metadata when nothing else is left in it.
    pub fn record_pending_attachment_upload_cleared(&mut self) {
        if !self.has_pending_attachment_upload() {
            return;
        }
        if let Some(attachment_metadata) = self.metadata.attachment_metadata.as_mut() {
            attachment_metadata.pending_upload = None;
        }
        if !self.metadata.attachment_metadata().has_attachment() {
            self.metadata.attachment_metadata = None;
        }
    }
}
