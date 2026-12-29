// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `components/leveldb_proto/internal/shared_proto_database_client.h`
//! that [`crate::shared_proto_database::SharedProtoDatabase`] uses.
//!
//! The C++ client is a `UniqueProtoDatabase` that prefixes every key with the
//! database type. Its other methods are in `shared_proto_database_client.cc`,
//! which is not in this slice, so they are not here. This struct holds what the
//! shared database reads and writes: the prefix, the migration status and the
//! parent database.

use std::rc::Weak;

use chromium_proto::components::leveldb_proto::internal::proto::shared_db_metadata::SharedDBMetadataProto_MigrationStatus;
use components_history_s1::proto_database::UpdateCallback;
use components_leveldb_proto_s1::proto_leveldb_wrapper::ProtoLevelDbWrapper;
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

use crate::shared_proto_database::SharedProtoDatabase;

/// `SharedProtoDatabaseClient::PrefixForDatabase`: `"%d_"` of the database
/// type. It is the client database ID that the shared database uses.
pub fn prefix_for_database(db_type: ProtoDbType) -> String {
    format!("{}_", db_type as i32)
}

/// The part of `SharedProtoDatabaseClient` that the shared database calls.
pub struct SharedProtoDatabaseClient {
    db_wrapper: ProtoLevelDbWrapper,
    /// `prefix_`: the client database ID, which prefixes the keys of the client.
    prefix: String,
    /// `parent_db_`: the shared database that owns the client's data. It is a
    /// `Weak`, so a client does not keep the database alive.
    parent_db: Weak<SharedProtoDatabase>,
    /// `migration_status_`.
    migration_status: SharedDBMetadataProto_MigrationStatus,
}

impl SharedProtoDatabaseClient {
    /// The constructor that `SharedProtoDatabase::GetClientInternal` calls:
    /// `SharedProtoDatabaseClient(db_wrapper, db_type, parent_db)`.
    pub fn new(
        db_wrapper: ProtoLevelDbWrapper,
        db_type: ProtoDbType,
        parent_db: Weak<SharedProtoDatabase>,
    ) -> Self {
        Self {
            db_wrapper,
            prefix: prefix_for_database(db_type),
            parent_db,
            migration_status: SharedDBMetadataProto_MigrationStatus::MIGRATION_NOT_ATTEMPTED,
        }
    }

    /// `client_db_id()`: the prefix of the client.
    pub fn client_db_id(&self) -> &str {
        &self.prefix
    }

    /// `set_migration_status`.
    pub fn set_migration_status(
        &mut self,
        migration_status: SharedDBMetadataProto_MigrationStatus,
    ) {
        self.migration_status = migration_status;
    }

    /// `migration_status()`.
    pub fn migration_status(&self) -> SharedDBMetadataProto_MigrationStatus {
        self.migration_status
    }

    /// The wrapper that the client reads and writes its data through.
    pub fn db_wrapper(&self) -> &ProtoLevelDbWrapper {
        &self.db_wrapper
    }

    /// The shared database that this client belongs to.
    pub fn parent_db(&self) -> &Weak<SharedProtoDatabase> {
        &self.parent_db
    }
}

/// `SharedProtoDatabaseClient::DestroyObsoleteSharedProtoDatabaseClients`: the
/// removal of the data of the clients that are no longer used. The code is in
/// `shared_proto_database_client.cc`, which is not in this slice, so the caller
/// supplies it.
pub trait ObsoleteClientsCleaner {
    /// Removes the data of the obsolete clients through `db_wrapper`, then runs
    /// `done` with whether every removal succeeded.
    fn destroy_obsolete_shared_proto_database_clients(
        &self,
        db_wrapper: ProtoLevelDbWrapper,
        done: UpdateCallback,
    );
}
