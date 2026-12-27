// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the affiliations, client update protocol (CUP), contextual search,
//! tracing state, named Mojo IPC server, APDU and PE type definitions from the
//! Chromium C++ slice `components-affiliations-s1`.
//!
//! The covered C++ files are listed in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `components/affiliations/core/browser/sql/database.cc`: the SQL database
//!   layer is `sql-s2`, and SQLTableBuilder is written against its
//!   `DatabaseHost` trait.
//! - Windows, Apple and Android branches: `EndpointOptions` Windows fields and
//!   constructor, the Apple `ConnectToServer` branch, and the Android-only
//!   code in `named_mojo_ipc_server`.
//! - `SANITIZED_OBJECT` and the other sanitizer-only helpers.
//! - `RegisterPrefs` in `pref_names.cc` of the background tracing code. The
//!   pref name is ported; the registration is the prefs layer's job.
//! - The lens `ContextualInputData` implementations beyond the trait itself.
//! - ML-DSA-44 signing and verification: the tree has no implementation, so
//!   `cup::MlDsa44Verifier` is a trait that the caller supplies.
//! - The Mojo platform layer (`NamedPlatformChannel`, invitation flags beyond
//!   `MOJO_SEND_INVITATION_FLAG_NONE`): `NamedPlatformChannelConnector` is a
//!   trait that the caller supplies.
//! - Logging: `LOG(ERROR)` in `sql_table_builder` is written with `eprintln!`
//!   and `DCHECK` with `debug_assert!`.
//!
//! ## Tests not ported
//!
//! - `sql_table_builder_unittest.cc`: 15 of the 23 `TEST_F` cases are ported.
//!   `SealVersion_0`, `AddColumn`, `AddIndex`, `AddIndexOnMultipleColumns`,
//!   the four `RenameColumn_*` cases, the two `DropColumn_*` cases,
//!   `MigrateFrom_AddPrimaryKey`, `MigrateFrom_RenameAndAddColumns` and
//!   `MigrateFrom_RenameAndAddAndDropColumns` check the statements that the
//!   builder runs, with a recording database, instead of the schema of a real
//!   table. The two `MigrateFromWith*Callback` cases are the same as
//!   `migrate_from_runs_the_callback_once_per_step` and
//!   `migrate_from_stops_when_the_callback_fails`. The tree has no SQLite
//!   engine: `sql-s2` is a trait, and its fake database is only built for its
//!   own tests. Not ported, for that reason: `MigrateFrom`, which checks the
//!   rows of a table after a migration, and all seven
//!   `MigrateFrom_WithForeignKey_*` cases, which check foreign key behaviour.
//! - `cup_unittest.cc`: `PrepareRequestParameters` is ported with a raw key
//!   constructor instead of an SPKI, and a counting RNG. `ValidateResponse_
//!   TestETagParsing` and `ValidateResponse_TestSigning` are ported with a
//!   stand-in for ML-DSA-44, because the tree has no signer: the signature is
//!   the SHA-256 of the signed message, padded to 2,420 bytes, and the verifier
//!   is the trait `MlDsa44Verifier`. The `CupTestOneInputDoesNotCrash` fuzz
//!   test is not ported: the fuzztest framework is not in the tree.
//! - `background_tracing_state_manager_unittest.cc`: all 5 `TEST_F` cases are
//!   ported, with the JSON comparison replaced by `Dict` equality.
//! - `apdu_unittest.cc`: all 5 cases are ported.
//!
//! ## Differences from the C++
//!
//! - Prefs and observers are shared through `Rc` and `Weak` instead of raw
//!   pointers and `WeakPtr`. `AsWeakPtr` is `Rc::downgrade`.
//! - `BackgroundTracingStateManager` is a thread-local singleton that holds a
//!   `Weak`. `create_instance` and `get_instance` follow `CreateInstance` and
//!   `GetInstance`.
//! - `MatchType` and the APDU `Status` are newtypes over `i32`, and the bit
//!   operators are `BitAnd` and `BitOr`.
//! - `FileInfo::file_token` is `Option<UnguessableToken>`. `None` replaces the
//!   empty token, because `UnguessableToken` has no empty value.
//! - `MessagePipeId` is an enum (`UseIsolatedConnection`, `Number`, `Name`).
//! - `Cup::new` parses the SubjectPublicKeyInfo through the `KeyLibrary` trait
//!   of `crypto-s2`, and `from_mldsa44_raw_public_key` takes the raw key. The
//!   `CHECK`s become `assert!`.
//! - `ContextualSearchErrorPage`, `ContextUploadStatus` and the other enums are
//!   `#[repr(i32)]` with `MAX_VALUE` constants.

pub mod affiliation_service;
pub mod affiliation_source;
pub mod apdu_command;
pub mod apdu_response;
pub mod background_tracing_state_manager;
pub mod connection_info;
pub mod contextual_search_types;
pub mod cup;
pub mod endpoint_options;
pub mod lens_overlay_mime_type;
pub mod match_type;
pub mod named_mojo_ipc_server_client_util;
pub mod sql_table_builder;
pub mod tracing_switches;
pub mod type_win_pe;
