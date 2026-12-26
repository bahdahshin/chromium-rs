// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `sql/initialization.{h,cc}`, `sql/statement.{h,cc}`,
//!   `sql/transaction.{h,cc}` and `sql/meta_table.{h,cc}`: in
//!   [`initialization`], [`statement`], [`transaction`] and [`meta_table`].
//! - `media/formats/hls/abr_algorithm.{h,cc}`, `security_metadata.{h,cc}` and
//!   `variable_dictionary.{h,cc}`: in [`abr_algorithm`], [`security_metadata`]
//!   and [`variable_dictionary`].
//! - `media/formats/webcodecs/webcodecs_encoded_chunk_stream_parser.{h,cc}`:
//!   in [`webcodecs_encoded_chunk_stream_parser`].
//! - `media/filters/audio_timestamp_validator.{h,cc}` and
//!   `video_cadence_estimator.{h,cc}`: in [`audio_timestamp_validator`] and
//!   [`video_cadence_estimator`].
//!
//! The modules [`database`], [`time_util`] and the `hls_*` modules are support
//! code. [`database`] holds the traits that stand in for the SQLite and
//! `sql::Database` APIs. The `hls_*` modules hold the parts of the HLS headers
//! that the variable dictionary needs.
//!
//! ## State
//!
//! This crate has not been accepted, because 56 C++ tests that need SQLite are
//! not ported, and several of its files were not compared with the C++.
//!
//! ## Not ported
//!
//! - `sql/database.{h,cc}` (`sql::Database`) and `sql/vfs_wrapper.h`. The
//!   database is supplied by the caller through the [`database::DatabaseHost`]
//!   trait, and the SQLite statement API through
//!   [`database::SqliteStatement`]. `ensure_vfs_wrapper` is a method of
//!   [`initialization::SqliteInitializer`].
//! - Tracing (`TRACE_EVENT`) in `sql/statement.cc`.
//! - `Statement::BindBlob(scoped_refptr<RefCountedMemory>)` takes a copy of
//!   the bytes; the C++ reference-counted memory and
//!   `Statement::TakeBlobMemory` are not modeled.
//! - The C++ `base::Location` arguments of the statement cache calls are
//!   replaced by `sql_s1::sql_from_here!()`, which records the file and line.
//! - `media/formats/hls/source_string.h`, `types.h` and `parse_status.h` are
//!   not ported as a whole. Only the parts that the variable dictionary uses
//!   are in `hls_source_string` (`SourceString`, `ResolvedSourceString`),
//!   `hls_types` (`VariableName`), and `hls_parse_status` (all
//!   `ParseStatusCode` values and the `ParseStatus` alias).
//! - `VideoCadenceEstimator::UpdateBresenhamCadenceEstimate` is declared in
//!   `video_cadence_estimator.h` but has no definition in any `.cc` file, so
//!   it is not ported.
//! - The `VideoCadenceEstimator` unit test helper `VerifyCadenceSequence` is
//!   not ported, since no C++ test uses it.
//!
//! ## Tests not ported
//!
//! Every TEST below needs a running SQLite database: its expected values are
//! read back from the database, or come from SQLite's fault injection. No
//! SQLite engine exists in this workspace, and `sql/database.cc`
//! (`sql::Database`) is in no slice, so the crate has only the
//! [`database::SqliteStatement`] and [`database::DatabaseHost`] traits and no
//! implementation of them. None of these tests is ported.
//!
//! `sql/statement_unittest.cc`, not ported (14 TEST_F):
//!
//! - `Assign`, `Run`, `DatabaseErrorCallbackCalledOnError`,
//!   `ScopedIgnoreError`, `Reset`, `BindInt64`, `BindInt64_FromUint64t`,
//!   `BindBlob`, `BindBlob_String16Overload`, `BlobStressTest`, `BindString`,
//!   `BindString_NullData`, `GetSQLStatementExcludesBoundValues` and
//!   `RunReportsPerformanceMetrics`: each one binds or steps through a real
//!   statement and reads the result back with SQL.
//! - `EscapeForLike` is ported: `escape_for_like` tests in `statement.rs`.
//!
//! `sql/transaction_unittest.cc`, not ported (31 TEST_F, TEST_P and death
//! tests). Each one begins, commits or rolls back a transaction on a real
//! database, and checks the table contents or the database state after it:
//!
//! - `Commit`, `CloseDatabase`, `RollbackOnDestruction`, `ExplicitRollback`,
//!   `NestedRollback`, `PoisonAndReopenDatabaseAfterNestedRollback`,
//!   `TransactionCommitWithPendingWriter`, `TransactionCommitWithActiveReader`,
//!   `TransactionCommitWithActiveTransaction`, `CreateTransactionOnRazedDB`,
//!   `BeginOnRazedDB`, `RollbackOnRazedDB`, `CommitOnRazedDB`,
//!   `CreateTransactionOnPoisonedDb`, `BeginOnPoisonedDb`,
//!   `RollbackOnPoisonedDb`, `CommitOnPoisonedDb`, `CreateTransactionOnClosedDb`,
//!   `BeginOnClosedDb`, `RollbackOnClosedDb`, `CommitOnClosedDb`,
//!   `BeginOnDestroyedDb`, `RollbackOnDestroyedDb`, `CommitOnDestroyedDb`,
//!   `BeginBeforeDbOpen`, `CloseDbInTransactionCommitErrorCallback` and
//!   `TransactionRollbackDiskUnusable` (a TEST_P over the journal modes).
//! - `TransactionBeginOutOfMemory`, `TransactionRollbackOutOfMemory` and
//!   `TransactionCommitOutOfMemory` use SQLite's memory fault injection.
//! - `CreateTransactionFromNullptr` (a death test) passes a null
//!   `sql::Database*`. Safe Rust has no null reference, and
//!   [`transaction::Transaction::new`] takes `&Rc<dyn DatabaseHost>`, so the
//!   case cannot be written.
//!
//! `sql/meta_table_unittest.cc`, not ported (all 11 TEST_F): `DoesTableExist`,
//! `DeleteTableForTesting`, `RazeIfIncompatiblePreservesDatabasesWithoutMetadata`,
//! `RazeIfIncompatibleRazesIncompatiblyOldTables`,
//! `RazeIfIncompatibleRazesIncompatiblyNewTables`,
//! `RazeIfIncompatibleDoesntRazeWhenItShouldnt`, `VersionNumber`,
//! `StringValue`, `IntValue`, `Int64Value` and `DeleteKey`. Each one creates
//! tables and meta values in a real database and reads them back.
//! - `media/formats/hls/abr_algorithm_unittest.cc` and
//!   `variable_dictionary_unittest.cc` are ported as `#[cfg(test)]` tests in
//!   `abr_algorithm.rs` and `variable_dictionary.rs`. The `security_metadata`
//!   tests are in `security_metadata.rs`, where the C++ has no unit test file.
//! - `media/filters/audio_timestamp_validator_unittest.cc` (the four `TEST_P`
//!   cases, each of which runs the eight parameter combinations in a loop)
//!   and `video_cadence_estimator_unittest.cc` are ported in their modules.
//! - No C++ test exists for `webcodecs_encoded_chunk_stream_parser`.
//!
//! ## Differences from the C++
//!
//! - `DCHECK` and `DCHECK_*` become `debug_assert!`, `CHECK` becomes
//!   `assert!`. `NOTREACHED()` in the WebCodecs parser's byte-stream methods
//!   (`AppendToParseBuffer` and `Parse`) becomes a `panic!` in every build,
//!   as in the C++.
//! - Callbacks are boxed closures. `StreamParser::process_chunks` takes the
//!   chunks by value, as the C++ `unique_ptr<BufferQueue>` does.
//! - `TimeDelta` has no `*` or `/` with `double` in `chromium-base`. The
//!   [`time_util`] functions do the same arithmetic, with the C++ checks.
//! - UMA histograms are recorded through `Histograms` for the cadence
//!   estimator, and through `DatabaseHost` for the statement and database
//!   metrics.
//! - Strings are bytes (`&[u8]`, `Vec<u8>`) where C++ uses `std::string`.
//!   `std::u16string` is `Vec<u16>`.
//! - Floating-point to integer conversions saturate, as Rust `as` does.
//! - `ColumnType` values that SQLite does not define map to `Null`.
//! - `Transaction` keeps a weak reference to the database. As the C++ weak
//!   pointer is, it is empty when the database is not open at creation, and
//!   the calls do nothing once the database is closed.
//! - `ParseStatus` is the `TypedStatus` of `media-base-s4`, and the HLS codes
//!   are generated from the C++ enum, with the same numbers.
//! - `WebCodecsEncodedChunkStreamParser` wraps `StreamParserBuffer` in
//!   [`webcodecs_encoded_chunk_stream_parser::WebCodecsEncodedChunk`], since
//!   the `MergeBuffer` trait of `media-base-s5` cannot be implemented here
//!   for a type from `media-base-s6`.

pub mod abr_algorithm;
pub mod audio_timestamp_validator;
pub mod database;
pub mod hls_parse_status;
pub mod hls_source_string;
pub mod hls_types;
pub mod initialization;
pub mod meta_table;
pub mod security_metadata;
pub mod statement;
pub mod time_util;
pub mod transaction;
pub mod variable_dictionary;
pub mod video_cadence_estimator;
pub mod webcodecs_encoded_chunk_stream_parser;
