// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `storage/browser/file_system/sandbox_directory_database.{h,cc}`
//! and of its unit tests.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `storage/browser/file_system/sandbox_directory_database.h` and `.cc` as
//!   [`sandbox_directory_database`].
//!
//! The LevelDB library is not in this port. The part of it that the database
//! uses is [`leveldb`]: the trait [`leveldb::Db`] and the trait [`leveldb::Env`],
//! which the caller supplies.
//!
//! ## Not ported
//!
//! - The LevelDB library, including its on-disk log and table formats, its
//!   manifest, its file locking, and `leveldb_env`. A [`leveldb::Env`] stands in
//!   for it.
//! - The default environment of the constructor. The C++ uses the real LevelDB
//!   when `env_override` is null. Here the environment is always given.
//! - `LOG` and `DLOG` messages, and the `FROM_HERE` location of `HandleError`.
//!   The status that `HandleError` receives is accepted and not used.
//! - The `NOTREACHED` at the end of `Init`. Each recovery option is handled by a
//!   branch of its own, so no path reaches that point.
//! - Windows and macOS code. Paths are bytes, as `base::FilePath` is on POSIX,
//!   and the file system calls use Unix paths.
//!
//! ## Tests not ported
//!
//! None. The 31 `TEST_F` cases of `sandbox_directory_database_unittest.cc` are
//! ported in `sandbox_directory_database::tests`, under the C++ names in snake
//! case. The tests run on the in-memory environment described under
//! "Differences from the C++". Two more tests there, for symbolic links, are
//! not in the C++ file.
//!
//! ## Differences from the C++
//!
//! - The file system of a `FilePath` is `storage_browser_s1::file_path::FilePath`,
//!   which holds bytes. `std::string` is `Vec<u8>` or `&[u8]`.
//! - The C++ functions that return `bool` and fill an out-parameter return
//!   `Option` (the id, the info or the list), or `bool` where the C++ returns
//!   only a flag. `AddFileInfo` returns `Result<FileId, FileError>`.
//! - `base::File::Error` is the mojom `FileError`, as in `storage-browser-s1`.
//! - `FileInfoFromPickle` returns `None` on failure, instead of filling the
//!   output and returning `false`. None of its callers reads the output after a
//!   failure.
//! - `RecoveryOption` is public. The C++ class is a friend of
//!   `ObfuscatedFileUtil`, which may pass any of its values. No caller in this
//!   crate passes `DELETE_ON_CORRUPTION`.
//! - The files of the data directory are checked on disk with `std::fs`. The
//!   checks use `stat`, which follows a symbolic link, as `base::GetFileInfo`
//!   and `base::FileEnumerator` do. A backing file that is a link to a regular
//!   file is kept. A link to a directory is a directory, and a dangling link
//!   is skipped by the scan of the directory and removed from the database.
//! - The init-status sample is recorded in the [`chromium_base::metrics`]
//!   recorder that the constructor is given, with `Histograms::record`. That
//!   recorder takes no bound, so the `INIT_STATUS_MAX` bound of the C++ macro is
//!   not passed.
//! - `++` on the last file id and on the last integer is checked: an overflow
//!   gives a failure, not a wrapped value.
//! - The counts of the consistency check wrap on overflow, as the C++ `size_t`
//!   counts do.
//! - The database is opened through [`leveldb::Env`]. What `leveldb_chrome::DeleteDB`
//!   removes is decided by the environment, since its source is not in the tree.
//!   The fake environment of the tests removes every database under the given
//!   directory.
//! - The tests run on an in-memory [`leveldb::Env`]. The state of a database is
//!   kept across the database objects of one test, as files on disk would be. A
//!   corrupt or missing manifest is a state of the fake, not bytes in a file, and
//!   the fake's repair succeeds exactly when the test's damage is repairable.

pub mod leveldb;
pub mod sandbox_directory_database;
