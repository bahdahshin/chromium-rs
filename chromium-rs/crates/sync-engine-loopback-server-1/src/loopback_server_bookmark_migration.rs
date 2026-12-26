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
