// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The representation of a Sync entity for the loopback server.
//!
//! Port of `loopback_server_entity.h` and `loopback_server_entity.cc`. The C++
//! base class becomes the trait [`LoopbackServerEntity`], whose common state is
//! in [`EntityBase`]. The ID functions are in [`crate::entity_id`].

use chromium_proto::components::sync::protocol::{
    entity_specifics::EntitySpecifics,
    loopback_server::{
        LoopbackServerEntity as LoopbackServerEntityProto, LoopbackServerEntity_Type,
    },
    sync_entity::SyncEntity,
};
use components_sync_base_2::{get_data_type_from_specifics, is_real_data_type, DataType};

use crate::entity_id;
use crate::environment::LoopbackEnv;
use crate::persistent_bookmark_entity::PersistentBookmarkEntity;
use crate::persistent_permanent_entity::PersistentPermanentEntity;

/// The state that every entity has: `id_`, `data_type_`, `version_`, `name_`
/// and `specifics_` in C++.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityBase {
    pub id: String,
    pub data_type: DataType,
    pub version: i64,
    pub name: String,
    pub specifics: EntitySpecifics,
}

impl EntityBase {
    /// The C++ constructor of `LoopbackServerEntity`. The specifics start empty.
    pub fn new(id: String, data_type: DataType, version: i64, name: String) -> Self {
        Self {
            id,
            data_type,
            version,
            name,
            specifics: EntitySpecifics::default(),
        }
    }
}

/// `LoopbackServerEntity::MigrateToNewVersionForTesting`, which is the base
/// class part: the ID moves to `new_version`, and the entity version becomes 1.
/// Start with entity version 1 (not to be confused with the migration version,
/// which is `new_version`). This mimics MIGRATION_DONE causing the server
/// versions to decrease.
pub fn migrate_base_to_new_version_for_testing(base: &mut EntityBase, new_version: i32) {
    if let Some(id) = entity_id::migrate_id(base.data_type, &base.id, new_version) {
        base.id = id;
    }
    base.version = 1;
}

/// A Sync entity on the loopback server. The C++ class is abstract, and its
/// subclasses are the persistent entity types.
pub trait LoopbackServerEntity {
    /// The state shared by all entities.
    fn base(&self) -> &EntityBase;

    /// The state shared by all entities, for changes.
    fn base_mut(&mut self) -> &mut EntityBase;

    /// Whether the protocol needs a parent ID for this entity.
    fn requires_parent_id(&self) -> bool;

    /// The parent ID, which is empty if the entity has none.
    fn parent_id(&self) -> String;

    /// Writes the entity into `proto`, as the sync protocol sends it.
    fn serialize_as_proto(&self, proto: &mut SyncEntity);

    /// The type of entity, as the persistent state stores it.
    fn loopback_server_entity_type(&self) -> LoopbackServerEntity_Type;

    /// Whether the entity is a tombstone.
    fn is_deleted(&self) -> bool {
        false
    }

    /// Whether the entity is a permanent folder.
    fn is_permanent(&self) -> bool {
        false
    }

    /// The entity as a bookmark, or `None`.
    fn as_bookmark_entity(&self) -> Option<&PersistentBookmarkEntity> {
        None
    }

    /// The entity as a bookmark, for changes, or `None`.
    fn as_bookmark_entity_mut(&mut self) -> Option<&mut PersistentBookmarkEntity> {
        None
    }

    /// Moves the entity to a new migration version. Subclasses that have more
    /// IDs to change override this, and call [`migrate_base_to_new_version_for_testing`].
    fn migrate_to_new_version_for_testing(&mut self, new_version: i32) {
        migrate_base_to_new_version_for_testing(self.base_mut(), new_version);
    }

    /// The entity's ID.
    fn id(&self) -> &str {
        &self.base().id
    }

    /// The DataType that categorizes this entity.
    fn data_type(&self) -> DataType {
        self.base().data_type
    }

    /// The version of this entity.
    fn version(&self) -> i64 {
        self.base().version
    }

    /// `SetVersion`.
    fn set_version(&mut self, version: i64) {
        self.base_mut().version = version;
    }

    /// The name of the entity.
    fn name(&self) -> &str {
        &self.base().name
    }

    /// `SetName`.
    fn set_name(&mut self, name: &str) {
        self.base_mut().name = name.to_string();
    }

    /// `SetSpecifics`: replaces the EntitySpecifics. Used to mimic a client
    /// commit.
    fn set_specifics(&mut self, updated_specifics: &EntitySpecifics) {
        self.base_mut().specifics = updated_specifics.clone();
    }

    /// `GetSpecifics`: a copy of the EntitySpecifics.
    fn specifics(&self) -> EntitySpecifics {
        self.base().specifics.clone()
    }

    /// `SerializeBaseProtoFields`: the fields that every entity writes.
    fn serialize_base_proto_fields(&self, sync_entity: &mut SyncEntity) {
        sync_entity.specifics = Some(self.base().specifics.clone());
        sync_entity.id_string = Some(self.id().to_string());
        sync_entity.version = Some(self.version());
        sync_entity.name = Some(self.name().to_string());
        sync_entity.deleted = Some(self.is_deleted());
        if self.requires_parent_id() {
            sync_entity.parent_id_string = Some(self.parent_id());
        }
    }

    /// `SerializeAsLoopbackServerEntity`: the entity with its type and
    /// DataType, as the persistent state stores it.
    fn serialize_as_loopback_server_entity(&self, entity: &mut LoopbackServerEntityProto) {
        entity.r#type = Some(self.loopback_server_entity_type());
        entity.data_type = Some(self.data_type() as i64);
        self.serialize_as_proto(entity.entity.get_or_insert_with(SyncEntity::default));
    }
}

/// `LoopbackServerEntity::CreateEntityFromProto`. Returns `None` for an
/// unknown type, where the C++ code hits `NOTREACHED`, and for a permanent
/// entity whose DataType is not real.
pub fn create_entity_from_proto(
    env: &dyn LoopbackEnv,
    entity: &LoopbackServerEntityProto,
) -> Option<Box<dyn LoopbackServerEntity>> {
    let entity_type = entity.r#type();
    let sync_entity = entity.entity();
    if entity_type == LoopbackServerEntity_Type::TOMBSTONE {
        env.tombstone_from_entity(sync_entity)
    } else if entity_type == LoopbackServerEntity_Type::PERMANENT {
        let data_type = get_data_type_from_specifics(sync_entity.specifics());
        if !is_real_data_type(data_type) {
            return None;
        }
        Some(Box::new(PersistentPermanentEntity::new(
            sync_entity.id_string().to_string(),
            sync_entity.version(),
            data_type,
            sync_entity.name().to_string(),
            sync_entity.parent_id_string().to_string(),
            sync_entity.server_defined_unique_tag().to_string(),
            sync_entity.specifics().clone(),
        )))
    } else if entity_type == LoopbackServerEntity_Type::BOOKMARK {
        PersistentBookmarkEntity::create_from_entity(env, sync_entity)
            .map(|bookmark| Box::new(bookmark) as Box<dyn LoopbackServerEntity>)
    } else if entity_type == LoopbackServerEntity_Type::UNIQUE {
        env.unique_client_from_entity(sync_entity, 0)
    } else {
        None
    }
}
