// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A tombstone of the loopback server: an entity that represents a deleted
//! item.
//!
//! Port of `persistent_tombstone_entity.h` and `persistent_tombstone_entity.cc`.

use chromium_proto::components::sync::protocol::{
    entity_specifics::EntitySpecifics,
    loopback_server::LoopbackServerEntity_Type,
    sync_entity::{SyncEntity, SyncEntity_CollaborationMetadata},
};
use components_sync_base_2::{add_default_field_value, DataType};
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use sync_engine_loopback_server_1::entity_id;
use sync_engine_loopback_server_1::loopback_server_entity::{EntityBase, LoopbackServerEntity};

/// `CreateServerId` of the anonymous namespace. For all data types except
/// bookmarks, the server ID is built from the client tag hash. For bookmarks,
/// the unhashed client tag (the UUID) is used.
///
/// # Panics
///
/// Panics if `data_type` is not a protocol type, as the C++ `CHECK` in
/// `LoopbackServerEntity::CreateId` does.
fn create_server_id(
    primitives: &dyn ObsoletePrimitives,
    data_type: DataType,
    client_tag: &str,
) -> String {
    let inner_id = if data_type == DataType::Bookmarks {
        client_tag.to_string()
    } else {
        // The hash is base64 text, which is ASCII, so the conversion keeps
        // every byte.
        let hash = ClientTagHash::from_unhashed(primitives, data_type, client_tag.as_bytes());
        String::from_utf8_lossy(hash.value()).into_owned()
    };
    match entity_id::create_id(data_type, &inner_id, 0) {
        Some(id) => id,
        None => panic!("CHECK failed: {data_type:?} is not a protocol type"),
    }
}

/// A Sync entity that represents a deleted item, kept on the loopback server.
#[derive(Clone, Debug, PartialEq)]
pub struct PersistentTombstoneEntity {
    base: EntityBase,
    /// The tag hash for this entity. Empty if the entity has none.
    client_tag_hash: ClientTagHash,
    /// Collaboration metadata for this entity for shared data types.
    collaboration_metadata: SyncEntity_CollaborationMetadata,
}

impl PersistentTombstoneEntity {
    /// `CreateFromEntity`: a tombstone from a stored entity. The client tag
    /// hash is taken as already hashed. Returns `None` if the ID has no data
    /// type.
    pub fn create_from_entity(entity: &SyncEntity) -> Option<Box<dyn LoopbackServerEntity>> {
        let client_tag_hash =
            ClientTagHash::from_hashed(entity.client_tag_hash().as_bytes().to_vec());
        Self::create_new_internal(
            entity.id_string(),
            entity.version(),
            client_tag_hash,
            entity.collaboration(),
        )
    }

    /// `CreateNewForTest` with an ID and a client tag hash. Version 0 and empty
    /// collaboration metadata. Returns `None` if the ID has no data type.
    pub fn create_new_for_test_with_id(
        id: &str,
        client_tag_hash: ClientTagHash,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        Self::create_new_internal(
            id,
            0,
            client_tag_hash,
            &SyncEntity_CollaborationMetadata::default(),
        )
    }

    /// `CreateNewForTest` with a data type and a client tag. The ID and the
    /// client tag hash are made from them.
    ///
    /// # Panics
    ///
    /// Panics if `data_type` is not a protocol type.
    pub fn create_new_for_test(
        primitives: &dyn ObsoletePrimitives,
        data_type: DataType,
        client_tag: &str,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        Self::create_new_internal(
            &create_server_id(primitives, data_type, client_tag),
            0,
            ClientTagHash::from_unhashed(primitives, data_type, client_tag.as_bytes()),
            &SyncEntity_CollaborationMetadata::default(),
        )
    }

    /// `CreateNewSharedForTest`: as [`Self::create_new_for_test`], with the
    /// collaboration metadata of a shared data type.
    ///
    /// # Panics
    ///
    /// Panics if `data_type` is not a protocol type.
    pub fn create_new_shared_for_test(
        primitives: &dyn ObsoletePrimitives,
        data_type: DataType,
        client_tag: &str,
        collaboration_metadata: &SyncEntity_CollaborationMetadata,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        Self::create_new_internal(
            &create_server_id(primitives, data_type, client_tag),
            0,
            ClientTagHash::from_unhashed(primitives, data_type, client_tag.as_bytes()),
            collaboration_metadata,
        )
    }

    /// `CreateNewInternal`. Returns `None` if the DataType of `id` is
    /// unspecified (the C++ code logs a warning there).
    fn create_new_internal(
        id: &str,
        version: i64,
        client_tag_hash: ClientTagHash,
        collaboration_metadata: &SyncEntity_CollaborationMetadata,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        let data_type = entity_id::data_type_from_id(id);
        if data_type == DataType::Unspecified {
            return None;
        }
        Some(Box::new(Self::new(
            id.to_string(),
            version,
            data_type,
            client_tag_hash,
            collaboration_metadata.clone(),
        )))
    }

    /// The C++ constructor. The specifics hold the default field of the data
    /// type.
    fn new(
        id: String,
        version: i64,
        data_type: DataType,
        client_tag_hash: ClientTagHash,
        collaboration_metadata: SyncEntity_CollaborationMetadata,
    ) -> Self {
        let mut specifics = EntitySpecifics::default();
        add_default_field_value(data_type, &mut specifics);
        let mut base = EntityBase::new(id, data_type, version, String::new());
        base.specifics = specifics;
        Self {
            base,
            client_tag_hash,
            collaboration_metadata,
        }
    }
}

impl LoopbackServerEntity for PersistentTombstoneEntity {
    fn base(&self) -> &EntityBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut EntityBase {
        &mut self.base
    }

    fn requires_parent_id(&self) -> bool {
        false
    }

    fn parent_id(&self) -> String {
        String::new()
    }

    fn serialize_as_proto(&self, proto: &mut SyncEntity) {
        self.serialize_base_proto_fields(proto);
        if !self.client_tag_hash.value().is_empty() {
            // The protocol field is a `String`. A hash made by
            // `ClientTagHash::from_unhashed` is base64 text, so the conversion
            // keeps every byte of it. See the crate documentation for hashes
            // that are not UTF-8.
            proto.client_tag_hash =
                Some(String::from_utf8_lossy(self.client_tag_hash.value()).into_owned());
        }
        if self.collaboration_metadata.has_collaboration_id() {
            proto.collaboration = Some(self.collaboration_metadata.clone());
        }
    }

    fn loopback_server_entity_type(&self) -> LoopbackServerEntity_Type {
        LoopbackServerEntity_Type::TOMBSTONE
    }

    fn is_deleted(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_from_entity() {
        let invalid = SyncEntity {
            id_string: Some("invalid_id".to_string()),
            ..Default::default()
        };
        assert!(PersistentTombstoneEntity::create_from_entity(&invalid).is_none());
        let valid = SyncEntity {
            id_string: Some("37702_id".to_string()),
            ..Default::default()
        };
        assert!(PersistentTombstoneEntity::create_from_entity(&valid).is_some());
    }

    #[test]
    fn create_new() {
        assert!(PersistentTombstoneEntity::create_new_for_test_with_id(
            "invalid_id",
            ClientTagHash::from_hashed(b"client_tag_hash".to_vec()),
        )
        .is_none());
        assert!(PersistentTombstoneEntity::create_new_for_test_with_id(
            "37702_id",
            ClientTagHash::from_hashed(b"client_tag_hash".to_vec()),
        )
        .is_some());
    }
}
