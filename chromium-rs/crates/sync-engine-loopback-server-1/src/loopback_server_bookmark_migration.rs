// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Migration of legacy bookmark entities of the loopback server.
//!
//! Port of `loopback_server_bookmark_migration.h` and `.cc`.

use chromium_proto::components::sync::protocol::{
    bookmark_specifics::{BookmarkSpecifics, BookmarkSpecifics_Type},
    entity_specifics::EntitySpecifics_SpecificsVariantOneof as Variant,
    loopback_server::{
        LoopbackServerEntity as ProtoEntity, LoopbackServerEntity_Type, LoopbackServerProto,
    },
    sync_entity::SyncEntity,
    unique_position::UniquePosition,
};
use components_sync_base_2::{get_data_type_from_specifics_field_number, DataType};

use crate::entity_id;
use crate::environment::LoopbackEnv;
use crate::uuid_text;

/// The GUID of the "Other Bookmarks" folder, used as the parent of a legacy
/// bookmark that has no `parent_guid`.
const OTHER_BOOKMARKS_FOLDER_UUID: &str = "82b081ec-3dd3-529c-8475-ab6c344590dd";

/// `DetermineBookmarkUuid`: the GUID of a legacy entity. Falls back to a
/// random UUID, which the C++ code does for corrupt data.
fn determine_bookmark_uuid(env: &dyn LoopbackEnv, entity: &SyncEntity) -> String {
    if let Some(uuid) = uuid_text::parse_lowercase(entity.specifics().bookmark().guid()) {
        return uuid;
    }
    // `LoopbackServer` was introduced in M57+, after `originator_client_item_id`
    // was standardized to be a lowercase UUID in M52.
    if let Some(uuid) =
        uuid_text::parse_case_insensitive_lowercase(entity.originator_client_item_id())
    {
        return uuid;
    }
    // Fallback case, although expected to be reachable only upon data
    // corruption.
    env.random_uuid_v4()
}

/// `DetermineUniquePosition`: the position of a legacy bookmark. A valid
/// position from the bookmark specifics wins, then the entity's position, and
/// then a new initial position is made.
fn determine_unique_position(env: &dyn LoopbackEnv, entity: &SyncEntity) -> UniquePosition {
    if let Some(position) =
        env.valid_unique_position(entity.specifics().bookmark().unique_position())
    {
        return position;
    }
    if let Some(position) = env.valid_unique_position(entity.unique_position()) {
        return position;
    }
    env.random_initial_unique_position()
}

/// Stores `bookmark` as the bookmark variant of the entity's specifics, which is
/// what `mutable_bookmark()` in the C++ code gives. Other variants are replaced.
fn set_bookmark(entity: &mut SyncEntity, bookmark: BookmarkSpecifics) {
    let mut specifics = entity.specifics().clone();
    specifics.specifics_variant = Some(Variant::Bookmark(bookmark));
    entity.specifics = Some(specifics);
}

/// `PopulateModernBookmarkSpecifics`.
fn populate_modern_bookmark_specifics(env: &dyn LoopbackEnv, uuid: &str, entity: &mut SyncEntity) {
    // For encrypted entities, BookmarkSpecifics are opaque inside
    // `specifics().encrypted()` and are assumed to already contain modern
    // fields. Do not populate unencrypted fields in `specifics().bookmark()`.
    if entity.specifics().has_encrypted() {
        return;
    }
    let mut bookmark = entity.specifics().bookmark().clone();
    // Infer folderness from the presence of `url` in `BookmarkSpecifics`
    // (populated if and only if the bookmark is a URL). This avoids relying on
    // `SyncEntity.folder` and guarantees `type` is never `UNSPECIFIED` or set to
    // `URL` without a `url` field.
    bookmark.r#type = Some(if bookmark.url.is_some() {
        BookmarkSpecifics_Type::URL
    } else {
        BookmarkSpecifics_Type::FOLDER
    });
    if bookmark.legacy_canonicalized_title.is_none() {
        bookmark.legacy_canonicalized_title = Some(match &bookmark.full_title {
            Some(full_title) => full_title.clone(),
            None => entity.name().to_string(),
        });
    }
    if bookmark.full_title.is_none() {
        bookmark.full_title = bookmark.legacy_canonicalized_title.clone();
    }
    // The unique position is determined from the entity as it is now, so the
    // bookmark is stored first.
    set_bookmark(entity, bookmark.clone());
    bookmark.unique_position = Some(determine_unique_position(env, entity));
    if uuid_text::parse_lowercase(bookmark.parent_guid()).is_none() {
        // Fallback mechanism that shouldn't be exercised in normal
        // circumstances, as all bookmarks should have already been reuploaded
        // with `parent_guid` populated in specifics.
        bookmark.parent_guid = Some(OTHER_BOOKMARKS_FOLDER_UUID.to_string());
    }
    bookmark.guid = Some(uuid.to_string());
    set_bookmark(entity, bookmark);
}

/// `MigrateBookmarkEntity`.
fn migrate_bookmark_entity(env: &dyn LoopbackEnv, server_entity: &mut ProtoEntity) {
    let entity = server_entity.entity.get_or_insert_with(SyncEntity::default);
    let uuid = determine_bookmark_uuid(env, entity);
    let client_tag_hash = env.client_tag_hash(DataType::Bookmarks, &uuid);
    entity.client_tag_hash = Some(client_tag_hash.clone());
    populate_modern_bookmark_specifics(env, &uuid, entity);
    if let Some(id) = entity_id::create_id(DataType::Bookmarks, &client_tag_hash, 0) {
        entity.id_string = Some(id);
    }
    entity.parent_id_string = None;
    entity.unique_position = None;
    entity.folder = None;
    entity.originator_cache_guid = None;
    entity.originator_client_item_id = None;
    server_entity.r#type = Some(LoopbackServerEntity_Type::UNIQUE);
}

/// `MigrateBookmarkTombstoneIfApplicable`. A tombstone of a bookmark that
/// cannot be given a tag is left as it is.
fn migrate_bookmark_tombstone_if_applicable(
    env: &dyn LoopbackEnv,
    server_entity: &mut ProtoEntity,
) {
    let entity = server_entity.entity.get_or_insert_with(SyncEntity::default);
    let data_type = match server_entity.data_type {
        Some(field_number) => get_data_type_from_specifics_field_number(field_number as i32),
        None => entity_id::data_type_from_id(entity.id_string()),
    };
    if data_type != DataType::Bookmarks {
        return;
    }
    let inner_id = entity_id::inner_id_from_id(entity.id_string());
    let client_tag_hash = if !entity.client_tag_hash().is_empty() {
        entity.client_tag_hash().to_string()
    } else if let Some(uuid) = uuid_text::parse_case_insensitive_lowercase(&inner_id) {
        env.client_tag_hash(DataType::Bookmarks, &uuid)
    } else {
        // Unexpected corrupt tombstone ID; leave the entity untouched.
        return;
    };
    entity.client_tag_hash = Some(client_tag_hash.clone());
    if let Some(id) = entity_id::create_id(DataType::Bookmarks, &client_tag_hash, 0) {
        entity.id_string = Some(id);
    }
}

/// Migrates legacy bookmark entities and tombstones in `proto` to the modern
/// schema: the client tag hash is populated, the IDs become deterministic, and
/// the specifics are normalized. The store birthday changes, so that clients
/// reset their local state and download the migrated entities.
pub fn migrate_loopback_server_legacy_bookmarks(
    env: &dyn LoopbackEnv,
    proto: &mut LoopbackServerProto,
) {
    for server_entity in proto.entities.iter_mut() {
        let entity_type = server_entity.r#type();
        if entity_type == LoopbackServerEntity_Type::BOOKMARK {
            migrate_bookmark_entity(env, server_entity);
        } else if entity_type == LoopbackServerEntity_Type::TOMBSTONE {
            migrate_bookmark_tombstone_if_applicable(env, server_entity);
        }
    }
    // Bump the store birthday so that any existing syncing clients receive
    // NOT_MY_BIRTHDAY, reset their local sync state, and download the migrated
    // entities cleanly.
    let mut new_birthday = env.now_millis();
    if new_birthday == proto.store_birthday() {
        new_birthday += 1;
    }
    proto.store_birthday = Some(new_birthday);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity_id;
    use crate::test_env::TestEnv;
    use chromium_proto::components::sync::protocol::{
        bookmark_specifics::BookmarkSpecifics,
        encryption::EncryptedData,
        entity_specifics::{EntitySpecifics, EntitySpecifics_SpecificsVariantOneof as Variant},
        loopback_server::LoopbackServerEntity as ProtoEntity,
    };
    use components_sync_base_2::get_specifics_field_number_from_data_type;

    /// `UniquePosition::kSuffixLength`.
    const SUFFIX_LENGTH: usize = 28;

    fn bookmark_specifics_entity(entity: &mut SyncEntity) -> &mut BookmarkSpecifics {
        let specifics = entity
            .specifics
            .get_or_insert_with(EntitySpecifics::default);
        specifics.specifics_variant = Some(Variant::Bookmark(BookmarkSpecifics::default()));
        match &mut specifics.specifics_variant {
            Some(Variant::Bookmark(bookmark)) => bookmark,
            _ => unreachable!("the variant was set just above"),
        }
    }

    #[test]
    fn should_migrate_legacy_bookmark_entities_and_tombstones() {
        let env = TestEnv::new();
        let mut proto = LoopbackServerProto {
            version: Some(1),
            store_birthday: Some(12345),
            last_version_assigned: Some(100),
            ..LoopbackServerProto::default()
        };

        let folder_guid = env.random_uuid_v4();
        let bookmark_guid = env.random_uuid_v4();
        let deleted_guid = env.random_uuid_v4();

        // 1. Permanent bookmark bar folder.
        let mut bar_sync = SyncEntity {
            id_string: Some("32904_bookmark_bar".to_string()),
            server_defined_unique_tag: Some("bookmark_bar".to_string()),
            parent_id_string: Some("32904_google_chrome_bookmarks".to_string()),
            name: Some("Bookmark Bar".to_string()),
            version: Some(1),
            ..SyncEntity::default()
        };
        bookmark_specifics_entity(&mut bar_sync);
        proto.entities.push(ProtoEntity {
            r#type: Some(LoopbackServerEntity_Type::PERMANENT),
            entity: Some(bar_sync),
            ..ProtoEntity::default()
        });

        // 2. Legacy bookmark folder without `parent_guid` in specifics (tests
        // fallback to `kOtherBookmarksFolderUuid`).
        let mut folder_sync = SyncEntity {
            id_string: Some(format!("32904_{folder_guid}")),
            version: Some(10),
            name: Some("Folder 1".to_string()),
            folder: Some(true),
            parent_id_string: Some("32904_bookmark_bar".to_string()),
            originator_cache_guid: Some("legacy_cache_guid".to_string()),
            originator_client_item_id: Some(folder_guid.clone()),
            unique_position: Some(UniquePosition {
                value: Some(vec![b'a'; SUFFIX_LENGTH]),
                ..UniquePosition::default()
            }),
            ..SyncEntity::default()
        };
        bookmark_specifics_entity(&mut folder_sync);
        proto.entities.push(ProtoEntity {
            r#type: Some(LoopbackServerEntity_Type::BOOKMARK),
            entity: Some(folder_sync),
            ..ProtoEntity::default()
        });

        // 3. Legacy bookmark inside the folder with `parent_guid` already
        // populated in specifics (preserved during migration).
        let mut bookmark_sync = SyncEntity {
            id_string: Some(format!("32904_{bookmark_guid}")),
            version: Some(20),
            name: Some("URL 1".to_string()),
            folder: Some(false),
            parent_id_string: Some(format!("32904_{folder_guid}")),
            originator_cache_guid: Some("legacy_cache_guid".to_string()),
            originator_client_item_id: Some(bookmark_guid.clone()),
            unique_position: Some(env.random_initial_unique_position()),
            ..SyncEntity::default()
        };
        {
            let bookmark = bookmark_specifics_entity(&mut bookmark_sync);
            bookmark.url = Some("https://google.com/".to_string());
            bookmark.parent_guid = Some(folder_guid.clone());
        }
        proto.entities.push(ProtoEntity {
            r#type: Some(LoopbackServerEntity_Type::BOOKMARK),
            entity: Some(bookmark_sync),
            ..ProtoEntity::default()
        });

        // 4. Legacy deleted tombstone entity.
        let tombstone_sync = SyncEntity {
            id_string: Some(format!("32904_{deleted_guid}")),
            deleted: Some(true),
            version: Some(30),
            ..SyncEntity::default()
        };
        proto.entities.push(ProtoEntity {
            r#type: Some(LoopbackServerEntity_Type::TOMBSTONE),
            data_type: get_specifics_field_number_from_data_type(DataType::Bookmarks)
                .map(i64::from),
            entity: Some(tombstone_sync),
            ..ProtoEntity::default()
        });

        migrate_loopback_server_legacy_bookmarks(&env, &mut proto);

        // Store birthday should be bumped.
        assert_ne!(12345, proto.store_birthday());

        let expected_folder_tag_hash = env.client_tag_hash(DataType::Bookmarks, &folder_guid);
        let expected_bookmark_tag_hash = env.client_tag_hash(DataType::Bookmarks, &bookmark_guid);
        let expected_deleted_tag_hash = env.client_tag_hash(DataType::Bookmarks, &deleted_guid);

        let expected_folder_id =
            entity_id::create_id(DataType::Bookmarks, &expected_folder_tag_hash, 0).unwrap();
        let expected_bookmark_id =
            entity_id::create_id(DataType::Bookmarks, &expected_bookmark_tag_hash, 0).unwrap();
        let expected_deleted_id =
            entity_id::create_id(DataType::Bookmarks, &expected_deleted_tag_hash, 0).unwrap();

        // Verify migrated folder entity.
        assert_eq!(
            LoopbackServerEntity_Type::UNIQUE,
            proto.entities[1].r#type()
        );
        let migrated_folder = proto.entities[1].entity();
        assert_eq!(expected_folder_id, migrated_folder.id_string());
        assert_eq!(expected_folder_tag_hash, migrated_folder.client_tag_hash());
        assert!(!migrated_folder.has_parent_id_string());
        assert!(!migrated_folder.has_unique_position());
        assert!(!migrated_folder.has_folder());
        assert!(migrated_folder.originator_cache_guid().is_empty());
        assert!(migrated_folder.originator_client_item_id().is_empty());
        assert_eq!(folder_guid, migrated_folder.specifics().bookmark().guid());
        assert_eq!(
            "Folder 1",
            migrated_folder
                .specifics()
                .bookmark()
                .legacy_canonicalized_title()
        );
        assert_eq!(
            "Folder 1",
            migrated_folder.specifics().bookmark().full_title()
        );
        assert_eq!(
            OTHER_BOOKMARKS_FOLDER_UUID,
            migrated_folder.specifics().bookmark().parent_guid()
        );
        assert_eq!(
            BookmarkSpecifics_Type::FOLDER,
            migrated_folder.specifics().bookmark().r#type()
        );
        assert!(migrated_folder.specifics().bookmark().has_unique_position());
        // The encoding of the position (no value, compressed form, validity) is
        // checked by UniquePosition, which this crate takes through LoopbackEnv.

        // Verify migrated bookmark entity.
        assert_eq!(
            LoopbackServerEntity_Type::UNIQUE,
            proto.entities[2].r#type()
        );
        let migrated_bookmark = proto.entities[2].entity();
        assert_eq!(expected_bookmark_id, migrated_bookmark.id_string());
        assert_eq!(
            expected_bookmark_tag_hash,
            migrated_bookmark.client_tag_hash()
        );
        assert!(!migrated_bookmark.has_parent_id_string());
        assert!(!migrated_bookmark.has_unique_position());
        assert!(!migrated_bookmark.has_folder());
        assert!(migrated_bookmark.originator_cache_guid().is_empty());
        assert!(migrated_bookmark.originator_client_item_id().is_empty());
        assert_eq!(
            bookmark_guid,
            migrated_bookmark.specifics().bookmark().guid()
        );
        assert_eq!(
            "URL 1",
            migrated_bookmark
                .specifics()
                .bookmark()
                .legacy_canonicalized_title()
        );
        assert_eq!(
            "URL 1",
            migrated_bookmark.specifics().bookmark().full_title()
        );
        assert_eq!(
            folder_guid,
            migrated_bookmark.specifics().bookmark().parent_guid()
        );
        assert_eq!(
            BookmarkSpecifics_Type::URL,
            migrated_bookmark.specifics().bookmark().r#type()
        );
        assert_eq!(
            "https://google.com/",
            migrated_bookmark.specifics().bookmark().url()
        );

        // Verify migrated tombstone entity.
        assert_eq!(
            LoopbackServerEntity_Type::TOMBSTONE,
            proto.entities[3].r#type()
        );
        let migrated_tombstone = proto.entities[3].entity();
        assert_eq!(expected_deleted_id, migrated_tombstone.id_string());
        assert_eq!(
            expected_deleted_tag_hash,
            migrated_tombstone.client_tag_hash()
        );
    }

    #[test]
    fn should_migrate_encrypted_legacy_bookmark_entity() {
        let env = TestEnv::new();
        let mut proto = LoopbackServerProto {
            version: Some(1),
            store_birthday: Some(12345),
            last_version_assigned: Some(100),
            ..LoopbackServerProto::default()
        };

        let bookmark_guid = env.random_uuid_v4();

        let mut bookmark_sync = SyncEntity {
            id_string: Some(format!("32904_{bookmark_guid}")),
            version: Some(20),
            name: Some("encrypted".to_string()),
            folder: Some(true),
            parent_id_string: Some("32904_bookmark_bar".to_string()),
            originator_cache_guid: Some("legacy_cache_guid".to_string()),
            originator_client_item_id: Some(bookmark_guid.clone()),
            ..SyncEntity::default()
        };
        bookmark_specifics_entity(&mut bookmark_sync);
        bookmark_sync
            .specifics
            .get_or_insert_with(EntitySpecifics::default)
            .encrypted = Some(EncryptedData {
            key_name: Some("key1".to_string()),
            blob: Some("ciphertext".to_string()),
            ..EncryptedData::default()
        });
        proto.entities.push(ProtoEntity {
            r#type: Some(LoopbackServerEntity_Type::BOOKMARK),
            entity: Some(bookmark_sync),
            ..ProtoEntity::default()
        });

        migrate_loopback_server_legacy_bookmarks(&env, &mut proto);

        let expected_tag_hash = env.client_tag_hash(DataType::Bookmarks, &bookmark_guid);
        let expected_id = entity_id::create_id(DataType::Bookmarks, &expected_tag_hash, 0).unwrap();

        assert_eq!(
            LoopbackServerEntity_Type::UNIQUE,
            proto.entities[0].r#type()
        );
        let migrated_bookmark = proto.entities[0].entity();
        assert_eq!(expected_id, migrated_bookmark.id_string());
        assert_eq!(expected_tag_hash, migrated_bookmark.client_tag_hash());
        assert!(!migrated_bookmark.has_folder());
        assert!(migrated_bookmark.originator_cache_guid().is_empty());
        assert!(migrated_bookmark.originator_client_item_id().is_empty());
        assert_eq!(
            "ciphertext",
            migrated_bookmark.specifics().encrypted().blob()
        );
        assert!(!migrated_bookmark.specifics().bookmark().has_guid());
        assert!(!migrated_bookmark.specifics().bookmark().has_parent_guid());
        assert!(!migrated_bookmark.specifics().bookmark().has_type());
    }
}
