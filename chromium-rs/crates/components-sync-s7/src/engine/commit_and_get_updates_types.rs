// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/commit_and_get_updates_types.h` and `.cc`.

use chromium_proto::components::sync::protocol::sync::{
    CommitResponse_EntryResponse_DatatypeSpecificError, CommitResponse_ResponseType,
};
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s4::base::attachment_id::AttachmentId;
use components_sync_s5::entity_data::EntityData;

use crate::base::unique_position::UniquePosition;

/// `kUncommittedVersion`: the version of an entity that is not committed yet.
pub const UNCOMMITTED_VERSION: i64 = -1;

/// `SyncCommitError`: why a commit attempt failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncCommitError {
    NetworkError,
    AuthError,
    ServerError,
    BadServerResponse,
}

/// `CommitRequestData`: one entity to commit.
#[derive(Debug, Default)]
pub struct CommitRequestData {
    /// The entity. `None` in C++ is a null `unique_ptr`.
    pub entity: Option<Box<EntityData>>,
    pub base_version: i64,
    pub deprecated_bookmark_folder: bool,
    pub deprecated_bookmark_unique_position: UniquePosition,
    pub sequence_number: i64,
    /// A digest, so it is bytes and not text.
    pub specifics_hash: Vec<u8>,
}

/// `CommitResponseData`: the server's answer to one committed entity.
#[derive(Clone, Debug, Default)]
pub struct CommitResponseData {
    pub id: String,
    pub client_tag_hash: ClientTagHash,
    pub sequence_number: i64,
    pub response_version: i64,
    /// A digest, so it is bytes and not text.
    pub specifics_hash: Vec<u8>,
    pub attachment_id: Option<AttachmentId>,
}

/// `FailedCommitResponseData`: the server's error for one committed entity.
#[derive(Clone, Debug)]
pub struct FailedCommitResponseData {
    pub client_tag_hash: ClientTagHash,
    pub response_type: CommitResponse_ResponseType,
    pub datatype_specific_error: CommitResponse_EntryResponse_DatatypeSpecificError,
}

impl Default for FailedCommitResponseData {
    /// The C++ default of `response_type` is `TRANSIENT_ERROR`, not the
    /// protocol buffer default.
    fn default() -> Self {
        FailedCommitResponseData {
            client_tag_hash: ClientTagHash::default(),
            response_type: CommitResponse_ResponseType::TRANSIENT_ERROR,
            datatype_specific_error: CommitResponse_EntryResponse_DatatypeSpecificError::default(),
        }
    }
}

/// `UpdateResponseData`: one entity received from the server.
#[derive(Debug, Default)]
pub struct UpdateResponseData {
    pub entity: EntityData,
    pub response_version: i64,
    pub encryption_key_name: String,
}

/// `CommitRequestDataList`.
pub type CommitRequestDataList = Vec<Box<CommitRequestData>>;
/// `CommitResponseDataList`.
pub type CommitResponseDataList = Vec<CommitResponseData>;
/// `FailedCommitResponseDataList`.
pub type FailedCommitResponseDataList = Vec<FailedCommitResponseData>;
/// `UpdateResponseDataList`.
pub type UpdateResponseDataList = Vec<UpdateResponseData>;

/// The memory of a string or byte buffer, as `EstimateMemoryUsage(std::string)`
/// gives it: nothing for short values, which libc++ keeps inline, and the
/// capacity plus one otherwise.
fn bytes_memory_usage(len: usize, capacity: usize) -> usize {
    const SSO_CAPACITY: usize = 22;
    if len <= SSO_CAPACITY {
        0
    } else {
        capacity + 1
    }
}

impl CommitRequestData {
    /// `EstimateMemoryUsage(const CommitRequestData&)`.
    pub fn estimate_memory_usage(&self) -> usize {
        // `unique_ptr`: the object itself, then what it holds.
        let entity = self.entity.as_ref().map_or(0, |entity| {
            std::mem::size_of::<EntityData>().saturating_add(entity.estimate_memory_usage())
        });
        entity + bytes_memory_usage(self.specifics_hash.len(), self.specifics_hash.capacity())
    }
}

impl UpdateResponseData {
    /// `EstimateMemoryUsage(const UpdateResponseData&)`.
    pub fn estimate_memory_usage(&self) -> usize {
        self.entity.estimate_memory_usage()
            + bytes_memory_usage(
                self.encryption_key_name.len(),
                self.encryption_key_name.capacity(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_commit_response_defaults_to_transient_error() {
        let data = FailedCommitResponseData::default();
        assert_eq!(
            data.response_type,
            CommitResponse_ResponseType::TRANSIENT_ERROR
        );
    }

    #[test]
    fn commit_request_without_entity_has_only_its_hash_memory() {
        let mut data = CommitRequestData::default();
        assert_eq!(data.estimate_memory_usage(), 0);
        data.entity = Some(Box::new(EntityData::default()));
        assert!(data.estimate_memory_usage() >= std::mem::size_of::<EntityData>());
    }
}
