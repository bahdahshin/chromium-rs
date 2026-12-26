// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/sync/engine/loopback_server.
//!
//! ## State
//!
//! This crate has not been accepted, because only the loading of the state
//! file, the progress tokens and the bookmark migration were compared with the
//! C++, and two tests of the migration are not ported.
//!
//! ## C++ files covered
//!
//! - components/sync/engine/loopback_server/loopback_server_entity.h, ported
//!   to [`loopback_server_entity`]
//! - components/sync/engine/loopback_server/loopback_server_entity.cc, ported
//!   to [`loopback_server_entity`] and [`entity_id`]
//! - components/sync/engine/loopback_server/persistent_permanent_entity.h and
//!   .cc, ported to [`persistent_permanent_entity`]
//! - components/sync/engine/loopback_server/persistent_bookmark_entity.h and
//!   .cc, ported to [`persistent_bookmark_entity`]
//! - components/sync/engine/loopback_server/loopback_server_bookmark_migration.h
//!   and .cc, ported to [`loopback_server_bookmark_migration`]
//! - components/sync/engine/loopback_server/loopback_server.h and .cc, ported
//!   to [`loopback_server`]
//! - components/sync/engine/loopback_server/loopback_connection_manager.h and
//!   .cc, ported to [`loopback_connection_manager`]
//!
//! ## Not ported
//!
//! - persistent_tombstone_entity.h and .cc, and persistent_unique_client_entity.h
//!   and .cc: the server creates these entities through
//!   [`environment::LoopbackEnv`], because their files are in another slice.
//! - The `base::ImportantFileWriter` batching. Writes happen in
//!   `LoopbackServer::flush_to_disk`, which runs when the server is dropped and
//!   after a migration for testing. The C++ writer also writes after a delay on
//!   its task runner, and this port has no task runner.
//! - The `DLOG`, `DVLOG` and `UMA_HISTOGRAM_*` calls, except for the two
//!   histograms that the state file records, which go through
//!   `LoopbackEnv::record_histogram`.
//! - The `sequence_checker_` checks, and the `FakeServer` friend class.
//! - The `ServerConnectionManager` base class and `HttpResponse` beyond the two
//!   fields that `PostBuffer` sets.
//! - `ProgressMarkerMap` is not ported. The progress markers that
//!   `AreProgressMarkersUpToDateForTesting` takes are a map from data type to
//!   the serialized `DataTypeProgressMarker`.
//!
//! ## Tests not ported
//!
//! - loopback_server_unittest.cc: all 14 tests are ported in
//!   `loopback_server::tests`, with `PostAndProcessHeaders` replaced by
//!   `LoopbackConnectionManager::post_buffer`.
//! - loopback_server_bookmark_migration_unittest.cc: not ported. It uses real
//!   `ClientTagHash` values and `UniquePosition` encodings, which this crate
//!   takes from `LoopbackEnv`.
//! - persistent_bookmark_entity_unittest.cc: `CreateNew`, `CreateFromEntity`
//!   and most of `CreateUpdatedVersion` are ported in
//!   `persistent_bookmark_entity::tests`. Not ported: the step of
//!   `CreateUpdatedVersion` that replaces a non-bookmark server entity, which
//!   needs `PersistentUniqueClientEntity::CreateFromSpecificsForTesting`, a
//!   file that is not ported here.
//! - persistent_permanent_entity_unittest.cc: its tests are ported in
//!   `persistent_permanent_entity::tests`.
//!
//! ## Differences from the C++
//!
//! - `ClientTagHash::FromUnhashed`, `UniquePosition`, the random UUID and the
//!   clock are taken through [`environment::LoopbackEnv`].
//! - Entities are `Box<dyn LoopbackServerEntity>`, and the base class state is
//!   `EntityBase`.
//! - `ParseFromString` failures give an empty message in
//!   `LoopbackConnectionManager::post_buffer`. The C++ keeps the fields read
//!   before the error.
//! - The integer parsers keep a partial value on failure, as the C++ does.
//!   `base::StringToInt` is not reproduced beyond the value rules in
//!   `loopback_server`.
//! - `IsChild` follows parents without recursion, and stops at a cycle. The C++
//!   recursion has no limit.
//! - The observer is owned by the server, not a raw pointer.

pub mod entity_id;
pub mod environment;
pub mod loopback_connection_manager;
pub mod loopback_server;
pub mod loopback_server_bookmark_migration;
pub mod loopback_server_entity;
pub mod persistent_bookmark_entity;
pub mod persistent_permanent_entity;
pub mod uuid_text;

#[cfg(test)]
mod test_env;
