// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Permanent entities of the loopback server, such as the bookmark folders.
//!
//! Port of `persistent_permanent_entity.h` and `persistent_permanent_entity.cc`.

use chromium_proto::components::sync::protocol::{
    entity_specifics::EntitySpecifics, loopback_server::LoopbackServerEntity_Type,
    sync_entity::SyncEntity,
};
use components_sync_base_2::{
    add_default_field_value, data_type_to_debug_string, data_type_to_protocol_root_tag, DataType,
};

use crate::entity_id;
use crate::loopback_server_entity::{EntityBase, LoopbackServerEntity};

/// The parent tag of a top level entity, which is a child of the root.
const ROOT_PARENT_TAG: &str = "0";

/// A permanent entity of the loopback server. Its ID and tags are kept, so it
/// is never deleted.
#[derive(Clone, Debug, PartialEq)]
pub struct PersistentPermanentEntity {
    base: EntityBase,
    server_defined_unique_tag: String,
    parent_id: String,
}

impl PersistentPermanentEntity {
    /// The C++ constructor. The specifics are set from `specifics`.
    pub fn new(
        id: String,
        version: i64,
        data_type: DataType,
        name: String,
        parent_id: String,
        server_defined_unique_tag: String,
        specifics: EntitySpecifics,
    ) -> Self {
        let mut base = EntityBase::new(id, data_type, version, name);
        base.specifics = specifics;
        Self {
            base,
            server_defined_unique_tag,
            parent_id,
        }
    }

    /// `CreateNew`. `server_tag` must be globally unique. Returns `None` if the
    /// DataType is unspecified, a tag or name is empty, the parent tag is empty
    /// or is the root tag, or the ID cannot be made.
    pub fn create_new(
        data_type: DataType,
        server_tag: &str,
        name: &str,
        parent_server_tag: &str,
        migration_version: i32,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        if data_type == DataType::Unspecified {
            return None;
        }
        if server_tag.is_empty() || name.is_empty() {
            return None;
        }
        if parent_server_tag.is_empty() || parent_server_tag == ROOT_PARENT_TAG {
            return None;
        }
        let id = entity_id::create_id(data_type, server_tag, migration_version)?;
        let parent_id = entity_id::create_id(data_type, parent_server_tag, migration_version)?;
        let mut entity_specifics = EntitySpecifics::default();
        add_default_field_value(data_type, &mut entity_specifics);
        Some(Box::new(Self::new(
            id,
            0,
            data_type,
            name.to_string(),
            parent_id,
            server_tag.to_string(),
            entity_specifics,
        )))
    }

    /// `CreateTopLevel`. A top level entity has the root as its parent. Returns
    /// `None` if the DataType is unspecified or has no protocol root tag.
    pub fn create_top_level(data_type: DataType) -> Option<Box<dyn LoopbackServerEntity>> {
        if data_type == DataType::Unspecified {
            return None;
        }
        let server_tag = data_type_to_protocol_root_tag(data_type)?;
        let name = data_type_to_debug_string(data_type).to_string();
        let id = entity_id::top_level_id(data_type, 0)?;
        let mut entity_specifics = EntitySpecifics::default();
        add_default_field_value(data_type, &mut entity_specifics);
        Some(Box::new(Self::new(
            id,
            0,
            data_type,
            name,
            ROOT_PARENT_TAG.to_string(),
            server_tag,
            entity_specifics,
        )))
    }

    /// `CreateUpdatedNigoriEntity`. This only works for NIGORI entities, and
    /// keeps the ID, version, name and parent of `current_server_entity`.
    pub fn create_updated_nigori_entity(
        client_entity: &SyncEntity,
        current_server_entity: &dyn LoopbackServerEntity,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        let data_type = current_server_entity.data_type();
        if data_type != DataType::Nigori {
            return None;
        }
        let server_tag = data_type_to_protocol_root_tag(data_type)?;
        Some(Box::new(Self::new(
            current_server_entity.id().to_string(),
            current_server_entity.version(),
            data_type,
            current_server_entity.name().to_string(),
            current_server_entity.parent_id(),
            server_tag,
            client_entity.specifics().clone(),
        )))
    }
}

impl LoopbackServerEntity for PersistentPermanentEntity {
    fn base(&self) -> &EntityBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut EntityBase {
        &mut self.base
    }

    fn migrate_to_new_version_for_testing(&mut self, new_version: i32) {
        crate::loopback_server_entity::migrate_base_to_new_version_for_testing(
            &mut self.base,
            new_version,
        );
        let old_parent = self.parent_id.clone();
        if old_parent != ROOT_PARENT_TAG
            && entity_id::data_type_from_id(&old_parent) != DataType::Unspecified
        {
            let parent_inner = entity_id::inner_id_from_id(&old_parent);
            if let Some(new_parent) =
                entity_id::create_id(self.base.data_type, &parent_inner, new_version)
            {
                self.parent_id = new_parent;
            }
        }
    }

    fn requires_parent_id(&self) -> bool {
        true
    }

    fn parent_id(&self) -> String {
        self.parent_id.clone()
    }

    fn serialize_as_proto(&self, proto: &mut SyncEntity) {
        self.serialize_base_proto_fields(proto);
        proto.server_defined_unique_tag = Some(self.server_defined_unique_tag.clone());
    }

    fn loopback_server_entity_type(&self) -> LoopbackServerEntity_Type {
        LoopbackServerEntity_Type::PERMANENT
    }

    fn is_permanent(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_sync_base_2::get_specifics_field_number_from_data_type;

    const PREFERENCE_FIELD: i32 = 37702;

    #[test]
    fn create_new_checks_its_arguments() {
        assert!(PersistentPermanentEntity::create_new(
            DataType::Unspecified,
            "server_tag",
            "name",
            "parent_server_tag",
            0
        )
        .is_none());
        assert!(PersistentPermanentEntity::create_new(
            DataType::Preferences,
            "",
            "name",
            "parent_server_tag",
            0
        )
        .is_none());
        assert!(PersistentPermanentEntity::create_new(
            DataType::Preferences,
            "server_tag",
            "",
            "parent_server_tag",
            0
        )
        .is_none());
        assert!(PersistentPermanentEntity::create_new(
            DataType::Preferences,
            "server_tag",
            "name",
            "",
            0
        )
        .is_none());
        assert!(PersistentPermanentEntity::create_new(
            DataType::Preferences,
            "server_tag",
            "name",
            "0",
            0
        )
        .is_none());
        assert!(PersistentPermanentEntity::create_new(
            DataType::Preferences,
            "server_tag",
            "name",
            "parent_server_tag",
            0
        )
        .is_some());
    }

    #[test]
    fn create_new_gives_the_id_and_default_specifics() {
        let entity = PersistentPermanentEntity::create_new(
            DataType::Preferences,
            "server_tag",
            "name",
            "parent_server_tag",
            0,
        );
        let Some(entity) = entity else {
            panic!("the entity must be created");
        };
        assert_eq!(entity.id(), format!("{PREFERENCE_FIELD}_server_tag"));
        assert_eq!(
            entity.parent_id(),
            format!("{PREFERENCE_FIELD}_parent_server_tag")
        );
        assert!(entity.is_permanent());
        assert!(!entity.is_deleted());
        assert!(entity.specifics().has_preference());
    }

    #[test]
    fn create_top_level_checks_the_data_type() {
        assert!(PersistentPermanentEntity::create_top_level(DataType::Unspecified).is_none());
        let Some(entity) = PersistentPermanentEntity::create_top_level(DataType::Preferences)
        else {
            panic!("the top level entity must be created");
        };
        assert_eq!(
            entity.id(),
            format!("{PREFERENCE_FIELD}_google_chrome_preferences")
        );
        assert_eq!(entity.parent_id(), ROOT_PARENT_TAG);
    }

    #[test]
    fn create_updated_nigori_entity_only_for_nigori() {
        let client_entity = SyncEntity::default();
        let Some(preferences) = PersistentPermanentEntity::create_new(
            DataType::Preferences,
            "server_tag",
            "name",
            "parent_server_tag",
            0,
        ) else {
            panic!("the entity must be created");
        };
        assert!(PersistentPermanentEntity::create_updated_nigori_entity(
            &client_entity,
            preferences.as_ref()
        )
        .is_none());
        let Some(nigori) = PersistentPermanentEntity::create_new(
            DataType::Nigori,
            "server_tag",
            "name",
            "parent_server_tag",
            0,
        ) else {
            panic!("the entity must be created");
        };
        assert!(PersistentPermanentEntity::create_updated_nigori_entity(
            &client_entity,
            nigori.as_ref()
        )
        .is_some());
    }

    #[test]
    fn migration_moves_the_parent_too() {
        let mut entity = PersistentPermanentEntity::new(
            format!("{PREFERENCE_FIELD}_a"),
            5,
            DataType::Preferences,
            "name".to_string(),
            format!("{PREFERENCE_FIELD}_@1_b"),
            "a".to_string(),
            EntitySpecifics::default(),
        );
        entity.migrate_to_new_version_for_testing(3);
        assert_eq!(entity.id(), format!("{PREFERENCE_FIELD}_@3_a"));
        assert_eq!(entity.parent_id(), format!("{PREFERENCE_FIELD}_@3_b"));
        assert_eq!(entity.version(), 1);
    }

    #[test]
    fn root_parent_is_kept_on_migration() {
        let mut entity = PersistentPermanentEntity::new(
            format!("{PREFERENCE_FIELD}_a"),
            5,
            DataType::Preferences,
            "name".to_string(),
            ROOT_PARENT_TAG.to_string(),
            "a".to_string(),
            EntitySpecifics::default(),
        );
        entity.migrate_to_new_version_for_testing(2);
        assert_eq!(entity.parent_id(), ROOT_PARENT_TAG);
    }

    #[test]
    fn serialized_proto_has_the_tag_and_type() {
        let entity = PersistentPermanentEntity::new(
            format!("{PREFERENCE_FIELD}_a"),
            7,
            DataType::Preferences,
            "name".to_string(),
            ROOT_PARENT_TAG.to_string(),
            "a".to_string(),
            EntitySpecifics::default(),
        );
        let mut proto = SyncEntity::default();
        entity.serialize_as_proto(&mut proto);
        assert_eq!(proto.server_defined_unique_tag.as_deref(), Some("a"));
        assert_eq!(proto.version, Some(7));
        assert_eq!(proto.deleted, Some(false));
        assert_eq!(proto.parent_id_string.as_deref(), Some(ROOT_PARENT_TAG));
        assert_eq!(
            entity.loopback_server_entity_type(),
            LoopbackServerEntity_Type::PERMANENT
        );
        assert_eq!(
            get_specifics_field_number_from_data_type(DataType::Preferences),
            Some(PREFERENCE_FIELD)
        );
    }
}
