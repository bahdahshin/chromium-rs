// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The services the loopback server takes from its caller.
//!
//! The C++ server uses the clock, random numbers, the file system, feature
//! flags, histograms, the client tag hash and unique positions from parts of
//! Chromium that are not ported to this workspace. Those calls go through
//! [`LoopbackEnv`]. The two entity types that the server creates from protocol
//! messages, tombstones and unique client entities, are created through the
//! same trait, because their files are not ported here either.

use std::path::Path;

use chromium_proto::components::sync::protocol::{
    sync_entity::SyncEntity, unique_position::UniquePosition,
};
use components_sync_base_2::DataType;

use crate::loopback_server_entity::LoopbackServerEntity;

/// Everything the loopback server needs from outside the ported code.
pub trait LoopbackEnv {
    /// `base::Time::Now().InMillisecondsSinceUnixEpoch()`.
    fn now_millis(&self) -> i64;

    /// `base::RandBytes()`: fills `out` with random bytes.
    fn random_bytes(&self, out: &mut [u8]);

    /// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
    fn random_uuid_v4(&self) -> String;

    /// `ClientTagHash::FromUnhashed(data_type, unhashed_tag).value()`. This is
    /// a hash, so the caller supplies it.
    fn client_tag_hash(&self, data_type: DataType, unhashed_tag: &str) -> String;

    /// `UniquePosition::FromProto(position)`, if it is valid. The result is the
    /// position in its protocol form, as `UniquePosition::ToProto()` gives it.
    fn valid_unique_position(&self, position: &UniquePosition) -> Option<UniquePosition>;

    /// `UniquePosition::InitialPosition(UniquePosition::RandomSuffix())`, in
    /// its protocol form.
    fn random_initial_unique_position(&self) -> UniquePosition;

    /// Whether `kSyncMigrateLoopbackServerBookmarksToClientTagHash` is enabled.
    fn migrate_bookmarks_feature_enabled(&self) -> bool;

    /// Opens the state file for reading. On failure, returns the
    /// `base::File::Error` value.
    fn open_state_file(&self, path: &Path) -> Result<(), i32>;

    /// `base::ReadFileToString()`. `None` if the file cannot be read.
    fn read_file(&self, path: &Path) -> Option<Vec<u8>>;

    /// Writes the whole file, as `base::ImportantFileWriter` does. Returns
    /// whether the write succeeded.
    fn write_file(&self, path: &Path, data: &[u8]) -> bool;

    /// `base::CreateDirectory()`.
    fn create_directory(&self, path: &Path) -> bool;

    /// `base::DeleteFile()`. The result is ignored, as in the C++ code.
    fn delete_file(&self, path: &Path);

    /// `base::CopyFile()`. Returns whether the copy succeeded.
    fn copy_file(&self, from: &Path, to: &Path) -> bool;

    /// Records a sample of the histogram `name`.
    fn record_histogram(&self, name: &str, sample: i64);

    /// `PersistentTombstoneEntity::CreateFromEntity(entity)`. Not ported here.
    fn tombstone_from_entity(&self, entity: &SyncEntity) -> Option<Box<dyn LoopbackServerEntity>>;

    /// `PersistentUniqueClientEntity::CreateFromEntity(entity, migration_version)`.
    /// Not ported here.
    fn unique_client_from_entity(
        &self,
        entity: &SyncEntity,
        migration_version: i32,
    ) -> Option<Box<dyn LoopbackServerEntity>>;
}
