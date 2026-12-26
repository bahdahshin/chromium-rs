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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `sql/database.{h,cc}` (`sql::Database`) and `sql/vfs_wrapper.h`. The
//!   database is supplied by the caller through the [`database::DatabaseHost`]
//!   trait, and the SQLite statement API through
//!   [`database::SqliteStatement`]. `ensure_vfs_wrapper` is a method of
//!   [`initialization::SqliteInitializer`].
//! - Tracing (`TRACE_EVENT`) in `sql/statement.cc`.
//! - `sql::Database`'s statement cache. `get_cached_statement` in the test
//!   model returns a new statement each time, so the bindings of an earlier
//!   use do not persist. This is what `BlobStressTest` checks, and the model
//!   satisfies it only for that reason.
//! - `sql/test/scoped_error_expecter.{h,cc}` (`sql::test::ScopedErrorExpecter`),
//!   which is in no slice.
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
//! The C++ unit tests of `sql/meta_table_unittest.cc`, `sql/statement_unittest.cc`
//! and `sql/transaction_unittest.cc` are ported against the scripted database of
//! the test-only module `fake_database`. It stands in for `sql::Database` and
//! `sqlite3_stmt`. It knows the SQL forms of these tests and the rules of SQLite
//! that they use: rowid aliases, `NOT NULL`, rows in rowid order, statements that
//! stay pending until they finish, and commits that fail while another
//! connection reads or while a writer is pending. It is not SQLite. Its rules are
//! listed in that module's documentation.
//!
//! `sql/meta_table_unittest.cc`: all 11 TEST_F are ported.
//!
//! `sql/statement_unittest.cc`: all 15 TEST_F are ported, `EscapeForLike`
//! included. `ScopedIgnoreError` checks the error that `Run` reports to the
//! error callback. The helper `sql::test::ScopedErrorExpecter` is in `sql/test`,
//! which is in no slice, so the test does not use it.
//! `RunReportsPerformanceMetrics` checks the VM step histogram that the model
//! records. The model reports one step for each step call, and the real count
//! is not checked.
//!
//! `sql/transaction_unittest.cc`, not ported (16 of the 31 TEST_F, TEST_P and
//! death tests):
//!
//! - `NestedRollback` and `PoisonAndReopenDatabaseAfterNestedRollback` use
//!   the nesting counter and `Poison()` of `sql::Database`, which is in
//!   `sql/database.cc`, in no slice.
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
//! - `TransactionRollbackDiskUnusable` (a TEST_P) runs `sql::Database` (in
//!   `sql/database.cc`, in no slice) with its journal and WAL files under a
//!   failing file system, which the model does not have.
//! - `TransactionBeginOutOfMemory`, `TransactionRollbackOutOfMemory` and
//!   `TransactionCommitOutOfMemory` run `sql::Database` (in `sql/database.cc`,
//!   in no slice) under SQLite's heap limit, which the model does not have.
//!
//! Ported: `Commit`, `CloseDatabase`, `RollbackOnDestruction`,
//! `ExplicitRollback`, `CreateTransactionOnClosedDb`, `BeginOnClosedDb`,
//! `RollbackOnClosedDb`, `CommitOnClosedDb`, `BeginOnDestroyedDb`,
//! `RollbackOnDestroyedDb`, `CommitOnDestroyedDb`, `BeginBeforeDbOpen`,
//! `TransactionCommitWithPendingWriter`, `TransactionCommitWithActiveReader` and
//! `TransactionCommitWithActiveTransaction`. The last three check how
//! [`transaction::Transaction::commit`] handles the result of the commit. The
//! model decides the result by its rules for pending statements and readers.
//!
//! `media/formats/webcodecs/webcodecs_encoded_chunk_stream_parser.{h,cc}` has
//! no C++ unit test. Its tests are written from the C++ `ProcessChunks`, `Init`
//! and `Flush`: the order of the callbacks, the error state, and the
//! `NOTREACHED` checks of `AppendToParseBuffer` and `Parse`.
//!
//! `media/formats/hls/abr_algorithm_unittest.cc` and
//! `variable_dictionary_unittest.cc` are ported as `#[cfg(test)]` tests in
//! `abr_algorithm.rs` and `variable_dictionary.rs`. The `security_metadata`
//! tests are in `security_metadata.rs`, where the C++ has no unit test file.
//! `media/filters/audio_timestamp_validator_unittest.cc` (the four `TEST_P`
//! cases, each of which runs the eight parameter combinations in a loop) and
//! `video_cadence_estimator_unittest.cc` are ported in their modules.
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
//! - `DatabaseHost::get_error_code` is `Database::GetErrorCode`. Its default
//!   returns `SQLITE_ERROR`, as C++ does for a database that is not open. The
//!   test model keeps the code of the last call.
//! - Strings are bytes (`&[u8]`, `Vec<u8>`) where C++ uses `std::string`.
//!   `std::u16string` is `Vec<u16>`.
//! - Floating-point to integer conversions saturate, as Rust `as` does.
//! - `ColumnType` values that SQLite does not define map to `Null`.
//! - `DatabaseHost::on_sqlite_error` gets the text of the failing statement,
//!   not the `Statement` object that C++ `Statement::CheckSqliteResultCode`
//!   passes to `Database::OnSqliteError`. The C++ error callback receives that
//!   `Statement*`, and this port cannot pass it, since the trait is in
//!   `database.rs`. The text is the one the C++ debug log writes. The text is
//!   absent when the statement is not valid.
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
