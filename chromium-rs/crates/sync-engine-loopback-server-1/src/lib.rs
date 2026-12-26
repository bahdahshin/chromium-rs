// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/sync/engine/loopback_server.
//!
//! ## State
//!
//! Every file was compared with the C++ in review. The differences that remain
//! are listed under "Differences from the C++" below. The migration test omits
//! four assertions on the encoding of a unique position, which this crate
//! takes through `LoopbackEnv`.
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
//! - loopback_server_bookmark_migration_unittest.cc: both tests are ported in
//!   `loopback_server_bookmark_migration::tests`, with the tag hashes taken
//!   from `TestEnv`. Not checked: the four assertions on the encoding of the
//!   unique position (that the value is gone, that the compressed form is set,
//!   and that `UniquePosition::FromProto` is valid). That encoding is in
//!   components/sync/base/unique_position.cc, which this crate takes through
//!   `LoopbackEnv`, so the assertions test that component, not this crate.
//! - persistent_bookmark_entity_unittest.cc: all three tests are ported in
//!   `persistent_bookmark_entity::tests`. In `CreateUpdatedVersion`, the
//!   non-bookmark server entity is made by `LoopbackEnv::unique_client_from_entity`,
//!   not by `PersistentUniqueClientEntity::CreateFromSpecificsForTesting`,
//!   because that class is not ported here. The step tests the branch of this
//!   crate that handles a server entity that is not a bookmark.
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
//! - Protocol strings are UTF-8, because the wire layer of `chromium-proto`
//!   decodes `string` fields as `String`. A client message or a state file
//!   with other bytes in a string fails to decode: the message is handled as
//!   an empty message, and the state file is not loaded. The C++ keeps the
//!   bytes. Keystore keys are `Vec<u8>`, as in the C++.
//! - Where the C++ `CHECK`s a condition that the input can cause, this port
//!   does not crash. A NIGORI commit without a server entity fails the commit
//!   (`commit_entity` returns an empty ID). An ID for a type that is not a
//!   protocol type gives no prefix check on commit, and no entity is moved by
//!   `trigger_migration_for_testing`. The C++ `CHECK`s the other conditions of
//!   `TriggerMigrationForTesting` and `BuildEntryResponseForSuccessfulCommit`,
//!   and this port skips the step.
//! - `LoadStateFromFile` records the platform file error with the histogram
//!   value only. The C++ also gives the histogram the `-FILE_ERROR_MAX`
//!   boundary, which `LoopbackEnv::record_histogram` does not take.
//! - The `ClientTagHash` values in the tests come from `TestEnv`, which is a
//!   deterministic stand-in, because no crate has the real `ClientTagHash`. The
//!   expected hashes in the migration and bookmark tests therefore check the
//!   wiring and the ID format, not the hash values.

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
