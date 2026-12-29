// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of the LevelDB library that the sandbox directory database uses:
//! `leveldb::Status`, `WriteBatch`, `DB`, the options that open a database, and
//! the `leveldb::Env` calls that open, repair, destroy and delete databases.
//!
//! LevelDB is a third-party library, and its source is not in this port. The
//! database is therefore the trait [`Db`], and the environment is the trait
//! [`Env`], which the caller supplies. An implementation that reads and writes
//! the on-disk format of LevelDB is outside this crate.

use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use storage_browser_s1::file_path::FilePath;

/// The method of a failed I/O call, as `leveldb_env::MethodID` names it. Only
/// the methods that the port checks have their own variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IoMethod {
    /// `leveldb_env::kNewSequentialFile`: reading a file, such as the manifest.
    NewSequentialFile,
    /// `leveldb_env::kLockFile`.
    LockFile,
    /// Any other method.
    Other,
}

/// `leveldb::Status`, with the codes that the port looks at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// `Status::OK()`.
    Ok,
    /// `Status::IsNotFound()`.
    NotFound,
    /// `Status::IsCorruption()`.
    Corruption,
    /// `Status::IsIOError()`, with the method and the file error that
    /// `leveldb_env::MakeIOError` records.
    IoError { method: IoMethod, error: FileError },
    /// Any other status of the library.
    Unknown,
    /// The database is not open. The port uses this where the C++ dereferences
    /// a null `db_`, which does not happen after a successful `Init`.
    Closed,
}

impl Status {
    /// `Status::ok()`.
    pub fn is_ok(&self) -> bool {
        *self == Status::Ok
    }

    /// `Status::IsNotFound()`.
    pub fn is_not_found(&self) -> bool {
        *self == Status::NotFound
    }

    /// `Status::IsCorruption()`.
    pub fn is_corruption(&self) -> bool {
        *self == Status::Corruption
    }

    /// `Status::IsIOError()`.
    pub fn is_io_error(&self) -> bool {
        matches!(self, Status::IoError { .. })
    }
}

/// One operation of a [`WriteBatch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchOp {
    Put(Vec<u8>, Vec<u8>),
    Delete(Vec<u8>),
}

/// `leveldb::WriteBatch`. The operations are applied in the order they were
/// added.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriteBatch {
    ops: Vec<BatchOp>,
}

impl WriteBatch {
    /// `WriteBatch::Put`.
    pub fn put(&mut self, key: &[u8], value: &[u8]) {
        self.ops.push(BatchOp::Put(key.to_vec(), value.to_vec()));
    }

    /// `WriteBatch::Delete`.
    pub fn delete(&mut self, key: &[u8]) {
        self.ops.push(BatchOp::Delete(key.to_vec()));
    }

    /// The operations, in the order they apply.
    pub fn ops(&self) -> &[BatchOp] {
        &self.ops
    }
}

/// `leveldb::DB`: an open database, with keys and values as bytes.
pub trait Db {
    /// `DB::Get`. A missing key gives `Err(Status::NotFound)`, and any other
    /// failure gives the status of the library.
    fn get(&self, key: &[u8]) -> Result<Vec<u8>, Status>;

    /// `DB::Put`.
    fn put(&mut self, key: &[u8], value: &[u8]) -> Status;

    /// `DB::Delete`.
    fn delete(&mut self, key: &[u8]) -> Status;

    /// `DB::Write`: applies the operations of `batch` in order.
    fn write(&mut self, batch: &WriteBatch) -> Status;

    /// `DB::NewIterator` followed by `Seek(start)`: the entries whose key is at
    /// least `start`, in key order. The entries are copied when the call is
    /// made, so the iterator sees the database as it was then.
    fn entries_from(&self, start: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)>;

    /// True when the database has no entries, which is `SeekToFirst()` followed
    /// by `!Valid()`.
    fn is_empty(&self) -> bool {
        self.entries_from(&[]).is_empty()
    }
}

/// The options that the port sets on `leveldb_env::Options`. Fields that the
/// port does not use are left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub create_if_missing: bool,
    /// Zero is the smallest value, which the port uses for databases it opens.
    pub max_open_files: i32,
    /// `None` keeps the default of the library, as the C++ does where it does not
    /// set the field.
    pub reuse_logs: Option<bool>,
}

/// The part of `leveldb::Env` and of `leveldb_env` that opens, repairs, destroys
/// and deletes databases. The default environment of the C++ is the caller's
/// choice here, since no default environment is ported.
pub trait Env {
    /// `leveldb_env::OpenDB`. Opens the database at `path`, and creates it when
    /// `create_if_missing` is set.
    fn open(&self, path: &[u8], options: &Options) -> Result<Box<dyn Db>, Status>;

    /// `leveldb::DestroyDB`: removes the database at `path`.
    fn destroy(&self, path: &[u8], options: &Options) -> Status;

    /// `leveldb::RepairDB`: rebuilds the database at `path` from its files.
    fn repair(&self, path: &[u8], options: &Options) -> Status;

    /// `leveldb_chrome::DeleteDB`, called with the directory that holds the
    /// database, as the C++ does. Its source is not in the tree, so the port
    /// passes the directory and does not decide what is removed.
    fn delete_db(&self, directory: &FilePath, options: &Options) -> Status;
}
