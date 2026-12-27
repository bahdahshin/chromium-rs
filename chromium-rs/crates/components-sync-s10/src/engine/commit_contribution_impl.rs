// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/commit_contribution_impl.h` and `.cc`.
//!
//! The C++ records histograms through the global UMA functions. Here the
//! [`Histograms`] to record into is given to the contribution when it is made.
//! The entity ids that are generated for new entities are random version 4
//! UUIDs from [`SystemRandom`], which is not a cryptographic generator.

use chromium_base::metrics::Histograms;
use chromium_base::token::{Random, SystemRandom};
use chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeContext;
use chromium_proto::components::sync::protocol::sync::{
    ClientToServerMessage, ClientToServerResponse, CommitResponse_EntryResponse,
    CommitResponse_ResponseType,
};
use chromium_proto::components::sync::protocol::sync_entity::{
    SyncEntity, SyncEntity_CollaborationMetadata,
};
use chromium_proto::wire::Message;
use components_sync_base_2::{add_default_field_value, commit_only_types, DataType};
use components_sync_s1::base::data_type_histogram::sync_record_data_type_entity_size_histogram;
use components_sync_s1::base::passphrase_enums::{is_explicit_passphrase, PassphraseType};
use components_sync_s1::base::time::time_to_proto_time;
use components_sync_s2::engine::sync_protocol_error::SyncProtocolErrorType;
use components_sync_s2::engine::syncer_error::SyncerError;
use components_sync_s3::engine::cycle::entity_change_metric_recording::{
    record_entity_change_metrics, DataTypeEntityChange,
};
use components_sync_s4::base::attachment_id::AttachmentId;
use components_sync_s4::engine::cycle::status_controller::StatusController;
use components_sync_s5::entity_data::EntityData;
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitRequestData, CommitRequestDataList, CommitResponseData, CommitResponseDataList,
    FailedCommitResponseData, FailedCommitResponseDataList, SyncCommitError, UNCOMMITTED_VERSION,
};

use super::commit_contribution::CommitContribution;

/// The callback that gets the successful and the failed responses. C++
/// `OnceCallback<void(const CommitResponseDataList&, const FailedCommitResponseDataList&)>`.
pub type OnCommitResponseCallback =
    Box<dyn FnOnce(&CommitResponseDataList, &FailedCommitResponseDataList)>;

/// The callback that gets the error of a commit that failed as a whole.
pub type OnFullCommitFailureCallback = Box<dyn FnOnce(SyncCommitError)>;

/// `BuildCommitResponseData`.
fn build_commit_response_data(
    commit_request: &CommitRequestData,
    entry_response: &CommitResponse_EntryResponse,
) -> CommitResponseData {
    let attachment_id = entry_response.attachment_id();
    CommitResponseData {
        id: entry_response.id_string().to_owned(),
        response_version: entry_response.version(),
        client_tag_hash: entity_of(commit_request).client_tag_hash.clone(),
        sequence_number: commit_request.sequence_number,
        specifics_hash: commit_request.specifics_hash.clone(),
        attachment_id: if attachment_id.is_empty() {
            None
        } else {
            Some(AttachmentId::new(attachment_id.to_owned()))
        },
    }
}

/// `BuildFailedCommitResponseData`.
fn build_failed_commit_response_data(
    commit_request: &CommitRequestData,
    entry_response: &CommitResponse_EntryResponse,
) -> FailedCommitResponseData {
    FailedCommitResponseData {
        client_tag_hash: entity_of(commit_request).client_tag_hash.clone(),
        response_type: entry_response.response_type(),
        datatype_specific_error: entry_response.datatype_specific_error().clone(),
    }
}

/// The entity of a commit request. Every request made by the engine has one.
///
/// # Panics
///
/// Panics if the request has no entity.
fn entity_of(commit_request: &CommitRequestData) -> &EntityData {
    match commit_request.entity.as_deref() {
        Some(entity) => entity,
        None => panic!("a commit request has no entity"),
    }
}

/// `CommitContributionImpl`.
pub struct CommitContributionImpl {
    /// `type_`.
    data_type: DataType,
    /// `on_commit_response_callback_`. Taken when it runs or is reset.
    on_commit_response_callback: Option<OnCommitResponseCallback>,
    /// `on_full_commit_failure_callback_`. Taken when it runs or is reset.
    on_full_commit_failure_callback: Option<OnFullCommitFailureCallback>,
    /// `passphrase_type_`.
    passphrase_type: PassphraseType,
    /// `context_`: the type-global context information.
    context: DataTypeContext,
    /// `commit_requests_`: the entities to be committed.
    commit_requests: CommitRequestDataList,
    /// `has_more_local_changes_`.
    has_more_local_changes: bool,
    /// `entries_start_index_`: the index in the commit message where this
    /// contribution's entities are added.
    entries_start_index: usize,
    /// Where the histogram samples are recorded.
    histograms: Histograms,
}

impl CommitContributionImpl {
    /// `CommitContributionImpl(...)`.
    ///
    /// Only one of the two callbacks is called. Like the C++, it is possible
    /// that neither is called, when the get-updates request fails.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        data_type: DataType,
        context: DataTypeContext,
        commit_requests: CommitRequestDataList,
        on_commit_response_callback: OnCommitResponseCallback,
        on_full_commit_failure_callback: OnFullCommitFailureCallback,
        passphrase_type: PassphraseType,
        has_more_local_changes: bool,
        histograms: Histograms,
    ) -> Self {
        Self {
            data_type,
            on_commit_response_callback: Some(on_commit_response_callback),
            on_full_commit_failure_callback: Some(on_full_commit_failure_callback),
            passphrase_type,
            context,
            commit_requests,
            has_more_local_changes,
            entries_start_index: 0,
            histograms,
        }
    }

    /// `PopulateCommitProto`: copies the data to be committed from the request
    /// into the `SyncEntity` proto. Public for testing in C++.
    ///
    /// # Panics
    ///
    /// Panics where the C++ `CHECK`s: a bookmark that has no valid unique
    /// position, and a client tag hash that is not UTF-8 (it is base64 text, and
    /// the protocol field is a string).
    pub fn populate_commit_proto(
        data_type: DataType,
        commit_entity: &CommitRequestData,
        commit_proto: &mut SyncEntity,
    ) {
        let entity_data = entity_of(commit_entity);

        commit_proto.id_string = Some(entity_data.id.clone());

        if data_type == DataType::Nigori {
            // Client tags are irrelevant for NIGORI since it uses the root node.
            // For historical reasons (although it's unclear if this continues to
            // be needed), the root node is considered a folder.
            commit_proto.folder = Some(true);
        } else if data_type != DataType::Bookmarks
            || !entity_data.client_tag_hash.value().is_empty()
        {
            // The client tag is mandatory for all datatypes except bookmarks, and
            // for bookmarks it depends on the version of the browser that was used
            // to originally create the bookmark.
            let tag = match String::from_utf8(entity_data.client_tag_hash.value().to_vec()) {
                Ok(tag) => tag,
                Err(_) => panic!("a client tag hash is not text"),
            };
            commit_proto.client_tag_hash = Some(tag);
        }

        commit_proto.version = Some(commit_entity.base_version);
        commit_proto.deleted = Some(entity_data.is_deleted());
        commit_proto.name = Some(entity_data.name.clone());
        commit_proto.mtime = Some(time_to_proto_time(entity_data.modification_time));
        if let Some(collaboration_metadata) = &entity_data.collaboration_metadata {
            // Only the collaboration ID is needed for the commit. Other fields are
            // populated by the server.
            commit_proto.collaboration = Some(SyncEntity_CollaborationMetadata {
                collaboration_id: Some(
                    collaboration_metadata.collaboration_id().value().to_owned(),
                ),
                ..SyncEntity_CollaborationMetadata::default()
            });
        }

        if entity_data.is_deleted() {
            if let Some(deletion_origin) = &entity_data.deletion_origin {
                commit_proto.deletion_origin = Some(deletion_origin.clone());
            }
        } else {
            // Handle bookmarks separately.
            if data_type == DataType::Bookmarks {
                // Populate SyncEntity.folder for backward-compatibility.
                commit_proto.folder = Some(commit_entity.deprecated_bookmark_folder);
                assert!(
                    commit_entity.deprecated_bookmark_unique_position.is_valid(),
                    "a bookmark has no valid unique position"
                );
                commit_proto.unique_position =
                    Some(commit_entity.deprecated_bookmark_unique_position.to_proto());

                // parent_id field is set only for legacy clients only, before M99.
                if !entity_data.legacy_parent_id.is_empty() {
                    commit_proto.parent_id_string = Some(entity_data.legacy_parent_id.clone());
                }
            }
            commit_proto.ctime = Some(time_to_proto_time(entity_data.creation_time));
            commit_proto.specifics = Some(entity_data.specifics.clone());
            if let Some(attachment_metadata) = &entity_data.attachment_metadata {
                commit_proto.attachment = Some(attachment_metadata.to_proto());
            }
        }
    }

    /// `AdjustCommitProto`.
    fn adjust_commit_proto(&self, commit_proto: &mut SyncEntity) {
        if commit_proto.version() == UNCOMMITTED_VERSION {
            commit_proto.version = Some(0);
            // Initial commits need our help to generate a client ID if they don't
            // have any. Bookmarks create their own IDs on the frontend side to be
            // able to match them after commits. For other data types we generate
            // one here. And since bookmarks don't have client tags, their server id
            // should be stable across restarts in case of recommitting an item, it
            // doesn't result in creating a duplicate.
            if commit_proto.id_string().is_empty() {
                commit_proto.id_string = Some(generate_random_v4_uuid());
            }
        }

        // See crbug.com/915133: Certain versions of Chrome (e.g. M71) handle
        // corrupt SESSIONS data poorly. Let's guard against future versions from
        // committing problematic data that could cause crashes on other syncing
        // devices.
        let specifics = commit_proto.specifics.get_or_insert_with(Default::default);
        if specifics.session().has_tab() {
            assert!(
                specifics.session().tab_node_id() >= 0,
                "a session tab has a negative node id"
            );
        }

        // Always include enough specifics to identify the type. Do this even in
        // deletion requests, where the specifics are otherwise invalid.
        add_default_field_value(self.data_type, specifics);
    }

    /// `ValidateCommitResponse`: every entry of this contribution must have a
    /// response type. A response with fewer entries than the commit is invalid.
    fn validate_commit_response(&self, response: &ClientToServerResponse) -> bool {
        let entries = &response.commit().entryresponse;
        (0..self.commit_requests.len()).all(|i| {
            entries
                .get(self.entries_start_index.saturating_add(i))
                .is_some_and(|entry| entry.has_response_type())
        })
    }
}

impl CommitContribution for CommitContributionImpl {
    fn add_to_commit_message(&mut self, msg: &mut ClientToServerMessage) {
        let commit_message = msg.commit.get_or_insert_with(Default::default);
        self.entries_start_index = commit_message.entries.len();

        for commit_request in &self.commit_requests {
            let entity = entity_of(commit_request);
            // Commit-only data types must never be encrypted or deleted.
            if commit_only_types().has(self.data_type) {
                assert!(
                    !entity.specifics.has_encrypted(),
                    "a commit-only type is encrypted"
                );
                assert!(!entity.is_deleted(), "a commit-only type is deleted");
            }

            let mut sync_entity = SyncEntity::default();
            Self::populate_commit_proto(self.data_type, commit_request, &mut sync_entity);
            self.adjust_commit_proto(&mut sync_entity);

            // Purposefully crash if we have client only data, as this could result
            // in sending password in plain text.
            let specifics = sync_entity.specifics();
            assert!(
                !specifics.password().has_client_only_encrypted_data(),
                "client-only password data would be sent"
            );
            assert!(
                !specifics
                    .outgoing_password_sharing_invitation()
                    .has_client_only_unencrypted_data(),
                "client-only outgoing invitation data would be sent"
            );
            assert!(
                !specifics
                    .incoming_password_sharing_invitation()
                    .has_client_only_unencrypted_data(),
                "client-only incoming invitation data would be sent"
            );
            assert!(
                !specifics.send_tab_to_self().has_page_context(),
                "a page context would be sent"
            );

            // Purposefully crash since no metadata should be uploaded if a custom
            // passphrase is set.
            assert!(
                !is_explicit_passphrase(self.passphrase_type)
                    || !specifics.password().has_unencrypted_metadata(),
                "metadata would be uploaded with a custom passphrase"
            );

            // Record the size of the sync entity being committed.
            sync_record_data_type_entity_size_histogram(
                &self.histograms,
                self.data_type,
                entity.is_deleted(),
                specifics.encode().len(),
                sync_entity.encode().len(),
            );

            if entity.is_deleted() {
                record_entity_change_metrics(
                    &self.histograms,
                    self.data_type,
                    DataTypeEntityChange::LocalDeletion,
                );
            } else if commit_request.base_version <= 0 {
                record_entity_change_metrics(
                    &self.histograms,
                    self.data_type,
                    DataTypeEntityChange::LocalCreation,
                );
            } else {
                record_entity_change_metrics(
                    &self.histograms,
                    self.data_type,
                    DataTypeEntityChange::LocalUpdate,
                );
            }

            commit_message.entries.push(sync_entity);
        }

        if !self.context.context().is_empty() {
            commit_message.client_contexts.push(self.context.clone());
        }
    }

    fn process_commit_response(
        &mut self,
        response: &ClientToServerResponse,
        status: &mut StatusController,
    ) -> SyncerError {
        if !self.validate_commit_response(response) {
            self.process_commit_failure(SyncCommitError::BadServerResponse);
            return SyncerError::protocol_violation_error();
        }

        let mut success_response_list = CommitResponseDataList::new();
        let mut error_response_list = FailedCommitResponseDataList::new();
        let mut has_invalid_messages = false;
        let mut has_conflicting_commits = false;
        let mut has_transient_error_commits = false;

        for (i, commit_request) in self.commit_requests.iter().enumerate() {
            // Fill `success_response_list` or `error_response_list`. Validation
            // above made sure that the entry is there.
            let Some(entry_response) = response
                .commit()
                .entryresponse
                .get(self.entries_start_index.saturating_add(i))
            else {
                return SyncerError::protocol_violation_error();
            };
            if entry_response.response_type() == CommitResponse_ResponseType::SUCCESS {
                success_response_list
                    .push(build_commit_response_data(commit_request, entry_response));
            } else {
                error_response_list.push(build_failed_commit_response_data(
                    commit_request,
                    entry_response,
                ));
            }

            // Update `status` and mark the presence of specific errors (for
            // example conflicting commits).
            match entry_response.response_type() {
                CommitResponse_ResponseType::SUCCESS => {
                    status.increment_num_successful_commits();
                    if self.data_type == DataType::Bookmarks {
                        status.increment_num_successful_bookmark_commits();
                    }
                }
                CommitResponse_ResponseType::INVALID_MESSAGE => {
                    has_invalid_messages = true;
                }
                CommitResponse_ResponseType::CONFLICT => {
                    status.increment_num_server_conflicts();
                    has_conflicting_commits = true;
                }
                CommitResponse_ResponseType::OVER_QUOTA
                | CommitResponse_ResponseType::TRANSIENT_ERROR => {
                    has_transient_error_commits = true;
                }
                _ => {}
            }
        }

        // Send whatever successful and failed responses we did get back to our
        // parent. It's the scheduler's job to handle the failures, but the parent
        // may react to them as well.
        let Some(on_commit_response) = self.on_commit_response_callback.take() else {
            panic!("the commit response callback has already run");
        };
        on_commit_response(&success_response_list, &error_response_list);

        // Commit was successfully processed. Both callbacks must not be called.
        self.on_full_commit_failure_callback = None;

        // Let the scheduler know about the failures.
        if has_invalid_messages {
            return SyncerError::protocol_error(SyncProtocolErrorType::InvalidMessage);
        }
        if has_transient_error_commits {
            return SyncerError::protocol_error(SyncProtocolErrorType::TransientError);
        }
        if has_conflicting_commits {
            return SyncerError::protocol_error(SyncProtocolErrorType::Conflict);
        }
        SyncerError::success()
    }

    fn process_commit_failure(&mut self, commit_error: SyncCommitError) {
        let Some(on_full_commit_failure) = self.on_full_commit_failure_callback.take() else {
            panic!("the full commit failure callback has already run");
        };
        on_full_commit_failure(commit_error);
        self.on_commit_response_callback = None;
    }

    fn get_num_entries(&self) -> usize {
        self.commit_requests.len()
    }

    fn get_post_encryption_specifics_byte_size(&self) -> usize {
        self.commit_requests
            .iter()
            .fold(0usize, |total, commit_request| {
                total.saturating_add(entity_of(commit_request).specifics.encode().len())
            })
    }

    fn has_more_local_changes(&self) -> bool {
        self.has_more_local_changes
    }
}

/// A random version 4 UUID in lowercase text form, as `base::Uuid::
/// GenerateRandomV4().AsLowercaseString()` gives it.
fn generate_random_v4_uuid() -> String {
    let random = SystemRandom;
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_be_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_be_bytes());
    // Version 4, and the RFC 4122 variant.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    let mut text = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::time::{Time, TimeDelta};
    use chromium_proto::components::sync::protocol::attachment::{
        Attachment, Attachment_BlobRefOneof,
    };
    use chromium_proto::components::sync::protocol::bookmark_specifics::{
        BookmarkSpecifics, BookmarkSpecifics_Type,
    };
    use chromium_proto::components::sync::protocol::entity_specifics::{
        EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
    };
    use chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics;
    use chromium_proto::components::sync::protocol::sharing_message_specifics::{
        SharingMessageCommitError, SharingMessageCommitError_ErrorCode, SharingMessageSpecifics,
    };
    use chromium_proto::components::sync::protocol::sync::{
        ClientToServerResponse, CommitResponse_EntryResponse_DatatypeSpecificError,
        CommitResponse_ResponseType,
    };
    use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
    use components_password_manager_s3::collaboration_metadata::CollaborationMetadata;
    use components_sync_base_2::DataType;
    use components_sync_s1::base::client_tag_hash::ClientTagHash;
    use components_sync_s1::base::passphrase_enums::PassphraseType;
    use components_sync_s2::engine::syncer_error::{SyncerError, SyncerErrorType};
    use components_sync_s4::base::attachment_id::AttachmentId;
    use components_sync_s4::base::collaboration_id::CollaborationId;
    use components_sync_s4::engine::cycle::status_controller::StatusController;
    use components_sync_s5::attachment_metadata::AttachmentMetadata;
    use components_sync_s5::entity_data::EntityData;
    use components_sync_s7::base::unique_position::UniquePosition;
    use components_sync_s7::engine::commit_and_get_updates_types::UNCOMMITTED_VERSION;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use third_party_api::Decompressor;

    use super::*;

    /// The commit response callback, recording what it got.
    type ResponseRecord = Rc<RefCell<Vec<(CommitResponseDataList, FailedCommitResponseDataList)>>>;
    /// The full commit failure callback, recording what it got.
    type FailureRecord = Rc<RefCell<Vec<SyncCommitError>>>;

    fn response_recorder() -> (ResponseRecord, OnCommitResponseCallback) {
        let record: ResponseRecord = Rc::new(RefCell::new(Vec::new()));
        let sink = record.clone();
        let callback: OnCommitResponseCallback = Box::new(move |committed, failed| {
            sink.borrow_mut().push((committed.clone(), failed.clone()));
        });
        (record, callback)
    }

    fn failure_recorder() -> (FailureRecord, OnFullCommitFailureCallback) {
        let record: FailureRecord = Rc::new(RefCell::new(Vec::new()));
        let sink = record.clone();
        let callback: OnFullCommitFailureCallback = Box::new(move |error| {
            sink.borrow_mut().push(error);
        });
        (record, callback)
    }

    fn no_failure_callback() -> OnFullCommitFailureCallback {
        Box::new(|_error| {})
    }

    fn no_response_callback() -> OnCommitResponseCallback {
        Box::new(|_committed, _failed| {})
    }

    fn histograms() -> Histograms {
        Histograms::default()
    }

    fn tag() -> ClientTagHash {
        ClientTagHash::from_hashed(b"tag".to_vec())
    }

    fn preference_specifics(tag: &ClientTagHash, value: &str) -> EntitySpecifics {
        EntitySpecifics {
            specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Preference(
                PreferenceSpecifics {
                    name: Some(String::from_utf8_lossy(tag.value()).into_owned()),
                    value: Some(value.to_owned()),
                    ..PreferenceSpecifics::default()
                },
            )),
            ..EntitySpecifics::default()
        }
    }

    fn bookmark_specifics(url: &str, title: &str) -> EntitySpecifics {
        let unique_position =
            UniquePosition::from_int64(10, &UniquePosition::random_suffix()).to_proto();
        let bookmark = if url.is_empty() {
            BookmarkSpecifics {
                legacy_canonicalized_title: Some(title.to_owned()),
                r#type: Some(BookmarkSpecifics_Type::FOLDER),
                unique_position: Some(unique_position),
                ..BookmarkSpecifics::default()
            }
        } else {
            BookmarkSpecifics {
                legacy_canonicalized_title: Some(title.to_owned()),
                r#type: Some(BookmarkSpecifics_Type::URL),
                url: Some(url.to_owned()),
                unique_position: Some(unique_position),
                ..BookmarkSpecifics::default()
            }
        };
        EntitySpecifics {
            specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Bookmark(bookmark)),
            ..EntitySpecifics::default()
        }
    }

    fn create_commit_request_data(
        data: Box<EntityData>,
        base_version: i64,
    ) -> Box<CommitRequestData> {
        Box::new(CommitRequestData {
            sequence_number: 2,
            base_version,
            entity: Some(data),
            ..CommitRequestData::default()
        })
    }

    fn create_default_preference_entity_data() -> Box<EntityData> {
        let now = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        Box::new(EntityData {
            client_tag_hash: tag(),
            specifics: preference_specifics(&tag(), "value"),
            creation_time: now,
            modification_time: now,
            name: "Name:".to_owned(),
            ..EntityData::default()
        })
    }

    fn create_default_nigori_entity_data() -> Box<EntityData> {
        let now = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        Box::new(EntityData {
            client_tag_hash: tag(),
            specifics: EntitySpecifics {
                specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Nigori(
                    Default::default(),
                )),
                ..EntitySpecifics::default()
            },
            creation_time: now,
            modification_time: now,
            name: "Encryption Keys".to_owned(),
            ..EntityData::default()
        })
    }

    fn create_preference_commit_request(tag: &str, base_version: i64) -> Box<CommitRequestData> {
        let client_tag_hash = ClientTagHash::from_hashed(tag.as_bytes().to_vec());
        let now = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        create_commit_request_data(
            Box::new(EntityData {
                specifics: preference_specifics(&client_tag_hash, "value"),
                client_tag_hash,
                creation_time: now,
                modification_time: now,
                name: "Name:".to_owned(),
                ..EntityData::default()
            }),
            base_version,
        )
    }

    fn entry_response(
        id: &str,
        response_type: Option<CommitResponse_ResponseType>,
        version: Option<i64>,
    ) -> chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse {
        chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse {
            response_type,
            id_string: Some(id.to_owned()),
            version,
            ..Default::default()
        }
    }

    /// Makes a contribution and adds its entries to an outgoing commit message.
    fn prepared_contribution(
        data_type: DataType,
        requests: CommitRequestDataList,
        on_response: OnCommitResponseCallback,
        on_failure: OnFullCommitFailureCallback,
    ) -> CommitContributionImpl {
        let mut contribution = CommitContributionImpl::new(
            data_type,
            DataTypeContext::default(),
            requests,
            on_response,
            on_failure,
            PassphraseType::KeystorePassphrase,
            false,
            histograms(),
        );
        let mut msg = ClientToServerMessage::default();
        contribution.add_to_commit_message(&mut msg);
        contribution
    }

    fn request_with_version(data: EntityData, base_version: i64) -> CommitRequestData {
        CommitRequestData {
            sequence_number: 2,
            base_version,
            entity: Some(Box::new(data)),
            ..CommitRequestData::default()
        }
    }

    /// The creation time of the test entities, one day after the Unix epoch, in
    /// the milliseconds of the proto fields `ctime`.
    const CREATION_PROTO_TIME_MS: i64 = 86_400_000;
    /// The modification time of the test entities, one second after the creation
    /// time, in the milliseconds of the proto field `mtime`.
    const MODIFICATION_PROTO_TIME_MS: i64 = 86_401_000;

    #[test]
    fn populate_commit_proto_default() {
        let base_version = 7;
        let creation_time = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let modification_time = creation_time + TimeDelta::from_secs(1);

        let mut data = create_default_preference_entity_data();
        data.creation_time = creation_time;
        data.modification_time = modification_time;
        let request = request_with_version(*data, base_version);

        let mut entity = SyncEntity::default();
        CommitContributionImpl::populate_commit_proto(DataType::Preferences, &request, &mut entity);

        // Exhaustively verify the populated SyncEntity.
        assert!(entity.id_string().is_empty());
        assert_eq!(7, entity.version());
        assert_eq!(MODIFICATION_PROTO_TIME_MS, entity.mtime());
        assert_eq!(CREATION_PROTO_TIME_MS, entity.ctime());
        assert!(!entity.name().is_empty());
        assert!(!entity.client_tag_hash().is_empty());
        assert_eq!(
            String::from_utf8_lossy(tag().value()),
            entity.specifics().preference().name()
        );
        assert!(!entity.deleted());
        assert_eq!("value", entity.specifics().preference().value());
        assert!(entity.parent_id_string().is_empty());
        assert!(!entity.unique_position().has_custom_compressed_v1());
    }

    #[test]
    fn populate_commit_proto_tombstone() {
        let base_version = 7;
        let creation_time = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let modification_time = creation_time + TimeDelta::from_secs(1);

        let mut data = create_default_preference_entity_data();
        data.creation_time = creation_time;
        data.modification_time = modification_time;
        data.specifics = EntitySpecifics::default();
        // Empty specifics means this is a deletion aka tombstone.
        assert!(data.is_deleted());
        let request = request_with_version(*data, base_version);

        let mut entity = SyncEntity::default();
        CommitContributionImpl::populate_commit_proto(DataType::Preferences, &request, &mut entity);

        // It's a deletion.
        assert!(entity.deleted());
        // Some "standard" fields are the same as for non-tombstone commits.
        assert!(entity.id_string().is_empty());
        assert_eq!(7, entity.version());
        assert!(!entity.client_tag_hash().is_empty());
        assert!(entity.parent_id_string().is_empty());
        assert!(!entity.unique_position().has_custom_compressed_v1());
        // The specifics field stays empty here: `adjust_commit_proto` is what
        // sets it, and this test does not run that code.
        assert_eq!(0, entity.specifics().encode().len());
        // For deletions, mtime is set, but ctime is not.
        assert_eq!(MODIFICATION_PROTO_TIME_MS, entity.mtime());
        assert!(entity.ctime.is_none());
        // The name is still passed on.
        assert!(!entity.name().is_empty());
    }

    #[test]
    fn populate_commit_proto_bookmark() {
        let base_version = 7;
        let creation_time = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let modification_time = creation_time + TimeDelta::from_secs(1);

        let specifics = bookmark_specifics("url", "title");
        let unique_position = bookmark_unique_position(&specifics);
        let request = CommitRequestData {
            sequence_number: 2,
            base_version,
            deprecated_bookmark_folder: false,
            deprecated_bookmark_unique_position: unique_position,
            entity: Some(Box::new(EntityData {
                id: "bookmark".to_owned(),
                specifics,
                creation_time,
                modification_time,
                name: "Name:".to_owned(),
                legacy_parent_id: "ParentOf:".to_owned(),
                ..EntityData::default()
            })),
            ..CommitRequestData::default()
        };

        let mut entity = SyncEntity::default();
        CommitContributionImpl::populate_commit_proto(DataType::Bookmarks, &request, &mut entity);

        // Exhaustively verify the populated SyncEntity.
        assert!(!entity.id_string().is_empty());
        assert_eq!(7, entity.version());
        assert_eq!(MODIFICATION_PROTO_TIME_MS, entity.mtime());
        assert_eq!(CREATION_PROTO_TIME_MS, entity.ctime());
        assert!(!entity.name().is_empty());
        assert!(entity.client_tag_hash().is_empty());
        assert_eq!("url", entity.specifics().bookmark().url());
        assert!(!entity.deleted());
        assert_eq!(
            "title",
            entity.specifics().bookmark().legacy_canonicalized_title()
        );
        assert!(!entity.folder());
        assert!(!entity.parent_id_string().is_empty());
        assert!(entity.unique_position().has_custom_compressed_v1());
    }

    /// The unique position of a bookmark, from its specifics.
    fn bookmark_unique_position(specifics: &EntitySpecifics) -> UniquePosition {
        UniquePosition::from_proto(&NoDecompressor, specifics.bookmark().unique_position())
    }

    /// The positions of these tests are not compressed, so this is never called.
    struct NoDecompressor;

    impl Decompressor for NoDecompressor {
        fn decompress(&self, _data: &[u8], _max_size: usize) -> Option<Vec<u8>> {
            None
        }
    }

    #[test]
    fn populate_commit_proto_bookmark_folder() {
        let base_version = 7;
        let creation_time = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let modification_time = creation_time + TimeDelta::from_secs(1);

        let specifics = bookmark_specifics("", "title");
        let unique_position = bookmark_unique_position(&specifics);
        let request = CommitRequestData {
            sequence_number: 2,
            base_version,
            deprecated_bookmark_folder: true,
            deprecated_bookmark_unique_position: unique_position,
            entity: Some(Box::new(EntityData {
                id: "bookmark".to_owned(),
                specifics,
                creation_time,
                modification_time,
                name: "Name:".to_owned(),
                legacy_parent_id: "ParentOf:".to_owned(),
                ..EntityData::default()
            })),
            ..CommitRequestData::default()
        };

        let mut entity = SyncEntity::default();
        CommitContributionImpl::populate_commit_proto(DataType::Bookmarks, &request, &mut entity);

        assert!(!entity.id_string().is_empty());
        assert_eq!(7, entity.version());
        assert_eq!(MODIFICATION_PROTO_TIME_MS, entity.mtime());
        assert_eq!(CREATION_PROTO_TIME_MS, entity.ctime());
        assert!(!entity.name().is_empty());
        assert!(entity.client_tag_hash().is_empty());
        assert!(!entity.specifics().bookmark().has_url());
        assert!(!entity.deleted());
        assert_eq!(
            "title",
            entity.specifics().bookmark().legacy_canonicalized_title()
        );
        assert!(entity.folder());
        assert!(!entity.parent_id_string().is_empty());
        assert!(entity.unique_position().has_custom_compressed_v1());
    }

    #[test]
    fn should_propagate_failed_items_on_commit_response() {
        let data = EntityData {
            client_tag_hash: ClientTagHash::from_hashed(b"hash".to_vec()),
            ..EntityData::default()
        };
        let requests = vec![Box::new(CommitRequestData {
            entity: Some(Box::new(data)),
            ..CommitRequestData::default()
        })];
        let (responses, on_response) = response_recorder();
        let mut contribution = CommitContributionImpl::new(
            DataType::Passwords,
            DataTypeContext::default(),
            requests,
            on_response,
            no_failure_callback(),
            PassphraseType::CustomPassphrase,
            false,
            histograms(),
        );
        let mut msg = ClientToServerMessage::default();
        contribution.add_to_commit_message(&mut msg);

        let response = ClientToServerResponse {
            commit: Some(
                chromium_proto::components::sync::protocol::sync::CommitResponse {
                    entryresponse: vec![
                        chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse {
                            response_type: Some(CommitResponse_ResponseType::TRANSIENT_ERROR),
                            datatype_specific_error: Some(
                                CommitResponse_EntryResponse_DatatypeSpecificError {
                                    datatype_error: Some(
                                        chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse_DatatypeSpecificError_DatatypeErrorOneof::SharingMessageError(
                                            SharingMessageCommitError {
                                                error_code: Some(
                                                    SharingMessageCommitError_ErrorCode::INVALID_ARGUMENT,
                                                ),
                                                ..SharingMessageCommitError::default()
                                            },
                                        ),
                                    ),
                                    ..CommitResponse_EntryResponse_DatatypeSpecificError::default()
                                },
                            ),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ),
            ..ClientToServerResponse::default()
        };
        let mut status = StatusController::new();
        contribution.process_commit_response(&response, &mut status);

        let responses = responses.borrow();
        assert_eq!(responses.len(), 1);
        let (_, failed) = &responses[0];
        assert_eq!(failed.len(), 1);
        let failed_item = &failed[0];
        assert_eq!(
            failed_item.client_tag_hash,
            ClientTagHash::from_hashed(b"hash".to_vec())
        );
        assert_eq!(
            failed_item.response_type,
            CommitResponse_ResponseType::TRANSIENT_ERROR
        );
        assert_eq!(
            failed_item
                .datatype_specific_error
                .sharing_message_error()
                .error_code(),
            SharingMessageCommitError_ErrorCode::INVALID_ARGUMENT
        );
    }

    #[test]
    fn should_propagate_full_commit_failure() {
        let (failures, on_failure) = failure_recorder();
        let mut contribution = CommitContributionImpl::new(
            DataType::Bookmarks,
            DataTypeContext::default(),
            Vec::new(),
            no_response_callback(),
            on_failure,
            PassphraseType::KeystorePassphrase,
            false,
            histograms(),
        );
        contribution.process_commit_failure(SyncCommitError::NetworkError);
        assert_eq!(*failures.borrow(), vec![SyncCommitError::NetworkError]);
    }

    #[test]
    fn should_populate_id_string_for_commit_only_types() {
        // A non-empty commit-only entity.
        let data = EntityData {
            client_tag_hash: ClientTagHash::from_hashed(b"hash".to_vec()),
            specifics: EntitySpecifics {
                specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::SharingMessage(
                    SharingMessageSpecifics {
                        message_id: Some("message_id".to_owned()),
                        ..SharingMessageSpecifics::default()
                    },
                )),
                ..EntitySpecifics::default()
            },
            ..EntityData::default()
        };
        let request = CommitRequestData {
            base_version: UNCOMMITTED_VERSION,
            entity: Some(Box::new(data)),
            ..CommitRequestData::default()
        };
        let mut contribution = CommitContributionImpl::new(
            DataType::SharingMessage,
            DataTypeContext::default(),
            vec![Box::new(request)],
            no_response_callback(),
            no_failure_callback(),
            PassphraseType::KeystorePassphrase,
            false,
            histograms(),
        );
        let mut msg = ClientToServerMessage::default();
        contribution.add_to_commit_message(&mut msg);

        let entries = &msg.commit().entries;
        assert_eq!(entries.len(), 1);
        assert!(!entries[0].id_string().is_empty());
    }

    #[test]
    fn should_populate_collaboration_id() {
        let mut data = create_default_preference_entity_data();
        data.collaboration_metadata = Some(CollaborationMetadata::for_local_change(
            &GaiaId::default(),
            &CollaborationId::new("collaboration".to_owned()),
        ));
        let request = request_with_version(*data, 123);

        let mut entity = SyncEntity::default();
        CommitContributionImpl::populate_commit_proto(DataType::Preferences, &request, &mut entity);
        assert_eq!(entity.collaboration().collaboration_id(), "collaboration");
    }

    #[test]
    fn should_populate_attachment() {
        let mut data = create_default_preference_entity_data();
        let attachment_metadata = AttachmentMetadata::for_new("temp_blob_id_123".to_owned());
        data.attachment_metadata = Some(attachment_metadata.clone());
        let request = create_commit_request_data(data, 123);

        let mut entity = SyncEntity::default();
        CommitContributionImpl::populate_commit_proto(DataType::Preferences, &request, &mut entity);
        assert!(entity.attachment.is_some());
        assert_eq!(entity.attachment().clone(), attachment_metadata.to_proto());
    }

    #[test]
    fn should_populate_existing_attachment_id() {
        let mut data = create_default_preference_entity_data();
        let attachment_proto = Attachment {
            blob_ref: Some(Attachment_BlobRefOneof::AttachmentId(
                "attachment_id_123".to_owned(),
            )),
            ..Attachment::default()
        };
        let attachment_metadata = AttachmentMetadata::from_proto(&attachment_proto);
        assert!(attachment_metadata.is_some());
        data.attachment_metadata = attachment_metadata;
        let request = create_commit_request_data(data, 123);

        let mut entity = SyncEntity::default();
        CommitContributionImpl::populate_commit_proto(DataType::Preferences, &request, &mut entity);
        assert!(entity.attachment.is_some());
        assert_eq!(entity.attachment().clone(), attachment_proto);
    }

    #[test]
    fn should_not_populate_attachment_when_unset() {
        let request = create_commit_request_data(create_default_preference_entity_data(), 123);
        let mut entity = SyncEntity::default();
        CommitContributionImpl::populate_commit_proto(DataType::Preferences, &request, &mut entity);
        assert!(entity.attachment.is_none());
    }

    #[test]
    fn should_not_populate_attachment_for_tombstone() {
        let mut data = create_default_preference_entity_data();
        data.specifics = EntitySpecifics::default();
        assert!(data.is_deleted());
        data.attachment_metadata = Some(AttachmentMetadata::for_new("temp_blob_id_123".to_owned()));
        let request = create_commit_request_data(data, 123);

        let mut entity = SyncEntity::default();
        CommitContributionImpl::populate_commit_proto(DataType::Preferences, &request, &mut entity);
        assert!(entity.deleted());
        assert!(entity.attachment.is_none());
    }

    #[test]
    fn should_propagate_attachment_id_on_commit_response() {
        let requests = vec![create_commit_request_data(
            create_default_preference_entity_data(),
            123,
        )];
        let (responses, on_response) = response_recorder();
        let mut contribution = CommitContributionImpl::new(
            DataType::Preferences,
            DataTypeContext::default(),
            requests,
            on_response,
            no_failure_callback(),
            PassphraseType::KeystorePassphrase,
            false,
            histograms(),
        );
        let mut msg = ClientToServerMessage::default();
        contribution.add_to_commit_message(&mut msg);

        let response = ClientToServerResponse {
            commit: Some(
                chromium_proto::components::sync::protocol::sync::CommitResponse {
                    entryresponse: vec![
                        chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse {
                            response_type: Some(CommitResponse_ResponseType::SUCCESS),
                            id_string: Some("server_id".to_owned()),
                            version: Some(124),
                            attachment_id: Some("attachment_id_123".to_owned()),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ),
            ..ClientToServerResponse::default()
        };
        let mut status = StatusController::new();
        contribution.process_commit_response(&response, &mut status);

        let responses = responses.borrow();
        assert_eq!(responses.len(), 1);
        let committed = &responses[0].0;
        assert_eq!(committed.len(), 1);
        assert_eq!(
            committed[0].attachment_id,
            Some(AttachmentId::new("attachment_id_123".to_owned()))
        );
    }

    #[test]
    fn should_ignore_unset_or_empty_attachment_id_on_commit_response() {
        let requests = vec![
            create_commit_request_data(create_default_preference_entity_data(), 123),
            create_commit_request_data(create_default_preference_entity_data(), 123),
        ];
        let (responses, on_response) = response_recorder();
        let mut contribution = CommitContributionImpl::new(
            DataType::Preferences,
            DataTypeContext::default(),
            requests,
            on_response,
            no_failure_callback(),
            PassphraseType::KeystorePassphrase,
            false,
            histograms(),
        );
        let mut msg = ClientToServerMessage::default();
        contribution.add_to_commit_message(&mut msg);

        let response = ClientToServerResponse {
            commit: Some(
                chromium_proto::components::sync::protocol::sync::CommitResponse {
                    entryresponse: vec![
                        chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse {
                            response_type: Some(CommitResponse_ResponseType::SUCCESS),
                            id_string: Some("server_id_1".to_owned()),
                            version: Some(124),
                            ..Default::default()
                        },
                        chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse {
                            response_type: Some(CommitResponse_ResponseType::SUCCESS),
                            id_string: Some("server_id_2".to_owned()),
                            version: Some(125),
                            attachment_id: Some(String::new()),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ),
            ..ClientToServerResponse::default()
        };
        let mut status = StatusController::new();
        contribution.process_commit_response(&response, &mut status);

        let responses = responses.borrow();
        assert_eq!(responses.len(), 1);
        let committed = &responses[0].0;
        assert_eq!(committed.len(), 2);
        assert_eq!(committed[0].attachment_id, None);
        assert_eq!(committed[1].attachment_id, None);
    }

    #[test]
    fn should_return_protocol_violation_when_response_type_missing() {
        let (responses, on_response) = response_recorder();
        let (failures, on_failure) = failure_recorder();
        let mut status = StatusController::new();
        let error = process_single_entry_commit_response_with_callbacks(
            DataType::Nigori,
            create_default_nigori_entity_data(),
            10,
            None,
            Some(200),
            &mut status,
            on_response,
            on_failure,
        );
        assert!(responses.borrow().is_empty());
        assert_eq!(*failures.borrow(), vec![SyncCommitError::BadServerResponse]);
        assert_eq!(status.model_neutral_state().num_successful_commits, 0);
        assert_eq!(error.type_(), SyncerErrorType::ProtocolViolationError);
    }

    /// Like `process_single_entry_commit_response`, with the callbacks given.
    #[allow(clippy::too_many_arguments)]
    fn process_single_entry_commit_response_with_callbacks(
        data_type: DataType,
        entity_data: Box<EntityData>,
        base_version: i64,
        response_type: Option<CommitResponse_ResponseType>,
        response_version: Option<i64>,
        status: &mut StatusController,
        on_response: OnCommitResponseCallback,
        on_failure: OnFullCommitFailureCallback,
    ) -> SyncerError {
        let requests = vec![create_commit_request_data(entity_data, base_version)];
        let mut contribution = prepared_contribution(data_type, requests, on_response, on_failure);
        let response = ClientToServerResponse {
            commit: Some(
                chromium_proto::components::sync::protocol::sync::CommitResponse {
                    entryresponse: vec![entry_response(
                        "server_id",
                        response_type,
                        response_version,
                    )],
                    ..Default::default()
                },
            ),
            ..ClientToServerResponse::default()
        };
        contribution.process_commit_response(&response, status)
    }

    #[test]
    fn should_fail_whole_contribution_when_any_entry_has_missing_response_type() {
        // Three entries: one valid, one without `response_type`, and one that
        // gets a CONFLICT.
        let requests = vec![
            create_preference_commit_request("tag_valid", 10),
            create_preference_commit_request("tag_missing_type", 20),
            create_preference_commit_request("tag_conflict", 30),
        ];
        let (responses, on_response) = response_recorder();
        let (failures, on_failure) = failure_recorder();
        let mut contribution =
            prepared_contribution(DataType::Preferences, requests, on_response, on_failure);

        let response = ClientToServerResponse {
            commit: Some(
                chromium_proto::components::sync::protocol::sync::CommitResponse {
                    entryresponse: vec![
                        entry_response(
                            "valid_id",
                            Some(CommitResponse_ResponseType::SUCCESS),
                            Some(11),
                        ),
                        entry_response("missing_type_id", None, Some(21)),
                        entry_response(
                            "conflict_id",
                            Some(CommitResponse_ResponseType::CONFLICT),
                            None,
                        ),
                    ],
                    ..Default::default()
                },
            ),
            ..ClientToServerResponse::default()
        };
        let mut status = StatusController::new();
        let error = contribution.process_commit_response(&response, &mut status);

        assert_eq!(error.type_(), SyncerErrorType::ProtocolViolationError);
        assert!(responses.borrow().is_empty());
        assert_eq!(*failures.borrow(), vec![SyncCommitError::BadServerResponse]);
        assert_eq!(status.model_neutral_state().num_successful_commits, 0);
        assert_eq!(status.model_neutral_state().num_server_conflicts, 0);
    }

    #[test]
    fn get_num_entries_and_has_more_local_changes() {
        let requests = vec![
            create_preference_commit_request("tag_1", 10),
            create_preference_commit_request("tag_2", 20),
        ];
        let contribution = CommitContributionImpl::new(
            DataType::Preferences,
            DataTypeContext::default(),
            requests,
            no_response_callback(),
            no_failure_callback(),
            PassphraseType::KeystorePassphrase,
            true,
            histograms(),
        );
        assert_eq!(contribution.get_num_entries(), 2);
        assert!(contribution.has_more_local_changes());
        assert!(contribution.get_post_encryption_specifics_byte_size() > 0);
    }

    #[test]
    fn commit_response_callback_is_not_run_after_failure() {
        let (responses, on_response) = response_recorder();
        let (failures, on_failure) = failure_recorder();
        let mut contribution = prepared_contribution(
            DataType::Preferences,
            vec![create_preference_commit_request("tag", 10)],
            on_response,
            on_failure,
        );
        contribution.process_commit_failure(SyncCommitError::AuthError);
        assert_eq!(*failures.borrow(), vec![SyncCommitError::AuthError]);
        assert!(responses.borrow().is_empty());
    }

    #[test]
    fn random_v4_uuid_has_the_uuid_shape() {
        let uuid = generate_random_v4_uuid();
        assert_eq!(uuid.len(), 36);
        let parts: Vec<&str> = uuid.split('-').collect();
        assert_eq!(
            parts.iter().map(|part| part.len()).collect::<Vec<_>>(),
            vec![8, 4, 4, 4, 12]
        );
        assert!(parts[2].starts_with('4'));
        assert!(matches!(
            parts[3].chars().next(),
            Some('8' | '9' | 'a' | 'b')
        ));
        assert!(uuid
            .chars()
            .all(|c| c == '-' || c.is_ascii_digit() || ('a'..='f').contains(&c)));
    }
}
