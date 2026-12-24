// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of components/sync/engine/loopback_server (Chromium commit
//! 82fdee4bb47d792243af8d5b45839a53d47817dc).
//!
//! Covered C++ files:
//! - components/sync/engine/loopback_server/loopback_server_entity.cc: only
//!   the ID functions (CreateId, GetTopLevelId, GetDataTypeFromId,
//!   GetInnerIdFromId, GetMigrationVersionFromId and the ID part of
//!   MigrateToNewVersionForTesting). See the `entity_id` module.
//!
//! ## Not ported
//! - loopback_server_entity.h and the rest of loopback_server_entity.cc: the
//!   entity base class holds protobuf EntitySpecifics and writes SyncEntity
//!   and LoopbackServerEntity messages. The generated protocol code is not in
//!   this workspace.
//! - loopback_server.h and loopback_server.cc: the server handles
//!   ClientToServerMessage protobufs, keeps entities in a map and persists them
//!   to a file. It depends on the protocol messages and on the file system.
//! - loopback_server_bookmark_migration.h and .cc: rewrites SyncEntity protobufs
//!   and depends on the bookmark entity and the protocol.
//! - loopback_connection_manager.h and .cc: a ServerConnectionManager subclass
//!   that parses and serializes protobufs and uses signin and net types.
//! - persistent_bookmark_entity.h and .cc, persistent_permanent_entity.h and
//!   .cc: their state is protobuf EntitySpecifics, and they call the default
//!   field helpers and the protocol. Their ID rules are the functions in
//!   `entity_id`, but the entity types themselves are not ported.
//! - persistent_tombstone_entity.h and .cc, persistent_unique_client_entity.h
//!   and .cc: same reason as the entities above.
//!
//! ## Tests not ported
//! - loopback_server_unittest.cc, loopback_server_bookmark_migration_unittest.cc,
//!   persistent_bookmark_entity_unittest.cc, persistent_permanent_entity_unittest.cc,
//!   persistent_tombstone_entity_unittest.cc and
//!   persistent_unique_client_entity_unittest.cc: they use protobuf messages
//!   and the entity types, which are not ported.
//! - The C++ has no unit test for the ID functions. The tests in `entity_id`
//!   were written by reading the C++ code. Their field numbers and root tags
//!   come from a test mapping, not from the protocol.
//!
//! ## Differences from the C++
//! - The global data type helpers are replaced by the `DataTypeMapping` trait,
//!   which the caller implements.
//! - The C++ DataType enum is replaced by a generic type parameter. UNSPECIFIED
//!   is the value returned by `DataTypeMapping::unspecified`.
//! - Integer parsing uses `chromium_base::strings::string_to_int`.

pub mod entity_id;
