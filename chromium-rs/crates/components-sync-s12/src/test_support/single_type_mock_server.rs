// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/test/single_type_mock_server.cc`. The server
//! emulates one data type: it is both the update source and the commit target
//! of the worker. For the shared types it also keeps the active collaborations.

use std::collections::{BTreeSet, HashMap};

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::data_type_progress_marker::{
    DataTypeContext, DataTypeProgressMarker, GarbageCollectionDirective,
    GarbageCollectionDirective_CollaborationGarbageCollection, GarbageCollectionDirective_Type,
};
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::sync::{
    ClientToServerMessage, ClientToServerResponse, CommitResponse, CommitResponse_EntryResponse,
    CommitResponse_ResponseType,
};
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use components_password_manager_s3::collaboration_metadata::CollaborationMetadata;
use components_sync_base_2::data_type::{
    add_default_field_value, data_type_to_protocol_root_tag,
    get_specifics_field_number_from_data_type, shared_types,
};
use components_sync_base_2::DataType;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::time::time_to_proto_time;

/// The fake server of one data type.
pub struct SingleTypeMockServer {
    data_type: DataType,
    type_root_id: String,
    progress_marker_token: String,
    server_versions: HashMap<ClientTagHash, i64>,
    commit_messages: Vec<ClientToServerMessage>,
    committed_items: HashMap<ClientTagHash, SyncEntity>,
    return_gc_directive_version_watermark: bool,
    /// `active_collaborations_`: used for the shared types only. Sorted, as
    /// the C++ `std::set`.
    active_collaborations: BTreeSet<String>,
}

impl SingleTypeMockServer {
    /// `SingleTypeMockServer(DataType type)`.
    pub fn new(data_type: DataType) -> Self {
        SingleTypeMockServer {
            data_type,
            type_root_id: data_type_to_protocol_root_tag(data_type).unwrap_or_default(),
            progress_marker_token: "non_null_progress_token".to_owned(),
            server_versions: HashMap::new(),
            commit_messages: Vec::new(),
            committed_items: HashMap::new(),
            return_gc_directive_version_watermark: false,
            active_collaborations: BTreeSet::new(),
        }
    }

    /// `TypeRootUpdate()`: the root entity of the type.
    pub fn type_root_update(&self) -> SyncEntity {
        let mut specifics = EntitySpecifics::default();
        add_default_field_value(self.data_type, &mut specifics);
        SyncEntity {
            id_string: Some(self.type_root_id.clone()),
            parent_id_string: Some("r".to_owned()),
            version: Some(1000),
            ctime: Some(time_to_proto_time(Time::UNIX_EPOCH)),
            mtime: Some(time_to_proto_time(Time::UNIX_EPOCH)),
            server_defined_unique_tag: Some(
                data_type_to_protocol_root_tag(self.data_type).unwrap_or_default(),
            ),
            deleted: Some(false),
            specifics: Some(specifics),
            ..Default::default()
        }
    }

    /// `UpdateFromServer(version_offset, tag_hash, specifics)`.
    pub fn update_from_server(
        &mut self,
        version_offset: i64,
        tag_hash: &ClientTagHash,
        specifics: &EntitySpecifics,
    ) -> SyncEntity {
        let old_version = self.get_server_version(tag_hash);
        let version = old_version + version_offset;
        if version > old_version {
            self.set_server_version(tag_hash, version);
        }
        let ctime = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let mtime = ctime + TimeDelta::from_secs(version);
        SyncEntity {
            id_string: Some(Self::generate_id(tag_hash)),
            parent_id_string: Some(self.type_root_id.clone()),
            version: Some(version),
            client_tag_hash: Some(tag_hash_text(tag_hash)),
            deleted: Some(false),
            specifics: Some(specifics.clone()),
            ctime: Some(time_to_proto_time(ctime)),
            mtime: Some(time_to_proto_time(mtime)),
            name: Some(format!("Name: {}", tag_hash_text(tag_hash))),
            ..Default::default()
        }
    }

    /// `UpdateFromServer(version_offset, tag_hash, specifics, collaboration_metadata)`.
    pub fn update_from_server_with_collaboration(
        &mut self,
        version_offset: i64,
        tag_hash: &ClientTagHash,
        specifics: &EntitySpecifics,
        collaboration_metadata: &CollaborationMetadata,
    ) -> SyncEntity {
        let mut entity = self.update_from_server(version_offset, tag_hash, specifics);
        entity.collaboration = Some(collaboration_metadata.to_remote_proto());
        entity
    }

    /// `TombstoneFromServer(version_offset, tag_hash)`.
    pub fn tombstone_from_server(
        &mut self,
        version_offset: i64,
        tag_hash: &ClientTagHash,
    ) -> SyncEntity {
        let old_version = self.get_server_version(tag_hash);
        let version = old_version + version_offset;
        if version > old_version {
            self.set_server_version(tag_hash, version);
        }
        let mut specifics = EntitySpecifics::default();
        add_default_field_value(self.data_type, &mut specifics);
        let ctime = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let mtime = ctime + TimeDelta::from_secs(version);
        SyncEntity {
            id_string: Some(Self::generate_id(tag_hash)),
            parent_id_string: Some(self.type_root_id.clone()),
            version: Some(version),
            client_tag_hash: Some(tag_hash_text(tag_hash)),
            deleted: Some(true),
            specifics: Some(specifics),
            ctime: Some(time_to_proto_time(ctime)),
            mtime: Some(time_to_proto_time(mtime)),
            name: Some("Tombstone".to_owned()),
            ..Default::default()
        }
    }

    /// `DoSuccessfulCommit(message)`: every entry succeeds, and its server
    /// version goes up by one.
    pub fn do_successful_commit(
        &mut self,
        message: &ClientToServerMessage,
    ) -> ClientToServerResponse {
        self.commit_messages.push(message.clone());
        let mut commit_response = CommitResponse::default();
        let entries = message
            .commit
            .as_ref()
            .map(|commit| commit.entries.clone())
            .unwrap_or_default();
        for entry in entries {
            let tag_hash = ClientTagHash::from_hashed(entry.client_tag_hash().as_bytes().to_vec());
            let version = self.get_server_version(&tag_hash) + 1;
            self.set_server_version(&tag_hash, version);
            let entry_response = CommitResponse_EntryResponse {
                response_type: Some(CommitResponse_ResponseType::SUCCESS),
                id_string: Some(Self::generate_id(&tag_hash)),
                version: Some(version),
                ..Default::default()
            };
            commit_response.entryresponse.push(entry_response);
            self.committed_items.insert(tag_hash, entry);
        }
        ClientToServerResponse {
            commit: Some(commit_response),
            ..Default::default()
        }
    }

    /// `GetNumCommitMessages`.
    pub fn num_commit_messages(&self) -> usize {
        self.commit_messages.len()
    }

    /// `GetNthCommitMessage(n)`.
    pub fn nth_commit_message(&self, n: usize) -> &ClientToServerMessage {
        &self.commit_messages[n]
    }

    /// `HasCommitEntity(tag_hash)`.
    pub fn has_commit_entity(&self, tag_hash: &ClientTagHash) -> bool {
        self.committed_items.contains_key(tag_hash)
    }

    /// `GetLastCommittedEntity(tag_hash)`.
    pub fn last_committed_entity(&self, tag_hash: &ClientTagHash) -> &SyncEntity {
        self.committed_items
            .get(tag_hash)
            .expect("the entity must have been committed")
    }

    /// `GetProgress()`.
    pub fn progress(&self) -> DataTypeProgressMarker {
        let mut gc_directive =
            self.return_gc_directive_version_watermark
                .then(|| GarbageCollectionDirective {
                    r#type: Some(GarbageCollectionDirective_Type::VERSION_WATERMARK),
                    version_watermark: Some(123),
                    ..Default::default()
                });
        if shared_types().has(self.data_type) {
            // Always provide gc_directive for active collaborations for the
            // shared types.
            let collaboration_gc = GarbageCollectionDirective_CollaborationGarbageCollection {
                active_collaboration_ids: self.active_collaborations.iter().cloned().collect(),
                ..Default::default()
            };
            gc_directive
                .get_or_insert_with(GarbageCollectionDirective::default)
                .collaboration_gc = Some(collaboration_gc);
        }
        DataTypeProgressMarker {
            data_type_id: Some(
                get_specifics_field_number_from_data_type(self.data_type).unwrap_or(0),
            ),
            token: Some(self.progress_marker_token.as_bytes().to_vec()),
            gc_directive,
            ..Default::default()
        }
    }

    /// `SetReturnGcDirectiveVersionWatermark`.
    pub fn set_return_gc_directive_version_watermark(&mut self, return_gc_directive: bool) {
        self.return_gc_directive_version_watermark = return_gc_directive;
    }

    /// `GetContext()`.
    pub fn context(&self) -> DataTypeContext {
        DataTypeContext::default()
    }

    /// `SetProgressMarkerToken(token)`.
    pub fn set_progress_marker_token(&mut self, token: &str) {
        self.progress_marker_token = token.to_owned();
    }

    /// `AddCollaboration(collaboration_id)`. Only for the shared types.
    pub fn add_collaboration(&mut self, collaboration_id: &str) {
        assert!(
            shared_types().has(self.data_type),
            "collaborations are for the shared types only"
        );
        self.active_collaborations
            .insert(collaboration_id.to_owned());
    }

    /// `RemoveCollaboration(collaboration_id)`.
    pub fn remove_collaboration(&mut self, collaboration_id: &str) {
        self.active_collaborations.remove(collaboration_id);
    }

    /// `GenerateId(tag_hash)`.
    pub fn generate_id(tag_hash: &ClientTagHash) -> String {
        format!("FakeId:{}", tag_hash_text(tag_hash))
    }

    fn get_server_version(&self, tag_hash: &ClientTagHash) -> i64 {
        self.server_versions.get(tag_hash).copied().unwrap_or(2048)
    }

    fn set_server_version(&mut self, tag_hash: &ClientTagHash, version: i64) {
        self.server_versions.insert(tag_hash.clone(), version);
    }
}

/// The text form of a tag hash, as it is sent in the protocol. The hashes of
/// the worker are base64 text, so the conversion is exact for them.
fn tag_hash_text(tag_hash: &ClientTagHash) -> String {
    String::from_utf8_lossy(tag_hash.value()).into_owned()
}
