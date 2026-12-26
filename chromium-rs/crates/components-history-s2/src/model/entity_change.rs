// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/model/entity_change.{h,cc}`.

use components_sync_s5::entity_data::EntityData;

/// `syncer::EntityChange::ChangeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeType {
    /// `ACTION_ADD`.
    Add,
    /// `ACTION_UPDATE`.
    Update,
    /// `ACTION_DELETE`.
    Delete,
}

/// `syncer::EntityChange`: a change to one entity, from the model side.
#[derive(Debug)]
pub struct EntityChange {
    storage_key: String,
    change_type: ChangeType,
    is_deleted_collaboration_membership: bool,
    data: EntityData,
}

/// `syncer::EntityChangeList`.
pub type EntityChangeList = Vec<Box<EntityChange>>;

impl EntityChange {
    /// `EntityChange::CreateAdd()`.
    ///
    /// `storage_key` may be empty, for data types where
    /// `DataTypeSyncBridge::SupportsGetStorageKey()` returns false.
    pub fn create_add(storage_key: &str, data: EntityData) -> Box<EntityChange> {
        Box::new(Self::new(storage_key, ChangeType::Add, data))
    }

    /// `EntityChange::CreateUpdate()`.
    pub fn create_update(storage_key: &str, data: EntityData) -> Box<EntityChange> {
        Box::new(Self::new(storage_key, ChangeType::Update, data))
    }

    /// `EntityChange::CreateDelete()`.
    pub fn create_delete(storage_key: &str, data: EntityData) -> Box<EntityChange> {
        Box::new(Self::new(storage_key, ChangeType::Delete, data))
    }

    /// `EntityChange::CreateDeletedCollaborationMembership()`. The data is
    /// `EntityData()`, because this is not a remote entity update.
    pub fn create_deleted_collaboration_membership(storage_key: &str) -> Box<EntityChange> {
        let mut entity_change = Self::create_delete(storage_key, EntityData::new());
        entity_change.is_deleted_collaboration_membership = true;
        entity_change
    }

    fn new(storage_key: &str, change_type: ChangeType, data: EntityData) -> Self {
        Self {
            storage_key: storage_key.to_owned(),
            change_type,
            is_deleted_collaboration_membership: false,
            data,
        }
    }

    /// `storage_key()`.
    pub fn storage_key(&self) -> &str {
        &self.storage_key
    }

    /// `type()`. The name is `change_type` because `type` is a Rust keyword.
    pub fn change_type(&self) -> ChangeType {
        self.change_type
    }

    /// `data()`.
    pub fn data(&self) -> &EntityData {
        &self.data
    }

    /// `is_deleted_collaboration_membership()`. It is only true for
    /// `ChangeType::Delete`.
    pub fn is_deleted_collaboration_membership(&self) -> bool {
        self.is_deleted_collaboration_membership
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_add_keeps_key_type_and_data() {
        let mut data = EntityData::new();
        data.name = "entity".to_owned();
        let change = EntityChange::create_add("key", data);
        assert_eq!(change.storage_key(), "key");
        assert_eq!(change.change_type(), ChangeType::Add);
        assert_eq!(change.data().name, "entity");
        assert!(!change.is_deleted_collaboration_membership());
    }

    #[test]
    fn create_update_and_delete_set_their_types() {
        assert_eq!(
            EntityChange::create_update("", EntityData::new()).change_type(),
            ChangeType::Update
        );
        assert_eq!(
            EntityChange::create_delete("", EntityData::new()).change_type(),
            ChangeType::Delete
        );
    }

    #[test]
    fn deleted_collaboration_membership_is_a_delete() {
        let change = EntityChange::create_deleted_collaboration_membership("member");
        assert_eq!(change.storage_key(), "member");
        assert_eq!(change.change_type(), ChangeType::Delete);
        assert!(change.is_deleted_collaboration_membership());
        assert!(change.data().is_deleted());
    }
}
