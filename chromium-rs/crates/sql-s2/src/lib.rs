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
//! This crate has not been accepted, because 14 C++ tests of SQL statements
//! and three of transactions that do not depend on SQLite alone are not
//! ported.
//!
//! ## Not ported
//!
//! - `sql/database.{h,cc}` (`sql::Database`) and `sql/vfs_wrapper.h`. The
//!   database is supplied by the caller through the [`database::DatabaseHost`]
//!   trait, and the SQLite statement API through
//!   [`database::SqliteStatement`]. `ensure_vfs_wrapper` is a method of
//!   [`initialization::SqliteInitializer`].
//! - Tracing (`TRACE_EVENT`) in `sql/statement.cc`.
//! - The scripted database of the tests (`fake_database`, test builds only)
//!   is not SQLite, and it is not a part of the crate's API.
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
//! The tests of `sql/meta_table_unittest.cc` (11 TEST_F) and the 12 TEST_F of
//! `sql/transaction_unittest.cc` that check the order of the calls and the
//! state of a transaction are ported, against the scripted database of the
//! test-only module `fake_database`. It stands in for `sql::Database` and
//! `sqlite3_stmt`: it knows the SQL texts of these tests and nothing else. It
//! has one connection and no nested transactions, and it is not SQLite.
//!
//! `sql/transaction_unittest.cc`, not ported (19 of the 31 TEST_F, TEST_P and
//! death tests):
//!
//! - `NestedRollback` and `PoisonAndReopenDatabaseAfterNestedRollback` use
//!   the nesting counter and `Poison()` of `sql::Database`, which is in
//!   `sql/database.cc`, in no slice.
//! - `TransactionCommitWithPendingWriter`, `TransactionCommitWithActiveReader`
//!   and `TransactionCommitWithActiveTransaction` decide the commit result by
//!   SQLite's locking and by `RETURNING` statements, which the model does not
//!   have.
//! - `CreateTransactionOnRazedDB`, `BeginOnRazedDB`, `RollbackOnRazedDB` and
//!   `CommitOnRazedDB` use `Database::Raze()`, which is in `sql/database.cc`.
//! - `CreateTransactionOnPoisonedDb`, `BeginOnPoisonedDb`,
//!   `RollbackOnPoisonedDb` and `CommitOnPoisonedDb` use `Database::Poison()`,
//!   which is in `sql/database.cc`.
//! - `CreateTransactionFromNullptr` (a death test) passes a null
//!   `sql::Database*`. Safe Rust has no null reference, and
//!   [`transaction::Transaction::new`] takes `&Rc<dyn DatabaseHost>`, so the
//!   case cannot be written.
//! - `CloseDbInTransactionCommitErrorCallback` uses `sql/test`'s
//!   `DriveErrorTestVfs`, which is in no slice, and `Database::RazeAndPoison()`.
//! - `TransactionRollbackDiskUnusable` (a TEST_P) depends on SQLite's journal
//!   and WAL files under a failing file system.
//! - `TransactionBeginOutOfMemory`, `TransactionRollbackOutOfMemory` and
//!   `TransactionCommitOutOfMemory` use SQLite's heap limit.
//!
//! Ported: `Commit`, `CloseDatabase`, `RollbackOnDestruction`,
//! `ExplicitRollback`, `CreateTransactionOnClosedDb`, `BeginOnClosedDb`,
//! `RollbackOnClosedDb`, `CommitOnClosedDb`, `BeginOnDestroyedDb`,
//! `RollbackOnDestroyedDb`, `CommitOnDestroyedDb` and `BeginBeforeDbOpen`.
//!
//! `sql/statement_unittest.cc`, not ported (14 TEST_F). Each one prepares a
//! statement and then steps it, binds values or reads columns, and the result
//! is what SQLite returns: the rows of a query, the `SQLITE_MISMATCH` error
//! code, the expanded SQL text, the blob storage, or the histograms that
//! `Database` records. The model cannot run these queries, so none is ported:
//!
//! - `Assign` (the statement is prepared by SQLite's parser), `Run`, `Reset`,
//!   `BindInt64`, `BindInt64_FromUint64t`, `BindBlob`,
//!   `BindBlob_String16Overload`, `BlobStressTest`, `BindString` and
//!   `BindString_NullData` each step a real query and read the rows back.
//! - `DatabaseErrorCallbackCalledOnError` and `ScopedIgnoreError` need the
//!   error that SQLite reports for an integer primary key, and the error
//!   callback of `sql::Database`.
//! - `GetSQLStatementExcludesBoundValues` needs `sqlite3_expanded_sql`.
//! - `RunReportsPerformanceMetrics` needs the histograms of `sql::Database`.
//! - `EscapeForLike` is ported: `escape_for_like` tests in `statement.rs`.
//!
//! `sql/meta_table_unittest.cc`, all 11 TEST_F are ported: `DoesTableExist`,
//! `DeleteTableForTesting`, `RazeIfIncompatiblePreservesDatabasesWithoutMetadata`,
//! `RazeIfIncompatibleRazesIncompatiblyOldTables`,
//! `RazeIfIncompatibleRazesIncompatiblyNewTables`,
//! `RazeIfIncompatibleDoesntRazeWhenItShouldnt`, `VersionNumber`,
//! `StringValue`, `IntValue`, `Int64Value` and `DeleteKey`. The scripted
//! database answers the meta table statements, `CREATE TABLE` and `DROP TABLE`,
//! and it keeps the `BEGIN`/`COMMIT`/`ROLLBACK` state. It does not run real
//! SQL on the meta table, so the statement text is the only thing checked
//! about it.
//!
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
//!   metrics. `Histograms` keeps the samples only: the bucket range of the C++
//!   `UMA_HISTOGRAM_CUSTOM_COUNTS` (1 to 10, 10 buckets) is not passed.
//! - Strings are bytes (`&[u8]`, `Vec<u8>`) where C++ uses `std::string`.
//!   `std::u16string` is `Vec<u16>`.
//! - Floating-point to integer conversions saturate, as Rust `as` does.
//! - `ColumnType` values that SQLite does not define map to `Null`.
//! - `Transaction` keeps a weak reference to the database. As the C++ weak
//!   pointer is, it is empty when the database is not open at creation, and
//!   the calls do nothing once the database is closed. One difference: C++
//!   `Database::Close()` invalidates the weak pointers for good, but here a
//!   transaction made before a close starts working again if the database is
//!   open again, since the check is only `is_open()`.
//! - `ParseStatus` is the `TypedStatus` of `media-base-s4`, and the HLS codes
//!   are generated from the C++ enum, with the same numbers.
//! - `WebCodecsEncodedChunkStreamParser` wraps `StreamParserBuffer` in
//!   [`webcodecs_encoded_chunk_stream_parser::WebCodecsEncodedChunk`], since
//!   the `MergeBuffer` trait of `media-base-s5` cannot be implemented here
//!   for a type from `media-base-s6`.

pub mod abr_algorithm;
pub mod audio_timestamp_validator;
pub mod database;
#[cfg(test)]
mod fake_database;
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
