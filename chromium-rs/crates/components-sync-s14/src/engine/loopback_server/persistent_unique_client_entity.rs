// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/loopback_server/persistent_unique_client_entity.h`
//! and `.cc`.

use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::loopback_server::LoopbackServerEntity_Type;
use chromium_proto::components::sync::protocol::sync_entity::{
    SyncEntity, SyncEntity_CollaborationMetadata,
};
use components_sync_base_2::data_type::{
    get_data_type_from_specifics, is_real_data_type, DataType,
};
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use sync_engine_loopback_server_1::entity_id::{create_id, top_level_id};
use sync_engine_loopback_server_1::loopback_server_entity::{EntityBase, LoopbackServerEntity};

/// `PersistentUniqueClientEntity`: an entity that is unique per client account.
pub struct PersistentUniqueClientEntity {
    base: EntityBase,
    // These member values have equivalent fields in SyncEntity.
    client_tag_hash: String,
    creation_time: i64,
    last_modified_time: i64,
    collaboration_metadata: SyncEntity_CollaborationMetadata,
}

impl PersistentUniqueClientEntity {
    /// `PersistentUniqueClientEntity(id, data_type, version, name,
    /// client_tag_hash, specifics, creation_time, last_modified_time,
    /// collaboration_metadata)`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        data_type: DataType,
        version: i64,
        name: String,
        client_tag_hash: String,
        specifics: &EntitySpecifics,
        creation_time: i64,
        last_modified_time: i64,
        collaboration_metadata: SyncEntity_CollaborationMetadata,
    ) -> Self {
        let mut base = EntityBase::new(id, data_type, version, name);
        base.specifics = specifics.clone();
        Self {
            base,
            client_tag_hash,
            creation_time,
            last_modified_time,
            collaboration_metadata,
        }
    }

    /// `CreateFromEntity`. Returns `None` if the entity has no real data type or
    /// no client tag hash.
    pub fn create_from_entity(
        client_entity: &SyncEntity,
        migration_version: i32,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        let specifics = client_entity.specifics();
        let data_type = get_data_type_from_specifics(specifics);
        if !is_real_data_type(data_type) {
            // The C++ code logs a warning: a unique client entity needs a valid
            // data type.
            return None;
        }
        let Some(client_tag_hash) = client_entity.client_tag_hash.clone() else {
            // The C++ code logs a warning: it needs a client-defined unique tag.
            return None;
        };
        let id = if client_entity.version() == 0 {
            create_id(data_type, &client_tag_hash, migration_version)?
        } else {
            client_entity.id_string().to_owned()
        };
        Some(Box::new(Self::new(
            id,
            data_type,
            client_entity.version(),
            client_entity.name().to_owned(),
            client_tag_hash,
            specifics,
            client_entity.ctime(),
            client_entity.mtime(),
            client_entity.collaboration.clone().unwrap_or_default(),
        )))
    }

    /// `CreateFromSpecificsForTesting`: the client tag is hashed with
    /// `primitives`, as `ClientTagHash::FromUnhashed` does.
    pub fn create_from_specifics_for_testing(
        primitives: &dyn ObsoletePrimitives,
        non_unique_name: &str,
        client_tag: &str,
        entity_specifics: &EntitySpecifics,
        creation_time: i64,
        last_modified_time: i64,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        Self::create_from_shared_specifics_for_testing(
            primitives,
            non_unique_name,
            client_tag,
            entity_specifics,
            creation_time,
            last_modified_time,
            SyncEntity_CollaborationMetadata::default(),
        )
    }

    /// `CreateFromSharedSpecificsForTesting`.
    pub fn create_from_shared_specifics_for_testing(
        primitives: &dyn ObsoletePrimitives,
        non_unique_name: &str,
        client_tag: &str,
        entity_specifics: &EntitySpecifics,
        creation_time: i64,
        last_modified_time: i64,
        collaboration_metadata: SyncEntity_CollaborationMetadata,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        let data_type = get_data_type_from_specifics(entity_specifics);
        let hash = ClientTagHash::from_unhashed(primitives, data_type, client_tag.as_bytes());
        // The hash is base64 text, which is ASCII, so the conversion keeps it.
        let client_tag_hash = String::from_utf8_lossy(hash.value()).into_owned();
        let id = create_id(data_type, &client_tag_hash, 0)?;
        Some(Box::new(Self::new(
            id,
            data_type,
            0,
            non_unique_name.to_owned(),
            client_tag_hash,
            entity_specifics,
            creation_time,
            last_modified_time,
            collaboration_metadata,
        )))
    }
}

impl LoopbackServerEntity for PersistentUniqueClientEntity {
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
        // The parent ID for this type of entity should always be its DataType's
        // root node.
        top_level_id(self.data_type(), 0).unwrap_or_default()
    }

    fn loopback_server_entity_type(&self) -> LoopbackServerEntity_Type {
        LoopbackServerEntity_Type::UNIQUE
    }

    fn serialize_as_proto(&self, proto: &mut SyncEntity) {
        self.serialize_base_proto_fields(proto);
        proto.client_tag_hash = Some(self.client_tag_hash.clone());
        proto.ctime = Some(self.creation_time);
        proto.mtime = Some(self.last_modified_time);
        if self.collaboration_metadata.collaboration_id.is_some() {
            proto.collaboration = Some(self.collaboration_metadata.clone());
        }
    }
}

#[cfg(test)]
mod tests;
