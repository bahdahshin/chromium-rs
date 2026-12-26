// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A [`LoopbackEnv`] for tests, with an in-memory file system and fixed
//! clock, random numbers and tags.
//!
//! The tombstone and unique client entities are not ported, so this file has
//! test doubles for them. They follow `PersistentTombstoneEntity::CreateFromEntity`
//! and `PersistentUniqueClientEntity::CreateFromEntity`, with the parts the
//! server tests use: the ID, the version, the client tag hash and the
//! deleted flag.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_proto::components::sync::protocol::{
    loopback_server::LoopbackServerEntity_Type, sync_entity::SyncEntity,
    unique_position::UniquePosition,
};
use components_sync_base_2::{
    add_default_field_value, get_data_type_from_specifics, is_real_data_type, DataType,
};

use crate::entity_id;
use crate::environment::LoopbackEnv;
use crate::loopback_server_entity::{EntityBase, LoopbackServerEntity};

/// The files of the test file system, shared by the clones of the environment.
type Files = Rc<RefCell<BTreeMap<PathBuf, Vec<u8>>>>;

/// A fake environment. Clones share the files and the histograms.
#[derive(Clone)]
pub struct TestEnv {
    files: Files,
    now: Rc<Cell<i64>>,
    counter: Rc<Cell<u64>>,
    migrate_feature: Rc<Cell<bool>>,
    histograms: Rc<RefCell<Vec<(String, i64)>>>,
}

impl Default for TestEnv {
    fn default() -> Self {
        Self::new()
    }
}

impl TestEnv {
    pub fn new() -> Self {
        Self {
            files: Rc::new(RefCell::new(BTreeMap::new())),
            now: Rc::new(Cell::new(1_000_000)),
            counter: Rc::new(Cell::new(0)),
            migrate_feature: Rc::new(Cell::new(false)),
            histograms: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Sets whether the bookmark migration feature is enabled.
    pub fn set_migrate_feature(&self, enabled: bool) {
        self.migrate_feature.set(enabled);
    }

    /// Writes `data` to `path`, as the test setup does.
    pub fn write(&self, path: &Path, data: Vec<u8>) {
        self.files.borrow_mut().insert(path.to_path_buf(), data);
    }

    /// The contents of `path`, if it exists.
    pub fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.files.borrow().get(path).cloned()
    }

    fn next_counter(&self) -> u64 {
        let value = self.counter.get() + 1;
        self.counter.set(value);
        value
    }
}

impl LoopbackEnv for TestEnv {
    fn now_millis(&self) -> i64 {
        // The clock moves on by a second at each call, so that birthdays differ.
        let now = self.now.get();
        self.now.set(now + 1000);
        now
    }

    fn random_bytes(&self, out: &mut [u8]) {
        let seed = self.next_counter();
        for (index, byte) in out.iter_mut().enumerate() {
            *byte = (seed.wrapping_mul(31).wrapping_add(index as u64) % 251) as u8;
        }
    }

    fn random_uuid_v4(&self) -> String {
        format!("00000000-0000-4000-8000-{:012x}", self.next_counter())
    }

    fn client_tag_hash(&self, data_type: DataType, unhashed_tag: &str) -> String {
        // A deterministic hash without underscores, so that IDs keep their parts.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in (data_type as i32)
            .to_string()
            .bytes()
            .chain(unhashed_tag.bytes())
        {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("hash-{hash:016x}")
    }

    fn valid_unique_position(&self, position: &UniquePosition) -> Option<UniquePosition> {
        let has_value = position
            .value
            .as_ref()
            .is_some_and(|value| !value.is_empty());
        let has_compressed = position
            .compressed_value
            .as_ref()
            .is_some_and(|value| !value.is_empty());
        (has_value || has_compressed).then(|| position.clone())
    }

    fn random_initial_unique_position(&self) -> UniquePosition {
        UniquePosition {
            value: Some(vec![b'z'; 8]),
            ..UniquePosition::default()
        }
    }

    fn migrate_bookmarks_feature_enabled(&self) -> bool {
        self.migrate_feature.get()
    }

    fn open_state_file(&self, path: &Path) -> Result<(), i32> {
        if self.files.borrow().contains_key(path) {
            Ok(())
        } else {
            // base::File::FILE_ERROR_NOT_FOUND.
            Err(-2)
        }
    }

    fn read_file(&self, path: &Path) -> Option<Vec<u8>> {
        self.read(path)
    }

    fn write_file(&self, path: &Path, data: &[u8]) -> bool {
        self.files
            .borrow_mut()
            .insert(path.to_path_buf(), data.to_vec());
        true
    }

    fn create_directory(&self, _path: &Path) -> bool {
        true
    }

    fn delete_file(&self, path: &Path) {
        self.files.borrow_mut().remove(path);
    }

    fn copy_file(&self, from: &Path, to: &Path) -> bool {
        let data = self.read(from);
        match data {
            Some(data) => {
                self.files.borrow_mut().insert(to.to_path_buf(), data);
                true
            }
            None => false,
        }
    }

    fn record_histogram(&self, name: &str, sample: i64) {
        self.histograms
            .borrow_mut()
            .push((name.to_string(), sample));
    }

    fn tombstone_from_entity(&self, entity: &SyncEntity) -> Option<Box<dyn LoopbackServerEntity>> {
        // PersistentTombstoneEntity::CreateNewInternal.
        let data_type = entity_id::data_type_from_id(entity.id_string());
        if data_type == DataType::Unspecified {
            return None;
        }
        Some(Box::new(TestEntity::new(
            Kind::Tombstone,
            entity.id_string().to_string(),
            data_type,
            entity.version(),
            entity.client_tag_hash().to_string(),
        )))
    }

    fn unique_client_from_entity(
        &self,
        entity: &SyncEntity,
        migration_version: i32,
    ) -> Option<Box<dyn LoopbackServerEntity>> {
        // PersistentUniqueClientEntity::CreateFromEntity.
        let data_type = get_data_type_from_specifics(entity.specifics());
        if !is_real_data_type(data_type) || !entity.has_client_tag_hash() {
            return None;
        }
        let id = if entity.version() == 0 {
            entity_id::create_id(data_type, entity.client_tag_hash(), migration_version)?
        } else {
            entity.id_string().to_string()
        };
        let mut double = TestEntity::new(
            Kind::Unique,
            id,
            data_type,
            entity.version(),
            entity.client_tag_hash().to_string(),
        );
        double.base.name = entity.name().to_string();
        double.base.specifics = entity.specifics().clone();
        Some(Box::new(double))
    }
}

/// Which of the two entity types a [`TestEntity`] stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Tombstone,
    Unique,
}

/// A test double for the tombstone and unique client entities.
#[derive(Clone, Debug, PartialEq)]
pub struct TestEntity {
    base: EntityBase,
    kind: Kind,
    client_tag_hash: String,
}

impl TestEntity {
    fn new(
        kind: Kind,
        id: String,
        data_type: DataType,
        version: i64,
        client_tag_hash: String,
    ) -> Self {
        let mut base = EntityBase::new(id, data_type, version, String::new());
        if kind == Kind::Tombstone {
            // The tombstone has the default fields of its type.
            let mut specifics = chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics::default();
            add_default_field_value(data_type, &mut specifics);
            base.specifics = specifics;
        }
        Self {
            base,
            kind,
            client_tag_hash,
        }
    }
}

impl LoopbackServerEntity for TestEntity {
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
        match self.kind {
            Kind::Tombstone => String::new(),
            Kind::Unique => entity_id::top_level_id(self.base.data_type, 0).unwrap_or_default(),
        }
    }

    fn serialize_as_proto(&self, proto: &mut SyncEntity) {
        self.serialize_base_proto_fields(proto);
        if !self.client_tag_hash.is_empty() {
            proto.client_tag_hash = Some(self.client_tag_hash.clone());
        }
    }

    fn loopback_server_entity_type(&self) -> LoopbackServerEntity_Type {
        match self.kind {
            Kind::Tombstone => LoopbackServerEntity_Type::TOMBSTONE,
            Kind::Unique => LoopbackServerEntity_Type::UNIQUE,
        }
    }

    fn is_deleted(&self) -> bool {
        self.kind == Kind::Tombstone
    }
}
