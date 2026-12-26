// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Bookmark entities of the loopback server.
//!
//! Port of `persistent_bookmark_entity.h` and `persistent_bookmark_entity.cc`.
//! A bookmark entity is non-deleted, created by a client, and not unique per
//! client account.

use chromium_proto::components::sync::protocol::{
    entity_specifics::EntitySpecifics, loopback_server::LoopbackServerEntity_Type,
    sync_entity::SyncEntity, unique_position::UniquePosition,
};
use components_sync_base_2::{get_data_type_from_specifics, DataType};

use crate::entity_id;
use crate::environment::LoopbackEnv;
use crate::loopback_server_entity::{
    migrate_base_to_new_version_for_testing, EntityBase, LoopbackServerEntity,
};
use crate::uuid_text;

/// The values of a [`PersistentBookmarkEntity`], as its constructor takes them.
#[derive(Clone, Debug, PartialEq)]
pub struct BookmarkFields {
    pub id: String,
    pub version: i64,
    pub name: String,
    pub originator_cache_guid: String,
    pub originator_client_item_id: String,
    pub client_tag_hash: String,
    pub unique_position: UniquePosition,
    pub specifics: EntitySpecifics,
    pub parent_id: String,
    pub creation_time: i64,
    pub last_modified_time: i64,
}

/// A bookmark on the loopback server.
#[derive(Clone, Debug, PartialEq)]
pub struct PersistentBookmarkEntity {
    base: EntityBase,
    // All member values have equivalent fields in SyncEntity.
    originator_cache_guid: String,
    originator_client_item_id: String,
    // Whether a client tag hash was provided upon *creation*, or an empty string
    // otherwise. Takes precedence over the two fields above when exposing the
    // entity in the protocol.
    client_tag_hash: String,
    unique_position: UniquePosition,
    parent_id: String,
    creation_time: i64,
    last_modified_time: i64,
}

/// Returns true if and only if `client_entity` is a bookmark.
fn is_bookmark(client_entity: &SyncEntity) -> bool {
    get_data_type_from_specifics(client_entity.specifics()) == DataType::Bookmarks
}

impl PersistentBookmarkEntity {
    /// The C++ constructor. The client tag hash must match the originator
    /// client item ID when both are set: that is a DCHECK in C++, and a
    /// debug assertion here.
    pub fn new(env: &dyn LoopbackEnv, fields: BookmarkFields) -> Self {
        if !fields.client_tag_hash.is_empty() && !fields.originator_client_item_id.is_empty() {
            // This relies technically on a well-behaving client, but verifying
            // here to avoid issues with Local Sync, which uses LoopbackServer.
            debug_assert_eq!(
                fields.client_tag_hash,
                env.client_tag_hash(DataType::Bookmarks, &fields.originator_client_item_id)
            );
        }
        let mut base = EntityBase::new(fields.id, DataType::Bookmarks, fields.version, fields.name);
        base.specifics = fields.specifics;
        Self {
            base,
            originator_cache_guid: fields.originator_cache_guid,
            originator_client_item_id: fields.originator_client_item_id,
            client_tag_hash: fields.client_tag_hash,
            unique_position: fields.unique_position,
            parent_id: fields.parent_id,
            creation_time: fields.creation_time,
            last_modified_time: fields.last_modified_time,
        }
    }

    /// `CreateNew`. Used only the first time that a specific bookmark is seen
    /// by the server. Returns `None` if the entity is not a bookmark, its ID is
    /// not a lowercase UUID, or the ID cannot be made.
    pub fn create_new(
        env: &dyn LoopbackEnv,
        client_entity: &SyncEntity,
        parent_id: &str,
        originator_cache_guid: &str,
        migration_version: i32,
    ) -> Option<Self> {
        if !is_bookmark(client_entity) {
            return None;
        }
        let originator_client_item_id = client_entity.id_string().to_string();
        uuid_text::parse_lowercase(&originator_client_item_id)?;
        let id = entity_id::create_id(
            DataType::Bookmarks,
            &originator_client_item_id,
            migration_version,
        )?;
        Some(Self::new(
            env,
            BookmarkFields {
                id,
                version: 0,
                name: client_entity.name().to_string(),
                originator_cache_guid: originator_cache_guid.to_string(),
                originator_client_item_id,
                client_tag_hash: client_entity.client_tag_hash().to_string(),
                unique_position: client_entity.unique_position().clone(),
                specifics: client_entity.specifics().clone(),
                parent_id: parent_id.to_string(),
                creation_time: client_entity.ctime(),
                last_modified_time: client_entity.mtime(),
            },
        ))
    }

    /// `CreateUpdatedVersion`. The server's current entity for this ID is
    /// passed in, because the client does not always send the complete entity.
    /// Returns `None` if the client version is 0 or the entity is not a bookmark.
    pub fn create_updated_version(
        env: &dyn LoopbackEnv,
        client_entity: &SyncEntity,
        current_server_entity: &dyn LoopbackServerEntity,
        parent_id: &str,
        updating_client_cache_guid: &str,
    ) -> Option<Self> {
        if client_entity.version() == 0 {
            return None;
        }
        if !is_bookmark(client_entity) {
            return None;
        }
        let (originator_cache_guid, originator_client_item_id, client_tag_hash) =
            if let Some(current_bookmark) = current_server_entity.as_bookmark_entity() {
                // Regular case (non-undeletion). The client tag provided by the
                // client in `client_entity` is ignored during non-creations
                // updates, since it's meant to be immutable.
                (
                    current_bookmark.originator_cache_guid.clone(),
                    current_bookmark.originator_client_item_id.clone(),
                    current_bookmark.client_tag_hash.clone(),
                )
            } else {
                // Handle undeletions (or unexpected non-bookmark server entities)
                // by replacing the entity using the committing client's metadata.
                // An undeletion is similar to a creation, so the client tag
                // provided by the client (if any) is honoured.
                (
                    updating_client_cache_guid.to_string(),
                    entity_id::inner_id_from_id(client_entity.id_string()),
                    client_entity.client_tag_hash().to_string(),
                )
            };
        // Using a version of 0 is okay here as it'll be updated before this
        // entity is actually saved.
        Some(Self::new(
            env,
            BookmarkFields {
                id: client_entity.id_string().to_string(),
                version: 0,
                name: client_entity.name().to_string(),
                originator_cache_guid,
                originator_client_item_id,
                client_tag_hash,
                unique_position: client_entity.unique_position().clone(),
                specifics: client_entity.specifics().clone(),
                parent_id: parent_id.to_string(),
                creation_time: client_entity.ctime(),
                last_modified_time: client_entity.mtime(),
            },
        ))
    }

    /// `CreateFromEntity`. Used when the persistent state is read back. Returns
    /// `None` if the entity is not a bookmark.
    pub fn create_from_entity(env: &dyn LoopbackEnv, client_entity: &SyncEntity) -> Option<Self> {
        if !is_bookmark(client_entity) {
            return None;
        }
        Some(Self::new(
            env,
            BookmarkFields {
                id: client_entity.id_string().to_string(),
                version: client_entity.version(),
                name: client_entity.name().to_string(),
                originator_cache_guid: client_entity.originator_cache_guid().to_string(),
                originator_client_item_id: client_entity.originator_client_item_id().to_string(),
                client_tag_hash: client_entity.client_tag_hash().to_string(),
                unique_position: client_entity.unique_position().clone(),
                specifics: client_entity.specifics().clone(),
                parent_id: client_entity.parent_id_string().to_string(),
                creation_time: client_entity.ctime(),
                last_modified_time: client_entity.mtime(),
            },
        ))
    }

    /// `SetParentId`.
    pub fn set_parent_id(&mut self, parent_id: &str) {
        self.parent_id = parent_id.to_string();
    }
}

impl LoopbackServerEntity for PersistentBookmarkEntity {
    fn base(&self) -> &EntityBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut EntityBase {
        &mut self.base
    }

    fn migrate_to_new_version_for_testing(&mut self, new_version: i32) {
        migrate_base_to_new_version_for_testing(&mut self.base, new_version);
        let old_parent = self.parent_id.clone();
        if old_parent != "0" && entity_id::data_type_from_id(&old_parent) != DataType::Unspecified {
            let parent_inner = entity_id::inner_id_from_id(&old_parent);
            if let Some(new_parent) =
                entity_id::create_id(self.base.data_type, &parent_inner, new_version)
            {
                self.parent_id = new_parent;
            }
        }
    }

    fn requires_parent_id(&self) -> bool {
        // Bookmarks are stored as a hierarchy. All bookmarks must have a parent
        // ID.
        true
    }

    fn parent_id(&self) -> String {
        self.parent_id.clone()
    }

    fn serialize_as_proto(&self, proto: &mut SyncEntity) {
        self.serialize_base_proto_fields(proto);
        if !self.client_tag_hash.is_empty() {
            proto.client_tag_hash = Some(self.client_tag_hash.clone());
        }
        proto.originator_cache_guid = Some(self.originator_cache_guid.clone());
        proto.originator_client_item_id = Some(self.originator_client_item_id.clone());
        proto.ctime = Some(self.creation_time);
        proto.mtime = Some(self.last_modified_time);
        proto.unique_position = Some(self.unique_position.clone());
    }

    fn loopback_server_entity_type(&self) -> LoopbackServerEntity_Type {
        LoopbackServerEntity_Type::BOOKMARK
    }

    fn as_bookmark_entity(&self) -> Option<&PersistentBookmarkEntity> {
        Some(self)
    }

    fn as_bookmark_entity_mut(&mut self) -> Option<&mut PersistentBookmarkEntity> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use chromium_proto::components::sync::protocol::{
        bookmark_specifics::BookmarkSpecifics,
        entity_specifics::EntitySpecifics_SpecificsVariantOneof as Variant,
        preference_specifics::PreferenceSpecifics,
    };

    use super::*;
    use crate::test_env::TestEnv;

    fn bookmark_entity(id: &str, version: i64) -> SyncEntity {
        SyncEntity {
            id_string: Some(id.to_string()),
            version: Some(version),
            specifics: Some(EntitySpecifics {
                specifics_variant: Some(Variant::Bookmark(BookmarkSpecifics::default())),
                ..EntitySpecifics::default()
            }),
            ..SyncEntity::default()
        }
    }

    fn preference_entity(id: &str) -> SyncEntity {
        SyncEntity {
            id_string: Some(id.to_string()),
            specifics: Some(EntitySpecifics {
                specifics_variant: Some(Variant::Preference(PreferenceSpecifics::default())),
                ..EntitySpecifics::default()
            }),
            ..SyncEntity::default()
        }
    }

    #[test]
    fn create_new() {
        let env = TestEnv::new();
        let id = env.random_uuid_v4();
        assert!(PersistentBookmarkEntity::create_new(
            &env,
            &preference_entity(&id),
            "parent_id",
            "client_guid",
            0
        )
        .is_none());
        assert!(PersistentBookmarkEntity::create_new(
            &env,
            &bookmark_entity(&id, 0),
            "parent_id",
            "client_guid",
            0
        )
        .is_some());
    }

    #[test]
    fn create_updated_version() {
        let env = TestEnv::new();
        let id = format!("32904_{}", env.random_uuid_v4());
        let mut client_entity = bookmark_entity(&id, 0);
        let Some(server_entity) =
            PersistentBookmarkEntity::create_from_entity(&env, &client_entity)
        else {
            panic!("the server entity must be created");
        };
        assert!(server_entity.as_bookmark_entity().is_some());

        // Fails since there's no version.
        assert!(PersistentBookmarkEntity::create_updated_version(
            &env,
            &client_entity,
            &server_entity,
            "parent_id",
            "updating_guid"
        )
        .is_none());

        // And now succeeds that we have a version.
        client_entity.version = Some(1);
        assert!(PersistentBookmarkEntity::create_updated_version(
            &env,
            &client_entity,
            &server_entity,
            "parent_id",
            "updating_guid"
        )
        .is_some());

        // Succeeds when the existing server entity is not a bookmark entity
        // (e.g. a tombstone or unexpected non-bookmark entity), replacing it
        // using the committing client's metadata without downcasting. The
        // non-bookmark entity is a unique client entity from the environment,
        // since PersistentUniqueClientEntity is not ported here.
        let non_bookmark_source = SyncEntity {
            name: Some("non_unique_name".to_string()),
            client_tag_hash: Some("client_tag".to_string()),
            specifics: Some(EntitySpecifics {
                specifics_variant: Some(Variant::Preference(PreferenceSpecifics::default())),
                ..EntitySpecifics::default()
            }),
            ..SyncEntity::default()
        };
        let Some(non_bookmark_server_entity) =
            env.unique_client_from_entity(&non_bookmark_source, 0)
        else {
            panic!("the non-bookmark server entity must be created");
        };
        assert!(non_bookmark_server_entity.as_bookmark_entity().is_none());
        let Some(replaced_entity) = PersistentBookmarkEntity::create_updated_version(
            &env,
            &client_entity,
            non_bookmark_server_entity.as_ref(),
            "parent_id",
            "updating_guid",
        ) else {
            panic!("a non-bookmark server entity must be replaced");
        };
        assert_eq!(replaced_entity.originator_cache_guid, "updating_guid");

        // Fails when client_entity is not actually a bookmark.
        let preference = SyncEntity {
            specifics: Some(EntitySpecifics {
                specifics_variant: Some(Variant::Preference(PreferenceSpecifics::default())),
                ..EntitySpecifics::default()
            }),
            ..client_entity.clone()
        };
        assert!(PersistentBookmarkEntity::create_updated_version(
            &env,
            &preference,
            &server_entity,
            "parent_id",
            "updating_guid"
        )
        .is_none());
    }

    #[test]
    fn create_from_entity() {
        let env = TestEnv::new();
        let id = env.random_uuid_v4();
        assert!(
            PersistentBookmarkEntity::create_from_entity(&env, &preference_entity(&id)).is_none()
        );
        assert!(
            PersistentBookmarkEntity::create_from_entity(&env, &bookmark_entity(&id, 0)).is_some()
        );
    }
}
