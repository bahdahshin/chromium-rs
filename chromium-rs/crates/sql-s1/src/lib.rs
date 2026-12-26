// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `sql/` and of the parts of `storage/` that
//! do not need a browser process: blobs, quota tasks and callbacks, special
//! storage policy, and database identifiers.
//!
//! ## C++ files covered
//!
//! - `sql/error_delegate_util.{h,cc}` as [`error_delegate_util`]
//! - `sql/init_status.h` as [`init_status`]
//! - `sql/internal_api_token.h` as [`internal_api_token`]
//! - `sql/sqlite_result_code_values.{h,cc}` as [`sqlite_result_code_values`]
//! - `sql/sqlite_result_code.{h,cc}` as [`sqlite_result_code`]
//! - `sql/statement_id.h` as [`statement_id`]
//! - `sql/streaming_blob_handle.{h,cc}` as [`streaming_blob_handle`]
//! - `storage/browser/blob/scoped_file.{h,cc}` as [`scoped_file`]
//! - `storage/browser/file_system/file_observers.h` as [`file_observers`]
//! - `storage/browser/quota/quota_callbacks.h` as [`quota_callbacks`]
//! - `storage/browser/quota/quota_client_type.h` as [`quota_client_type`]
//! - `storage/browser/quota/quota_macros.h` as [`quota_macros`]
//! - `storage/browser/quota/quota_task.{h,cc}` as [`quota_task`]
//! - `storage/browser/quota/special_storage_policy.{h,cc}` as
//!   [`special_storage_policy`]
//! - `storage/common/database/database_identifier.{h,cc}` as
//!   [`database_identifier`]
//! - `storage/common/file_system/file_system_mount_option.h` as
//!   [`file_system_mount_option`]
//!
//! ## Not ported
//!
//! - `sql/sqlite_result_code_values.cc` has `static_assert`s that compare each
//!   value with `sqlite3.h`. That header is not in this crate, so the values are
//!   the ones in `sqlite_result_code_values.h`.
//! - `sql/sqlite_result_code.cc` has the `#error` checks for
//!   `SQLITE_ENABLE_SNAPSHOT` and `SQLITE_ENABLE_SETLK_TIMEOUT`. A Rust build
//!   has no such configuration, so they are left out.
//! - `sql/internal_api_token.h` declares `test::ColumnInfo`,
//!   `test::CorruptSizeInHeader` and `test::GetUncheckpointedFrameCount`. They
//!   are defined in other files of `sql/`.
//! - `storage/browser/quota/quota_callbacks.h` and `quota_task.h` name
//!   `storage::UsageInfo`, `blink::StorageKey` and `storage::QuotaTaskObserver`'s
//!   users in other slices. Those types are type parameters here, or are not
//!   needed.
//! - `base::PassKey` on the `StreamingBlobHandle` constructor. Rust has no friend
//!   classes, so the constructor is public.
//! - Logging (`DVLOG`, `LOG`), sequence checkers, `DCHECK_CALLED_ON_VALID_SEQUENCE`,
//!   crash keys, `REQUIRE_ADOPTION_FOR_REFCOUNTED_TYPE` and `FRIEND_TEST_ALL_PREFIXES`.
//!   The `DCHECK`s that the port keeps are `debug_assert!`s.
//! - `storage/browser/blob/scoped_file.h` and `quota_task.h` use the C++
//!   `base::TaskRunner` and `base::SingleThreadTaskRunner`. These are the traits
//!   [`scoped_file::TaskRunner`] and [`quota_task::SingleThreadTaskRunner`],
//!   which the caller supplies. The file deletion that `base::DeleteFile` does is
//!   done by [`scoped_file`] itself.
//! - `sqlite3_blob` and the other SQLite calls are the trait
//!   [`streaming_blob_handle::SqliteBlob`], which the caller supplies.
//! - The `sqlite3_errstr` used by `CheckSqliteLoggedResultCodeForTesting` is a
//!   closure parameter.
//! - `base::FilePath` is the trait [`error_delegate_util::FilePath`].
//! - `UMA_HISTOGRAM_CUSTOM_COUNTS` keeps only the sample. Its minimum, maximum and
//!   bucket count are in the C++ histogram definition.
//!
//! ## Tests not ported
//!
//! - `sql/streaming_blob_handle_unittest.cc`: all 27 tests (`StreamingBlobHandleTest`
//!   and `StreamingBlobHandleDeathTest`). They make blobs in a `sql::Database`, which
//!   is SQLite, and they check SQLite's blob and transaction behaviour: reverting
//!   writes on rollback, blobs that stay valid across commits, and so on. None of
//!   that is logic of this crate, and the database trait in `third-party-api`
//!   has no blob calls. The handle's own logic (reads, writes, sizes, zero-size
//!   reads, error callbacks, closing on drop, moves and assignment, and the
//!   `CHECK`s after a failed call) is tested in `streaming_blob_handle.rs` with a
//!   fake blob. `DeleteBlobInErrorCallback` is not repeated: the callback of a
//!   Rust handle cannot reach the handle, because `read` and `write` hold it
//!   mutably while the callback runs.
//!
//! ## Differences from the C++
//!
//! - `sqlite_result_code::to_sqlite_result_code` and its siblings check the codes
//!   when `debug_assertions` is on. The C++ checks when `DCHECK_IS_ON()` is on.
//! - `NOTREACHED()` in `is_error_catastrophic` panics. The C++ stops the program.
//! - `SqliteResultCode`, `SqliteErrorCode` and `SqliteLoggedResultCode` are not
//!   enums with a fixed set of values. Where C++ accepts any `int`, the port
//!   accepts any `i32`.
//! - Identifiers, file names and error messages are byte vectors, because C++
//!   strings may hold any bytes.
//! - `SpecialStoragePolicy` observers are held through `Weak` references, and
//!   are not owned. They are called in the order they were added. An observer
//!   added during a notification is called in that round, as with the `ALL`
//!   policy of `base::ObserverList`. Adding an observer twice does nothing.
//! - A `QuotaTask` is an `Rc`, and its observer keeps `Weak` references to the
//!   running tasks. The C++ raw pointers are not needed.
//! - `QuotaTask::delete_soon` posts to the runner that the task was made with.
//!   The C++ code posts to the thread's current default runner at the time of
//!   the call. These are the same when the thread has one default runner.
//! - `AddRef` and `Release` in `file_observers` do nothing. `Rc` and `Arc` count
//!   the references.
//! - `StatementId` takes the file name as `&'static str`, which `file!()` gives.

pub mod database_identifier;
pub mod error_delegate_util;
pub mod file_observers;
pub mod file_system_mount_option;
pub mod init_status;
pub mod internal_api_token;
pub mod quota_callbacks;
pub mod quota_client_type;
pub mod quota_macros;
pub mod quota_task;
pub mod scoped_file;
pub mod special_storage_policy;
pub mod sqlite_result_code;
pub mod sqlite_result_code_values;
pub mod statement_id;
pub mod streaming_blob_handle;
