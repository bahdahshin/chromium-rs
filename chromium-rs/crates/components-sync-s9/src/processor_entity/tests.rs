// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `processor_entity_unittest.cc`, with the same inputs and
//! expected values.
//!
//! Two things differ from the C++ fixture. The staging files are deleted at
//! once, on the calling thread, by [`RemovingDeleter`], so the C++
//! `FlushThreadPoolTasks()` has nothing to wait for. And the version of
//! Chromium is a string that the test passes in, since `version_info` is not
//! ported.

use std::cell::Cell;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics;
use chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics;
use chromium_proto::components::sync::protocol::sync_entity::{
    SyncEntity_CollaborationMetadata, SyncEntity_CollaborationMetadata_Attribution,
};
use chromium_proto::components::sync::protocol::unique_position::UniquePosition as UniquePositionProto;
use chromium_proto::wire::Message;
use components_password_manager_s3::collaboration_metadata::CollaborationMetadata;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::deletion_origin::{DeletionOrigin, Location};
use components_sync_s1::base::time::time_to_proto_time;
use components_sync_s4::base::attachment_id::AttachmentId;
use components_sync_s4::base::collaboration_id::CollaborationId;
use components_sync_s4::clock::SystemClock;
use components_sync_s5::attachment_metadata::AttachmentMetadata;
use components_sync_s5::entity_data::EntityData;
use components_sync_s7::base::unique_position::UniquePosition;
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitRequestData, CommitResponseData, UpdateResponseData, UNCOMMITTED_VERSION,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};
use google_apis_gaia_s1::gaia_id::GaiaId;
use url_parse_s1::gurl;

use crate::processor_entity::{AttachmentFileDeleter, ProcessorEntity};

const KEY: &str = "key";
const ID: &str = "id";
const NAME: &str = "name";
const VALUE1: &str = "value1";
const VALUE2: &str = "value2";
const VALUE3: &str = "value3";
const UPLOAD_URL: &str = "https://example.com/upload";
const FILE_PATH: &str = "/tmp/attachment.bin";
const TEMPORARY_BLOB_ID: &str = "temp_blob_abc";
const CHROMIUM_VERSION: &str = "100.0.4896.60";

/// The real SHA-1, for the hashes of the specifics and of the unique positions.
struct ReferencePrimitives;

struct ReferenceSha1 {
    data: Vec<u8>,
}

impl HashState for ReferenceSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }
    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.data)
    }
    fn digest_size(&self) -> usize {
        20
    }
    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 {
            data: self.data.clone(),
        })
    }
}

impl ObsoletePrimitives for ReferencePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }
    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }
    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by these tests")
    }
}

/// Deletes the file at once, as the thread pool of the C++ fixture does later.
/// A file that cannot be deleted is ignored, as `base::GetDeleteFileCallback`
/// ignores it.
struct RemovingDeleter;

impl AttachmentFileDeleter for RemovingDeleter {
    fn delete_file_async(&self, file_path: &Path) {
        let _ = fs::remove_file(file_path);
    }
}

/// `FROM_HERE`.
macro_rules! from_here {
    () => {
        Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    };
}

static NEXT_FIXTURE: AtomicU32 = AtomicU32::new(0);

/// The fixture of `ProcessorEntityTest`.
struct Fixture {
    primitives: ReferencePrimitives,
    deleter: Rc<dyn AttachmentFileDeleter>,
    ctime: Time,
    hash: ClientTagHash,
    /// The directory of the staging files, deleted with the fixture.
    dir: PathBuf,
    next_file: Cell<u32>,
}

impl Fixture {
    fn new() -> Self {
        let n = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "processor_entity_test_{}_{}",
            std::process::id(),
            n
        ));
        fs::create_dir_all(&dir).expect("create the temporary directory");
        Self {
            primitives: ReferencePrimitives,
            deleter: Rc::new(RemovingDeleter),
            ctime: SystemClock.now() - TimeDelta::from_secs(1),
            hash: ClientTagHash::from_hashed(b"hash".to_vec()),
            dir,
            next_file: Cell::new(0),
        }
    }

    fn hash(&self) -> &ClientTagHash {
        &self.hash
    }

    fn create_new(&self) -> Box<ProcessorEntity> {
        ProcessorEntity::create_new(KEY, &self.hash, "", self.ctime, self.deleter.clone())
    }

    fn create_new_with_empty_storage_key(&self) -> Box<ProcessorEntity> {
        ProcessorEntity::create_new("", &self.hash, "", self.ctime, self.deleter.clone())
    }

    fn create_unsynced(&self) -> Box<ProcessorEntity> {
        let mut entity = self.create_new();
        entity.record_local_update(
            &self.primitives,
            self.entity_data(NAME, VALUE1),
            EntitySpecifics::default(),
            None,
        );
        entity
    }

    fn create_synced(&self) -> Box<ProcessorEntity> {
        let mut entity = self.create_new();
        let update = self.update(ID, NAME, VALUE1, self.ctime, 1);
        entity.record_accepted_remote_update(
            &self.primitives,
            &update,
            EntitySpecifics::default(),
            None,
        );
        assert!(!entity.is_unsynced());
        entity
    }

    fn create_synced_with_unique_position(&self) -> Box<ProcessorEntity> {
        let mut entity = self.create_new();
        let update = self.update(ID, NAME, VALUE1, self.ctime, 1);
        entity.record_accepted_remote_update(
            &self.primitives,
            &update,
            EntitySpecifics::default(),
            Some(self.unique_position(&self.hash)),
        );
        assert!(!entity.is_unsynced());
        entity
    }

    fn restore_from_metadata(&self, metadata: EntityMetadata) -> Box<ProcessorEntity> {
        ProcessorEntity::create_from_metadata(KEY, metadata, self.deleter.clone())
            .expect("the metadata is valid")
    }

    /// `GenerateUniquePosition`.
    fn unique_position(&self, hash: &ClientTagHash) -> UniquePositionProto {
        let suffix = UniquePosition::generate_suffix(&self.primitives, hash);
        UniquePosition::initial_position(&suffix).to_proto()
    }

    /// `GenerateEntityData`.
    fn entity_data(&self, name: &str, value: &str) -> Box<EntityData> {
        Box::new(EntityData {
            client_tag_hash: self.hash.clone(),
            specifics: generate_specifics(name, value),
            name: name.to_owned(),
            ..EntityData::default()
        })
    }

    /// `GenerateUpdate`.
    fn update(
        &self,
        id: &str,
        name: &str,
        value: &str,
        mtime: Time,
        version: i64,
    ) -> UpdateResponseData {
        let data = self.entity_data(name, value);
        UpdateResponseData {
            entity: EntityData {
                id: id.to_owned(),
                modification_time: mtime,
                ..*data
            },
            response_version: version,
            ..UpdateResponseData::default()
        }
    }

    /// `GenerateTombstone`.
    fn tombstone(&self, id: &str, name: &str, mtime: Time, version: i64) -> UpdateResponseData {
        UpdateResponseData {
            entity: EntityData {
                client_tag_hash: self.hash.clone(),
                name: name.to_owned(),
                id: id.to_owned(),
                modification_time: mtime,
                ..EntityData::default()
            },
            response_version: version,
            ..UpdateResponseData::default()
        }
    }

    /// `GenerateSharedTabGroupDataUpdate`.
    fn shared_tab_group_update(
        &self,
        id: &str,
        guid: &str,
        mtime: Time,
        version: i64,
        collaboration_metadata: CollaborationMetadata,
    ) -> UpdateResponseData {
        let data = self.shared_tab_group_entity_data(guid, collaboration_metadata);
        UpdateResponseData {
            entity: EntityData {
                id: id.to_owned(),
                modification_time: mtime,
                ..*data
            },
            response_version: version,
            ..UpdateResponseData::default()
        }
    }

    /// `GenerateSharedTabGroupDataEntityData`.
    fn shared_tab_group_entity_data(
        &self,
        guid: &str,
        collaboration_metadata: CollaborationMetadata,
    ) -> Box<EntityData> {
        Box::new(EntityData {
            client_tag_hash: self.hash.clone(),
            specifics: generate_shared_tab_group_data_specifics(guid),
            collaboration_metadata: Some(collaboration_metadata),
            ..EntityData::default()
        })
    }

    /// `CreateStagingFile`.
    fn create_staging_file(&self) -> PathBuf {
        let n = self.next_file.get();
        self.next_file.set(n + 1);
        let path = self.dir.join(format!("staging_{n}"));
        File::create(&path).expect("create the staging file");
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// `GenerateSpecifics`.
fn generate_specifics(name: &str, value: &str) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Preference(
            PreferenceSpecifics {
                name: Some(name.to_owned()),
                value: Some(value.to_owned()),
                ..PreferenceSpecifics::default()
            },
        )),
        ..EntitySpecifics::default()
    }
}

/// `GenerateSharedTabGroupDataSpecifics`.
fn generate_shared_tab_group_data_specifics(guid: &str) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::SharedTabGroupData(
            SharedTabGroupDataSpecifics {
                guid: Some(guid.to_owned()),
                ..SharedTabGroupDataSpecifics::default()
            },
        )),
        ..EntitySpecifics::default()
    }
}

/// `GenerateAckData`.
fn generate_ack_data(request: &CommitRequestData, id: &str, version: i64) -> CommitResponseData {
    let entity = request.entity.as_ref().expect("the request has an entity");
    CommitResponseData {
        id: id.to_owned(),
        client_tag_hash: entity.client_tag_hash.clone(),
        sequence_number: request.sequence_number,
        response_version: version,
        specifics_hash: request.specifics_hash.clone(),
        attachment_id: None,
    }
}

/// The commit request of `entity`, for a test that needs it.
fn commit_request(entity: &mut ProcessorEntity) -> CommitRequestData {
    let mut request = CommitRequestData::default();
    entity.initialize_commit_request_data(&mut request);
    request
}

/// The commit data of `entity`. It must exist.
fn commit_data(entity: &ProcessorEntity) -> &EntityData {
    entity
        .get_commit_data_for_testing()
        .expect("the entity has commit data")
}

/// The request's entity. It must exist.
fn request_entity(request: &CommitRequestData) -> &EntityData {
    request.entity.as_ref().expect("the request has an entity")
}

// Test the state of the default new entity.
#[test]
fn default_entity() {
    let f = Fixture::new();
    let entity = f.create_new();

    assert_eq!(KEY, entity.storage_key());
    assert_eq!(
        f.hash().value(),
        entity.metadata().client_tag_hash().as_bytes()
    );
    assert_eq!("", entity.metadata().server_id());
    assert!(!entity.metadata().is_deleted());
    assert_eq!(0, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_eq!(UNCOMMITTED_VERSION, entity.metadata().server_version());
    assert_eq!(
        time_to_proto_time(f.ctime),
        entity.metadata().creation_time()
    );
    assert_eq!(0, entity.metadata().modification_time());
    assert!(entity.metadata().specifics_hash().is_empty());
    assert!(entity.metadata().base_specifics_hash().is_empty());

    assert!(!entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(!entity.is_version_already_known(1));
    assert!(!entity.has_commit_data());
}

// Test creating and commiting a new local item.
#[test]
fn new_local_item() {
    let f = Fixture::new();
    let mut entity = f.create_new();
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE1),
        EntitySpecifics::default(),
        None,
    );

    assert_eq!("", entity.metadata().server_id());
    assert!(!entity.metadata().is_deleted());
    assert_eq!(1, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_eq!(UNCOMMITTED_VERSION, entity.metadata().server_version());
    assert_ne!(0, entity.metadata().modification_time());
    assert!(!entity.metadata().specifics_hash().is_empty());
    assert!(entity.metadata().base_specifics_hash().is_empty());
    assert!(!entity.metadata().has_unique_position());

    assert!(entity.is_unsynced());
    assert!(entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(!entity.is_version_already_known(1));
    assert!(entity.has_commit_data());

    assert_eq!(VALUE1, commit_data(&entity).specifics.preference().value());

    // Generate a commit request. The metadata should not change.
    let metadata_v1 = entity.metadata().clone();
    let request = commit_request(&mut entity);
    assert_eq!(metadata_v1.encode(), entity.metadata().encode());

    assert!(entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(!entity.is_version_already_known(1));

    let data = request_entity(&request);
    assert_eq!("", data.id);
    assert_eq!(f.hash(), &data.client_tag_hash);
    assert_eq!(NAME, data.name);
    assert_eq!(VALUE1, data.specifics.preference().value());
    assert_eq!(
        time_to_proto_time(f.ctime),
        time_to_proto_time(data.creation_time)
    );
    assert_eq!(
        entity.metadata().modification_time(),
        time_to_proto_time(data.modification_time)
    );
    assert!(!data.is_deleted());
    assert_eq!(1, request.sequence_number);
    assert_eq!(UNCOMMITTED_VERSION, request.base_version);
    assert_eq!(
        entity.metadata().specifics_hash().as_bytes(),
        request.specifics_hash
    );

    // Ack the commit.
    entity.receive_commit_response(&generate_ack_data(&request, ID, 1), false);

    assert_eq!(ID, entity.metadata().server_id());
    assert!(!entity.metadata().is_deleted());
    assert_eq!(1, entity.metadata().sequence_number());
    assert_eq!(1, entity.metadata().acked_sequence_number());
    assert_eq!(1, entity.metadata().server_version());
    assert_eq!(
        metadata_v1.creation_time(),
        entity.metadata().creation_time()
    );
    assert_eq!(
        metadata_v1.modification_time(),
        entity.metadata().modification_time()
    );
    assert!(!entity.metadata().specifics_hash().is_empty());
    assert!(entity.metadata().base_specifics_hash().is_empty());
    assert!(!entity.metadata().has_unique_position());

    assert!(!entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(entity.is_version_already_known(1));
    assert!(!entity.has_commit_data());
}

#[test]
fn should_store_unique_position_for_new_local_item() {
    let f = Fixture::new();
    let unique_position = f.unique_position(f.hash());
    let mut entity = f.create_new();
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE1),
        EntitySpecifics::default(),
        Some(unique_position.clone()),
    );
    assert!(entity.metadata().has_unique_position());
    assert_eq!(&unique_position, entity.metadata().unique_position());

    // Generate a commit request. The metadata should not change.
    let request = commit_request(&mut entity);
    assert_eq!(&unique_position, entity.metadata().unique_position());

    // Ack the commit.
    entity.receive_commit_response(&generate_ack_data(&request, ID, 1), false);
    assert_eq!(&unique_position, entity.metadata().unique_position());
}

// Test handling of invalid server version.
#[test]
fn should_ignore_commit_response_with_invalid_server_version() {
    let f = Fixture::new();
    let mut entity = f.create_new();
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE1),
        EntitySpecifics::default(),
        None,
    );

    // Ack the commit - set current version to 2.
    let mut request = commit_request(&mut entity);
    entity.receive_commit_response(&generate_ack_data(&request, ID, 2), false);

    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE2),
        EntitySpecifics::default(),
        None,
    );
    assert_eq!(2, entity.metadata().server_version());
    assert_eq!(2, entity.metadata().sequence_number());
    assert_eq!(1, entity.metadata().acked_sequence_number());

    // Ack the commit - try server version 1.
    request = commit_request(&mut entity);
    entity.receive_commit_response(&generate_ack_data(&request, ID, 1), false);
    // no update as the server responds with an older version.
    assert_eq!(2, entity.metadata().server_version());
}

// Test state for a newly synced server item.
#[test]
fn new_server_item() {
    let f = Fixture::new();
    let mut entity = f.create_new();

    let mtime = SystemClock.now();
    let update = f.update(ID, NAME, VALUE1, mtime, 10);
    entity.record_accepted_remote_update(&f.primitives, &update, EntitySpecifics::default(), None);

    assert_eq!(ID, entity.metadata().server_id());
    assert!(!entity.metadata().is_deleted());
    assert_eq!(0, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_eq!(10, entity.metadata().server_version());
    assert_eq!(
        time_to_proto_time(mtime),
        entity.metadata().modification_time()
    );
    assert!(!entity.metadata().specifics_hash().is_empty());
    assert!(entity.metadata().base_specifics_hash().is_empty());

    assert!(!entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(entity.is_version_already_known(9));
    assert!(entity.is_version_already_known(10));
    assert!(!entity.is_version_already_known(11));
    assert!(!entity.has_commit_data());
}

#[test]
fn should_store_unique_position_for_new_server_item() {
    let f = Fixture::new();
    let unique_position = f.unique_position(f.hash());

    let mut entity = f.create_new();
    let update = f.update(ID, NAME, VALUE1, SystemClock.now(), 10);
    entity.record_accepted_remote_update(
        &f.primitives,
        &update,
        EntitySpecifics::default(),
        Some(unique_position.clone()),
    );

    assert_eq!(&unique_position, entity.metadata().unique_position());
}

// Test creating an entity for new server item with empty storage key, applying
// update and updating storage key.
#[test]
fn new_server_item_empty_storage_key() {
    let f = Fixture::new();
    let mut entity = f.create_new_with_empty_storage_key();

    assert_eq!("", entity.storage_key());

    let mtime = SystemClock.now();
    let update = f.update(ID, NAME, VALUE1, mtime, 10);
    entity.record_accepted_remote_update(&f.primitives, &update, EntitySpecifics::default(), None);
    entity.set_storage_key(KEY);
    assert_eq!(KEY, entity.storage_key());
}

// Test state for a tombstone received for a previously unknown item.
#[test]
fn new_server_tombstone() {
    let f = Fixture::new();
    let mut entity = f.create_new();

    let mtime = SystemClock.now();
    let tombstone = f.tombstone(ID, NAME, mtime, 1);
    entity.record_accepted_remote_update(
        &f.primitives,
        &tombstone,
        EntitySpecifics::default(),
        None,
    );

    assert_eq!(ID, entity.metadata().server_id());
    assert!(entity.metadata().is_deleted());
    assert_eq!(0, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_eq!(1, entity.metadata().server_version());
    assert_eq!(
        time_to_proto_time(mtime),
        entity.metadata().modification_time()
    );
    assert!(entity.metadata().specifics_hash().is_empty());
    assert!(entity.metadata().base_specifics_hash().is_empty());

    assert!(!entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(entity.can_clear_metadata());
    assert!(entity.is_version_already_known(1));
    assert!(!entity.is_version_already_known(2));
    assert!(!entity.has_commit_data());
}

// Apply a deletion update to a synced item.
#[test]
fn server_tombstone() {
    let f = Fixture::new();
    // Start with a non-deleted state with version 1.
    let mut entity = f.create_synced();
    // A deletion update one version later.
    let mtime = SystemClock.now();
    let tombstone = f.tombstone(ID, NAME, mtime, 2);
    entity.record_accepted_remote_update(
        &f.primitives,
        &tombstone,
        EntitySpecifics::default(),
        None,
    );

    assert!(entity.metadata().is_deleted());
    assert_eq!(0, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_eq!(2, entity.metadata().server_version());
    assert_eq!(
        time_to_proto_time(mtime),
        entity.metadata().modification_time()
    );
    assert!(entity.metadata().specifics_hash().is_empty());
    assert!(entity.metadata().base_specifics_hash().is_empty());

    assert!(!entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(entity.can_clear_metadata());
    assert!(entity.is_version_already_known(2));
    assert!(!entity.is_version_already_known(3));
    assert!(!entity.has_commit_data());
}

#[test]
fn should_reset_unique_position_on_server_update() {
    let f = Fixture::new();
    let mut entity = f.create_synced_with_unique_position();
    assert!(entity.metadata().has_unique_position());

    let update = f.update(ID, NAME, VALUE1, SystemClock.now(), 10);
    entity.record_accepted_remote_update(&f.primitives, &update, EntitySpecifics::default(), None);

    assert!(!entity.metadata().has_unique_position());
}

// Test a local change of a synced item.
#[test]
fn local_change() {
    let f = Fixture::new();
    let mut entity = f.create_synced();
    let mtime_v0 = entity.metadata().modification_time();
    let specifics_hash_v0 = entity.metadata().specifics_hash().to_owned();

    // Make a local change with different specifics.
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE2),
        EntitySpecifics::default(),
        None,
    );

    let mtime_v1 = entity.metadata().modification_time();
    let specifics_hash_v1 = entity.metadata().specifics_hash().to_owned();

    assert!(!entity.metadata().is_deleted());
    assert_eq!(1, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_eq!(1, entity.metadata().server_version());
    assert!(mtime_v0 < mtime_v1);
    assert_ne!(specifics_hash_v0, specifics_hash_v1);
    assert_eq!(specifics_hash_v0, entity.metadata().base_specifics_hash());

    assert!(entity.is_unsynced());
    assert!(entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(entity.has_commit_data());

    // Make a commit.
    let request = commit_request(&mut entity);

    assert_eq!(ID, request_entity(&request).id);
    assert!(!entity.requires_commit_request());

    // Ack the commit.
    entity.receive_commit_response(&generate_ack_data(&request, ID, 2), false);

    assert_eq!(1, entity.metadata().sequence_number());
    assert_eq!(1, entity.metadata().acked_sequence_number());
    assert_eq!(2, entity.metadata().server_version());
    assert_eq!(mtime_v1, entity.metadata().modification_time());
    assert_eq!(specifics_hash_v1, entity.metadata().specifics_hash());
    assert_eq!("", entity.metadata().base_specifics_hash());

    assert!(!entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(!entity.has_commit_data());
}

#[test]
fn should_store_new_unique_position_on_local_update() {
    let f = Fixture::new();
    let new_unique_position = f.unique_position(&ClientTagHash::from_hashed(b"new_hash".to_vec()));
    let mut entity = f.create_synced_with_unique_position();
    assert!(entity.metadata().has_unique_position());
    assert_ne!(entity.metadata().unique_position(), &new_unique_position);

    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE2),
        EntitySpecifics::default(),
        Some(new_unique_position.clone()),
    );
    assert_eq!(&new_unique_position, entity.metadata().unique_position());
}

#[test]
fn should_reset_unique_position_on_local_update() {
    let f = Fixture::new();
    let mut entity = f.create_synced_with_unique_position();
    assert!(entity.metadata().has_unique_position());

    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE1),
        EntitySpecifics::default(),
        None,
    );
    assert!(!entity.metadata().has_unique_position());
}

// Test a local deletion of a synced item.
#[test]
fn local_deletion() {
    let f = Fixture::new();
    let mut entity = f.create_synced();
    let mtime = entity.metadata().modification_time();
    let specifics_hash = entity.metadata().specifics_hash().to_owned();

    // Make a local delete.
    entity.record_local_deletion(&DeletionOrigin::unspecified(), CHROMIUM_VERSION);

    assert!(entity.metadata().is_deleted());
    assert_eq!(1, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_eq!(1, entity.metadata().server_version());
    assert!(mtime < entity.metadata().modification_time());
    assert!(entity.metadata().specifics_hash().is_empty());
    assert_eq!(specifics_hash, entity.metadata().base_specifics_hash());

    assert!(entity.is_unsynced());
    assert!(entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(!entity.has_commit_data());

    // Generate a commit request. The metadata should not change.
    let metadata_v1 = entity.metadata().clone();
    let request = commit_request(&mut entity);
    assert_eq!(metadata_v1.encode(), entity.metadata().encode());

    assert!(entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(!entity.has_commit_data());

    let data = request_entity(&request);
    assert_eq!(ID, data.id);
    assert_eq!(f.hash(), &data.client_tag_hash);
    assert_eq!("", data.name);
    assert_eq!(
        time_to_proto_time(f.ctime),
        time_to_proto_time(data.creation_time)
    );
    assert_eq!(
        entity.metadata().modification_time(),
        time_to_proto_time(data.modification_time)
    );
    assert!(data.is_deleted());
    assert_eq!(1, request.sequence_number);
    assert_eq!(1, request.base_version);
    assert_eq!(
        entity.metadata().specifics_hash().as_bytes(),
        request.specifics_hash
    );
    assert!(!entity.metadata().has_deletion_origin());

    // Ack the deletion.
    entity.receive_commit_response(&generate_ack_data(&request, ID, 2), false);

    assert!(entity.metadata().is_deleted());
    assert_eq!(1, entity.metadata().sequence_number());
    assert_eq!(1, entity.metadata().acked_sequence_number());
    assert_eq!(2, entity.metadata().server_version());
    assert_eq!(
        metadata_v1.modification_time(),
        entity.metadata().modification_time()
    );
    assert!(entity.metadata().specifics_hash().is_empty());
    assert!(entity.metadata().base_specifics_hash().is_empty());

    assert!(!entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(entity.can_clear_metadata());
    assert!(!entity.has_commit_data());
}

#[test]
fn should_reset_unique_position_on_local_deletion() {
    let f = Fixture::new();
    let mut entity = f.create_synced_with_unique_position();
    assert!(entity.metadata().has_unique_position());

    entity.record_local_deletion(&DeletionOrigin::unspecified(), CHROMIUM_VERSION);

    assert!(!entity.metadata().has_unique_position());
}

#[test]
fn local_deletion_with_specified_origin() {
    let f = Fixture::new();
    let mut entity = f.create_synced();
    let location = from_here!();

    // Make a local delete.
    entity.record_local_deletion(&DeletionOrigin::from_location(location), CHROMIUM_VERSION);

    assert!(entity.metadata().is_deleted());
    assert!(entity.is_unsynced());
    assert!(entity.requires_commit_request());

    // Generate a commit request. The metadata should not change.
    let metadata_v1 = entity.metadata().clone();
    let _request = commit_request(&mut entity);
    assert_eq!(metadata_v1.encode(), entity.metadata().encode());

    assert!(entity.metadata().has_deletion_origin());
    assert_eq!(
        Some(location.line_number),
        entity.metadata().deletion_origin().file_line_number
    );
    assert_eq!(
        Some(crate::processor_entity_metadata::persistent_hash(
            location.file_name.as_bytes()
        )),
        entity.metadata().deletion_origin().file_name_hash
    );
    assert!(entity.metadata().deletion_origin().has_chromium_version());
}

// Test a local deletion followed by an undeletion (creation).
#[test]
fn local_undeletion() {
    let f = Fixture::new();
    let mut entity = f.create_synced();
    let specifics_hash = entity.metadata().specifics_hash().to_owned();

    entity.record_local_deletion(
        &DeletionOrigin::from_location(from_here!()),
        CHROMIUM_VERSION,
    );
    assert!(entity.metadata().is_deleted());
    assert!(entity.is_unsynced());
    assert_eq!(1, entity.metadata().sequence_number());

    // Undelete the entity with different specifics.
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE2),
        EntitySpecifics::default(),
        None,
    );

    let specifics_hash_v1 = entity.metadata().specifics_hash().to_owned();
    assert_ne!(specifics_hash_v1, specifics_hash);

    assert!(!entity.metadata().is_deleted());
    assert_eq!(2, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_eq!(1, entity.metadata().server_version());

    assert!(entity.is_unsynced());
    assert!(entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(entity.has_commit_data());

    // Make a commit.
    let request = commit_request(&mut entity);

    assert_eq!(ID, request_entity(&request).id);
    assert!(!entity.requires_commit_request());

    // Ack the commit.
    entity.receive_commit_response(&generate_ack_data(&request, ID, 2), false);

    assert_eq!(2, entity.metadata().sequence_number());
    assert_eq!(2, entity.metadata().acked_sequence_number());
    assert_eq!(2, entity.metadata().server_version());
    assert_eq!(specifics_hash_v1, entity.metadata().specifics_hash());
    assert_eq!("", entity.metadata().base_specifics_hash());

    assert!(!entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(!entity.has_commit_data());
}

#[test]
fn should_store_unique_position_for_local_undeletion() {
    let f = Fixture::new();
    let mut entity = f.create_synced_with_unique_position();
    entity.record_local_deletion(&DeletionOrigin::unspecified(), CHROMIUM_VERSION);
    assert!(!entity.metadata().has_unique_position());

    // Undelete the entity with unique position.
    let unique_position = f.unique_position(&ClientTagHash::from_hashed(b"new_hash".to_vec()));
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE2),
        EntitySpecifics::default(),
        Some(unique_position.clone()),
    );

    assert_eq!(&unique_position, entity.metadata().unique_position());
}

// Test that hashes and sequence numbers are handled correctly for the "commit
// commit, ack ack" case.
#[test]
fn local_changes_interleaved() {
    let f = Fixture::new();
    let mut entity = f.create_synced();
    let specifics_hash_v0 = entity.metadata().specifics_hash().to_owned();

    // Make the first change.
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE2),
        EntitySpecifics::default(),
        None,
    );
    let specifics_hash_v1 = entity.metadata().specifics_hash().to_owned();

    assert_eq!(1, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_ne!(specifics_hash_v0, specifics_hash_v1);
    assert_eq!(specifics_hash_v0, entity.metadata().base_specifics_hash());

    // Request the first commit.
    let request_v1 = commit_request(&mut entity);

    // Make the second change.
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE3),
        EntitySpecifics::default(),
        None,
    );
    let specifics_hash_v2 = entity.metadata().specifics_hash().to_owned();

    assert_eq!(2, entity.metadata().sequence_number());
    assert_eq!(0, entity.metadata().acked_sequence_number());
    assert_ne!(specifics_hash_v1, specifics_hash_v2);
    assert_eq!(specifics_hash_v0, entity.metadata().base_specifics_hash());

    // Request the second commit.
    let request_v2 = commit_request(&mut entity);

    assert!(entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());

    // Ack the first commit.
    entity.receive_commit_response(&generate_ack_data(&request_v1, ID, 2), false);

    assert_eq!(2, entity.metadata().sequence_number());
    assert_eq!(1, entity.metadata().acked_sequence_number());
    assert_eq!(2, entity.metadata().server_version());
    assert_eq!(specifics_hash_v2, entity.metadata().specifics_hash());
    assert_eq!(specifics_hash_v1, entity.metadata().base_specifics_hash());

    assert!(entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    // Commit data has been moved already to the request.
    assert!(!entity.has_commit_data());

    // Ack the second commit.
    entity.receive_commit_response(&generate_ack_data(&request_v2, ID, 3), false);

    assert_eq!(2, entity.metadata().sequence_number());
    assert_eq!(2, entity.metadata().acked_sequence_number());
    assert_eq!(3, entity.metadata().server_version());
    assert_eq!(specifics_hash_v2, entity.metadata().specifics_hash());
    assert_eq!("", entity.metadata().base_specifics_hash());

    assert!(!entity.is_unsynced());
    assert!(!entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(!entity.can_clear_metadata());
    assert!(!entity.has_commit_data());
}

// Tests that updating entity id with commit response while next local change is
// pending correctly updates that change's id and version.
#[test]
fn new_local_change_updated_id() {
    let f = Fixture::new();
    let mut entity = f.create_new();
    // Create new local change. Make sure initial id is empty.
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE1),
        EntitySpecifics::default(),
        None,
    );

    let mut request = commit_request(&mut entity);
    assert!(request_entity(&request).id.is_empty());

    // Before receiving commit response make local modification to the entity.
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE2),
        EntitySpecifics::default(),
        None,
    );
    entity.receive_commit_response(&generate_ack_data(&request, ID, 1), false);

    // Receiving commit response with valid id should update
    // ProcessorEntity. Consecutive commit requests should include updated
    // id.
    request = commit_request(&mut entity);
    assert_eq!(ID, request_entity(&request).id);
    assert_eq!(1, request.base_version);
}

// Tests that entity restored after restart accepts specifics that don't match
// the ones passed originally to RecordLocalUpdate.
#[test]
fn restored_local_change_with_updated_specifics() {
    let f = Fixture::new();
    // Create new entity and preserver its metadata.
    let mut entity = f.create_new();
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE1),
        EntitySpecifics::default(),
        None,
    );
    let entity_metadata = entity.metadata().clone();

    // Restore entity from metadata and emulate bridge passing different specifics
    // to SetCommitData.
    let mut entity = f.restore_from_metadata(entity_metadata);
    entity.set_commit_data(f.entity_data(NAME, VALUE2));

    // No verification is necessary. SetCommitData shouldn't DCHECK.
}

// Tests the scenario where a local creation conflicts with a remote deletion,
// where usually (and in this test) local wins. In this case, the remote update
// should be ignored but the server IDs should be updated.
#[test]
fn local_creation_conflicts_with_server_tombstone() {
    let f = Fixture::new();
    let mut entity = f.create_new();
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE1),
        EntitySpecifics::default(),
        None,
    );

    assert!(entity.is_unsynced());
    assert!(entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(entity.has_commit_data());
    assert!(!entity.metadata().is_deleted());
    assert!(entity.metadata().server_id().is_empty());

    // Before anything gets committed, we receive a remote tombstone, but local
    // would usually win so the remote update is ignored.
    let tombstone = f.tombstone(ID, NAME, SystemClock.now(), 2);
    entity.record_ignored_remote_update(&tombstone);

    assert_eq!(ID, entity.metadata().server_id());
    assert!(entity.is_unsynced());
    assert!(entity.requires_commit_request());
    assert!(!entity.requires_commit_data());
    assert!(entity.has_commit_data());
    assert!(!entity.metadata().is_deleted());

    // Generate a commit request. The server ID should have been reused from the
    // otherwise ignored update.
    let request = commit_request(&mut entity);
    assert_eq!(ID, request_entity(&request).id);
}

#[test]
fn updates_specifics_cache_on_remote_updates() {
    let f = Fixture::new();
    let mut entity = f.create_new();
    let mtime = SystemClock.now();
    let update = f.update(ID, NAME, VALUE1, mtime, 10);
    let specifics_for_caching = generate_specifics(NAME, VALUE2);
    entity.record_accepted_remote_update(
        &f.primitives,
        &update,
        specifics_for_caching.clone(),
        None,
    );
    assert_eq!(
        specifics_for_caching.encode(),
        entity.metadata().possibly_trimmed_base_specifics().encode()
    );
}

#[test]
fn updates_specifics_cache_on_local_updates() {
    let f = Fixture::new();
    let mut entity = f.create_new();
    let specifics_for_caching = generate_specifics(NAME, VALUE2);
    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE1),
        specifics_for_caching.clone(),
        None,
    );
    assert_eq!(
        specifics_for_caching.encode(),
        entity.metadata().possibly_trimmed_base_specifics().encode()
    );
}

#[test]
fn local_deletion_records_version_info() {
    let f = Fixture::new();
    let mut entity = f.create_new();
    entity.record_local_deletion(
        &DeletionOrigin::from_location(from_here!()),
        CHROMIUM_VERSION,
    );
    assert_eq!(CHROMIUM_VERSION, entity.metadata().deleted_by_version());
}

#[test]
fn should_create_and_commit_new_local_shared_item() {
    let f = Fixture::new();
    let creator_user_id = GaiaId::new("creator_user_id".to_owned());
    let updater_user_id = GaiaId::new("updater_user_id".to_owned());

    let mut entity = f.create_new();
    entity.record_local_update(
        &f.primitives,
        f.shared_tab_group_entity_data(
            "guid",
            CollaborationMetadata::for_local_change(
                // changed_by
                &creator_user_id,
                &CollaborationId::new("collaboration".to_owned()),
            ),
        ),
        EntitySpecifics::default(),
        None,
    );
    assert_eq!("", entity.metadata().server_id());
    assert_eq!(UNCOMMITTED_VERSION, entity.metadata().server_version());
    assert_eq!(
        "collaboration",
        entity.metadata().collaboration().collaboration_id()
    );
    assert_eq!(
        creator_user_id.to_string(),
        entity
            .metadata()
            .collaboration()
            .last_update_attribution()
            .obfuscated_gaia_id()
    );

    // The same user ID is used as a creator for the first time.
    assert_eq!(
        creator_user_id.to_string(),
        entity
            .metadata()
            .collaboration()
            .creation_attribution()
            .obfuscated_gaia_id()
    );
    assert!(entity.is_unsynced());

    // Generate a commit request.
    let request = commit_request(&mut entity);
    let data = request_entity(&request);
    let collaboration = data
        .collaboration_metadata
        .as_ref()
        .expect("the request has collaboration metadata");
    assert_eq!("collaboration", collaboration.collaboration_id().value());

    // Verify that creator is not updated on the next local update.
    entity.record_local_update(
        &f.primitives,
        f.shared_tab_group_entity_data(
            "guid",
            CollaborationMetadata::for_local_change(
                // changed_by
                &updater_user_id,
                &CollaborationId::new("collaboration".to_owned()),
            ),
        ),
        EntitySpecifics::default(),
        None,
    );
    assert_eq!(
        updater_user_id.to_string(),
        entity
            .metadata()
            .collaboration()
            .last_update_attribution()
            .obfuscated_gaia_id()
    );
    assert_eq!(
        creator_user_id.to_string(),
        entity
            .metadata()
            .collaboration()
            .creation_attribution()
            .obfuscated_gaia_id()
    );
    assert_ne!(
        entity
            .metadata()
            .collaboration()
            .last_update_attribution()
            .obfuscated_gaia_id(),
        entity
            .metadata()
            .collaboration()
            .creation_attribution()
            .obfuscated_gaia_id()
    );
}

#[test]
fn should_create_new_remote_shared_item() {
    let f = Fixture::new();
    let creator_user_id = "creator_user_id";
    let updater_user_id = "updater_user_id";

    let mut entity = f.create_new();
    let mtime = SystemClock.now();

    let collaboration_remote_proto = SyncEntity_CollaborationMetadata {
        collaboration_id: Some("collaboration".to_owned()),
        creation_attribution: Some(SyncEntity_CollaborationMetadata_Attribution {
            obfuscated_gaia_id: Some(creator_user_id.to_owned()),
            ..SyncEntity_CollaborationMetadata_Attribution::default()
        }),
        last_update_attribution: Some(SyncEntity_CollaborationMetadata_Attribution {
            obfuscated_gaia_id: Some(updater_user_id.to_owned()),
            ..SyncEntity_CollaborationMetadata_Attribution::default()
        }),
        ..SyncEntity_CollaborationMetadata::default()
    };

    let update = f.shared_tab_group_update(
        ID,
        "guid",
        mtime,
        /*version=*/ 10,
        CollaborationMetadata::from_remote_proto(&collaboration_remote_proto),
    );
    entity.record_accepted_remote_update(&f.primitives, &update, EntitySpecifics::default(), None);

    assert_eq!(ID, entity.metadata().server_id());
    assert_eq!(
        "collaboration",
        entity.metadata().collaboration().collaboration_id()
    );
    assert_eq!(
        entity
            .metadata()
            .collaboration()
            .creation_attribution()
            .obfuscated_gaia_id(),
        creator_user_id
    );
    assert_eq!(
        entity
            .metadata()
            .collaboration()
            .last_update_attribution()
            .obfuscated_gaia_id(),
        updater_user_id
    );
}

#[test]
fn should_populate_collaboration_for_tombstones() {
    let f = Fixture::new();
    let mut entity = f.create_new();
    entity.record_local_update(
        &f.primitives,
        f.shared_tab_group_entity_data(
            "guid",
            CollaborationMetadata::for_local_change(
                // changed_by
                &GaiaId::new(String::new()),
                &CollaborationId::new("collaboration".to_owned()),
            ),
        ),
        EntitySpecifics::default(),
        None,
    );
    entity.record_local_deletion(&DeletionOrigin::unspecified(), CHROMIUM_VERSION);

    let request = commit_request(&mut entity);

    let data = request_entity(&request);
    let collaboration = data
        .collaboration_metadata
        .as_ref()
        .expect("the request has collaboration metadata");
    assert_eq!("collaboration", collaboration.collaboration_id().value());
}

// Verifies that `ProcessorEntity` holds back commit requests while an
// attachment upload is pending, deletes the staging file and populates
// `EntityData::attachment_metadata` once the upload completes.
#[test]
fn should_hold_back_commit_while_attachment_upload_pending() {
    let f = Fixture::new();
    let mut entity = f.create_unsynced();
    let file_path = f.create_staging_file();

    // Queuing the upload and recording the resumable session URL both hold back
    // the entity from commit requests.
    entity.record_attachment_upload_queued(&file_path);
    assert!(!entity.requires_commit_request());

    entity.record_attachment_upload_resume_url_received(&gurl(UPLOAD_URL));
    assert!(!entity.requires_commit_request());

    // Completing the upload unblocks the commit request and deletes the staging
    // file asynchronously on a background sequence.
    entity.record_attachment_upload_completed(TEMPORARY_BLOB_ID);
    assert!(entity.requires_commit_request());
    assert!(!file_path.exists());

    let mut request = CommitRequestData::default();
    entity.initialize_commit_request_data(&mut request);
    assert_eq!(
        request_entity(&request).attachment_metadata,
        Some(AttachmentMetadata::for_new(TEMPORARY_BLOB_ID.to_owned()))
    );
}

// Verifies that `RecordAttachmentUploadFailed()`,
// `ClearPendingAttachmentUpload()`, `RecordLocalDeletion()`, and
// `RecordForcedRemoteUpdate()` clear the pending upload and delete the staging
// file on disk, with `RecordAttachmentUploadFailed()` not invoking the
// already-completed upload's cancellation callback.
#[test]
fn should_cancel_pending_attachment_upload_and_delete_staging_file() {
    let f = Fixture::new();
    let mut entity = f.create_unsynced();
    let file_path0 = f.create_staging_file();

    // Recording a failed upload clears the in-flight state, cancels the pending
    // upload, unblocks commit requests, and deletes the staging file without
    // invoking the already-finished upload's cancellation callback.
    let unused_cancel_called = Rc::new(Cell::new(false));
    entity.record_attachment_upload_queued(&file_path0);
    assert!(!entity.has_attachment_upload_in_progress());
    let flag = unused_cancel_called.clone();
    entity.record_attachment_upload_started(Box::new(move || flag.set(true)));
    assert!(entity.has_attachment_upload_in_progress());
    entity.record_attachment_upload_failed();
    assert!(!entity.has_attachment_upload_in_progress());
    assert!(!unused_cancel_called.get());
    assert!(!entity.has_pending_attachment_upload());
    assert!(entity.requires_commit_request());
    assert!(!file_path0.exists());

    // Cancelling an active upload invokes the registered cancel callback, clears
    // `pending_upload`, and deletes the staging file on a background sequence.
    let file_path1 = f.create_staging_file();
    let cancel_called = Rc::new(Cell::new(false));
    entity.record_attachment_upload_queued(&file_path1);
    let flag = cancel_called.clone();
    entity.record_attachment_upload_started(Box::new(move || flag.set(true)));
    entity.clear_pending_attachment_upload();

    assert!(cancel_called.get());
    assert!(!entity.has_pending_attachment_upload());
    assert!(!entity.has_attachment_upload_in_progress());
    assert!(!file_path1.exists());

    // `RecordForcedRemoteUpdate()` also cancels any pending upload and deletes
    // its staging file.
    let file_path2 = f.create_staging_file();
    let cancel_called2 = Rc::new(Cell::new(false));
    entity.record_attachment_upload_queued(&file_path2);
    let flag = cancel_called2.clone();
    entity.record_attachment_upload_started(Box::new(move || flag.set(true)));
    let update = f.update(ID, NAME, VALUE2, SystemClock.now(), /*version=*/ 1);
    entity.record_forced_remote_update(&f.primitives, &update, EntitySpecifics::default(), None);

    assert!(cancel_called2.get());
    assert!(!entity.has_pending_attachment_upload());
    assert!(!file_path2.exists());
}

// Verifies that `SetCommitData()` populates `EntityData::attachment_metadata`
// from `EntityMetadata` when a completed `temporary_blob_id` is present, and
// omits it once a commit response has cleared `temporary_blob_id`.
#[test]
fn should_populate_attachment_in_set_commit_data() {
    let f = Fixture::new();
    let mut entity = f.create_unsynced();
    entity.record_attachment_upload_queued(Path::new(FILE_PATH));
    entity.record_attachment_upload_resume_url_received(&gurl(UPLOAD_URL));
    entity.record_attachment_upload_completed(TEMPORARY_BLOB_ID);

    // Restore from persisted `EntityMetadata` so cached `commit_data_` is empty
    // and must be populated via `SetCommitData()` (simulating browser restart).
    let persisted = entity.metadata().clone();
    let mut entity = f.restore_from_metadata(persisted);
    entity.set_commit_data(f.entity_data(NAME, VALUE1));

    assert_eq!(
        commit_data(&entity).attachment_metadata,
        Some(AttachmentMetadata::for_new(TEMPORARY_BLOB_ID.to_owned()))
    );

    // Commit and receive a commit response that replaces `temporary_blob_id` with
    // the server-assigned `attachment_id`. A subsequent specifics-only
    // `RecordLocalUpdate()` must not populate an attachment without a pending
    // `temporary_blob_id`.
    let request = commit_request(&mut entity);
    let mut response = generate_ack_data(&request, ID, /*version=*/ 1);
    response.attachment_id = Some(AttachmentId::new("attachment_id_123".to_owned()));
    entity.receive_commit_response(&response, /*commit_only=*/ false);
    assert!(entity.metadata().attachment_metadata().has_attachment());
    assert!(!entity
        .metadata()
        .attachment_metadata()
        .attachment()
        .has_temporary_blob_id());
    assert_eq!(
        "attachment_id_123",
        entity
            .metadata()
            .attachment_metadata()
            .attachment()
            .attachment_id()
    );

    entity.record_local_update(
        &f.primitives,
        f.entity_data(NAME, VALUE2),
        EntitySpecifics::default(),
        None,
    );
    assert_eq!(None, commit_data(&entity).attachment_metadata);
}

// Verifies that `PauseAttachmentUpload()` runs the registered abort callback,
// clears the in-flight upload state, and preserves the pending upload metadata,
// staging file on disk, and commit holdback so the upload can be resumed later.
#[test]
fn should_pause_attachment_upload_and_retain_pending_state() {
    // Queue an attachment upload, record its resumable upload URL, and mark the
    // upload as in flight with an abort callback.
    let f = Fixture::new();
    let mut entity = f.create_unsynced();
    let file_path = f.create_staging_file();
    let abort_called = Rc::new(Cell::new(false));
    entity.record_attachment_upload_queued(&file_path);
    entity.record_attachment_upload_resume_url_received(&gurl(UPLOAD_URL));
    let flag = abort_called.clone();
    entity.record_attachment_upload_started(Box::new(move || flag.set(true)));
    assert!(entity.has_attachment_upload_in_progress());

    // Pausing the upload runs the abort callback and clears in-flight state while
    // keeping `pending_upload`, the staging file on disk, and the commit holdback.
    entity.pause_attachment_upload();

    assert!(abort_called.get());
    assert!(!entity.has_attachment_upload_in_progress());
    assert!(entity.has_pending_attachment_upload());
    assert!(!entity.requires_commit_request());
    assert!(file_path.exists());
    assert_eq!(
        UPLOAD_URL,
        entity
            .metadata()
            .attachment_metadata()
            .pending_upload()
            .upload_url()
    );

    // Calling `PauseAttachmentUpload()` again when no upload is in progress is a
    // no-op and retains the pending upload metadata and staging file.
    entity.pause_attachment_upload();
    assert!(entity.has_pending_attachment_upload());
    assert!(file_path.exists());
}
