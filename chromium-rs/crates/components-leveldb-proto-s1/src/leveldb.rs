// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-ins for the parts of the LevelDB library that `leveldb_proto` uses:
//! `leveldb::Status`, `ReadOptions`, `WriteOptions`, `WriteBatch`, `DB` and
//! the `leveldb_env::Options` that opens a database.
//!
//! LevelDB is a third-party library and no crate ports it. The database is a
//! trait, [`Db`], and opening it is a trait, [`DbEnv`], which the caller
//! supplies. [`MemoryEnv`] is an ordered in-memory store with the same key
//! order, seek and delete behaviour. It is the Rust counterpart of
//! `leveldb_chrome::NewMemEnv`, which Chromium uses for in-memory databases.
//! It does not read or write the on-disk format of LevelDB.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use components_history_s1::proto_database::SimpleOptions;

/// The code of a `leveldb::Status`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Code {
    #[default]
    Ok,
    NotFound,
    Corruption,
    NotSupported,
    InvalidArgument,
    IoError,
}

/// `leveldb::Status`. The default value is OK.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    code: Code,
    message: String,
}

impl Status {
    /// `Status::NotFound`.
    pub fn not_found(message: &str) -> Self {
        Self::with(Code::NotFound, message)
    }

    /// `Status::Corruption`.
    pub fn corruption(message: &str) -> Self {
        Self::with(Code::Corruption, message)
    }

    /// `Status::NotSupported`.
    pub fn not_supported(message: &str) -> Self {
        Self::with(Code::NotSupported, message)
    }

    /// `Status::InvalidArgument`.
    pub fn invalid_argument(message: &str) -> Self {
        Self::with(Code::InvalidArgument, message)
    }

    /// `Status::IOError`.
    pub fn io_error(message: &str) -> Self {
        Self::with(Code::IoError, message)
    }

    fn with(code: Code, message: &str) -> Self {
        Self {
            code,
            message: message.to_owned(),
        }
    }

    /// `Status::ok()`.
    pub fn is_ok(&self) -> bool {
        self.code == Code::Ok
    }

    /// `Status::IsNotFound()`.
    pub fn is_not_found(&self) -> bool {
        self.code == Code::NotFound
    }

    /// `Status::IsCorruption()`.
    pub fn is_corruption(&self) -> bool {
        self.code == Code::Corruption
    }

    /// `Status::IsNotSupportedError()`.
    pub fn is_not_supported_error(&self) -> bool {
        self.code == Code::NotSupported
    }

    /// `Status::IsInvalidArgument()`.
    pub fn is_invalid_argument(&self) -> bool {
        self.code == Code::InvalidArgument
    }

    /// `Status::IsIOError()`.
    pub fn is_io_error(&self) -> bool {
        self.code == Code::IoError
    }
}

impl fmt::Display for Status {
    /// `Status::ToString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.code {
            Code::Ok => return f.write_str("OK"),
            Code::NotFound => "NotFound: ",
            Code::Corruption => "Corruption: ",
            Code::NotSupported => "Not implemented: ",
            Code::InvalidArgument => "Invalid argument: ",
            Code::IoError => "IO error: ",
        };
        write!(f, "{name}{}", self.message)
    }
}

/// `leveldb::ReadOptions`. The default fills the block cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadOptions {
    pub fill_cache: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self { fill_cache: true }
    }
}

/// `leveldb::WriteOptions`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteOptions {
    pub sync: bool,
}

/// One operation of a [`WriteBatch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchOp {
    Put(Vec<u8>, Vec<u8>),
    Delete(Vec<u8>),
}

/// `leveldb::WriteBatch`. The operations apply in the order they were added,
/// so a delete added after a put of the same key removes the key.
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

/// `leveldb::DB`: an open database.
pub trait Db {
    /// `DB::Get`. On success the value is written to `value`. When the key is
    /// missing, the status is NotFound and `value` is not changed.
    fn get(&self, key: &[u8], value: &mut Vec<u8>) -> Status;

    /// `DB::Write`.
    fn write(&mut self, options: WriteOptions, batch: &WriteBatch) -> Status;

    /// `DB::NewIterator` followed by `Seek(start)`: the entries whose key is at
    /// least `start`, in key order. The iterator's snapshot is taken here.
    fn entries_from(&self, start: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)>;
}

/// The options that `leveldb_env::OpenDB`, `DestroyDB` and
/// `leveldb::Options` take. Fields that the port does not use are left out.
#[derive(Clone, Default)]
pub struct Options {
    pub create_if_missing: bool,
    pub paranoid_checks: bool,
    /// Zero means the minimum, as in `leveldb::Options`.
    pub max_open_files: i32,
    pub write_buffer_size: usize,
    /// The environment that opens the database. `None` uses the environment
    /// of the caller. `LevelDB::Init` sets this to a fresh in-memory
    /// environment for an empty directory.
    pub env: Option<Rc<dyn DbEnv>>,
}

impl From<SimpleOptions> for Options {
    /// `leveldb_proto::CreateSimpleOptions()`, with the default environment.
    fn from(options: SimpleOptions) -> Self {
        Self {
            create_if_missing: options.create_if_missing,
            paranoid_checks: false,
            max_open_files: options.max_open_files,
            write_buffer_size: options.write_buffer_size,
            env: None,
        }
    }
}

/// The part of `leveldb::Env` that opens and destroys databases.
pub trait DbEnv {
    /// `leveldb_env::OpenDB`. Fails with InvalidArgument when the database does
    /// not exist and `create_if_missing` is false.
    fn open(&self, path: &Path, options: &Options) -> Result<Box<dyn Db>, Status>;

    /// `leveldb::DestroyDB`. Succeeds when there is no database at `path`.
    fn destroy(&self, path: &Path, options: &Options) -> Status;
}

#[derive(Default)]
struct DbState {
    entries: BTreeMap<Vec<u8>, Vec<u8>>,
    corrupt: bool,
}

/// An in-memory environment. Each path is one database, which lives as long as
/// the environment does. It does not read or write files.
#[derive(Default)]
pub struct MemoryEnv {
    dbs: RefCell<BTreeMap<PathBuf, Rc<RefCell<DbState>>>>,
}

impl MemoryEnv {
    /// Whether a database exists at `path`.
    pub fn exists(&self, path: &Path) -> bool {
        self.dbs.borrow().contains_key(path)
    }

    /// `leveldb_chrome::CorruptClosedDBForTesting`: marks the closed database
    /// at `path` as corrupt, so that opening it fails with Corruption. Returns
    /// false when there is no database at `path`.
    pub fn corrupt_closed_db_for_testing(&self, path: &Path) -> bool {
        match self.dbs.borrow().get(path) {
            Some(state) => {
                state.borrow_mut().corrupt = true;
                true
            }
            None => false,
        }
    }
}

impl DbEnv for MemoryEnv {
    fn open(&self, path: &Path, options: &Options) -> Result<Box<dyn Db>, Status> {
        let existing = self.dbs.borrow().get(path).cloned();
        let state = match existing {
            Some(state) => {
                if state.borrow().corrupt {
                    return Err(Status::corruption("database is corrupt"));
                }
                state
            }
            None => {
                if !options.create_if_missing {
                    return Err(Status::invalid_argument(
                        "database does not exist (create_if_missing is false)",
                    ));
                }
                let state = Rc::new(RefCell::new(DbState::default()));
                self.dbs
                    .borrow_mut()
                    .insert(path.to_path_buf(), state.clone());
                state
            }
        };
        Ok(Box::new(MemoryDb { state }))
    }

    fn destroy(&self, path: &Path, _options: &Options) -> Status {
        // The removed state is dropped after the borrow ends.
        let removed = self.dbs.borrow_mut().remove(path);
        drop(removed);
        Status::default()
    }
}

struct MemoryDb {
    state: Rc<RefCell<DbState>>,
}

impl Db for MemoryDb {
    fn get(&self, key: &[u8], value: &mut Vec<u8>) -> Status {
        let state = self.state.borrow();
        match state.entries.get(key) {
            Some(found) => {
                value.clear();
                value.extend_from_slice(found);
                Status::default()
            }
            None => Status::not_found(""),
        }
    }

    fn write(&mut self, _options: WriteOptions, batch: &WriteBatch) -> Status {
        let mut state = self.state.borrow_mut();
        for op in batch.ops() {
            match op {
                BatchOp::Put(key, value) => {
                    state.entries.insert(key.clone(), value.clone());
                }
                BatchOp::Delete(key) => {
                    state.entries.remove(key);
                }
            }
        }
        Status::default()
    }

    fn entries_from(&self, start: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
        let state = self.state.borrow();
        state
            .entries
            .range(start.to_vec()..)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create() -> Options {
        Options {
            create_if_missing: true,
            ..Options::default()
        }
    }

    #[test]
    fn default_status_is_ok_and_names_are_distinct() {
        assert!(Status::default().is_ok());
        assert_eq!(Status::default().to_string(), "OK");
        let io = Status::io_error("disk");
        assert!(io.is_io_error());
        assert!(!io.is_ok());
        assert!(!io.is_corruption());
        assert_eq!(io.to_string(), "IO error: disk");
    }

    #[test]
    fn open_without_create_fails_when_missing() {
        let env = MemoryEnv::default();
        let path = Path::new("/db");
        let result = env.open(
            path,
            &Options {
                create_if_missing: false,
                ..Options::default()
            },
        );
        assert!(matches!(&result, Err(s) if s.is_invalid_argument()));
        assert!(!env.exists(path));
    }

    #[test]
    fn write_applies_in_order_and_seek_starts_at_key() {
        let env = MemoryEnv::default();
        let path = Path::new("/db");
        let mut db = env.open(path, &create()).expect("opens");
        let mut batch = WriteBatch::default();
        batch.put(b"a", b"1");
        batch.put(b"b", b"2");
        batch.delete(b"a");
        assert!(db.write(WriteOptions::default(), &batch).is_ok());
        let mut value = Vec::new();
        assert!(db.get(b"a", &mut value).is_not_found());
        assert_eq!(value, Vec::<u8>::new());
        assert!(db.get(b"b", &mut value).is_ok());
        assert_eq!(value, b"2".to_vec());
        assert_eq!(db.entries_from(b"a"), vec![(b"b".to_vec(), b"2".to_vec())]);
    }

    #[test]
    fn corrupt_database_fails_to_open_until_destroyed() {
        let env = MemoryEnv::default();
        let path = Path::new("/db");
        assert!(env.open(path, &create()).is_ok());
        assert!(env.corrupt_closed_db_for_testing(path));
        assert!(matches!(env.open(path, &create()), Err(s) if s.is_corruption()));
        assert!(env.destroy(path, &create()).is_ok());
        assert!(!env.exists(path));
        assert!(env.open(path, &create()).is_ok());
        assert!(!env.corrupt_closed_db_for_testing(Path::new("/missing")));
    }
}
