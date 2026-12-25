// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync_device_info`,
//! `components/strike_database`, `components/url_pattern` and
//! `components/webdata/common`.
//!
//! ## C++ files covered
//!
//! - `components/sync_device_info/device_info.h` and `.cc`: [`device_info`]
//! - `components/strike_database/strike_database_base.h` and `.cc`:
//!   [`strike_database_base`]
//! - `components/strike_database/strike_database.h` and `.cc`:
//!   [`strike_database`]
//! - `components/strike_database/strike_data.proto`: [`strike_data`]
//! - `components/webdata/common/web_data_results.h`: [`web_data_results`]
//! - `components/webdata/common/web_data_service_base.h` and `.cc`:
//!   [`web_data_service_base`]
//! - `components/webdata/common/web_database_table.h` and `.cc`:
//!   [`web_database_table`]
//! - `components/webdata/common/web_database.h` and `.cc`: [`web_database`]
//!
//! ## Not ported
//!
//! - `components/url_pattern/simple_url_pattern_matcher.h` and `.cc`: only
//!   `IsAbsolutePathname` is ported, in [`simple_url_pattern_matcher`]. The
//!   matcher itself is built on `third_party/liburlpattern` and `re2`, which no
//!   crate ports. Those functions are marked `missing` in `PORTED.tsv`.
//! - `components/url_pattern/url_pattern_util.h` and `.cc` are not in this
//!   slice.
//!
//! ## Tests not ported
//!
//! - `components/url_pattern/simple_url_pattern_matcher_unittest.cc`: needs the
//!   matcher above.
//! - `components/webdata/common/web_data_service_base_unittest.cc`
//!   (`InitFailureCallback`): it opens a real `WebDatabaseService` on an invalid
//!   path, which is not in this crate. The trait [`web_data_service_base::WebDatabaseServiceApi`]
//!   is ported, but a fake of it would not reproduce the failure.
//! - `components/webdata/common/web_database_unittest.cc`: these 7 tests are
//!   not ported, because they need real files or real SQLite locks and drive
//!   errors: `InitPreservesCompatibleFutureVersion`,
//!   `InitRazesIncompatibleOldVersion`, `InitRazesIncompatibleFutureVersion`,
//!   `InitFailureCouldNotOpenIfWriteLockHeld`,
//!   `InitFailureCommitFailsIfReadLockHeld`, `InitSharesReadLockIfDbExists` and
//!   `InitFailureDatabaseLockedIfDriveIsFull`. `InitSuccess` is covered by
//!   `fresh_database_initializes_at_current_version`. The five init failures
//!   `InitFailureCouldNotRazeIncompatibleVersion`, `InitFailureMetaTableInitFailed`,
//!   `InitFailureMigrationError`, `InitFailureFailedToCreateTable` and
//!   `InitFailureFailedToCommitInitTransaction` are ported in [`web_database`]
//!   with a fake connection or table that fails the same step, not with a file
//!   on disk.
//! - `components/strike_database/strike_database_unittest.cc`: all ten tests
//!   are ported in [`strike_database`], with an in-memory [`strike_database::ProtoDatabase`].
//!
//! ## Differences from the C++
//!
//! - The leveldb `ProtoDatabase` and the SQLite connection are traits that the
//!   caller implements. Both are synchronous: C++ runs its callbacks later on
//!   the database sequence, and here they run before the call returns.
//! - `StrikeDatabase` is not a singleton. The owner holds it and passes `&mut`.
//!   The task runner that C++ creates for the database is not used.
//! - `WebDatabase` takes its connection from the caller. The page size, cache
//!   size, WAL mode and transaction feature of `WebDatabase()` are values in
//!   `WebDatabaseOptions`; the caller applies the connection options when it
//!   opens the connection.
//!   The `CHECK_IS_TEST()` guard for a missing encryptor is not ported.
//! - `sql::MetaTable` works through the same connection as the database, since
//!   [`third_party_api::sql::Database`] has its version number methods.
//! - The tables of `WebDatabase` are kept in the order they were added. C++
//!   keeps them in a map keyed by pointer, so its order is not defined.
//! - `sql::InitStatus` has only the values `INIT_OK` and `INIT_FAILURE` here.
//! - Integer sums that overflow in C++ (undefined behaviour) saturate here.
//! - `WDResult::GetValue()` on a non-const result is `WDResult::take_value`,
//!   which consumes the result.
//! - `RefCountedDeleteOnSequence` is not ported: the owner drops the value.
//! - Keys and strings are `&str` and `String`, so they must be UTF-8. C++ strings
//!   may hold any bytes; the strike keys and device fields are text in practice.

pub mod device_info;
pub mod simple_url_pattern_matcher;
pub mod strike_data;
pub mod strike_database;
pub mod strike_database_base;
pub mod web_data_results;
pub mod web_data_service_base;
pub mod web_database;
pub mod web_database_table;
