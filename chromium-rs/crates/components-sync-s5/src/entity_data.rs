// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/protocol/entity_data.h` and `.cc`.
//!
//! Not ported yet: `ToDictionaryValue`, `EstimateMemoryUsage` and `PrintTo`.
//! They need the value conversions of `proto_value_conversions` and the memory
//! estimates of `proto_memory_estimations`, which are not ported.

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin;
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey;
use chromium_proto::wire::Message;
use components_password_manager_s3::collaboration_metadata::CollaborationMetadata;
use components_sync_s1::base::client_tag_hash::ClientTagHash;

use crate::attachment_metadata::AttachmentMetadata;

/// `EntityData`: a light-weight container for sync entity data. It holds either
/// local data created on the model side, or remote data created by a
/// `DataTypeWorker`. It is passed by reference.
#[derive(Debug, Default)]
pub struct EntityData {
    /// The server-assigned sync ID. For a local change that creates an entity,
    /// it can be empty, or hold a temporary client sync ID.
    pub id: String,
    /// A hash of the client tag and the data type. It is used for map lookups.
    /// It is available for all data types except bookmarks.
    pub client_tag_hash: ClientTagHash,
    /// The GUID of the sync client that first committed this entity. Relevant
    /// only for bookmarks.
    pub originator_cache_guid: String,
    /// The local item ID of this entry, from the client that first committed
    /// the entity. Relevant only for bookmarks.
    pub originator_client_item_id: String,
    /// A tag that makes this item uniquely instanced. An item can't have both a
    /// `client_tag_hash` and a `server_defined_unique_tag`.
    pub server_defined_unique_tag: String,
    /// The name of the entity. It is used mostly for debugging.
    pub name: String,
    /// The data type specific sync data.
    pub specifics: EntitySpecifics,
    /// The creation and modification times of the entity.
    pub creation_time: Time,
    pub modification_time: Time,
    /// The server-provided sync ID of the parent entity. Used for legacy
    /// bookmarks only.
    pub legacy_parent_id: String,
    /// The public key of the recipient, for cross-user sharing. It is used only
    /// for outgoing password sharing invitations, which are created locally.
    pub recipient_public_key: CrossUserSharingPublicKey,
    /// Whether the `unique_position` of a bookmark was missing in the specifics
    /// during GetUpdates, and was then set by `AdaptUniquePositionForBookmark()`.
    /// Relevant only for bookmarks.
    pub is_bookmark_unique_position_in_specifics_preprocessed: bool,
    /// The collaboration metadata. It is present only for shared entities.
    pub collaboration_metadata: Option<CollaborationMetadata>,
    /// The origin of an outgoing deletion, if it is set.
    pub deletion_origin: Option<DeletionOrigin>,
    /// The metadata of the blob attachment that the entity refers to, if any.
    pub attachment_metadata: Option<AttachmentMetadata>,
}

impl EntityData {
    /// `EntityData()`. Equal to `EntityData::default()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `is_deleted()`: true if the entity has no specifics, which means that it
    /// represents a deletion. C++ checks `ByteSizeLong() == 0`, and this encodes
    /// the specifics to get the same answer.
    pub fn is_deleted(&self) -> bool {
        self.specifics.encode().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use components_sync_base_2::data_type::{add_default_field_value, DataType};

    use super::*;

    #[test]
    fn is_deleted() {
        let mut data = EntityData::new();
        assert!(data.is_deleted());
        add_default_field_value(DataType::Bookmarks, &mut data.specifics);
        assert!(!data.is_deleted());
    }
}
