// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox_origin_database_unittest.cc`, except the two recovery tests
//! that corrupt and delete LevelDB's files on the disk. This port has no LevelDB
//! file format, so those tests are listed in `lib.rs` as not ported.
//!
//! The database lives in a [`MemoryEnv`]. The C++ `PathExists` checks of the
//! database directory become `env.exists`, and the directories of origins are
//! real directories in a temporary folder.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use components_leveldb_proto_s1::leveldb::{
    Db, DbEnv, MemoryEnv, Options, Status, WriteBatch, WriteOptions,
};
use components_sync_s5::sandbox_origin_database_interface::{
    OriginRecord, SandboxOriginDatabaseInterface,
};

use super::{RepairableEnv, SandboxOriginDatabase, INIT_STATUS_HISTOGRAM};

const FILE_SYSTEM_DIR_NAME: &str = "File System";
const ORIGIN_DATABASE_NAME: &str = "Origins";

/// A write that the stand-in repair loses: the key, and the value to store, or
/// `None` to delete the key.
type LostWrite = (Vec<u8>, Option<Vec<u8>>);

/// `TooManyOpenFilesEnv`: an environment whose opens fail while `fail_opens` is
/// set, with an error that is not corruption.
///
/// It also stands in for a corrupt database: while `corrupt` is set, opens fail
/// with Corruption. The repair clears `corrupt` and applies `lost_writes`, the
/// writes that LevelDB's repair loses in the test (the test corrupts the last
/// log record), as `None` for a deleted key and `Some` for a stored value.
#[derive(Default)]
struct TestEnv {
    memory: MemoryEnv,
    fail_opens: Cell<bool>,
    corrupt: Cell<bool>,
    lost_writes: RefCell<Vec<LostWrite>>,
}

impl DbEnv for TestEnv {
    fn open(&self, path: &Path, options: &Options) -> Result<Box<dyn Db>, Status> {
        if self.corrupt.get() {
            return Err(Status::corruption("corrupt database"));
        }
        if self.fail_opens.get() {
            return Err(Status::io_error("Too many open files"));
        }
        self.memory.open(path, options)
    }

    fn destroy(&self, path: &Path, options: &Options) -> Status {
        self.memory.destroy(path, options)
    }
}

impl RepairableEnv for TestEnv {
    fn exists(&self, path: &Path) -> bool {
        self.memory.exists(path)
    }

    /// The stand-in repair: clears the corruption, and applies the writes that
    /// the repair loses. The open that follows decides the outcome.
    fn repair(&self, path: &Path, _options: &Options) -> Status {
        self.corrupt.set(false);
        let mut db = match self.memory.open(path, &Options::default()) {
            Ok(db) => db,
            Err(status) => return status,
        };
        let mut batch = WriteBatch::default();
        for (key, value) in self.lost_writes.borrow_mut().drain(..) {
            match value {
                Some(value) => batch.put(&key, &value),
                None => batch.delete(&key),
            }
        }
        db.write(WriteOptions::default(), &batch)
    }

    fn rewrite(&self, path: &Path, options: &Options) -> Option<Box<dyn Db>> {
        self.memory.open(path, options).ok()
    }
}

/// A temporary folder that is removed when the test ends. Each test has its own
/// name, so tests do not share folders.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "sandbox-origin-database-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary folder");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The clock of the tests: the same time for every call, so that the init
/// status is reported once.
fn fixed_now() -> Time {
    Time::UNIX_EPOCH
}

/// Creates the file system directory of a test, and the database over it.
fn setup(dir: &TempDir) -> (SandboxOriginDatabase, Rc<TestEnv>, PathBuf) {
    let fs_dir = dir.path().join(FILE_SYSTEM_DIR_NAME);
    assert!(!fs_dir.exists());
    fs::create_dir_all(&fs_dir).expect("create file system folder");
    let env = Rc::new(TestEnv::default());
    let database = SandboxOriginDatabase::new(
        fs_dir.clone(),
        Rc::clone(&env) as Rc<dyn RepairableEnv>,
        Histograms::default(),
        fixed_now,
    );
    (database, env, fs_dir)
}

#[test]
fn basic_test() {
    let dir = TempDir::new("basic");
    let (mut database, env, fs_dir) = setup(&dir);
    let origin = "origin";
    assert!(!database.has_origin_path(origin));
    // Double-check to make sure that had no side effects.
    assert!(!database.has_origin_path(origin));
    let mut path0 = PathBuf::new();
    let mut path1 = PathBuf::new();
    // Empty strings aren't valid origins.
    assert!(!database.get_path_for_origin("", &mut path0));
    assert!(database.get_path_for_origin(origin, &mut path0));
    assert!(database.has_origin_path(origin));
    assert!(database.get_path_for_origin(origin, &mut path1));
    assert!(!path0.as_os_str().is_empty());
    assert!(!path1.as_os_str().is_empty());
    assert_eq!(path0, path1);
    assert!(env.exists(&fs_dir.join(ORIGIN_DATABASE_NAME)));
}

#[test]
fn two_path_test() {
    let dir = TempDir::new("two_path");
    let (mut database, env, fs_dir) = setup(&dir);
    let origin0 = "origin0";
    let origin1 = "origin1";
    assert!(!database.has_origin_path(origin0));
    assert!(!database.has_origin_path(origin1));
    let mut path0 = PathBuf::new();
    let mut path1 = PathBuf::new();
    assert!(database.get_path_for_origin(origin0, &mut path0));
    assert!(database.has_origin_path(origin0));
    assert!(!database.has_origin_path(origin1));
    assert!(database.get_path_for_origin(origin1, &mut path1));
    assert!(database.has_origin_path(origin1));
    assert!(!path0.as_os_str().is_empty());
    assert!(!path1.as_os_str().is_empty());
    assert_ne!(path0, path1);
    assert!(env.exists(&fs_dir.join(ORIGIN_DATABASE_NAME)));
}

#[test]
fn drop_database_test() {
    let dir = TempDir::new("drop");
    let (mut database, env, fs_dir) = setup(&dir);
    let origin = "origin";
    assert!(!database.has_origin_path(origin));
    let mut path0 = PathBuf::new();
    assert!(database.get_path_for_origin(origin, &mut path0));
    assert!(database.has_origin_path(origin));
    assert!(!path0.as_os_str().is_empty());
    assert!(env.exists(&fs_dir.join(ORIGIN_DATABASE_NAME)));
    database.drop_database();
    let mut path1 = PathBuf::new();
    assert!(database.has_origin_path(origin));
    assert!(database.get_path_for_origin(origin, &mut path1));
    assert!(!path1.as_os_str().is_empty());
    assert_eq!(path0, path1);
}

#[test]
fn delete_origin_test() {
    let dir = TempDir::new("delete");
    let (mut database, _env, _fs_dir) = setup(&dir);
    let origin = "origin";
    assert!(!database.has_origin_path(origin));
    assert!(database.remove_path_for_origin(origin));
    let mut path0 = PathBuf::new();
    assert!(database.get_path_for_origin(origin, &mut path0));
    assert!(database.has_origin_path(origin));
    assert!(!path0.as_os_str().is_empty());
    assert!(database.remove_path_for_origin(origin));
    assert!(!database.has_origin_path(origin));
    let mut path1 = PathBuf::new();
    assert!(database.get_path_for_origin(origin, &mut path1));
    assert!(!path1.as_os_str().is_empty());
    assert_ne!(path0, path1);
}

#[test]
fn list_origins_test() {
    let dir = TempDir::new("list");
    let (mut database, _env, _fs_dir) = setup(&dir);
    let mut origins: Vec<OriginRecord> = Vec::new();
    assert!(database.list_all_origins(&mut origins));
    assert!(origins.is_empty());
    origins.clear();
    let origin0 = "origin0";
    let origin1 = "origin1";
    assert!(!database.has_origin_path(origin0));
    assert!(!database.has_origin_path(origin1));
    let mut path0 = PathBuf::new();
    let mut path1 = PathBuf::new();
    assert!(database.get_path_for_origin(origin0, &mut path0));
    assert!(database.list_all_origins(&mut origins));
    assert_eq!(origins.len(), 1);
    assert_eq!(origins[0].origin, origin0);
    assert_eq!(origins[0].path, path0);
    origins.clear();
    assert!(database.get_path_for_origin(origin1, &mut path1));
    assert!(database.list_all_origins(&mut origins));
    assert_eq!(origins.len(), 2);
    // The listing is in key order: "ORIGIN:origin0" comes before "ORIGIN:origin1".
    assert_eq!(origins[0].origin, origin0);
    assert_eq!(origins[0].path, path0);
    assert_eq!(origins[1].origin, origin1);
    assert_eq!(origins[1].path, path1);
}

#[test]
fn no_recovery_for_transient_error_test() {
    let dir = TempDir::new("transient");
    let (mut database, env, fs_dir) = setup(&dir);
    let origin = "foo.example.com";
    let mut path = PathBuf::new();
    assert!(database.get_path_for_origin(origin, &mut path));
    assert!(fs::create_dir_all(fs_dir.join(&path)).is_ok());
    database.drop_database();
    // A transient error must not make the database get repaired or deleted.
    env.fail_opens.set(true);
    assert!(!database.has_origin_path(origin));
    env.fail_opens.set(false);
    assert!(database.has_origin_path(origin));
    assert!(fs_dir.join(&path).is_dir());
}

/// `DatabaseRecoveryTest`. The C++ test corrupts the database's MANIFEST and
/// its last log record, then checks what the repair keeps. Here the corruption
/// is a [`TestEnv`] flag, and the repair loses the last origin (`fuga`) and
/// restores the last path number, which the corrupt log record held.
#[test]
fn database_recovery_test() {
    let dir = TempDir::new("recovery");
    let (mut database, env, fs_dir) = setup(&dir);
    let origins = [
        "foo.example.com",
        "bar.example.com",
        "baz.example.com",
        "hoge.example.com",
        "fuga.example.com",
    ];
    for (i, origin) in origins.iter().enumerate() {
        let mut path = PathBuf::new();
        assert!(!database.has_origin_path(origin));
        assert!(database.get_path_for_origin(origin, &mut path));
        assert!(!path.as_os_str().is_empty());
        assert!(database.get_path_for_origin(origin, &mut path));
        // Origin 1 gets no directory, so the repair drops it.
        if i != 1 {
            fs::create_dir_all(fs_dir.join(&path)).expect("create origin directory");
        }
    }
    drop(database);

    let garbage_dir = fs_dir.join("foo");
    let garbage_file = garbage_dir.join("bar");
    fs::create_dir_all(&garbage_dir).expect("create garbage directory");
    fs::write(&garbage_file, b"").expect("create garbage file");

    // The last write, the origin `fuga` with the path number 004, is lost. The
    // last path number goes back to 003.
    env.corrupt.set(true);
    env.lost_writes.borrow_mut().extend([
        (b"ORIGIN:fuga.example.com".to_vec(), None),
        (b"LAST_PATH".to_vec(), Some(b"003".to_vec())),
    ]);

    let mut database = SandboxOriginDatabase::new(
        fs_dir.clone(),
        Rc::clone(&env) as Rc<dyn RepairableEnv>,
        Histograms::default(),
        fixed_now,
    );
    let mut origins_in_db: Vec<OriginRecord> = Vec::new();
    assert!(database.list_all_origins(&mut origins_in_db));
    // All but the last added origin come back, and `bar` is dropped because
    // its directory is missing.
    assert_eq!(origins_in_db.len(), origins.len() - 2);

    let origin = "piyo.example.org";
    let mut path = PathBuf::new();
    assert!(!database.has_origin_path(origin));
    assert!(database.get_path_for_origin(origin, &mut path));
    assert!(!path.as_os_str().is_empty());
    assert!(database.has_origin_path(origin));

    assert!(!garbage_file.exists());
    assert!(!garbage_dir.exists());
}

/// Not in the C++ test: the init status is reported once in the reporting
/// interval, as `ReportInitStatus` throttles it.
#[test]
fn init_status_is_reported_once_per_interval() {
    let dir = TempDir::new("histogram");
    let fs_dir = dir.path().join(FILE_SYSTEM_DIR_NAME);
    fs::create_dir_all(&fs_dir).expect("create file system folder");
    let env = Rc::new(TestEnv::default());
    let histograms = Histograms::default();
    let mut database = SandboxOriginDatabase::new(
        fs_dir,
        Rc::clone(&env) as Rc<dyn RepairableEnv>,
        histograms.clone(),
        fixed_now,
    );
    let mut path = PathBuf::new();
    assert!(database.get_path_for_origin("origin", &mut path));
    database.drop_database();
    assert!(database.has_origin_path("origin"));
    // The init status ok is recorded once; the second open is within the same
    // hour.
    assert_eq!(histograms.count(INIT_STATUS_HISTOGRAM, 0), 1);
    assert_eq!(histograms.total(INIT_STATUS_HISTOGRAM), 1);
}
